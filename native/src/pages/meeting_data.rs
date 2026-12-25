//! Local meeting drafts. Parsing never writes to Notes. A source line keeps its key
//! even if the user changes the proposed task title before confirming.
use super::notes_page::{Kind, kind};
use crate::i18n::t;
use rune::TextEdit;
use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use vestra_core::{Note, Task};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Review,
    Decision,
    Agenda,
}

#[derive(Default)]
pub(super) struct Sections {
    pub actions: Vec<String>,
    pub decisions: Vec<String>,
    pub questions: Vec<String>,
    pub reasons: Vec<String>,
}

fn section(label: &str) -> Option<Mode> {
    match label
        .trim()
        .trim_end_matches(':')
        .trim_matches('*')
        .trim()
        .to_lowercase()
        .as_str()
    {
        "action" | "actions" | "action items" | "follow-up" | "follow-ups" | "next steps"
        | "tasks" | "todo" | "to-do" | "tindak lanjut" | "tugas" | "langkah berikutnya" => {
            Some(Mode::Review)
        }
        "decision" | "decisions" | "meeting decisions" | "keputusan" | "keputusan rapat"
        | "disepakati" => Some(Mode::Decision),
        "question" | "questions" | "open questions" | "pending" | "pertanyaan"
        | "masih terbuka" | "perlu konfirmasi" | "perlu keputusan" | "pertanyaan terbuka" => {
            Some(Mode::Agenda)
        }
        _ => None,
    }
}

pub(super) fn key(title: &str) -> String {
    title
        .trim()
        .trim_end_matches('.')
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

pub(super) fn parse(body: &str) -> Sections {
    let mut result = Sections::default();
    let mut seen = HashSet::new();
    let mut group = None;
    let mut rationale = false;
    for raw in super::checklist::non_code_lines(body) {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let (ty, offset) = kind(line);
        if matches!(ty, Kind::Todo(true) | Kind::Table | Kind::Code) {
            continue;
        }
        if ty == Kind::Divider {
            group = None;
            rationale = false;
            continue;
        }
        if ty == Kind::Todo(false) {
            let title = line[offset..].trim();
            let item = key(title);
            if !item.is_empty() && seen.insert(item) {
                result.actions.push(title.to_owned());
            }
            continue;
        }
        let value = line[offset..]
            .trim()
            .trim_start_matches("* ")
            .trim_start_matches("• ")
            .trim();
        let (label, rest) = value.split_once(':').unwrap_or((value, ""));
        if matches!(
            label.to_lowercase().as_str(),
            "alasan" | "rationale" | "reason"
        ) {
            rationale = rest.trim().is_empty();
            if !rationale {
                result.reasons.push(rest.trim().to_owned());
            }
            continue;
        }
        if let Some(mode) = section(value) {
            group = Some(mode);
            rationale = false;
            continue;
        }
        if matches!(ty, Kind::H1 | Kind::H2 | Kind::H3) {
            group = None;
            rationale = false;
            continue;
        }
        let (mode, words) = if let Some((label, rest)) = value.split_once(':')
            && let Some(mode) = section(label)
        {
            (Some(mode), rest.trim())
        } else if value.ends_with('?') {
            (Some(Mode::Agenda), value)
        } else if rationale {
            result.reasons.push(value.to_owned());
            continue;
        } else {
            (group, value)
        };
        if words.is_empty() {
            continue;
        }
        match mode {
            Some(Mode::Review) => {
                let item = key(words);
                if !item.is_empty() && seen.insert(item) {
                    result.actions.push(words.to_owned());
                }
            }
            Some(Mode::Decision) => result.decisions.push(words.to_owned()),
            Some(Mode::Agenda) => result.questions.push(words.to_owned()),
            None => {}
        }
    }
    result
}

pub(super) struct Proposal {
    source: String,
    pub title: TextEdit,
    pub chosen: bool,
}

pub(super) struct Draft {
    pub id: i64,
    pub project: Option<i64>,
    pub mode: Mode,
    pub sections: Sections,
    pub proposals: Vec<Proposal>,
    pub linked: Vec<i64>,
    pub editing: Option<usize>,
    pub matches: HashMap<String, Vec<i64>>,
    fingerprint: Vec<u8>,
}

fn fingerprint(note: &Note) -> Vec<u8> {
    Sha256::digest(note.body.as_bytes()).to_vec()
}

pub(super) fn project_tasks(
    db: &Connection,
    project: Option<i64>,
) -> Result<HashMap<String, Vec<i64>>, String> {
    let mut map = HashMap::<String, Vec<i64>>::new();
    let mut query = db
        .prepare(
            "SELECT id,title FROM tasks WHERE project_id IS ?1
         AND deleted_at IS NULL AND status!='cancelled' ORDER BY id",
        )
        .map_err(|e| e.to_string())?;
    let rows = query
        .query_map([project], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
        })
        .map_err(|e| e.to_string())?;
    for row in rows {
        let (id, title) = row.map_err(|e| e.to_string())?;
        map.entry(key(&title)).or_default().push(id);
    }
    Ok(map)
}

