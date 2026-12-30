//! Disposable loopback fixture protocol for #366. No file paths, HTTP, LAN/WAN, account,
//! provider, tool dispatch, or persistent media. Only an explicitly paired local fixture.
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    io::{Cursor, Read, Write},
    net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

const CHALLENGE_TTL: Duration = Duration::from_secs(600);
const GRANT_TTL: Duration = Duration::from_secs(1800);
pub(super) const REVIEW_TTL: Duration = Duration::from_secs(300);
const MAX_ATTEMPTS: u8 = 5;
const MAX_IMAGE: usize = 512 * 1024;
const MAX_AUDIO: usize = 960_044; // only 16 kHz, mono, 16 bit PCM, at most 30 seconds
const MAX_FRAME: usize = 1_300_000;
const MAX_SEEN: usize = 64;
const FRAME_DEADLINE: Duration = Duration::from_secs(3);
pub(super) const MAX_TITLE: usize = 64;
pub(super) const MAX_BODY: usize = 96;

pub(super) fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn random_hex() -> Result<String, String> {
    let mut b = [0u8; 32];
    getrandom::fill(&mut b).map_err(|_| "Pairing unavailable".to_owned())?;
    Ok(b.iter().map(|b| format!("{b:02x}")).collect())
}
fn random_code() -> Result<String, String> {
    loop {
        let mut b = [0u8; 4];
        getrandom::fill(&mut b).map_err(|_| "Pairing unavailable".to_owned())?;
        let n = u32::from_le_bytes(b);
        if n < 4_294_000_000 {
            return Ok(format!("{:06}", n % 1_000_000));
        }
    }
}
fn secret_eq(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |diff, (a, b)| diff | (a ^ b))
            == 0
}
pub(super) fn ident(id: &str, max: usize) -> bool {
    !id.is_empty()
        && id.len() <= max
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}
pub(super) fn literal(value: &str) -> String {
    use std::fmt::Write;
    let json = serde_json::to_string(value).expect("string serialization");
    let mut out = String::new();
    for c in json.chars() {
        if c.is_ascii() {
            out.push(c)
        } else {
            for u in c.encode_utf16(&mut [0u16; 2]) {
                let _ = write!(out, "\\u{u:04x}");
            }
        }
    }
    out
}
fn bounded_text(s: &str, max: usize) -> bool {
    if s.is_empty() || s.trim().is_empty() || s.len() > max || s.lines().count() > 8 {
        return false;
    }
    let shown = literal(s);
    shown.len()<=2*max+2&&shown.split_whitespace().all(|w|w.len()<=52)&&s.split_whitespace().all(|w|w.chars().count()<=24)&&s.chars().all(|c|(!c.is_control()||matches!(c,'\n'|'\t'))&&!matches!(c,'\u{200b}'..='\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2060}'..='\u{206f}'|'\u{feff}'))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Role {
    Owner,
    Member,
}
impl Role {
    pub fn word(self) -> &'static str {
        match self {
            Self::Owner => "owner",
            Self::Member => "member",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Owner => "Owner",
            Self::Member => "Member",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Kind {
    Task,
    Note,
}
impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Self::Task => "task",
            Self::Note => "note",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Task => "Create task",
            Self::Note => "Create note",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Format {
    Png,
    Jpeg,
    Wav,
}
impl Format {
    pub fn word(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpeg",
            Self::Wav => "wav",
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Draft {
    pub kind: Kind,
    pub title: String,
    pub body: String,
}
impl Draft {
    fn valid(&self, role: Role) -> bool {
        (role == Role::Owner || self.kind == Kind::Task)
            && self.title.trim() == self.title
            && bounded_text(&self.title, MAX_TITLE)
            && bounded_text(&self.body, MAX_BODY)
    }
}
#[derive(Clone, Debug, Serialize)]
pub(super) struct Media {
    pub format: Format,
    pub bytes: usize,
    pub digest: String,
    pub dimensions: Option<(u32, u32)>,
    pub duration_ms: Option<u32>,
}
fn validate_media(format: Format, encoded: &str) -> Option<Media> {
    let max = if format == Format::Wav {
        MAX_AUDIO
    } else {
        MAX_IMAGE
    };
    if encoded.len() > 4 * max.div_ceil(3) || encoded.is_empty() {
        return None;
    }
    let bytes = STANDARD.decode(encoded).ok()?;
    if bytes.is_empty() || bytes.len() > max {
        return None;
    }
    let digest = sha(&bytes);
    let size = bytes.len();
    let (dimensions, duration_ms) = match format {
        Format::Png | Format::Jpeg => {
            let kind = match format {
                Format::Png
                    if bytes.starts_with(b"\x89PNG\r\n\x1a\n")
                        && bytes.ends_with(b"\x00\x00\x00\x00IEND\xaeB`\x82") =>
                {
                    image::ImageFormat::Png
                }
                Format::Jpeg
                    if bytes.starts_with(&[0xff, 0xd8]) && bytes.ends_with(&[0xff, 0xd9]) =>
                {
                    image::ImageFormat::Jpeg
                }
                _ => return None,
            };
            let (w, h) = image::ImageReader::with_format(Cursor::new(&bytes), kind)
                .into_dimensions()
                .ok()?;
            if w == 0 || h == 0 || w > 1024 || h > 1024 {
                return None;
            }
            let mut reader = image::ImageReader::with_format(Cursor::new(&bytes), kind);
            let mut limits = image::Limits::default();
            limits.max_image_width = Some(1024);
            limits.max_image_height = Some(1024);
            limits.max_alloc = Some(16 * 1024 * 1024);
            reader.limits(limits);
            let bitmap = reader.decode().ok()?;
            if bitmap.width() != w || bitmap.height() != h {
                return None;
            }
            // Decode validates the declared format. Neither pixels nor original bytes escape here.
            (Some((w, h)), None)
        }
        Format::Wav => {
            let le16 = |at: usize| {
                u16::from_le_bytes(bytes[at..at + 2].try_into().expect("checked header"))
            };
            let le32 = |at: usize| {
                u32::from_le_bytes(bytes[at..at + 4].try_into().expect("checked header"))
            };
            if bytes.len() < 46
                || &bytes[0..4] != b"RIFF"
                || &bytes[8..16] != b"WAVEfmt "
                || le32(4) as usize != bytes.len() - 8
                || le32(16) != 16
                || le16(20) != 1
                || le16(22) != 1
                || le32(24) != 16000
                || le32(28) != 32000
                || le16(32) != 2
                || le16(34) != 16
                || &bytes[36..40] != b"data"
            {
                return None;
            }
            let n = le32(40) as usize;
            if n == 0 || n > 960_000 || n % 2 != 0 || n + 44 != bytes.len() {
                return None;
            }
            (None, Some((n as u32 * 1000) / 32_000))
        }
    };
    // Only type/size/hash/dimensions or duration survive validation; no raw media saved or sent.
    Some(Media {
        format,
        bytes: size,
        digest,
        dimensions,
        duration_ms,
    })
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum Request {
    Pair {
        nonce: String,
        code: String,
        device: String,
        role: Role,
    },
    Upload {
        token: String,
        device: String,
        role: Role,
        id: String,
        format: Format,
        bytes_base64: String,
        draft: Draft,
    },
}
#[derive(Clone)]
pub(super) struct Challenge {
    pub nonce: String,
    pub code: String,
    pub device: String,
    pub role: Role,
    expires: Instant,
    attempts: u8,
}
impl Challenge {
    fn live(&self) -> bool {
        Instant::now() < self.expires && self.attempts < MAX_ATTEMPTS
    }
}
struct Grant {
    token: String,
    session: String,
    device: String,
    role: Role,
    expires: Instant,
}
impl Grant {
    fn live(&self) -> bool {
        Instant::now() < self.expires
    }
}
#[derive(Clone, Debug, Serialize)]
pub(super) struct Offer {
    pub binding: String,
    pub principal: String,
    pub device_scope: String,
    pub message: String,
    pub session: String,
    pub device: String,
    pub role: Role,
    pub media: Media,
    pub draft: Draft,
    #[serde(skip)]
    pub expires: Instant,
}
impl Offer {
    pub fn action(&self) -> String {
        sha(&serde_json::to_vec(self).expect("fixed offer serialization"))
    }
}
struct Gate {
    binding: String,
    principal: String,
    device_scope: String,
    challenge: Option<Challenge>,
    grant: Option<Grant>,
    seen: HashSet<String>,
    inbox: Option<Offer>,
    waiting: bool,
    closed: bool,
}
impl Gate {
    fn new(
        binding: String,
        principal: String,
        device_scope: String,
        device: String,
        role: Role,
    ) -> Result<Self, String> {
        Ok(Self {
            binding,
            principal,
            device_scope,
            challenge: Some(Challenge {
                nonce: random_hex()?,
                code: random_code()?,
                device,
                role,
                expires: Instant::now() + CHALLENGE_TTL,
                attempts: 0,
            }),
            grant: None,
            seen: HashSet::new(),
            inbox: None,
            waiting: false,
            closed: false,
        })
    }
    fn pair(&mut self, nonce: &str, code: &str, device: &str, role: Role) -> Option<String> {
        if self.closed || self.grant.is_some() {
            return None;
        }
        let c = self.challenge.as_mut()?;
        if !c.live() {
            return None;
        }
        c.attempts += 1;
        if !secret_eq(nonce, &c.nonce)
            || !secret_eq(code, &c.code)
            || device != c.device
            || role != c.role
        {
            return None;
        }
        let token = random_hex().ok()?;
        let session = sha(token.as_bytes());
        self.grant = Some(Grant {
            token: token.clone(),
            session,
            device: device.into(),
            role,
            expires: Instant::now() + GRANT_TTL,
        });
        self.challenge = None;
        Some(token)
    }
    fn admit(
        &self,
        token: &str,
        device: &str,
        role: Role,
        id: &str,
        draft: &Draft,
    ) -> Option<String> {
        let g = self.grant.as_ref()?;
        if self.closed
            || !g.live()
            || self.waiting
            || self.seen.len() >= MAX_SEEN
            || self.seen.contains(id)
            || !ident(id, 64)
            || device != g.device
            || role != g.role
            || !secret_eq(token, &g.token)
            || !draft.valid(role)
        {
            return None;
        }
        Some(g.session.clone())
    }
    fn upload(
        &mut self,
        token: &str,
        device: &str,
        role: Role,
        id: &str,
        draft: Draft,
        media: Media,
        session: &str,
    ) -> bool {
        if self.admit(token, device, role, id, &draft).as_deref() != Some(session) {
            return false;
        }
        self.seen.insert(id.into());
        self.waiting = true;
        let expires =
            (Instant::now() + REVIEW_TTL).min(self.grant.as_ref().expect("admitted").expires);
        self.inbox = Some(Offer {
            binding: self.binding.clone(),
            principal: self.principal.clone(),
            device_scope: self.device_scope.clone(),
            message: sha(id.as_bytes()),
            session: session.into(),
            device: device.into(),
            role,
            media,
            draft,
            expires,
        });
        true
    }
    fn live_offer(&self, o: &Offer) -> bool {
        !self.closed
            && self.waiting
            && o.binding == self.binding
            && o.principal == self.principal
            && o.device_scope == self.device_scope
            && Instant::now() < o.expires
            && self.grant.as_ref().is_some_and(|g| {
                g.live() && g.session == o.session && g.device == o.device && g.role == o.role
            })
    }
    fn close(&mut self) {
        self.closed = true;
        self.challenge = None;
        self.grant = None;
        self.inbox = None;
        self.waiting = false;
        self.seen.clear();
    }
}

pub(super) struct Service {
    gate: Arc<Mutex<Gate>>,
    stop: Arc<AtomicBool>,
    pub port: u16,
    _thread: thread::JoinHandle<()>,
}
impl Service {
    pub fn start(
        binding: String,
        principal: String,
        device_scope: String,
        device: String,
        role: Role,
    ) -> Result<Self, String> {
        if !ident(&device, 32) {
            return Err("Invalid fixture device ID".into());
        }
        // The caller cannot provide an interface, port, or address. This is never LAN/WAN.
        let listener = TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0))
            .map_err(|_| "Pairing unavailable".to_owned())?;
        listener
            .set_nonblocking(true)
            .map_err(|_| "Pairing unavailable".to_owned())?;
        let port = listener
            .local_addr()
            .map_err(|_| "Pairing unavailable".to_owned())?
            .port();
        let gate = Arc::new(Mutex::new(Gate::new(
            binding,
            principal,
            device_scope,
            device,
            role,
        )?));
        let stop = Arc::new(AtomicBool::new(false));
        let g = gate.clone();
        let gone = stop.clone();
        let thread = thread::Builder::new()
            .name("vestra-loopback-capture-fixture".into())
            .spawn(move || {
                while !gone.load(Ordering::Acquire) {
                    match listener.accept() {
                        Ok((mut stream, peer)) if peer.ip().is_loopback() => {
                            let result = read_frame(&mut stream, &gone)
                                .and_then(|req| handle(req, &g, &gone))
                                .unwrap_or_else(|| json!({"ok":false,"error":"denied"}));
                            if !gone.load(Ordering::Acquire) {
                                let _ = write_frame(&mut stream, &result);
                            }
                            super::focus::wake_windows();
                        }
                        Ok(_) => {}
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(20))
                        }
                        Err(_) => break,
                    }
                }
                if let Ok(mut g) = g.lock() {
                    g.close();
                }
                super::focus::wake_windows();
            })
            .map_err(|_| "Pairing unavailable".to_owned())?;
        Ok(Self {
            gate,
            stop,
            port,
            _thread: thread,
        })
    }
    pub fn challenge(&self) -> Option<Challenge> {
        self.gate
            .lock()
            .ok()?
            .challenge
            .as_ref()
            .filter(|c| c.live())
            .cloned()
    }
    pub fn paired(&self) -> bool {
        self.gate
            .lock()
            .ok()
            .is_some_and(|g| !g.closed && g.grant.as_ref().is_some_and(Grant::live))
    }
    pub fn living(&self) -> bool {
        self.challenge().is_some() || self.paired()
    }
    pub fn take(&self) -> Option<Offer> {
        self.gate.lock().ok()?.inbox.take()
    }
    pub fn live(&self, o: &Offer) -> bool {
        self.gate.lock().ok().is_some_and(|g| g.live_offer(o))
    }
    pub fn consuming<T>(&self, o: &Offer, f: impl FnOnce() -> T) -> Option<T> {
        let g = self.gate.lock().ok()?;
        if g.live_offer(o) && !self.stop.load(Ordering::Acquire) {
            Some(f())
        } else {
            None
        }
    }
    pub fn finish(&self) {
        if let Ok(mut g) = self.gate.lock() {
            g.inbox = None;
            g.waiting = false;
        }
    }
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Release);
        if let Ok(mut g) = self.gate.lock() {
            g.close();
        }
    }
    pub fn descriptor(&self, c: &Challenge) -> String {
        format!(
            "vestra-capture-fixture://127.0.0.1:{}/pair?nonce={}&device={}&role={}",
            self.port,
            c.nonce,
            c.device,
            c.role.word()
        )
    }
    #[cfg(test)]
    pub fn expire_challenge(&self) {
        if let Ok(mut g) = self.gate.lock() {
            if let Some(c) = g.challenge.as_mut() {
                c.expires = Instant::now() - Duration::from_millis(1);
            }
        }
    }
}
impl Drop for Service {
    fn drop(&mut self) {
        self.stop();
    }
}
fn read_deadline(
    stream: &mut TcpStream,
    mut buf: &mut [u8],
    until: Instant,
    stop: &AtomicBool,
) -> Option<()> {
    while !buf.is_empty() {
        if stop.load(Ordering::Acquire) || Instant::now() >= until {
            return None;
        }
        let remaining = until
            .saturating_duration_since(Instant::now())
            .min(Duration::from_millis(150));
        if remaining.is_zero() {
            return None;
        }
        stream.set_read_timeout(Some(remaining)).ok()?;
        match stream.read(buf) {
            Ok(0) => return None,
            Ok(n) => buf = &mut buf[n..],
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock
                        | std::io::ErrorKind::TimedOut
                        | std::io::ErrorKind::Interrupted
                ) => {}
            Err(_) => return None,
        }
    }
    Some(())
}
fn read_frame(stream: &mut TcpStream, stop: &AtomicBool) -> Option<Request> {
    let until = Instant::now() + FRAME_DEADLINE;
    let mut size = [0u8; 4];
    read_deadline(stream, &mut size, until, stop)?;
    let n = u32::from_be_bytes(size) as usize;
    if n == 0 || n > MAX_FRAME {
        return None;
    }
    let mut bytes = vec![0; n];
    read_deadline(stream, &mut bytes, until, stop)?;
    serde_json::from_slice(&bytes).ok()
}
fn write_frame(stream: &mut TcpStream, value: &Value) -> std::io::Result<()> {
    let bytes = serde_json::to_vec(value)?;
    stream.set_write_timeout(Some(Duration::from_millis(250)))?;
    stream.write_all(&(bytes.len() as u32).to_be_bytes())?;
    stream.write_all(&bytes)
}
fn handle(request: Request, gate: &Mutex<Gate>, stop: &AtomicBool) -> Option<Value> {
    if stop.load(Ordering::Acquire) {
        return None;
    }
    match request {
        Request::Pair {
            nonce,
            code,
            device,
            role,
        } => {
            let token = gate.lock().ok()?.pair(&nonce, &code, &device, role)?;
            Some(json!({"ok":true,"state":"paired_fixture_only","token":token}))
        }
        Request::Upload {
            token,
            device,
            role,
            id,
            format,
            bytes_base64,
            draft,
        } => {
            // Authenticate + role and draft scope before any media decoding. Validate outside
            // mutex, then recheck the very same grant before admitting one volatile proposal.
            let session = gate
                .lock()
                .ok()?
                .admit(&token, &device, role, &id, &draft)?;
            let media = validate_media(format, &bytes_base64)?;
            let digest = media.digest.clone();
            if stop.load(Ordering::Acquire)
                || !gate
                    .lock()
                    .ok()?
                    .upload(&token, &device, role, &id, draft, media, &session)
            {
                return None;
            }
            Some(json!({"ok":true,"state":"volatile_received_not_saved","source_sha256":digest}))
        }
    }
}
