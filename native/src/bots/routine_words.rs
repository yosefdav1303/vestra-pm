//! Turns "Setiap Senin jam 8 cari berita AI terbaru dan ringkas" into an AI routine. What
//! the reports on this device already do is left to them.

use super::jobs::{DAILY, WEEKDAYS, WEEKEND};
use super::language::{
    EVERY, assumed_clock, contains, day, day_tokens, days, interval, normalize, number, recurs,
    unsupported,
};
use super::routine::{Ask, When};
use crate::i18n::t;
use chrono::Datelike;

/// Work the reports on this device cannot do, whatever else the sentence says.
const MODEL: &[&str] = &[
    "draft", "draf", "tulis", "tuliskan", "tulisin", "write", "compose", "susun", "susunkan",
    "berita", "news", "headline", "headlines", "analisis", "analisa", "analyze", "analyse",
    "analysis", "terjemahkan", "translate", "saran", "sarankan", "suggest", "suggestion",
    "suggestions", "ide", "ideas", "idea", "brainstorm", "rekomendasi", "recommend", "jelaskan",
    "explain", "standup", "stand-up", "riset", "research", "cuaca", "weather", "kurs", "evaluasi",
    "evaluate", "progres", "progress", "refleksi", "motivasi", "inspirasi", "quote", "kutipan",
    "tren", "trend", "trends", "artikel", "article", "articles",
];
/// The reports on this device list open tasks only, so finished work needs the model.
fn about_finished(words: &[String]) -> bool {
    const NOT: &[&str] = &[
        "belum", "jangan", "bukan", "tanpa", "kecuali", "not", "except", "without", "aren't",
        "isn't",
    ];
    words.iter().enumerate().any(|(at, word)| {
        matches!(word.as_str(), "selesai" | "done" | "finished" | "completed")
            && !words[at.saturating_sub(3)..at].iter().any(|word| NOT.contains(&word.as_str()))
    })
}
/// These may ask for a local report too, so another unknown word has to decide.
const MAYBE: &[&str] = &[
    "cari", "carikan", "cariin", "search", "find", "look", "ringkas", "ringkaskan", "ringkasan",
    "rangkum", "rangkuman", "rangkumkan", "summarize", "summarise", "summary", "buat", "buatkan",
    "bikin", "bikinin", "make", "create", "siapkan", "siapin", "prepare", "write", "laporan",
    "report", "cek", "check", "review", "periksa", "beri", "kasih", "give", "tell", "update",
];
/// Words the reports on this device understand.
const LOCAL: &[&str] = &[
    "tugas", "tugasku", "task", "tasks", "prioritas", "prioritasku", "priority", "priorities",
    "telat", "terlambat", "overdue", "late", "tenggat", "deadline", "deadlines", "due", "date",
    "dates", "jatuh", "tempo", "invoice", "invoices", "proyek", "project", "projek", "tiga",
    "three", "poin", "points", "top", "digest", "mingguan", "weekly", "harian", "daily", "tinjauan",
    "briefing", "brief", "aku", "saya", "gue", "gw", "ku", "my", "me", "the", "a", "an", "of",
    "for", "untuk", "buat", "dari", "from", "in", "di", "on", "at", "yang", "yg", "dan", "and",
    "or", "atau", "all", "semua", "aja", "saja", "only", "hanya", "cuma", "khusus", "jangan",
    "not", "don't", "selesai", "done", "open", "terbuka", "aktif", "active", "urgent", "mendesak",
    "penting", "important", "paling", "most", "terpenting", "tinggi", "high", "show", "list",
    "daftar", "tampilkan", "lihat", "pilih", "apa", "what", "which", "is", "are", "ada", "minggu",
    "ini", "depan", "this", "next", "week", "pekan", "bulan", "month", "today", "hari", "besok",
    "tomorrow", "by", "until", "sampai", "before", "sebelum", "in", "english", "bahasa", "inggris",
    "indonesia", "tolong", "please", "ya", "dong", "send", "kirim", "aku", "perlu", "harus",
    "kerjakan", "do", "should", "i", "work", "first", "dulu", "mulai", "kerja", "to", "pagi",
    "siang", "sore", "malam", "morning", "afternoon", "evening", "night", "that", "lewat", "ke",
    "tasks.", "with", "dengan", "pekerjaan", "vestra", "status",
];
const WEB: &[&str] = &[
    "berita", "news", "headline", "headlines", "cuaca", "weather", "kurs", "internet", "online",
    "web", "website", "riset", "research", "tren", "trend", "trends", "artikel", "article",
    "articles", "harga", "price", "prices", "saham", "stocks",
];
const SEARCH: &[&str] = &["cari", "carikan", "cariin", "search", "find", "look up", "google"];
/// Asks to be told, which every routine does with its report.
const TELL: &[&str] = &[
    "kabari", "kabarin", "kabarkan", "notify", "alert", "beri tahu", "beritahu", "let me know", "tell me",
];
/// Makes being told depend on something, which is more than a report at a set time.
const PROVIDED: &[&str] = &[
    "kalau", "kalo", "jika", "bila", "apabila", "hanya", "cuma", "if", "when", "whenever", "once", "only", "unless",
];
const OWN: &[&str] = &[
    "tugas", "tugasku", "task", "tasks", "catatan", "catatanku", "note", "notes", "proyek",
    "project", "projek", "projects", "pekerjaan", "pekerjaanku", "standup", "stand-up", "progres",
    "progress", "tenggat", "deadline", "deadlines", "prioritas", "priorities", "workspace", "my",
    "todo",
];
const PARTS: &[&str] = &[
    "pagi", "siang", "sore", "malam", "subuh", "morning", "afternoon", "evening", "night", "am",
    "pm", "a.m", "p.m", "wib", "wita", "wit", "utc", "noon", "midnight",
];
const UNITS: &[&str] = &[
    "hari", "day", "days", "week", "weeks", "minggu", "pekan", "weekday", "weekdays", "workday",
    "workdays", "weekend", "weekends", "akhir", "kerja", "hour", "hours", "jam", "minute",
    "minutes", "menit", "month", "months", "bulan",
];

