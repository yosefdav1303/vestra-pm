use super::*;
use vestra_core::Project;

pub(super) type Rank = (Kind, i64, usize, i64);

/// Most decisions shown of one source.
const MOST_DECISIONS: usize = 8;

pub(super) struct Query {
    pub project: Option<i64>,
    pub files: bool,
    pub decision: bool,
    notes: bool,
    tasks: bool,
    projects: bool,
    latest: bool,
    /// The user asked for the last one, so a source answers with its last line only.
    last: bool,
    terms: Vec<String>,
}

pub(super) fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric() && c != '#'))
        .filter(|w| !w.is_empty())
        .map(String::from)
        .collect()
}

fn project(
    words: &mut Vec<String>,
    projects: &[Project],
    allowed: Option<i64>,
) -> Result<Option<i64>, String> {
    let unavailable = || t("This project is unavailable.").to_owned();
    if allowed.is_some_and(|id| !projects.iter().any(|p| p.id == id)) {
        return Err(unavailable());
    }
    let Some(at) = words
        .iter()
        .position(|w| matches!(w.as_str(), "project" | "proyek" | "projek"))
    else {
        return Ok(allowed);
    };
    let permitted = projects
        .iter()
        .filter(|p| allowed.is_none_or(|id| p.id == id));
    let tail = &words[at + 1..];
    let mut matches = permitted
        .filter_map(|p| {
            let name = self::words(&p.name);
            if tail.first().is_some_and(|n| n == &format!("#{}", p.id)) {
                Some((p, at..at + 2))
            } else if !name.is_empty() && tail.starts_with(&name) {
                Some((p, at..at + 1 + name.len()))
            } else if !name.is_empty() && tail.is_empty() && words[..at].ends_with(&name) {
                Some((p, at - name.len()..at + 1))
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    let longest = matches
        .iter()
        .map(|(_, range)| range.len())
        .max()
        .ok_or_else(unavailable)?;
    matches.retain(|(_, range)| range.len() == longest);
    let [(selected, range)] = matches.as_slice() else {
        let ids = matches
            .iter()
            .map(|(p, _)| format!("{} #{}", p.name, p.id))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(format!(
            "{}\n\n{ids}",
            t("Which project? Repeat your search with the project number.")
        ));
    };
    words.drain(range.clone());
    Ok(Some(selected.id))
}

const IGNORE: &str = "di dari ke pada cari carikan temukan tolong catatan catatanku catatannya saya aku aja saja jangan pakai gunakan tanpa hanya web internet online lokal vestra workspace search find in my only the for notes note no do not use local please about tentang yang tugas tugasku task tasks berkas file files proyek project projects on offline what apa ada dan and from look up did we decide decisions decision keputusan terakhir latest last terbaru soal terkait mengenai ini of to a an untuk dengan this that our kami kita tanpa never without don't usah perlu tidak browser cloud read baca attached attachment lampiran document dokumen ini these tersebut";

pub(super) fn keywords(words: &[String]) -> Vec<String> {
    words
        .iter()
        .filter(|w| !IGNORE.split_whitespace().any(|x| x == w.as_str()))
        .take(16)
        .cloned()
        .collect()
}

fn classify(text: &str, section: Kind) -> Kind {
    let has = |terms: &[&str]| terms.iter().any(|s| text.contains(s));
    if has(&[
        "usulan",
        "diusulkan",
        "mengusulkan",
        "rancangan",
        "draft",
        "draf",
        "proposal",
        "proposed",
        "suggested",
    ]) {
        return Kind::Proposal;
    }
    if has(&[
        "?",
        "belum",
        "tidak",
        "batal",
        "ditolak",
        "pending",
        "not ",
        "no decision",
        "rejected",
        "undecided",
        "tentative",
        "tbd",
    ]) {
        return Kind::Text;
    }
    if has(&[
        "keputusan:",
        "keputusan final:",
        "diputuskan",
        "disepakati",
        "disetujui",
        "decision:",
        "we decided",
        "agreed to",
        "approved:",
    ]) {
        return Kind::Decision;
    }
    section
}

pub(super) fn excerpt(text: &str, at: usize) -> String {
    const WIDTH: usize = 190;
    let start = text.floor_char_boundary(at.saturating_sub(65).min(text.len()));
    let mut chars = text[start..].chars();
    let mut quote = chars.by_ref().take(WIDTH).collect::<String>();
    if start > 0 {
        quote.insert(0, '…');
    }
    if chars.next().is_some() {
        quote.push('…');
    }
    quote
}

pub(super) fn secret(lower: &str) -> bool {
    [
        "password",
        "kata sandi",
        "api_key",
        "api key",
        "apikey",
        "bearer ",
        "access token",
        "token=",
        "secret=",
    ]
    .iter()
    .any(|key| lower.contains(key))
        // "sk-" only starts a key at a word boundary; task ids like "TSK-001" also contain it.
        || lower.match_indices("sk-").any(|(at, _)| {
            !lower[..at]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
        })
}

impl Query {
    pub fn of(wanted: Wanted) -> Self {
        Self {
            project: wanted.project,
            terms: wanted.terms,
            notes: wanted.notes,
            files: wanted.files,
            decision: false,
            tasks: false,
            projects: false,
            latest: false,
            last: false,
        }
    }

    pub fn parse(prompt: &str, projects: &[Project], allowed: Option<i64>) -> Result<Self, String> {
        let mut tokens = words(prompt);
        let project = project(&mut tokens, projects, allowed)?;
        let has = |items: &[&str]| tokens.iter().any(|w| items.contains(&w.as_str()));
        let notes = has(&["note", "notes", "catatan", "catatanku", "catatannya"]);
        let tasks = has(&["tasks", "task", "tugas", "tugasku"]);
        let files = has(&["files", "file", "berkas"]);
        let projects = has(&["projects"]);
        let all = !(notes || tasks || files || projects);
        let decision = has(&["keputusan", "decision", "decisions", "decide"]);
        let last = has(&["latest", "last", "terakhir", "terbaru"]);
        let terms = keywords(&tokens);
        if terms.is_empty() && all && !decision && project.is_none() {
            return Err(t("No matching sources in Vestra. Try a different name or phrase.").into());
        }
        Ok(Self {
            project,
            decision,
            terms,
            notes: all || notes,
            tasks: all || tasks,
            files: all || files,
            projects: all || projects,
            latest: decision || last,
            last,
        })
    }

    pub fn find(&self, item: Record<'_>) -> Option<Hit> {
        if !match item.source {
            Source::Note(..) => self.notes,
            Source::Task(..) => self.tasks,
            Source::File(..) => self.files,
            Source::Project(..) => self.projects,
            _ => false,
        } {
            return None;
        }
        let title = item.title.to_lowercase();
        let title_hits = self
            .terms
            .iter()
            .filter(|w| title.contains(w.as_str()))
            .count();
        let title_only = title_hits == self.terms.len() && !self.decision;
        let mut best = title_only.then_some((Kind::Title, 0, 0, ""));
        let mut section = Kind::Text;
        let mut decisions = Vec::new();
        for (index, line) in item.body.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let lower = line.to_lowercase();
            if secret(&lower) {
                continue;
            }
            if self.decision {
                match lower.trim_start_matches('#').trim().trim_end_matches(':') {
                    "keputusan" | "decisions" | "decision" => {
                        section = Kind::Decision;
                        continue;
                    }
                    "usulan" | "proposals" => {
                        section = Kind::Proposal;
                        continue;
                    }
                    _ if lower.starts_with('#') => section = Kind::Text,
                    _ => {}
                }
            }
            let kind = if self.decision {
                classify(&lower, section)
            } else {
                Kind::Text
            };
            if self.decision && kind == Kind::Text && self.terms.is_empty() {
                continue;
            }
            if !self
                .terms
                .iter()
                .all(|w| lower.contains(w) || title.contains(w))
            {
                continue;
            }
            let found = self.terms.iter().filter_map(|w| lower.find(w)).min();
            if found.is_none() && !self.terms.is_empty() && kind == Kind::Text {
                continue;
            }
            if best.is_none_or(|(previous, ..)| kind > previous || self.last && kind == previous) {
                best = Some((kind, index + 1, found.unwrap_or(0), line));
            }
            if kind == Kind::Decision && !self.last {
                decisions.push(excerpt(line, found.unwrap_or(0)));
            }
            if !self.latest && !self.decision {
                break;
            }
        }
        let (kind, line, at, text) = best?;
        let source = match item.source {
            Source::Note(id) if line > 0 => Source::NoteAt(id, line, item.updated),
            other => other,
        };
        let rank = (
            kind,
            if self.latest { item.updated } else { 0 },
            title_hits,
            item.updated,
        );
        Some(Hit {
            source,
            rank,
            evidence: Evidence {
                kind,
                line,
                excerpt: excerpt(text, at),
                rest: decisions.len().saturating_sub(MOST_DECISIONS),
                more: decisions.into_iter().take(MOST_DECISIONS).skip(1).collect(),
                project: item.project,
                updated: item.updated,
                ..Default::default()
            },
        })
    }
}
