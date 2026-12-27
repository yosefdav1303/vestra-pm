//! Reads which tasks a message is about: project, status, priority, dates and words of a title.

use super::dates::{self, Ask, Span};
use super::words::{self, Word, has, says, take};
use crate::App;
use crate::i18n::t;
use chrono::NaiveDate;
use vestra_core::{Project, Task};

pub(super) const OPEN: &[&str] = &["backlog", "todo", "in_progress", "review"];

pub(super) fn open(task: &Task) -> bool {
    !matches!(task.status.as_str(), "done" | "cancelled")
}

/// The items this bot may read.
pub(super) fn projects(s: &App) -> Vec<&Project> {
    let scope = super::scope(s);
    s.store.projects.iter().filter(|p| p.status != "archived" && scope.is_none_or(|id| id == p.id)).collect()
}

pub(super) fn tasks(s: &App) -> impl Iterator<Item = &Task> {
    let scope = super::scope(s);
    s.store.tasks.iter().filter(move |task| {
        task.deleted_at.is_none() && scope.is_none_or(|id| task.project_id == Some(id))
    })
}

#[derive(Clone, Debug, Default)]
pub(super) struct Filter {
    pub projects: Vec<i64>,
    pub without: Vec<i64>,
    /// "Tugas tanpa proyek".
    pub loose: bool,
    /// "Proyek ini", or a project name that does not exist.
    pub unclear: bool,
    pub statuses: &'static [&'static str],
    pub priorities: Vec<&'static str>,
    pub late: bool,
    pub undated: bool,
    /// The message names a status, instead of leaving it at what is open.
    pub told: bool,
    pub sprint: Option<i64>,
    pub parent: Option<i64>,
    pub days: Option<Span>,
    pub terms: Vec<String>,
}

impl Filter {
    /// What a next, shorter question changes: "yang Alpha aja", "kalau besok?". `None` when it
    /// limits nothing.
    pub fn next(&self, with: Filter) -> Option<Filter> {
        if with.plain() && !with.told || with.unclear {
            return None;
        }
        let days = with.days.or(if with.late || with.undated { None } else { self.days.clone() });
        let dated = days.is_some();
        Some(Filter {
            projects: if with.projects.is_empty() && !with.loose { self.projects.clone() } else { with.projects },
            without: [self.without.clone(), with.without].concat(),
            loose: with.loose || self.loose,
            unclear: false,
            statuses: if with.told { with.statuses } else { self.statuses },
            told: with.told || self.told,
            priorities: if with.priorities.is_empty() { self.priorities.clone() } else { with.priorities },
            late: with.late || self.late && !dated && !with.undated,
            undated: with.undated || self.undated && !dated && !with.late,
            sprint: with.sprint.or(self.sprint),
            parent: self.parent,
            days,
            terms: if with.terms.is_empty() { self.terms.clone() } else { with.terms },
        })
    }
}

/// Marks the projects the message names. A name made of everyday words, such as "Review",
/// only counts next to the word "proyek".
pub(super) fn name_projects(s: &App, list: &mut [Word], filter: &mut Filter) {
    let mut names: Vec<(i64, words::Name)> =
        projects(s).iter().map(|p| (p.id, words::name(&p.name))).collect();
    names.sort_by_key(|(_, name)| std::cmp::Reverse(name.len()));
    for (id, name) in &names {
        let mut from = 0;
        while let Some(at) = words::place(&list[from..], name) {
            let at = at.start + from..at.end + from;
            let before = at.start > 0 && says(list, at.start - 1, "proyek");
            let after = says(list, at.end, "proyek");
            if words::common(name) && !before && !after {
                from = at.start + 1;
                continue;
            }
            let start = at.start - usize::from(before);
            let except = start > 0 && ["kecuali", "bukan"].iter().any(|w| says(list, start - 1, w));
            // "Yang nggak di Alpha", "yang gak masuk proyek Alpha". In "ada yang telat ga di Alpha"
            // the "ga" only asks.
            let lead = (0..start).rev().find(|i| {
                !(["di", "ke", "dari"].contains(&list[*i].is) || ["masuk", "termasuk", "punya", "milik", "from"].contains(&list[*i].typed.as_str()))
            });
            // "Bukan di Alpha", "not in Alpha", "di luar Alpha", "outside Alpha".
            let apart = lead.filter(|i| {
                !list[*i].used && (list[*i].is == "bukan" || ["not", "luar", "outside"].contains(&list[*i].typed.as_str()))
            });
            let not = lead.filter(|i| {
                list[*i].is == "tidak" && !list[*i].used
                    && (list[*i + 1..start].iter().any(|w| w.typed.ends_with("masuk"))
                        || *i > 0 && ["yang", "yg", "that"].contains(&list[*i - 1].typed.as_str()))
            });
            let not = not.or(apart).filter(|_| !except);
            let except = except || not.is_some();
            let start = not.unwrap_or(start - usize::from(except));
            let end = at.end + usize::from(after && !before);
            list[start..end].iter_mut().for_each(|word| word.used = true);
            if except { &mut filter.without } else { &mut filter.projects }.push(*id);
            from = end;
        }
    }
}

