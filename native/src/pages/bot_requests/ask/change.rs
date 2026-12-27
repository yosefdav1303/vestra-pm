//! Reads a request that creates a task or note, or changes one task. Nothing is written here:
//! the answer is a card that waits for approval.

use super::filters::{self, Filter};
use super::words::{self, Word, filler, has, says, take};
use super::{Reply, dates};
use crate::App;
use crate::bots::Job;
use crate::i18n::t;
use crate::pages::assistant_act::{Kind, Set};
use chrono::{DateTime, Duration, Local, NaiveDate, NaiveTime, Timelike};
use vestra_core::Task;

const NOON: NaiveTime = NaiveTime::from_hms_opt(12, 0, 0).unwrap();
const NINE: NaiveTime = NaiveTime::from_hms_opt(9, 0, 0).unwrap();
/// Most buttons under one question.
const CHOICES: usize = 6;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Remind {
    No,
    /// Core words ("ingetin", "ingatkan", "remind"): ask when if no time was given.
    Core,
    /// Extra triggers ("buat pengingat", "jangan lupa", "don't forget"): require a parsed time/date.
    Timed,
}

pub(super) fn read(s: &App, prompt: &str, now: DateTime<Local>) -> Option<Reply> {
    if prompt.len() > 600 || prompt.starts_with('/') {
        return None;
    }
    let list = words::split(prompt, &super::known(s));
    if let Some(turned) = time_last(prompt, &list, now.date_naive()) {
        return read(s, &turned, now);
    }
    let mut first = list.iter().position(|w| !opening(w))?;
    // "Jangan lupa beli susu" and "don't forget to call mom" are reminders.
    let forget = |at: usize| list.get(at).is_some_and(|w| ["lupa", "forget"].contains(&w.typed.as_str()));
    let mut remember = false;
    if ["bukan", "tidak"].contains(&list[first].is) && forget(first + 1) {
        remember = true;
        first += 2;
    }
    let verb = list.get(first)?;
    let next = (first + 1..list.len()).find(|at| {
        !(filler(&list[*at].typed) || ["baru", "new", "satu", "sebuah"].contains(&list[*at].typed.as_str()))
    });
    let noun = next.map_or("", |at| list[at].is);
    let puts = verb.is == "buat" || verb.is == "pindah" && ["masukin", "masukkan", "put"].contains(&verb.typed.as_str());
    if puts
        && !["tugas", "catatan", "pengingat"].contains(&noun)
        && let Some(at) = to_tasks(&list, first + 1)
    {
        let mut list = list;
        list[at].iter_mut().for_each(|word| word.used = true);
        return create(s, prompt, list, first + 1, now, Remind::No);
    }
    match verb.is {
        "buat" if noun == "tugas" => return create(s, prompt, list, next? + 1, now, Remind::No),
        "buat" if noun == "catatan" => return note(s, prompt, list, next? + 1),
        "buat" if noun == "pengingat" => return create(s, prompt, list, next? + 1, now, Remind::Timed),
        "buat" if !remember => return None,
        "catat" => return note(s, prompt, list, first + 1),
        "ingatkan" => return remind(s, prompt, list, first + 1, now, true),
        _ if remember => return remind(s, prompt, list, first, now, false),
        "tugas" if next.is_some_and(|at| at > first + 1) && list[first + 1].typed == "baru" => {
            return create(s, prompt, list, first + 2, now, Remind::No);
        }
        _ => {}
    }
    if verb.typed == "new" && noun == "tugas" {
        return create(s, prompt, list, next? + 1, now, Remind::No);
    }
    if Job::repeats(prompt) {
        return None;
    }
    edit(s, prompt, list, first, now)
}

/// Where "to my task list" or "ke daftar tugas" stands, without a project behind it.
fn to_tasks(list: &[Word], from: usize) -> Option<std::ops::Range<usize>> {
    (from..list.len()).filter(|at| ["ke", "di"].contains(&list[*at].is)).find_map(|at| {
        let noun = (at + 1..list.len()).find(|i| !(list[*i].is == "aku" || filler(&list[*i].typed)))?;
        let end = noun + 1 + usize::from(list.get(noun + 1).is_some_and(|w| w.typed == "list"));
        (list[noun].is == "tugas").then_some(at..end)
    })
}

/// "Besok pagi jam 8 ingetin gue ..." with the time behind the request.
fn time_last(prompt: &str, list: &[Word], today: NaiveDate) -> Option<String> {
    let verb = list.iter().position(|w| {
        w.is == "ingatkan" || w.is == "buat" && ["buat", "untuk"].iter().all(|word| w.typed != *word)
    })?;
    let mut lead = list[..verb].to_vec();
    let clock = dates::clock(&mut lead).is_some();
    let day = dates::target(&mut lead, today).is_some();
    if !(clock || day) || lead.iter().any(|w| !w.used && !opening(w) && w.is != "nanti") {
        return None;
    }
    let time = lead.iter().filter(|w| w.used).map(|w| &prompt[w.at.clone()]);
    Some([&prompt[list[verb].at.start..]].into_iter().chain(time).collect::<Vec<_>>().join(" "))
}

