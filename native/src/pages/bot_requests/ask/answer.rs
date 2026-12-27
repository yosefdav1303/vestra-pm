//! Answers questions about the user's own work, calculated on this device.

use super::dates::{self, Ask, Span};
use super::filters::{self, Filter};
use super::words::{self, Word, filler, has, take};
use super::{Reply, change};
use crate::App;
use crate::bots::Builtin;
use crate::i18n::t;
use crate::pages::bot_requests::local;
use chrono::{DateTime, Duration, Local, NaiveDate, NaiveTime};
use vestra_core::Task;

/// Most tasks one answer lists. The first line always has the true number.
const MOST: usize = 50;

pub(super) fn count(n: usize, one: &str, many: &str) -> String {
    t(if n == 1 { one } else { many }).replace("{0}", &n.to_string())
}

/// A task as a line of a list: title, project, and the day in words.
pub(super) fn row(s: &App, task: &Task, today: NaiveDate) -> String {
    let mut parts = vec![task.title.clone()];
    let twin = filters::tasks(s).any(|other| other.id != task.id && other.title == task.title);
    if let Some(project) = s.store.project_name(task.project_id) {
        parts.push(project.to_owned());
    } else if twin {
        parts.push(format!("#{}", task.id));
    }
    let done = task.completed_at.filter(|_| task.status == "done").and_then(dates::local);
    if let Some(done) = done {
        parts.push(t("finished {0}").replace("{0}", &dates::day(done.date_naive(), today)));
    } else if let Some(due) = task.due_date {
        let day = dates::when(due, today);
        let late = filters::open(task) && dates::local(due).is_some_and(|d| d.date_naive() < today);
        parts.push(if late { t("overdue since {0}").replace("{0}", &day) } else { day });
    }
    parts.join(" · ")
}

fn list(s: &App, tasks: &[&Task], today: NaiveDate, say: String) -> Reply {
    let shown = &tasks[..tasks.len().min(MOST)];
    let say = if tasks.len() > MOST {
        let cut = t("Showing {0} of {1} tasks. See the rest in Tasks.")
            .replace("{0}", &MOST.to_string())
            .replace("{1}", &tasks.len().to_string());
        format!("{say}\n\n{cut}")
    } else {
        say
    };
    Reply {
        say,
        tasks: shown.iter().map(|task| task.id).collect(),
        rows: shown.iter().map(|task| row(s, task, today)).collect(),
        needs: Some(Builtin::Reports),
        ..Reply::default()
    }
}

fn late(tasks: &[&Task], today: NaiveDate) -> usize {
    tasks
        .iter()
        .filter(|task| filters::open(task))
        .filter(|task| task.due_date.and_then(crate::ui::day_of).is_some_and(|day| day < today))
        .count()
}

/// By due date, then priority, as reports have always done.
fn sort(tasks: &mut [&Task]) {
    let level = |task: &Task| match task.priority.as_str() {
        "urgent" => 0,
        "high" => 1,
        "medium" => 2,
        _ => 3,
    };
    tasks.sort_by_key(|task| {
        let done = task.completed_at.filter(|_| task.status == "done");
        (done.map(|at| -at).or(task.due_date).unwrap_or(i64::MAX), level(task), task.id)
    });
}

/// Openings of a question that needs knowledge or writing, not the workspace.
const GENERAL: &str = "jelaskan jelasin explain terjemahkan translate tulis tuliskan write kenapa mengapa \
    why ide idea ideas pantun puisi poem cerita story cara caranya tips saran translate artinya arti \
    define definisi rekomendasi rekomendasikan recommend siapa who hitung calculate ringkas ringkasan \
    rangkum rangkuman summarize summary laporan report bandingkan compare analisa analisis analyze \
    draft draf balas reply email surat";

/// Words that only carry a question, whatever it is about.
const ASKING: &[&str] = &[
    "apa", "ada", "aku", "kamu", "berapa", "many", "much", "mana", "punya", "di", "dari", "ke", "gimana", "dan",
    "lagi", "harus", "hari", "tugas", "bisa", "bantu", "semua", "cek", "cari", "selesai", "sudah", "kapan",
    "tenggat", "status", "ini", "kerja", "dulu", "jadi", "paling", "tanggal", "jam", "waktu", "belum", "tidak",
    "dalam", "per", "jatuh", "tempo", "batas",
];

fn unread(list: &[Word], also: &[&str]) -> Vec<String> {
    list.iter()
        .filter(|w| !w.used && !filler(&w.typed) && !ASKING.contains(&w.is) && !also.contains(&w.is))
        .map(|w| w.typed.clone())
        .collect()
}

pub(super) type Read = fn(&App, &str, DateTime<Local>) -> Option<Reply>;
type Way = fn(&App, &str, &[Word], NaiveDate, Now) -> Option<Reply>;

fn short(prompt: &str) -> bool {
    prompt.len() <= 300 && !prompt.contains('\n') && !prompt.contains("://")
}

pub(super) fn read(s: &App, prompt: &str, now: DateTime<Local>) -> Option<Reply> {
    if !short(prompt) {
        return None;
    }
    talk(s, &words::split(prompt, &super::known(s))).or_else(|| {
        look_up(s, prompt, now, &[
            focus, sprint_end, progress, projects, calendar, reminders, items, one_task, first, tasks,
        ])
    })
}

/// Only the answers that are a list, a date or a number from the workspace, without small talk
/// and without advice.
pub(super) fn plain(s: &App, prompt: &str, now: DateTime<Local>) -> Option<Reply> {
    look_up(s, prompt, now, &[focus, sprint_end, progress, projects, calendar, reminders, one_task, tasks])
}