/// A typed AI routine that still waits for its bot, its project and the approval.
#[derive(Debug, PartialEq)]
pub struct Wanted {
    pub ask: Ask,
    pub when: When,
    /// False when a report on this device may fit as well, so that is tried first.
    pub sure: bool,
}

fn clean(word: &str) -> String {
    normalize(word).trim_matches(|c: char| ".:()".contains(c)).to_owned()
}

fn named_day(word: &str) -> bool {
    day_tokens(word).iter().any(|w| day(w).is_some())
}

fn timed(word: &str) -> bool {
    word.starts_with(|c: char| c.is_ascii_digit()) || number(word).is_some() || word == "setengah"
}

/// "08:30", "8.30" and "8am", which are a time also without "at".
fn bare_time(word: &str) -> bool {
    let digits = |part: &str, most: usize| {
        !part.is_empty() && part.len() <= most && part.chars().all(|c| c.is_ascii_digit())
    };
    if let Some(hour) = word.strip_suffix("am").or_else(|| word.strip_suffix("pm")) {
        return bare_time(hour) || digits(hour, 2);
    }
    word.split_once([':', '.'])
        .is_some_and(|(hour, minute)| digits(hour, 2) && minute.len() == 2 && digits(minute, 2))
}

/// The request without the words that only say when it runs.
pub(super) fn without_schedule(words: &str) -> String {
    let raw: Vec<&str> = words.split_whitespace().collect();
    let said: Vec<String> = raw.iter().map(|word| clean(word)).collect();
    let word = |at: usize| said.get(at).map_or("", String::as_str);
    let mut drop = vec![false; raw.len()];
    let joins = |at: usize| matches!(word(at), "dan" | "and" | "sampai" | "to" | "until" | "-" | "&" | "");
    // Follows days joined by "dan" or a comma and returns where they end.
    let through_days = |mut at: usize, drop: &mut Vec<bool>| {
        loop {
            if at < raw.len() && (named_day(word(at)) || matches!(word(at), "hari" | "kerja")) {
                drop[at] = true;
                at += 1;
            } else if at + 1 < raw.len() && joins(at) && named_day(word(at + 1)) {
                drop[at] = true;
                at += 1;
            } else {
                return at;
            }
        }
    };
    let through_parts = |mut at: usize, drop: &mut Vec<bool>| {
        loop {
            if PARTS.contains(&word(at)) {
                drop[at] = true;
                at += 1;
            } else if word(at) == "in" && word(at + 1) == "the" && PARTS.contains(&word(at + 2)) {
                drop[at] = true;
                drop[at + 1] = true;
                at += 2;
            } else {
                return;
            }
        }
    };
    for at in 0..raw.len() {
        let next = word(at + 1);
        if EVERY.contains(&word(at)) {
            drop[at] = true;
            let mut to = at + 1;
            if number(next).is_some() && UNITS.contains(&word(at + 2)) {
                drop[to] = true;
                to += 1;
            }
            while UNITS.contains(&word(to)) || PARTS.contains(&word(to)) {
                drop[to] = true;
                to += 1;
            }
            if matches!(word(to), "di" | "on" | "pada") && named_day(word(to + 1)) {
                drop[to] = true;
                to += 1;
            }
            through_days(to, &mut drop);
        } else if matches!(word(at), "jam" | "pukul" | "at" | "@") && (timed(next) || PARTS.contains(&next))
        {
            drop[at] = true;
            let mut to = at + 1;
            while to < raw.len() && timed(word(to)) {
                drop[to] = true;
                to += 1;
            }
            through_parts(to, &mut drop);
        } else if bare_time(word(at)) {
            drop[at] = true;
            through_parts(at + 1, &mut drop);
        } else if matches!(word(at), "on" | "pada" | "hari" | "di")
            && (named_day(next) || matches!(next, "weekdays" | "weekends"))
        {
            drop[at] = true;
            drop[at + 1] = true;
            through_days(at + 2, &mut drop);
        } else if word(at).ends_with("days") && named_day(word(at)) || word(at) == "hourly" {
            drop[at] = true;
        }
    }
    let mut left: Vec<&str> = raw
        .iter()
        .zip(&drop)
        .filter(|(_, drop)| !**drop)
        .map(|(word, _)| *word)
        .collect();
    const EDGE: &[&str] = &[
        "tolong", "please", "coba", "dong", "dan", "and", "on", "pada", "at", "ya", "vestra",
        "jadwalkan", "schedule", "", "aku", "mau", "i", "want", "you", "to", "sekali",
    ];
    while left.first().is_some_and(|word| EDGE.contains(&clean(word).as_str())) {
        left.remove(0);
    }
    while left.last().is_some_and(|word| {
        ["dan", "and", "on", "pada", "at", "ya", "dong", "", "aja"].contains(&clean(word).as_str())
    }) {
        left.pop();
    }
    let text = left.join(" ");
    let text = text.trim_matches(|c: char| c.is_whitespace() || ",;:-".contains(c));
    let mut letters = text.chars();
    letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}

