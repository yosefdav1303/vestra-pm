use super::*;
use vestra_core::Task;

#[derive(Clone, Serialize, Deserialize)]
pub(super) enum Request {
    Risk { followups: bool, team: bool },
    Meeting { day: Option<String>, client: bool },
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Brief {
    pub request: Request,
    pub event: Option<i64>,
    pub picked: Option<i64>,
    pub checked_tasks: usize,
    #[serde(default)]
    pub project_name: String,
    pub body: String,
    pub previous: Vec<Created>,
    pub closed: bool,
    #[serde(skip)]
    pub steps: bool,
    #[serde(skip)]
    pub choosing: bool,
    #[serde(skip)]
    pub edit: Option<TextEdit>,
}

impl Brief {
    pub fn title(&self) -> &'static str {
        match self.request {
            Request::Risk { .. } => t("Project risks"),
            Request::Meeting { .. } => t("Meeting brief"),
        }
    }

    pub fn team(&self) -> bool {
        matches!(self.request, Request::Risk { team: true, .. })
    }
}

fn has(words: &str, terms: &[&str]) -> bool {
    terms.iter().any(|term| mentions(words, term))
}

pub(super) fn request(words: &str) -> Option<Request> {
    if has(
        words,
        &["tiap", "setiap", "every", "pantau", "monitor", "watch"],
    ) {
        return None;
    }
    let meeting = has(words, &["meeting", "meetings", "rapat", "notulen"]);
    let project = has(words, &["proyek", "project", "projects"]);
    let followups = has(
        words,
        &[
            "tindak lanjut",
            "follow-up",
            "follow-ups",
            "follow up",
            "follow ups",
            "action items",
        ],
    );
    let team = has(words, &["team", "tim"])
        && has(words, &["update", "pembaruan", "kabar", "pesan", "message"]);
    if project
        && (has(
            words,
            &[
                "at risk",
                "berisiko",
                "terancam",
                "risiko",
                "risks",
                "risk",
                "falling behind",
            ],
        ) || (meeting || followups || team)
            && has(
                words,
                &[
                    "terlambat",
                    "telat",
                    "hambatan",
                    "terhambat",
                    "delay",
                    "delays",
                    "delayed",
                    "late",
                    "blocked",
                    "blockers",
                    "overdue",
                ],
            ))
    {
        return Some(Request::Risk { followups, team });
    }
    if !meeting
        || followups
        || has(words,&["buat tugas","buatkan tugas","create a task","create task","add task"])
        || !has(
            words,
            &[
                "bahan",
                "persiapan",
                "siapkan",
                "siapin",
                "prepare",
                "prep",
                "brief",
                "agenda",
            ],
        )
    {
        return None;
    }
    let day = if has(words, &["besok", "tomorrow"]) {
        ui::today().succ_opt()
    } else if has(words, &["hari ini", "today"]) {
        Some(ui::today())
    } else {
        words.split_whitespace().find_map(|word| {
            word.trim_end_matches(['.', '?', ','])
                .parse::<chrono::NaiveDate>()
                .ok()
        })
    };
    Some(Request::Meeting {
        day: day.map(|date| date.to_string()),
        client: has(words, &["client", "klien"]),
    })
}

fn open(db: &Connection, project: i64) -> Result<Vec<Task>, String> {
    db.prepare(&vestra_core::task_select(
        "project_id=?1 AND deleted_at IS NULL AND status NOT IN ('done','cancelled')
         ORDER BY due_date IS NULL,due_date,id",
    ))
    .map_err(|e| e.to_string())?
    .query_map([project], vestra_core::map_task_row)
    .map_err(|e| e.to_string())?
    .collect::<Result<_, _>>()
    .map_err(|e| e.to_string())
}

fn calendar_match(task: &Task, day: Option<&str>, client: bool) -> bool {
    let title = task.title.to_lowercase();
    has(&title, &["meeting", "rapat", "sync", "call", "pertemuan"])
        && (!client || has(&title, &["client", "klien"]))
        && task.due_date.and_then(ui::day_of).is_some_and(|date| {
            day.map_or_else(|| date >= ui::today(), |day| date.to_string() == day)
        })
}