fn look_up(s: &App, prompt: &str, now: DateTime<Local>, ways: &[Way]) -> Option<Reply> {
    if !short(prompt) {
        return None;
    }
    let today = now.date_naive();
    let list = words::split(prompt, &super::known(s));
    if let Some(reply) = follow(s, prompt, &list, now) {
        return Some(reply);
    }
    let general = |w: &Word| !w.used && GENERAL.split_whitespace().any(|word| word == w.typed);
    let lower = prompt.to_lowercase();
    // "Apa itu inflasi", "what is a sprint", "how do I stay focused".
    let defines = ["apa itu ", "what is a ", "what is an ", "what are ", "how do i ", "how to ", "how can i "]
        .iter()
        .any(|lead| lower.starts_with(lead));
    // "Laporan" in the title "Laporan pajak" asks for nothing.
    let mut rest = list.clone();
    change::full_title(s, &mut rest);
    filters::name_projects(s, &mut rest, &mut Filter::default());
    if defines || rest.iter().take(4).any(general) {
        return None;
    }
    let mut reply = ways.iter().find_map(|way| way(s, prompt, &list, today, now))?;
    if reply.act.is_none() && reply.search.is_none() && reply.wants.is_none() {
        reply.asked = vec![prompt.to_owned()];
    }
    Some(reply)
}

/// A short message that only changes the limits of the list or the day before it.
fn follow(s: &App, prompt: &str, list: &[Word], now: Now) -> Option<Reply> {
    let asked = &super::previous(s)?.asked;
    let last = asked.last()?;
    let own = ["tugas", "catatan", "file", "fokus", "kalender", "rapat", "pengingat", "berapa", "subtugas"];
    if list.len() > 7 || own.iter().any(|w| has(list, w)) && !has(list, "gimana") {
        return None;
    }
    let today = now.date_naive();
    let known = super::known(s);
    let mut left = list.to_vec();
    let mut more = Filter::read(s, &mut left, today);
    filters::part_of_project(s, &mut left, &mut more);
    let starts = ["kalau", "kalo", "klo", "kl", "if", "khusus", "if's", "versi"];
    let extra: Vec<String> = unread(&left, &["proyek", "prioritas", "buat", "sebelum", "tugas"])
        .into_iter()
        .filter(|w| !starts.contains(&w.as_str()))
        .collect();
    let asks = ["cek", "cari", "bisa", "bantu", "kapan"].iter().any(|w| has(&left, w));
    if asks || !extra.is_empty() {
        return None;
    }
    let first = words::split(&asked[0], &known);
    // The answer was about a day, not a list of tasks: ask the same for the other day.
    if focus(s, last, &first, today, now).is_some() || calendar(s, last, &first, today, now).is_some() {
        let day = more.days?;
        let past = has(&first, "fokus");
        let mut old = words::split(last, &known);
        dates::range(&mut old, today, if past { Ask::Past } else { Ask::Ahead });
        let kept: Vec<&str> = old.iter().filter(|w| !w.used).map(|w| &last[w.at.clone()]).collect();
        let mut new = list.to_vec();
        dates::range(&mut new, today, if past { Ask::Past } else { Ask::Ahead }).unwrap_or(day);
        let said: Vec<&str> = new.iter().filter(|w| w.used).map(|w| &prompt[w.at.clone()]).collect();
        let whole = format!("{} {}", kept.join(" "), said.join(" "));
        let list = words::split(&whole, &known);
        let mut reply = [focus, calendar].iter().find_map(|ask| ask(s, &whole, &list, today, now))?;
        reply.asked = vec![whole];
        return Some(reply);
    }
    tasks(s, &asked[0], &first, today, now)?;
    let mut filter: Option<Filter> = None;
    for text in asked {
        let mut words = words::split(text, &known);
        let mut next = Filter::read(s, &mut words, today);
        filters::part_of_project(s, &mut words, &mut next);
        if filter.is_none() {
            next.terms = unread(&words, LIMITS).into_iter().filter(|term| filters::titled(s, term)).collect();
        }
        filter = match filter {
            Some(filter) => filter.next(next),
            None => Some(next),
        };
    }
    let mut filter = filter?;
    // "Yang kemarin" after finished tasks is about the day they were finished.
    if filter.statuses == ["done"] && more.days.is_some() {
        more.days = dates::range(&mut list.to_vec(), today, Ask::Past);
    }
    filter = filter.next(more)?;
    let mut reply = found(s, filter, &[], false, today);
    reply.asked = asked.iter().cloned().chain([prompt.to_owned()]).collect();
    Some(reply)
}

type Now = DateTime<Local>;

/// Greetings, thanks and "what can you do" when no AI is connected.
fn talk(s: &App, list: &[Word]) -> Option<Reply> {
    let name = words::name(crate::pages::bot_view::name(s));
    let left: Vec<&Word> = list
        .iter()
        .filter(|w| !filler(&w.typed) && !name.contains(&w.typed) && !["bro", "gan", "min", "kak"].contains(&w.typed.as_str()))
        .collect();
    let all = |fits: &dyn Fn(&Word) -> bool| !left.is_empty() && left.iter().all(|w| fits(w));
    let greets = |w: &Word| {
        ["halo", "pagi", "siang", "sore", "malam"].contains(&w.is) || ["selamat", "good", "permisi"].contains(&w.typed.as_str())
    };
    if all(&greets) || all(&|w| greets(w) || w.is == "apa" || w.typed == "kabar") && has(list, "halo") {
        return Some(Reply { say: t("Hi. What would you like to check or do?").to_owned(), ..Reply::default() });
    }
    let thanks = |w: &Word| w.is == "terima" || ["terima", "banyak", "much", "so", "very", "sekali"].contains(&w.typed.as_str());
    if all(&|w| thanks(w) || w.is == "kamu" || w.is == "kasih") && list.iter().any(thanks) {
        return Some(Reply { say: t("You’re welcome.").to_owned(), ..Reply::default() });
    }
    let helps = |w: &Word| {
        ["apa", "bisa", "kamu", "bantu", "aku", "gimana", "di"].contains(&w.is)
            || ["fitur", "lakukan", "features", "caranya", "pakai", "semuanya"].contains(&w.typed.as_str())
    };
    let can = has(list, "bantu") || has(list, "bisa") && (has(list, "kamu") || has(list, "apa"));
    if all(&helps) && can {
        return Some(Reply {
            say: t("I can answer questions about your tasks, notes, files, calendar and focus time, create and change tasks and notes, and run scheduled checks. Every change waits for your approval.").to_owned(),
            ..Reply::default()
        });
    }
    None
}