/// "Tugas toko" for the project "Toko Online": one word of a longer name, when it belongs to
/// one project and stands in no title.
pub(super) fn part_of_project(s: &App, list: &mut [Word], filter: &mut Filter) {
    if !filter.projects.is_empty() {
        return;
    }
    for word in list.iter_mut().filter(|w| w.open() && w.is.is_empty() && w.typed.len() >= 4) {
        let mut fits = projects(s).into_iter().filter(|p| words::name(&p.name).contains(&word.typed)).map(|p| p.id);
        if let (Some(id), None) = (fits.next(), fits.next())
            && !titled(s, &word.typed)
        {
            word.used = true;
            filter.projects.push(id);
        }
    }
}

/// Whether a task the bot may read has this word in its title.
pub(super) fn titled(s: &App, typed: &str) -> bool {
    tasks(s).any(|task| words::name(&task.title).iter().any(|word| words::matches(word, typed)))
}

/// "Yang bukan urgent", "tidak penting", "aren't high priority": every other level.
fn other_priorities(list: &mut [Word]) -> Vec<&'static str> {
    for at in 1..list.len() {
        let out: &[&str] = match list[at].is {
            "urgent" => &["urgent"],
            "penting" => &["urgent", "high"],
            "tinggi" => &["high"],
            "rendah" => &["low"],
            _ => continue,
        };
        let not = (0..at).rev().find(|i| list[*i].is != "prioritas" && list[*i].typed != "terlalu" && list[*i].typed != "so");
        let Some(not) = not.filter(|i| !list[*i].used && ["bukan", "tidak", "kecuali"].contains(&list[*i].is)) else {
            continue;
        };
        list[not..=at].iter_mut().for_each(|word| word.used = true);
        words::drop(list, &["prioritas"]);
        return ["urgent", "high", "medium", "low"].into_iter().filter(|level| !out.contains(level)).collect();
    }
    Vec::new()
}

pub(super) fn priority(list: &mut [Word]) -> Vec<&'static str> {
    let mut found = Vec::new();
    for at in 0..list.len() {
        if list[at].used {
            continue;
        }
        let led = at > 0 && list[at - 1].is == "prioritas" || says(list, at + 1, "prioritas");
        let level = match list[at].is {
            "urgent" => "urgent",
            "tinggi" => "high",
            "penting" => "high",
            // "Sedang dikerjakan" is a status.
            "sedang" if !["dikerjakan", "kerja", "berjalan", "review"]
                .iter()
                .any(|next| says(list, at + 1, next)) => "medium",
            "rendah" if led || list.len() > 1 => "low",
            _ => continue,
        };
        list[at].used = true;
        found.push(level);
    }
    if !found.is_empty() {
        words::drop(list, &["prioritas"]);
    }
    found
}

/// The statuses the message asks for, longest phrases first.
pub(super) fn statuses(list: &mut [Word]) -> Option<&'static [&'static str]> {
    const PHRASES: &[(&[&str], &[&str])] = &[
        (&["bukan selesai", "bukan batal", "kecuali selesai", "tidak batal"], OPEN),
        (&["belum dikerjakan", "belum dimulai", "belum mulai", "belum kerja", "tidak dimulai", "belum disentuh"], &["backlog", "todo"]),
        (
            &["bukan sedang dikerjakan", "tidak sedang dikerjakan", "bukan di dikerjakan", "tidak di dikerjakan", "bukan dikerjakan", "tidak dikerjakan", "bukan berjalan", "tidak berjalan"],
            &["backlog", "todo", "review"],
        ),
        (&["bukan di review", "tidak di review", "bukan review", "tidak review"], &["backlog", "todo", "in_progress"]),
        (&["belum selesai", "belum selesaikan", "tidak selesai", "belum", "terbuka", "sisa"], OPEN),
        (&["sedang dikerjakan", "lagi dikerjakan", "sedang kerja", "lagi kerja", "di dikerjakan", "sedang berjalan", "berjalan", "dikerjakan"], &["in_progress"]),
        (&["lagi review", "sedang review", "di review", "review"], &["review"]),
        (&["backlog"], &["backlog"]),
        (&["batal", "batalkan", "tidak jadi"], &["cancelled"]),
        (&["sudah selesai", "sudah selesaikan", "selesai", "selesaikan"], &["done"]),
    ];
    PHRASES.iter().find(|(phrases, _)| words::take_apart(list, phrases)).map(|(_, statuses)| *statuses)
}

