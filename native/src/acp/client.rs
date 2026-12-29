use super::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum StreamChunkKind {
    Phase,
    Thought,
    Text,
}

impl StreamChunkKind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Phase => "phase",
            Self::Thought => "thought",
            Self::Text => "text",
        }
    }
}

pub(crate) type StreamHandler = dyn Fn(StreamChunkKind, &str) + Send;

pub(super) fn session_chunk(update: &Value) -> Option<(StreamChunkKind, &str)> {
    let kind = match update["sessionUpdate"].as_str() {
        Some("agent_message_chunk") => StreamChunkKind::Text,
        Some("agent_thought_chunk") => StreamChunkKind::Thought,
        _ => return None,
    };
    update["content"]["text"].as_str().map(|text| (kind, text))
}

pub(crate) struct Client {
    provider: String,
    child: Child,
    tree: Tree,
    /// A sign-in may have started the user's browser, which must outlive the connector.
    signing_in: bool,
    stdin: ChildStdin,
    incoming: Receiver<Value>,
    next: u64,
    pub(crate) answer: String,
    signed_out: bool,
    api_key_login: bool,
    /// Token yang terpakai di sesi ini dan ukuran jendela konteksnya.
    used: Option<u64>,
    size: Option<u64>,
    /// Perintah "/" yang diumumkan agen.
    pub(crate) commands: Vec<String>,
    /// Potongan jawaban untuk streaming ke renderer selama prompt berjalan.
    stream: Option<Box<StreamHandler>>,
    /// Sesi prompt yang sedang aktif; notifikasi sesi lama di pool diabaikan.
    active_session: Option<String>,
    /// Agent mengiklankan `session/close`, sehingga sesi sekali pakai bisa
    /// dibersihkan tanpa menunggu proses agent berakhir.
    close_capable: bool,
}

