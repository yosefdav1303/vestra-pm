//! Tells a request for Vestra's own features from a correction of the last answer, because
//! both can say "selalu", "hanya" or "if". A request that Vestra can handle by its opening
//! words alone stays on this computer. A correction goes to the model that gave the answer.

use super::super::{assistant_web as web, bot_actions, bot_calendar, bot_view};
use super::{bot_name, local, parse_job};
use crate::App;
use crate::bots::Job;

const CONDITIONS: &[&str] = &[
    "kalau", "kalo", "jika", "bila", "apabila", "ketika", "if", "when", "unless", "whenever",
];
const NEXT: &[&str] = &[
    "baru", "lalu", "kemudian", "setelah", "selanjutnya", "then", "otherwise", "after",
];
const FILTERS: &[&str] = &["hanya", "only", "cuma", "kecuali", "except", "bukan", "not"];
const RULES: &[&str] = &[
    "selalu", "always", "harus", "wajib", "must", "should", "seharusnya", "harusnya",
    "sebaiknya", "jangan", "never", "don't", "dont", "pakai", "gunakan", "use", "instead",
    "hindari", "avoid",
];
const WRONG: &[&str] = &[
    "salah", "keliru", "kurang", "wrong", "incorrect", "mistake", "seharusnya", "harusnya",
];
/// Opening words that say nothing about the request.
const FILLER: &[&str] = &[
    "tolong", "mohon", "minta", "coba", "bisa", "bisakah", "boleh", "please", "can", "could",
    "would", "will", "you", "kamu", "lu", "lo", "ok", "oke", "okay", "baik", "sip", "nah", "ya",
    "yuk", "ayo", "hai", "halo", "hi", "hey", "hello", "bro", "sekarang", "now", "terus", "lalu",
    "then", "also", "juga", "dan", "and", "just", "gue", "aku", "saya", "i", "i'd", "want",
    "like", "need", "to", "mau", "ingin", "butuh", "perlu",
];
/// Things only Vestra holds, so asking for them is asking Vestra.
const OWN: &[&str] = &[
    "tugas", "task", "catatan", "note", "proyek", "project", "kalender", "calendar", "jadwal",
    "agenda", "pengingat", "reminder", "vestra", "workspace",
];
const STANDING: &[&str] = &[
    "ingatkan", "ingetin", "remind", "jadwalkan", "jadwalin", "schedule", "pantau", "awasi",
    "monitor",
];
const NOW: &[&str] = &[
    "hari ini", "sekarang", "saat ini", "terkini", "terbaru", "berapa", "brp", "today", "now",
    "latest", "current", "how much",
];
const QUESTIONS: &[&str] = &[
    "apa", "apakah", "mana", "siapa", "berapa", "kapan", "adakah", "ada", "which", "what",
    "what's", "who", "where", "how", "is", "are", "do", "any",
];

/// Cuts at commas, stops and new lines, but not inside "08.45", "1,250" or "https://".
fn clauses(text: &str) -> Vec<String> {
    let text = text.to_lowercase().replace(['’', '‘'], "'");
    let mut parts = vec![String::new()];
    let mut letters = text.chars().peekable();
    while let Some(letter) = letters.next() {
        let ends = letters.peek().is_none_or(|next| next.is_whitespace());
        if matches!(letter, '\n' | '–' | '—' | '(' | ')')
            || ends && matches!(letter, ',' | ';' | ':' | '.' | '!' | '?')
        {
            parts.push(String::new());
        } else if let Some(part) = parts.last_mut() {
            part.push(letter);
        }
    }
    parts
        .iter()
        .map(|part| part.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|part| !part.is_empty())
        .collect()
}

fn words(text: &str) -> Vec<&str> {
    text.split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|word| !word.is_empty())
        .collect()
}

fn starts(clause: &str, list: &[&str]) -> bool {
    words(clause).first().is_some_and(|word| list.contains(word))
}

fn has(text: &str, phrases: &[&str]) -> bool {
    let padded = format!(" {} ", words(text).join(" "));
    phrases.iter().any(|phrase| padded.contains(&format!(" {phrase} ")))
}

/// The opening words set a rule. "Yang harus dibaca" and "jangan yang selesai" only describe
/// what is asked for.
fn ruled(words: &[&str]) -> bool {
    let describes = |at: Option<usize>, list: &[&str]| {
        at.and_then(|at| words.get(at)).is_some_and(|word| list.contains(word))
    };
    words.iter().enumerate().any(|(at, word)| {
        RULES.contains(word)
            && !describes(at.checked_sub(1), &["yang", "that", "which", "who"])
            && !describes(Some(at + 1), &["yang", "the", "i", "we", "aku", "saya", "kita"])
    })
}

/// "Referensi dulu" and "the reference first" put steps in an order.
fn ordered(words: &[&str]) -> bool {
    words.iter().any(|word| ["dulu", "duluan", "dahulu"].contains(word))
        || words.last() == Some(&"first")
        || words
            .windows(2)
            .any(|pair| ["before", "sebelum"].contains(&pair[0]) && owned(pair[1]))
}