pub(super) fn links(db: &Connection, note: i64) -> Result<Vec<(String, i64)>, String> {
    let mut query = db
        .prepare(
            "SELECT item,task_id FROM meeting_tasks WHERE note_id=?1
        UNION ALL SELECT item,task_id FROM checklist_tasks WHERE note_id=?1
        UNION ALL SELECT title,id FROM tasks WHERE source_note_id=?1",
        )
        .map_err(|e| e.to_string())?;
    query
        .query_map([note], |r| Ok((key(&r.get::<_, String>(0)?), r.get(1)?)))
        .map_err(|e| e.to_string())?
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())
}

pub(super) fn draft(db: &Connection, note: &Note, mode: Mode) -> Result<Draft, String> {
    let mut sections = parse(&note.body);
    let known = links(db, note.id)?;
    let mut linked: Vec<_> = known.iter().map(|v| v.1).collect();
    linked.sort_unstable();
    linked.dedup();
    let sources: HashSet<_> = known.into_iter().map(|v| v.0).collect();
    let matches = project_tasks(db, note.project_id)?;
    let proposals = std::mem::take(&mut sections.actions)
        .into_iter()
        .filter_map(|words| {
            let source = key(&words);
            let title = words.trim_end_matches('.');
            let target = title
                .split_once(' ')
                .and_then(|(prefix, rest)| {
                    (matches!(prefix.to_lowercase().as_str(), "lanjutkan" | "continue")
                        && matches.contains_key(&key(rest))
                        && !matches.contains_key(&source))
                    .then_some(rest)
                })
                .unwrap_or(title);
            (!sources.contains(&source)).then(|| Proposal {
                source,
                title: TextEdit::new(target.to_owned()),
                chosen: true,
            })
        })
        .collect();
    Ok(Draft {
        id: note.id,
        project: note.project_id,
        mode,
        sections,
        proposals,
        linked,
        editing: None,
        matches,
        fingerprint: fingerprint(note),
    })
}

fn validate(db: &Connection, draft: &Draft) -> Result<Note, String> {
    let note = vestra_core::get_note(db, draft.id)?;
    if note.deleted_at.is_some()
        || note.project_id != draft.project
        || fingerprint(&note) != draft.fingerprint
    {
        return Err(t("The note changed. Reopen the meeting review.").into());
    }
    Ok(note)
}

pub(super) fn apply(db: &mut Connection, draft: &Draft) -> Result<(), String> {
    let tx = db
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(|e| e.to_string())?;
    validate(&tx, draft)?;
    let existing: HashSet<_> = links(&tx, draft.id)?
        .into_iter()
        .map(|(source, _)| source)
        .collect();
    let mut matches = project_tasks(&tx, draft.project)?;
    let mut made = HashMap::new();
    for item in draft.proposals.iter().filter(|p| p.chosen) {
        if existing.contains(&item.source) {
            continue;
        }
        let title = item.title.text.trim();
        let normalized = key(title);
        if normalized.is_empty() {
            return Err(t("A task needs a title").into());
        }
        let id = if let Some(id) = made.get(&normalized) {
            *id
        } else {
            if matches.get(&normalized) != draft.matches.get(&normalized) {
                return Err(t("Tasks changed. Reopen the meeting review.").into());
            }
            match matches.remove(&normalized).as_deref() {
                Some([id]) => *id,
                Some(_) => {
                    return Err(t("Multiple tasks match. Change the title or deselect it.").into());
                }
                None => super::planning::insert_task(&tx, title, draft.project, None)?,
            }
        };
        made.insert(normalized, id);
        tx.execute(
            "INSERT INTO meeting_tasks(note_id,item,task_id) VALUES(?1,?2,?3)",
            params![draft.id, item.source, id],
        )
        .map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())
}

pub(super) fn agenda<'a>(draft: &Draft, tasks: &'a [Task]) -> Vec<&'a Task> {
    let mut items: Vec<_> = tasks
        .iter()
        .filter(|task| {
            task.project_id == draft.project
                && !matches!(task.status.as_str(), "done" | "cancelled")
                && (draft.linked.binary_search(&task.id).is_ok()
                    || (draft.project.is_some() && task.status == "review"))
        })
        .collect();
    items.sort_by_key(|task| (task.status != "review", task.id));
    items
}