/// Words before the request itself: "tolong", "bisa kamu", "gue mau", "please".
fn opening(word: &Word) -> bool {
    filler(&word.typed) || ["aku", "kamu", "bisa", "halo", "bantu"].contains(&word.is) && word.typed != "help"
}

fn remind(s: &App, prompt: &str, list: Vec<Word>, from: usize, now: DateTime<Local>, core: bool) -> Option<Reply> {
    let from = (from..list.len()).find(|at| {
        !(list[*at].is == "aku" || filler(&list[*at].typed) || ["untuk", "to", "for"].contains(&list[*at].typed.as_str()))
    })?;
    // "Ingatkan kalau tenggat mundur" watches a date, which is not a new task.
    let condition = ["kalau", "kalo", "jika", "if", "when", "bila"].contains(&list[from].typed.as_str());
    if condition || Job::repeats(prompt) || super::later(s, prompt) {
        return None;
    }
    if list[from].is == "ingatkan" {
        return remind(s, prompt, list, from + 1, now, true);
    }
    create(s, prompt, list, from, now, if core { Remind::Core } else { Remind::Timed })
}

/// The words from `from` on that were not read as something else, as the user typed them.
fn rest(prompt: &str, list: &[Word], from: usize) -> String {
    const LEAD: [&str; 25] = [
        "dong", "ya", "yah", "deh", "sih", "nih", "please", "pls", "tolong", "aja", "coba",
        "untuk", "to", "for", "bernama", "called", "named", "judul", "judulnya", "dengan", "that", "agar",
        "supaya", "baru", "new",
    ];
    const TAIL: [&str; 21] = [
        "dong", "ya", "yah", "deh", "sih", "nih", "please", "pls", "tolong", "untuk", "pada", "di", "ke",
        "dan", "buat", "to", "for", "on", "at", "by", "in",
    ];
    // A quoted title is taken as it is.
    let quote = |c: char| "\"“”".contains(c);
    if let Some((open, mark)) = prompt.char_indices().find(|(_, c)| quote(*c))
        && let from_mark = open + mark.len_utf8()
        && let Some(close) = prompt[from_mark..].find(quote).map(|at| from_mark + at)
        && list.get(from).is_some_and(|w| w.at.start <= close)
    {
        let title = prompt[open..close].trim_start_matches(quote).trim();
        if !title.is_empty() {
            return title.to_owned();
        }
    }
    let mut kept: Vec<&Word> = list[from.min(list.len())..].iter().filter(|w| !w.used).collect();
    while kept.len() > 1 && LEAD.contains(&kept[0].typed.as_str()) {
        kept.remove(0);
    }
    while kept.len() > 1 && TAIL.contains(&kept[kept.len() - 1].typed.as_str()) {
        kept.pop();
    }
    // Two words of one chunk, such as "gapunya", give it once.
    kept.dedup_by(|b, a| a.at.end == b.at.start);
    let chunk = |word: &Word| {
        let start = prompt[..word.at.start].rfind(char::is_whitespace).map_or(0, |at| at + 1);
        let end = prompt[word.at.end..].find(char::is_whitespace).map_or(prompt.len(), |at| word.at.end + at);
        &prompt[start..end]
    };
    let text = kept.into_iter().map(chunk).collect::<Vec<_>>().join(" ");
    text.trim_matches(|c: char| c.is_whitespace() || ":;,.-!".contains(c)).to_owned()
}

/// "Setiap bulan" and "every day", for a task that comes back.
fn repeat(list: &mut [Word]) -> &'static str {
    for at in 0..list.len() {
        if list[at].used || !(list[at].is == "setiap" || list[at].typed == "every") {
            continue;
        }
        let (len, repeat) = if says(list, at + 1, "hari kerja") || list.get(at + 1).is_some_and(|w| w.typed == "weekday") {
            (2 + usize::from(says(list, at + 1, "hari")), "weekdays")
        } else {
            match list.get(at + 1).map_or("", |w| w.is) {
                "hari" => (2, "daily"),
                "minggu" | "pekan" => (2, "weekly"),
                "bulan" => (2, "monthly"),
                "senin" | "selasa" | "rabu" | "kamis" | "jumat" | "sabtu" | "sunday" => (1, "weekly"),
                _ => continue,
            }
        };
        list[at..at + len].iter_mut().for_each(|word| word.used = true);
        return repeat;
    }
    ""
}

