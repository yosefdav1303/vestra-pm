//! Assistant skills: SKILL.md packs from a GitHub repository, read as instructions only.
//! Nothing from the repository is ever run.

use std::sync::Mutex;

use rune::{El, TextEdit, Tx, col, el, row, text};
use rune_kit::Kit;
use serde_json::{Value, json};

use super::parts::{Look, btn, face};
use super::settings::line;
use crate::i18n::t;
use crate::{App, ui};

const SETTING: &str = "assistant.skills";
const MOST: usize = 60;
const FILES: usize = 16;
const PROMPT_CHARS: usize = 14_000;
/// Names the Assistant keeps for itself.
const TAKEN: [&str; 3] = ["task", "split", "schedule"];

#[derive(Clone, Debug, PartialEq)]
pub struct Skill {
    pub id: String,
    pub title: String,
    pub hint: String,
    pub prompt: String,
    pub source: String,
}

pub struct Pack {
    pub repo: TextEdit,
    pub skills: Vec<Skill>,
    busy: bool,
}

impl Default for Pack {
    fn default() -> Self {
        Pack {
            repo: TextEdit::new(""),
            skills: Vec::new(),
            busy: false,
        }
    }
}

type Fetched = Result<(String, Vec<(String, String)>), String>;
static FETCHED: Mutex<Option<Fetched>> = Mutex::new(None);

fn slugify(value: &str) -> String {
    let mut slug = String::new();
    for letter in value.to_lowercase().chars() {
        if letter.is_ascii_alphanumeric() {
            slug.push(letter);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    slug.truncate(48);
    slug.trim_matches('-').to_owned()
}

pub fn repo_slug(input: &str) -> Option<String> {
    let lower = input.trim().to_lowercase();
    let cut = ["https://github.com/", "http://github.com/", "github.com/"]
        .iter()
        .find(|prefix| lower.starts_with(**prefix))
        .map_or(0, |prefix| prefix.len());
    let cleaned = input.trim()[cut..].trim_end_matches('/');
    let cleaned = cleaned
        .strip_suffix(".git")
        .or_else(|| cleaned.strip_suffix(".GIT"))
        .unwrap_or(cleaned)
        .trim_end_matches('/');
    let (owner, name) = cleaned.split_once('/')?;
    let plain = |part: &str| {
        !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c))
    };
    (plain(owner) && plain(name)).then(|| cleaned.to_owned())
}

fn is_skill_path(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path).to_lowercase();
    name == "skill.md" || name == "antislop.md"
}

/// The `---` block at the top of a skill file, and the text after it.
fn split_front(raw: &str) -> (&str, &str) {
    let raw = raw.trim_start_matches('\u{feff}');
    raw.strip_prefix("---\n")
        .and_then(|rest| rest.split_once("\n---"))
        .map_or(("", raw), |(front, body)| (front, body))
}

fn front_value(front: &str, key: &str) -> Option<String> {
    front.lines().find_map(|line| {
        let value = line.strip_prefix(key)?.strip_prefix(':')?.trim();
        let value = value.trim_matches(['"', '\'']).trim();
        (!value.is_empty()).then(|| value.to_owned())
    })
}

fn same_repo(source: &str, slug: &str) -> bool {
    source
        .splitn(3, '/')
        .take(2)
        .collect::<Vec<_>>()
        .join("/")
        .eq_ignore_ascii_case(slug)
}

/// Turns downloaded skill files into skills; a name another repository holds gets the owner added.
pub fn gather(slug: &str, files: &[(String, String)], existing: &[Skill]) -> Vec<Skill> {
    let owner = slugify(slug.split('/').next().unwrap_or("github"));
    let mut made: Vec<Skill> = Vec::new();
    for (path, raw) in files.iter().take(FILES) {
        let raw = raw.replace("\r\n", "\n");
        let (front, body) = split_front(&raw);
        let folder = path.rsplit('/').nth(1).unwrap_or(path);
        let name = front_value(front, "name");
        let base = slugify(
            name.as_deref()
                .unwrap_or_else(|| folder.trim_end_matches(".md")),
        );
        let prompt: String = body.trim().chars().take(PROMPT_CHARS).collect();
        if base.is_empty() || prompt.is_empty() {
            continue;
        }
        let taken = |candidate: &str| {
            TAKEN.contains(&candidate)
                || made.iter().any(|skill| skill.id == candidate)
                || existing
                    .iter()
                    .any(|skill| skill.id == candidate && !same_repo(&skill.source, slug))
        };
        let id = [base.clone(), format!("{base}-{owner}")]
            .into_iter()
            .chain((2..).map(|count| format!("{base}-{owner}-{count}")))
            .find(|candidate| !taken(candidate))
            .unwrap_or(base);
        made.push(Skill {
            title: name.unwrap_or_else(|| id.clone()),
            hint: front_value(front, "description").unwrap_or_else(|| format!("Skill from {slug}")),
            prompt,
            source: format!("{slug}/{path}"),
            id,
        });
    }
    made
}

