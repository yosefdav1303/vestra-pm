//! Shared, opt-in Google Workspace OAuth. Only this host handles credentials.
//! Provider registration and real consent are outside this test-only integration.
use super::{bot_view, parts::{Look, btn, face}};
use crate::{App, i18n::t};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use rune::{El, Tx, col, row, spacer, text};
use rune_kit::Kit;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{Arc, atomic::{AtomicBool, Ordering}, mpsc::{self, Receiver, TryRecvError}},
    time::{Duration, Instant},
};
use url::Url;

const AUTH: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const TOKEN: &str = "https://oauth2.googleapis.com/token";
const REVOKE: &str = "https://oauth2.googleapis.com/revoke";
const PROFILE: &str = "https://gmail.googleapis.com/gmail/v1/users/me/profile";
const CALENDAR_CHECK: &str = "https://www.googleapis.com/calendar/v3/calendars/primary/events?maxResults=1";
const GMAIL_SCOPE: &str = "https://www.googleapis.com/auth/gmail.readonly";
const CALENDAR_SCOPE: &str = "https://www.googleapis.com/auth/calendar.events.readonly";
const PATH: &str = "/vestra/oauth/google";
const SETTING: &str = "native.connector.oauth.google.optin.v1";
const SERVICE: &str = if cfg!(feature = "dev-install") {
    "Vestra PM dev Google Workspace OAuth"
} else {
    "Vestra PM Google Workspace OAuth"
};
const RECONNECT: &str = "Google authorization expired or was rejected. Reconnect in Settings.";
const NETWORK: &str = "Google could not be reached. Try again later.";
const NOT_CONNECTED: &str = "Connect Google Workspace in Settings first.";
const NOT_CONFIGURED: &str = "OAuth is not configured for this connector in this build.";
const BAD: &str = "Google returned an invalid or unapproved authorization response.";
const MISSING_CONSENT: &str = "Both Google read permissions are required. Reconnect to grant Gmail and Calendar.";
const STORAGE: &str = "Credential store is unavailable.";
const CANCEL: &str = "Sign-in cancelled.";
const TIMEOUT: &str = "Sign-in timed out. Try again.";
const STALE: &str = "Google connection changed. Connector result discarded.";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Fault { Network, Expired, MissingConsent, Bad, Storage, Cancel, Timeout }
impl Fault {
    fn text(self) -> &'static str {
        match self {
            Self::Network => NETWORK, Self::Expired => RECONNECT, Self::MissingConsent => MISSING_CONSENT,
            Self::Bad => BAD, Self::Storage => STORAGE,
            Self::Cancel => CANCEL, Self::Timeout => TIMEOUT,
        }
    }
}

fn client() -> Option<&'static str> {
    if cfg!(test) { return None; }
    let id = option_env!("VESTRA_GOOGLE_OAUTH_CLIENT_ID")?;
    (!id.is_empty() && id.len() <= 256 && id.ends_with(".apps.googleusercontent.com")
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_')))
        .then_some(id)
}

fn root_key(root: &Path) -> Option<String> {
    let exact = std::fs::canonicalize(root).ok()?;
    let mut hasher = Sha256::new();
    hasher.update(b"vestra/google-workspace/oauth/v1\0");
    hasher.update(exact.as_os_str().as_encoded_bytes());
    Some(format!("{:x}", hasher.finalize()))
}
fn now() -> i64 { chrono::Utc::now().timestamp() }
fn nonce() -> Result<String, Fault> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|_| Fault::Bad)?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}
fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}
fn same_state(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |v, (x, y)| v | (x ^ y)) == 0
}
fn valid_token(value: &str) -> bool {
    !value.is_empty() && value.len() <= 8192 && value.bytes().all(|b| b.is_ascii_graphic())
}
fn valid_account(value: &str) -> bool {
    value.len() <= 254 && value.contains('@') && !value.starts_with('@') && !value.ends_with('@')
        && value.chars().all(|c| !c.is_control() && !c.is_whitespace())
}
fn scope() -> String { format!("{GMAIL_SCOPE} {CALENDAR_SCOPE}") }
fn exact_scopes(value: &str) -> bool {
    let scopes: Vec<_> = value.split_ascii_whitespace().collect();
    scopes.len() == 2 && scopes.contains(&GMAIL_SCOPE) && scopes.contains(&CALENDAR_SCOPE)
}

// Credentials deliberately have no Debug implementation. Only the credential store serializes
// these fields, never the app database, trace, tool output, assistant prompt, or backup.
#[derive(Serialize, Deserialize)]
struct Credential {
    client: String,
    root: String,
    account: String,
    scopes: String,
    access: String,
    refresh: String,
    expires: i64,
}
impl Credential {
    fn usable(&self, id: &str, key: &str) -> bool {
        self.client == id && self.root == key && valid_account(&self.account)
            && exact_scopes(&self.scopes) && valid_token(&self.access)
            && valid_token(&self.refresh) && self.expires > 0
    }
}
#[derive(Serialize, Deserialize)]
enum Stored {
    Credential(Credential),
    Relogin { client: String, root: String, account: String },
}

fn entry(key: &str) -> Result<keyring::Entry, Fault> {
    keyring::Entry::new(SERVICE, key).map_err(|_| Fault::Storage)
}
fn load(key: &str) -> Result<Option<Stored>, Fault> {
    if cfg!(test) { return Ok(None); }
    match entry(key)?.get_password() {
        Ok(s) if s.len() <= 32_768 => serde_json::from_str(&s).map(Some).map_err(|_| Fault::Storage),
        Ok(_) => Err(Fault::Storage),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(_) => Err(Fault::Storage),
    }
}
fn save(key: &str, record: &Stored) -> Result<(), Fault> {
    if cfg!(test) { return Err(Fault::Storage); }
    write_entry(key, record)
}
fn write_entry(key: &str, record: &Stored) -> Result<(), Fault> {
    let json = serde_json::to_string(record).map_err(|_| Fault::Storage)?;
    entry(key)?.set_password(&json).map_err(|_| Fault::Storage)
}
fn forget(key: &str) -> Result<(), Fault> {
    if cfg!(test) { return Err(Fault::Storage); }
    delete_entry(key)
}
fn delete_entry(key: &str) -> Result<(), Fault> {
    match entry(key)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(_) => Err(Fault::Storage),
    }
}