/// Cuts "ke proyek Alpha" or "di Rumah" out of a new title. A name without such a lead stays.
fn home(s: &App, list: &mut [Word]) -> Option<i64> {
    let mut names: Vec<_> = filters::projects(s).iter().map(|p| (p.id, words::name(&p.name))).collect();
    names.sort_by_key(|(_, name)| std::cmp::Reverse(name.len()));
    names.into_iter().find_map(|(id, name)| {
        let at = words::place(list, &name)?;
        let named = at.start > 0 && says(list, at.start - 1, "proyek");
        let start = at.start - usize::from(named);
        let led = start > 0 && ["ke", "di", "buat"].iter().any(|word| says(list, start - 1, word));
        if !(named || led && !words::common(&name)) {
            return None;
        }
        list[start - usize::from(led)..at.end].iter_mut().for_each(|word| word.used = true);
        Some(id)
    })
}

/// "Prioritas tinggi" anywhere, or "urgent" as the last word of a new title.
fn level(list: &mut [Word]) -> Option<&'static str> {
    const LEVELS: [(&str, &str); 5] =
        [("urgent", "urgent"), ("tinggi", "high"), ("penting", "high"), ("sedang", "medium"), ("rendah", "low")];
    for (word, level) in LEVELS {
        if take(list, &[&format!("prioritas {word}"), &format!("{word} prioritas")]) {
            return Some(level);
        }
    }
    let last = list.iter_mut().filter(|w| !w.used && !filler(&w.typed)).next_back()?;
    (last.is == "urgent").then(|| last.used = true).map(|()| "urgent")
}

fn create(
    s: &App,
    prompt: &str,
    mut list: Vec<Word>,
    from: usize,
    now: DateTime<Local>,
    mode: Remind,
) -> Option<Reply> {
    let remind = mode != Remind::No;
    let from = from.min(list.len());
    let part = &mut list[from..];
    let project = home(s, part);
    let repeat = repeat(part);
    let soon = dates::soon(part, now);
    // "Bikinin task urgent: telepon PLN" names the level before the title.
    let first = part.iter_mut().find(|w| !w.used && !filler(&w.typed));
    let early = first.filter(|w| ["urgent", "penting"].contains(&w.is) && prompt[w.at.end..].trim_start().starts_with(':')).map(|w| {
        w.used = true;
        if w.is == "urgent" { "urgent" } else { "high" }
    });
    let clock = dates::clock(part);
    let day = dates::target(part, now.date_naive()).map(|(_, span)| span);
    let priority = early.or_else(|| level(part)).unwrap_or("medium");
    let due = soon.or_else(|| dates::moment(day.as_ref(), clock, if remind { NINE } else { NOON }, now));
    let title = rest(prompt, &list, from);
    if title.is_empty() {
        let say = if remind { t("What should I remind you about?") } else { t("What should the task be called?") };
        return Some(Reply { say: say.to_owned(), wants: Some(format!("{prompt} {{}}")), ..Reply::default() });
    }
    if mode == Remind::Timed && due.is_none() {
        return None;
    }
    if remind && due.is_none() {
        let days = [t("Today"), t("Tomorrow"), t("Next Monday")];
        return Some(Reply {
            say: t("When should I remind you about “{0}”?").replace("{0}", &title),
            options: days.iter().map(|day| ((*day).to_owned(), format!("{prompt} {}", day.to_lowercase()))).collect(),
            wants: Some(format!("{prompt} {{}}")),
            ..Reply::default()
        });
    }
    if remind {
        let at = due?;
        if at <= now.timestamp() {
            return Some(Reply {
                say: t("That time has already passed.").to_owned(),
                ..Reply::default()
            });
        }
        let when = dates::when(at, now.date_naive());
        let say = t("Reminder set: “{0}” ({1}).")
            .replace("{0}", &title)
            .replace("{1}", &when);
        return Some(Reply {
            say,
            reminder: Some((title, at, project)),
            ..Reply::default()
        });
    }
    let kind = Kind::Create {
        priority: priority.to_owned(),
        due,
        repeat: repeat.to_owned(),
        project,
        remind: false,
    };
    let say = t("I can create this task. Nothing is saved until you accept.");
    Some(Reply::act(say, &title, kind))
}

fn note(s: &App, prompt: &str, mut list: Vec<Word>, from: usize) -> Option<Reply> {
    let from = from.min(list.len());
    let project = home(s, &mut list[from..]);
    // The first line is the title, the rest is the note.
    let line = list.get(from).map_or(prompt.len(), |word| word.at.start);
    let end = prompt[line..].find('\n').map_or(prompt.len(), |at| line + at);
    let body = prompt[end..].trim().to_owned();
    list.retain(|word| word.at.start < end);
    let title = rest(&prompt[..end], &list, from);
    if title.is_empty() {
        return Some(Reply {
            say: t("What should the note say?").to_owned(),
            wants: Some(format!("{prompt} {{}}")),
            ..Reply::default()
        });
    }
    let say = t("I can create this note. Nothing is saved until you accept.");
    Some(Reply::act(say, &title, Kind::Note { project, body }))
}

enum Target {
    One(i64),
    Many(Vec<i64>),
    /// Nothing fits these words.
    Missing(String),
    Unsaid,
}