fn duration(seconds: i64) -> String {
    let minutes = seconds / 60;
    let (h, m) = (minutes / 60, minutes % 60);
    let hours = count(h as usize, "{0} hour", "{0} hours");
    let rest = count(m as usize, "{0} minute", "{0} minutes");
    match (h, m) {
        (0, _) => rest,
        (_, 0) => hours,
        _ => format!("{hours} {rest}"),
    }
}

fn focus(s: &App, _: &str, list: &[Word], today: NaiveDate, _: Now) -> Option<Reply> {
    if !has(list, "fokus") {
        return None;
    }
    let mut list = list.to_vec();
    let mut filter = Filter::default();
    let titled = change::full_title(s, &mut list);
    filters::name_projects(s, &mut list, &mut filter);
    let days = dates::range(&mut list, today, Ask::Past);
    filters::part_of_project(s, &mut list, &mut filter);
    if !unread(&list, &["fokus", "hours", "menit"]).iter().all(|w| ["lama", "durasi", "spend", "spent", "habis", "habisin"].contains(&w.as_str())) {
        return None;
    }
    let days = days.unwrap_or(Span { from: Some(today), until: today.succ_opt(), part: None });
    let limited = !titled.is_empty() || !filter.projects.is_empty() || super::scope(s).is_some();
    let mut each: Vec<(i64, i64)> = Vec::new();
    let mut total = 0;
    for item in &s.store.focus {
        let task = item.task_id.and_then(|id| s.store.task(id));
        let ours = !limited
            || task.is_some_and(|task| {
                (titled.is_empty() || titled.contains(&task.id))
                    && (filter.projects.is_empty() || task.project_id.is_some_and(|id| filter.projects.contains(&id)))
                    && super::scope(s).is_none_or(|id| task.project_id == Some(id))
            });
        if !ours || !crate::ui::day_of(item.started_at).is_some_and(|day| days.holds(day)) {
            continue;
        }
        total += item.seconds;
        if let Some(task) = task {
            match each.iter_mut().find(|(id, _)| *id == task.id) {
                Some((_, sum)) => *sum += item.seconds,
                None => each.push((task.id, item.seconds)),
            }
        }
    }
    each.sort_by_key(|(_, seconds)| -seconds);
    let mut about: Vec<String> = titled.iter().filter_map(|id| s.store.task(*id)).map(|v| v.title.clone()).collect();
    about.extend(filter.projects.iter().filter_map(|id| s.store.project_name(Some(*id))).map(str::to_owned));
    about.push(days.label(today));
    let about = about.join(", ");
    let say = if total == 0 {
        t("No focus time recorded: {0}.").replace("{0}", &about)
    } else {
        t("{0} of focus time: {1}.").replace("{0}", &duration(total)).replace("{1}", &about)
    };
    let name = |id: i64| s.store.task(id).map(|v| v.title.clone()).unwrap_or_default();
    Some(Reply {
        say,
        rows: each.iter().map(|(id, seconds)| format!("{} · {}", name(*id), duration(*seconds))).collect(),
        tasks: each.iter().map(|(id, _)| *id).collect(),
        needs: Some(Builtin::Reports),
        ..Reply::default()
    })
}

fn sprint_end(s: &App, _: &str, list: &[Word], today: NaiveDate, _: Now) -> Option<Reply> {
    if !has(list, "sprint") || has(list, "tugas") || !(has(list, "kapan") || has(list, "berapa")) {
        return None;
    }
    let mut list = list.to_vec();
    let id = filters::sprint(s, &mut list, today)?;
    if !unread(&list, &["sprint", "akhir", "sisa", "mulai"]).is_empty() {
        return None;
    }
    let sprint = s.store.sprints.iter().find(|v| v.id == id)?;
    let tasks: Vec<&Task> = filters::tasks(s).filter(|v| v.sprint_id == Some(id) && v.status != "cancelled").collect();
    let done = tasks.iter().filter(|v| v.status == "done").count();
    let end = sprint.ends_at.and_then(crate::ui::day_of);
    let end = end.map_or(t("no end date").to_owned(), |day| t("ends {0}").replace("{0}", &dates::day(day, today)));
    let mut open: Vec<&Task> = tasks.iter().copied().filter(|v| filters::open(v)).collect();
    sort(&mut open);
    let say = format!(
        "{}: {end}. {}",
        sprint.name,
        t("{0} of {1} tasks finished.").replace("{0}", &done.to_string()).replace("{1}", &tasks.len().to_string())
    );
    Some(self::list(s, &open, today, say))
}

fn progress(s: &App, _: &str, list: &[Word], today: NaiveDate, _: Now) -> Option<Reply> {
    let asks = list.iter().any(|w| {
        ["progres", "progress", "progresnya", "perkembangan", "going", "kabar", "kabarnya", "status", "statusnya", "sejauh", "far", "coming", "persen"].contains(&w.typed.as_str())
    }) || has(list, "gimana") || has(list, "sampai") && has(list, "mana");
    if !asks || has(list, "tugas") {
        return None;
    }
    let mut list = list.to_vec();
    if !change::full_title(s, &mut list).is_empty() {
        return None;
    }
    let mut filter = Filter::default();
    filters::name_projects(s, &mut list, &mut filter);
    filters::part_of_project(s, &mut list, &mut filter);
    let &[id] = &filter.projects[..] else {
        return None;
    };
    let known = ["proyek", "dikerjakan", "status", "sampai", "berjalan"];
    if unread(&list, &known).iter().any(|w| !["going", "kabar", "kabarnya", "perkembangan", "perkembangannya", "sejauh", "far", "along", "coming", "doing", "persen"].contains(&w.as_str())) {
        return None;
    }
    let all: Vec<&Task> = filters::tasks(s).filter(|v| v.project_id == Some(id) && v.status != "cancelled").collect();
    let name = s.store.project_name(Some(id))?;
    let mut open: Vec<&Task> = all.iter().copied().filter(|v| filters::open(v)).collect();
    sort(&mut open);
    let mut say = if all.is_empty() {
        t("{0} has no tasks yet.").replace("{0}", name)
    } else {
        t("{0}: {1} of {2} tasks finished")
            .replace("{0}", name)
            .replace("{1}", &(all.len() - open.len()).to_string())
            .replace("{2}", &all.len().to_string())
    };
    let late = late(&open, today);
    if late > 0 {
        say.push_str(&format!(", {}", t("{0} overdue").replace("{0}", &late.to_string())));
    }
    let doing = open.iter().filter(|v| v.status == "in_progress").count();
    if doing > 0 {
        say.push_str(&format!(", {}", t("{0} in progress").replace("{0}", &doing.to_string())));
    }
    open.truncate(8);
    if !open.is_empty() {
        say.push_str(&format!(".\n\n{}", t("Next by due date:")));
    }
    Some(self::list(s, &open, today, say))
}

