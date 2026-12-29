//! Native public-client OAuth. No confidential client secret, raw response, or token leaves the
//! credential path. Browser callbacks accept only the one loopback path and random state.
use super::bot_connectors::Provider;
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use url::Url;

pub(super) const SLACK_REDIRECT: &str = "http://localhost:48173/vestra/oauth/slack";
const GOOGLE_AUTH: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const GOOGLE_TOKEN: &str = "https://oauth2.googleapis.com/token";
const SLACK_AUTH: &str = "https://slack.com/oauth/v2/authorize";
const SLACK_TOKEN: &str = "https://slack.com/api/oauth.v2.access";
const GITHUB_DEVICE: &str = "https://github.com/login/device/code";
const GITHUB_VERIFY: &str = "https://github.com/login/device";
const GITHUB_TOKEN: &str = "https://github.com/login/oauth/access_token";
pub(super) const NOT_CONFIGURED: &str = "OAuth is not configured for this connector in this build.";
pub(super) const RECONNECT: &str =
    "The authorization expired or was rejected. Reconnect in Settings.";
const BAD: &str = "The provider returned an invalid authorization response.";
const CANCELLED: &str = "Sign-in cancelled.";
const TIMED_OUT: &str = "Sign-in timed out. Try again.";

pub(super) fn client(p: Provider) -> Option<&'static str> {
    let value = match p {
        Provider::Gmail | Provider::Calendar => option_env!("VESTRA_GOOGLE_OAUTH_CLIENT_ID"),
        Provider::Slack => option_env!("VESTRA_SLACK_OAUTH_CLIENT_ID"),
        Provider::GitHub => option_env!("VESTRA_GITHUB_APP_CLIENT_ID"),
        Provider::Mcp => None,
    }?;
    (!value.is_empty()
        && value.len() <= 256
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_')))
    .then_some(value)
}

pub(super) fn install_url() -> Option<String> {
    let slug = option_env!("VESTRA_GITHUB_APP_SLUG")?;
    (!slug.is_empty()
        && slug.len() <= 100
        && slug
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'))
    .then(|| format!("https://github.com/apps/{slug}/installations/new"))
}

fn scope(p: Provider) -> &'static str {
    match p {
        Provider::Gmail => "https://www.googleapis.com/auth/gmail.metadata",
        Provider::Calendar => "https://www.googleapis.com/auth/calendar.events.readonly",
        Provider::Slack => "channels:read",
        _ => "",
    }
}

fn nonce() -> Result<String, &'static str> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|_| "Secure random generation failed.")?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}
fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}
fn equal_state(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |n, (a, b)| n | (a ^ b)) == 0
}
fn valid(value: &str) -> bool {
    !value.is_empty() && value.len() <= 8192 && value.bytes().all(|b| b.is_ascii_graphic())
}
fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

/// Intentionally not Debug: credentials are stored only as one atomic keyring record.
#[derive(Serialize, Deserialize)]
pub(super) struct Tokens {
    pub client: String,
    pub access: String,
    pub refresh: String,
    pub expires: i64,
}
impl Tokens {
    pub(super) fn usable(&self, id: &str) -> bool {
        self.client == id && valid(&self.access) && valid(&self.refresh) && self.expires > 0
    }
    pub(super) fn expiring(&self) -> bool {
        self.expires <= now().saturating_add(60)
    }
}