/// Words that describe the change, not the task.
const AROUND: &[&str] = &[
    "tugas", "subtugas", "aku", "ke", "jadi", "sebagai", "di", "status", "prioritas", "tenggat", "tanggal", "hari",
    "sudah", "dari", "ini", "jatuh", "tempo", "batas", "waktu", "tandai", "pindah", "ubah", "lagi", "dikerjakan",
    "kerja", "jam", "kalender", "bisa", "kamu", "semua", "proyek", "dan",
];

fn title_words(list: &[Word]) -> Vec<&Word> {
    list.iter().filter(|w| !w.used && !filler(&w.typed) && !AROUND.contains(&w.is)).collect()
}

/// The titles that hold every word, allowing one typing mistake in a longer word.
fn holding<'a>(tasks: impl Iterator<Item = &'a Task>, terms: &[&str]) -> Vec<i64> {
    tasks
        .filter(|task| {
            let title = words::name(&task.title);
            terms.iter().all(|term| {
                title.iter().any(|word| words::matches(word, term))
            })
        })
        .map(|task| task.id)
        .collect()
}

/// Marks the task that is named in full: `#12` or its whole title.
fn named(s: &App, list: &mut [Word], fits: &dyn Fn(&Task) -> bool) -> Vec<i64> {
    if let Some(word) = list.iter_mut().find(|w| w.typed.starts_with('#'))
        && let Ok(id) = word.typed[1..].parse::<i64>()
        && filters::tasks(s).any(|task| task.id == id)
    {
        word.used = true;
        return vec![id];
    }
    let mut best: (usize, Vec<i64>, std::ops::Range<usize>) = (0, Vec::new(), 0..0);
    for task in filters::tasks(s).filter(|task| fits(task)) {
        let name = words::name(&task.title);
        let Some(at) = words::place(list, &name) else {
            continue;
        };
        let exact = list[at.clone()].iter().map(|w| w.typed.as_str()).eq(name.iter().map(String::as_str));
        let weight = name.len() * 2 + usize::from(exact);
        if weight > best.0 {
            best = (weight, vec![task.id], at);
        } else if weight == best.0 {
            best.1.push(task.id);
        }
    }
    list[best.2].iter_mut().for_each(|word| word.used = true);
    best.1
}

/// The full title said on its own, also used by questions about one task.
pub(super) fn full_title(s: &App, list: &mut [Word]) -> Vec<i64> {
    let sure = |task: &Task| {
        let name = words::name(&task.title);
        name.len() > 1 && !words::common(&name)
    };
    let open = named(s, list, &|task| filters::open(task) && sure(task));
    if open.is_empty() { named(s, list, &sure) } else { open }
}

/// A few words of a title, when every open word of the message stands in one. Up to six tasks.
pub(super) fn part_title(s: &App, list: &mut [Word]) -> Vec<i64> {
    let terms: Vec<String> =
        list.iter().filter(|w| w.open() && w.is.is_empty()).map(|w| w.typed.clone()).collect();
    let words: Vec<&str> = terms.iter().map(String::as_str).collect();
    if words.is_empty() || words.iter().all(|word| word.len() < 4) {
        return Vec::new();
    }
    let mut found = holding(filters::tasks(s).filter(|task| filters::open(task)), &words);
    if found.is_empty() {
        found = holding(filters::tasks(s), &words);
    }
    if found.len() > CHOICES {
        return Vec::new();
    }
    if !found.is_empty() {
        list.iter_mut().filter(|w| w.is.is_empty()).for_each(|w| w.used = true);
    }
    found
}

const VERBS: &[&str] = &[
    "tandai", "selesaikan", "batalkan", "hapus", "buka", "mulai", "pindah", "undur", "majukan", "ubah", "naikkan",
    "turunkan", "jadi",
];

/// "Dokumentasi API turunin prioritasnya jadi rendah": the task stands before the verb. Gives
/// the same request with the verb first.
fn verb_first(s: &App, prompt: &str, list: &[Word], first: usize) -> Option<String> {
    let mut left = list.to_vec();
    let whole = !full_title(s, &mut left).is_empty();
    let from = if whole { left.iter().position(|w| w.used)? } else { first };
    let named = left.iter().rposition(|w| w.used).unwrap_or(0);
    // "Riset kompetitor ga jadi, batalin aja" says it twice.
    take(&mut left, &["tidak jadi"]);
    let at = (from + 1..list.len()).find(|at| !left[*at].used && VERBS.contains(&list[*at].is) && list[*at].is != "buka")?;
    // Something else may stand between: "rapat vendor deadlinenya geser ke Jumat".
    let end = if whole { Some(named) } else { (from..at).rev().find(|at| {
        !left[*at].used && !filler(&list[*at].typed) && !["sudah", "prioritas", "tenggat", "tanggal", "jatuh", "tempo", "status"].contains(&list[*at].is)
    }) }?;
    if ["apa", "kapan", "berapa", "gimana", "mana", "belum", "tidak", "bisa", "harus"].iter().any(|word| has(&left, word))
        || prompt.trim_end().ends_with('?')
    {
        return None;
    }
    if !whole {
        let terms: Vec<&str> = title_words(&list[from..=end]).iter().map(|w| w.typed.as_str()).collect();
        if terms.is_empty() || holding(filters::tasks(s).filter(|task| filters::open(task)), &terms).is_empty() {
            return None;
        }
    }
    let name = &prompt[list[from].at.start..list[end].at.end];
    let between = left[end + 1..at].iter().filter(|w| !w.used && w.is != "buat").map(|w| &prompt[w.at.clone()]);
    let between = between.collect::<Vec<_>>().join(" ");
    let (verb, tail) = (&list[at].at, &prompt[list[at].at.end..]);
    Some(format!("{} {name} {between}{tail}", &prompt[verb.clone()]))
}

