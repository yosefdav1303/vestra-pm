//! A browser window for pages that want a sign-in. The user signs in there; Vestra never types,
//! presses or opens anything in it and only reads the words the page shows. The window has a
//! profile of its own, so it knows nothing of the user's browser and forgets everything.

use super::page;
use crate::i18n::t;
use serde_json::{Value, json};
use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use url::Url;

const PREFIX: &str = "vestra-page-";

struct Window {
    child: Child,
    /// Removed together with everything the pages stored.
    folder: tempfile::TempDir,
}

static OPEN: Mutex<Option<Window>> = Mutex::new(None);

fn held() -> std::sync::MutexGuard<'static, Option<Window>> {
    OPEN.lock().unwrap_or_else(|error| error.into_inner())
}

/// Edge comes with Windows, and Chrome understands the same words.
fn browser() -> Option<PathBuf> {
    let places = [
        ("ProgramFiles(x86)", r"Microsoft\Edge\Application\msedge.exe"),
        ("ProgramFiles", r"Microsoft\Edge\Application\msedge.exe"),
        ("ProgramFiles", r"Google\Chrome\Application\chrome.exe"),
        ("ProgramFiles(x86)", r"Google\Chrome\Application\chrome.exe"),
        ("LOCALAPPDATA", r"Google\Chrome\Application\chrome.exe"),
    ];
    places.iter().find_map(|(root, rest)| Some(PathBuf::from(std::env::var_os(root)?).join(rest)).filter(|path| path.is_file()))
}

/// Shows the page in the window, which opens when there is none yet.
pub fn open(url: &Url) -> Result<(), String> {
    let failed = || t("The browser window could not be opened.").to_owned();
    let program = browser().ok_or_else(|| t("Microsoft Edge or Google Chrome is needed to open this page.").to_owned())?;
    let mut held = held();
    if held.as_mut().is_some_and(|window| window.child.try_wait().is_ok_and(|ended| ended.is_some())) {
        *held = None;
    }
    let folder = match &*held {
        Some(window) => window.folder.path().to_path_buf(),
        None => {
            sweep();
            let folder = tempfile::Builder::new().prefix(PREFIX).tempdir().map_err(|_| failed())?;
            let path = folder.path().to_path_buf();
            let child = start(&program, &path, url).map_err(|_| failed())?;
            *held = Some(Window { child, folder });
            return Ok(());
        }
    };
    // The running browser takes the page over from this second start.
    start(&program, &folder, url).map(|_| ()).map_err(|_| failed())
}

fn start(program: &PathBuf, folder: &Path, url: &Url) -> io::Result<Child> {
    let mut command = Command::new(program);
    crate::acp::quiet(&mut command);
    let private = if program.ends_with("msedge.exe") { "--inprivate" } else { "--incognito" };
    let child = command
        .arg(format!("--user-data-dir={}", folder.display()))
        .args(["--remote-debugging-port=0", "--no-first-run", "--no-default-browser-check", "--disable-sync"])
        .args(["--disable-extensions", "--window-size=1100,800", "--new-window", private, url.as_str()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    crate::acp::adopt(&child);
    Ok(child)
}

/// Folders that stayed behind when Vestra ended while a window was open. One whose browser
/// still answers, or has only just started, belongs to another Vestra.
pub fn sweep() {
    for entry in std::fs::read_dir(std::env::temp_dir()).into_iter().flatten().flatten() {
        if !entry.file_name().to_string_lossy().starts_with(PREFIX) {
            continue;
        }
        let told = std::fs::read_to_string(entry.path().join("DevToolsActivePort")).ok();
        let used = match told.and_then(|text| text.lines().next()?.trim().parse::<u16>().ok()) {
            Some(port) => TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_millis(300)).is_ok(),
            None => {
                let made = entry.metadata().and_then(|about| about.modified()).ok();
                made.and_then(|at| at.elapsed().ok()).is_none_or(|age| age < Duration::from_secs(60))
            }
        };
        if !used {
            std::fs::remove_dir_all(entry.path()).ok();
        }
    }
}

/// Ends the window and forgets what its pages stored, in the background. Whoever quits waits
/// for it.
pub fn close() -> Option<JoinHandle<()>> {
    let Window { mut child, folder } = held().take()?;
    let end = move || {
        child.kill().ok();
        child.wait().ok();
        clear(folder.path());
    };
    std::thread::Builder::new().name("page-window".into()).spawn(end).ok()
}

/// Puts a stand-in for the browser in place of the window.
#[cfg(test)]
pub(super) fn pretend(child: Child) -> PathBuf {
    let folder = tempfile::Builder::new().prefix(PREFIX).tempdir().unwrap();
    let path = folder.path().to_path_buf();
    *held() = Some(Window { child, folder });
    path
}

/// Removes the folder. The helpers of a browser hold their files a moment longer than it lives.
pub(super) fn clear(folder: &Path) {
    for _ in 0..30 {
        match std::fs::remove_dir_all(folder) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => std::thread::sleep(Duration::from_millis(100)),
            _ => return,
        }
    }
}

/// The words on the page of this host, when the window shows one.
pub(super) fn text(host: &str) -> Option<Result<String, String>> {
    let folder = {
        let mut held = held();
        let window = held.as_mut()?;
        if window.child.try_wait().is_ok_and(|ended| ended.is_some()) {
            *held = None;
            return None;
        }
        window.folder.path().to_path_buf()
    };
    let port = port(&folder)?;
    let path = shown(port, host)?;
    let found = evaluate(port, &path, WORDS).ok().and_then(|value| serde_json::from_str::<Value>(value.as_str()?).ok());
    let Some(found) = found else {
        return Some(Err(t("The page in the window could not be read. Load it again there, then ask once more.").to_owned()));
    };
    let read = |name: &str| found[name].as_str().unwrap_or_default().to_owned();
    let note = if found["locked"] == json!(true) { "(The page still shows a sign-in form.) " } else { "" };
    Some(Ok(page::told(&read("address"), &format!("{note}{}", read("title")), &read("text"))))
}