impl Filter {
    /// Reads everything but the title words. `list` is left with what was not understood.
    pub fn read(s: &App, list: &mut [Word], today: NaiveDate) -> Self {
        let mut filter = Filter::default();
        name_projects(s, list, &mut filter);
        if take(list, &["tanpa proyek", "tidak ada proyek", "tidak punya proyek", "belum ada proyek"])
            || lacking(list, &["proyek"])
        {
            filter.loose = true;
        }
        if take(list, &["proyek ini", "ini proyek"]) {
            filter.unclear = true;
        }
        let late = &["lewat tenggat", "tenggat lewat", "lewat jatuh tempo", "lewat batas waktu", "sudah lewat", "telat"];
        // "Belum telat" is the opposite of "telat".
        let early = take(list, &["belum telat", "tidak telat", "bukan telat", "belum lewat tenggat", "tidak lewat tenggat", "belum jatuh tempo", "belum lewat"]);
        filter.late = !early && take(list, late);
        filter.undated = take(
            list,
            &[
                "tanpa tenggat", "tanpa jatuh tempo", "tanpa a tenggat tanggal", "tidak ada tenggat",
                "tidak punya tenggat", "belum ada tenggat", "belum punya tenggat", "tanpa batas waktu",
                "tanpa tanggal", "tidak ada tanggal", "tidak tenggat",
            ],
        ) || lacking(list, &["tenggat tanggal", "tenggat", "tanggal", "jatuh tempo", "batas waktu"]);
        if filter.undated {
            words::drop(list, &["tenggat", "tanggal"]);
        }
        // "Harus selesai minggu ini" is a plan, "yang selesai minggu ini" is a result.
        // "Udah ada yang rampung belum" only asks with its last word.
        if has(list, "sudah")
            && has(list, "selesai")
            && let Some(last) = list.iter_mut().rfind(|w| !words::filler(&w.typed)).filter(|w| w.is == "belum")
        {
            last.used = true;
        }
        // "Yang perlu ditinjau" is the status itself.
        if has(list, "review") {
            words::drop(list, &["harus"]);
        }
        let must = has(list, "harus");
        let statuses = if must {
            words::drop(list, &["selesai", "selesaikan", "kerja", "dikerjakan", "harus"]);
            None
        } else {
            statuses(list)
        };
        // A second mention, such as "belum" after "terbuka", adds nothing.
        words::drop(list, &["sudah"]);
        filter.told = statuses.is_some();
        filter.statuses = statuses.unwrap_or(OPEN);
        filter.priorities = other_priorities(list);
        if filter.priorities.is_empty() {
            filter.priorities = priority(list);
        }
        let ask = if filter.statuses == ["done"] { Ask::Past } else { Ask::Ahead };
        filter.days = dates::range(list, today, ask);
        if early && filter.days.is_none() {
            filter.days = Some(Span { from: Some(today), until: None, part: None });
        }
        if has(list, "sprint") {
            filter.sprint = sprint(s, list, today);
        }
        filter
    }

    /// "Telat dan jatuh tempo hari ini" asks for two lists in one. No overdue task is due today
    /// or later, so taken together those words would never match anything.
    pub fn also(&self, today: NaiveDate) -> bool {
        self.late && self.days.as_ref().and_then(|days| days.from).is_some_and(|from| from >= today)
    }

    pub fn fits(&self, task: &Task, today: NaiveDate) -> bool {
        let due = task.due_date.and_then(crate::ui::day_of);
        let done = self.statuses == ["done"];
        let day = if done { task.completed_at.and_then(crate::ui::day_of) } else { due };
        let title = words::name(&task.title);
        self.statuses.contains(&task.status.as_str())
            && (self.projects.is_empty() || task.project_id.is_some_and(|id| self.projects.contains(&id)))
            && !task.project_id.is_some_and(|id| self.without.contains(&id))
            && !(self.loose && task.project_id.is_some())
            && (self.priorities.is_empty() || self.priorities.contains(&task.priority.as_str()))
            && (!self.late || due.is_some_and(|due| due < today) || self.also(today))
            && !(self.undated && due.is_some())
            && self.sprint.is_none_or(|id| task.sprint_id == Some(id))
            && self.parent.is_none_or(|id| task.parent_id == Some(id))
            && self.days.as_ref().is_none_or(|days| {
                day.is_some_and(|day| days.holds(day) || day < today && self.also(today))
            })
            && self.terms.iter().all(|term| title.iter().any(|word| words::matches(word, term)))
    }

