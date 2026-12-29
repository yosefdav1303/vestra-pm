//! What a bot may look at outside Vestra: folders, the state of this computer and pages on the
//! user's own network. It only reads, and only where the user allowed it. Nothing a model writes
//! is ever run as a command.

use crate::bots::orders::Look;
use crate::i18n::t;
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};
use url::Url;

mod computer;
mod files;
mod page;
mod reader;
mod window;

pub use reader::{open as document, run_worker};
pub use window::{close, open, sweep};
#[cfg(test)]
pub(crate) use page::probe;

/// What the user allowed one bot to read. Its settings show this and can take it back.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reach {
    pub folders: Vec<PathBuf>,
    /// Hosts on the user's network, such as "192.168.1.1" or "nas.local:5000".
    pub sites: Vec<String>,
    pub computer: bool,
}

/// What the user has to do before something can be read.
#[derive(Clone, Debug, PartialEq)]
pub enum Need {
    Folders(Vec<PathBuf>),
    Computer,
    Site(String),
    /// The page asks for a sign-in, or only shows itself in a browser.
    Window(Url),
}

impl Reach {
    pub fn grant(&mut self, need: &Need) {
        match need {
            Need::Folders(folders) => {
                for folder in folders {
                    if !self.folders.contains(folder) {
                        self.folders.push(folder.clone());
                    }
                }
            }
            Need::Computer => self.computer = true,
            Need::Site(host) if !self.sites.contains(host) => self.sites.push(host.clone()),
            Need::Site(_) | Need::Window(_) => {}
        }
    }

    /// Everything the user allowed, one permission for each folder and page.
    pub fn granted(&self) -> Vec<Need> {
        let folders = self.folders.iter().map(|folder| Need::Folders(vec![folder.clone()]));
        let sites = self.sites.iter().cloned().map(Need::Site);
        folders.chain(self.computer.then_some(Need::Computer)).chain(sites).collect()
    }

    pub fn revoke(&mut self, need: &Need) {
        match need {
            Need::Folders(folders) => self.folders.retain(|held| !folders.contains(held)),
            Need::Computer => self.computer = false,
            Need::Site(host) => self.sites.retain(|held| held != host),
            Need::Window(_) => {}
        }
    }

    fn holds(&self, path: &Path) -> bool {
        self.folders.iter().filter_map(|folder| real(folder)).any(|folder| path.starts_with(folder))
    }
}

/// A look with its place worked out, so the check and the reading mean the same thing.
#[derive(Debug, PartialEq)]
enum Goal {
    Folder(PathBuf),
    Find(String, Vec<PathBuf>),
    File(PathBuf),
    Computer,
    Page(Url),
}

/// The path as the disk knows it, without links and in its own letter case.
fn real(path: &Path) -> Option<PathBuf> {
    let found = std::fs::canonicalize(path).ok()?;
    let text = found.to_string_lossy();
    Some(match text.strip_prefix(r"\\?\") {
        Some(plain) if !plain.starts_with("UNC") => PathBuf::from(plain),
        _ => found,
    })
}