pub fn parse(stored: &str) -> Vec<Skill> {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(stored) else {
        return Vec::new();
    };
    let mut skills: Vec<Skill> = Vec::new();
    for item in items {
        let field = |key: &str| item[key].as_str().unwrap_or_default().to_owned();
        let skill = Skill {
            id: field("id"),
            title: field("title"),
            hint: field("hint"),
            prompt: field("prompt"),
            source: field("source"),
        };
        if !skill.id.is_empty()
            && !skill.prompt.is_empty()
            && skills.iter().all(|held| held.id != skill.id)
        {
            skills.push(skill);
        }
    }
    skills
}

pub fn stored(skills: &[Skill]) -> String {
    Value::Array(
        skills
            .iter()
            .take(MOST)
            .map(|skill| {
                json!({
                    "id": skill.id,
                    "names": [skill.id],
                    "title": skill.title,
                    "hint": skill.hint,
                    "prompt": skill.prompt,
                    "source": skill.source,
                })
            })
            .collect(),
    )
    .to_string()
}

const OFFLINE: &str = "Could not reach GitHub. Check your connection.";

fn github(url: &str) -> Result<ureq::Response, String> {
    ureq::get(url)
        .set("Accept", "application/vnd.github+json")
        .set("User-Agent", "Vestra")
        .timeout(std::time::Duration::from_secs(20))
        .call()
        .map_err(|error| match error {
            ureq::Error::Status(404, _) => "GitHub has no public repository with that name".to_owned(),
            ureq::Error::Status(code, _) => {
                t("GitHub returned HTTP {code}. Try again later.").replace("{code}", &code.to_string())
            }
            other => other.to_string(),
        })
}

fn download(slug: &str) -> Result<Vec<(String, String)>, String> {
    let read = |url: &str| -> Result<Value, String> {
        github(url)?.into_json().map_err(|error| error.to_string())
    };
    let repo = read(&format!("https://api.github.com/repos/{slug}"))?;
    let branch = repo["default_branch"].as_str().unwrap_or("main").to_owned();
    let tree = read(&format!(
        "https://api.github.com/repos/{slug}/git/trees/{branch}?recursive=1"
    ))?;
    let paths: Vec<String> = tree["tree"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| item["path"].as_str())
        .filter(|path| is_skill_path(path))
        .take(FILES)
        .map(str::to_owned)
        .collect();
    let mut files = Vec::new();
    for path in paths {
        let url = format!("https://raw.githubusercontent.com/{slug}/{branch}/{path}");
        if let Ok(words) = github(&url)
            .and_then(|response| response.into_string().map_err(|error| error.to_string()))
        {
            files.push((path, words));
        }
    }
    Ok(files)
}

pub fn load_skills(s: &mut App) {
    s.set.pack.skills = parse(&s.store.setting(SETTING).unwrap_or_default());
}

const ANTISLOP_FLAG: &str = "assistant.skills.antislop-attempted";
const ANTISLOP_REPO: &str = "miqdadbadjuber/anti-slop";
const NASKAH_FLAG: &str = "assistant.skills.naskah-attempted";
const NASKAH_REPO: &str = "nothinx/naskah-id";
const DEFAULT_STYLE_PACKS: [(&str, &str, &str); 2] = [
    (ANTISLOP_FLAG, ANTISLOP_REPO, "antislop"),
    (NASKAH_FLAG, NASKAH_REPO, "naskah"),
];

/// Whether a writing-style skill guides every answer instead of waiting for its slash command.
pub fn always_on(id: &str) -> bool {
    DEFAULT_STYLE_PACKS
        .iter()
        .any(|(_, _, prefix)| id.starts_with(prefix))
}

/// Style packs are installed once in the background. A flag lands only on success, so a
/// failed download retries next launch while a pack the user removed on purpose is never
/// reinstalled.
pub fn auto_install(s: &mut App) {
    if s.set.pack.busy || FETCHED.lock().map(|fetched| fetched.is_some()).unwrap_or(true) {
        return;
    }
    let Some((_, repo, prefix)) = DEFAULT_STYLE_PACKS.iter().find(|(flag, _, prefix)| {
        s.store.setting(flag).is_none()
            && !s
                .set
                .pack
                .skills
                .iter()
                .any(|skill| skill.id.starts_with(prefix))
    }) else {
        return;
    };
    let slug = repo.to_string();
    let thread = format!("skills-{prefix}");
    let work = move || {
        let files = download(&slug).map(|files| (slug, files));
        if let Ok(mut fetched) = FETCHED.lock() {
            *fetched = Some(files);
        }
        super::focus::wake_windows();
    };
    let _ = std::thread::Builder::new().name(thread).spawn(work);
}

fn keep(s: &mut App) {
    let value = stored(&s.set.pack.skills);
    s.set.pack.skills.truncate(MOST);
    s.store
        .write(move |connection| vestra_core::write_setting(connection, SETTING, &value));
}