impl Drop for Client {
    fn drop(&mut self) {
        if !self.signing_in {
            self.tree.kill();
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Codex answers from the text it is sent. Its read-only mode still runs commands that read
/// files, so the tools themselves are switched off.
fn codex_limits() -> String {
    let home = std::env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .or_else(|| super::user_home().map(|home| home.join(".codex")));
    let config = home.and_then(|home| std::fs::read_to_string(home.join("config.toml")).ok());
    let servers: serde_json::Map<String, Value> = tool_servers(&config.unwrap_or_default())
        .into_iter()
        .map(|name| (name, json!({ "enabled": false })))
        .collect();
    let off: serde_json::Map<String, Value> = [
        "shell_tool",
        "unified_exec",
        "apps",
        "plugins",
        "multi_agent",
        "goals",
        "hooks",
        "image_generation",
        "browser_use",
        "computer_use",
    ]
    .into_iter()
    .map(|name| (name.to_owned(), json!(false)))
    .collect();
    let mut limits = json!({ "features": off, "web_search": "disabled" });
    if !servers.is_empty() {
        limits["mcp_servers"] = Value::Object(servers);
    }
    limits.to_string()
}

/// The names of the tool servers in a Codex config: `[mcp_servers.mail]`, `[mcp_servers."a.b".env]`.
pub(super) fn tool_servers(config: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for line in config.lines() {
        let line = line.trim().trim_start_matches('[').trim_start();
        let Some(rest) = line
            .strip_prefix("mcp_servers")
            .and_then(|rest| rest.trim_start().strip_prefix('.'))
        else {
            continue;
        };
        let rest = rest.trim_start();
        let name = match rest.chars().next() {
            Some(mark @ ('"' | '\'')) => rest[1..].split(mark).next(),
            _ => rest.split(['.', ']', '=', ' ', '\t']).next(),
        };
        if let Some(name) =
            name.filter(|name| !name.is_empty() && !names.iter().any(|held| held == name))
        {
            names.push(name.to_owned());
        }
    }
    names
}

impl Client {
    fn start_lifetime(
        agent: &Agent,
        cwd: &Path,
        provider: &str,
        persistent: bool,
    ) -> Result<Self, String> {
        let mut command = Command::new(&agent.program);
        command
            .args(&agent.args)
            .current_dir(cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for name in API_KEY_ENV {
            command.env_remove(name);
        }
        if provider == "chatgpt" {
            command.env("CODEX_CONFIG", codex_limits());
        }
        if persistent {
            quiet_persistent(&mut command);
        } else {
            quiet(&mut command);
        }
        let mut child = command.spawn().map_err(|error| error.to_string())?;
        adopt(&child);
        let tree = Tree::hold(&child);
        let stdin = child.stdin.take().ok_or("Agent has no input")?;
        let stdout = child.stdout.take().ok_or("Agent has no output")?;
        let stderr = child.stderr.take().ok_or("Agent has no error output")?;
        let stderr_provider = provider.to_string();
        std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                // Antigravity tidak memakai elicitation ACP: dia menulis URL
                // OAuth ke stderr lalu membuka browser sendiri. Seperti shim
                // Troupe, tangkap URL itu supaya pengguna punya Open/Copy dan
                // paste-back ketika browser gagal.
                if let Some(url) = stderr_sign_in_url(&line) {
                    sign_in_update(&stderr_provider, |state| {
                        state.url = Some(url.to_string());
                    });
                }
            }
        });
        let (sender, incoming) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if let Ok(message) = serde_json::from_str::<Value>(&line) {
                    if sender.send(message).is_err() {
                        break;
                    }
                }
            }
        });
        Ok(Self {
            provider: provider.to_string(),
            child,
            tree,
            signing_in: false,
            stdin,
            incoming,
            next: 0,
            answer: String::new(),
            signed_out: false,
            api_key_login: false,
            used: None,
            size: None,
            commands: Vec::new(),
            stream: None,
            active_session: None,
            close_capable: false,
        })
    }

    pub(crate) fn start(agent: &Agent, cwd: &Path, provider: &str) -> Result<Self, String> {
        Self::start_lifetime(agent, cwd, provider, false)
    }

    fn start_persistent(agent: &Agent, cwd: &Path, provider: &str) -> Result<Self, String> {
        Self::start_lifetime(agent, cwd, provider, true)
    }

    pub(crate) fn no_subscription(&self) -> bool {
        self.signed_out || self.api_key_login
    }

    pub(crate) fn send(&mut self, message: &Value) -> Result<(), String> {
        writeln!(self.stdin, "{message}")
            .and_then(|()| self.stdin.flush())
            .map_err(|error| error.to_string())
    }

    pub(super) fn notice(&mut self, message: &Value) {
        match message["method"].as_str() {
            // Agen yang login dengan API key menagih per pemakaian; itu bukan
            // langganan.
            Some("_auth/status_update") => {
                self.api_key_login = message["params"]["authStatus"]["kind"] == "api_key";
            }
            Some("auth/status_update") => {
                self.signed_out = message["params"]["state"] == "unauthenticated";
            }
            Some("session/update") => {
                if let Some(active) = self.active_session.as_deref() {
                    let same = message["params"]["sessionId"]
                        .as_str()
                        .map_or(true, |id| id == active);
                    if !same {
                        return;
                    }
                }
                let update = &message["params"]["update"];
                if let Some((kind, text)) = session_chunk(update) {
                    if kind == StreamChunkKind::Text {
                        self.answer.push_str(text);
                    }
                    if let Some(stream) = self.stream.as_ref() {
                        stream(kind, text);
                    }
                    return;
                }
                match update["sessionUpdate"].as_str() {
                    Some("usage_update") => {
                        self.used = update["used"].as_u64().or(self.used);
                        self.size = update["size"].as_u64().or(self.size);
                    }
                    Some("available_commands_update") => {
                        self.commands = update["availableCommands"]
                            .as_array()
                            .map(|list| {
                                list.iter()
                                    .filter_map(|item| item["name"].as_str())
                                    .map(str::to_string)
                                    .collect()
                            })
                            .unwrap_or_default();
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    /// Kumpulkan pemberitahuan yang datang sesaat setelah sebuah jawaban.
    pub(crate) fn settle(&mut self, wait: Duration) {
        // Batasi total waktu drain. Agen yang terus mengirim heartbeat/status
        // tidak boleh membuat pemeriksaan login tidak pernah selesai.
        let deadline = Instant::now() + wait;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            let message = match self.incoming.recv_timeout(left) {
                Ok(message) => message,
                Err(_) => break,
            };
            if message.get("id").is_none() {
                self.notice(&message);
            }
        }
    }

    pub(crate) fn request(
        &mut self,
        method: &str,
        params: Value,
        wait: Duration,
    ) -> Result<Value, String> {
        self.request_until(method, params, wait, &|| false)
    }

    fn request_until(
        &mut self,
        method: &str,
        params: Value,
        wait: Duration,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Value, String> {
        self.next += 1;
        let id = self.next;
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))?;
        let deadline = Instant::now() + wait;
        loop {
            if cancelled() {
                return Err(errors::CANCELLED.to_string());
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(errors::LATE.to_string());
            }
            let message = match self
                .incoming
                .recv_timeout(left.min(Duration::from_millis(300)))
            {
                Ok(message) => message,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err(errors::STOPPED.to_string());
                }
            };
            let asks = message.get("method").and_then(Value::as_str);
            match (message.get("id"), asks) {
                (Some(their), Some(name)) => {
                    let reply = if name == "session/request_permission" {
                        json!({ "jsonrpc": "2.0", "id": their, "result": permission_reply(&message["params"]) })
                    } else if name == "elicitation/create" && method == "authenticate" {
                        json!({ "jsonrpc": "2.0", "id": their, "result": sign_in_elicitation_reply(&self.provider, &message["params"], cancelled) })
                    } else {
                        json!({ "jsonrpc": "2.0", "id": their, "error": { "code": -32601, "message": "Not available in Vestra" } })
                    };
                    self.send(&reply)?;
                }
                (None, Some(_)) => self.notice(&message),
                (Some(theirs), None) if theirs.as_u64() == Some(id) => {
                    let Some(error) = message.get("error") else {
                        return Ok(message["result"].clone());
                    };
                    if error["code"] == -32000 {
                        return Err(SIGN_IN_FIRST.to_string());
                    }
                    return Err(error["message"]
                        .as_str()
                        .unwrap_or("The AI agent returned an error")
                        .to_string());
                }
                _ => {}
            }
        }
    }

    fn initialize(&mut self) -> Result<Value, String> {
        let result = self.request(
            "initialize",
            json!({
                "protocolVersion": 1,
                "clientCapabilities": {
                    "fs": { "readTextFile": false, "writeTextFile": false },
                    "terminal": false,
                    "auth": { "terminal": true },
                    "elicitation": { "form": {}, "url": {} },
                },
            }),
            Duration::from_secs(60),
        )?;
        self.close_capable = !result["agentCapabilities"]["sessionCapabilities"]["close"].is_null();
        Ok(result)
    }

    pub(crate) fn new_session(&mut self, cwd: &Path) -> Result<Value, String> {
        self.request(
            "session/new",
            json!({
                "cwd": cwd,
                "mcpServers": [],
                // Claude answers from the text it is sent: no tools, no settings, hooks or
                // tool servers of the user. The list is for connectors that ignore `tools`.
                "_meta": { "claudeCode": { "options": { "tools": [], "settingSources": [],
                    "strictMcpConfig": true, "disallowedTools": [
                    "Bash", "Read", "Edit", "Write", "Glob", "Grep",
                    "WebFetch", "WebSearch", "Task", "NotebookEdit",
                ] } } },
            }),
            Duration::from_secs(60),
        )
    }
}

/// Agen Assistant dipakai ulang seperti Troupe: proses penyedia tetap hidup
/// antar-prompt, sementara setiap jawaban tetap memakai sesi ACP baru supaya
/// riwayat yang Vestra susun sendiri tidak dobel di memori agen. Ini memotong
/// biaya spawn+initialize yang sebelumnya terjadi pada setiap pesan.
pub(super) struct PreparedSession {
    id: String,
    model: String,
    reasoning: String,
}

pub(super) struct PooledAskClient {
    last_used: Instant,
    client: Client,
    cwd: PathBuf,
    broken: bool,
    prepared: Option<PreparedSession>,
}

pub(super) static ASK_CLIENTS: LazyLock<Mutex<HashMap<String, Arc<Mutex<PooledAskClient>>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
pub(super) static ASK_CLIENT_CREATE: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));

