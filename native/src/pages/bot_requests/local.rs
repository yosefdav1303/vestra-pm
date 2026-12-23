use super::*;
use crate::pages::{ARCHIVE_FOLDER, notes_page, open_note, project_page};
use crate::store::Store;

mod documents;
mod query;
#[cfg(test)]
mod tests;
pub(super) use documents::attachments;
pub(in crate::pages) use documents::{Search, poll_search};
use query::{Query, Rank};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(super) enum Source {
    Note(i64),
    NoteAt(i64, usize, i64),
    Task(i64),
    Project(i64),
    File(i64),
    Attachment(usize, usize),
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub(super) struct Evidence {
    project: Option<i64>,
    updated: i64,
    line: usize,
    excerpt: String,
    kind: Kind,
    attachment: Option<String>,
    #[serde(skip)]
    expanded: bool,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
enum Kind {
    #[default]
    Title,
    Text,
    Proposal,
    Decision,
}

struct Record<'a> {
    source: Source,
    title: &'a str,
    body: &'a str,
    project: Option<i64>,
    updated: i64,
}

fn records(store: &Store, project: Option<i64>) -> impl Iterator<Item = Record<'_>> {
    let allowed = move |id| project.is_none() || project == id;
    let notes = store
        .notes
        .iter()
        .filter(move |n| {
            allowed(n.project_id) && n.deleted_at.is_none() && n.folder != ARCHIVE_FOLDER
        })
        .map(|n| Record {
            source: Source::Note(n.id),
            title: &n.title,
            body: &n.body,
            project: n.project_id,
            updated: n.updated_at,
        });
    let tasks = store
        .tasks
        .iter()
        .filter(move |v| allowed(v.project_id) && v.deleted_at.is_none())
        .map(|v| Record {
            source: Source::Task(v.id),
            title: &v.title,
            body: &v.description,
            project: v.project_id,
            updated: v.updated_at,
        });
    let projects = store
        .projects
        .iter()
        .filter(move |p| allowed(Some(p.id)))
        .map(|p| Record {
            source: Source::Project(p.id),
            title: &p.name,
            body: &p.description,
            project: Some(p.id),
            updated: p.updated_at,
        });
    notes.chain(tasks).chain(projects)
}

fn file_record<'a>(file: &'a vestra_core::FileAsset, body: &'a str) -> Record<'a> {
    Record {
        source: Source::File(file.id),
        title: &file.name,
        body,
        project: file.project_id,
        updated: file.updated_at,
    }
}

fn visible(store: &Store, project: Option<i64>, source: Source) -> Option<Record<'_>> {
    match source {
        Source::File(id) => store
            .files
            .iter()
            .find(|f| {
                f.id == id
                    && f.availability == "available"
                    && (project.is_none() || project == f.project_id)
            })
            .map(|f| file_record(f, &f.folder)),
        Source::NoteAt(id, ..) => visible(store, project, Source::Note(id)),
        _ => records(store, project).find(|item| item.source == source),
    }
}

impl Source {
    pub(super) fn describe(self, s: &App) -> Option<(String, String)> {
        let kind = match self {
            Self::Note(_) | Self::NoteAt(..) => "Notes",
            Self::Task(_) => "Tasks",
            Self::Project(_) => "Projects",
            Self::File(_) => "Files",
            Self::Attachment(turn, index) => {
                let out = s.chat.outcomes.iter().find(|o| o.turn == turn)?;
                let ev = out.evidence.get(index)?;
                let label = if ev.expanded {
                    t("Hide source lines")
                } else {
                    t("Show source lines")
                };
                return Some((
                    format!("{label} · {}", ev.attachment.as_ref()?),
                    ev.excerpt.clone(),
                ));
            }
        };
        let item = visible(&s.store, scope(s), self)?;
        let mut label = format!("{} · {}", t(kind), item.title);
        if let Some(id) = item.project {
            let p = s.store.projects.iter().find(|p| p.id == id)?;
            if !matches!(self, Self::Project(_)) {
                label.push_str(&format!(" · {}", p.name));
            }
        }
        Some((label, item.body.chars().take(240).collect()))
    }