/// A path as the user reads it.
pub fn shown(path: &Path) -> String {
    path.to_string_lossy().trim_start_matches(r"\\?\").to_owned()
}

const KEPT: &str = "Vestra never reads this place, because it holds passwords, keys or program settings.";

/// Names that stand for passwords, keys and what programs keep for themselves. The bot never
/// reads them, also inside a folder the user allowed.
fn secret_name(name: &str) -> bool {
    const PLACES: [&str; 7] =
        ["appdata", "windows", "programdata", "$recycle.bin", "system volume information", "cookies", "login data"];
    const KINDS: [&str; 13] = [
        "pem", "key", "pfx", "p12", "kdbx", "kdb", "ppk", "jks", "keystore", "ovpn", "rdp", "wallet", "agilekeychain",
    ];
    const PARTS: [&str; 14] = [
        "password", "passwd", "kata sandi", "kata-sandi", "kata_sandi", "katasandi", "credential", "kredensial", "secret",
        "token", "id_rsa", "id_ed25519", "seed phrase", "recovery key",
    ];
    let name = name.to_lowercase();
    let kind = name.rsplit_once('.').map(|(_, kind)| kind);
    name.starts_with('.')
        || PLACES.contains(&name.as_str())
        || kind.is_some_and(|kind| KINDS.contains(&kind))
        || PARTS.iter().any(|part| name.contains(part))
        || ["pin", "otp", "wallet.dat"].contains(&name.as_str())
}

/// Whether any part of the path is one of those names.
fn blocked(path: &Path) -> bool {
    let own = crate::store::app_data_dir().is_some_and(|dir| path.starts_with(dir));
    own || judged(path).components().any(|part| matches!(part, Component::Normal(name) if secret_name(&name.to_string_lossy())))
}

/// The part of a path whose names count.
#[cfg(not(test))]
fn judged(path: &Path) -> &Path {
    path
}

/// The tests keep their files in the temp folder, which lies in AppData.
#[cfg(test)]
fn judged(path: &Path) -> &Path {
    static TEMP: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    let temp = TEMP.get_or_init(|| real(&std::env::temp_dir()));
    temp.as_ref().and_then(|temp| path.strip_prefix(temp).ok()).unwrap_or(path)
}

/// Where a search looks when no folder was named and none is allowed yet.
const USUAL: [&str; 3] = ["Documents", "Downloads", "Desktop"];

/// The folders most people keep their files in.
fn known(name: &str) -> Option<PathBuf> {
    let name = name.trim().to_lowercase();
    let kind = match name.as_str() {
        "documents" | "document" | "dokumen" | "my documents" | "dokumen saya" => "Documents",
        "downloads" | "download" | "unduhan" => "Downloads",
        "desktop" => "Desktop",
        "pictures" | "gambar" | "foto" | "photos" => "Pictures",
        "videos" | "video" => "Videos",
        "music" | "musik" => "Music",
        "home" | "~" | "%userprofile%" | "user" => "",
        _ => return None,
    };
    let home = home()?;
    if kind.is_empty() {
        return Some(home);
    }
    moved(kind).or_else(|| Some(home.join(kind)))
}

fn home() -> Option<PathBuf> {
    let name = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from)
}

/// Documents and Desktop often live in OneDrive, so Windows is asked where they are.
#[cfg(all(windows, not(test)))]
fn moved(kind: &str) -> Option<PathBuf> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{
        FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Pictures, FOLDERID_Videos, KF_FLAG_DEFAULT,
        SHGetKnownFolderPath,
    };
    let id = match kind {
        "Documents" => FOLDERID_Documents,
        "Downloads" => FOLDERID_Downloads,
        "Desktop" => FOLDERID_Desktop,
        "Videos" => FOLDERID_Videos,
        "Music" => FOLDERID_Music,
        _ => FOLDERID_Pictures,
    };
    unsafe {
        let words = SHGetKnownFolderPath(&id, KF_FLAG_DEFAULT, None).ok()?;
        let path = words.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(words.as_ptr().cast()));
        path
    }
}

#[cfg(any(not(windows), test))]
fn moved(_: &str) -> Option<PathBuf> {
    None
}

/// Finds the folder or file that was named, without opening anything. A network path is refused
/// before it is touched, because opening one hands the user's sign-in to that server.
fn place(said: &str, reach: &Reach) -> Result<PathBuf, String> {
    let said = said.trim().trim_matches(['"', '\'', '`']).trim();
    // "D:" alone is the folder that a program used there last, and not the drive.
    let drive = said.strip_suffix(':').filter(|letter| letter.len() == 1).map(|_| format!("{said}\\"));
    let said = drive.as_deref().unwrap_or(said);
    let missing = || t("“{0}” was not found on this computer.").replace("{0}", said);
    if vestra_core::on_network(Path::new(said)) {
        return Err(t("Folders on another computer cannot be read yet.").to_owned());
    }
    let tail: Vec<&str> = said.split(['/', '\\']).filter(|part| !part.is_empty()).collect();
    let Some((first, rest)) = tail.split_first() else {
        return Err(missing());
    };
    let path = PathBuf::from(said);
    let tries: Vec<PathBuf> = if path.is_absolute() {
        vec![path]
    } else {
        let below = |folder: PathBuf| rest.iter().fold(folder, |folder, part| folder.join(part));
        let around = USUAL.iter().filter_map(|name| known(name));
        known(first)
            .map(below)
            .into_iter()
            .chain(reach.folders.iter().cloned().chain(around).map(|folder| tail.iter().fold(folder, |f, part| f.join(part))))
            .collect()
    };
    let found = tries.iter().find_map(|path| real(path)).ok_or_else(missing)?;
    if blocked(&found) {
        return Err(t(KEPT).to_owned());
    }
    Ok(found)
}