/// The public words to search for, without the verbs around them.
pub fn terms(what: &str) -> String {
    let lower = what.to_lowercase();
    // Lowercase can change the length of a few letters, so cut only where both agree.
    let end = [
        " dan ", " lalu ", " kemudian ", " terus ", " then ", " and ", ", ", ". ", " untuk aku",
        " for me",
    ]
    .iter()
    .filter_map(|cut| {
        let at = lower.find(cut)?;
        let after = clean(lower[at + cut.len()..].split_whitespace().next().unwrap_or(""));
        let next = [MAYBE, MODEL, TELL, &["beri", "let", "tell", "hanya"]].iter().any(|list| list.contains(&after.as_str()));
        (next || cut.starts_with(" untuk") || cut.starts_with(" for")).then_some(at)
    })
    .min()
    .filter(|at| what.is_char_boundary(*at) && lower.len() == what.len())
    .unwrap_or(what.len());
    let mut left: Vec<&str> = what[..end].split_whitespace().collect();
    const REMIND: &[&str] = &["ingatkan", "ingetin", "ingatin", "ingetkan", "remind"];
    const LEAD: &[&str] = &[
        "for", "the", "about", "tentang", "soal", "mengenai", "up", "me", "di", "of",
        "saya", "aku", "gue", "gua", "gw",
    ];
    let mut verb = false;
    while let Some(first) = left.first().map(|word| clean(word)) {
        let leads = MAYBE.contains(&first.as_str())
            || REMIND.contains(&first.as_str())
            || verb && LEAD.contains(&first.as_str());
        if !leads || left.len() == 1 {
            break;
        }
        verb = true;
        left.remove(0);
    }
    for tail in [["di", "web"], ["di", "internet"], ["the", "web"], ["on", "the"], ["", "online"]] {
        let last = |back: usize| left.len().checked_sub(back).map(|at| clean(left[at]));
        if last(1).as_deref() == Some(tail[1])
            && (tail[0].is_empty() || last(2).as_deref() == Some(tail[0]))
        {
            left.truncate(left.len() - if tail[0].is_empty() { 1 } else { 2 });
        }
    }
    left.join(" ").trim_matches(|c: char| ",.;:".contains(c)).to_owned()
}