fn projects(s: &App, prompt: &str, list: &[Word], today: NaiveDate, _: Now) -> Option<Reply> {
    if !has(list, "proyek") || ["tugas", "catatan", "file", "subtugas", "sprint", "telat", "tenggat", "fokus"].iter().any(|w| has(list, w)) {
        return None;
    }
    let mut left = list.to_vec();
    let mut filter = Filter::default();
    filters::name_projects(s, &mut left, &mut filter);
    if !filter.projects.is_empty() || !unread(&left, &["proyek", "terbuka", "berjalan", "sedang"]).is_empty() {
        return None;
    }
    let all = filters::projects(s);
    let active = has(list, "terbuka") || has(list, "berjalan");
    let shown: Vec<_> = all.iter().filter(|p| !active || p.status == "active").collect();
    // "Cek proyek" names no project and asks for no list.
    let vague = has(list, "cek") || list.iter().any(|w| w.typed == "ini") || prompt.split_whitespace().count() == 1;
    if vague && all.len() > 1 {
        return Some(Reply {
            say: t("Which project should I check?").to_owned(),
            options: all
                .iter()
                .map(|p| (p.name.clone(), t("How is project {0} going?").replace("{0}", &p.name)))
                .collect(),
            ..Reply::default()
        });
    }
    let rows = shown.iter().map(|p| {
        let open: Vec<&Task> = filters::tasks(s).filter(|v| v.project_id == Some(p.id) && filters::open(v)).collect();
        let late = late(&open, today);
        let mut row = format!("{} · {}", p.name, count(open.len(), "{0} open task", "{0} open tasks"));
        if late > 0 {
            row.push_str(&format!(", {}", t("{0} overdue").replace("{0}", &late.to_string())));
        }
        row
    });
    let say = match (shown.len(), active) {
        (0, _) => t("There are no projects yet.").to_owned(),
        (n, true) => count(n, "{0} active project", "{0} active projects"),
        (n, false) => count(n, "{0} project", "{0} projects"),
    };
    Some(Reply {
        say,
        rows: rows.collect(),
        sources: shown.iter().map(|p| local::Source::Project(p.id)).collect(),
        needs: Some(Builtin::Workspace),
        ..Reply::default()
    })
}

struct Entry {
    at: DateTime<Local>,
    end: Option<DateTime<Local>>,
    text: String,
    task: Option<i64>,
}

/// Planned times, due dates and reminders, in the order of the day.
fn entries(s: &App, days: &Span) -> Vec<Entry> {
    let mut found = Vec::new();
    let within = |at: i64| dates::local(at).filter(|at| days.holds(at.date_naive()));
    for block in &s.store.planned {
        let ours = filters::tasks(s).any(|task| task.id == block.task && filters::open(task));
        if let Some(at) = within(block.start).filter(|_| ours) {
            found.push(Entry { at, end: dates::local(block.end), text: block.title.clone(), task: Some(block.task) });
        }
    }
    for task in filters::tasks(s).filter(|task| filters::open(task)) {
        if let Some(at) = task.due_date.and_then(within) {
            found.push(Entry {
                at,
                end: None,
                text: t("{0} is due").replace("{0}", &task.title),
                task: Some(task.id),
            });
        }
    }
    if super::scope(s).is_none() {
        for (_, text, at) in crate::pages::notch::reminders(s).into_iter().filter(|item| item.0 > 0) {
            if let Some(at) = at.and_then(within) {
                found.push(Entry { at, end: None, text: t("Reminder: {0}").replace("{0}", &text), task: None });
            }
        }
    }
    found.sort_by_key(|entry| entry.at);
    found
}

fn calendar(s: &App, _: &str, list: &[Word], today: NaiveDate, now: Now) -> Option<Reply> {
    let about = ["kalender", "rapat", "kosong"].iter().any(|w| has(list, w));
    let bare = has(list, "ada") && has(list, "apa") || list.iter().any(|w| ["ngapain", "acaranya"].contains(&w.typed.as_str()));
    let others = ["tugas", "catatan", "file", "tenggat", "telat", "proyek", "pengingat", "sprint", "cari", "selesai", "selesaikan"];
    if !(about || bare) || others.iter().any(|w| has(list, w)) {
        return None;
    }
    let mut list = list.to_vec();
    if !change::full_title(s, &mut list).is_empty() {
        return None;
    }
    let days = dates::range(&mut list, today, Ask::Ahead);
    if !about && days.is_none() || !unread(&list, &["kalender", "rapat", "kosong", "siang", "pagi", "sore", "malam"]).is_empty() {
        return None;
    }
    let days = days.unwrap_or(Span { from: Some(today), until: today.checked_add_signed(Duration::days(7)), part: None });
    let label = days.label(today);
    let mut found = entries(s, &days);
    if has(&list, "kosong") {
        return Some(free(&found, &days, today, now));
    }
    let one = days.day().is_some();
    let meetings = has(&list, "rapat") && !has(&list, "kalender");
    if meetings {
        const MEETS: [&str; 9] = ["rapat", "meeting", "sync", "call", "standup", "diskusi", "interview", "demo", "1:1"];
        found.retain(|entry| words::name(&entry.text).iter().any(|w| MEETS.contains(&w.as_str())));
    }
    let say = match (found.len(), meetings) {
        (0, true) => t("No meetings on your calendar: {0}.").replace("{0}", &label),
        (0, false) => t("Nothing on your calendar: {0}.").replace("{0}", &label),
        (n, true) => count(n, "{0} meeting on your calendar", "{0} meetings on your calendar") + ": " + &label,
        (n, false) => count(n, "{0} item on your calendar", "{0} items on your calendar") + ": " + &label,
    };
    let line = |entry: &Entry| {
        let clock = |at: &DateTime<Local>| at.format("%H:%M").to_string();
        let time = match &entry.end {
            Some(end) => format!("{}–{}", clock(&entry.at), clock(end)),
            None if clock(&entry.at) == "12:00" && entry.task.is_some() => t("All day").to_owned(),
            None => clock(&entry.at),
        };
        let day = if one { String::new() } else { format!("{} · ", dates::day(entry.at.date_naive(), today)) };
        format!("{day}{time} · {}", entry.text)
    };
    // Every entry is a line, because a reminder has nothing to open.
    let lines: Vec<String> = found.iter().take(MOST).map(line).collect();
    let mut tasks: Vec<i64> = Vec::new();
    for id in found.iter().filter_map(|entry| entry.task) {
        if !tasks.contains(&id) {
            tasks.push(id);
        }
    }
    let rows = tasks.iter().filter_map(|id| s.store.task(*id)).map(|task| task.title.clone()).collect();
    let say = if lines.is_empty() { say } else { format!("{say}\n\n- {}", lines.join("\n- ")) };
    Some(Reply { say, tasks, rows, needs: Some(Builtin::Calendar), ..Reply::default() })
}