fn edit(s: &App, prompt: &str, mut list: Vec<Word>, first: usize, now: DateTime<Local>) -> Option<Reply> {
    let mut verb = list[first].is;
    if ["finish", "complete"].contains(&list[first].typed.as_str()) {
        verb = "selesaikan";
    }
    let today = now.date_naive();
    if !VERBS.contains(&verb) {
        let done = finished(s, prompt, list.clone(), today);
        if done.is_some() {
            return done;
        }
        let turned = verb_first(s, prompt, &list, first)?;
        let list = words::split(&turned, &super::known(s));
        return edit(s, &turned, list, 0, now).filter(|reply| reply.act.is_some() || !reply.tasks.is_empty());
    }
    let said = has(&list, "tugas") || has(&list, "subtugas");
    list[..=first].iter_mut().for_each(|word| word.used = true);
    // "Buka lagi tugas X" brings back a finished one. "Buka X" only opens it.
    let reopen = verb == "buka" && (take(&mut list, &["lagi", "kembali"]) || list[first].typed == "reopen");
    if verb == "buka" && !reopen {
        return None;
    }
    let all = has(&list, "semua");
    let fits = |task: &Task| if reopen { !filters::open(task) } else { filters::open(task) };
    let start = first + 1;
    let tail = &mut list[start..];
    let mut ids = named(s, tail, &fits);
    if ids.is_empty() {
        ids = named(s, tail, &|_| true);
    }
    // "Mulai dari mana" and "hapus yang mana" are questions.
    if ["mana", "kapan", "berapa", "gimana"].iter().any(|word| has(tail, word)) {
        return None;
    }
    let mut scope = Filter::default();
    filters::name_projects(s, tail, &mut scope);
    // "Ke Review" after a move is a project only when it is not a column of the board.
    let level = filters::priority(tail).first().copied();
    let shift = matches!(verb, "undur" | "majukan").then(|| shifted(tail)).flatten();
    let clock = dates::clock(tail);
    let day = dates::target(tail, today).map(|(_, span)| span);
    // "Hapus semua tugas selesai" speaks of a status, not of a title with that word in it.
    if verb == "hapus" && ids.is_empty() && (all || has(tail, "sudah")) {
        let mut spare = tail.to_vec();
        if let Some(wanted) = filters::statuses(&mut spare).filter(|_| title_words(&spare).is_empty()) {
            let within = |task: &Task| scope.projects.is_empty() || task.project_id.is_some_and(|id| scope.projects.contains(&id));
            let ids: Vec<i64> = filters::tasks(s)
                .filter(|task| wanted.contains(&task.status.as_str()) && within(task))
                .map(|task| task.id)
                .collect();
            if ids.is_empty() {
                return Some(Reply { say: t("No matching tasks.").into(), ..Reply::default() });
            }
            return Some(which(s, prompt, &list, start, &ids, all, today));
        }
    }
    let status = status(verb, reopen, tail);
    let terms: Vec<String> = title_words(tail).iter().map(|w| w.typed.clone()).collect();
    // "Tandai semua tugas telat sebagai selesai" describes the tasks instead of naming one.
    if all && ids.is_empty() && !terms.is_empty() {
        let mut spare = tail.to_vec();
        let filter = Filter::read(s, &mut spare, today);
        if (filter.late || filter.undated || filter.loose) && title_words(&spare).is_empty() {
            let ids: Vec<i64> = filters::tasks(s).filter(|task| filter.fits(task, today)).map(|task| task.id).collect();
            return Some(match ids[..] {
                [] => Reply { say: t("No matching tasks.").into(), ..Reply::default() },
                _ => which(s, prompt, &list, start, &ids, all, today),
            });
        }
    }
    let open: Vec<&str> = terms.iter().map(String::as_str).collect();
    let moving = day.is_some() || clock.is_some() || shift.is_some();
    let to_project = !moving && status.is_none() && level.is_none() && matches!(verb, "pindah" | "ubah");
    let inside = |task: &Task| {
        to_project || scope.projects.is_empty() || task.project_id.is_some_and(|id| scope.projects.contains(&id))
    };
    let target = if !ids.is_empty() && (terms.is_empty() || ids.len() == 1 && list_quoted(prompt)) {
        let narrowed: Vec<i64> =
            ids.iter().copied().filter(|id| s.store.task(*id).is_some_and(inside)).collect();
        let ids = if narrowed.is_empty() { ids } else { narrowed };
        if let [id] = ids[..] { Target::One(id) } else { Target::Many(ids) }
    } else if terms.is_empty() {
        if all || said && !scope.projects.is_empty() {
            let ids = filters::tasks(s).filter(|task| fits(task) && inside(task)).map(|task| task.id).collect();
            Target::Many(ids)
        } else {
            Target::Unsaid
        }
    } else {
        // Words beside a full title may belong to a longer one: "Rapat" and "Rapat vendor bulanan".
        let whole: Vec<String> = match ids.first().and_then(|id| s.store.task(*id)) {
            Some(task) => words::name(&task.title).iter().cloned().chain(terms.clone()).collect(),
            None => terms.clone(),
        };
        let whole: Vec<&str> = whole.iter().map(String::as_str).collect();
        let mut found = holding(filters::tasks(s).filter(|task| fits(task) && inside(task)), &whole);
        if found.is_empty() {
            found = holding(filters::tasks(s).filter(|task| inside(task)), &whole);
        }
        match found[..] {
            [] => Target::Missing(whole.join(" ")),
            [id] => Target::One(id),
            _ => Target::Many(found),
        }
    };
    let clear = moving || status.is_some() || level.is_some() || to_project && !scope.projects.is_empty();
    match target {
        Target::Unsaid if said && terms.is_empty() => Some(which_change(s, prompt, clear, today)),
        Target::Unsaid => None,
        Target::Missing(name) => {
            // Without a task in sight, "ubah kalimat ini" is not about the workspace.
            let ours = said || clear && matches!(verb, "tandai" | "pindah" | "undur" | "majukan" | "selesaikan");
            (ours && !super::adjusting(s)).then(|| missing(s, prompt, &name, &open, today))
        }
        Target::Many(ids) => Some(which(s, prompt, &list, start, &ids, all, today)),
        Target::One(id) => {
            let task = s.store.task(id)?;
            Some(match () {
                _ if verb == "hapus" => Reply::act(
                    t("I can move this task to Trash. Nothing changes until you accept."),
                    &task.title,
                    Kind::Edit { task: id, set: Set::Trash },
                ),
                _ if level.is_some() || matches!(verb, "naikkan" | "turunkan") => {
                    let level = level.unwrap_or_else(|| stepped(&task.priority, verb == "naikkan"));
                    set(task, Set::Priority(level.to_owned()))
                }
                _ if status.is_some() => set(task, Set::Status(status?.to_owned())),
                _ if moving => {
                    let old = task.due_date.and_then(dates::local);
                    let keep = old.map_or(NOON, |at| at.time().with_second(0).unwrap_or(NOON));
                    let due = match shift {
                        Some(days) => {
                            let from = old.unwrap_or_else(|| now.date_naive().and_time(NOON).and_local_timezone(Local).unwrap());
                            let days = if verb == "majukan" { -days } else { days };
                            Some((from + Duration::days(days)).timestamp())
                        }
                        // "Pindahkan ke jam 10" keeps the day.
                        None if day.is_none() && old.is_some() => {
                            old.and_then(|at| at.date_naive().and_time(clock?).and_local_timezone(Local).earliest())
                                .map(|at| at.timestamp())
                        }
                        None => dates::moment(day.as_ref(), clock, keep, now),
                    }?;
                    Reply::act(
                        t("I can change the due date. Nothing changes until you accept."),
                        &task.title,
                        Kind::Schedule { task: id, due },
                    )
                }
                _ if to_project && !scope.projects.is_empty() => set(task, Set::Project(scope.projects[0])),
                _ if matches!(verb, "pindah" | "undur" | "majukan") => Reply {
                    say: t("Which day should “{0}” move to?").replace("{0}", &task.title),
                    options: [t("Tomorrow"), t("Next Monday")]
                        .iter()
                        .map(|day| ((*day).to_owned(), format!("{prompt} {} {}", t("to"), day.to_lowercase())))
                        .collect(),
                    wants: Some(format!("{prompt} {} {{}}", t("to"))),
                    ..Reply::default()
                },
                _ => what_change(s, task),
            })
        }
    }
}