    pub(super) fn open(self, s: &mut App) {
        if self.describe(s).is_none() {
            return;
        }
        match self {
            Self::Note(id) | Self::NoteAt(id, ..) => {
                open_note(s, id);
                s.page = Page::Notes;
                if let Self::NoteAt(_, line, updated) = self
                    && s.store.note(id).is_some_and(|n| n.updated_at == updated)
                {
                    let mut end = 0;
                    if let Some(block) = notes_page::lines(s).iter().position(|b| {
                        end += b.lines().count().max(1);
                        end >= line
                    }) {
                        notes_page::edit_block(s, block);
                    }
                }
            }
            Self::Task(id) => s.edit_task(id),
            Self::Project(id) => {
                project_page::open_project(s, id, project_page::Tab::Overview);
                s.page = Page::Projects;
            }
            Self::File(id) => {
                s.fv = Default::default();
                s.fv.picked = Some(id);
                s.page = Page::Files;
            }
            Self::Attachment(turn, index) => {
                if let Some(ev) = s
                    .chat
                    .outcomes
                    .iter_mut()
                    .find(|o| o.turn == turn)
                    .and_then(|o| o.evidence.get_mut(index))
                {
                    ev.expanded = !ev.expanded;
                }
            }
        }
    }
}

pub(super) fn evidence(s: &App, out: &Outcome, i: usize) -> Option<String> {
    let ev = out.evidence.get(i)?;
    let source = *out.sources.get(i)?;
    if let Source::Attachment(..) = source {
        return ev.expanded.then(|| ev.excerpt.clone());
    }
    let item = visible(&s.store, scope(s), source)?;
    if item.updated != ev.updated || item.project != ev.project {
        return Some(t("This source changed. Search again.").into());
    }
    let mut parts = Vec::new();
    if ev.updated > 0
        && let Some(at) = chrono::DateTime::from_timestamp(ev.updated, 0)
    {
        parts.push(
            t("Updated {0}").replace(
                "{0}",
                &at.with_timezone(&chrono::Local)
                    .format("%Y-%m-%d %H:%M")
                    .to_string(),
            ),
        );
    }
    match ev.kind {
        Kind::Title if matches!(source, Source::File(_)) => {
            parts.push(t("File name only").to_owned())
        }
        Kind::Title => parts.push(t("Title only").to_owned()),
        Kind::Decision => parts.push(t("Recorded decision").to_owned()),
        Kind::Proposal => parts.push(t("Proposal").to_owned()),
        Kind::Text => {}
    }
    if ev.line > 0 {
        parts.push(format!("{} {} · “{}”", t("Line"), ev.line, ev.excerpt));
    }
    Some(parts.join(" · "))
}

pub(super) fn explicit(lower: &str) -> bool {
    let text = lower
        .trim_start_matches("tolong ")
        .trim_start_matches("please ");
    [
        "cari ",
        "carikan ",
        "temukan ",
        "search ",
        "find ",
        "look up ",
        "di catatanku",
        "my notes",
        "in vestra",
        "di vestra",
        "search my ",
        "what did we decide",
        "apa keputusan ",
        "keputusan terakhir ",
    ]
    .iter()
    .any(|word| text.starts_with(word))
}

struct Hit {
    rank: Rank,
    source: Source,
    evidence: Evidence,
}

#[derive(Default)]
struct Results {
    matches: Vec<Hit>,
    partial: bool,
    decision: bool,
}

impl Results {
    fn collect(&mut self, query: &Query, item: Record<'_>) {
        if let Some(hit) = query.find(item) {
            self.matches.push(hit);
            self.matches.sort_by_key(|hit| std::cmp::Reverse(hit.rank));
            self.matches.truncate(6);
        }
    }

    fn finish(self, out: &mut Outcome) -> String {
        let (sources, evidence) = self
            .matches
            .into_iter()
            .map(|h| (h.source, h.evidence))
            .unzip();
        out.sources = sources;
        out.evidence = evidence;
        let mut msg = if out.sources.is_empty() {
            t("No matching sources in Vestra. Try a different name or phrase.")
        } else if self.decision && !out.evidence.iter().any(|ev| ev.kind == Kind::Decision) {
            t("I couldn’t confirm a decision in these sources.")
        } else {
            t("Workspace results")
        }
        .to_owned();
        if self.partial {
            msg.push_str("\n\n");
            msg.push_str(t(
                "I couldn’t check every file. Attach a file to search its text.",
            ));
        }
        msg
    }
}

pub(in crate::pages) fn search(s: &mut App, prompt: &str) {
    if !s.chat.docs.is_empty() {
        return documents::read_selected(s, prompt, false);
    }
    let query = match Query::parse(prompt, &s.store.projects, scope(s)) {
        Ok(query) => query,
        Err(msg) => return answer(s, prompt, msg, Outcome::default()),
    };
    let mut results = Results {
        decision: query.decision,
        ..Default::default()
    };
    for item in records(&s.store, query.project) {
        results.collect(&query, item);
    }
    if documents::start(s, prompt, query, &mut results) {
        return;
    }
    let mut out = Outcome::default();
    let msg = results.finish(&mut out);
    answer(s, prompt, msg, out);
}