fn token_response(
    p: Provider,
    id: &str,
    value: &Value,
    prior: Option<&Tokens>,
    at: i64,
) -> Result<Tokens, &'static str> {
    if value.get("error").is_some() || p == Provider::Slack && value["ok"].as_bool() != Some(true) {
        return Err(RECONNECT);
    }
    let data = if p == Provider::Slack && prior.is_none() {
        // Desktop PKCE requests user_scope only; reject bot credentials.
        if value
            .get("access_token")
            .is_some_and(|v| v.as_str().is_some_and(|a| !a.is_empty()))
        {
            return Err(BAD);
        }
        value.get("authed_user").ok_or(BAD)?
    } else {
        value
    };
    let access = data["access_token"]
        .as_str()
        .filter(|v| valid(v))
        .ok_or(BAD)?;
    let refresh = data["refresh_token"]
        .as_str()
        .filter(|v| valid(v))
        .or_else(|| {
            if matches!(p, Provider::Gmail | Provider::Calendar) {
                prior.map(|v| v.refresh.as_str())
            } else {
                None
            }
        })
        .ok_or(BAD)?;
    // Slack and GitHub rotate their refresh tokens. Never retain a consumed token.
    if matches!(p, Provider::Slack | Provider::GitHub)
        && prior.is_some_and(|v| v.refresh == refresh)
    {
        return Err(BAD);
    }
    let kind = data["token_type"].as_str().ok_or(BAD)?;
    if p == Provider::Slack {
        if kind != "user" || !access.starts_with("xoxp-") && !access.starts_with("xoxe.xoxp-") {
            return Err(BAD);
        }
    } else if !kind.eq_ignore_ascii_case("bearer") {
        return Err(BAD);
    }
    if let Some(granted) = data["scope"].as_str() {
        let mut parts = granted
            .split(|c: char| c.is_whitespace() || c == ',')
            .filter(|s| !s.is_empty());
        let expected = scope(p);
        if expected.is_empty() {
            if parts.next().is_some() {
                return Err(BAD);
            }
        } else if parts.next() != Some(expected) || parts.next().is_some() {
            return Err(BAD);
        }
    } else if prior.is_none() && p != Provider::GitHub {
        return Err(BAD);
    }
    let expires = data["expires_in"]
        .as_i64()
        .filter(|n| *n > 0 && *n <= 31_536_000)
        .ok_or(BAD)?;
    Ok(Tokens {
        client: id.into(),
        access: access.into(),
        refresh: refresh.into(),
        expires: at.checked_add(expires).ok_or(BAD)?,
    })
}

type Form = Vec<(&'static str, String)>;
fn post(url: &str, form: &[(&str, String)]) -> Result<Value, &'static str> {
    let body: Vec<_> = form.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let a = ureq::AgentBuilder::new()
        .redirects(0)
        .timeout(Duration::from_secs(20))
        .timeout_connect(Duration::from_secs(8))
        .build();
    // Only these fixed provider endpoints are passed here; redirects are never followed.
    if ![GOOGLE_TOKEN, SLACK_TOKEN, GITHUB_DEVICE, GITHUB_TOKEN].contains(&url) {
        return Err(BAD);
    }
    let response = match a
        .post(url)
        .set("Accept", "application/json")
        .set("User-Agent", "Vestra-PM-connectors")
        .send_form(&body)
    {
        Ok(r) => r,
        Err(ureq::Error::Status(status, r)) if (400..500).contains(&status) => r,
        _ => return Err("Could not reach the authorization provider."),
    };
    let status = response.status();
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(1_000_001)
        .read_to_end(&mut bytes)
        .map_err(|_| BAD)?;
    if bytes.len() > 1_000_000 {
        return Err(BAD);
    }
    let value: Value = serde_json::from_slice(&bytes).map_err(|_| BAD)?;
    if status != 200 && value.get("error").is_none() && value["ok"].as_bool() != Some(false) {
        return Err(BAD);
    }
    Ok(value)
}
fn token_url(p: Provider) -> &'static str {
    match p {
        Provider::Gmail | Provider::Calendar => GOOGLE_TOKEN,
        Provider::Slack => SLACK_TOKEN,
        Provider::GitHub => GITHUB_TOKEN,
        Provider::Mcp => "",
    }
}

pub(super) fn refresh(p: Provider, id: &str, old: &Tokens) -> Result<Tokens, &'static str> {
    refresh_with(p, id, old, now(), post)
}
fn refresh_with(
    p: Provider,
    id: &str,
    old: &Tokens,
    at: i64,
    send: impl FnOnce(&str, &[(&str, String)]) -> Result<Value, &'static str>,
) -> Result<Tokens, &'static str> {
    if !old.usable(id) {
        return Err(RECONNECT);
    }
    let form: Form = vec![
        ("client_id", id.into()),
        ("grant_type", "refresh_token".into()),
        ("refresh_token", old.refresh.clone()),
    ];
    token_response(p, id, &send(token_url(p), &form)?, Some(old), at)
}