pub(super) fn collect(
    db: &Connection,
    scope: Option<i64>,
    words: &str,
    request: Request,
) -> Result<Vec<Draft>, String> {
    let projects = db
        .prepare(
            "SELECT id,name FROM projects WHERE status NOT IN ('archived','done')
         AND (?1 IS NULL OR id=?1) ORDER BY name,id",
        )
        .map_err(|e| e.to_string())?
        .query_map([scope], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    let named: Vec<_> = projects
        .iter()
        .filter(|(_, name)| mentions(words, name))
        .map(|(id, _)| *id)
        .collect();
    let explicit = ["proyek ", "project "].iter().any(|prefix| {
        words.split_once(prefix).is_some_and(|(_, rest)| {
            !has(
                rest.split_whitespace().next().unwrap_or_default(),
                &[
                    "yang",
                    "mana",
                    "ini",
                    "at",
                    "risk",
                    "risks",
                    "is",
                    "that",
                    "which",
                    "delays",
                    "terancam",
                    "berisiko",
                    "risiko",
                    "with",
                    "for",
                    "terlambat",
                    "dengan",
                ],
            )
        })
    });
    let picker = |choices| {
        Ok(vec![Draft::new(
            Source::ChooseBrief {
                request: request.clone(),
                choices,
            },
            scope,
        )])
    };
    if named.len() > 1 {
        return picker(named.into_iter().map(|id| (id, None)).collect());
    }
    if projects.is_empty() || named.is_empty() && explicit {
        return picker(Vec::new());
    }
    let ids: Vec<_> = projects
        .iter()
        .map(|(id, _)| *id)
        .filter(|id| named.is_empty() || named.contains(id))
        .collect();
    if let Request::Meeting { day, client } = &request {
        let mut choices = Vec::new();
        for &id in &ids {
            for task in open(db, id)? {
                if calendar_match(&task, day.as_deref(), *client) {
                    choices.push((id, Some(task.id)));
                }
            }
        }
        if choices.is_empty() {
            choices.extend(ids.into_iter().map(|id| (id, None)));
        }
        return match choices.as_slice() {
            [(id, event)] => Ok(vec![build(db, scope, *id, request, *event, None)?]),
            _ => picker(choices),
        };
    }
    let mut results = Vec::new();
    for &id in &ids {
        let draft = build(db, scope, id, request.clone(), None, None)?;
        if ids.len() == 1 || draft.evidence.iter().any(|fact| fact.task.is_some()) {
            results.push(draft);
        }
    }
    if results.is_empty() {
        results.push(Draft::new(Source::NoRisk, scope));
    }
    Ok(results)
}

fn meeting_note(
    db: &Connection,
    project: i64,
    picked: Option<i64>,
) -> Result<Option<Note>, String> {
    if let Some(id) = picked {
        let note = vestra_core::get_note(db, id).map_err(|_| changed())?;
        return visible(&note, Some(project))
            .then_some(Some(note))
            .ok_or_else(changed);
    }
    let mut query = db
        .prepare(&format!(
            "SELECT {} FROM notes WHERE project_id=?1 AND deleted_at IS NULL AND folder!=?2
         AND NOT EXISTS (SELECT 1 FROM meeting_outputs WHERE note_id=notes.id)
         AND id NOT IN (SELECT CAST(value AS INTEGER) FROM settings WHERE key GLOB 'native.bot.report.*')
         ORDER BY updated_at DESC,id DESC",
            vestra_core::NOTE_COLS
        ))
        .map_err(|e| e.to_string())?;
    let rows = query
        .query_map(
            params![project, crate::pages::ARCHIVE_FOLDER],
            vestra_core::map_note_row,
        )
        .map_err(|e| e.to_string())?;
    for row in rows {
        let note = row.map_err(|e| e.to_string())?;
        let label = format!("{} {}", note.title, note.tags).to_lowercase();
        if has(
            &label,
            &["meeting", "rapat", "notulen", "minutes", "standup", "sync"],
        ) || !meeting::parse(&note.body).decisions.is_empty()
            || has(
                &note.body.to_lowercase(),
                &["## tindak lanjut", "## follow-ups", "## action items"],
            )
        {
            return Ok(Some(note));
        }
    }
    Ok(None)
}

fn fact(text: String, task: Option<i64>, note: Option<i64>) -> Evidence {
    Evidence { text, task, note }
}

fn risks(tasks: &[Task]) -> Vec<Evidence> {
    let active: HashSet<_> = tasks.iter().map(|task| task.id).collect();
    let mut evidence = Vec::new();
    for task in tasks {
        if let Some(date) = task
            .due_date
            .and_then(ui::day_of)
            .filter(|d| *d < ui::today())
        {
            evidence.push(fact(
                format!("{} · {date} · {}", t("Overdue"), task.title),
                Some(task.id),
                None,
            ));
        }
        for dependency in vestra_core::parse_dependencies(&task.depends_on) {
            if active.contains(&dependency) && dependency != task.id {
                let label = t("Waiting for TSK-{0}").replace("{0}", &format!("{dependency:03}"));
                evidence.push(fact(
                    format!("{label} · {}", task.title),
                    Some(task.id),
                    None,
                ));
                evidence.push(fact(t("Open dependency").into(), Some(dependency), None));
            }
        }
    }
    evidence
}

pub(super) fn build(
    db: &Connection,
    scope: Option<i64>,
    project: i64,
    request: Request,
    event: Option<i64>,
    picked: Option<i64>,
) -> Result<Draft, String> {
    if !allowed(scope, Some(project)) {
        return Err(changed());
    }
    let name: String = db
        .query_row(
            "SELECT name FROM projects WHERE id=?1 AND status NOT IN ('archived','done')",
            [project],
            |r| r.get(0),
        )
        .map_err(|_| changed())?;
    let tasks = open(db, project)?;
    let mut evidence = match &request {
        Request::Risk { .. } => risks(&tasks),
        Request::Meeting { day, client } => {
            let mut found = Vec::new();
            if let Some(id) = event {
                let task = tasks
                    .iter()
                    .find(|task| task.id == id && calendar_match(task, day.as_deref(), *client))
                    .ok_or_else(changed)?;
                let date = task.due_date.and_then(ui::day_of).ok_or_else(changed)?;
                found.push(fact(
                    format!("{} · {date} · {}", t("Calendar"), task.title),
                    Some(id),
                    None,
                ));
            } else {
                let mut line = t("I found no matching meeting in Calendar.").to_owned();
                if let Some(day) = day {
                    line.push_str(&format!(" {day}"));
                }
                found.push(fact(line, None, None));
            }
            for task in tasks.iter().filter(|task| Some(task.id) != event).take(5) {
                let due = task
                    .due_date
                    .and_then(ui::day_of)
                    .map(|date| format!(" · {date}"))
                    .unwrap_or_default();
                found.push(fact(
                    format!("{}{due} · {}", ui::status_label(&task.status), task.title),
                    Some(task.id),
                    None,
                ));
            }
            found
        }
    };
    let mut draft = Draft::new(Source::Project, Some(project));
    if evidence.is_empty() {
        draft.source = Source::NoRisk;
        return Ok(draft);
    }
    let mut question = false;
    match meeting_note(db, project, picked) {
        Ok(Some(note)) => {
            let sections = meeting::parse(&note.body);
            question = !sections.questions.is_empty();
            if matches!(
                request,
                Request::Risk {
                    followups: true,
                    ..
                }
            ) && (!sections.actions.is_empty() || picked.is_some())
            {
                draft = Draft::meeting(db, Some(&note), &note.body, scope)?;
            } else {
                draft.source = Source::Note {
                    id: note.id,
                    digest: digest(&note),
                };
            }
            let date = ui::day_of(note.updated_at).ok_or_else(changed)?;
            evidence.push(fact(
                format!("{} · {date}", t("Note updated")),
                None,
                Some(note.id),
            ));
            for (label, lines) in [
                (t("Meeting decisions"), sections.decisions),
                (t("Rationale"), sections.reasons),
                (t("Open questions"), sections.questions),
            ] {
                for line in lines.into_iter().take(3) {
                    evidence.push(fact(format!("{label} · {line}"), None, Some(note.id)));
                }
            }
            if matches!(request, Request::Risk { .. }) {
                for line in checklist::non_code_lines(&note.body)
                    .filter_map(|line| {
                        let line = line.trim_start_matches(['#', '*', '-', ' ']);
                        let (label, cause) = line.split_once(':')?;
                        (matches!(
                            label.trim().to_lowercase().as_str(),
                            "blocker"
                                | "blocked by"
                                | "cause"
                                | "hambatan"
                                | "penyebab"
                                | "kendala"
                        ) && !cause.trim().is_empty())
                        .then_some(cause.trim())
                    })
                    .take(3)
                {
                    evidence.push(fact(
                        format!("{} · {line}", t("Recorded blocker")),
                        None,
                        Some(note.id),
                    ));
                }
            }
        }
        Ok(None) => evidence.push(fact(
            t("I found no meeting notes in this project.").into(),
            None,
            None,
        )),
        Err(_) if picked.is_none() => evidence.push(fact(
            t("I couldn’t check the meeting notes.").into(),
            None,
            None,
        )),
        Err(error) => return Err(error),
    }
    if !question {
        let prompt = match request {
            Request::Meeting { .. } => t("Which decisions do we need at this meeting?"),
            Request::Risk { .. } => t("What needs to change to get back on schedule?"),
        };
        evidence.push(fact(
            format!("{} · {prompt}", t("Open questions")),
            None,
            None,
        ));
    }
    let mut body = name.clone();
    for item in &evidence {
        body.push_str("\n- ");
        if let Some(id) = item.task {
            body.push_str(&format!("TSK-{id:03} · "));
        }
        body.push_str(&item.text);
    }
    draft.evidence = evidence;
    draft.brief = Some(Brief {
        request,
        event,
        picked,
        checked_tasks: tasks.len(),
        project_name:name,
        body,
        previous: Vec::new(),
        closed: false,
        steps: false,
        choosing: false,
        edit: None,
    });
    Ok(draft)
}

impl Draft {
    pub(super) fn created(&self) -> impl Iterator<Item = &Created> {
        let current: &[Created] = match &self.state {
            State::Created(items) => items,
            _ => &[],
        };
        self.brief
            .iter()
            .flat_map(|b| b.previous.iter())
            .chain(current)
    }

    pub(super) fn update_body(&self, tasks: &[Task]) -> Result<String, String> {
        let info = self.brief.as_ref().ok_or_else(changed)?;
        let mut text = info.body.clone();
        for created in self.created() {
            let task = tasks
                .iter()
                .find(|t| {
                    t.id == created.id
                        && t.project_id == self.project
                        && t.deleted_at.is_none()
                        && digest(t) == created.digest
                })
                .ok_or_else(changed)?;
            text.push_str(&format!(
                "\n- {} · TSK-{:03} · {}",
                t("Task created"),
                task.id,
                task.title
            ));
        }
        Ok(text)
    }

    pub(super) fn check_brief(&self, db: &Connection, scope: Option<i64>) -> Result<(), String> {
        if let Some(info) = &self.brief {
            let fresh = build(
                db,
                scope,
                self.project.ok_or_else(changed)?,
                info.request.clone(),
                info.event,
                info.picked,
            )?;
            if info.edit.is_some() || fresh.brief.as_ref().is_none_or(|value| value.project_name != info.project_name)
                || digest(&fresh.evidence) != digest(&self.evidence) {
                return Err(changed());
            }
        }
        Ok(())
    }

    pub(super) fn refresh_brief(
        &self,
        db: &Connection,
        scope: Option<i64>,
    ) -> Result<Self, String> {
        let info = self.brief.as_ref().ok_or_else(changed)?;
        let mut fresh = build(
            db,
            scope,
            self.project.ok_or_else(changed)?,
            info.request.clone(),
            info.event,
            info.picked,
        )?;
        if let Some(next) = &mut fresh.brief {
            if next.project_name == info.project_name && digest(&fresh.evidence) == digest(&self.evidence) {
                next.body.clone_from(&info.body);
            }
            next.closed = info.closed;
            next.previous.clone_from(&info.previous);
            if let State::Created(tasks) = &self.state {
                next.previous.extend_from_slice(tasks);
            }
        }
        Ok(fresh)
    }
}