    /// What the list is limited to, in the words of the answer.
    pub fn limits(&self, s: &App, today: NaiveDate) -> Vec<String> {
        let name = |id: &i64| s.store.project_name(Some(*id)).unwrap_or_default().to_owned();
        let mut said = Vec::new();
        if !self.terms.is_empty() {
            said.push(format!("“{}”", self.terms.join(" ")));
        }
        for priority in &self.priorities {
            said.push(t("{0} priority").replace("{0}", &crate::ui::priority_label(priority).to_lowercase()));
        }
        if !self.projects.is_empty() {
            let names: Vec<_> = self.projects.iter().map(name).collect();
            said.push(t("project {0}").replace("{0}", &names.join(", ")));
        }
        for id in &self.without {
            said.push(t("without project {0}").replace("{0}", &name(id)));
        }
        if self.loose {
            said.push(t("no project").to_owned());
        }
        if self.undated {
            said.push(t("no due date").to_owned());
        }
        if let Some(sprint) = self.sprint.and_then(|id| s.store.sprints.iter().find(|v| v.id == id)) {
            said.push(sprint.name.clone());
        }
        if let Some(task) = self.parent.and_then(|id| s.store.task(id)) {
            said.push(t("part of {0}").replace("{0}", &task.title));
        }
        if let Some(days) = &self.days {
            let label = days.label(today);
            said.push(if self.also(today) { t("overdue or due {0}").replace("{0}", &label) } else { label });
        }
        said
    }

    pub fn plain(&self) -> bool {
        !(self.late || self.undated || self.loose || self.unclear)
            && self.projects.is_empty()
            && self.without.is_empty()
            && self.priorities.is_empty()
            && self.sprint.is_none()
            && self.parent.is_none()
            && self.days.is_none()
            && self.terms.is_empty()
            && self.statuses == OPEN
    }
}

/// "Without a due date", "belum punya tanggal", "gak masuk proyek mana2": the small words
/// between are skipped. "Belum" needs one of them, because "belum tenggat" is about time.
fn lacking(list: &mut [Word], nouns: &[&str]) -> bool {
    let between = |w: &Word| {
        words::filler(&w.typed) || ["ada", "punya", "di", "ke"].contains(&w.is) || ["masuk", "termasuk", "dikasih", "diisi", "diset", "dipasang", "ditentukan", "set"].contains(&w.typed.as_str())
    };
    let found = (0..list.len()).find_map(|at| {
        if list[at].used || !["tanpa", "tidak", "belum"].contains(&list[at].is) {
            return None;
        }
        let end = (at + 1..list.len()).find(|i| list[*i].used || !between(&list[*i]))?;
        let noun = nouns.iter().find(|noun| says(list, end, noun))?;
        (list[at].is != "belum" || end > at + 1).then_some((at, end + noun.split(' ').count()))
    });
    let Some((at, end)) = found else {
        return false;
    };
    list[at..end].iter_mut().for_each(|word| word.used = true);
    true
}

/// The sprint by name, or the one that runs today.
pub(super) fn sprint(s: &App, list: &mut [Word], today: NaiveDate) -> Option<i64> {
    let scope = super::scope(s);
    let mut all: Vec<_> = s
        .store
        .sprints
        .iter()
        .filter(|v| scope.is_none() || v.project_id == scope)
        .collect();
    all.sort_by_key(|v| std::cmp::Reverse(v.name.len()));
    let named = all.iter().find_map(|v| {
        words::place(list, &words::name(&v.name)).map(|at| (v.id, at))
    });
    if let Some((id, at)) = named {
        list[at].iter_mut().for_each(|word| word.used = true);
        return Some(id);
    }
    let runs = |v: &&&vestra_core::Sprint| {
        let day = |at: Option<i64>| at.and_then(crate::ui::day_of);
        v.status == "active"
            || day(v.starts_at).is_some_and(|d| d <= today) && day(v.ends_at).is_some_and(|d| d >= today)
    };
    let id = all.iter().find(runs).map(|v| v.id);
    if id.is_some() {
        words::drop(list, &["sprint", "ini"]);
    }
    id
}

pub(super) fn status_words(status: &str) -> &'static str {
    match status {
        "backlog" => t("in the backlog"),
        "todo" => t("not started"),
        "in_progress" => t("in progress"),
        "review" => t("in review"),
        "done" => t("finished"),
        _ => t("cancelled"),
    }
}