/// Fills in what an instruction needs, also for one written in the form.
pub fn needs(what: &str) -> Ask {
    let text = normalize(what);
    let own = contains(&text, OWN);
    let web = text.contains("://")
        || contains(&text, WEB) && !contains(&text, &["harga tugas"])
        || contains(&text, SEARCH) && !own;
    Ask {
        what: what.to_owned(),
        web: web.then(|| terms(what)),
        reads: own,
        all: true,
        hunt: None,
    }
}

fn when(text: &str) -> Result<When, String> {
    if unsupported(text) {
        return Err(t("I can’t repeat every few days, weeks or months yet. Choose days of the week, or an interval in minutes or hours.").into());
    }
    if let Some(minutes) = interval(text)? {
        return Ok(When::Every(minutes));
    }
    let has = |list: &[&str]| contains(text, list);
    let named = days(text);
    let mask = if named.mask != 0 {
        named.mask
    } else if has(&["hari kerja", "weekday", "weekdays", "workday", "workdays"]) {
        WEEKDAYS
    } else if has(&["weekend", "weekends", "akhir pekan", "akhir minggu"]) {
        WEEKEND
    } else if named.unsure
        || has(&["every week", "each week", "once a week", "setiap pekan", "tiap pekan", "seminggu sekali"])
    {
        return Err(t("Which day of the week should I use?").into());
    } else {
        DAILY
    };
    let minute = match assumed_clock(text)? {
        Some(minute) => minute,
        // The card shows the time, so an open request gets a usual one instead of a question.
        None if has(&["siang", "noon"]) => 12 * 60,
        None if has(&["sore", "afternoon"]) => 16 * 60,
        None if has(&["malam", "evening", "night"]) => 19 * 60,
        None if has(&["pagi", "morning"]) => 8 * 60,
        None => 9 * 60,
    };
    Ok(When::Days(mask, minute))
}

/// Only a time and words that point back, as in "do that every Monday", so what to do
/// stands in the message before it.
pub fn points_back(words: &str) -> bool {
    const BACK: &[&str] = &[
        "lakukan", "lakuin", "kerjakan", "kerjain", "jalankan", "jalanin", "ulangi", "itu", "ini",
        "yang", "sama", "lagi", "aja", "saja", "ya", "dong", "tolong", "do", "run", "repeat", "it",
        "that", "this", "the", "same", "again", "please",
    ];
    normalize(&without_schedule(words))
        .split_whitespace()
        .map(clean)
        .all(|word| BACK.contains(&word.as_str()))
}