/// The gaps between planned times in working hours.
fn free(found: &[Entry], days: &Span, today: NaiveDate, now: Now) -> Reply {
    let hour = |h| NaiveTime::from_hms_opt(h, 0, 0).unwrap_or_default();
    let mut lines = Vec::new();
    let first = days.from.unwrap_or(today).max(today);
    let mut day = first;
    while days.holds(day) && (day - first).num_days() < 7 {
        let mut from = hour(9);
        if day == today {
            from = from.max(now.time());
        }
        let mut gaps = Vec::new();
        let busy = found.iter().filter(|entry| entry.at.date_naive() == day);
        for (start, end) in busy.filter_map(|entry| Some((entry.at.time(), entry.end?.time()))) {
            if start > from {
                gaps.push((from, start.min(hour(17))));
            }
            from = from.max(end);
        }
        gaps.push((from, hour(17)));
        let gaps: Vec<String> = gaps
            .iter()
            .filter(|(from, to)| (*to - *from).num_minutes() >= 15)
            .map(|(from, to)| format!("{}–{}", from.format("%H:%M"), to.format("%H:%M")))
            .collect();
        let gaps = if gaps.is_empty() { t("no free time").to_owned() } else { gaps.join(", ") };
        lines.push(format!("{}: {gaps}", dates::day(day, today)));
        let Some(next) = day.succ_opt() else { break };
        day = next;
    }
    Reply {
        say: format!("{}\n\n- {}", t("Free between 09:00 and 17:00, apart from the times planned in Calendar:"), lines.join("\n- ")),
        needs: Some(Builtin::Calendar),
        ..Reply::default()
    }
}

fn reminders(s: &App, _: &str, list: &[Word], today: NaiveDate, now: Now) -> Option<Reply> {
    if !has(list, "pengingat") || super::scope(s).is_some() {
        return None;
    }
    let mut list = list.to_vec();
    let days = dates::range(&mut list, today, Ask::Ahead);
    if !unread(&list, &["pengingat", "terbuka"]).is_empty() {
        return None;
    }
    let mut found: Vec<(Option<i64>, String)> = crate::pages::notch::reminders(s)
        .into_iter()
        .filter(|(_, _, at)| at.is_none_or(|at| at >= now.timestamp()))
        .filter(|(_, _, at)| {
            let day = at.and_then(crate::ui::day_of);
            days.as_ref().is_none_or(|days| day.is_some_and(|day| days.holds(day)))
        })
        .map(|(_, text, at)| (at, text))
        .collect();
    found.sort_by_key(|(at, _)| at.unwrap_or(i64::MAX));
    let lines: Vec<String> = found
        .iter()
        .map(|(at, text)| match at.and_then(dates::local) {
            Some(at) => format!("{text} · {} {}", dates::day(at.date_naive(), today), at.format("%H:%M")),
            None => text.clone(),
        })
        .collect();
    let say = match found.len() {
        0 => t("You have no upcoming reminders.").to_owned(),
        n => count(n, "{0} upcoming reminder", "{0} upcoming reminders"),
    };
    let say = if lines.is_empty() { say } else { format!("{say}\n\n- {}", lines.join("\n- ")) };
    Some(Reply { say, needs: Some(Builtin::Calendar), ..Reply::default() })
}