fn auth_url(
    p: Provider,
    id: &str,
    redirect: &str,
    state: &str,
    verifier: &str,
) -> Result<String, &'static str> {
    let endpoint = match p {
        Provider::Gmail | Provider::Calendar => GOOGLE_AUTH,
        Provider::Slack => SLACK_AUTH,
        _ => return Err(BAD),
    };
    let mut url = Url::parse(endpoint).map_err(|_| BAD)?;
    let mut q = url.query_pairs_mut();
    q.append_pair("client_id", id)
        .append_pair("response_type", "code")
        .append_pair("redirect_uri", redirect)
        .append_pair("state", state)
        .append_pair("code_challenge", &challenge(verifier))
        .append_pair("code_challenge_method", "S256");
    if p == Provider::Slack {
        q.append_pair("scope", "")
            .append_pair("user_scope", scope(p));
    } else {
        q.append_pair("scope", scope(p))
            .append_pair("access_type", "offline")
            .append_pair("prompt", "consent")
            .append_pair("include_granted_scopes", "false");
    }
    drop(q);
    Ok(url.into())
}
fn exchange(
    p: Provider,
    id: &str,
    redirect: &str,
    code: &str,
    verifier: &str,
) -> Result<Tokens, &'static str> {
    exchange_with(p, id, redirect, code, verifier, now(), post)
}
fn exchange_with(
    p: Provider,
    id: &str,
    redirect: &str,
    code: &str,
    verifier: &str,
    at: i64,
    send: impl FnOnce(&str, &[(&str, String)]) -> Result<Value, &'static str>,
) -> Result<Tokens, &'static str> {
    let form: Form = vec![
        ("client_id", id.into()),
        ("code", code.into()),
        ("code_verifier", verifier.into()),
        ("redirect_uri", redirect.into()),
        ("grant_type", "authorization_code".into()),
    ];
    token_response(p, id, &send(token_url(p), &form)?, None, at)
}

enum Callback {
    Code(String),
    Denied,
    Ignore,
}
fn callback(request: &str, host: &str, path: &str, state: &str) -> Callback {
    let mut lines = request.split("\r\n");
    let Some(first) = lines.next() else {
        return Callback::Ignore;
    };
    let mut words = first.split_whitespace();
    if words.next() != Some("GET") {
        return Callback::Ignore;
    }
    let Some(target) = words.next() else {
        return Callback::Ignore;
    };
    if !target.starts_with('/')
        || target.starts_with("//")
        || words.next().is_none_or(|v| !v.starts_with("HTTP/1."))
    {
        return Callback::Ignore;
    }
    let hosts: Vec<_> = lines
        .filter_map(|line| {
            line.split_once(':')
                .filter(|(k, _)| k.eq_ignore_ascii_case("host"))
                .map(|(_, v)| v.trim())
        })
        .collect();
    if hosts.len() != 1 || !hosts[0].eq_ignore_ascii_case(host) {
        return Callback::Ignore;
    }
    if target.split('?').next() != Some(path) {
        return Callback::Ignore;
    }
    let Ok(url) = Url::parse(&format!("http://{host}{target}")) else {
        return Callback::Ignore;
    };
    if url.path() != path || url.fragment().is_some() {
        return Callback::Ignore;
    }
    let (mut code, mut returned, mut error) = (None, None, None);
    for (key, value) in url.query_pairs() {
        let slot = match key.as_ref() {
            "code" => &mut code,
            "state" => &mut returned,
            "error" => &mut error,
            _ => continue,
        };
        if slot.replace(value.into_owned()).is_some() {
            return Callback::Ignore;
        }
    }
    if !returned.as_deref().is_some_and(|r| equal_state(r, state)) {
        return Callback::Ignore;
    }
    match (code, error) {
        (Some(c), None) if valid(&c) => Callback::Code(c),
        (None, Some(_)) => Callback::Denied,
        _ => Callback::Ignore,
    }
}
fn receive(stream: &mut TcpStream, cancel: &AtomicBool) -> Option<String> {
    stream
        .set_read_timeout(Some(Duration::from_millis(250)))
        .ok()?;
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut bytes = Vec::new();
    let mut buffer = [0u8; 512];
    while bytes.len() < 8192 && Instant::now() < deadline {
        cancelled(cancel).ok()?;
        let n = match stream.read(&mut buffer) {
            Ok(n) => n,
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                continue;
            }
            Err(_) => return None,
        };
        if n == 0 {
            return None;
        }
        bytes.extend_from_slice(&buffer[..n]);
        if bytes.windows(4).any(|w| w == b"\r\n\r\n") {
            return String::from_utf8(bytes).ok();
        }
    }
    None
}
fn acknowledge(stream: &mut TcpStream, ok: bool) {
    let body = if ok {
        "You can return to Vestra. Authorization is being checked."
    } else {
        "This callback was not accepted. Return to Vestra."
    };
    let status = if ok { "200 OK" } else { "400 Bad Request" };
    let _ = stream.set_write_timeout(Some(Duration::from_secs(1)));
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'none'; frame-ancestors 'none'\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
}