/// Reads a repeating request that needs the bot's model. `names` are the project names, so
/// they do not count as unknown words.
pub fn wanted(words: &str, names: &[&str]) -> Option<Result<Wanted, String>> {
    let text = normalize(words);
    let has = |list: &[&str]| contains(&text, list);
    if recurs(&text)
        && !has(&["stop", "pause", "jeda", "hentikan", "berhenti", "hapus", "delete", "remove"])
        && let Some(ask) = super::hunt_words::sought(words)
    {
        return Some(when(&text).map(|when| Wanted { ask, when, sure: true }));
    }
    let reminds = has(&["ingatkan", "ingetin", "ingatin", "ingetkan", "remind"]);
    if !recurs(&text)
        || has(&["setiap kali", "tiap kali", "every time", "each time"])
        || has(TELL) && (has(PROVIDED) || !has(SEARCH) || has(OWN))
        || has(&[
            "pantau", "monitor", "awasi", "watch", "tell me when",
            "stop", "pause", "jeda", "hentikan", "berhenti", "hapus", "delete", "buat bot",
            "create bot", "bot baru",
        ])
        || [
            "buat tugas ", "buatkan tugas ", "tambah tugas ", "create a task ", "create task ",
            "add task ", "add a task ", "/task ", "buat task ",
        ]
        .iter()
        .any(|lead| text.starts_with(lead))
    {
        return None;
    }
    let what = without_schedule(words);
    let mut rest = format!(" {} ", normalize(&what));
    for name in names {
        rest = rest.replace(&format!(" {} ", normalize(name)), " ");
    }
    let left: Vec<String> = rest.split_whitespace().map(clean).filter(|w| !w.is_empty()).collect();
    let is = |list: &[&str]| left.iter().any(|word| list.contains(&word.as_str()));
    let unknown = left.iter().any(|word| {
        !LOCAL.contains(&word.as_str())
            && !MAYBE.contains(&word.as_str())
            && !named_day(word)
            && !timed(word)
    });
    let sure = is(MODEL) || about_finished(&left) || is(MAYBE) && unknown;
    if reminds && !sure {
        return None;
    }
    if !sure && !unknown && !what.is_empty() {
        return None;
    }
    if points_back(words) {
        return Some(Err(t("Write what this routine should do.").into()));
    }
    Some(when(&text).map(|when| Wanted {
        ask: needs(&what),
        when,
        sure,
    }))
}

/// "Geser ke jam 9" and "hari Selasa aja" change only the time of the routine on screen.
pub fn retimed(words: &str, held: When) -> Option<Result<When, String>> {
    let text = normalize(words);
    const FILLER: &[&str] = &[
        "geser", "ganti", "ubah", "pindah", "jadi", "ke", "to", "move", "change", "it", "make",
        "aja", "saja", "ya", "dong", "tolong", "please", "instead", "only", "just", "hanya", "jadinya",
        "waktunya", "jamnya", "harinya", "jadwalnya", "time", "the", "reschedule", "run", "dan", "and",
        "on", "pada", "hari", "day", "weekday", "weekdays", "kerja",
    ];
    let left = normalize(&without_schedule(words));
    if !left.split_whitespace().all(|w| {
        FILLER.contains(&w) || named_day(w) || PARTS.contains(&w) || timed(w) || matches!(w, "jam" | "at")
    }) {
        return None;
    }
    let minute = match assumed_clock(&text) {
        Ok(minute) => minute,
        Err(error) => return Some(Err(error)),
    };
    if recurs(&text) && !unsupported(&text)
        && let Ok(Some(every)) = interval(&text)
    {
        return Some(Ok(When::Every(every)));
    }
    let mask = match days(&text).mask {
        0 if contains(&text, &["hari kerja", "weekday", "weekdays"]) => Some(WEEKDAYS),
        0 if contains(&text, &["setiap hari", "tiap hari", "every day"]) => Some(DAILY),
        0 => None,
        mask => Some(mask),
    };
    if minute.is_none() && mask.is_none() {
        return None;
    }
    let (days, at) = match held {
        When::Days(days, at) => (days, at),
        When::Every(_) => (DAILY, 9 * 60),
        When::Once(day, at) => (1 << day.weekday().num_days_from_monday(), at),
    };
    Some(Ok(When::Days(mask.unwrap_or(days), minute.unwrap_or(at))))
}