fn discard(key: &str, entry: &Arc<Mutex<PooledAskClient>>) {
    let mut pool = ASK_CLIENTS.lock().unwrap_or_else(|e| e.into_inner());
    if pool.get(key).is_some_and(|current| Arc::ptr_eq(current, entry)) {
        pool.remove(key);
    }
}

fn expire_idle(limit: Duration) {
    expire_idle_where(limit, |_| true);
}

fn expire_idle_where(limit: Duration, eligible: impl Fn(&str) -> bool) {
    let mut pool = ASK_CLIENTS.lock().unwrap_or_else(|e| e.into_inner());
    let expired = pool.extract_if(|key, entry| {
        // A caller that panicked mid-answer poisons the lock; the agent must still expire.
        let idle = match entry.try_lock() {
            Ok(p) => p.last_used.elapsed() >= limit,
            Err(std::sync::TryLockError::Poisoned(p)) => p.into_inner().last_used.elapsed() >= limit,
            Err(std::sync::TryLockError::WouldBlock) => false,
        };
        eligible(key.as_str()) && Arc::strong_count(entry) == 1 && idle
    }).collect::<Vec<_>>();
    drop(pool);
    drop(expired);
}

/// Buang agent pooled saat login/instalasi berubah. Drop dilakukan di luar
/// lock supaya proses yang lambat berhenti tidak menghalangi prompt lain.
pub(super) fn drop_ask_clients(provider: &str) {
    let suffix = format!(":{provider}");
    let _creating = ASK_CLIENT_CREATE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let dropped = {
        let mut pool = ASK_CLIENTS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let keys: Vec<String> = pool
            .keys()
            .filter(|key| key.ends_with(&suffix))
            .cloned()
            .collect();
        keys.into_iter()
            .filter_map(|key| pool.remove(&key))
            .collect::<Vec<_>>()
    };
    drop(dropped);
}