/// The folders a search goes through when none was named.
fn searched(reach: &Reach) -> Vec<PathBuf> {
    let usual = USUAL.iter().filter_map(|name| known(name));
    let folders: Vec<_> = if reach.folders.is_empty() { usual.collect() } else { reach.folders.clone() };
    folders.iter().filter_map(|folder| real(folder)).collect()
}

/// What the model is told when nothing fits where the user already allowed a search.
fn left_out(reach: &Reach) -> Option<String> {
    let shut = |name: &&str| known(name).and_then(|folder| real(&folder)).is_some_and(|folder| !reach.holds(&folder));
    let names: Vec<_> = USUAL.into_iter().filter(shut).collect();
    let told = "Not searched, because the user has not allowed it yet: {0}. Search there too, one order with \"folder\" for each. Vestra asks the user first.";
    (!names.is_empty()).then(|| told.replace("{0}", &names.join(", ")))
}

fn goal(look: &Look, reach: &Reach, asked: &str) -> Result<Goal, String> {
    Ok(match look {
        Look::Computer => Goal::Computer,
        Look::Page(said) => Goal::Page(page::address(said, asked)?),
        Look::Folder(said) => {
            let path = place(said, reach)?;
            if path.is_file() { Goal::File(path) } else { Goal::Folder(path) }
        }
        Look::File(said) => match place(said, reach) {
            Ok(path) if path.is_dir() => Goal::Folder(path),
            Ok(path) => Goal::File(path),
            // A name alone may stand for a file further down.
            Err(_) if !said.contains(['/', '\\', ':']) && !secret_name(said) => Goal::Find(said.clone(), searched(reach)),
            Err(why) => return Err(why),
        },
        Look::Find { words, folder: Some(said) } => Goal::Find(words.clone(), vec![place(said, reach)?]),
        Look::Find { words, folder: None } => Goal::Find(words.clone(), searched(reach)),
    })
}

/// The web address a look names, from its words alone. `public` asks the network for the name,
/// which already tells its owner something, so an address nobody gave is judged by this one.
pub fn named(look: &Look) -> Option<String> {
    let Look::Page(said) = look else { return None };
    page::named(said)
}

/// A public address among the looks, which the web reader opens instead.
pub fn public(look: &Look) -> Option<String> {
    let Look::Page(said) = look else { return None };
    page::public(said)
}

/// What the user has to allow before this look, if anything.
pub fn missing(look: &Look, reach: &Reach, asked: &str) -> Option<Need> {
    match goal(look, reach, asked).ok()? {
        Goal::Computer => (!reach.computer).then_some(Need::Computer),
        Goal::Page(url) => {
            let host = page::host(&url);
            (!reach.sites.contains(&host)).then_some(Need::Site(host))
        }
        Goal::Folder(path) => (!reach.holds(&path)).then(|| Need::Folders(vec![path])),
        Goal::File(path) => {
            let folder = path.parent().map(Path::to_path_buf).unwrap_or_default();
            (!reach.holds(&path)).then(|| Need::Folders(vec![folder]))
        }
        Goal::Find(_, folders) => {
            let shut: Vec<_> = folders.into_iter().filter(|folder| !reach.holds(folder)).collect();
            (!shut.is_empty()).then_some(Need::Folders(shut))
        }
    }
}

pub enum Shut {
    Need(Need),
    Failed(String),
}

impl From<String> for Shut {
    fn from(words: String) -> Self {
        Self::Failed(words)
    }
}