type Form = Vec<(&'static str, String)>;
fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().redirects(0).timeout(Duration::from_secs(20))
        .timeout_connect(Duration::from_secs(8)).timeout_read(Duration::from_secs(12))
        .timeout_write(Duration::from_secs(8)).build()
}
fn response_json(response: ureq::Response, limit: u64) -> Result<Value, Fault> {
    let mut bytes = Vec::new();
    response.into_reader().take(limit + 1).read_to_end(&mut bytes).map_err(|_| Fault::Network)?;
    if bytes.len() as u64 > limit { return Err(Fault::Bad); }
    serde_json::from_slice(&bytes).map_err(|_| Fault::Bad)
}
fn post(form: &[(&str, String)]) -> Result<Value, Fault> {
    let wire: Vec<_> = form.iter().map(|(k, v)| (*k, v.as_str())).collect();
    match agent().post(TOKEN).set("Accept", "application/json").send_form(&wire) {
        Ok(r) if r.status() == 200 => response_json(r, 128_000),
        Err(ureq::Error::Status(400, r)) => {
            let value = response_json(r, 32_000)?;
            if value["error"].as_str() == Some("invalid_grant") { Err(Fault::Expired) } else { Err(Fault::Bad) }
        }
        Err(ureq::Error::Status(401 | 403, _)) => Err(Fault::Bad),
        Err(ureq::Error::Status(429 | 500..=599, _)) => Err(Fault::Network),
        Err(ureq::Error::Transport(_)) => Err(Fault::Network),
        _ => Err(Fault::Bad),
    }
}
fn check_get(url: &str, access: &str) -> Result<Value, Fault> {
    if ![PROFILE, CALENDAR_CHECK].contains(&url) || !valid_token(access) { return Err(Fault::Bad); }
    match agent().get(url).set("Authorization", &format!("Bearer {access}"))
        .set("Accept", "application/json").call() {
        Ok(r) if r.status() == 200 => response_json(r, 1_000_000),
        Err(ureq::Error::Status(401, _)) => Err(Fault::Expired),
        Err(ureq::Error::Status(429 | 500..=599, _)) | Err(ureq::Error::Transport(_)) => Err(Fault::Network),
        _ => Err(Fault::Bad),
    }
}
fn account_with(access: &str, mut get: impl FnMut(&str, &str) -> Result<Value, Fault>) -> Result<String, Fault> {
    let gmail = get(PROFILE, access)?;
    let email = gmail["emailAddress"].as_str().filter(|a| valid_account(a)).ok_or(Fault::Bad)?;
    let calendar = get(CALENDAR_CHECK, access)?;
    if !calendar["items"].is_array() { return Err(Fault::Bad); }
    Ok(email.to_owned())
}
fn token_response(
    id: &str, key: &str, value: &Value, prior: Option<&Credential>, at: i64,
    mut identity: impl FnMut(&str) -> Result<String, Fault>,
) -> Result<Credential, Fault> {
    if value.get("error").is_some() { return Err(Fault::Bad); }
    if prior.is_some_and(|v| !v.usable(id, key)) { return Err(Fault::Expired); }
    if !value["token_type"].as_str().is_some_and(|v| v.eq_ignore_ascii_case("Bearer")) {
        return Err(Fault::Bad);
    }
    let access = value["access_token"].as_str().filter(|v| valid_token(v)).ok_or(Fault::Bad)?;
    let refresh = match value.get("refresh_token") {
        Some(v) => v.as_str().filter(|v| valid_token(v)).ok_or(Fault::Bad)?,
        None => prior.map(|v| v.refresh.as_str()).ok_or(Fault::Bad)?,
    };
    let granted = match value.get("scope") {
        Some(v) => {
            let v = v.as_str().ok_or(Fault::Bad)?;
            if !exact_scopes(v) {
                let granted: Vec<_> = v.split_ascii_whitespace().collect();
                if granted.iter().all(|s| matches!(*s, GMAIL_SCOPE | CALENDAR_SCOPE)) {
                    return Err(Fault::MissingConsent);
                }
                return Err(Fault::Bad);
            }
            v
        }
        None => prior.map(|v| v.scopes.as_str()).ok_or(Fault::MissingConsent)?,
    };
    let expires = value["expires_in"].as_i64().filter(|n| *n > 0 && *n <= 86_400).ok_or(Fault::Bad)?;
    let account = identity(access)?;
    if !valid_account(&account) || prior.is_some_and(|v| v.account != account) {
        return Err(Fault::Bad);
    }
    Ok(Credential { client: id.into(), root: key.into(), account, scopes: granted.into(),
        access: access.into(), refresh: refresh.into(), expires: at.checked_add(expires).ok_or(Fault::Bad)? })
}
fn refresh_with(
    id: &str, key: &str, prior: &Credential, at: i64,
    send: impl FnOnce(&[(&str, String)]) -> Result<Value, Fault>,
    identity: impl FnMut(&str) -> Result<String, Fault>,
) -> Result<Credential, Fault> {
    if !prior.usable(id, key) { return Err(Fault::Expired); }
    let form: Form = vec![("client_id", id.into()), ("grant_type", "refresh_token".into()),
        ("refresh_token", prior.refresh.clone())];
    token_response(id, key, &send(&form)?, Some(prior), at, identity)
}
fn guarded<T>(cancel: &AtomicBool, call: impl FnOnce() -> Result<T, Fault>) -> Result<T, Fault> {
    if cancel.load(Ordering::Acquire) { return Err(Fault::Cancel); }
    let result = call();
    if cancel.load(Ordering::Acquire) { return Err(Fault::Cancel); }
    result
}
fn refresh(id: &str, key: &str, prior: &Credential, cancel: &AtomicBool) -> Result<Credential, Fault> {
    refresh_with(id, key, prior, now(), |form| guarded(cancel, || post(form)),
        |access| account_with(access, |url, token| guarded(cancel, || check_get(url, token))))
}
fn revoke(refresh: &str) -> Result<(), Fault> {
    if !valid_token(refresh) { return Err(Fault::Bad); }
    // Provider revocation only follows an explicit user action, never on a refresh failure.
    match agent().post(REVOKE).send_form(&[("token", refresh)]) {
        Ok(r) if r.status() == 200 => Ok(()),
        _ => Err(Fault::Network),
    }
}

