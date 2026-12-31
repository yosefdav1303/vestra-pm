//! Opt-in GitHub App public device OAuth, bounded installation/read intersection.
use super::{
    bot_connectors::DATA_MARK,
    bot_view,
    parts::{Look, btn, face},
};
use crate::{App, i18n::t};
use rune::{El, Tx, col, row, spacer, text};
use rune_kit::Kit;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    io::Read,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
    time::{Duration, Instant},
};
const DEVICE: &str = "https://github.com/login/device/code";
const TOKEN: &str = "https://github.com/login/oauth/access_token";
const VERIFY: &str = "https://github.com/login/device";
const API: &str = "https://api.github.com";
const SETTING: &str = "native.connector.oauth.github.app.optin.v1";
const SERVICE: &str = if cfg!(feature = "dev-install") {
    "Vestra PM dev GitHub App OAuth"
} else {
    "Vestra PM GitHub App OAuth"
};
const UNCONFIGURED: &str = "GitHub App OAuth is not configured in this build.";
const NOT_CONNECTED: &str = "Enable and verify GitHub App OAuth in Settings first.";
const INSTALL: &str = "GitHub App installation or exact read permissions are unavailable.";
const BAD: &str = "GitHub returned an invalid or unapproved response.";
const STALE: &str = "GitHub connection changed. Connector result discarded.";
const REAUTH: &str =
    "GitHub authorization expired or was rejected. Verify or reconnect in Settings.";