pub(super) fn output(draft: &Draft, tasks: &[Task]) -> String {
    let mut blocks = Vec::new();
    if draft.mode == Mode::Decision && !draft.sections.decisions.is_empty() {
        blocks.push(format!(
            "## {}\n- {}",
            t("Meeting decisions"),
            draft.sections.decisions.join("\n- ")
        ));
        if !draft.sections.reasons.is_empty() {
            blocks.push(format!(
                "## {}\n{}",
                t("Rationale"),
                draft.sections.reasons.join("\n")
            ));
        }
        let mut linked = tasks
            .iter()
            .filter(|task| draft.linked.binary_search(&task.id).is_ok())
            .collect::<Vec<_>>();
        linked.sort_by_key(|task| task.id);
        let refs = linked
            .into_iter()
            .map(|task| format!("- TSK-{:03} · {}", task.id, task.title))
            .collect::<Vec<_>>();
        if !refs.is_empty() {
            blocks.push(format!("## {}\n{}", t("Already linked"), refs.join("\n")));
        }
    }
    if !draft.sections.questions.is_empty() {
        blocks.push(format!(
            "## {}\n- {}",
            t("Open questions"),
            draft.sections.questions.join("\n- ")
        ));
    }
    if draft.mode == Mode::Agenda {
        let items = agenda(draft, tasks);
        if !items.is_empty() {
            let mut lines = vec![format!("## {}", t("Review open tasks"))];
            for task in items {
                lines.push(format!(
                    "- TSK-{:03} · {} · {}",
                    task.id,
                    task.title,
                    crate::ui::status_label(&task.status)
                ));
            }
            blocks.push(lines.join("\n"));
        }
    }
    blocks.join("\n\n")
}