fn auth_url(id: &str, redirect: &str, state: &str, verifier: &str) -> Result<String, Fault> {
    let mut url = Url::parse(AUTH).map_err(|_| Fault::Bad)?;
    url.query_pairs_mut().append_pair("client_id", id).append_pair("response_type", "code")
        .append_pair("redirect_uri", redirect).append_pair("state", state)
        .append_pair("code_challenge", &challenge(verifier)).append_pair("code_challenge_method", "S256")
        .append_pair("scope", &scope()).append_pair("access_type", "offline")
        .append_pair("prompt", "consent");
    // Google documents that incremental authorization is unsupported for installed apps.
    // Request both exact read scopes together; never borrow prior unknown grants.
    Ok(url.into())
}
fn exchange_with(
    id: &str, key: &str, redirect: &str, code: &str, verifier: &str, at: i64,
    send: impl FnOnce(&[(&str, String)]) -> Result<Value, Fault>,
    identity: impl FnMut(&str) -> Result<String, Fault>,
) -> Result<Credential, Fault> {
    let form: Form = vec![("client_id", id.into()), ("code", code.into()),
        ("code_verifier", verifier.into()), ("redirect_uri", redirect.into()),
        ("grant_type", "authorization_code".into())];
    token_response(id, key, &send(&form)?, None, at, identity)
}