/// Notes and files: how many there are, the ones of a project, or a search by words.
fn items(s: &App, prompt: &str, list: &[Word], _: NaiveDate, _: Now) -> Option<Reply> {
    let (notes, files) = (has(list, "catatan"), has(list, "file"));
    // Decisions and "only the latest" are read by the older search, which knows them.
    let lower = prompt.to_lowercase();
    if !(notes || files) || ["keputusan", "decision", "decide", "terakhir", "terbaru", "latest", "#"].iter().any(|w| lower.contains(w)) {
        return None;
    }
    let mut left = list.to_vec();
    let mut filter = Filter::default();
    filters::name_projects(s, &mut left, &mut filter);
    if filter.projects.len() > 1 || has(&left, "proyek") {
        return None;
    }
    words::drop(&mut left, &["catatan", "file", "cari", "ada", "apa", "mana", "aku", "di", "punya", "semua", "cek", "berapa", "kamu", "bisa", "dan", "gimana", "many", "bantu", "buka", "sudah", "buat", "tidak", "belum", "lagi"]);
    let mut terms: Vec<String> =
        left.iter().filter(|w| !w.used && !filler(&w.typed)).map(|w| w.typed.clone()).collect();
    let project = filter.projects.first().copied().or(super::scope(s));
    // The project's name may be the subject itself: "catatan Alpha" without a match in Alpha.
    if terms.len() > 4 {
        return None;
    }
    if !terms.is_empty() {
        let known = local::known_words(&s.store, project);
        for term in &mut terms {
            if term.len() >= 5 && !known.iter().any(|word| word.contains(term.as_str())) {
                let mut near = known.iter().filter(|word| word.len() >= 5 && words::near(word, term));
                if let Some(word) = near.next() {
                    *term = word.clone();
                }
            }
        }
        // A word that stands nowhere would hide what the other words do find.
        let (found, left): (Vec<String>, Vec<String>) = terms
            .into_iter()
            .partition(|term| known.iter().any(|word| word.contains(term.as_str())));
        let (terms, left) = if found.is_empty() { (left, Vec::new()) } else { (found, left) };
        return Some(Reply {
            search: Some(local::Wanted { terms, left, notes, files, project }),
            needs: Some(Builtin::Workspace),
            ..Reply::default()
        });
    }
    let about = project.and_then(|id| s.store.project_name(Some(id)));
    let scoped = |id: Option<i64>| project.is_none() || id == project;
    let mut found: Vec<(i64, local::Source, String)> = Vec::new();
    if notes {
        found.extend(
            s.store
                .notes
                .iter()
                .filter(|n| n.deleted_at.is_none() && n.folder != crate::pages::ARCHIVE_FOLDER && scoped(n.project_id))
                .map(|n| (n.updated_at, local::Source::Note(n.id), n.title.clone())),
        );
    }
    if files {
        let available = s.store.files.iter().filter(|f| f.availability == "available" && scoped(f.project_id));
        found.extend(available.map(|f| (f.updated_at, local::Source::File(f.id), f.name.clone())));
    }
    found.sort_by_key(|(at, _, _)| std::cmp::Reverse(*at));
    let n = found.len();
    let mut say = match (notes, files) {
        (true, true) => count(n, "{0} note or file", "{0} notes and files"),
        (true, _) => count(n, "{0} note", "{0} notes"),
        _ => count(n, "{0} file", "{0} files"),
    };
    if let Some(name) = about {
        say.push_str(&format!(" · {name}"));
    }
    found.truncate(MOST);
    Some(Reply {
        say,
        sources: found.iter().map(|(_, source, _)| *source).collect(),
        rows: found.into_iter().map(|(_, _, title)| title).collect(),
        needs: Some(Builtin::Workspace),
        ..Reply::default()
    })
}

/// "Kapan deadline X", "status X", "X udah selesai belum": the state of one named task.
fn one_task(s: &App, prompt: &str, list: &[Word], today: NaiveDate, _: Now) -> Option<Reply> {
    let mut list = list.to_vec();
    let asks = ["kapan", "status", "tenggat", "belum", "gimana", "cek", "mana", "prioritas"].iter().any(|w| has(&list, w))
        || list.iter().any(|w| w.typed == "yet")
        || list.first().is_some_and(|w| ["is", "are", "was", "did", "has", "apakah"].contains(&w.typed.as_str()))
        || prompt.trim_end().ends_with('?');
    // "Which project is X in".
    let home = has(&list, "proyek") && (has(&list, "apa") || has(&list, "mana"));
    let asks = asks || home && !change::full_title(s, &mut list.clone()).is_empty();
    if !asks || has(&list, "subtugas") {
        return None;
    }
    let mut ids = change::full_title(s, &mut list);
    let mut filter = Filter::default();
    filters::name_projects(s, &mut list, &mut filter);
    if ids.is_empty() {
        ids = change::part_title(s, &mut list);
    }
    if ids.is_empty() {
        return None;
    }
    let more = ["sampai", "akhir", "dikerjakan", "rapat", "kalender", "prioritas", "mulai", "dimulai", "proyek", "besok", "review"];
    if !unread(&list, &more).is_empty() {
        return None;
    }
    let mut found: Vec<&Task> = ids.iter().filter_map(|id| s.store.task(*id)).collect();
    if !filter.projects.is_empty() {
        found.retain(|task| task.project_id.is_some_and(|id| filter.projects.contains(&id)));
    }
    let state = |task: &Task| {
        let mut said = vec![filters::status_words(&task.status).to_owned()];
        match (task.status.as_str(), task.due_date) {
            ("done", _) => {
                said = vec![match task.completed_at.and_then(crate::ui::day_of) {
                    Some(day) => t("finished {0}").replace("{0}", &dates::day(day, today)),
                    None => said.remove(0),
                }];
            }
            ("cancelled", _) => {}
            (_, Some(due)) => {
                let day = dates::when(due, today);
                let late = dates::local(due).is_some_and(|due| due.date_naive() < today);
                said.push(t(if late { "overdue since {0}" } else { "due {0}" }).replace("{0}", &day));
            }
            (_, None) => said.push(t("no due date").to_owned()),
        }
        said.push(t("{0} priority").replace("{0}", &crate::ui::priority_label(&task.priority).to_lowercase()));
        if let Some(name) = s.store.project_name(task.project_id).filter(|_| home) {
            said.insert(0, t("project {0}").replace("{0}", name));
        }
        format!("{}: {}.", task.title, said.join(", "))
    };
    let say = match found[..] {
        [] => return None,
        [task] => state(task),
        _ => t("{0} tasks have this title.").replace("{0}", &found.len().to_string()),
    };
    let mut reply = self::list(s, &found, today, say);
    if let [task] = found[..] {
        let blocks: Vec<String> = s
            .store
            .planned
            .iter()
            .filter(|block| block.task == task.id && filters::open(task))
            .filter_map(|block| Some((dates::local(block.start)?, dates::local(block.end)?)))
            .map(|(from, to)| {
                format!("{} {}–{}", dates::day(from.date_naive(), today), from.format("%H:%M"), to.format("%H:%M"))
            })
            .collect();
        if !blocks.is_empty() {
            reply.say.push_str(&format!("\n\n{}", t("Planned in Calendar: {0}.").replace("{0}", &blocks.join(", "))));
        }
    }
    Some(reply)
}