pub(super) enum Event {
    Open(String),
    DeviceCode(String),
    Done(Result<Option<Tokens>, &'static str>),
}
fn cancelled(cancel: &AtomicBool) -> Result<(), &'static str> {
    if cancel.load(Ordering::Acquire) {
        Err(CANCELLED)
    } else {
        Ok(())
    }
}
fn pause(cancel: &AtomicBool, delay: Duration, deadline: Instant) -> Result<(), &'static str> {
    let until = (Instant::now() + delay).min(deadline);
    while Instant::now() < until {
        cancelled(cancel)?;
        std::thread::sleep(Duration::from_millis(100));
    }
    cancelled(cancel)?;
    if Instant::now() >= deadline {
        Err(TIMED_OUT)
    } else {
        Ok(())
    }
}
fn loopback(
    p: Provider,
    id: &str,
    cancel: &AtomicBool,
    emit: &mut impl FnMut(Event) -> bool,
) -> Result<Tokens, &'static str> {
    let slack = p == Provider::Slack;
    let listener = TcpListener::bind(("127.0.0.1", if slack { 48173 } else { 0 }))
        .map_err(|_| "Local sign-in port is unavailable. Try again.")?;
    let port = listener.local_addr().map_err(|_| BAD)?.port();
    let host = if slack {
        "localhost:48173".into()
    } else {
        format!("127.0.0.1:{port}")
    };
    let path = if slack {
        "/vestra/oauth/slack"
    } else {
        "/vestra/oauth/google"
    };
    let redirect = if slack {
        SLACK_REDIRECT.to_owned()
    } else {
        format!("http://{host}{path}")
    };
    let mut listeners = vec![listener];
    if slack {
        match TcpListener::bind(("::1", 48173)) {
            Ok(v6) => listeners.push(v6),
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
                return Err("Local sign-in port is unavailable. Try again.");
            }
            Err(_) => {} // IPv6 may be disabled; the IPv4 loopback is still bound.
        }
    }
    for listener in &listeners {
        listener.set_nonblocking(true).map_err(|_| BAD)?;
    }
    let (state, verifier) = (nonce()?, nonce()?);
    if !emit(Event::Open(auth_url(p, id, &redirect, &state, &verifier)?)) {
        return Err(CANCELLED);
    }
    let deadline = Instant::now() + Duration::from_secs(300);
    loop {
        cancelled(cancel)?;
        for listener in &listeners {
            match listener.accept() {
                Ok((mut stream, peer)) if peer.ip().is_loopback() => {
                    let result = receive(&mut stream, cancel)
                        .map(|s| callback(&s, &host, path, &state))
                        .unwrap_or(Callback::Ignore);
                    match result {
                        Callback::Code(code) => {
                            acknowledge(&mut stream, true);
                            cancelled(cancel)?;
                            return exchange(p, id, &redirect, &code, &verifier);
                        }
                        Callback::Denied => {
                            acknowledge(&mut stream, true);
                            return Err("Sign-in was declined.");
                        }
                        Callback::Ignore => acknowledge(&mut stream, false),
                    }
                }
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(_) => return Err("Local sign-in port is unavailable. Try again."),
            }
        }
        pause(cancel, Duration::from_millis(100), deadline)?;
    }
}

