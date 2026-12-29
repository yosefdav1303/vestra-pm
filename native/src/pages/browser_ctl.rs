//! A fixed-action CDP controller. Its socket belongs to the browser we launched,
//! never an existing browser profile or an arbitrary debugger endpoint. No model
//! code, cookies, storage, network logs, input values, or arbitrary selectors.
use super::browser_proxy::{self as network, Grant, Proxy};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    net::TcpStream,
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use tempfile::TempDir;
use tungstenite::{Message, WebSocket, client};
use url::Url;

const TIMEOUT: Duration = Duration::from_secs(8);
const MAX_TABS: usize = 8;
const MAX_ELEMENTS: usize = 60;

// Code is fixed at build time; input is exclusively serialized as JSON data.
// This runs in an isolated world of the top-level frame. Read only labels and
// headings. A login or secret-bearing form is manual-only.
const ELEMENTS: &str = r#"
const norm = (s) => String(s || '').replace(/\s+/g,' ').trim().slice(0,160);
const shown = (e) => {
  const r = e.getBoundingClientRect(), style = getComputedStyle(e);
  return r.width > 0 && r.height > 0 && r.bottom > 0 && r.right > 0 && r.x < innerWidth && r.y < innerHeight && style.display !== 'none' && style.visibility !== 'hidden'
    && style.opacity !== '0' && !e.closest('[inert],[aria-hidden="true"],[hidden]');
};
const label = (e) => norm([e.getAttribute('aria-label'),e.labels && [...e.labels].map(l=>l.textContent).join(' '),
  e.getAttribute('placeholder'), e.getAttribute('title'),e.getAttribute('name'),
  e.matches('a,button,[role=button]') ? e.textContent : ''].filter(Boolean).join(' '));
const sensitive = (e) => /pass(word|code)?|one.?time|\botp\b|\bpin\b|secret|credential|auth(entication)?|token|api.?key|cc-|credit.?card|cvv|card.?number|ssn|social.?security|recovery.?code|private.?key|username|\blogin\b/i.test(
  [e.type,e.name,e.id,e.autocomplete,e.getAttribute('aria-label'),e.getAttribute('placeholder'),label(e)].join(' '));
const visible = Array.from(document.querySelectorAll('input, textarea, [contenteditable=true]')).filter(shown);
const manual = visible.some(sensitive) || /\/login(?:\/|$)|\/signin(?:\/|$)|\/auth(?:\/|$)|\/oauth(?:\/|$)/i.test(location.pathname);
const candidates = (manual ? [] : Array.from(document.querySelectorAll('a[href],button,input,textarea,[role=button]'))).filter(e=>{
  if (!shown(e) || e.matches(':disabled,[aria-disabled=true],[readonly]') || sensitive(e)) return false;
  if (e.matches('input')) return ['text','search','email','tel','number','url'].includes(e.type);
  if (e.matches('textarea')) return true;
  if (e.matches('a')) {
    try {const u=new URL(e.href);return ['http:','https:'].includes(u.protocol) && !u.username && !u.password && !e.download && ['', '_self'].includes(e.target);}
    catch {return false;}
  }
  return e.matches('button,[role=button]');
}).slice(0,60);
const describe = (e,i) => ({id:i+1,kind:e.matches('input,textarea')?'field':'click',
  label:label(e) || (e.matches('input,textarea')?'Unnamed field':'Unnamed control'),
  dest:e.matches('a')?e.href:(e.matches('button') && e.form && e.type==='submit' ? (e.getAttribute('formaction')?e.formAction:e.form.action) : ''), tag:e.tagName, name:norm(e.getAttribute('name')), type:norm(e.getAttribute('type')),
  x:Math.round(e.getBoundingClientRect().x), y:Math.round(e.getBoundingClientRect().y)});