/// Reads one thing as text for the model. It can take seconds, so call it from a worker thread.
/// `asked` is what the user typed.
pub fn read(look: &Look, reach: &Reach, asked: &str, stopped: &dyn Fn() -> bool) -> Result<String, Shut> {
    if let Some(need) = missing(look, reach, asked) {
        return Err(Shut::Need(need));
    }
    Ok(match goal(look, reach, asked)? {
        Goal::Computer => computer::state(),
        Goal::Folder(path) => files::list(&path)?,
        Goal::File(path) => files::text(&path, asked)?,
        Goal::Find(words, folders) => {
            let (text, any) = files::find(&folders, &words, stopped)?;
            let named = matches!(look, Look::Find { folder: Some(_), .. });
            let more = if any || named { None } else { left_out(reach) };
            [Some(text), more].into_iter().flatten().collect::<Vec<_>>().join("\n")
        }
        Goal::Page(url) => return page::read(&url, reach),
    })
}

/// Hides what looks like a password or a key, in case it stands inside a normal document.
fn without_secrets(text: &str) -> String {
    let (mut inside, mut table, mut named) = (false, None, false);
    let lines = text.lines().map(|line| {
        if line.contains("-----BEGIN") {
            inside = true;
        }
        let lower = line.to_lowercase();
        // Every row under a column that is named after a secret goes. A row of one cell does not
        // end the table yet.
        let row = table.is_some_and(|(cut, _)| line.contains(cut));
        table = match table {
            Some((cut, missed)) => {
                let missed = if row { 0 } else { missed + 1 };
                (missed < 2 && !line.trim().is_empty()).then_some((cut, missed))
            }
            None => column(&lower).map(|cut| (cut, 0)),
        };
        let key = || line.split_whitespace().any(|word| word.starts_with("sk-") && word.len() > 20);
        let told = locks(&lower).any(gives);
        let hide = inside || row || told || named && !line.trim().is_empty() || key();
        // Some documents put each cell on a line of its own.
        named = !told && title(lower.trim()) || named && line.trim().is_empty();
        if line.contains("-----END") {
            inside = false;
        }
        if hide { "[hidden: looks like a password or key]" } else { line }
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// What follows each word in a line that names a secret. "Pinjaman" does not name a PIN.
fn locks(lower: &str) -> impl Iterator<Item = &str> {
    const LOCKS: [&str; 16] = [
        "password", "passwd", "pwd", "kata sandi", "sandi", "passphrase", "pin", "otp", "token", "api key", "api_key",
        "apikey", "secret", "private key", "wpa", "psk",
    ];
    let edge = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
    LOCKS.iter().flat_map(move |word| lower.match_indices(word)).filter_map(move |(at, word)| {
        let after = &lower[at + word.len()..];
        let after = after.strip_prefix('s').unwrap_or(after);
        (edge(lower[..at].chars().next_back()) && edge(after.chars().next())).then_some(after)
    })
}

/// Whether a value comes after the name, as in "password wifi kantor: x" or "pin | 1234".
fn gives(after: &str) -> bool {
    let sign = after.char_indices().find(|(at, c)| match c {
        ':' | '=' | '\t' | '|' => true,
        // "Password, lalu tekan Enter" is a sentence, "password,x" is a row.
        ',' | ';' => after[at + 1..].starts_with(|next: char| !next.is_whitespace()),
        _ => false,
    });
    let value = |at: usize| after[..at].split_whitespace().count() <= 3 && after[at + 1..].contains(char::is_alphanumeric);
    let said = after.trim_start();
    sign.is_some_and(|(at, _)| value(at)) || said.starts_with("is ") || said.starts_with("adalah ")
}

/// Whether these few words are the name of a secret and nothing else.
fn title(bare: &str) -> bool {
    let short = bare.split_whitespace().count() <= 3 && !bare.ends_with(['.', '?', '!']);
    // The border around a key is no name.
    short && !bare.contains("-----") && locks(bare).next().is_some()
}

/// What stands between the cells of a line in which one cell names a secret.
fn column(lower: &str) -> Option<char> {
    ['\t', '|', ',', ';'].into_iter().find(|cut| {
        let mut cells = lower.split(*cut);
        let named = |cell: &str| {
            (matches!(cut, '\t' | '|') || !cell.starts_with(' ')) && title(cell.trim_matches(['"', ' ']))
        };
        lower.contains(*cut) && cells.any(named)
    })
}

#[cfg(test)]
#[path = "look/tests.rs"]
mod tests;