/// "Apa yang harus gue kerjain dulu", "3 tugas paling penting".
fn first(s: &App, _: &str, list: &[Word], today: NaiveDate, _: Now) -> Option<Reply> {
    let mut list = list.to_vec();
    let typed = |word: &str| list.iter().any(|w| w.typed == word);
    let start = has(&list, "mulai") && has(&list, "dari") && has(&list, "mana") || typed("start") && has(&list, "mana");
    let ahead = has(&list, "kerja") && (has(&list, "harus") || has(&list, "dulu")) && has(&list, "apa")
        && !has(&list, "belum") && !has(&list, "sedang") && !has(&list, "lagi");
    let mine = has(&list, "prioritas") && !["ubah", "jadi", "naikkan", "turunkan"].iter().any(|w| has(&list, w))
        && !["urgent", "tinggi", "sedang", "rendah"].iter().any(|w| has(&list, w));
    let most = take(&mut list, &["paling penting", "paling urgent", "paling tinggi", "paling prioritas"])
        || typed_important(&mut list);
    if !(start || ahead || mine || most) || has(&list, "catatan") || has(&list, "file") {
        return None;
    }
    let number = list.iter().position(|w| dates::number(w).is_some_and(|n| (1..=20).contains(&n)));
    let number = number.filter(|at| !["hari", "minggu", "pekan", "bulan"].contains(&list.get(at + 1).map_or("", |w| w.is)));
    let limit = number.map_or(3, |at| {
        list[at].used = true;
        dates::number(&Word { used: false, ..list[at].clone() }).unwrap_or(3) as usize
    });
    let mut filter = Filter::default();
    filters::name_projects(s, &mut list, &mut filter);
    filter.statuses = filters::OPEN;
    let days = dates::range(&mut list, today, Ask::Ahead);
    // What to start with today includes what is already late.
    let until = days.as_ref().and_then(|days| days.until);
    let other = unread(&list, &["mulai", "prioritas", "proyek", "penting", "pagi", "siang"]);
    if !other.is_empty() {
        return None;
    }
    let mut found: Vec<&Task> = filters::tasks(s).filter(|task| filter.fits(task, today)).collect();
    sort(&mut found);
    let all = found.len();
    if let Some(until) = until.filter(|_| days.as_ref().and_then(Span::day) != Some(today)) {
        found.retain(|task| task.due_date.and_then(crate::ui::day_of).is_some_and(|day| day < until));
    }
    found.truncate(limit);
    if found.is_empty() {
        return Some(Reply {
            say: t("You have no open tasks.").to_owned(),
            needs: Some(Builtin::Reports),
            ..Reply::default()
        });
    }
    let say = t("Start with “{0}”.").replace("{0}", &found[0].title);
    let why = t("The first {0} of {1} open tasks, by due date and then priority:")
        .replace("{0}", &found.len().to_string())
        .replace("{1}", &all.to_string());
    Some(self::list(s, &found, today, format!("{say}\n\n{why}")))
}

fn typed_important(list: &mut [Word]) -> bool {
    let near = ["dekat", "deket", "mepet", "cepat", "cepet"];
    if let Some(at) = (1..list.len()).find(|at| list[at - 1].is == "paling" && near.contains(&list[*at].typed.as_str())) {
        list[at - 1..=at].iter_mut().for_each(|word| word.used = true);
        return true;
    }
    let Some(word) = list.iter_mut().find(|w| !w.used && ["terpenting", "teratas", "terdekat", "nearest", "closest", "soonest"].contains(&w.typed.as_str())) else {
        return false;
    };
    word.used = true;
    true
}

/// Words around the limits of a list.
const LIMITS: &[&str] = &[
    "proyek", "subtugas", "sprint", "mulai", "prioritas", "terbuka", "sebelum", "sampai", "setelah", "selesaikan",
    "batalkan", "sisa", "mana", "kecuali", "bukan", "kalender", "berjalan", "dimulai", "buat", "urgent", "penting",
    "tadi",
];

fn tasks(s: &App, prompt: &str, list: &[Word], today: NaiveDate, _: Now) -> Option<Reply> {
    let mut left = list.to_vec();
    let said = |w: &str| has(list, w);
    // The parent of "subtask desain landing page".
    let mut parent = None;
    if said("subtugas") {
        parent = change::full_title(s, &mut left).first().copied();
    }
    let mut filter = Filter::read(s, &mut left, today);
    filter.parent = parent;
    // A "not" that was read as nothing would turn the answer around.
    let last = left.len().saturating_sub(1);
    if left.iter().enumerate().any(|(at, w)| !w.used && at < last && ["bukan", "kecuali"].contains(&w.is)) {
        return None;
    }
    let grouped = take(&mut left, &["per proyek", "setiap proyek", "tiap proyek"]);
    let show = ["yang", "yg", "show", "list", "daftar"];
    let asked = ["apa", "berapa", "mana", "many"].iter().any(|w| said(w))
        || list.iter().any(|w| show.contains(&w.typed.as_str()) || words::shows(&w.typed));
    // "Yang urgent di Alpha" is about tasks without the word, when nothing else is said.
    let limits = [!filter.priorities.is_empty(), said("prioritas"), filter.told, !filter.projects.is_empty(), filter.days.is_some(), asked];
    let core = !filter.priorities.is_empty() || filter.told;
    let implied = core && limits.iter().filter(|v| **v).count() > 1;
    let subject = ["tugas", "subtugas", "tenggat"].iter().any(|w| said(w)) || filter.late || filter.undated;
    let mine = said("aku") || said("apa") || said("berapa");
    let result = filter.statuses == ["done"] && filter.days.is_some() && mine;
    let planned = said("harus") && filter.days.is_some();
    let sprint = filter.sprint.is_some() && (mine || said("sisa"));
    if !(subject || implied || result || planned || sprint) {
        return None;
    }
    let odd = |w: &&Word| w.is.is_empty() && !filters::titled(s, &w.typed);
    if !has(&left, "proyek") {
        filters::part_of_project(s, &mut left, &mut filter);
    }
    let terms = unread(&left, LIMITS);
    let unknown = left.iter().filter(|w| w.open()).filter(odd).count();
    // Too much is unclear, so this may be about something else.
    if terms.len() > 3 || unknown > 2 || !subject && unknown > 0 {
        return None;
    }
    if filter.unclear || has(&left, "proyek") {
        if !filter.unclear && !terms.is_empty() && !grouped {
            let say = t("I found no project called “{0}”. Which project should I use?").replace("{0}", &terms.join(" "));
            return Some(pick_project(s, prompt, say, &terms));
        }
        if super::scope(s).is_none() && filter.projects.is_empty() && !grouped {
            return Some(pick_project(s, prompt, t("Which project should I use?").to_owned(), &[]));
        }
    }
    // Only a word that stands in a title can limit the list. The answer names the others.
    let (terms, strange): (Vec<String>, Vec<String>) = terms.into_iter().partition(|term| filters::titled(s, term));
    filter.terms = terms;
    Some(found(s, filter, &strange, grouped, today))
}