"#;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub(super) struct Element {
    pub(super) id: usize,
    pub(super) kind: String,
    pub(super) label: String,
    pub(super) dest: String,
    tag: String,
    name: String,
    #[serde(rename = "type")]
    ty: String,
    x: i32,
    y: i32,
}
#[derive(Clone, Debug, Deserialize)]
pub(super) struct Snapshot {
    pub(super) manual: bool,
    pub(super) elements: Vec<Element>,
    pub(super) headings: Vec<String>,
    // Private: never show full URLs in chat. Used to bind an action to its page.
    page: String,
}
#[derive(Clone, Debug)]
pub(super) struct Tab {
    pub(super) id: usize,
    target: String,
    session: String,
    origin: String,
}
#[derive(Clone)]
pub(super) enum Action {
    Click,
    Fill(String),
}
impl Action {
    pub(super) fn label(&self) -> &'static str {
        match self {
            Self::Click => "Click",
            Self::Fill(_) => "Fill field",
        }
    }
}
pub(super) fn likely_secret(value: &str) -> bool {
    let low = value.to_ascii_lowercase();
    [
        "password=",
        "passwd=",
        "token=",
        "authorization:",
        "bearer ",
        "ghp_",
        "github_pat_",
        "xoxb-",
        "xoxp-",
        "-----begin",
        "eyj",
        "sk-",
    ]
    .iter()
    .any(|s| low.contains(s))
        || (value.len() >= 24
            && value
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_=".contains(c)))
}
pub(super) fn clean_label(value: &str) -> String {
    if likely_secret(value) {
        return "[Hidden]".into();
    }
    value
        .chars()
        .filter(|c| !c.is_control())
        .take(160)
        .collect()
}

fn find_browser() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        // A fixed installed system browser, not PATH or a user-supplied binary.
        for root in ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"] {
            if let Some(root) = std::env::var_os(root) {
                let root = PathBuf::from(root);
                for path in [
                    "Microsoft/Edge/Application/msedge.exe",
                    "Google/Chrome/Application/chrome.exe",
                ] {
                    let p = root.join(path);
                    if p.is_file() {
                        return Some(p);
                    }
                }
            }
        }
    }
    #[cfg(target_os = "linux")]
    for path in [
        "/usr/bin/chromium",
        "/usr/bin/google-chrome",
        "/usr/bin/microsoft-edge",
    ] {
        let p = PathBuf::from(path);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}
