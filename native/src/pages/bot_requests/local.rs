use super::*;
use crate::pages::{ARCHIVE_FOLDER, notes_page, open_note, project_page};
use crate::store::Store;

mod documents;
mod query;
#[cfg(test)]
mod tests;
pub(super) use documents::{attachments, comparing};
#[cfg(test)]
pub(super) use documents::finish_search;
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
    /// The further decisions of the same source, in reading order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    more: Vec<String>,
    /// How many decisions of this source are not shown.
    #[serde(default)]
    rest: usize,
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
    fn page(self) -> &'static str {
        t(match self {
            Self::Note(_) | Self::NoteAt(..) => "Notes",
            Self::Task(_) => "Tasks",
            Self::Project(_) => "Projects",
            Self::File(_) | Self::Attachment(..) => "Files",
        })
    }

    pub(super) fn describe(self, s: &App) -> Option<(String, String)> {
        if let Self::Attachment(turn, index) = self {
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
        let item = visible(&s.store, scope(s), self)?;
        let mut label = format!("{} · {}", self.page(), item.title);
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

/// The lines of an attached file, once the user opened them.
pub(super) fn opened(out: &Outcome, i: usize) -> Option<&str> {
    let ev = out.evidence.get(i)?;
    (ev.expanded && matches!(out.sources.get(i)?, Source::Attachment(..))).then_some(ev.excerpt.as_str())
}

/// What a search found in one source, as a row of the answer.
pub(super) fn found(s: &App, out: &Outcome, i: usize) -> Option<Entry> {
    let (ev, source) = (out.evidence.get(i)?, *out.sources.get(i)?);
    let item = visible(&s.store, scope(s), source)?;
    let title = item.title.to_owned();
    if item.updated != ev.updated || item.project != ev.project {
        let under = Some(t("This source changed. Search again.").to_owned());
        return Some(Entry { title, under, ..Default::default() });
    }
    let mut under = vec![source.page().to_owned()];
    if !matches!(source, Source::Project(_)) {
        under.extend(s.store.project_name(item.project).map(str::to_owned));
    }
    under.extend(
        match ev.kind {
            Kind::Title if matches!(source, Source::File(_)) => Some("File name only"),
            Kind::Title => Some("Title only"),
            Kind::Decision => Some("Recorded decision"),
            Kind::Proposal => Some("Proposal"),
            Kind::Text => None,
        }
        .map(|kind| t(kind).to_owned()),
    );
    // A note opens at its line. A file does not, so its row says where to look.
    if ev.line > 0 && matches!(source, Source::File(_)) {
        under.push(format!("{} {}", t("Line"), ev.line));
    }
    let mut lines = Vec::new();
    if ev.line > 0 {
        lines.extend([&ev.excerpt].into_iter().chain(&ev.more).map(|quote| format!("“{quote}”")));
    }
    if ev.rest > 0 {
        lines.push(t("And {0} more in this source").replace("{0}", &ev.rest.to_string()));
    }
    let day = ui::day_of(ev.updated).filter(|_| ev.updated > 0);
    let date = day.map(|day| t("Updated {0}").replace("{0}", &date_picker::near_day(day))).unwrap_or_default();
    Some(Entry { title, under: Some(under.join(" · ")), lines, date, late: false })
}

pub(super) fn explicit(lower: &str) -> bool {
    let text = lower
        .trim_start_matches("tolong ")
        .trim_start_matches("please ");
    [
        "cari ",
        "carikan ",
        "cariin ",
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

/// A search whose words are already read: what to look for, and where.
pub(super) struct Wanted {
    pub terms: Vec<String>,
    /// Words that stand nowhere, which the answer mentions.
    pub left: Vec<String>,
    pub notes: bool,
    pub files: bool,
    pub project: Option<i64>,
}

/// The words a search can find without opening files, to recognise a typing mistake.
pub(super) fn known_words(store: &Store, project: Option<i64>) -> std::collections::BTreeSet<String> {
    let files = store.files.iter().filter(|f| project.is_none() || f.project_id == project).map(|f| f.name.as_str());
    records(store, project)
        .flat_map(|item| [item.title, item.body])
        .chain(files)
        .flat_map(|text| text.split(|c: char| !c.is_alphanumeric()))
        .filter(|word| word.len() > 3)
        .map(str::to_lowercase)
        .collect()
}

#[derive(Default)]
struct Results {
    /// Every match, also the ones past the first six.
    total: usize,
    /// The words searched for, when the answer should repeat them.
    about: Option<String>,
    /// Words of the message that stand nowhere, so they were not searched for.
    left: Vec<String>,
    matches: Vec<Hit>,
    partial: bool,
    decision: bool,
}

impl Results {
    fn collect(&mut self, query: &Query, item: Record<'_>) {
        if let Some(hit) = query.find(item) {
            self.total += 1;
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
        let shown = out.sources.len();
        let mut msg = if let Some(about) = &self.about {
            let found = match self.total {
                0 => t("Nothing matches “{0}”. Try another word."),
                1 => t("1 result for “{0}”"),
                n if n > shown => t("{1} results for “{0}”. These are the closest {2}."),
                _ => t("{1} results for “{0}”"),
            };
            found
                .replace("{0}", about)
                .replace("{1}", &self.total.to_string())
                .replace("{2}", &shown.to_string())
        } else if out.sources.is_empty() {
            t("No matching sources in Vestra. Try a different name or phrase.").to_owned()
        } else if self.decision {
            let recorded = out.evidence.iter().filter(|ev| ev.kind == Kind::Decision);
            match recorded.map(|ev| 1 + ev.more.len() + ev.rest).sum::<usize>() {
                0 => t("I couldn’t confirm a decision in these sources.").to_owned(),
                1 => t("1 recorded decision").to_owned(),
                n => t("{0} recorded decisions").replace("{0}", &n.to_string()),
            }
        } else {
            t("Workspace results").to_owned()
        };
        if self.about.is_none() && self.total > shown {
            let more = t("{0} sources match. These are the closest {1}.");
            let more = more.replace("{0}", &self.total.to_string()).replace("{1}", &shown.to_string());
            msg.push_str(&format!("\n\n{more}"));
        }
        if !self.left.is_empty() {
            let left = t("“{0}” is not in any note or file name, so I left it out.");
            msg.push_str(&format!("\n\n{}", left.replace("{0}", &self.left.join(" "))));
        }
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
    if super::turned_off(s, prompt, crate::bots::Builtin::Workspace) {
        return;
    }
    let query = match Query::parse(prompt, &s.store.projects, scope(s)) {
        Ok(query) => query,
        Err(msg) => return answer(s, prompt, msg, Outcome::default()),
    };
    let results = Results {
        decision: query.decision,
        ..Default::default()
    };
    run(s, prompt, query, results);
}

/// Searches notes and files for words that are already read from the message.
pub(super) fn search_for(s: &mut App, prompt: &str, wanted: Wanted) {
    let results = Results {
        about: Some(wanted.terms.join(" ")),
        left: wanted.left.clone(),
        ..Default::default()
    };
    run(s, prompt, Query::of(wanted), results);
}

fn run(s: &mut App, prompt: &str, query: Query, mut results: Results) {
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