fn list_quoted(prompt: &str) -> bool {
    prompt.contains(['"', '“'])
}

/// "Telepon bank udah selesai", "rapat vendor batal": a statement about a task. A question is
/// left alone.
fn finished(s: &App, prompt: &str, mut list: Vec<Word>, today: NaiveDate) -> Option<Reply> {
    let off = |list: &[Word]| has(list, "batal") || (0..list.len()).any(|at| says(list, at, "tidak jadi"));
    let asks = list.first().is_some_and(|w| ["is", "are", "was", "did", "has", "apakah"].contains(&w.typed.as_str()))
        || list.iter().any(|w| w.typed == "yet");
    if asks || prompt.trim_end().ends_with('?') || !(has(&list, "selesai") || off(&list)) {
        return None;
    }
    let mut ids = named(s, &mut list, &filters::open);
    // A few words of a title need "sudah", because "yang selesai" asks for a list.
    if ids.is_empty()
        && has(&list, "sudah")
        && !list.iter().any(|w| w.typed == "yang" || ["tugas", "proyek", "catatan", "file"].contains(&w.is))
    {
        ids = part_title(s, &mut list);
        ids.retain(|id| s.store.task(*id).is_some_and(filters::open));
    }
    let to = if off(&list) { "cancelled" } else { "done" };
    if ids.is_empty() || !(has(&list, "selesai") || off(&list)) {
        return None;
    }
    let first = list.iter().position(|w| w.used)?;
    let said = take(&mut list, &["sudah selesai", "selesai", "sudah batal", "batal", "tidak jadi"]);
    if !said || list.iter().any(|w| w.open() && !["tugas", "aku", "di"].contains(&w.is)) {
        return None;
    }
    match ids[..] {
        [id] => Some(set(s.store.task(id)?, Set::Status(to.into()))),
        _ => Some(which(s, prompt, &list, first, &ids, false, today)),
    }
}