/// The browser writes its port into its folder once it is ready.
fn port(folder: &Path) -> Option<u16> {
    let until = Instant::now() + Duration::from_secs(8);
    loop {
        let text = std::fs::read_to_string(folder.join("DevToolsActivePort")).unwrap_or_default();
        if let Some(port) = text.lines().next().and_then(|line| line.trim().parse().ok()) {
            return Some(port);
        }
        if Instant::now() > until {
            return None;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Where the page of this host is reached, the one used last first.
fn shown(port: u16, host: &str) -> Option<String> {
    let agent = ureq::AgentBuilder::new().try_proxy_from_env(false).timeout(Duration::from_secs(4)).build();
    let list = agent.get(&format!("http://127.0.0.1:{port}/json/list")).call().ok()?.into_string().ok()?;
    let list: Vec<Value> = serde_json::from_str(&list).ok()?;
    let name = |address: &str| Url::parse(address).ok().and_then(|url| url.host_str().map(str::to_owned));
    let wanted = name(&format!("http://{host}"))?;
    let page = list.iter().find(|page| {
        page["type"] == json!("page") && page["url"].as_str().and_then(name).as_ref() == Some(&wanted)
    })?;
    let address = Url::parse(page["webSocketDebuggerUrl"].as_str()?).ok()?;
    Some(address.path().to_owned())
}

/// What the page shows, also inside its frames. What stands in its fields is never read.
const WORDS: &str = r#"(() => {
  const said = []; let locked = false;
  const walk = (page, depth) => {
    if (!page || depth > 4) return;
    for (const field of page.querySelectorAll('input[type=password]')) {
      const box = field.getBoundingClientRect();
      if (box.width > 0 && box.height > 0) locked = true;
    }
    if (page.body) said.push(page.body.innerText);
    for (const frame of page.querySelectorAll('iframe,frame')) {
      try { walk(frame.contentDocument, depth + 1) } catch {}
    }
  };
  walk(document, 0);
  return JSON.stringify({ address: location.origin + location.pathname, title: document.title, text: said.join('\n').slice(0, 60000), locked });
})()"#;

pub(super) fn evaluate(port: u16, path: &str, script: &str) -> io::Result<Value> {
    let bad = || io::Error::from(io::ErrorKind::InvalidData);
    let mut stream = TcpStream::connect(("127.0.0.1", port))?;
    stream.set_read_timeout(Some(Duration::from_secs(6)))?;
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dmVzdHJhLXJlYWRzLWl0IQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
    )?;
    let mut head = Vec::new();
    let mut byte = [0];
    while !head.ends_with(b"\r\n\r\n") {
        stream.read_exact(&mut byte)?;
        head.push(byte[0]);
        if head.len() > 8_192 {
            return Err(bad());
        }
    }
    if !head.starts_with(b"HTTP/1.1 101") {
        return Err(bad());
    }
    let ask = json!({"id": 1, "method": "Runtime.evaluate", "params": {"expression": script, "returnByValue": true}});
    stream.write_all(&frame(ask.to_string().as_bytes()))?;
    loop {
        let told: Value = serde_json::from_slice(&message(&mut stream)?).map_err(|_| bad())?;
        if told["id"] == json!(1) {
            return Ok(told["result"]["result"]["value"].clone());
        }
    }
}

/// One text message of a web socket, as a client sends it.
pub(super) fn frame(text: &[u8]) -> Vec<u8> {
    const MASK: [u8; 4] = [0x3a, 0x91, 0x5c, 0xe7];
    let mut out = vec![0x81];
    match text.len() {
        n @ 0..126 => out.push(0x80 | n as u8),
        n @ 126..65_536 => {
            out.push(0x80 | 126);
            out.extend((n as u16).to_be_bytes());
        }
        n => {
            out.push(0x80 | 127);
            out.extend((n as u64).to_be_bytes());
        }
    }
    out.extend(MASK);
    out.extend(text.iter().zip(MASK.iter().cycle()).map(|(byte, mask)| byte ^ mask));
    out
}

/// The next whole message, put together from its parts.
pub(super) fn message(stream: &mut impl Read) -> io::Result<Vec<u8>> {
    let mut whole = Vec::new();
    loop {
        let mut head = [0; 2];
        stream.read_exact(&mut head)?;
        let size = match head[1] & 0x7f {
            126 => {
                let mut size = [0; 2];
                stream.read_exact(&mut size)?;
                u64::from(u16::from_be_bytes(size))
            }
            127 => {
                let mut size = [0; 8];
                stream.read_exact(&mut size)?;
                u64::from_be_bytes(size)
            }
            size => u64::from(size),
        };
        if size > 4 * 1024 * 1024 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut part = vec![0; size as usize];
        stream.read_exact(&mut part)?;
        match head[0] & 0x0f {
            0..=2 => whole.extend(part),
            8 => return Err(io::ErrorKind::ConnectionAborted.into()),
            // A ping or pong between the parts says nothing.
            _ => continue,
        }
        if head[0] & 0x80 != 0 {
            return Ok(whole);
        }
    }
}