/// Folder kosong: agen tidak punya file pengguna untuk dibaca atau diubah.
pub(super) fn scratch(root: &Path) -> Result<PathBuf, String> {
    let dir = root.join("scratch");
    std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    Ok(dir)
}

pub(super) fn open_lifetime(
    root: &Path,
    provider: &str,
    persistent: bool,
) -> Result<(Client, PathBuf), String> {
    let agent = agent(root, provider).ok_or(errors::MISSING)?;
    let cwd = scratch(root)?;
    let mut client = if persistent {
        Client::start_persistent(&agent, &cwd, provider)?
    } else {
        Client::start(&agent, &cwd, provider)?
    };
    client.initialize()?;
    client.settle(Duration::from_millis(400));
    Ok((client, cwd))
}

pub(crate) fn open(root: &Path, provider: &str) -> Result<(Client, PathBuf), String> {
    open_lifetime(root, provider, false)
}

pub(super) fn open_persistent(root: &Path, provider: &str) -> Result<(Client, PathBuf), String> {
    open_lifetime(root, provider, true)
}

pub fn status(root: &Path, provider: &str) -> Result<AiStatus, String> {
    let gate = gate(root, provider);
    let _open = gate.read().unwrap_or_else(|poisoned| poisoned.into_inner());
    let (mut client, cwd) = open(root, provider)?;
    if client.no_subscription() {
        return Ok(AiStatus::default());
    }
    match client.new_session(&cwd) {
        Ok(session) => {
            let (models, current, _) = session_models(&session);
            Ok(AiStatus {
                signed_in: !client.no_subscription(),
                models,
                current,
            })
        }
        Err(message) if message == SIGN_IN_FIRST => Ok(AiStatus::default()),
        Err(message) => Err(message),
    }
}