/// The list for these limits. `strange` holds the words that could not limit it.
fn found(s: &App, mut filter: Filter, strange: &[String], grouped: bool, today: NaiveDate) -> Reply {
    let pick = |filter: &Filter| -> Vec<&Task> { filters::tasks(s).filter(|task| filter.fits(task, today)).collect() };
    let mut found = pick(&filter);
    let mut notes: Vec<String> = Vec::new();
    if !strange.is_empty() {
        notes.push(t("No task title has “{0}”, so this answer leaves it out.").replace("{0}", &strange.join(" ")));
    }
    if found.is_empty() && !filter.terms.is_empty() {
        let terms = std::mem::take(&mut filter.terms);
        found = pick(&filter);
        if found.is_empty() {
            filter.terms = terms;
        } else {
            notes.push(t("None of the matching titles has “{0}”. These are the results without it.").replace("{0}", &terms.join(" ")));
        }
    }
    sort(&mut found);
    let both = filter.also(today);
    let kind = match filter.statuses {
        ["done"] => count(found.len(), "{0} finished task", "{0} finished tasks"),
        ["in_progress"] => count(found.len(), "{0} task in progress", "{0} tasks in progress"),
        ["review"] => count(found.len(), "{0} task in review", "{0} tasks in review"),
        ["backlog"] => count(found.len(), "{0} task in the backlog", "{0} tasks in the backlog"),
        ["cancelled"] => count(found.len(), "{0} cancelled task", "{0} cancelled tasks"),
        ["backlog", "todo"] => count(found.len(), "{0} task not started", "{0} tasks not started"),
        _ if filter.late && !both => count(found.len(), "{0} overdue task", "{0} overdue tasks"),
        _ => count(found.len(), "{0} open task", "{0} open tasks"),
    };
    let limits = filter.limits(s, today);
    let mut say = if found.is_empty() {
        t("No tasks match: {0}.").replace("{0}", &{
            let kind = match filter.statuses {
                [status] => filters::status_words(status),
                ["backlog", "todo"] => t("not started"),
                _ if filter.late && !both => t("overdue"),
                _ => t("not finished"),
            };
            [vec![kind.to_owned()], limits.clone()].concat().join(", ")
        })
    } else if limits.is_empty() {
        kind
    } else {
        format!("{kind}: {}", limits.join(", "))
    };
    let late = late(&found, today);
    if late > 0 && (!filter.late || both) {
        say.push_str(&format!(" ({})", t("{0} overdue").replace("{0}", &late.to_string())));
    }
    for note in &notes {
        say.push_str(&format!("\n\n{note}"));
    }
    if grouped {
        let mut lines: Vec<String> = filters::projects(s)
            .iter()
            .map(|p| (p.name.clone(), found.iter().filter(|v| v.project_id == Some(p.id)).count()))
            .map(|(name, n)| format!("{name}: {n}"))
            .collect();
        let loose = found.iter().filter(|v| v.project_id.is_none()).count();
        if loose > 0 {
            lines.push(format!("{}: {loose}", t("No project")));
        }
        return Reply {
            say: format!("{say}\n\n- {}", lines.join("\n- ")),
            needs: Some(Builtin::Reports),
            unsure: !notes.is_empty(),
            ..Reply::default()
        };
    }
    let mut reply = self::list(s, &found, today, say);
    reply.unsure = !notes.is_empty();
    if found.is_empty() && !filter.plain() {
        let all = t("Show my open tasks");
        reply.options = vec![(all.to_owned(), all.to_owned())];
    }
    reply
}

/// Asks for the project and repeats the request with its name.
fn pick_project(s: &App, prompt: &str, say: String, wrong: &[String]) -> Reply {
    let lower = prompt.to_lowercase();
    let word = ["proyek", "projek", "project"].iter().find_map(|w| lower.find(w).map(|at| (at, w.len())));
    let sent = |name: &str| match word.filter(|_| lower.len() == prompt.len()) {
        Some((at, len)) => {
            let end = prompt[at + len..].trim_start();
            let kept = end.split_whitespace().filter(|word| {
                let word = word.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
                word != "ini" && !wrong.contains(&word)
            });
            let end: String = kept.map(|word| format!(" {word}")).collect();
            format!("{}{} {name}{end}", &prompt[..at], &prompt[at..at + len])
        }
        None => format!("{prompt} {name}"),
    };
    Reply {
        say,
        options: filters::projects(s).iter().map(|p| (p.name.clone(), sent(&p.name))).collect(),
        wants: Some(sent("{}")),
        ..Reply::default()
    }
}


pub(super) fn about(s: &App, question: &str, today: NaiveDate) -> Option<Vec<i64>> {
    let mut list = words::split(question, &super::known(s));
    let subject = ["tugas", "tenggat", "telat", "proyek", "prioritas"].iter().any(|word| has(&list, word))
        || has(&list, "aku") && has(&list, "kerja");
    let mut filter = Filter::read(s, &mut list, today);
    filters::part_of_project(s, &mut list, &mut filter);
    if !subject && filter.projects.is_empty() {
        return None;
    }
    // The other words are left to the search by words, because they may be about anything.
    filter.terms.clear();
    let mut found: Vec<&Task> = filters::tasks(s).filter(|task| filter.fits(task, today)).collect();
    sort(&mut found);
    Some(found.into_iter().map(|task| task.id).collect())
}