fn status(verb: &str, reopen: bool, list: &mut [Word]) -> Option<&'static str> {
    if reopen {
        return Some("todo");
    }
    match verb {
        "selesaikan" => return Some("done"),
        "batalkan" => return Some("cancelled"),
        "mulai" => return Some("in_progress"),
        "hapus" => return None,
        _ => {}
    }
    if let Some(word) = list.iter_mut().find(|w| !w.used && ["todo", "to-do"].contains(&w.typed.as_str())) {
        word.used = true;
        return Some("todo");
    }
    match filters::statuses(list)? {
        ["done"] => Some("done"),
        ["in_progress"] => Some("in_progress"),
        ["review"] => Some("review"),
        ["backlog"] => Some("backlog"),
        ["cancelled"] => Some("cancelled"),
        _ => Some("todo"),
    }
}

fn shifted(list: &mut [Word]) -> Option<i64> {
    for at in 0..list.len() {
        let (count, len) = match list[at].is {
            "seminggu" if !list[at].used => (7, 1),
            "sebulan" if !list[at].used => (30, 1),
            _ => {
                let Some(count) = dates::number(&list[at]) else {
                    continue;
                };
                match list.get(at + 1).map_or("", |w| w.is) {
                    "hari" => (count, 2),
                    "minggu" | "pekan" => (count * 7, 2),
                    "bulan" => (count * 30, 2),
                    _ => continue,
                }
            }
        };
        list[at..at + len].iter_mut().for_each(|word| word.used = true);
        return Some(count);
    }
    None
}

fn stepped(level: &str, up: bool) -> &'static str {
    match (level, up) {
        ("low", true) | ("high", false) => "medium",
        ("medium", true) | ("urgent", false) => "high",
        ("high" | "urgent", true) => "urgent",
        _ => "low",
    }
}

fn set(task: &Task, set: Set) -> Reply {
    let same = match &set {
        Set::Status(to) => *to == task.status,
        Set::Priority(to) => *to == task.priority,
        Set::Project(to) => Some(*to) == task.project_id,
        Set::Trash => false,
    };
    if same {
        let say = t("“{0}” is already like that. Nothing needs to change.").replace("{0}", &task.title);
        return Reply { say, tasks: vec![task.id], ..Reply::default() };
    }
    let say = t("I can change this task. Nothing changes until you accept.");
    Reply::act(say, &task.title, Kind::Edit { task: task.id, set })
}

/// How the user can name this task in a message: its title, or its number when two are equal.
fn called(s: &App, task: &Task) -> String {
    let same = filters::tasks(s).filter(|other| filters::open(other) && other.title == task.title).count();
    if same > 1 || task.title.contains(['"', '“', '”', '{', '}']) {
        format!("#{}", task.id)
    } else {
        format!("\"{}\"", task.title)
    }
}