const NETWORK: &str = "GitHub could not be reached. Try again later.";
const STORAGE: &str = "Credential store is unavailable.";
const CANCEL: &str = "Sign-in cancelled.";
const LIMIT: &str = "Repository is not among the bounded authorized installation repositories.";
const TIMEOUT: &str = "Sign-in timed out. Try again.";
const HELP: &str = "Use /connector github repos, repo owner/name, issue owner/name number, pr owner/name number or diff owner/name number.";
const LIST_HELP: &str = "Use /connector github repos to see installation IDs, then /connector github prs or issues <installation-id> <owner/repo> <open|closed|all> <page 1-3>.";
type Result<T> = std::result::Result<T, &'static str>;
type Form = Vec<(&'static str, String)>;
fn client() -> Option<&'static str> {
    if cfg!(test) {
        return None;
    }
    let id = option_env!("VESTRA_GITHUB_APP_CLIENT_ID")?;
    (id.len() >= 7
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-' || b == b'_'))
    .then_some(id)
}
fn root_key(root: &Path) -> Option<String> {
    let p = std::fs::canonicalize(root).ok()?;
    let mut h = Sha256::new();
    h.update(b"vestra/github-app/oauth/v1\0");
    h.update(p.as_os_str().as_encoded_bytes());
    Some(format!("{:x}", h.finalize()))
}
fn now() -> i64 {
    chrono::Utc::now().timestamp()
}
fn valid_secret(s: &str, prefix: &str) -> bool {
    s.starts_with(prefix)
        && (prefix.len() + 6..=4096).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}
fn name(s: &str, repo: bool) -> bool {
    !s.is_empty()
        && s.len() <= 100
        && s != "."
        && s != ".."
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || repo && (b == b'.' || b == b'_'))
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
struct Account {
    id: u64,
    login: String,
}
impl Account {
    fn from(v: &Value) -> Result<Self> {
        Ok(Self {
            id: v["id"].as_u64().filter(|n| *n > 0).ok_or(BAD)?,
            login: v["login"]
                .as_str()
                .filter(|s| name(s, false))
                .ok_or(BAD)?
                .into(),
        })
    }
    fn valid(&self) -> bool {
        self.id > 0 && name(&self.login, false)
    }
}
#[derive(Serialize, Deserialize)]
#[cfg_attr(test,derive(Clone))]
struct Credential {
    client: String,
    root: String,
    account: Account,
    access: String,
    refresh: String,
    expires: i64,
    refresh_expires: i64,
}
impl Credential {
    fn valid(&self, id: &str, key: &str) -> bool {
        self.client == id
            && self.root == key
            && self.account.valid()
            && valid_secret(&self.access, "ghu_")
            && valid_secret(&self.refresh, "ghr_")
            && self.expires > 0
            && self.expires <= now().saturating_add(28800)
            && self.refresh_expires > self.expires
            && self.refresh_expires <= now().saturating_add(15897600)
    }
}
fn entry(key: &str) -> Result<keyring::Entry> {
    keyring::Entry::new(SERVICE, key).map_err(|_| STORAGE)
}
fn load(key: &str) -> Result<Option<Credential>> {
    if cfg!(test) {
        return Ok(None);
    }
    match entry(key)?.get_password() {
        Ok(s) if s.len() <= 16384 => serde_json::from_str(&s).map(Some).map_err(|_| STORAGE),
        Err(keyring::Error::NoEntry) => Ok(None),
        _ => Err(STORAGE),
    }
}
fn write_entry(key: &str, c: &Credential) -> Result<()> {
    let s = serde_json::to_string(c).map_err(|_| STORAGE)?;
    entry(key)?.set_password(&s).map_err(|_| STORAGE)
}
fn save(key: &str, c: &Credential) -> Result<()> {
    if cfg!(test) {
        Err(STORAGE)
    } else {
        write_entry(key, c)
    }
}
fn delete_entry(key: &str) -> Result<()> {
    match entry(key)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        _ => Err(STORAGE),
    }
}
fn forget(key: &str) -> Result<()> {
    if cfg!(test) {
        Ok(())
    } else {
        delete_entry(key)
    }
}
#[derive(Clone)]
pub(super) struct Permit {
    marker: Arc<AtomicBool>,
    stopped: Arc<AtomicBool>,
    generation: u64,
}
impl Permit {
    fn new(marker: Arc<AtomicBool>) -> Self {
        Self {
            marker,
            stopped: Arc::new(AtomicBool::new(false)),
            generation: crate::store::location_generation(),
        }
    }
    fn check(&self) -> Result<()> {
        if self.marker.load(Ordering::Acquire)
            || self.stopped.load(Ordering::Acquire)
            || self.generation != crate::store::location_generation()
        {
            Err(STALE)
        } else {
            Ok(())
        }
    }
    pub(super) fn cancel(&self) {
        self.stopped.store(true, Ordering::Release);
    }
    fn call<T>(&self, f: impl FnOnce() -> Result<T>) -> Result<T> {
        self.check()?;
        let r = f();
        self.check()?;
        r
    }
}
fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .redirects(0)
        .timeout(Duration::from_secs(12))
        .timeout_connect(Duration::from_secs(5))
        .timeout_read(Duration::from_secs(8))
        .timeout_write(Duration::from_secs(5))
        .build()
}
fn bytes(r: ureq::Response, max: u64) -> Result<Vec<u8>> {
    if r.status() != 200 {
        return Err(BAD);
    }
    let mut b = Vec::new();
    r.into_reader()
        .take(max + 1)
        .read_to_end(&mut b)
        .map_err(|_| NETWORK)?;
    if b.len() as u64 > max {
        return Err(BAD);
    }
    Ok(b)
}
fn status(e: ureq::Error) -> &'static str {
    match e {
        ureq::Error::Status(401, _) => REAUTH,
        ureq::Error::Status(403 | 404, _) => INSTALL,
        ureq::Error::Status(429 | 500..=599, _) | ureq::Error::Transport(_) => NETWORK,
        _ => BAD,
    }
}
fn post_at(url: &str, form: &Form) -> Result<Value> {
    let wire: Vec<_> = form.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let r = agent()
        .post(url)
        .set("Accept", "application/json")
        .set("User-Agent", "Vestra-PM-GitHub-App")
        .send_form(&wire)
        .map_err(status)?;
    serde_json::from_slice(&bytes(r, 32768)?).map_err(|_| BAD)
}
fn post(device: bool, form: &Form) -> Result<Value> {
    post_at(if device { DEVICE } else { TOKEN }, form)
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Repo {
    owner: String,
    repo: String,
}
impl Repo {
    fn parse(s: &str) -> Option<Self> {
        let (a, b) = s.split_once('/')?;
        (name(a, false) && name(b, true)).then(|| Self {
            owner: a.into(),
            repo: b.into(),
        })
    }
    fn full(&self) -> String {
        format!("{}/{}", self.owner, self.repo)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ListKind { Prs, Issues }
impl ListKind {
    fn endpoint(self) -> &'static str { match self { Self::Prs=>"pulls", Self::Issues=>"issues" } }
    fn label(self) -> &'static str { match self { Self::Prs=>"Pull requests", Self::Issues=>"Issues" } }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ListState { Open, Closed, All }
impl ListState {
    fn parse(value:&str)->Option<Self>{match value{"open"=>Some(Self::Open),"closed"=>Some(Self::Closed),"all"=>Some(Self::All),_=>None}}
    fn word(self)->&'static str{match self{Self::Open=>"open",Self::Closed=>"closed",Self::All=>"all"}}
    fn accepts(self,state:&str)->bool{matches!(state,"open"|"closed")&&(self==Self::All||state==self.word())}
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ListRead {
    installation:u64, repo:Repo, kind:ListKind, state:ListState, page:u8,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ReadOp {
    Repos,
    Repo(Repo),
    Issue(Repo, u64),
    Pr(Repo, u64),
    Diff(Repo, u64),
    List(ListRead),
}
pub(super) fn command(prompt: &str) -> Option<Result<ReadOp>> {
    let words: Vec<_> = prompt.split_whitespace().collect();
    if words.first() != Some(&"/connector") || words.get(1) != Some(&"github") {
        return None;
    }
    if words.get(2).is_some_and(|w|matches!(*w,"prs"|"issues")){
        let parsed=(||{
            let [kind,install,repo,state,page]=&words[2..] else{return None;};
            if !install.bytes().all(|b|b.is_ascii_digit())||!page.bytes().all(|b|b.is_ascii_digit()){return None;}
            let installation=install.parse::<u64>().ok().filter(|n|*n>0)?;
            let page=page.parse::<u8>().ok().filter(|n|(1..=3).contains(n))?;
            Some(ReadOp::List(ListRead{installation,repo:Repo::parse(repo)?,kind:if *kind=="prs"{ListKind::Prs}else{ListKind::Issues},state:ListState::parse(state)?,page}))
        })();
        return Some(parsed.ok_or(LIST_HELP));
    }
    let op = match &words[2..] {
        [] | ["repos"] => Some(ReadOp::Repos),
        ["repo", r] => Repo::parse(r).map(ReadOp::Repo),
        [kind, r, n] if matches!(*kind, "issue" | "pr" | "diff") => {
            let repo = Repo::parse(r);
            let number = n
                .parse::<u64>()
                .ok()
                .filter(|n| *n > 0 && *n <= u32::MAX as u64);
            repo.zip(number).map(|(r, n)| match *kind {
                "issue" => ReadOp::Issue(r, n),
                "pr" => ReadOp::Pr(r, n),
                _ => ReadOp::Diff(r, n),
            })
        }
        _ => None,
    };
    Some(op.ok_or(HELP))
}
#[derive(Clone)]
enum Get {
    User,
    Installs,
    Repos(u64),
    Repo(Repo),
    Issue(Repo, u64),
    Pr(Repo, u64),
    Diff(Repo, u64),
    List(ListRead),
}
impl Get {
    fn path(&self) -> String {
        match self {
            Self::User => "/user".into(),
            Self::Installs => "/user/installations?per_page=5".into(),
            Self::Repos(id) => format!("/user/installations/{id}/repositories?per_page=10"),
            Self::Repo(r) => format!("/repos/{}", r.full()),
            Self::Issue(r, n) => format!("/repos/{}/issues/{n}", r.full()),
            Self::Pr(r, n) | Self::Diff(r, n) => format!("/repos/{}/pulls/{n}", r.full()),
            Self::List(v)=>format!("/repos/{}/{}?state={}&sort=created&direction=desc&per_page=10&page={}",v.repo.full(),v.kind.endpoint(),v.state.word(),v.page),
        }
    }
    fn diff(&self) -> bool {
        matches!(self, Self::Diff(..))
    }
}
enum Data {
    Json(Value),
    Diff(String),
}
fn get_at(base: &str, request: &Get, token: &str) -> Result<Data> {
    if !valid_secret(token, "ghu_") {
        return Err(BAD);
    }
    let url = format!("{base}{}", request.path());
    let r = agent()
        .get(&url)
        .set("Authorization", &format!("Bearer {token}"))
        .set(
            "Accept",
            if request.diff() {
                "application/vnd.github.diff"
            } else {
                "application/vnd.github+json"
            },
        )
        .set("X-GitHub-Api-Version", "2026-03-10")
        .set("User-Agent", "Vestra-PM-GitHub-App")
        .call()
        .map_err(status)?;
    let mime = r
        .header("Content-Type")
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if request.diff() {
        if !matches!(
            mime.as_str(),
            "application/vnd.github.diff" | "application/vnd.github.v3.diff" | "text/plain"
        ) {
            return Err(BAD);
        }
        String::from_utf8(bytes(r, 65536)?)
            .map(Data::Diff)
            .map_err(|_| BAD)
    } else {
        if !matches!(
            mime.as_str(),
            "application/json" | "application/vnd.github+json"
        ) {
            return Err(BAD);
        }
        serde_json::from_slice(&bytes(r, 1_000_000)?)
            .map(Data::Json)
            .map_err(|_| BAD)
    }
}
fn get(request: &Get, token: &str) -> Result<Data> {
    get_at(API, request, token)
}
fn json(v: Data) -> Result<Value> {
    if let Data::Json(j) = v {
        Ok(j)
    } else {
        Err(BAD)
    }
}
fn installation_ids(v: &Value) -> Result<Vec<u64>> {
    let list = v["installations"]
        .as_array()
        .filter(|x| !x.is_empty() && x.len() <= 5)
        .ok_or(INSTALL)?;
    let mut ids = Vec::new();
    let mut app = None;
    for row in list {
        let id = row["id"]
            .as_u64()
            .filter(|n| *n > 0 && !ids.contains(n))
            .ok_or(BAD)?;
        let app_id = row["app_id"].as_u64().filter(|n| *n > 0).ok_or(BAD)?;
        if app.replace(app_id).is_some_and(|old| old != app_id) || !row["suspended_at"].is_null() {
            return Err(INSTALL);
        }
        let p = row["permissions"].as_object().ok_or(INSTALL)?;
        // Actual app installation permissions are authority; user repo permissions may
        // be broader, but the app itself must have ONLY these named read permissions.
        if p.len() != 3
            || ["metadata", "issues", "pull_requests"]
                .iter()
                .any(|k| p.get(*k).and_then(Value::as_str) != Some("read"))
        {
            return Err(INSTALL);
        }
        ids.push(id);
    }
    Ok(ids)
}
fn verify_account(
    token: &str,
    p: &Permit,
    expected: Option<&Account>,
    mut send: impl FnMut(&Get, &str) -> Result<Data>,
) -> Result<Account> {
    let user = Account::from(&json(p.call(|| send(&Get::User, token))?)?)?;
    if expected.is_some_and(|account| account != &user) {
        return Err(REAUTH);
    }
    installation_ids(&json(p.call(|| send(&Get::Installs, token))?)?)?;
    Ok(user)
}
fn token_response(
    id: &str,
    key: &str,
    v: &Value,
    prior: Option<&Credential>,
    at: i64,
    p: &Permit,
    identity: impl FnOnce(&str, &Permit) -> Result<Account>,
) -> Result<Credential> {
    if v.get("error").is_some() {
        return Err(REAUTH);
    }
    if v["scope"].as_str() != Some("")
        || !v["token_type"]
            .as_str()
            .is_some_and(|s| s.eq_ignore_ascii_case("bearer"))
        || v["expires_in"].as_i64() != Some(28800)
        || v["refresh_token_expires_in"].as_i64() != Some(15897600)
    {
        return Err(BAD);
    }
    let access = v["access_token"]
        .as_str()
        .filter(|s| valid_secret(s, "ghu_"))
        .ok_or(BAD)?;
    let refresh = v["refresh_token"]
        .as_str()
        .filter(|s| valid_secret(s, "ghr_"))
        .ok_or(BAD)?;
    if prior.is_some_and(|c| !c.valid(id, key) || c.access == access || c.refresh == refresh) {
        return Err(BAD);
    }
    p.check()?;
    let account = identity(access, p)?;
    p.check()?;
    if prior.is_some_and(|c| c.account != account) {
        return Err(REAUTH);
    }
    Ok(Credential {
        client: id.into(),
        root: key.into(),
        account,
        access: access.into(),
        refresh: refresh.into(),
        expires: at.checked_add(28800).ok_or(BAD)?,
        refresh_expires: at.checked_add(15897600).ok_or(BAD)?,
    })
}
fn refresh_with(
    id: &str,
    key: &str,
    c: &Credential,
    p: &Permit,
    send: impl FnOnce(&Form) -> Result<Value>,
    identity: impl FnOnce(&str, &Permit) -> Result<Account>,
) -> Result<Credential> {
    if !c.valid(id, key) || c.refresh_expires <= now() {
        return Err(REAUTH);
    }
    let form = vec![
        ("client_id", id.into()),
        ("grant_type", "refresh_token".into()),
        ("refresh_token", c.refresh.clone()),
    ];
    let at = now();
    let response = p.call(|| send(&form))?;
    token_response(id, key, &response, Some(c), at, p, identity)
}
fn pause(p: &Permit, d: Duration, deadline: Instant) -> Result<()> {
    let end = Instant::now() + d;
    loop {
        p.check()?;
        if Instant::now() >= deadline {
            return Err(TIMEOUT);
        }
        if Instant::now() >= end {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}
fn device_with(
    id: &str,
    key: &str,
    p: &Permit,
    mut send: impl FnMut(bool, &Form) -> Result<Value>,
    emit: impl FnOnce(String) -> Result<()>,
    mut wait: impl FnMut(&Permit, Duration, Instant) -> Result<()>,
    identity: impl FnOnce(&str, &Permit) -> Result<Account>,
) -> Result<Credential> {
    let v = p.call(|| send(true, &vec![("client_id", id.into())]))?;
    let code = v["device_code"]
        .as_str()
        .filter(|s| s.len() >= 8 && s.len() <= 256 && s.bytes().all(|b| b.is_ascii_graphic()))
        .ok_or(BAD)?;
    let user = v["user_code"]
        .as_str()
        .filter(|s| {
            s.len() == 9
                && s.as_bytes()[4] == b'-'
                && s.bytes()
                    .enumerate()
                    .all(|(i, b)| i == 4 || b.is_ascii_uppercase() || b.is_ascii_digit())
        })
        .ok_or(BAD)?;
    if v["verification_uri"].as_str() != Some(VERIFY) {
        return Err(BAD);
    }
    let expiry = v["expires_in"]
        .as_u64()
        .filter(|n| *n > 0 && *n <= 900)
        .ok_or(BAD)?;
    let mut interval = v["interval"]
        .as_u64()
        .filter(|n| *n >= 5 && *n <= 60)
        .ok_or(BAD)?;
    let deadline = Instant::now() + Duration::from_secs(expiry);
    p.check()?;
    emit(user.into())?;
    loop {
        wait(p, Duration::from_secs(interval), deadline)?;
        if Instant::now() >= deadline {
            return Err(TIMEOUT);
        }
        let answer = p.call(|| {
            send(
                false,
                &vec![
                    ("client_id", id.into()),
                    ("device_code", code.into()),
                    (
                        "grant_type",
                        "urn:ietf:params:oauth:grant-type:device_code".into(),
                    ),
                ],
            )
        })?;
        if Instant::now() >= deadline {
            return Err(TIMEOUT);
        }
        match answer["error"].as_str() {
            Some("authorization_pending") => continue,
            Some("slow_down") => {
                let minimum = interval.saturating_add(5);
                interval = answer["interval"].as_u64().unwrap_or(minimum).max(minimum);
                if interval > 120 {
                    return Err(TIMEOUT);
                }
            }
            Some("access_denied") => return Err(CANCEL),
            Some("expired_token") => return Err(TIMEOUT),
            Some(_) => return Err(REAUTH),
            None => return token_response(id, key, &answer, None, now(), p, identity),
        }
    }
}
#[derive(Clone)]
struct Member {
    repo: Repo,
    id: u64,
}
fn members(v: &Value) -> Result<Vec<Member>> {
    let rows = v["repositories"]
        .as_array()
        .filter(|r| r.len() <= 10)
        .ok_or(BAD)?;
    let mut result = Vec::new();
    for row in rows {
        let repo = Repo::parse(row["full_name"].as_str().ok_or(BAD)?).ok_or(BAD)?;
        let id = row["id"].as_u64().filter(|n| *n > 0).ok_or(BAD)?;
        if row["permissions"]["pull"] != true {
            continue;
        }
        result.push(Member { repo, id });
    }
    Ok(result)
}
fn safe(s: &str, max: usize) -> String {
    let mut out = String::new();
    for c in s.chars().take(max) {
        if c.is_control() && c != '\n' {
            continue;
        }
        if matches!(
            c,
            '\\' | '[' | ']' | '<' | '>' | '!' | '*' | '_' | '#' | '`' | '(' | ')' | '|' | '~'
        ) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}
fn list_rows(list:&ListRead,repo_id:u64,value:&Value)->Result<String>{
    let rows=value.as_array().filter(|rows|rows.len()<=10).ok_or(BAD)?;
    let expected_url=format!("{API}/repos/{}",list.repo.full());
    let mut seen=std::collections::BTreeSet::new();
    let mut shown=0usize;let mut skipped=0usize;
    let mut out=format!("{DATA_MARK}\n\nGitHub App · {} · {} · installation {} · state {} · page {}\n\n",list.kind.label(),safe(&list.repo.full(),201),list.installation,list.state.word(),list.page);
    for row in rows{
        let number=row["number"].as_u64().filter(|n|*n>0&&*n<=u32::MAX as u64&&seen.insert(*n)).ok_or(BAD)?;
        let state=row["state"].as_str().filter(|s|list.state.accepts(s)).ok_or(BAD)?;
        match list.kind{
            ListKind::Prs if row["base"]["repo"]["id"].as_u64()!=Some(repo_id)=>return Err(BAD),
            ListKind::Issues=>{
                if row["repository_url"].as_str()!=Some(expected_url.as_str()){return Err(BAD);}
                // GitHub issues endpoint includes pull requests; do not mislabel them.
                if let Some(pr)=row.get("pull_request"){
                    if !pr.is_object(){return Err(BAD);}skipped+=1;continue;
                }
            },
            _=>{}
        }
        let title=row["title"].as_str().filter(|s|!s.trim().is_empty()).ok_or(BAD)?;
        let title=safe(&title.replace(['\r','\n']," "),500);
        out.push_str(&format!("- #{} · {} · {}\n",number,state,title));shown+=1;
    }
    if shown==0{out.push_str("No matching entries on this page.\n");}
    out.push_str(&format!("\n{} matching entries from {} API rows; {} pull request rows excluded. Only this requested page (maximum 10 rows). Pages 1–3 are explicit; no automatic pagination.",shown,rows.len(),skipped));
    Ok(out)
}
#[cfg(test)]
fn fixtures()->&'static std::sync::Mutex<std::collections::BTreeMap<String,(Credential,String)>>{
    static MAP:std::sync::OnceLock<std::sync::Mutex<std::collections::BTreeMap<String,(Credential,String)>>>=std::sync::OnceLock::new();MAP.get_or_init(Default::default)
}
pub(super) struct Lease {
    pub(super) permit: Permit,
    credential: Credential,
}
impl Lease {
    pub(super) fn contains_key(&self, value: &str) -> bool {
        value.contains(&self.credential.access) || value.contains(&self.credential.refresh)
    }
    fn access(&self) -> Result<()> {
        self.permit.check()?;
        if self.credential.expires <= now() {
            Err(REAUTH)
        } else {
            Ok(())
        }
    }
    fn scrub(&self, s: String) -> String {
        s.replace(&self.credential.access, "[credential removed]")
            .replace(&self.credential.refresh, "[credential removed]")
    }
    fn read_with(
        &self,
        op: ReadOp,
        mut send: impl FnMut(&Get, &str) -> Result<Data>,
    ) -> Result<String> {
        self.access()?;
        let mut fetch = |r: &Get| -> Result<Data> {
            self.access()?;
            let v = self.permit.call(|| send(r, &self.credential.access))?;
            self.access()?;
            Ok(match v {
                Data::Json(mut v) => {
                    super::bot_oauth::redact_value(
                        &mut v,
                        &[&self.credential.access, &self.credential.refresh],
                    );
                    Data::Json(v)
                }
                Data::Diff(v) => Data::Diff(self.scrub(v)),
            })
        };
        let user = Account::from(&json(fetch(&Get::User)?)?)?;
        if user != self.credential.account {
            return Err(REAUTH);
        }
        let installation_data=json(fetch(&Get::Installs)?)?;
        let installs=installation_ids(&installation_data)?;
        // Lists never search a different installation, even if the repository is public
        // or appears under another installation. The requested page is one fixed GET.
        if let ReadOp::List(mut list)=op.clone(){
            if !installs.contains(&list.installation){return Err(LIMIT);}
            let app_id=installation_data["installations"].as_array().and_then(|rows|rows.iter().find(|row|row["id"].as_u64()==Some(list.installation))).and_then(|row|row["app_id"].as_u64()).ok_or(INSTALL)?;
            let selected=members(&json(fetch(&Get::Repos(list.installation))?)?)?;
            let mut matches=selected.into_iter().filter(|m|m.repo.full().eq_ignore_ascii_case(&list.repo.full()));
            let m=matches.next().ok_or(LIMIT)?;
            if matches.next().is_some(){return Err(BAD);}
            drop(matches);
            list.repo=m.repo;
            let rows=json(fetch(&Get::List(list.clone()))?)?;
            let content=list_rows(&list,m.id,&rows)?;
            // Reject a public fallback or replaced repository if account or the
            // same selected installation changes while the list is in flight.
            let checked_user=Account::from(&json(fetch(&Get::User)?)?)?;
            if checked_user!=self.credential.account{return Err(REAUTH);}
            let checked_installation_data=json(fetch(&Get::Installs)?)?;
            let checked_installs=installation_ids(&checked_installation_data)?;
            if !checked_installs.contains(&list.installation){return Err(LIMIT);}
            if !checked_installation_data["installations"].as_array().is_some_and(|rows|rows.iter().any(|row|row["id"].as_u64()==Some(list.installation)&&row["app_id"].as_u64()==Some(app_id))){return Err(INSTALL);}
            let checked=members(&json(fetch(&Get::Repos(list.installation))?)?)?;
            let mut matched=checked.into_iter().filter(|member|member.repo.full().eq_ignore_ascii_case(&list.repo.full()));
            if !matched.next().is_some_and(|member|member.id==m.id)||matched.next().is_some(){return Err(LIMIT);}
            self.access()?;
            return Ok(self.scrub(content));
        }
        let wanted = match &op {
            ReadOp::Repos => None,
            ReadOp::Repo(r) | ReadOp::Issue(r, _) | ReadOp::Pr(r, _) | ReadOp::Diff(r, _) => {
                Some(r)
            }
            ReadOp::List(_)=>return Err(BAD),
        };
        let mut found = Vec::new();
        for id in installs {
            for m in members(&json(fetch(&Get::Repos(id))?)?)? {
                if wanted.is_none_or(|r| r.full().eq_ignore_ascii_case(&m.repo.full())) {
                    found.push((id,m));
                }
                if wanted.is_none() && found.len() >= 10 {
                    break;
                }
            }
            if !found.is_empty() && wanted.is_some() || found.len() >= 10 {
                break;
            }
        }
        let mut out = format!("{DATA_MARK}\n\nGitHub App · bounded authorized read\n\n");
        if matches!(op, ReadOp::Repos) {
            for (installation,m) in found {
                out.push_str(&format!("- {} (installation {})\n", safe(&m.repo.full(), 201),installation));
            }
            out.push_str("\nFirst 10 repositories within first five installations only.\n");
            out.push_str(t(LIST_HELP));
        } else {
            let (_,m) = found.into_iter().next().ok_or(LIMIT)?;
            let request = match &op {
                ReadOp::Repo(_) => Get::Repo(m.repo.clone()),
                ReadOp::Issue(_, n) => Get::Issue(m.repo.clone(), *n),
                ReadOp::Pr(_, n) | ReadOp::Diff(_, n) => Get::Pr(m.repo.clone(), *n),
                _ => return Err(BAD),
            };
            let v = json(fetch(&request)?)?;
            let field = |key: &str, max| safe(v[key].as_str().unwrap_or(""), max);
            match request {
                Get::Repo(_) => {
                    if v["id"].as_u64() != Some(m.id)
                        || !v["full_name"]
                            .as_str()
                            .is_some_and(|s| s.eq_ignore_ascii_case(&m.repo.full()))
                    {
                        return Err(BAD);
                    }
                    out.push_str(&format!(
                        "Repository: {}\nDescription: {}\nDefault branch: {}",
                        safe(&m.repo.full(), 201),
                        field("description", 1000),
                        field("default_branch", 200)
                    ));
                }
                Get::Issue(_, n) => {
                    if v["number"].as_u64() != Some(n)
                        || v.get("pull_request").is_some()
                        || v["repository_url"].as_str()
                            != Some(format!("{API}/repos/{}", m.repo.full()).as_str())
                    {
                        return Err(BAD);
                    }
                    out.push_str(&format!(
                        "Issue #{} · {}\nState: {}\n\n{}",
                        n,
                        field("title", 500),
                        field("state", 40),
                        field("body", 10000)
                    ));
                }
                Get::Pr(_, n) => {
                    if v["number"].as_u64() != Some(n)
                        || v["base"]["repo"]["id"].as_u64() != Some(m.id)
                    {
                        return Err(BAD);
                    }
                    out.push_str(&format!(
                        "PR #{} · {}\nState: {}\n\n{}",
                        n,
                        field("title", 500),
                        field("state", 40),
                        field("body", 10000)
                    ));
                    if matches!(op, ReadOp::Diff(..)) {
                        let Data::Diff(d) = fetch(&Get::Diff(m.repo, n))? else {
                            return Err(BAD);
                        };
                        out.push_str("\n\nDiff (bounded, untrusted):\n");
                        out.push_str(&safe(&d, 20000));
                    }
                }
                _ => return Err(BAD),
            }
        }
        self.access()?;
        Ok(self.scrub(out))
    }
    pub(super) fn read(&self, op: ReadOp) -> Result<String> {
        #[cfg(test)]
        {
            let base=fixtures().lock().unwrap().get(&self.credential.root).map(|(_,base)|base.clone());
            if let Some(base)=base{return self.read_with(op,|r,t|get_at(&base,r,t));}
        }
        self.read_with(op, get)
    }
}
enum Event {
    Code(String),
    Done(Result<Credential>),
}
struct Pending {
    permit: Permit,
    rx: Receiver<Event>,
}
pub(super) struct State {
    root: Option<PathBuf>,
    key: Option<String>,
    route: (i64, bool),
    pub(super) enabled: bool,
    account: Option<Account>,
    expiry: i64,
    marker: Arc<AtomicBool>,
    pending: Option<Pending>,
    code: Option<String>,
    open: bool,
    message: Option<&'static str>,
}
impl Default for State {
    fn default() -> Self {
        Self {
            root: None,
            key: None,
            route: (0, false),
            enabled: false,
            account: None,
            expiry: 0,
            marker: Arc::new(AtomicBool::new(false)),
            pending: None,
            code: None,
            open: false,
            message: None,
        }
    }
}
impl Drop for State {
    fn drop(&mut self) {
        self.invalidate();
    }
}
impl State {
    fn invalidate(&mut self) {
        self.marker.store(true, Ordering::Release);
        self.marker = Arc::new(AtomicBool::new(false));
        self.pending = None;
        self.code = None;
        self.open = false;
    }
    pub(super) fn cancel_interactive(&mut self) {
        if self.pending.is_some() {
            self.invalidate();
            self.account = None;
            self.expiry = 0;
            self.message = Some(CANCEL);
        }
    }
    pub(super) fn lease(&self) -> Result<Lease> {
        #[cfg(test)]
        if let Some(key)=self.key.as_deref(){
            let credential=fixtures().lock().unwrap().get(key).map(|(c,_)|c.clone());
            if let Some(c)=credential{
                if !c.valid(&c.client,key)||!self.enabled||!self.route.1||self.pending.is_some()||self.account.as_ref()!=Some(&c.account)||self.expiry!=c.expires||c.expires<=now().saturating_add(60){return Err(NOT_CONNECTED);}
                return Ok(Lease{permit:Permit::new(self.marker.clone()),credential:c});
            }
        }
        let id = client().ok_or(UNCONFIGURED)?;
        let key = self.key.as_deref().ok_or(STORAGE)?;
        if !self.enabled
            || !self.route.1
            || self.pending.is_some()
            || self.expiry <= now().saturating_add(60)
        {
            return Err(NOT_CONNECTED);
        }
        let c = load(key)?
            .filter(|c| {
                c.valid(id, key)
                    && self.account.as_ref() == Some(&c.account)
                    && c.expires == self.expiry
            })
            .ok_or(REAUTH)?;
        Ok(Lease {
            permit: Permit::new(self.marker.clone()),
            credential: c,
        })
    }
    pub(super) fn current(&self, s: &App, p: &Permit) -> bool {
        self.enabled
            && self.route == route(s)
            && self.route.1
            && self.root == s.store.root
            && self.key == s.store.root.as_deref().and_then(root_key)
            && self.account.is_some()
            && self.expiry > now()
            && Arc::ptr_eq(&p.marker, &self.marker)
            && p.check().is_ok()
    }
    pub(super) fn query_error(&mut self, e: &'static str) {
        if e == REAUTH || e == INSTALL {
            self.invalidate();
            self.account = None;
            self.expiry = 0;
        }
        self.message = Some(e);
    }
}
fn route(s: &App) -> (i64, bool) {
    (
        s.bot_ui.active,
        !s.notch
            && (s.bot_ui.active == 0 || bot_view::active(s).is_some())
            && bot_view::scope(s).is_none()
            && bot_view::allows(s, crate::bots::Builtin::Workspace),
    )
}
pub(super) fn sync(s: &mut App) -> bool {
    let root = s.store.root.clone();
    let key = root.as_deref().and_then(root_key);
    let route = route(s);
    let st = &mut s.bot_ui.connectors.github;
    if st.root != root || st.key != key {
        let mut next = State::default();
        next.root = root;
        next.route = route;
        next.key = key;
        next.enabled = next
            .key
            .as_deref()
            .is_some_and(|k| s.store.setting(SETTING).as_deref() == Some(k));
        *st = next;
        return true;
    }
    if st.route != route {
        st.cancel_interactive();
        st.invalidate();
        st.route = route;
        return true;
    }
    false
}
fn toggle(s: &mut App, on: bool) {
    sync(s);
    let st = &mut s.bot_ui.connectors.github;
    let Some(key) = st.key.clone() else {
        return;
    };
    st.invalidate();
    st.account = None;
    st.expiry = 0;
    st.enabled = false;
    if s.store
        .write(|db| vestra_core::write_setting(db, SETTING, if on { &key } else { "" }))
        .is_none()
    {
        st.message = Some(STORAGE);
        return;
    }
    st.enabled = on;
    st.message = None;
}
fn remove(s: &mut App) {
    sync(s);
    let st = &mut s.bot_ui.connectors.github;
    st.invalidate();
    st.account = None;
    st.expiry = 0;
    if let Some(key) = st.key.as_deref() {
        st.message = Some(if forget(key).is_ok() {
            "GitHub credentials removed locally. Revoke app authorization in GitHub account settings separately."
        } else {
            STORAGE
        });
    }
}
fn start(s: &mut App, new: bool) {
    sync(s);
    let st = &mut s.bot_ui.connectors.github;
    if !st.enabled || !st.route.1 || st.pending.is_some() {
        return;
    }
    let (Some(id), Some(key)) = (client(), st.key.clone()) else {
        st.message = Some(UNCONFIGURED);
        return;
    };
    st.invalidate();
    st.account = None;
    st.expiry = 0;
    st.message = None;
    let old = if new {
        None
    } else {
        match load(&key) {
            Ok(Some(c)) if c.valid(id, &key) => Some(c),
            _ => {
                st.message = Some(REAUTH);
                return;
            }
        }
    };
    let p = Permit::new(st.marker.clone());
    let work = p.clone();
    let (tx, rx) = mpsc::channel();
    st.pending = Some(Pending { permit: p, rx });
    std::thread::spawn(move || {
        let r = if let Some(old) = old {
            if old.expires <= now().saturating_add(60) {
                refresh_with(
                    id,
                    &key,
                    &old,
                    &work,
                    |f| post(false, f),
                    |access, p| verify_account(access, p, Some(&old.account), get),
                )
            } else {
                verify_account(&old.access, &work, Some(&old.account), get).map(|_| old)
            }
        } else {
            device_with(
                id,
                &key,
                &work,
                post,
                |code| tx.send(Event::Code(code)).map_err(|_| CANCEL),
                pause,
                |access, p| verify_account(access, p, None, get),
            )
        };
        if work.check().is_ok() {
            let _ = tx.send(Event::Done(r));
        }
    });
}
pub(super) fn poll(s: &mut App, tx: &mut Tx) -> bool {
    if s.notch {
        return false;
    }
    let changed = sync(s);
    let st = &mut s.bot_ui.connectors.github;
    if st.open {
        st.open = false;
        if st.code.is_some()
            && st
                .pending
                .as_ref()
                .is_some_and(|p| p.permit.check().is_ok())
            && tx.open_url(VERIFY).is_err()
        {
            st.cancel_interactive();
        }
        return true;
    }
    let Some(p) = &st.pending else {
        return changed;
    };
    if p.permit.check().is_err() {
        st.cancel_interactive();
        return true;
    }
    match p.rx.try_recv() {
        Ok(Event::Code(code)) => {
            st.code = Some(code);
            tx.wake_after(Duration::from_millis(150));
            true
        }
        Ok(Event::Done(result)) => {
            st.pending = None;
            st.code = None;
            st.open = false;
            match result {
                Ok(c)
                    if client()
                        .is_some_and(|id| st.key.as_deref().is_some_and(|k| c.valid(id, k)))
                        && st.route.1 =>
                {
                    if save(&c.root, &c).is_ok() {
                        st.account = Some(c.account);
                        st.expiry = c.expires;
                        st.message = None;
                    } else {
                        st.invalidate();
                        st.message = Some(STORAGE);
                    }
                }
                Err(e) => {
                    st.invalidate();
                    st.message = Some(e);
                }
                _ => {
                    st.invalidate();
                    st.message = Some(BAD);
                }
            }
            true
        }
        Err(TryRecvError::Empty) => {
            tx.wake_after(Duration::from_millis(150));
            changed
        }
        _ => {
            st.cancel_interactive();
            true
        }
    }
}
pub(super) fn pane(s: &App, k: &Kit) -> El {
    let st = &s.bot_ui.connectors.github;
    let mut panel = col().w_full().gap(7.).child(
        row()
            .w_full()
            .center_y()
            .gap(8.)
            .child(bot_view::label("GitHub App OAuth beta", k))
            .child(spacer())
            .child(
                btn(
                    None,
                    t(if st.enabled {
                        "Disable GitHub OAuth"
                    } else {
                        "Enable GitHub OAuth"
                    }),
                    Look::Outline,
                    false,
                    k,
                )
                .key(if st.enabled {
                    "connector-github-oauth-beta-disable"
                } else {
                    "connector-github-oauth-beta-enable"
                })
                .on_press(|s: &mut App| {
                    let on = !s.bot_ui.connectors.github.enabled;
                    toggle(s, on)
                }),
            ),
    );
    if !st.enabled {
        return panel;
    }
    let status = if client().is_none() {
        UNCONFIGURED
    } else if st.pending.is_some() {
        "Verifying…"
    } else if st.account.is_some() && st.expiry > now() {
        "Connected"
    } else {
        "Not connected"
    };
    let mut card=col().w_full().padding(10.).gap(5.).radius(8.).border(1.,k.c.border_muted).key("connector-github-oauth")
        .child(bot_view::label("GitHub App (device flow)",k)).child(bot_view::hint(t(status),k))
        .child(bot_view::hint(t("Read-only installed repositories. Owner installation and Metadata, Issues and Pull requests read permissions are required."),k))
        .child(bot_view::hint(t("No automatic fallback to manual tokens. Verify or refresh saved authorization explicitly."),k))
        .child(bot_view::hint(t(HELP),k));
    if let Some(a) = &st.account {
        card = card.child(text(&a.login).font(face(12., 500.)));
    }
    if let Some(m) = st.message {
        card = card.child(bot_view::hint(t(m), k));
    }
    if let Some(code) = &st.code {
        card = card
            .child(bot_view::label(code, k))
            .child(bot_view::hint(
                t("Enter this temporary code only on GitHub's device page."),
                k,
            ))
            .child(
                btn(None, t("Open GitHub device page"), Look::Outline, false, k)
                    .key("connector-github-oauth-open-device")
                    .on_press(|s: &mut App| s.bot_ui.connectors.github.open = true),
            );
    }
    if st.pending.is_some() {
        card = card.child(
            btn(None, t("Cancel"), Look::Outline, false, k)
                .key("connector-github-oauth-cancel")
                .on_press(|s: &mut App| s.bot_ui.connectors.github.cancel_interactive()),
        );
    } else {
        if client().is_some() {
            card = card
                .child(
                    btn(
                        None,
                        t("Start GitHub device sign-in"),
                        Look::Outline,
                        false,
                        k,
                    )
                    .key("connector-github-oauth-signin")
                    .on_press(|s: &mut App| start(s, true)),
                )
                .child(
                    btn(
                        None,
                        t("Verify or refresh saved authorization"),
                        Look::Outline,
                        false,
                        k,
                    )
                    .key("connector-github-oauth-verify")
                    .on_press(|s: &mut App| start(s, false)),
                );
        }
        card = card.child(
            btn(
                None,
                t("Remove GitHub credential locally"),
                Look::Danger,
                false,
                k,
            )
            .key("connector-github-oauth-remove-local")
            .on_press(remove),
        );
    }
    if st.account.is_some()&&st.expiry>now(){card=card.child(bot_view::hint(t(LIST_HELP),k));}
    panel = panel.child(card);
    panel
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json as j;
    use std::{
        io::{Read, Write},
        net::{TcpListener, TcpStream},
    };
    const ID: &str = "Iv1.syntheticfixture";
    const ROOT: &str = "fixture-root";
    const ACCESS: &str = "ghu_fixture_access_000000001";
    const REFRESH: &str = "ghr_fixture_refresh_000000001";
    const ACCESS2: &str = "ghu_fixture_access_000000002";
    const REFRESH2: &str = "ghr_fixture_refresh_000000002";
    fn permit() -> Permit {
        Permit::new(Arc::new(AtomicBool::new(false)))
    }
    fn account() -> Account {
        Account {
            id: 72,
            login: "fixture-user".into(),
        }
    }
    fn token(access: &str, refresh: &str) -> Value {
        j!({"access_token":access,"refresh_token":refresh,"scope":"","token_type":"bearer","expires_in":28800,"refresh_token_expires_in":15897600})
    }
    fn credential(root: &str) -> Credential {
        Credential {
            client: ID.into(),
            root: root.into(),
            account: account(),
            access: ACCESS.into(),
            refresh: REFRESH.into(),
            expires: now() + 28800,
            refresh_expires: now() + 15897600,
        }
    }
    fn user() -> Value {
        j!({"id":72,"login":"fixture-user","unneeded_private_field":"discard"})
    }
    fn installs() -> Value {
        j!({"total_count":1,"installations":[{"id":1,"app_id":33,"suspended_at":null,"permissions":{"metadata":"read","issues":"read","pull_requests":"read"}}]})
    }
    fn repositories() -> Value {
        j!({"total_count":1,"repositories":[{"id":91,"full_name":"owner/repo","permissions":{"pull":true,"push":true}}]})
    }
    fn pull() -> Value {
        j!({"number":5,"base":{"repo":{"id":91}},"title":"Fixture PR","state":"open","body":"Local fixture summary"})
    }
    fn request(stream: &mut TcpStream) -> (String, String, String) {
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut b = Vec::new();
        let mut byte = [0];
        loop {
            stream.read_exact(&mut byte).unwrap();
            b.push(byte[0]);
            if b.ends_with(b"\r\n\r\n") {
                break;
            }
            assert!(b.len() < 8192);
        }
        let h = String::from_utf8(b).unwrap();
        let length = h
            .lines()
            .find_map(|s| {
                s.to_ascii_lowercase()
                    .strip_prefix("content-length: ")
                    .map(str::to_owned)
            })
            .map(|n| n.parse::<usize>().unwrap())
            .unwrap_or(0);
        let mut body = vec![0; length];
        stream.read_exact(&mut body).unwrap();
        let request = h.lines().next().unwrap().to_owned();
        (request, h, String::from_utf8(body).unwrap())
    }
    fn send(stream: &mut TcpStream, mime: &str, body: &str) {
        write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
    }
    fn json_send(stream: &mut TcpStream, v: Value) {
        send(stream, "application/json", &v.to_string())
    }
    fn wire_server(
        responses: Vec<(String, Value)>,
    ) -> (String, std::thread::JoinHandle<Vec<String>>) {
        let l = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let worker = std::thread::spawn(move || {
            let mut calls = Vec::new();
            for (expected, v) in responses {
                let (mut s, _) = l.accept().unwrap();
                let (line, h, body) = request(&mut s);
                assert_eq!(line, expected);
                if line.starts_with("POST ") {
                    let pairs: std::collections::BTreeMap<_, _> =
                        url::form_urlencoded::parse(body.as_bytes())
                            .into_owned()
                            .collect();
                    assert_eq!(pairs.get("client_id").map(String::as_str), Some(ID));
                    assert!(!pairs.contains_key("client_secret") && !pairs.contains_key("scope"));
                    if line.contains("/login/device/code") {
                        assert_eq!(pairs.len(), 1);
                    } else if pairs.get("grant_type").map(String::as_str) == Some("refresh_token") {
                        assert_eq!(
                            pairs.get("refresh_token").map(String::as_str),
                            Some(REFRESH)
                        );
                    } else {
                        assert_eq!(
                            pairs.get("grant_type").map(String::as_str),
                            Some("urn:ietf:params:oauth:grant-type:device_code")
                        );
                        assert_eq!(
                            pairs.get("device_code").map(String::as_str),
                            Some("fixture-device-code")
                        );
                    }
                } else {
                    let low = h.to_ascii_lowercase();
                    assert!(low.contains("x-github-api-version: 2026-03-10"));
                    assert!(
                        h.contains(&format!("Bearer {ACCESS}"))
                            || h.contains(&format!("Bearer {ACCESS2}"))
                    );
                    assert!(body.is_empty());
                }
                calls.push(line);
                json_send(&mut s, v);
            }
            calls
        });
        (base, worker)
    }
    #[test]
    fn real_local_device_poll_and_refresh_rotate_exact_account_without_client_secret() {
        let (base, server) = wire_server(vec![
            (
                "POST /login/device/code HTTP/1.1".into(),
                j!({"device_code":"fixture-device-code","user_code":"TEST-1234","verification_uri":VERIFY,"expires_in":900,"interval":5}),
            ),
            (
                "POST /login/oauth/access_token HTTP/1.1".into(),
                j!({"error":"authorization_pending"}),
            ),
            (
                "POST /login/oauth/access_token HTTP/1.1".into(),
                j!({"error":"slow_down","interval":10}),
            ),
            (
                "POST /login/oauth/access_token HTTP/1.1".into(),
                token(ACCESS, REFRESH),
            ),
            ("GET /user HTTP/1.1".into(), user()),
            (
                "GET /user/installations?per_page=5 HTTP/1.1".into(),
                installs(),
            ),
            (
                "POST /login/oauth/access_token HTTP/1.1".into(),
                token(ACCESS2, REFRESH2),
            ),
            ("GET /user HTTP/1.1".into(), user()),
            (
                "GET /user/installations?per_page=5 HTTP/1.1".into(),
                installs(),
            ),
        ]);
        let p = permit();
        let mut waited = Vec::new();
        let c = device_with(
            ID,
            ROOT,
            &p,
            |device, form| {
                post_at(
                    &format!(
                        "{base}{}",
                        if device {
                            "/login/device/code"
                        } else {
                            "/login/oauth/access_token"
                        }
                    ),
                    form,
                )
            },
            |code| {
                assert_eq!(code, "TEST-1234");
                Ok(())
            },
            |_, d, _| {
                waited.push(d.as_secs());
                Ok(())
            },
            |access, p| verify_account(access, p, None, |r, t| get_at(&base, r, t)),
        )
        .unwrap();
        assert_eq!(waited, vec![5, 5, 10]);
        assert!(c.account == account());
        assert_eq!(c.access, ACCESS);
        assert_eq!(c.refresh, REFRESH);
        let rotated = refresh_with(
            ID,
            ROOT,
            &c,
            &p,
            |f| post_at(&format!("{base}/login/oauth/access_token"), f),
            |a, p| verify_account(a, p, Some(&c.account), |r, t| get_at(&base, r, t)),
        )
        .unwrap();
        assert_eq!(rotated.access, ACCESS2);
        assert_eq!(rotated.refresh, REFRESH2);
        assert!(rotated.account == c.account);
        assert_eq!(server.join().unwrap().len(), 9);
    }
    #[test]
    fn rejects_non_app_broad_nonexpiring_and_mismatched_rotation() {
        let p = permit();
        let existing = credential(ROOT);
        for mut bad in [
            token("gho_fixture_access_nonapp", REFRESH),
            token(ACCESS, REFRESH),
            token(ACCESS2, REFRESH2),
        ] {
            if bad["access_token"] == ACCESS {
                bad["expires_in"] = Value::Null;
            }
            if bad["access_token"] == ACCESS2 {
                bad["scope"] = j!("repo");
            }
            assert!(
                token_response(ID, ROOT, &bad, None, now(), &p, |_, _| panic!(
                    "must not verify invalid token"
                ))
                .is_err()
            );
        }
        assert!(
            token_response(
                ID,
                ROOT,
                &token(ACCESS, REFRESH),
                Some(&existing),
                now(),
                &p,
                |_, _| panic!("must reject consumed refresh")
            )
            .is_err()
        );
        assert!(
            token_response(
                ID,
                ROOT,
                &token(ACCESS2, REFRESH2),
                Some(&existing),
                now(),
                &p,
                |_, _| Ok(Account {
                    id: 73,
                    login: "different-user".into()
                })
            )
            .is_err()
        );
        let mut calls = 0;
        assert_eq!(
            verify_account(ACCESS, &p, Some(&account()), |r, _| {
                calls += 1;
                assert!(matches!(r, Get::User));
                Ok(Data::Json(j!({"id":73,"login":"different-user"})))
            })
            .err(),
            Some(REAUTH)
        );
        assert_eq!(calls, 1);
        let mut broad = installs();
        broad["installations"][0]["permissions"]["issues"] = j!("write");
        assert!(installation_ids(&broad).is_err());
        assert!(
            command("/connector github delete owner/repo 5")
                .unwrap()
                .is_err()
        );
        assert!(
            command("/connector github diff owner/../repo 5")
                .unwrap()
                .is_err()
        );
    }
    fn synthetic_diff(lease: &Lease) -> (String, Vec<String>) {
        let l = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let worker = std::thread::spawn(move || {
            let mut calls = Vec::new();
            for i in 0..5 {
                let (mut s, _) = l.accept().unwrap();
                let (line, h, b) = request(&mut s);
                assert!(b.is_empty());
                assert!(h.contains(&format!("Bearer {ACCESS}")));
                calls.push(line.clone());
                match i {
                    0 => {
                        assert_eq!(line, "GET /user HTTP/1.1");
                        json_send(&mut s, user())
                    }
                    1 => {
                        assert_eq!(line, "GET /user/installations?per_page=5 HTTP/1.1");
                        json_send(&mut s, installs())
                    }
                    2 => {
                        assert_eq!(
                            line,
                            "GET /user/installations/1/repositories?per_page=10 HTTP/1.1"
                        );
                        json_send(&mut s, repositories())
                    }
                    3 => {
                        assert_eq!(line, "GET /repos/owner/repo/pulls/5 HTTP/1.1");
                        json_send(&mut s, pull())
                    }
                    _ => {
                        assert_eq!(line, "GET /repos/owner/repo/pulls/5 HTTP/1.1");
                        assert!(
                            h.to_ascii_lowercase()
                                .contains("accept: application/vnd.github.diff")
                        );
                        send(
                            &mut s,
                            "application/vnd.github.v3.diff",
                            &format!(
                                "PRIVATEGITHUBDIFF927 {ACCESS} {REFRESH}\n{}",
                                "synthetic protected diff\n".repeat(800)
                            ),
                        )
                    }
                }
            }
            calls
        });
        let content = lease
            .read_with(
                ReadOp::Diff(Repo::parse("owner/repo").unwrap(), 5),
                |r, t| get_at(&base, r, t),
            )
            .unwrap();
        (content, worker.join().unwrap())
    }
    #[test]
    fn actual_wire_exact_read_diff_and_no_public_fallback() {
        let lease = Lease {
            permit: permit(),
            credential: credential(ROOT),
        };
        let (text, calls) = synthetic_diff(&lease);
        assert_eq!(calls.len(), 5);
        assert!(
            text.starts_with(DATA_MARK)
                && text.len() > 15000
                && text.contains("PRIVATEGITHUBDIFF927")
                && !text.contains(ACCESS)
                && !text.contains(REFRESH)
        );
        let (base, server) = wire_server(vec![
            ("GET /user HTTP/1.1".into(), user()),
            (
                "GET /user/installations?per_page=5 HTTP/1.1".into(),
                installs(),
            ),
            (
                "GET /user/installations/1/repositories?per_page=10 HTTP/1.1".into(),
                repositories(),
            ),
        ]);
        let error = lease
            .read_with(
                ReadOp::Repo(Repo::parse("other/public").unwrap()),
                |r, t| get_at(&base, r, t),
            )
            .unwrap_err();
        assert_eq!(error, LIMIT);
        assert_eq!(server.join().unwrap().len(), 3);
    }
    #[test]
    fn cancellation_after_blocked_request_stops_next_and_landing() {
        let l = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let (ready, started) = mpsc::channel();
        let (go, continue_rx) = mpsc::channel();
        let server = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let (line, _, _) = request(&mut s);
            assert_eq!(line, "GET /user HTTP/1.1");
            ready.send(()).unwrap();
            continue_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            json_send(&mut s, user());
            l.set_nonblocking(true).unwrap();
            assert!(l.accept().is_err());
        });
        let p = permit();
        let lease = Lease {
            permit: p.clone(),
            credential: credential(ROOT),
        };
        let work =
            std::thread::spawn(move || lease.read_with(ReadOp::Repos, |r, t| get_at(&base, r, t)));
        started.recv_timeout(Duration::from_secs(5)).unwrap();
        p.cancel();
        go.send(()).unwrap();
        assert_eq!(work.join().unwrap().unwrap_err(), STALE);
        server.join().unwrap();
    }
    #[test]
    fn repo_issue_pr_are_exact_read_paths_and_number_pinned() {
        for (op, path, result) in [
            (
                ReadOp::Repo(Repo::parse("owner/repo").unwrap()),
                "/repos/owner/repo",
                j!({"id":91,"full_name":"owner/repo","description":"local","default_branch":"main"}),
            ),
            (
                ReadOp::Issue(Repo::parse("owner/repo").unwrap(), 7),
                "/repos/owner/repo/issues/7",
                j!({"number":7,"repository_url":"https://api.github.com/repos/owner/repo","title":"Issue","body":"body","state":"open"}),
            ),
            (
                ReadOp::Pr(Repo::parse("owner/repo").unwrap(), 5),
                "/repos/owner/repo/pulls/5",
                pull(),
            ),
        ] {
            let (base, server) = wire_server(vec![
                ("GET /user HTTP/1.1".into(), user()),
                (
                    "GET /user/installations?per_page=5 HTTP/1.1".into(),
                    installs(),
                ),
                (
                    "GET /user/installations/1/repositories?per_page=10 HTTP/1.1".into(),
                    repositories(),
                ),
                (format!("GET {path} HTTP/1.1"), result),
            ]);
            let lease = Lease {
                permit: permit(),
                credential: credential(ROOT),
            };
            assert!(
                lease
                    .read_with(op, |r, t| get_at(&base, r, t))
                    .unwrap()
                    .starts_with(DATA_MARK)
            );
            assert_eq!(server.join().unwrap().len(), 4);
        }
    }
    #[cfg(windows)]
    #[test]
    fn synthetic_windows_vault_atomic_record_and_local_removal() {
        let root = format!("synthetic-github-{}", getrandom::u64().unwrap());
        let c = credential(&root);
        write_entry(&root, &c).unwrap();
        let raw = entry(&root).unwrap().get_password().unwrap();
        let restored: Credential = serde_json::from_str(&raw).unwrap();
        assert!(
            restored.valid(ID, &root)
                && restored.account == c.account
                && restored.access == ACCESS
                && restored.refresh == REFRESH
        );
        delete_entry(&root).unwrap();
        assert!(matches!(
            entry(&root).unwrap().get_password(),
            Err(keyring::Error::NoEntry)
        ));
    }
    #[test]
    fn native_protected_diff_landing_and_restart_never_replay_remote_model() {
        use crate::pages::{
            assistant, bot_connectors,
            migration_gate_tests::{ENV, fixture_workspace},
            test_model::{nothing, open_with, receiver, talk},
        };
        let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
        let dir = fixture_workspace();
        let (base, inbox) = receiver();
        let mut app = open_with(&dir, &base, "one");
        sync(&mut app);
        let st = &mut app.bot_ui.connectors.github;
        st.enabled = true;
        st.account = Some(account());
        st.expiry = now() + 28800;
        let lease = Lease {
            permit: Permit::new(st.marker.clone()),
            credential: credential(st.key.as_deref().unwrap()),
        };
        let (text, _) = synthetic_diff(&lease);
        bot_connectors::synthetic_github_waiting(&mut app, lease.permit.clone(), text);
        assert!(bot_connectors::poll_query(&mut app, &mut Tx::default()));
        assert!(
            app.chat
                .thread
                .last()
                .unwrap()
                .1
                .contains("PRIVATEGITHUBDIFF927")
        );
        assert!(crate::pages::bot_fold::private_history(&app));
        nothing(&inbox);
        let held = app.chat.thread.clone();
        assistant::load_chats(&mut app);
        assert_eq!(held, app.chat.thread);
        let request = talk(
            &mut app,
            &inbox,
            "Tell me one fact about birds",
            "Birds have feathers.",
        );
        assert!(
            !request.all().contains("PRIVATEGITHUBDIFF927")
                && !request.all().contains("synthetic protected diff")
                && !request.all().contains(ACCESS)
        );
        nothing(&inbox);
        assert!(app.chat.folding.is_none());
    }

    #[test]
    fn actual_optout_and_copied_root_refuse_late_result_and_unconfigured_never_falls_back() {
        use crate::pages::{assistant, bot_connectors};
        let root = tempfile::tempdir().unwrap();
        let copied = tempfile::tempdir().unwrap();
        let mut app = crate::test_app(root.path());
        bot_view::load(&mut app);
        sync(&mut app);
        toggle(&mut app, true);
        let marker = app.store.setting(SETTING).unwrap();
        let mut other = crate::test_app(copied.path());
        bot_view::load(&mut other);
        other
            .store
            .write(|db| vestra_core::write_setting(db, SETTING, &marker));
        sync(&mut other);
        assert!(!other.bot_ui.connectors.github.enabled);
        assert!(bot_connectors::ask(
            &mut app,
            "/connector github repo owner/repo"
        ));
        assert!(
            app.chat.connector_waiting.is_none()
                && app.chat.thread.last().unwrap().1.contains(t(UNCONFIGURED))
        );
        let st = &mut app.bot_ui.connectors.github;
        st.account = Some(account());
        st.expiry = now() + 28800;
        let permit = Permit::new(st.marker.clone());
        bot_connectors::synthetic_github_waiting(
            &mut app,
            permit,
            format!("{DATA_MARK} LATEPRIVATEGITHUB"),
        );
        toggle(&mut app, false);
        assert!(bot_connectors::poll_query(&mut app, &mut Tx::default()));
        assert!(
            app.chat.connector_waiting.is_none()
                && !app
                    .chat
                    .thread
                    .iter()
                    .any(|(_, w)| w.contains("LATEPRIVATEGITHUB"))
        );
        assistant::load_chats(&mut app);
        assert!(
            !app.chat
                .thread
                .iter()
                .any(|(_, w)| w.contains("LATEPRIVATEGITHUB"))
        );
        assert_eq!(app.store.setting(SETTING).unwrap(), "");
    }

    #[test]
    fn parked_bot_switch_invalidates_github_route_before_landing() {
        use crate::pages::{assistant, bot_connectors};
        let root = tempfile::tempdir().unwrap();
        let mut app = crate::test_app(root.path());
        bot_view::load(&mut app);
        sync(&mut app);
        toggle(&mut app, true);
        let other = bot_view::change(&mut app, |fleet, db| {
            fleet.add(db, "Other GitHub fixture".into(), "QA".into())
        })
        .unwrap();
        let st = &mut app.bot_ui.connectors.github;
        st.account = Some(account());
        st.expiry = now() + 28800;
        let permit = Permit::new(st.marker.clone());
        bot_connectors::synthetic_github_waiting(
            &mut app,
            permit.clone(),
            format!("{DATA_MARK} PARKEDPRIVATEGITHUB"),
        );
        assistant::switch_bot(&mut app, other);
        assert!(
            permit.check().is_err(),
            "switch invalidates even parked worker before next request"
        );
        assistant::switch_bot(&mut app, 0);
        assert!(bot_connectors::poll_query(&mut app, &mut Tx::default()));
        assert!(app.chat.connector_waiting.is_none());
        assert!(
            !app.chat
                .thread
                .iter()
                .any(|(_, w)| w.contains("PARKEDPRIVATEGITHUB"))
        );
    }

    #[test]
    fn github_lists_exact_selected_installation_repository_and_bounded_page() {
        let op=command("/connector github prs 1 owner/repo open 2").unwrap().expect("typed bounded PR list command");
        let (base,server)=wire_server(vec![
            ("GET /user HTTP/1.1".into(),user()),
            ("GET /user/installations?per_page=5 HTTP/1.1".into(),installs()),
            ("GET /user/installations/1/repositories?per_page=10 HTTP/1.1".into(),repositories()),
            ("GET /repos/owner/repo/pulls?state=open&sort=created&direction=desc&per_page=10&page=2 HTTP/1.1".into(),j!([pull(),{"number":6,"base":{"repo":{"id":91}},"title":"PRIVATE_GH_LIST_372","state":"open","body":"PRIVATE_BODY_NOT_LISTED"}])),

            ("GET /user HTTP/1.1".into(),user()),
            ("GET /user/installations?per_page=5 HTTP/1.1".into(),installs()),
            ("GET /user/installations/1/repositories?per_page=10 HTTP/1.1".into(),repositories()),
        ]);
        let lease=Lease{permit:permit(),credential:credential(ROOT)};
        let result=lease.read_with(op,|r,t|get_at(&base,r,t)).unwrap();
        assert!(result.starts_with(DATA_MARK)&&result.contains("PRIVATE\\_GH\\_LIST\\_372")&&result.contains("page 2"));
        assert!(!result.contains("PRIVATE_BODY_NOT_LISTED")&&!result.contains("PRIVATE\\_BODY\\_NOT\\_LISTED")&&!result.contains(ACCESS)&&!result.contains(REFRESH));
        assert_eq!(server.join().unwrap().len(),7);
    }
    #[test]
    fn github_list_native_no_grant_never_falls_back_to_model() {
        use crate::pages::{migration_gate_tests::{ENV,fixture_workspace},test_model::{nothing,open_with,receiver,submit}};
        let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());let dir=fixture_workspace();let(base,inbox)=receiver();let mut app=open_with(&dir,&base,"one");
        submit(&mut app,"/connector github issues 1 owner/repo closed 1");
        assert!(!app.chat.busy());nothing(&inbox);
        assert!(app.chat.thread.last().unwrap().1.contains(t(UNCONFIGURED)),"valid new command must reach existing explicit no-grant gate rather than unknown syntax");
    }

    fn issue_row(number:u64,state:&str,title:&str)->Value{
        j!({"number":number,"state":state,"title":title,"repository_url":"https://api.github.com/repos/owner/repo","body":"BODY_NOT_LISTED"})
    }
    #[test]
    fn github_lists_issue_filter_and_response_pins() {
        let op=command("/connector github issues 1 owner/repo closed 3").unwrap().unwrap();
        let mut pr=issue_row(8,"closed","PULL_NOT_ISSUE");pr["pull_request"]=j!({"url":"https://api.github.com/repos/owner/repo/pulls/8"});
        let (base,server)=wire_server(vec![
            ("GET /user HTTP/1.1".into(),user()),
            ("GET /user/installations?per_page=5 HTTP/1.1".into(),installs()),
            ("GET /user/installations/1/repositories?per_page=10 HTTP/1.1".into(),repositories()),
            ("GET /repos/owner/repo/issues?state=closed&sort=created&direction=desc&per_page=10&page=3 HTTP/1.1".into(),j!([issue_row(7,"closed",&format!("Actual issue {ACCESS} {REFRESH}")),pr])),

            ("GET /user HTTP/1.1".into(),user()),
            ("GET /user/installations?per_page=5 HTTP/1.1".into(),installs()),
            ("GET /user/installations/1/repositories?per_page=10 HTTP/1.1".into(),repositories()),
        ]);
        let lease=Lease{permit:permit(),credential:credential(ROOT)};
        let result=lease.read_with(op,|r,t|get_at(&base,r,t)).unwrap();
        assert!(result.starts_with(DATA_MARK)&&result.contains("#7")&&result.contains("credential removed")&&result.contains("1 matching entries from 2 API rows; 1 pull request rows excluded"));
        assert!(!result.contains("PULL\\_NOT\\_ISSUE")&&!result.contains("BODY\\_NOT\\_LISTED")&&!result.contains("ghu\\_fixture")&&!result.contains("ghr\\_fixture"));
        assert_eq!(server.join().unwrap().len(),7);
        let ReadOp::List(list)=command("/connector github issues 1 owner/repo closed 1").unwrap().unwrap()else{panic!("list")};
        let mut other=issue_row(7,"closed","Wrong repo");other["repository_url"]=j!("https://api.github.com/repos/other/repo");
        for bad in [j!([issue_row(7,"open","Wrong state")]),j!([other]),j!([issue_row(7,"closed","Duplicate"),issue_row(7,"closed","Duplicate")]),j!(vec![issue_row(7,"closed","Too many");11])]{
            assert_eq!(list_rows(&list,91,&bad).unwrap_err(),BAD);
        }
        let ReadOp::List(prlist)=command("/connector github prs 1 owner/repo all 1").unwrap().unwrap()else{panic!("list")};
        let mut wrong=pull();wrong["base"]["repo"]["id"]=j!(92);
        assert_eq!(list_rows(&prlist,91,&j!([wrong])).unwrap_err(),BAD);
        assert!(list_rows(&prlist,91,&j!([])).unwrap().contains("No matching entries on this page"));
    }
    #[test]
    fn github_lists_refuse_unselected_installation_repo_and_unbounded_input() {
        for bad in ["/connector github prs 0 owner/repo open 1","/connector github prs 1 owner/repo merged 1","/connector github issues 1 owner/repo all 4","/connector github issues 1 owner/repo all 0","/connector github prs 1 owner/repo all 1 extra","/connector github prs 1 owner/../repo open 1","/connector github prs 1 owner/repo open 1?foo"]{
            assert_eq!(command(bad).unwrap().unwrap_err(),LIST_HELP);
        }
        let lease=Lease{permit:permit(),credential:credential(ROOT)};
        let (base,server)=wire_server(vec![("GET /user HTTP/1.1".into(),user()),("GET /user/installations?per_page=5 HTTP/1.1".into(),installs())]);
        assert_eq!(lease.read_with(command("/connector github prs 2 owner/repo all 1").unwrap().unwrap(),|r,t|get_at(&base,r,t)).unwrap_err(),LIMIT);
        assert_eq!(server.join().unwrap().len(),2);
        let (base,server)=wire_server(vec![("GET /user HTTP/1.1".into(),user()),("GET /user/installations?per_page=5 HTTP/1.1".into(),installs()),("GET /user/installations/1/repositories?per_page=10 HTTP/1.1".into(),repositories())]);
        assert_eq!(lease.read_with(command("/connector github issues 1 other/public all 1").unwrap().unwrap(),|r,t|get_at(&base,r,t)).unwrap_err(),LIMIT);
        assert_eq!(server.join().unwrap().len(),3);
    }
    struct FixtureGuard(String);
    impl Drop for FixtureGuard{fn drop(&mut self){fixtures().lock().unwrap().remove(&self.0);}}
    fn fixture_route(app:&mut App,base:String)->FixtureGuard{
        sync(app);toggle(app,true);
        let st=&mut app.bot_ui.connectors.github;
        let root=st.key.clone().unwrap();
        let c=credential(&root);st.account=Some(c.account.clone());st.expiry=c.expires;
        assert!(fixtures().lock().unwrap().insert(root.clone(),(c,base)).is_none());
        FixtureGuard(root)
    }
    #[test]
    fn github_lists_actual_native_composer_protects_local_results_and_no_replay(){
        use crate::pages::{assistant,migration_gate_tests::{ENV,fixture_workspace},test_model::{nothing,open_with,receiver,submit,settle,talk}};
        let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());let dir=fixture_workspace();let(model,inbox)=receiver();let mut app=open_with(&dir,&model,"one");
        let (base,server)=wire_server(vec![
            ("GET /user HTTP/1.1".into(),user()),("GET /user/installations?per_page=5 HTTP/1.1".into(),installs()),("GET /user/installations/1/repositories?per_page=10 HTTP/1.1".into(),repositories()),
            ("GET /repos/owner/repo/issues?state=open&sort=created&direction=desc&per_page=10&page=1 HTTP/1.1".into(),j!([issue_row(7,"open",&format!("PRIVATEGHLIST372 {ACCESS} {REFRESH}"))])),

            ("GET /user HTTP/1.1".into(),user()),
            ("GET /user/installations?per_page=5 HTTP/1.1".into(),installs()),
            ("GET /user/installations/1/repositories?per_page=10 HTTP/1.1".into(),repositories()),
        ]);
        let guard=fixture_route(&mut app,base);
        submit(&mut app,"/connector github issues 1 owner/repo open 1");
        settle(&mut app,|a|!a.chat.busy());assert_eq!(server.join().unwrap().len(),7);
        let result=&app.chat.thread.last().unwrap().1;
        assert!(result.starts_with(DATA_MARK)&&result.contains("PRIVATEGHLIST372")&&result.contains("credential removed"));
        assert!(!result.contains(ACCESS)&&!result.contains(REFRESH));
        assert!(app.chat.deeds.is_empty()&&crate::pages::bot_fold::private_history(&app));nothing(&inbox);
        let held=app.chat.thread.clone();assistant::load_chats(&mut app);assert_eq!(app.chat.thread,held);
        let ordinary=talk(&mut app,&inbox,"Tell me one fact about birds","Birds have feathers.");
        assert!(!ordinary.all().contains("PRIVATEGHLIST372")&&!ordinary.all().contains(ACCESS)&&!ordinary.all().contains(REFRESH));nothing(&inbox);
        assert!(app.chat.folding.is_none());drop(guard);
    }

    #[test]
    fn github_list_revalidates_same_account_installation_membership_after_response(){
        let lease=Lease{permit:permit(),credential:credential(ROOT)};
        for mode in ["account","permission","app","removed","replaced"]{
            let mut replies=vec![
                ("GET /user HTTP/1.1".into(),user()),
                ("GET /user/installations?per_page=5 HTTP/1.1".into(),installs()),
                ("GET /user/installations/1/repositories?per_page=10 HTTP/1.1".into(),repositories()),
                ("GET /repos/owner/repo/pulls?state=open&sort=created&direction=desc&per_page=10&page=1 HTTP/1.1".into(),j!([pull()])),
            ];
            replies.push(("GET /user HTTP/1.1".into(),if mode=="account"{j!({"id":73,"login":"different-user"})}else{user()}));
            if mode!="account"{
                let mut installation=installs();
                if mode=="permission"{installation["installations"][0]["permissions"]["issues"]=j!("write");}else if mode=="app"{installation["installations"][0]["app_id"]=j!(34);}
                replies.push(("GET /user/installations?per_page=5 HTTP/1.1".into(),installation));
                if !matches!(mode,"permission"|"app"){
                    let mut repos=repositories();
                    if mode=="removed"{repos["repositories"]=j!([]);}else{repos["repositories"][0]["id"]=j!(92);}
                    replies.push(("GET /user/installations/1/repositories?per_page=10 HTTP/1.1".into(),repos));
                }
            }
            let count=replies.len();let (base,server)=wire_server(replies);
            let res=lease.read_with(command("/connector github prs 1 owner/repo open 1").unwrap().unwrap(),|r,t|get_at(&base,r,t));
            assert_eq!(res.unwrap_err(),match mode{"account"=>REAUTH,"permission"|"app"=>INSTALL,_=>LIMIT});
            assert_eq!(server.join().unwrap().len(),count);
        }
    }

    #[test]
    fn github_list_malformed_and_ungranted_app_token_prefix_never_persists(){
        use crate::pages::{migration_gate_tests::{ENV,fixture_workspace},test_model::{nothing,open_with,receiver,submit}};
        let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());let dir=fixture_workspace();let(base,inbox)=receiver();let mut app=open_with(&dir,&base,"one");
        for command in [format!("/connector github prs {ACCESS} owner/repo open 1"),format!("/connector github issues 1 owner/{REFRESH} open 1"),format!("/connector github unknown {ACCESS}")]{submit(&mut app,&command);assert!(!app.chat.busy());nothing(&inbox);}
        let raw=app.store.setting("native.chats").unwrap();
        assert!(!raw.contains(ACCESS)&&!raw.contains(REFRESH)&&!app.chat.prompt.text.contains(ACCESS)&&!app.chat.prompt.text.contains(REFRESH));
        assert!(app.chat.thread.iter().filter(|(mine,w)|*mine&&w=="/connector github [credential removed]").count()==3);
    }
}