fn device_step(value: &Value, interval: &mut u64) -> Result<bool, &'static str> {
    match value["error"].as_str() {
        Some("authorization_pending") => Ok(false),
        Some("slow_down") => {
            *interval = interval
                .saturating_add(5)
                .max(value["interval"].as_u64().unwrap_or(0))
                .min(900);
            Ok(false)
        }
        Some("expired_token") => Err(TIMED_OUT),
        Some("access_denied") => Err("Sign-in was declined."),
        Some(_) => Err(RECONNECT),
        None => Ok(true),
    }
}
fn device(
    id: &str,
    cancel: &AtomicBool,
    emit: &mut impl FnMut(Event) -> bool,
) -> Result<Tokens, &'static str> {
    device_with(id, cancel, emit, post, pause)
}
fn device_with(
    id: &str,
    cancel: &AtomicBool,
    emit: &mut impl FnMut(Event) -> bool,
    mut send: impl FnMut(&str, &[(&str, String)]) -> Result<Value, &'static str>,
    mut wait: impl FnMut(&AtomicBool, Duration, Instant) -> Result<(), &'static str>,
) -> Result<Tokens, &'static str> {
    let data = send(GITHUB_DEVICE, &[("client_id", id.into())])?;
    let code = data["device_code"]
        .as_str()
        .filter(|v| valid(v))
        .ok_or(BAD)?;
    let user = data["user_code"]
        .as_str()
        .filter(|v| {
            !v.is_empty()
                && v.len() <= 24
                && v.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
        .ok_or(BAD)?;
    if data["verification_uri"].as_str() != Some(GITHUB_VERIFY) {
        return Err(BAD);
    }
    let expires = data["expires_in"]
        .as_u64()
        .filter(|n| *n > 0 && *n <= 1800)
        .ok_or(BAD)?;
    let mut interval = data["interval"]
        .as_u64()
        .filter(|n| *n > 0 && *n <= 60)
        .ok_or(BAD)?;
    if !emit(Event::DeviceCode(user.into())) || !emit(Event::Open(GITHUB_VERIFY.into())) {
        return Err(CANCELLED);
    }
    let deadline = Instant::now() + Duration::from_secs(expires.min(900));
    loop {
        wait(cancel, Duration::from_secs(interval), deadline)?;
        let answer = send(
            GITHUB_TOKEN,
            &[
                ("client_id", id.into()),
                ("device_code", code.into()),
                (
                    "grant_type",
                    "urn:ietf:params:oauth:grant-type:device_code".into(),
                ),
            ],
        )?;
        cancelled(cancel)?;
        if device_step(&answer, &mut interval)? {
            return token_response(Provider::GitHub, id, &answer, None, now());
        }
    }
}

pub(super) fn authorize(
    p: Provider,
    id: &str,
    cancel: &AtomicBool,
    mut emit: impl FnMut(Event) -> bool,
) -> Result<Tokens, &'static str> {
    cancelled(cancel)?;
    if p == Provider::GitHub {
        device(id, cancel, &mut emit)
    } else {
        loopback(p, id, cancel, &mut emit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn pkce_rfc_vector_and_nonce_are_secure_shape() {
        assert_eq!(
            challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        let a = nonce().unwrap();
        let b = nonce().unwrap();
        assert_ne!(a, b);
        assert_eq!(a.len(), 43);
        let url = auth_url(Provider::Slack, "id", SLACK_REDIRECT, "STATE", &a).unwrap();
        assert!(url.starts_with(SLACK_AUTH));
        assert!(url.contains("user_scope=channels%3Aread"));
        assert!(url.contains("&scope=&user_scope="));
        assert!(!url.contains(&a));
        let gmail = auth_url(
            Provider::Gmail,
            "id",
            "http://127.0.0.1:12345/vestra/oauth/google",
            "STATE",
            &a,
        )
        .unwrap();
        assert!(gmail.contains("gmail.metadata"));
        assert!(!gmail.contains("calendar.events"));
        assert!(gmail.contains("access_type=offline"));
    }
    #[test]
    fn callback_rejects_csrf_duplicate_and_wrong_host_path() {
        let make = |q: &str| {
            format!("GET /vestra/oauth/slack?{q} HTTP/1.1\r\nHost: localhost:48173\r\n\r\n")
        };
        let check = |s: &str| callback(s, "localhost:48173", "/vestra/oauth/slack", "right");
        assert!(matches!(check(&make("state=right&code=abc")),Callback::Code(c) if c=="abc"));
        for q in [
            "state=wrong&code=abc",
            "state=right&state=right&code=abc",
            "state=right&code=x&code=y",
            "code=abc",
            "state=right&code=a&error=access_denied",
        ] {
            assert!(matches!(check(&make(q)), Callback::Ignore));
        }
        assert!(matches!(
            check(&make("state=right&error=access_denied")),
            Callback::Denied
        ));
        assert!(matches!(
            check(&make("state=right&code=abc").replace("localhost:48173", "evil.test")),
            Callback::Ignore
        ));
        assert!(matches!(
            check(&make("state=right&code=abc").replace("/vestra/oauth/slack", "/other")),
            Callback::Ignore
        ));
    }
    #[test]
    fn token_scope_rotation_and_form_are_fail_closed() {
        let g = json!({"access_token":"access","refresh_token":"refresh","token_type":"Bearer","scope":scope(Provider::Gmail),"expires_in":3600});
        let held = token_response(Provider::Gmail, "id", &g, None, 100).unwrap();
        assert_eq!(held.expires, 3700);
        assert!(token_response(Provider::Calendar, "id", &g, None, 100).is_err());
        let next = refresh_with(Provider::Gmail, "id", &held, 200, |url, form| {
            assert_eq!(url, GOOGLE_TOKEN);
            assert!(form.iter().all(|(k, _)| *k != "client_secret"));
            assert!(
                form.iter()
                    .any(|(k, v)| *k == "refresh_token" && v == "refresh")
            );
            Ok(json!({"access_token":"new","expires_in":3600,"token_type":"Bearer"}))
        })
        .unwrap();
        assert_eq!(next.refresh, "refresh");
        assert_eq!(next.access, "new");
        let slack = json!({"ok":true,"authed_user":{"access_token":"xoxe.xoxp-old","refresh_token":"old","expires_in":43200,"token_type":"user","scope":"channels:read"}});
        let old = token_response(Provider::Slack, "id", &slack, None, 100).unwrap();
        assert!(token_response(Provider::Slack,"id",&json!({"ok":true,"access_token":"xoxe.xoxp-new","expires_in":43200,"token_type":"user"}),Some(&old),200).is_err());
        let next=token_response(Provider::Slack,"id",&json!({"ok":true,"access_token":"xoxe.xoxp-new","refresh_token":"new","expires_in":43200,"token_type":"user"}),Some(&old),200).unwrap();
        assert_eq!(next.refresh, "new");
        assert!(token_response(Provider::GitHub,"id",&json!({"access_token":"ghu_x","refresh_token":"ghr_x","scope":"repo","token_type":"bearer","expires_in":28800}),None,100).is_err());
        assert!(
            refresh_with(
                Provider::Gmail,
                "other-id",
                &held,
                200,
                |_, _| unreachable!()
            )
            .is_err()
        );
    }
    #[test]
    fn exchange_posts_only_public_client_pkce_fields() {
        let tokens=exchange_with(Provider::Calendar,"id","http://127.0.0.1:12345/vestra/oauth/google","code","verifier",100,|url,form|{
            assert_eq!(url,GOOGLE_TOKEN);
            let fields:std::collections::BTreeMap<_,_>=form.iter().map(|(k,v)|(*k,v.as_str())).collect();
            assert_eq!(fields.len(),5);
            assert_eq!(fields["client_id"],"id");
            assert_eq!(fields["code"],"code");
            assert_eq!(fields["code_verifier"],"verifier");
            assert_eq!(fields["redirect_uri"],"http://127.0.0.1:12345/vestra/oauth/google");
            assert_eq!(fields["grant_type"],"authorization_code");
            Ok(json!({"access_token":"access","refresh_token":"refresh","token_type":"Bearer","scope":scope(Provider::Calendar),"expires_in":3600}))
        }).unwrap();
        assert_eq!(tokens.access, "access");
    }
    #[test]
    fn real_local_callback_then_mock_exchange_rejects_wrong_state() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let host = addr.to_string();
        let cancel = AtomicBool::new(false);
        for (state, accepted) in [("bad", false), ("good", true)] {
            let mut client = TcpStream::connect(addr).unwrap();
            write!(client,"GET /vestra/oauth/google?state={state}&code=example HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
            let (mut server, _) = listener.accept().unwrap();
            let request = receive(&mut server, &cancel).unwrap();
            assert_eq!(
                matches!(
                    callback(&request, &host, "/vestra/oauth/google", "good"),
                    Callback::Code(_)
                ),
                accepted
            );
        }
    }
    #[test]
    fn mock_github_device_sequence_polls_only_with_device_code() {
        let cancel = AtomicBool::new(false);
        let mut polls = 0;
        let mut delays = vec![];
        let mut seen_code = false;
        let mut seen_browser = false;
        let token=device_with("id",&cancel,&mut |e|{
            match e{Event::DeviceCode(s)=>{assert_eq!(s,"TEST-1234");seen_code=true;},Event::Open(s)=>{assert_eq!(s,GITHUB_VERIFY);seen_browser=true;},_=>panic!()} true
        },|url,form|{
            assert!(!form.iter().any(|(k,_)|matches!(*k,"client_secret"|"scope")));
            if url==GITHUB_DEVICE {assert_eq!(form.len(),1);return Ok(json!({"device_code":"device","user_code":"TEST-1234","verification_uri":GITHUB_VERIFY,"expires_in":900,"interval":5}));}
            assert_eq!(url,GITHUB_TOKEN);
            assert_eq!(form.len(),3);
            assert!(form.iter().any(|(k,v)|*k=="device_code"&&v=="device"));
            polls+=1;
            Ok(match polls{1=>json!({"error":"authorization_pending"}),2=>json!({"error":"slow_down"}),3=>json!({"access_token":"ghu_test","refresh_token":"ghr_test","token_type":"bearer","scope":"","expires_in":28800}),_=>panic!()})
        },|_,d,_|{delays.push(d.as_secs());Ok(())}).unwrap();
        assert!(seen_code && seen_browser);
        assert_eq!(delays, vec![5, 5, 10]);
        assert_eq!(polls, 3);
        assert_eq!(token.access, "ghu_test");
    }
    #[test]
    fn device_polling_respects_slow_down_and_cancel() {
        let mut interval = 5;
        assert!(!device_step(&json!({"error":"authorization_pending"}), &mut interval).unwrap());
        assert!(!device_step(&json!({"error":"slow_down","interval":12}), &mut interval).unwrap());
        assert_eq!(interval, 12);
        assert!(device_step(&json!({"error":"expired_token"}), &mut interval).is_err());
        let cancelled = AtomicBool::new(true);
        assert!(
            pause(
                &cancelled,
                Duration::from_secs(10),
                Instant::now() + Duration::from_secs(20)
            )
            .is_err()
        );
    }
}