enum Callback { Code(String), Denied, Ignore }
fn callback(request: &str, host: &str, state: &str) -> Callback {
    let mut lines = request.split("\r\n");
    let mut words = lines.next().unwrap_or_default().split_whitespace();
    if words.next() != Some("GET") { return Callback::Ignore; }
    let Some(target) = words.next() else { return Callback::Ignore; };
    if target.split('?').next() != Some(PATH) || words.next().is_none_or(|v| !matches!(v, "HTTP/1.0" | "HTTP/1.1"))
        || words.next().is_some() { return Callback::Ignore; }
    let hosts: Vec<_> = lines.take_while(|line| !line.is_empty()).filter_map(|line| {
        line.split_once(':').filter(|(k, _)| k.eq_ignore_ascii_case("host")).map(|(_, v)| v.trim())
    }).collect();
    if hosts.len() != 1 || hosts[0] != host { return Callback::Ignore; }
    let Ok(url) = Url::parse(&format!("http://{host}{target}")) else { return Callback::Ignore; };
    if url.path() != PATH || url.fragment().is_some() { return Callback::Ignore; }
    let (mut code, mut returned, mut error) = (None, None, None);
    for (key, value) in url.query_pairs() {
        let slot = match key.as_ref() { "code" => &mut code, "state" => &mut returned,
            "error" => &mut error, _ => continue };
        if slot.replace(value.into_owned()).is_some() { return Callback::Ignore; }
    }
    if !returned.as_deref().is_some_and(|v| same_state(v, state)) { return Callback::Ignore; }
    match (code, error) {
        (Some(code), None) if valid_token(&code) => Callback::Code(code),
        (None, Some(_)) => Callback::Denied,
        _ => Callback::Ignore,
    }
}
fn receive(stream: &mut TcpStream, cancel: &AtomicBool) -> Option<String> {
    stream.set_read_timeout(Some(Duration::from_millis(250))).ok()?;
    let deadline = Instant::now() + Duration::from_secs(2);
    let (mut bytes, mut buffer) = (Vec::new(), [0u8; 512]);
    while bytes.len() < 8192 && Instant::now() < deadline && !cancel.load(Ordering::Acquire) {
        let n = match stream.read(&mut buffer) {
            Ok(n) => n,
            Err(e) if matches!(e.kind(), std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock) => continue,
            Err(_) => return None,
        };
        if n == 0 { return None; }
        bytes.extend_from_slice(&buffer[..n]);
        if bytes.len() > 8192 { return None; }
        if bytes.windows(4).any(|w| w == b"\r\n\r\n") { return String::from_utf8(bytes).ok(); }
    }
    None
}
fn acknowledge(stream: &mut TcpStream, accepted: bool) {
    let (status, body) = if accepted { ("200 OK", "Return to Vestra. Authorization is being checked.") }
        else { ("400 Bad Request", "This callback was not accepted.") };
    let _ = stream.set_write_timeout(Some(Duration::from_secs(1)));
    let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'none'; frame-ancestors 'none'\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}", body.len());
}
enum Event { Open(String), Done(Result<Option<Credential>, Fault>) }
fn authorize_with(
    id: &str, key: &str, cancel: &AtomicBool, emit: impl FnOnce(String) -> bool,
    exchange: impl FnOnce(&str, &str, &str) -> Result<Credential, Fault>,
) -> Result<Credential, Fault> {
    if cancel.load(Ordering::Acquire) { return Err(Fault::Cancel); }
    let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|_| Fault::Bad)?;
    listener.set_nonblocking(true).map_err(|_| Fault::Bad)?;
    let host = listener.local_addr().map_err(|_| Fault::Bad)?.to_string();
    let redirect = format!("http://{host}{PATH}");
    let (state, verifier) = (nonce()?, nonce()?);
    if !emit(auth_url(id, &redirect, &state, &verifier)?) { return Err(Fault::Cancel); }
    let deadline = Instant::now() + Duration::from_secs(300);
    while Instant::now() < deadline {
        if cancel.load(Ordering::Acquire) { return Err(Fault::Cancel); }
        match listener.accept() {
            Ok((mut stream, peer)) if peer.ip().is_loopback() => {
                let result = receive(&mut stream, cancel).map(|r| callback(&r, &host, &state)).unwrap_or(Callback::Ignore);
                match result {
                    Callback::Code(code) => {
                        acknowledge(&mut stream, true);
                        drop(stream);
                        if cancel.load(Ordering::Acquire) { return Err(Fault::Cancel); }
                        let credential = exchange(&redirect, &code, &verifier)?;
                        if cancel.load(Ordering::Acquire) || !credential.usable(id, key) { return Err(Fault::Cancel); }
                        return Ok(credential);
                    }
                    Callback::Denied => { acknowledge(&mut stream, true); return Err(Fault::Cancel); }
                    Callback::Ignore => acknowledge(&mut stream, false),
                }
            }
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(_) => return Err(Fault::Bad),
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Err(Fault::Timeout)
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Health { #[default] Disconnected, Checking, Connected, Relogin, Failed }
impl Health {
    fn label(self) -> &'static str {
        match self {
            Self::Disconnected => "Not connected", Self::Checking => "Verifying…",
            Self::Connected => "Connected", Self::Relogin => "Reconnect required", Self::Failed => "Connection failed",
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind { Authorize, Refresh, Revoke }
struct Pending { kind: Kind, cancel: Arc<AtomicBool>, receiver: Receiver<Event> }

// Permit is bound to the active connection generation; a late result cannot be delivered
// after a different account, explicit disable/revoke, reload, or workspace change.
#[derive(Clone)]
pub(super) struct Permit {
    marker: Arc<AtomicBool>,
    stopped: Arc<AtomicBool>,
    generation: u64,
    key: String,
    account: String,
}
impl Permit {
    fn active(&self) -> bool {
        !self.marker.load(Ordering::Acquire) && !self.stopped.load(Ordering::Acquire)
            && self.generation == crate::store::location_generation()
    }
    pub(super) fn cancel(&self) { self.stopped.store(true, Ordering::Release); }
}
pub(super) struct Lease { pub permit: Permit, credential: Credential }
pub(super) fn redact_value(value: &mut Value, secrets: &[&str]) {
    match value {
        Value::String(words) => {
            for secret in secrets.iter().filter(|v| !v.is_empty()) {
                *words = words.replace(*secret, "[credential removed]");
            }
        }
        Value::Array(items) => {
            for item in items { redact_value(item, secrets); }
        }
        Value::Object(fields) => {
            for item in fields.values_mut() { redact_value(item, secrets); }
        }
        _ => {}
    }
}

impl Lease {
    pub(super) fn fetch_with(
        &self, url: &str, send: impl FnOnce(&str, &str) -> Result<Value, &'static str>,
    ) -> Result<Value, &'static str> {
        if !self.permit.active() { return Err(STALE); }
        let result = send(url, &self.credential.access);
        // An already-initiated request cannot be recalled. No subsequent GET or result
        // may use a permit whose query, workspace or connection has since been cancelled.
        if !self.permit.active() { return Err(STALE); }
        result.map(|data| self.scrub(data))
    }
    fn scrub(&self, mut value: Value) -> Value {
        redact_value(&mut value, &[&self.credential.access, &self.credential.refresh]);
        value
    }
    pub(super) fn redact(&self, words: String) -> String {
        words.replace(&self.credential.access, "[credential removed]")
            .replace(&self.credential.refresh, "[credential removed]")
    }
}
pub(super) struct State {
    root: Option<PathBuf>,
    key: Option<String>,
    pub enabled: bool,
    loaded: bool,
    health: Health,
    account: Option<String>,
    expiry: i64,
    message: Option<&'static str>,
    pending: Option<Pending>,
    marker: Arc<AtomicBool>,
    retry: Option<Instant>,
}
impl Default for State {
    fn default() -> Self {
        Self { root: None, key: None, enabled: false, loaded: false, health: Health::Disconnected,
            account: None, expiry: 0, message: None, pending: None,
            marker: Arc::new(AtomicBool::new(false)), retry: None }
    }
}
impl Drop for State {
    fn drop(&mut self) { self.cancel_all(); }
}
impl State {
    fn cancel_all(&mut self) {
        self.marker.store(true, Ordering::Release);
        if let Some(pending) = self.pending.take() { pending.cancel.store(true, Ordering::Release); }
    }
    fn bump(&mut self) {
        self.marker.store(true, Ordering::Release);
        self.marker = Arc::new(AtomicBool::new(false));
    }
    pub(super) fn cancel_interactive(&mut self) {
        if self.pending.as_ref().is_some_and(|p| p.kind == Kind::Authorize) {
            if let Some(p) = self.pending.take() { p.cancel.store(true, Ordering::Release); }
            self.loaded = false; self.health = Health::Disconnected; self.message = Some(CANCEL);
            self.bump();
        }
    }
    pub(super) fn lease(&self) -> Result<Lease, &'static str> {
        if !self.enabled || self.health != Health::Connected || self.pending.is_some()
            || self.expiry <= now().saturating_add(60) { return Err(NOT_CONNECTED); }
        let key = self.key.as_ref().ok_or(STORAGE)?;
        let id = client().ok_or(NOT_CONFIGURED)?;
        let Some(Stored::Credential(credential)) = load(key).map_err(Fault::text)? else { return Err(NOT_CONNECTED); };
        if !credential.usable(id, key) || self.account.as_deref() != Some(&credential.account)
            || credential.expires <= now().saturating_add(60) { return Err(RECONNECT); }
        Ok(Lease { permit: Permit { marker: self.marker.clone(), stopped: Arc::new(AtomicBool::new(false)),
            generation: crate::store::location_generation(), key: key.clone(), account: credential.account.clone() }, credential })
    }
    pub(super) fn current(&self, permit: &Permit, root: Option<&Path>) -> bool {
        self.enabled && self.health == Health::Connected
            && Arc::ptr_eq(&self.marker, &permit.marker) && permit.active()
            && self.root.as_deref() == root && self.key.as_deref() == Some(&permit.key)
            && self.account.as_deref() == Some(&permit.account)
    }
    #[cfg(test)]
    pub(super) fn synthetic_permit(&mut self) -> Permit {
        self.enabled = true;
        self.health = Health::Connected;
        let account = "fixture@example.test".to_owned();
        self.account = Some(account.clone());
        Permit { marker: self.marker.clone(), stopped: Arc::new(AtomicBool::new(false)),
            generation: crate::store::location_generation(), key: self.key.clone().expect("synthetic workspace"), account }
    }
    pub(super) fn query_error(&mut self, error: &'static str) {
        // A network failure never destroys a valid grant. HTTP 401 requests credential refresh.
        if error == "Token is invalid or expired." {
            self.expiry = 0;
            self.retry = None;
            self.bump();
        }
        self.message = Some(error);
    }
}
pub(super) fn sync(s: &mut App) -> bool {
    let root = s.store.root.clone();
    let state = &mut s.bot_ui.connectors.oauth;
    if state.root == root { return false; }
    state.cancel_all();
    *state = State::default();
    state.root = root;
    state.key = state.root.as_deref().and_then(root_key);
    state.enabled = state.key.as_deref().is_some_and(|key| s.store.setting(SETTING).as_deref() == Some(key));
    true
}
fn toggle(s: &mut App, enabled: bool) {
    sync(s);
    let state = &mut s.bot_ui.connectors.oauth;
    let Some(key) = state.key.clone() else { state.message = Some(STORAGE); return; };
    // Opt-in is tied to this workspace path, not copied settings from another root.
    if s.store.write(|db| vestra_core::write_setting(db, SETTING, if enabled { &key } else { "" })).is_none() {
        state.message = Some(STORAGE); return;
    }
    state.cancel_all();
    state.bump();
    state.enabled = enabled;
    state.loaded = false;
    state.health = Health::Disconnected;
    state.account = None;
    state.expiry = 0;
    state.message = None;
    state.retry = None;
}
fn launch(state: &mut State, kind: Kind, task: impl FnOnce(Arc<AtomicBool>, mpsc::Sender<Event>) + Send + 'static) {
    let (sender, receiver) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    state.pending = Some(Pending { kind, cancel: cancel.clone(), receiver });
    std::thread::spawn(move || task(cancel, sender));
}
fn begin_authorize(s: &mut App) {
    sync(s);
    let state = &mut s.bot_ui.connectors.oauth;
    let (Some(id), Some(key)) = (client(), state.key.clone()) else { state.message = Some(NOT_CONFIGURED); return; };
    if !state.enabled || state.pending.is_some() { return; }
    state.bump();
    state.health = Health::Checking;
    state.loaded = true;
    state.message = None;
    launch(state, Kind::Authorize, move |cancel, sender| {
        let result = authorize_with(id, &key, &cancel, |url| sender.send(Event::Open(url)).is_ok(),
            |redirect, code, verifier| exchange_with(id, &key, redirect, code, verifier, now(),
                |form| guarded(&cancel, || post(form)),
                |access| account_with(access, |url, token| guarded(&cancel, || check_get(url, token)))));
        if !cancel.load(Ordering::Acquire) { let _ = sender.send(Event::Done(result.map(Some))); }
    });
}
fn begin_refresh(state: &mut State, id: &'static str, key: String, old: Credential) {
    state.account = Some(old.account.clone());
    state.loaded = true;
    if state.health != Health::Connected { state.health = Health::Checking; }
    launch(state, Kind::Refresh, move |cancel, sender| {
        let result = refresh(id, &key, &old, &cancel);
        if !cancel.load(Ordering::Acquire) { let _ = sender.send(Event::Done(result.map(Some))); }
    });
}
fn begin_revoke(s: &mut App) {
    sync(s);
    let state = &mut s.bot_ui.connectors.oauth;
    let Some(key) = state.key.clone() else { return; };
    if !state.enabled || state.pending.is_some() { return; }
    let old = load(&key).ok().flatten();
    // A malformed or unconfigured credential can still be removed locally. It can never
    // authorize a provider call; remote revocation requires an exact usable record.
    // Remove the local grant before attempting remote revocation. Failure to remove is not
    // reported as a disconnect; no remote action is attempted in that case.
    if forget(&key).is_err() { state.message = Some(STORAGE); return; }
    state.bump();
    state.health = Health::Disconnected;
    let prior_account = state.account.take();
    state.expiry = 0;
    state.loaded = true;
    state.message = Some("Google credentials removed from this computer.");
    if let Some(Stored::Credential(old)) = old {
        if !client().is_some_and(|id| old.usable(id, &key)) || old.account != prior_account.unwrap_or_default() {
            state.message = Some("Google credentials removed locally. Provider revocation could not be verified.");
            return;
        }
        launch(state, Kind::Revoke, move |cancel, sender| {
            let result = revoke(&old.refresh);
            if !cancel.load(Ordering::Acquire) { let _ = sender.send(Event::Done(result.map(|_| None))); }
        });
    }
}
fn apply_result(state: &mut State, kind: Kind, result: Result<Option<Credential>, Fault>) {
    apply_result_with(state, kind, result, client(), save)
}
fn apply_result_with(
    state: &mut State, kind: Kind, result: Result<Option<Credential>, Fault>, id: Option<&str>,
    mut persist: impl FnMut(&str, &Stored) -> Result<(), Fault>,
) {
    state.retry = None;
    if kind == Kind::Revoke {
        state.message = Some(if result.is_ok() { "Google access revoked." }
            else { "Google credentials removed locally. Provider revocation could not be verified." });
        return;
    }
    match result {
        Ok(Some(record)) if state.key.as_deref().is_some_and(|key| record.root == key)
            && id.is_some_and(|id| record.usable(id, state.key.as_deref().unwrap_or_default())) => {
            let key = state.key.clone().unwrap();
            let account = record.account.clone();
            let expires = record.expires;
            // A rotated token is stored successfully before any tool is allowed to read it.
            if persist(&key, &Stored::Credential(record)).is_ok() {
                state.account = Some(account);
                state.expiry = expires;
                state.health = Health::Connected;
                state.message = None;
                state.loaded = true;
            } else {
                state.bump(); state.health = Health::Failed; state.message = Some(STORAGE); state.expiry = 0;
            }
        }
        Err(Fault::Expired) => {
            state.bump();
            state.health = Health::Relogin;
            state.expiry = 0;
            state.message = Some(RECONNECT);
            if let (Some(id), Some(key), Some(account)) = (id, state.key.as_ref(), state.account.as_ref()) {
                let _ = persist(key, &Stored::Relogin { client: id.into(), root: key.clone(), account: account.clone() });
            }
        }
        Err(Fault::MissingConsent) => {
            state.bump(); state.health = Health::Relogin; state.expiry = 0;
            state.message = Some(MISSING_CONSENT);
        }
        Err(Fault::Network) => {
            state.retry = Some(Instant::now() + Duration::from_secs(60));
            // Preserve a prior Connected health indication on transient network failure,
            // but expiry/lease checks still fail closed. At startup no account is assumed verified.
            if state.health != Health::Connected { state.health = Health::Failed; }
            state.message = Some(NETWORK);
        }
        other => {
            state.bump();
            state.health = Health::Failed;
            state.expiry = 0;
            state.message = Some(other.err().unwrap_or(Fault::Bad).text());
        }
    }
}
pub(super) fn poll(s: &mut App, tx: &mut Tx) -> bool {
    if s.notch { return false; }
    let changed = sync(s);
    let state = &mut s.bot_ui.connectors.oauth;
    if !state.enabled { return changed; }
    let (Some(id), Some(key)) = (client(), state.key.clone()) else { return changed; };
    if let Some(pending) = &state.pending {
        let kind = pending.kind;
        match pending.receiver.try_recv() {
            Ok(Event::Open(url)) if kind == Kind::Authorize => {
                if tx.open_url(&url).is_err() {
                    if let Some(pending) = state.pending.take() { pending.cancel.store(true, Ordering::Release); }
                    apply_result(state, kind, Err(Fault::Bad));
                }
                tx.wake_after(Duration::from_millis(100));
                return true;
            }
            Ok(Event::Done(result)) => {
                state.pending = None;
                apply_result(state, kind, result);
                return true;
            }
            Err(TryRecvError::Empty) => { tx.wake_after(Duration::from_millis(100)); return changed; }
            _ => { state.pending = None; apply_result(state, kind, Err(Fault::Bad)); return true; }
        }
    }
    let due = !state.loaded || (state.health == Health::Connected && state.expiry <= now().saturating_add(120))
        || state.health == Health::Failed && state.account.is_some() && state.retry.is_some();
    if due && state.retry.is_none_or(|at| Instant::now() >= at) {
        state.loaded = true;
        match load(&key) {
            Ok(Some(Stored::Credential(old))) if old.usable(id, &key) => {
                begin_refresh(state, id, key, old);
                tx.wake_after(Duration::from_millis(100));
            }
            Ok(Some(Stored::Relogin { client, root, account })) if client == id && root == key && valid_account(&account) => {
                state.health = Health::Relogin; state.account = Some(account); state.expiry = 0;
            }
            Ok(None) => { state.health = Health::Disconnected; state.expiry = 0; state.account = None; }
            _ => { state.health = Health::Failed; state.expiry = 0; state.message = Some(STORAGE); }
        }
        return true;
    }
    if state.health == Health::Connected || state.health == Health::Failed && state.account.is_some() && state.retry.is_some() {
        tx.wake_after(Duration::from_secs(60));
    }
    changed
}

pub(super) fn pane(s: &App, k: &Kit) -> El {
    let state = &s.bot_ui.connectors.oauth;
    let toggle_key = if state.enabled { "connector-oauth-beta-disable" } else { "connector-oauth-beta-enable" };
    let mut panel = col().w_full().gap(7.)
        .child(row().w_full().center_y().gap(8.).child(bot_view::label(t("OAuth beta"), k))
            .child(spacer())
            .child(btn(None, t(if state.enabled { "Disable" } else { "Enable" }), Look::Outline, false, k)
                .key(toggle_key).on_press(move |s: &mut App| toggle(s, toggle_key == "connector-oauth-beta-enable"))));
    if !state.enabled { return panel; }
    let status = if client().is_none() { NOT_CONFIGURED } else { state.health.label() };
    let mut google = col().w_full().padding(10.).gap(5.).radius(8.).border(1., k.c.border_muted)
        .key("connector-google-oauth")
        .child(bot_view::label("Google Workspace (Gmail + Calendar)", k))
        .child(bot_view::hint(t(status), k))
        .child(bot_view::hint(t("One Google account, read-only Gmail and Calendar access."), k))
        .child(bot_view::hint(t("Both read permissions are required. No writes or automatic fallback to manual tokens."), k))
        .child(bot_view::hint(t("Search messages with /connector gmail search <keyword>."), k))
        .child(text(scope()).font(face(11., 400.)).wrap());
    if let Some(account) = &state.account { google = google.child(text(account).font(face(12., 500.)).wrap()); }
    if let Some(message) = state.message { google = google.child(bot_view::hint(t(message), k)); }
    if client().is_none() {
        google = google.child(btn(None, t("Remove local credential"), Look::Danger, false, k)
            .key("connector-google-oauth-remove-local").on_press(begin_revoke));
    } else {
        if state.pending.as_ref().is_some_and(|p| p.kind == Kind::Authorize) {
            google = google.child(btn(None, t("Cancel"), Look::Outline, false, k)
                .key("connector-google-oauth-cancel").on_press(|s: &mut App| s.bot_ui.connectors.oauth.cancel_interactive()));
        } else if state.pending.is_none() {
            let mut actions = row().gap(8.).child(btn(None, t(if state.account.is_some() { "Reconnect" } else { "Connect" }), Look::Outline, false, k)
                .key("connector-google-oauth-signin").on_press(begin_authorize));
            if state.account.is_some() {
                google = google.child(bot_view::hint(t("Revoking Google access may affect other connections using the same Google app grant."), k));
                actions = actions.child(btn(None, t("Revoke access"), Look::Danger, false, k)
                    .key("connector-google-oauth-revoke").on_press(begin_revoke));
            }
            google = google.child(actions);
        }
    }
    panel = panel.child(google);
    panel
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    const ID: &str = "synthetic.apps.googleusercontent.com";
    const KEY: &str = "fixture-root";
    const ACCOUNT: &str = "fixture@example.test";
    fn token() -> Value {
        json!({"access_token":"fixture-access-long","refresh_token":"fixture-refresh-long",
            "expires_in":3600,"token_type":"Bearer","scope":scope()})
    }
    fn credential() -> Credential {
        token_response(ID, KEY, &token(), None, 100, |_| Ok(ACCOUNT.into())).unwrap()
    }

    #[test]
    fn public_desktop_one_consent_exact_pkce_and_no_secret() {
        assert_eq!(challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        let verifier = nonce().unwrap();
        assert_eq!(verifier.len(), 43);
        assert_ne!(verifier, nonce().unwrap());
        let url = auth_url(ID, "http://127.0.0.1:12345/vestra/oauth/google", "test-state", &verifier).unwrap();
        let u = Url::parse(&url).unwrap();
        assert_eq!(u.origin().ascii_serialization(), "https://accounts.google.com");
        let pairs: std::collections::BTreeMap<_, _> = u.query_pairs().collect();
        assert_eq!(pairs["scope"], scope());
        assert!(exact_scopes(&pairs["scope"]));
        assert_eq!(pairs["code_challenge"], challenge(&verifier));
        assert_eq!(pairs["code_challenge_method"], "S256");
        assert_eq!(pairs["access_type"], "offline");
        assert!(!pairs.contains_key("client_secret") && !pairs.contains_key("include_granted_scopes"));
        assert!(!url.contains(&verifier));
    }

    #[test]
    fn real_loopback_listener_rejects_wrong_state_host_and_duplicate_then_exchanges_once() {
        let cancel = AtomicBool::new(false);
        let (send, recv) = mpsc::channel();
        let result = authorize_with(ID, KEY, &cancel, |url| {
            let u = Url::parse(&url).unwrap();
            let pairs: std::collections::BTreeMap<_, _> = u.query_pairs().collect();
            let redirect = pairs["redirect_uri"].to_string();
            let state = pairs["state"].to_string();
            let challenge = pairs["code_challenge"].to_string();
            let local = Url::parse(&redirect).unwrap();
            assert_eq!(local.host_str(), Some("127.0.0.1"));
            let host = format!("127.0.0.1:{}", local.port().unwrap());
            std::thread::spawn(move || {
                for (query, given_host, accepted) in [
                    ("state=wrong&code=wrong".to_owned(), host.clone(), false),
                    (format!("state={state}&code=wrong"), "evil.test".into(), false),
                    (format!("state={state}&state={state}&code=x"), host.clone(), false),
                    (format!("state={state}&code=right"), host.clone(), true),
                ] {
                    let mut c = TcpStream::connect(&host).unwrap();
                    c.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
                    write!(c, "GET {PATH}?{query} HTTP/1.1\r\nHost: {given_host}\r\n\r\n").unwrap();
                    let mut reply = String::new();
                    c.read_to_string(&mut reply).unwrap();
                    assert!(reply.starts_with(if accepted { "HTTP/1.1 200" } else { "HTTP/1.1 400" }));
                    assert!(!reply.contains(&state));
                }
                send.send(challenge).unwrap();
            });
            true
        }, |redirect, code, verifier| {
            let expected = recv.recv_timeout(Duration::from_secs(5)).unwrap();
            assert_eq!(challenge(verifier), expected);
            assert_eq!(code, "right");
            exchange_with(ID, KEY, redirect, code, verifier, 100, |form| {
                let pairs: std::collections::BTreeMap<_, _> = form.iter().map(|(k,v)| (*k,v.as_str())).collect();
                assert_eq!(pairs.len(), 5);
                assert_eq!(pairs["client_id"], ID);
                assert_eq!(pairs["code_verifier"], verifier);
                assert_eq!(pairs["redirect_uri"], redirect);
                assert_eq!(pairs["grant_type"], "authorization_code");
                assert_eq!(pairs["code"], "right");
                assert!(!pairs.contains_key("client_secret"));
                Ok(token())
            }, |_| Ok(ACCOUNT.into()))
        }).unwrap();
        assert_eq!(result.account, ACCOUNT);
        assert_eq!(result.expires, 3700);
    }

    #[test]
    fn partial_or_extra_grants_and_changed_account_rejected_before_persist() {
        let mut partial = token();
        partial["scope"] = json!(GMAIL_SCOPE);
        assert_eq!(token_response(ID, KEY, &partial, None, 100, |_| panic!("must not read")).err(), Some(Fault::MissingConsent));
        let mut extra = token();
        extra["scope"] = json!(format!("{} https://www.googleapis.com/auth/drive", scope()));
        assert_eq!(token_response(ID, KEY, &extra, None, 100, |_| panic!("must not read")).err(), Some(Fault::Bad));
        let old = credential();
        assert_eq!(token_response(ID, KEY, &token(), Some(&old), 200, |_| Ok("other@example.test".into())).err(), Some(Fault::Bad));
        assert_eq!(refresh_with(ID, "different-root", &old, 200, |_| panic!(), |_| panic!()).err(), Some(Fault::Expired));
        let response = refresh_with(ID, KEY, &old, 200, |form| {
            assert!(form.iter().any(|(k,v)| *k == "refresh_token" && v == &old.refresh));
            assert!(form.iter().all(|(k,_)| *k != "client_secret"));
            Ok(json!({"access_token":"new-access","refresh_token":"new-refresh","token_type":"Bearer","expires_in":3600}))
        }, |_| Ok(ACCOUNT.into())).unwrap();
        assert_eq!(response.access, "new-access");
        assert_eq!(response.refresh, "new-refresh");
        assert!(exact_scopes(&response.scopes));
    }

    #[test]
    fn account_is_verified_on_both_fixed_read_endpoints() {
        let mut seen = vec![];
        assert_eq!(account_with("fixture-access", |url, access| {
            seen.push(url.to_owned());
            assert_eq!(access, "fixture-access");
            match url { PROFILE => Ok(json!({"emailAddress":ACCOUNT})),
                CALENDAR_CHECK => Ok(json!({"items":[]})), _ => panic!("unexpected URL") }
        }).unwrap(), ACCOUNT);
        assert_eq!(seen, vec![PROFILE, CALENDAR_CHECK]);
        assert_eq!(account_with("fixture-access", |url, _| if url == PROFILE {
            Ok(json!({"emailAddress":ACCOUNT}))
        } else { Err(Fault::Network) }), Err(Fault::Network));
    }

    #[test]
    fn rotation_commits_before_connected_and_invalid_grant_is_not_network_failure() {
        let mut state = State::default();
        state.key = Some(KEY.into()); state.enabled = true; state.health = Health::Checking;
        let mut stored = false;
        let mut rotated = credential();
        rotated.refresh = "rotated".into();
        apply_result_with(&mut state, Kind::Refresh, Ok(Some(rotated)), Some(ID), |key, record| {
            assert_eq!(key, KEY);
            assert!(matches!(record, Stored::Credential(c) if c.refresh == "rotated"));
            stored = true;
            Ok(())
        });
        assert!(stored && state.health == Health::Connected);
        apply_result_with(&mut state, Kind::Refresh, Err(Fault::Network), Some(ID), |_, _| panic!("transient errors never replace records"));
        assert!(state.health == Health::Connected && state.message == Some(NETWORK));
        apply_result_with(&mut state, Kind::Refresh, Err(Fault::Expired), Some(ID), |key, record| {
            assert_eq!(key, KEY);
            assert!(matches!(record, Stored::Relogin { account, .. } if account == ACCOUNT));
            Ok(())
        });
        assert!(state.health == Health::Relogin && state.expiry == 0);
        apply_result_with(&mut state, Kind::Refresh, Ok(Some(credential())), Some(ID), |_, _| Err(Fault::Storage));
        assert!(state.health == Health::Failed && state.expiry == 0);
    }

    #[test]
    fn scope_generation_redacts_and_never_delivers_stale_account_or_root() {
        let root = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let key = root_key(root.path()).unwrap();
        assert_ne!(key, root_key(other.path()).unwrap());
        let mut state = State::default();
        state.root = Some(root.path().into()); state.key = Some(key.clone());
        state.enabled = true; state.health = Health::Connected; state.account = Some(ACCOUNT.into());
        let mut cred = credential(); cred.root = key.clone();
        let lease = Lease { permit: Permit { marker: state.marker.clone(), stopped: Arc::new(AtomicBool::new(false)), generation: crate::store::location_generation(), key, account: ACCOUNT.into() }, credential: cred };
        assert!(state.current(&lease.permit, Some(root.path())));
        let redacted = lease.redact("data fixture-access-long fixture-refresh-long".into());
        assert!(!redacted.contains("fixture-access-long") && !redacted.contains("fixture-refresh-long"));
        assert!(!state.current(&lease.permit, Some(other.path())));
        state.bump();
        assert!(!state.current(&lease.permit, Some(root.path())));
        state.enabled = false;
        assert!(!state.current(&lease.permit, Some(root.path())));
    }

    #[test]
    fn cancelled_before_callback_never_opens_browser_or_exchanges() {
        let cancel = AtomicBool::new(true);
        assert_eq!(authorize_with(ID, KEY, &cancel, |_| panic!(), |_, _, _| panic!()).err(), Some(Fault::Cancel));
    }


    #[test]
    fn cancelled_blocked_read_never_uses_second_request_or_lands() {
        let mut state = State::default();
        state.key = Some(KEY.into()); state.enabled = true; state.health = Health::Connected;
        state.account = Some(ACCOUNT.into());
        let permit = Permit { marker: state.marker.clone(), stopped: Arc::new(AtomicBool::new(false)),
            generation: crate::store::location_generation(), key: KEY.into(), account: ACCOUNT.into() };
        let lease = Lease { permit: permit.clone(), credential: credential() };
        let (started, wait_started) = mpsc::channel();
        let (release, wait_release) = mpsc::channel();
        let (reported, done) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            let first = lease.fetch_with("https://gmail.googleapis.com/synthetic-list", |_, _| {
                started.send(()).unwrap();
                wait_release.recv_timeout(Duration::from_secs(3)).unwrap();
                Ok(json!({"messages":[{"id":"pending-private"}]}))
            });
            // The actual host fetch gate is consulted for every detail request, even if
            // an upstream caller mistakenly tries another GET following cancellation.
            let next = lease.fetch_with("https://gmail.googleapis.com/synthetic-detail", |_, _| panic!("stale detail dispatch"));
            reported.send((first.err(), next.err())).unwrap();
        });
        wait_started.recv_timeout(Duration::from_secs(3)).unwrap();
        state.cancel_all();
        release.send(()).unwrap();
        assert_eq!(done.recv_timeout(Duration::from_secs(3)).unwrap(), (Some(STALE), Some(STALE)));
        assert!(!state.current(&permit, None));
        worker.join().unwrap();
    }

    #[test]
    fn cancelled_refresh_profile_never_fetches_calendar_or_saves_new_record() {
        let cancel = AtomicBool::new(false);
        let prior = credential();
        let result = refresh_with(ID, KEY, &prior, 200, |_| guarded(&cancel, || {
            Ok(json!({"access_token":"replacement-access","refresh_token":"replacement-refresh",
                "expires_in":3600,"token_type":"Bearer"}))
        }), |access| account_with(access, |url, _| guarded(&cancel, || {
            assert_eq!(url, PROFILE, "calendar must not be contacted after cancellation");
            cancel.store(true, Ordering::Release);
            Ok(json!({"emailAddress":ACCOUNT}))
        })));
        assert_eq!(result.err(), Some(Fault::Cancel));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn synthetic_windows_vault_storage_and_local_removal() {
        // Disposable random key, never an existing real workspace or account.
        let key = format!("synthetic-{}", nonce().unwrap());
        let mut cred = credential(); cred.root = key.clone();
        write_entry(&key, &Stored::Credential(cred)).unwrap();
        let raw = entry(&key).unwrap().get_password().unwrap();
        let record: Stored = serde_json::from_str(&raw).unwrap();
        let matched = matches!(record, Stored::Credential(c) if c.root == key && c.account == ACCOUNT
            && c.access == "fixture-access-long" && c.refresh == "fixture-refresh-long");
        // Always clean up before assertion.
        delete_entry(&key).unwrap();
        assert!(matched);
        assert!(matches!(entry(&key).unwrap().get_password(), Err(keyring::Error::NoEntry)));
    }
}