fn install(s: &mut App) {
    if s.set.pack.busy {
        return;
    }
    let Some(slug) = repo_slug(&s.set.pack.repo.text) else {
        return super::settings_ai::tell(
            s,
            Err("Use a GitHub repository like owner/repo".to_owned()),
        );
    };
    s.set.pack.busy = true;
    let work = move || {
        let files = download(&slug).map(|files| (slug, files));
        if let Ok(mut fetched) = FETCHED.lock() {
            *fetched = Some(files);
        }
        super::focus::wake_windows();
    };
    if let Err(error) = std::thread::Builder::new()
        .name("skills".into())
        .spawn(work)
    {
        s.set.pack.busy = false;
        super::settings_ai::tell(s, Err(error.to_string()));
    }
}

fn remove(s: &mut App, id: &str) {
    s.set.pack.skills.retain(|skill| skill.id != id);
    keep(s);
}

/// Lands a finished download.
pub fn tick_skills(s: &mut App) -> bool {
    let Some(fetched) = FETCHED.lock().ok().and_then(|mut fetched| fetched.take()) else {
        return false;
    };
    // Vestra also fetches its own packs. Only a press on Install gets an answer on the page.
    let asked = std::mem::take(&mut s.set.pack.busy);
    let outcome = fetched.and_then(|(slug, files)| {
        if files.is_empty() {
            return Err("No SKILL.md files were found in that repository".to_owned());
        }
        let made = gather(&slug, &files, &s.set.pack.skills);
        if made.is_empty() {
            return Err("The skill files could not be read".to_owned());
        }
        Ok(made)
    });
    let installed = outcome.is_ok();
    match outcome {
        Ok(made) => {
            let count = made.len();
            s.set
                .pack
                .skills
                .retain(|held| made.iter().all(|skill| skill.id != held.id));
            s.set.pack.skills.extend(made);
            s.set.pack.repo = TextEdit::new("");
            keep(s);
            for (flag, repo, prefix) in DEFAULT_STYLE_PACKS {
                if s.set.pack.skills.iter().any(|skill| {
                    skill.id.starts_with(prefix) && same_repo(&skill.source, repo)
                }) {
                    s.store.write(move |connection| {
                        vestra_core::write_setting(connection, flag, "1")
                    });
                }
            }
            if asked {
                let said = t("{0} skills installed").replace("{0}", &count.to_string());
                super::settings_ai::say(s, said);
            }
        }
        Err(error) if asked => {
            let error = if crate::acp::errors::offline(&error) { OFFLINE.to_owned() } else { error };
            super::settings_ai::tell(s, Err(error));
        }
        Err(_) => {}
    }
    if installed {
        auto_install(s);
    }
    true
}

/// The skill a prompt starts with (`/name the task`), and the task after it.
pub fn called<'a>(skills: &'a [Skill], prompt: &'a str) -> Option<(&'a Skill, &'a str)> {
    let rest = prompt.trim_start().strip_prefix('/')?;
    let (name, task) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
    let skill = skills
        .iter()
        .find(|skill| skill.id.eq_ignore_ascii_case(name))?;
    Some((skill, task.trim()))
}

pub(super) fn section(s: &App, k: &Kit) -> El {
    let pack = &s.set.pack;
    let idle = !pack.busy && !pack.repo.text.trim().is_empty();
    let button = btn(
        None,
        t(if pack.busy {
            "Installing…"
        } else {
            "Install skills"
        }),
        Look::Primary,
        true,
        k,
    )
    .key("skills-install");
    let mut body = col()
        .w_full()
        .child(super::settings_ai::sub(
            t("Vestra Bot skills"),
            t("Install SKILL.md packs from GitHub. Vestra reads them as instructions only and never runs scripts from the repository."),
            k,
        ))
        .child(super::settings::board(col().child(line(
            t("GitHub repository"),
            t("Example: owner/repo or a GitHub repository URL."),
            Some(
                super::settings_ai::input(&pack.repo, "miqdadbadjuber/anti-slop", 260.0)
                    .on_edit(|s: &mut App| &mut s.set.pack.repo)
                    .on_submit(|s: &mut App, _: &mut Tx| install(s))
                    .build(k)
                    .key("skills-repo"),
            ),
            k,
        )), k))
        .child(row().pt(10.0).child(if idle {
            button.on_press(install)
        } else {
            button.opacity(0.5)
        }));
    if !pack.skills.is_empty() {
        let mut chips = row().w_full().pt(10.0).gap(6.0).flex_wrap();
        for skill in &pack.skills {
            let id = skill.id.clone();
            chips = chips.child(
                row()
                    .h(22.0)
                    .pl(8.0)
                    .pr(4.0)
                    .gap(4.0)
                    .center_y()
                    .radius(5.0)
                    .fill(k.c.surface_raised)
                    .child(
                        text(format!("/{}", skill.id))
                            .font(face(12.0, 500.0))
                            .color(k.c.text_base),
                    )
                    .child(
                        el().px(3.0)
                            .child(rune::icon(&ui::CLOSE, 11.0).color(k.c.text_weak))
                            .key(format!("skill-x-{}", skill.id))
                            .on_press(move |s: &mut App| remove(s, &id)),
                    )
                    .key(format!("skill-{}", skill.id)),
            );
        }
        body = body.child(chips);
    }
    body
}

#[cfg(test)]
#[path = "skills_tests.rs"]
mod tests;