struct Owned {
    child: Child,
    _profile: TempDir,
}
impl Drop for Owned {
    fn drop(&mut self) {
        // Close the one browser owned by this session. Kill only this child if
        // the graceful CDP Browser.close path has not completed.
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            if self.child.try_wait().ok().flatten().is_some() {
                return;
            }
            thread::sleep(Duration::from_millis(50));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
struct Wire {
    ws: WebSocket<TcpStream>,
    sequence: u64,
    cancel: Arc<AtomicBool>,
}
impl Wire {
    fn call(
        &mut self,
        session: Option<&str>,
        method: &str,
        params: Value,
    ) -> Result<Value, &'static str> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err("Browser action cancelled.");
        }
        self.sequence += 1;
        let id = self.sequence;
        let mut req = json!({"id":id,"method":method,"params":params});
        if let Some(s) = session {
            req["sessionId"] = json!(s);
        }
        self.ws
            .send(Message::Text(req.to_string().into()))
            .map_err(|_| "Could not send a browser action.")?;
        let deadline = Instant::now() + TIMEOUT;
        while Instant::now() < deadline {
            if self.cancel.load(Ordering::Relaxed) {
                return Err("Browser action cancelled.");
            }
            let msg = self.ws.read().map_err(|_| "Browser did not respond.")?;
            if let Message::Text(text) = msg {
                let Ok(v) = serde_json::from_str::<Value>(&text) else {
                    continue;
                };
                if v["id"].as_u64() != Some(id) {
                    continue;
                }
                if v.get("error").is_some() {
                    return Err("Browser rejected this action.");
                }
                return Ok(v["result"].clone());
            }
        }
        Err("Browser did not respond.")
    }
}
pub(super) struct Browser {
    wire: Wire,
    proxy: Proxy,
    _owned: Owned,
    tabs: Vec<Tab>,
    selected: Option<usize>,
    next: usize,
}
impl Browser {
    pub(super) fn start(cancel: Arc<AtomicBool>) -> Result<Self, &'static str> {
        let program = find_browser().ok_or("Install Microsoft Edge or Chromium/Chrome first.")?;
        Self::launch(program, cancel, false)
    }
    fn launch(
        program: PathBuf,
        cancel: Arc<AtomicBool>,
        headless: bool,
    ) -> Result<Self, &'static str> {
        let profile = tempfile::Builder::new()
            .prefix("vestra-browser-")
            .tempdir()
            .map_err(|_| "Could not create an isolated browser profile.")?;
        let proxy = Proxy::start_with_cancel(cancel.clone())
            .map_err(|_| "Could not start the browser network guard.")?;
        let mut command = Command::new(program);
        command
            .arg(format!("--user-data-dir={}", profile.path().display()))
            .args([
                "--remote-debugging-address=127.0.0.1",
                "--remote-debugging-port=0",
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-extensions",
                "--disable-sync",
                "--disable-background-networking",
                "--disable-background-mode",
                "--disable-quic",
                "--force-webrtc-ip-handling-policy=disable_non_proxied_udp",
                "--proxy-bypass-list=<-loopback>",
                "--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1",
            ])
            .arg(format!("--proxy-server=http://127.0.0.1:{}", proxy.port))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if headless {
            command.arg("--headless=new");
            // Tests run in an isolated CI container. Never disable the sandbox in
            // the installed app; only the explicit Linux smoke fixture may.
            #[cfg(all(test, target_os = "linux"))]
            command.arg("--no-sandbox");
        }
        command.arg("about:blank");
        let child = command
            .spawn()
            .map_err(|_| "Could not open the dedicated browser.")?;
        let mut owned = Owned {
            child,
            _profile: profile,
        };
        let deadline = Instant::now() + Duration::from_secs(12);
        let (port, path) = loop {
            if cancel.load(Ordering::Relaxed) {
                return Err("Browser action cancelled.");
            }
            if owned.child.try_wait().ok().flatten().is_some() {
                return Err("Browser closed before starting.");
            }
            if let Ok(data) =
                std::fs::read_to_string(owned._profile.path().join("DevToolsActivePort"))
            {
                let mut parts = data.lines();
                if let (Some(port), Some(path)) = (
                    parts.next().and_then(|p| p.parse::<u16>().ok()),
                    parts.next(),
                ) {
                    if port > 0
                        && port != proxy.port
                        && path.starts_with("/devtools/browser/")
                        && path
                            .bytes()
                            .all(|c| c.is_ascii_alphanumeric() || b"/-".contains(&c))
                    {
                        break (port, path.to_owned());
                    }
                }
            }
            if Instant::now() >= deadline {
                return Err("Dedicated browser did not start.");
            }
            thread::sleep(Duration::from_millis(50));
        };
        let tcp = TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), TIMEOUT)
            .map_err(|_| "Dedicated browser connection failed.")?;
        tcp.set_read_timeout(Some(TIMEOUT))
            .map_err(|_| "Browser timeout setup failed.")?;
        tcp.set_write_timeout(Some(TIMEOUT))
            .map_err(|_| "Browser timeout setup failed.")?;
        let (mut ws, _) = client(format!("ws://127.0.0.1:{port}{path}"), tcp)
            .map_err(|_| "Dedicated browser handshake failed.")?;
        ws.set_config(|c| {
            c.max_message_size = Some(2 * 1024 * 1024);
            c.max_frame_size = Some(2 * 1024 * 1024);
        });
        let mut wire = Wire {
            ws,
            sequence: 0,
            cancel,
        };
        // Downloads and file access are outside browser MVP.
        wire.call(
            None,
            "Browser.setDownloadBehavior",
            json!({"behavior":"deny"}),
        )?;
        Ok(Self {
            wire,
            proxy,
            _owned: owned,
            tabs: Vec::new(),
            selected: None,
            next: 1,
        })
    }
    pub(super) fn open(&mut self, u: Url, grant: Grant) -> Result<usize, &'static str> {
        if self.tabs.len() >= MAX_TABS {
            return Err("This browser session has reached its tab limit.");
        }
        if network::origin(&u) != grant.origin {
            return Err("Browser destination changed.");
        }
        self.proxy.permit(grant);
        let target = self
            .wire
            .call(None, "Target.createTarget", json!({"url":"about:blank"}))?["targetId"]
            .as_str()
            .ok_or("Could not create browser tab.")?
            .to_owned();
        let session = self.wire.call(
            None,
            "Target.attachToTarget",
            json!({"targetId":target,"flatten":true}),
        )?["sessionId"]
            .as_str()
            .ok_or("Could not attach browser tab.")?
            .to_owned();
        let result = self
            .wire
            .call(Some(&session), "Page.navigate", json!({"url":u.as_str()}))?;
        if result.get("errorText").is_some() {
            let _ = self
                .wire
                .call(None, "Target.closeTarget", json!({"targetId":target}));
            return Err("Navigation was blocked or failed.");
        }
        let tab = Tab {
            id: self.next,
            target,
            session,
            origin: network::origin(&u),
        };
        self.next += 1;
        self.tabs.push(tab.clone());
        self.selected = Some(tab.id);
        self.wire.call(
            None,
            "Target.activateTarget",
            json!({"targetId":tab.target}),
        )?;
        Ok(tab.id)
    }
    pub(super) fn navigate(&mut self, u: Url) -> Result<(), &'static str> {
        let t = self.selected()?;
        let current = self.gated_target(&t)?;
        if network::origin(&current) != network::origin(&u) || !self.proxy.has(&u) {
            return Err(
                "Only the current authorized origin can be navigated in this tab. Open another origin explicitly.",
            );
        }
        let result =
            self.wire
                .call(Some(&t.session), "Page.navigate", json!({"url":u.as_str()}))?;
        if result.get("errorText").is_some() {
            return Err("Navigation was blocked or failed.");
        }
        Ok(())
    }
    fn selected(&self) -> Result<Tab, &'static str> {
        self.tabs
            .iter()
            .find(|t| Some(t.id) == self.selected)
            .cloned()
            .ok_or("Open a browser tab first.")
    }
    pub(super) fn use_tab(&mut self, id: usize) -> Result<(), &'static str> {
        let t = self
            .tabs
            .iter()
            .find(|t| t.id == id)
            .ok_or("No such Vestra tab.")?;
        self.wire
            .call(None, "Target.activateTarget", json!({"targetId":t.target}))?;
        self.selected = Some(id);
        Ok(())
    }
    pub(super) fn tabs(&mut self) -> Vec<String> {
        self.tabs
            .iter()
            .map(|t| {
                format!(
                    "{}{} · {}",
                    if self.selected == Some(t.id) {
                        "● "
                    } else {
                        ""
                    },
                    t.id,
                    t.origin
                )
            })
            .collect()
    }
    fn gated_target(&mut self, t: &Tab) -> Result<Url, &'static str> {
        let v = self
            .wire
            .call(None, "Target.getTargetInfo", json!({"targetId":t.target}))?;
        let u = network::url(v["targetInfo"]["url"].as_str().ok_or("Tab not ready.")?)?;
        if !self.proxy.has(&u) {
            return Err("Current page has not been authorized. Open its address explicitly.");
        }
        Ok(u)
    }
    fn eval(&mut self, t: &Tab, js: &str) -> Result<Value, &'static str> {
        self.gated_target(t)?;
        let tree = self
            .wire
            .call(Some(&t.session), "Page.getFrameTree", json!({}))?;
        let frame = tree["frameTree"]["frame"]["id"]
            .as_str()
            .ok_or("Page is not ready.")?;
        let isolated = self.wire.call(
            Some(&t.session),
            "Page.createIsolatedWorld",
            json!({"frameId":frame,"worldName":"Vestra browser controller"}),
        )?;
        let context = isolated["executionContextId"]
            .as_u64()
            .ok_or("Page is not ready.")?;
        let result=self.wire.call(Some(&t.session),"Runtime.evaluate",json!({"expression":js,"contextId":context,"returnByValue":true,"awaitPromise":false,"userGesture":true,"timeout":2000}))?;
        if result.get("exceptionDetails").is_some() {
            return Err("Could not inspect this page.");
        }
        Ok(result["result"]["value"].clone())
    }
    fn scan(&mut self, t: &Tab) -> Result<Snapshot, &'static str> {
        let page = self.gated_target(t)?;
        let js = format!(
            "(()=>{{{ELEMENTS} return {{manual, elements:candidates.map(describe),headings:manual?[]:Array.from(document.querySelectorAll('h1,h2,h3')).filter(shown).slice(0,8).map(e=>norm(e.textContent))}};}})()"
        );
        let mut value = self.eval(t, &js)?;
        value["page"] = json!(page.to_string());
        let snap: Snapshot =
            serde_json::from_value(value).map_err(|_| "Could not inspect this page.")?;
        if snap.elements.len() > MAX_ELEMENTS {
            return Err("Page inspection was too large.");
        }
        Ok(snap)
    }
    pub(super) fn inspect(&mut self) -> Result<(usize, Snapshot), &'static str> {
        let t = self.selected()?;
        let snap = self.scan(&t)?;
        Ok((t.id, snap))
    }
    pub(super) fn act(
        &mut self,
        tab: usize,
        page: &Snapshot,
        element: &Element,
        action: Action,
    ) -> Result<(), &'static str> {
        if self.selected != Some(tab) {
            return Err("Tab changed. Inspect again.");
        }
        let t = self.selected()?;
        let now = self.scan(&t)?;
        if now.manual
            || now.page != page.page
            || now.elements.iter().find(|e| e.id == element.id) != Some(element)
        {
            return Err("Page or control changed. Inspect again.");
        }
        if !element.dest.is_empty() {
            let dest = network::url(&element.dest)?;
            if !self.proxy.has(&dest) {
                return Err("Destination is not an approved origin. Open its address explicitly.");
            }
            let source = network::url(&now.page)?;
            if element.tag != "A"
                && (network::origin(&source) != network::origin(&dest)
                    || dest.query().is_some()
                    || dest.fragment().is_some()
                    || likely_secret(dest.path()))
            {
                return Err(
                    "Cross-origin or sensitive form destinations must be completed manually in the visible browser.",
                );
            }
        }
        let (verb, value) = match action {
            Action::Click if element.kind == "click" => ("click", String::new()),
            Action::Fill(v) if element.kind == "field" && v.len() <= 1024 && !likely_secret(&v) => {
                ("fill", v)
            }
            _ => {
                return Err(
                    "That control or value is not supported. Enter sensitive information privately in the browser.",
                );
            }
        };
        // The check and action occur in the same synchronous JS execution.
        let expected = serde_json::to_string(element).map_err(|_| "Invalid control.")?;
        let value = serde_json::to_string(&value).map_err(|_| "Invalid input.")?;
        let url = serde_json::to_string(&page.page).map_err(|_| "Invalid page.")?;
        let js = format!(
            r#"(()=>{{{ELEMENTS}
          const expected={expected}, value={value}, target=candidates[expected.id-1];
          if(manual || location.href!=={url} || !target || JSON.stringify(describe(target,expected.id-1))!==JSON.stringify(expected)) return false;
          if("{verb}"==="click") {{ target.click(); return true; }}
          if(!target.matches("input,textarea") || sensitive(target)) return false;
          const proto=target.matches("textarea")?HTMLTextAreaElement.prototype:HTMLInputElement.prototype;
          Object.getOwnPropertyDescriptor(proto,"value").set.call(target,value);
          target.dispatchEvent(new Event("input",{{bubbles:true}}));
          target.dispatchEvent(new Event("change",{{bubbles:true}}));
          return true;
        }})()"#
        );
        if self.eval(&t, &js)?.as_bool() != Some(true) {
            return Err("Page changed or action refused. Inspect again.");
        }
        Ok(())
    }
}
impl Drop for Browser {
    fn drop(&mut self) {
        // Closing CDP is best-effort; Owned also kills this process.
        let _ = self.wire.ws.send(Message::Text(
            json!({"id":u64::MAX,"method":"Browser.close"})
                .to_string()
                .into(),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn secret_like_input_is_never_filled() {
        assert!(likely_secret("ghp_123456789"));
        assert!(likely_secret("Bearer token"));
        assert!(!likely_secret("Ordinary contact form text"));
    }
    #[test]
    fn optional_chromium_fixture() {
        if std::env::var("VESTRA_BROWSER_SMOKE").ok().as_deref() != Some("1") {
            return;
        }
        use std::{
            io::{Read, Write},
            net::TcpListener,
        };
        let l = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = l.local_addr().unwrap();
        let u = network::url(&format!("http://fixture.test:{}/", addr.port())).unwrap();
        thread::spawn(move || {
            for sock in l.incoming().flatten() {
                thread::spawn(move || {
                    let mut sock = sock;
                    let mut buf = [0u8; 8192];
                    let _ = sock.read(&mut buf);
                    let body = if String::from_utf8_lossy(&buf).starts_with("GET /login") {
                        r#"<h1>Sign in</h1><input type=password value=synthetic-secret><button>Log in</button>"#
                    } else {
                        r#"<h1>Fake form</h1><label>Display name<input name="display"></label><button type="button" onclick="document.querySelector('h1').textContent='Previewed'">Preview</button><a href="https://unapproved.example/">Other site</a>"#
                    };
                    let _ = write!(
                        sock,
                        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                });
            }
        });
        let mut b = Browser::launch(
            std::env::var_os("VESTRA_BROWSER_TEST_BINARY")
                .map(PathBuf::from)
                .or_else(find_browser)
                .expect("Chrome/Edge needed for smoke"),
            Arc::new(AtomicBool::new(false)),
            true,
        )
        .unwrap();
        let grant = Grant {
            origin: network::origin(&u),
            addr,
        };
        let one = b.open(u.clone(), grant.clone()).unwrap();
        let two = b.open(u.clone(), grant).unwrap();
        thread::sleep(Duration::from_millis(600));
        assert!(
            b.navigate(network::url("https://unapproved.example/").unwrap())
                .is_err()
        );
        b.navigate(u.join("form").unwrap()).unwrap();
        assert_ne!(one, two);
        b.use_tab(one).unwrap();
        thread::sleep(Duration::from_millis(500));
        let (tab, snap) = b.inspect().unwrap();
        let field = snap
            .elements
            .iter()
            .find(|e| e.kind == "field")
            .unwrap()
            .clone();
        b.act(tab, &snap, &field, Action::Fill("Synthetic value".into()))
            .unwrap();
        let selected = b.selected().unwrap();
        assert_eq!(
            b.eval(&selected, "document.querySelector('input').value")
                .unwrap(),
            "Synthetic value"
        );
        let (_, snap) = b.inspect().unwrap();
        let other = snap
            .elements
            .iter()
            .find(|e| e.label == "Other site")
            .unwrap()
            .clone();
        assert!(b.act(tab, &snap, &other, Action::Click).is_err());
        let preview = snap
            .elements
            .iter()
            .find(|e| e.label == "Preview")
            .unwrap()
            .clone();
        b.act(tab, &snap, &preview, Action::Click).unwrap();
        assert_eq!(
            b.eval(&selected, "document.querySelector('h1').textContent")
                .unwrap(),
            "Previewed"
        );
        let login = network::url(&format!("http://fixture.test:{}/login", addr.port())).unwrap();
        let login_id = b
            .open(
                login.clone(),
                Grant {
                    origin: network::origin(&login),
                    addr,
                },
            )
            .unwrap();
        thread::sleep(Duration::from_millis(400));
        let (tab, snap) = b.inspect().unwrap();
        assert_eq!(tab, login_id);
        assert!(snap.manual && snap.elements.is_empty() && snap.headings.is_empty());
        assert_eq!(b.tabs.len(), 3);
        b.use_tab(two).unwrap();
        let selected = b.selected().unwrap();
        assert_eq!(
            b.eval(&selected, "document.querySelector('input').value")
                .unwrap(),
            ""
        );
    }
}