/// One question with the tasks that fit as buttons. Each button sends the same request again
/// with the task named in full.
fn which(
    s: &App,
    prompt: &str,
    list: &[Word],
    from: usize,
    ids: &[i64],
    all: bool,
    today: NaiveDate,
) -> Reply {
    let tail = &list[from.min(list.len())..];
    let part: Vec<&Word> = if from < list.len() && list[from].used && title_words(tail).is_empty() {
        // The full title was read, so it is the run of used words that starts here.
        let len = ids.first().and_then(|id| s.store.task(*id)).map_or(1, |t| words::name(&t.title).len());
        let at = tail.iter().position(|w| w.used && w.is != "tugas").unwrap_or(0);
        tail[at..(at + len).min(tail.len())].iter().collect()
    } else {
        title_words(tail)
    };
    let hole = part.iter().map(|w| w.at.start).min().zip(part.iter().map(|w| w.at.end).max());
    let with = |name: &str| match hole {
        Some((start, end)) if !all => format!("{}{name}{}", &prompt[..start], &prompt[end..]),
        _ => {
            let list: Vec<&str> = prompt.split_whitespace().collect();
            let at = list.iter().position(|w| ["semua", "all", "semuanya"].contains(&w.to_lowercase().as_str()));
            match at {
                Some(at) => {
                    let tail = list[at + 1..].iter().skip_while(|w| words::name(w).iter().any(|w| {
                        w.starts_with("tugas") || w.starts_with("task")
                    }));
                    let tail: Vec<&str> = tail.copied().collect();
                    format!("{} {name} {}", list[..at].join(" "), tail.join(" "))
                }
                None => format!("{prompt} {name}"),
            }
        }
    };
    let mut ids = ids.to_vec();
    ids.sort_by_key(|id| s.store.task(*id).and_then(|task| task.due_date).unwrap_or(i64::MAX));
    let say = if all {
        t("I change one task at a time. Which one first?").to_owned()
    } else {
        t("{0} tasks fit. Which one do you mean?").replace("{0}", &ids.len().to_string())
    };
    ids.truncate(CHOICES);
    Reply {
        say,
        options: ids
            .iter()
            .filter_map(|id| s.store.task(*id))
            .map(|task| (super::answer::row(s, task, today), with(&called(s, task))))
            .collect(),
        tasks: ids,
        wants: (!all).then(|| with("{}")),
        ..Reply::default()
    }
}

fn missing(s: &App, prompt: &str, name: &str, terms: &[&str], today: NaiveDate) -> Reply {
    let mut close: Vec<i64> = terms
        .iter()
        .filter(|term| term.len() > 3)
        .flat_map(|term| holding(filters::tasks(s).filter(|task| filters::open(task)), &[term]))
        .collect();
    close.sort_unstable();
    close.dedup();
    close.truncate(CHOICES);
    let say = t("I found no task that matches “{0}”. Nothing was changed.").replace("{0}", name);
    let mut options: Vec<(String, String)> = Vec::new();
    if let Some(start) = prompt.to_lowercase().find(name).filter(|_| prompt.is_ascii()) {
        options = close
            .iter()
            .filter_map(|id| s.store.task(*id))
            .map(|task| {
                let sent = format!("{}{}{}", &prompt[..start], called(s, task), &prompt[start + name.len()..]);
                (super::answer::row(s, task, today), sent)
            })
            .collect();
    }
    if options.is_empty() {
        close.clear();
        options.push((
            t("Create task “{0}”").replace("{0}", name),
            format!("{} {name}", t("Create task")),
        ));
    }
    Reply { say, options, tasks: close, ..Reply::default() }
}

/// "Ubah tugas" without a task: the ones that are due first are the likely ones.
fn which_change(s: &App, prompt: &str, clear: bool, today: NaiveDate) -> Reply {
    let mut open: Vec<&Task> = filters::tasks(s).filter(|task| filters::open(task)).collect();
    open.sort_by_key(|task| task.due_date.unwrap_or(i64::MAX));
    open.truncate(CHOICES);
    if open.is_empty() {
        return Reply { say: t("You have no open tasks.").to_owned(), ..Reply::default() };
    }
    let lead = if clear { t("Which task should I change?") } else { t("Which task, and what should change?") };
    let send = |task: &Task| {
        // "Tandai tugas selesai" keeps its ending when the task is filled in.
        let lower = prompt.to_lowercase();
        let at = ["tugas", "task"].iter().find_map(|w| lower.find(w).map(|at| at + w.len()));
        match at.filter(|_| lower.len() == prompt.len()) {
            Some(at) => format!("{} {}{}", &prompt[..at], called(s, task), &prompt[at..]),
            None => format!("{prompt} {}", called(s, task)),
        }
    };
    Reply {
        say: lead.to_owned(),
        options: open.iter().map(|task| (super::answer::row(s, task, today), send(task))).collect(),
        ..Reply::default()
    }
}

fn what_change(s: &App, task: &Task) -> Reply {
    let name = called(s, task);
    let fill = |text: &str| t(text).replace("{0}", &name);
    Reply {
        say: t("What should change in “{0}”?").replace("{0}", &task.title),
        options: vec![
            (t("Mark as done").to_owned(), fill("Mark {0} as done")),
            (t("Move to tomorrow").to_owned(), fill("Move {0} to tomorrow")),
            (t("Make it urgent").to_owned(), fill("Set the priority of {0} to urgent")),
        ],
        ..Reply::default()
    }
}