fn owned(word: &str) -> bool {
    OWN.iter().any(|own| word.starts_with(own)) || ["bot", "bots"].contains(&word)
}

/// A later part that says what to do when the first step fails, or what comes next.
fn fallback(clause: &str) -> bool {
    (starts(clause, CONDITIONS) || starts(clause, NEXT))
        && !["kalau bisa", "kalau perlu", "jika perlu", "jika bisa", "if possible", "if you can"]
            .iter()
            .any(|wish| clause.starts_with(wish))
}

/// "Kalau tenggat Toko mundur, kabari aku" asks to be told, although it opens with a condition.
fn watches(text: &str) -> bool {
    has(
        text,
        &[
            "kabari", "kabarin", "beritahu", "beri tahu", "kasih tahu", "kasih tau", "ingatkan",
            "ingetin", "notify", "alert", "tell me", "let me know", "remind me", "warn me",
        ],
    ) && has(
        text,
        &["tenggat", "deadline", "deadlines", "jatuh tempo", "due date", "due dates", "batas waktu"],
    ) && has(
        text,
        &[
            "berubah", "mundur", "diundur", "maju", "dimajukan", "ditunda", "geser", "bergeser",
            "diperpanjang", "change", "changes", "move", "moves", "postponed", "delayed", "slips",
            "extended", "pushed back",
        ],
    )
}

/// Whether `text`, on its own, is a request that Vestra answers without a model.
fn asks(s: &App, text: &str, rest: &[String]) -> bool {
    let words = words(text);
    let own = words.iter().any(|word| owned(word))
        || s.store.projects.iter().any(|p| {
            let name = p.name.trim().to_lowercase();
            name.chars().count() >= 3 && has(text, &[&name])
        });
    let search = local::explicit(text);
    let ordered = ordered(&words);
    let question = words.first().is_some_and(|word| QUESTIONS.contains(word));
    let next = rest.iter().any(|clause| fallback(clause));
    if ruled(&words) && !(search && own) || ordered && next && !question {
        return false;
    }
    // Without one of Vestra's own things, "cari selisihnya, kalau ada tandai" is a step in
    // the work the chat is about.
    let about_answer = !s.chat.docs.is_empty()
        || s.chat.learn.had_files()
        || words.iter().any(|word| word.len() > 5 && word.ends_with("nya"));
    if !own && next && about_answer {
        return false;
    }
    let bot = s.bot_ui.active;
    let pausing = starts(text, &["stop", "pause", "jeda", "hentikan", "berhenti"])
        && !words.iter().any(|word| CONDITIONS.contains(word))
        && s.bot_ui.fleet.jobs.iter().any(|job| job.bot == bot && job.enabled)
        && s.bot_ui.fleet.pause_match(text, bot).is_some();
    search && (own || !ordered)
        || super::ask::commands(s, text, question)
        || pausing
        || text.contains("://")
        || web::wants(text)
        || web::wants_current(text) && (question || has(text, NOW))
        || has(text, &["urus proyek", "handle this project", "manage this project"])
        || bot_calendar::request(text)
        || bot_actions::chat_only(text).is_some()
        || !has(text, &["cocokkan"]) && local::comparing(text, s.chat.docs.len())
        || parse_job(s, text, None).is_some()
}

/// The message asks for something Vestra does itself, even when it also sets limits.
pub(super) fn command(s: &App, prompt: &str) -> bool {
    const EACH: &[&str] = &["setiap kali", "tiap kali", "every time", "each time"];
    let lower = prompt.to_lowercase();
    if bot_name(prompt).is_some() || watches(&lower) || Job::repeats(prompt) && !has(&lower, EACH) {
        return true;
    }
    let mut clauses = clauses(prompt);
    let name = bot_view::name(s).to_lowercase();
    while let Some(first) = clauses.first_mut() {
        let mut rest = first.as_str();
        loop {
            let word = rest.split(' ').next().unwrap_or_default();
            let skipped = if FILLER.contains(&word) || word == "vestra" {
                word
            } else if rest == name || rest.starts_with(&format!("{name} ")) {
                name.as_str()
            } else {
                break;
            };
            rest = rest[skipped.len()..].trim_start();
        }
        if !rest.is_empty() {
            *first = rest.to_owned();
            break;
        }
        clauses.remove(0);
    }
    let Some(first) = clauses.first() else {
        return false;
    };
    if starts(first, STANDING) {
        return true;
    }
    if starts(first, CONDITIONS) || starts(first, FILTERS) || has(first, WRONG) || has(first, EACH) {
        return false;
    }
    // "Cek proyek Toko, tugas yang telat saja" needs both parts to be understood.
    let mut said = String::new();
    for (at, clause) in clauses.iter().enumerate().take(3) {
        if at > 0 {
            if [CONDITIONS, NEXT, FILTERS, RULES, &["tapi", "tetapi", "but"]]
                .iter()
                .any(|list| starts(clause, list))
            {
                return false;
            }
            said.push_str(", ");
        }
        said.push_str(clause);
        if asks(s, &said, &clauses[at + 1..]) {
            return true;
        }
    }
    false
}