/// Membuka halaman login penyedia di browser dan menunggu sampai selesai.
pub(super) fn login(root: &Path, provider: &str, stop: &dyn Fn() -> bool) -> Result<(), String> {
    let gate = gate(root, provider);
    let _open = gate.read().unwrap_or_else(|poisoned| poisoned.into_inner());
    drop_ask_clients(provider);
    // Klik Sign in lagi mengganti login yang masih menunggu.
    sign_in_update(provider, |state| {
        state.waiting = false;
        state.done = false;
        state.url = None;
    });
    cancel_login(Some(provider));
    let started = Instant::now();
    let slot = loop {
        if let Some(slot) = LoginSlot::begin(provider) {
            break slot;
        }
        if started.elapsed() > Duration::from_secs(5) {
            return Err(errors::BUSY.to_string());
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let cancelled = || slot.cancelled() || stop();
    let wait = Duration::from_secs(300);
    if provider == "claude" {
        let program = platform_program(&root.join(provider), provider).ok_or(errors::MISSING)?;
        let mut command = Command::new(program);
        command
            .args(["auth", "login"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        for name in API_KEY_ENV {
            command.env_remove(name);
        }
        quiet(&mut command);
        let mut child = command.spawn().map_err(|error| error.to_string())?;
        adopt(&child);
        let deadline = Instant::now() + wait;
        loop {
            match child.try_wait().map_err(|error| error.to_string())? {
                Some(code) if code.success() => return Ok(()),
                Some(_) => return Err(errors::LOGIN_UNFINISHED.to_string()),
                None if cancelled() || Instant::now() > deadline => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(if cancelled() {
                        errors::CANCELLED
                    } else {
                        errors::LOGIN_LATE
                    }
                    .to_string());
                }
                None => std::thread::sleep(Duration::from_millis(300)),
            }
        }
    }
    let (mut client, _) = open(root, provider)?;
    client.signing_in = true;
    // Dibatalkan selagi agen baru menyala: jangan sampai browser terbuka.
    if cancelled() {
        return Err(errors::CANCELLED.to_string());
    }
    let method = if provider == "chatgpt" {
        "chat-gpt"
    } else {
        "oauth-personal"
    };
    let result = client
        .request_until(
            "authenticate",
            json!({ "methodId": method }),
            wait,
            &cancelled,
        )
        .map(|_| ())
        .map_err(login_error);
    sign_in_update(provider, |state| {
        state.waiting = false;
        state.done = false;
        state.url = None;
    });
    result
}

/// Agents only say "Internal error" when the browser side was closed or refused.
fn login_error(raw: String) -> String {
    if raw == errors::LATE {
        return errors::LOGIN_LATE.to_string();
    }
    let low = raw.to_lowercase();
    if ["cancel", "denied", "declined", "aborted"]
        .iter()
        .any(|word| low.contains(word))
        && raw != errors::CANCELLED
    {
        return errors::LOGIN_CANCELLED.to_string();
    }
    if errors::detail(&raw).is_none() {
        return errors::LOGIN_UNFINISHED.to_string();
    }
    raw
}

/// Jawaban agen beserta token yang dilaporkannya, bila ada.
#[derive(Debug, Default, Serialize)]
pub struct AiAnswer {
    pub text: String,
    /// Token permintaan ini (masuk + keluar).
    pub tokens: Option<u64>,
    /// Token yang mengisi konteks chat, dan ukuran konteks model.
    pub used: Option<u64>,
    pub size: Option<u64>,
}

/// Jumlah token dari balasan `session/prompt`, bila agen melaporkannya.
pub(crate) fn prompt_tokens(result: &Value) -> Option<u64> {
    let usage = &result["usage"];
    usage["totalTokens"].as_u64().or_else(|| {
        let parts = [
            usage["inputTokens"].as_u64(),
            usage["outputTokens"].as_u64(),
        ];
        parts
            .iter()
            .any(Option::is_some)
            .then(|| parts.iter().flatten().sum())
    })
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiImageInput {
    pub mime_type: String,
    pub data: String,
}

pub(super) fn ask_client_key(root: &Path, provider: &str) -> String {
    format!("{}:{}", root.display(), provider)
}

pub(super) fn pooled_client(root: &Path, provider: &str) -> Option<Arc<Mutex<PooledAskClient>>> {
    ASK_CLIENTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(&ask_client_key(root, provider))
        .cloned()
}

pub(super) fn pooled_ask_client(
    root: &Path,
    provider: &str,
) -> Result<(String, Arc<Mutex<PooledAskClient>>), String> {
    let key = ask_client_key(root, provider);
    if let Some(client) = pooled_client(root, provider) {
        return Ok((key, client));
    }

    // Spawn + initialize bisa memakan waktu puluhan detik. Kunci ini hanya
    // menyerentakkan pembuatan agent; prompt ke pooled client tidak ikut menunggu.
    let _creating = ASK_CLIENT_CREATE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(client) = pooled_client(root, provider) {
        return Ok((key, client));
    }

    let (client, cwd) = open_persistent(root, provider)?;
    let pooled = Arc::new(Mutex::new(PooledAskClient {
        last_used: Instant::now(),
        client,
        cwd,
        broken: false,
        prepared: None,
    }));
    ASK_CLIENTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(key.clone(), pooled.clone());
    static START: std::sync::Once = std::sync::Once::new();
    START.call_once(|| {
        std::thread::spawn(|| loop {
            std::thread::sleep(Duration::from_secs(10));
            expire_idle(Duration::from_secs(60));
        });
    });
    Ok((key, pooled))
}

pub(super) fn close_session(client: &mut Client, id: &str) -> bool {
    client.close_capable && client.request(
            "session/close",
            json!({ "sessionId": id }),
            Duration::from_secs(5),
        ).is_ok()
}

pub(super) fn config_values(option: &Value) -> Vec<String> {
    option["options"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item["value"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// Opsi effort/thinking yang diiklankan agen, mengikuti kategori ACP Troupe.
pub(super) fn thought_option(session: &Value) -> Option<(String, Vec<String>)> {
    session["configOptions"]
        .as_array()?
        .iter()
        .find_map(|option| {
            let id = option["id"].as_str()?;
            let thought = option["category"].as_str() == Some("thought_level")
                || matches!(id, "effort" | "thinking" | "thought_level");
            thought.then(|| (id.to_string(), config_values(option)))
        })
}

pub(super) fn reasoning_value<'a>(reasoning: &str, values: &'a [String]) -> Option<&'a str> {
    let preferences: &[&str] = match reasoning {
        "high" => &["high", "xhigh", "max", "medium", "default"],
        "medium" => &["medium", "default", "low"],
        "low" => &["low", "minimal", "min", "default"],
        _ => &["off", "none", "minimal", "min", "low", "default"],
    };
    preferences.iter().find_map(|wanted| {
        values
            .iter()
            .find(|value| value.eq_ignore_ascii_case(wanted))
            .map(String::as_str)
    })
}

pub(super) fn merge_config_options(session: &mut Value, response: &Value) {
    if response.is_array() {
        session["configOptions"] = response.clone();
    } else if response["configOptions"].is_array() {
        session["configOptions"] = response["configOptions"].clone();
    }
}

pub(super) fn set_reasoning(
    client: &mut Client,
    session: &Value,
    id: &str,
    reasoning: &str,
) -> Result<(), String> {
    let Some((config, values)) = thought_option(session) else {
        return Ok(());
    };
    let Some(value) = reasoning_value(reasoning, &values) else {
        return Ok(());
    };
    // Reasoning adalah optimasi best-effort: agen yang menolak option ini
    // tetap boleh menjawab memakai defaultnya.
    let _ = client.request(
        "session/set_config_option",
        json!({ "sessionId": id, "configId": config, "value": value }),
        Duration::from_secs(30),
    );
    Ok(())
}

/// Siapkan sesi sekali pakai lengkap dengan mode aman dan model pilihan.
/// Dengan menyimpan satu sesi hangat seperti warm pool Troupe, prompt berikutnya
/// tidak menunggu session/new + konfigurasi di jalur klik pengguna.
pub(super) fn prepare_session(
    client: &mut Client,
    cwd: &Path,
    model: &str,
    reasoning: &str,
) -> Result<PreparedSession, String> {
    let mut session = client.new_session(cwd)?;
    let id = session["sessionId"]
        .as_str()
        .ok_or("The AI agent did not open a session")?
        .to_string();
    let (models, current, switch) = session_models(&session);
    // Another model must never answer in place of the chosen one.
    if !model.is_empty() && model != current && !models.iter().any(|item| item.id == model) {
        close_session(client, &id);
        return Err(errors::gone(model));
    }
    if let Some(mode) = strict_mode(&session) {
        client.request(
            "session/set_mode",
            json!({ "sessionId": id, "modeId": mode }),
            Duration::from_secs(30),
        )?;
    }
    if !model.is_empty() && model != current {
        let wait = Duration::from_secs(30);
        match switch {
            ModelSwitch::SetModel => {
                let response = client.request(
                    "session/set_model",
                    json!({ "sessionId": id, "modelId": model }),
                    wait,
                )?;
                merge_config_options(&mut session, &response);
            }
            ModelSwitch::ConfigOption(option) => {
                let response = client.request(
                    "session/set_config_option",
                    json!({ "sessionId": id, "configId": option, "value": model }),
                    wait,
                )?;
                merge_config_options(&mut session, &response);
            }
            ModelSwitch::None => {}
        }
    }
    set_reasoning(client, &session, &id, reasoning)?;
    Ok(PreparedSession {
        id,
        model: model.to_string(),
        reasoning: reasoning.to_string(),
    })
}

pub(super) fn stream_phase(stream: &Option<Box<StreamHandler>>, phase: &str) {
    if let Some(stream) = stream.as_ref() {
        stream(StreamChunkKind::Phase, phase);
    }
}

/// Hangatkan proses dan satu sesi ACP saat pengguna memilih/membuka provider.
/// Dipanggil fire-and-forget dari renderer; kegagalan cukup dikembalikan agar
/// prompt nyata tetap bisa menyiapkan sesi sendiri.
pub fn prewarm(root: &Path, provider: &str, model: &str, reasoning: &str) -> Result<(), String> {
    let gate = gate(root, provider);
    let _open = gate.read().unwrap_or_else(|poisoned| poisoned.into_inner());
    loop {
        let (key, entry) = pooled_ask_client(root, provider)?;
        let mut pooled = entry
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if pooled.broken {
            return Err("The AI agent needs to be restarted".to_string());
        }
        if pooled
            .prepared
            .as_ref()
            .is_some_and(|session| session.model == model && session.reasoning == reasoning)
        {
            return Ok(());
        }
        if let Some(old) = pooled.prepared.take() {
            // An agent that cannot close the old session would keep it in memory for as
            // long as prewarms keep the process alive: start a fresh process instead.
            if !close_session(&mut pooled.client, &old.id) {
                drop(pooled);
                discard(&key, &entry);
                continue;
            }
        }
        let cwd = pooled.cwd.clone();
        return match prepare_session(&mut pooled.client, &cwd, model, reasoning) {
            Ok(session) => {
                pooled.last_used = Instant::now();
                pooled.prepared = Some(session);
                Ok(())
            }
            Err(error) => {
                pooled.broken = true;
                drop(pooled);
                discard(&key, &entry);
                Err(error)
            }
        };
    }
}

pub fn ask(root: &Path, provider: &str, model: &str, prompt: &str) -> Result<AiAnswer, String> {
    ask_stream(root, provider, model, "off", prompt, &[], None)
}

pub fn ask_stream(
    root: &Path,
    provider: &str,
    model: &str,
    reasoning: &str,
    prompt: &str,
    images: &[AiImageInput],
    on_chunk: Option<Box<StreamHandler>>,
) -> Result<AiAnswer, String> {
    let gate = gate(root, provider);
    let _open = gate.read().unwrap_or_else(|poisoned| poisoned.into_inner());
    answer(root, provider, model, reasoning, prompt, images, on_chunk)
        .map_err(|error| errors::in_chat(&error))
}

fn answer(
    root: &Path,
    provider: &str,
    model: &str,
    reasoning: &str,
    prompt: &str,
    images: &[AiImageInput],
    on_chunk: Option<Box<StreamHandler>>,
) -> Result<AiAnswer, String> {
    if pooled_client(root, provider).is_none() {
        stream_phase(&on_chunk, "booting");
    }
    let (key, entry) = pooled_ask_client(root, provider)?;
    let mut pooled = entry
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if pooled.broken {
        return Err("The AI agent needs to be restarted".to_string());
    }
    let cwd = pooled.cwd.clone();
    let mut stale_left_open = false;
    let prepared_session = match pooled.prepared.take() {
        Some(session) if session.model == model && session.reasoning == reasoning => Some(session),
        Some(session) => {
            stale_left_open = !close_session(&mut pooled.client, &session.id);
            None
        }
        None => None,
    };
    let client = &mut pooled.client;
    client.stream = on_chunk;
    let result = (|| {
        if client.no_subscription() {
            return Err(SIGN_IN_FIRST.to_string());
        }
        let id = match prepared_session {
            Some(session) => session.id,
            None => {
                stream_phase(&client.stream, "session");
                prepare_session(client, &cwd, model, reasoning)?.id
            }
        };
        client.active_session = Some(id.clone());
        client.answer.clear();
        client.used = None;
        client.size = None;
        let mut prompt_blocks = vec![json!({ "type": "text", "text": prompt })];
        for image in images.iter().take(4) {
            if image.data.len() > 14 * 1024 * 1024 || image.mime_type.is_empty() {
                continue;
            }
            prompt_blocks.push(json!({
                "type": "image",
                "mimeType": image.mime_type,
                "data": image.data,
            }));
        }
        stream_phase(&client.stream, "prompting");
        let result = client.request(
            "session/prompt",
            json!({ "sessionId": id, "prompt": prompt_blocks }),
            Duration::from_secs(300),
        )?;
        client.settle(Duration::from_millis(200));
        let answer = client.answer.trim().to_string();
        if answer.is_empty() {
            return Err("The AI agent returned no answer".to_string());
        }
        let output = AiAnswer {
            text: answer,
            tokens: prompt_tokens(&result),
            used: client.used,
            size: client.size,
        };
        // Sesi Vestra sekali pakai: riwayat dikirim eksplisit pada prompt
        // berikutnya, jadi sesi ACP ini tidak perlu disimpan agent.
        client.close_capable = close_session(client, &id);
        Ok(output)
    })();
    client.stream = None;
    client.active_session = None;
    client.answer = String::new();
    let reusable = client.close_capable && !stale_left_open;
    pooled.last_used = Instant::now();
    // Kesalahan protokol bisa berarti proses agen mati atau login berubah.
    // Buang dari pool supaya prompt berikutnya memulai ulang bersih; prompt
    // yang sedang berjalan tidak diulang otomatis karena bisa menagih dua
    // kali atau menimbulkan efek samping ganda.
    if result.is_err() || !reusable {
        pooled.broken = result.is_err();
        drop(pooled);
        discard(&key, &entry);
    }
    result
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