// A repeated save opens the snapshot. Never replace a user's edits on a generated page.
pub(super) fn save_output(db: &mut Connection, draft: &Draft, body: &str) -> Result<i64, String> {
    let tx = db
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(|e| e.to_string())?;
    let source = validate(&tx, draft)?;
    let (kind, label) = match draft.mode {
        Mode::Decision => ("decision", t("Meeting decisions")),
        Mode::Agenda => ("agenda", t("Next agenda")),
        Mode::Review => return Err(t("Select a section first.").into()),
    };
    let digest = Sha256::digest(body.as_bytes()).to_vec();
    let existing = tx
        .query_row(
            "SELECT note_id FROM meeting_outputs WHERE source_id=?1 AND kind=?2 AND digest=?3",
            params![source.id, kind, digest],
            |r| r.get::<_, i64>(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    if let Some(id) = existing {
        if vestra_core::get_note(&tx, id)?.deleted_at.is_some() {
            return Err(t("Restore this page from Trash first.").into());
        }
        return Ok(id);
    }
    let note = vestra_core::create_note(
        &tx,
        format!("{} · {}", label, source.title),
        source.folder,
        String::new(),
        format!(
            "{body}\n\n---\n[{}](vestra-note:{})",
            t("Source"),
            source.id
        ),
        Some(source.id),
        source.project_id,
    )?;
    tx.execute("INSERT INTO meeting_outputs(source_id,kind,digest,note_id,created_at) VALUES(?1,?2,?3,?4,?5)",
        params![source.id,kind,digest,note.id,vestra_core::now_unix()]).map_err(|e|e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(note.id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use vestra_core::{create_note, get_note, list_tasks};

    fn add_task(db: &mut Connection, title: &str, project: Option<i64>) -> i64 {
        vestra_core::create_task(
            db,
            title.into(),
            String::new(),
            "medium".into(),
            project,
            None,
        )
        .unwrap()
        .id
    }

    fn fixture(body: &str) -> (Connection, Note) {
        let db = vestra_core::open_database(std::path::Path::new(":memory:")).unwrap();
        let project =
            vestra_core::create_project(&db, "OPICS".into(), String::new(), None).unwrap();
        let note = create_note(
            &db,
            "Review SIT".into(),
            "Work".into(),
            String::new(),
            body.into(),
            None,
            Some(project.id),
        )
        .unwrap();
        (db, note)
    }

    #[test]
    fn only_actionable_content_is_proposed() {
        let s = parse(
            "## Tindak lanjut\n- Uji SIT.\n- UJI  SIT\n- [x] Selesai\n| Abaikan |\n```md\n- [ ] Abaikan\n```\n```sql SELECT 1\n## Decisions\n- Kirim\nAlasan: Siap\n## Perlu konfirmasi\nSiapa?\n---\n```sql\n- [ ] Periksa",
        );
        assert_eq!(s.actions, ["Uji SIT.", "Periksa"]);
        assert_eq!(s.decisions, ["Kirim"]);
        assert_eq!(s.reasons, ["Siap"]);
        assert_eq!(s.questions, ["Siapa?"]);
    }

    #[test]
    fn checkbox_titles_take_precedence_over_section_and_question_syntax() {
        let (mut db, note) = fixture(
            "## Questions\n- [ ] Approved?\n- [ ] Action: Send slides\n- [ ] Decisions\n~~~md\n- [ ] Example\n~~~",
        );
        let d = draft(&db, &note, Mode::Review).unwrap();
        assert!(d.sections.questions.is_empty());
        assert_eq!(d.proposals.len(), 3);
        assert_eq!(d.proposals[0].title.text, "Approved?");
        assert_eq!(d.proposals[1].source, "action: send slides");
        assert_eq!(d.proposals[2].title.text, "Decisions");
        apply(&mut db, &d).unwrap();
        assert!(
            draft(&db, &note, Mode::Review)
                .unwrap()
                .proposals
                .is_empty()
        );
    }

    #[test]
    fn renamed_actions_share_the_existing_task_and_keep_source_identity_on_retry() {
        let (mut db, note) = fixture("- [ ] Verify\n## Actions\n- Send\n- Continue DRC\n- Later");
        let existing = add_task(&mut db, "DRC", note.project_id);
        add_task(&mut db, "Send", None);
        let mut d = draft(&db, &note, Mode::Review).unwrap();
        d.proposals[0].title = TextEdit::new("  drc. ");
        d.proposals[3].chosen = false;
        apply(&mut db, &d).unwrap();
        apply(&mut db, &d).unwrap();
        let reopened = draft(&db, &note, Mode::Review).unwrap();
        assert_eq!(reopened.proposals.len(), 1);
        assert_eq!(reopened.proposals[0].title.text, "Later");
        assert_eq!(reopened.linked.len(), 2);
        assert!(reopened.linked.contains(&existing));
        assert_eq!(list_tasks(&db).unwrap().len(), 3);
        assert_eq!(get_note(&db, note.id).unwrap().body, note.body);
    }

    #[test]
    fn stale_and_ambiguous_reviews_roll_back_all_writes() {
        let (mut db, note) = fixture("## Follow-ups\n- First\n- Second");
        let initial = draft(&db, &note, Mode::Review).unwrap();
        add_task(&mut db, "Second", note.project_id);
        assert!(apply(&mut db, &initial).is_err());
        add_task(&mut db, "Second.", note.project_id);
        let mut d = draft(&db, &note, Mode::Review).unwrap();
        assert!(apply(&mut db, &d).is_err());
        d.proposals[1].chosen = false;
        db.execute("UPDATE notes SET body='Edited' WHERE id=?1", [note.id])
            .unwrap();
        assert!(apply(&mut db, &d).is_err());
        assert_eq!(list_tasks(&db).unwrap().len(), 2);
        assert!(links(&db, note.id).unwrap().is_empty());
    }

    #[test]
    fn decisions_and_agenda_are_distinct_snapshots_and_preserve_manual_edits() {
        let (mut db, note) = fixture(
            "Decision: Send together\nRationale: One rollout\nQuestion: Who?\n- [ ] Verify",
        );
        let review = draft(&db, &note, Mode::Review).unwrap();
        apply(&mut db, &review).unwrap();
        let review = add_task(&mut db, "DRC", note.project_id);
        db.execute("UPDATE tasks SET status='review' WHERE id=?1", [review])
            .unwrap();
        add_task(&mut db, "Unrelated", None);
        let tasks = list_tasks(&db).unwrap();
        for mode in [Mode::Decision, Mode::Agenda] {
            let d = draft(&db, &note, mode).unwrap();
            let body = output(&d, &tasks);
            assert!(
                body.contains("Who?") && body.contains("Verify") && !body.contains("Unrelated")
            );
            assert_eq!(body.contains("One rollout"), mode == Mode::Decision);
            assert_eq!(body.contains("DRC"), mode == Mode::Agenda);
            let id = save_output(&mut db, &d, &body).unwrap();
            let saved = get_note(&db, id).unwrap();
            assert_eq!(saved.parent_id, Some(note.id));
            assert_eq!(
                crate::pages::notes_tools::note_reference(saved.body.lines().last().unwrap()),
                Some((t("Source"), note.id))
            );
            assert_eq!(saved.project_id, note.project_id);
            db.execute("UPDATE notes SET body='Edited' WHERE id=?1", [id])
                .unwrap();
            assert_eq!(save_output(&mut db, &d, &body).unwrap(), id);
            assert_eq!(get_note(&db, id).unwrap().body, "Edited");
        }
        assert_eq!(vestra_core::list_notes(&db, false).unwrap().len(), 3);
        assert_eq!(get_note(&db, note.id).unwrap().body, note.body);
    }
}
