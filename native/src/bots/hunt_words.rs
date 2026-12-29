//! Reads "cariin lowongan IT Treasury di Indonesia, utamakan BA yang pakai OPICS, kabarin kalau
//! ada yang baru" into what a job research looks for.

use super::edits::listed;
use super::hunt::Hunt;
use super::routine::Ask;
use super::routine_words::without_schedule;

const JOBS: &[&str] = &[
    "lowongan pekerjaan", "lowongan kerja", "lowongan", "loker", "lowker", "job openings", "job opening", "job vacancies",
    "job vacancy", "job listings", "job ads", "open positions", "vacancies", "vacancy", "jobs",
];
const LOOK: &[&str] = &[
    "cari", "carikan", "cariin", "nyari", "pantau", "pantauin", "cek", "periksa", "scan", "pindai", "kabari", "kabarin",
    "kabarkan", "kumpulkan", "kumpulin", "find", "search", "look", "watch", "monitor", "check", "track", "alert", "notify",
    "tell",
];
const FIRST: &[&str] = &[
    "utamakan", "utamain", "prioritaskan", "prioritasin", "dahulukan", "terutama", "khususnya", "cakupan", "termasuk",
    "prioritize", "prioritise", "prefer", "especially", "including", "focus on", "fokus ke", "fokus pada",
];
const WITHOUT: &[&str] = &[
    "abaikan", "kecuali", "hindari", "jangan sertakan", "jangan masukkan", "jangan", "tanpa", "bukan", "exclude", "ignore",
    "except", "skip", "leave out", "without", "not",
];
/// Sentences about how to report, which every research does anyway.
const REPORT: &[&str] = &[
    "bandingkan", "bandingin", "kabari", "kabarin", "kabarkan", "kirim", "kirimkan", "beri", "kasih", "hanya", "cuma",
    "gabungkan", "tandai", "sertakan tautan", "cek status", "compare", "only", "let me know", "notify", "tell", "send",
    "tulis", "buat ringkasan",
];
const GREETS: &[&str] = &["ringkasan pertama", "ringkasan awal", "daftar awal", "first summary", "first list"];

/// Where one of `words` begins in `text` as whole words, the earliest and then the longest.
fn find(text: &str, words: &[&str]) -> Option<(usize, usize)> {
    let edge = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
    words
        .iter()
        .filter_map(|word| {
            text.match_indices(word)
                .map(|(at, _)| at)
                .find(|&at| edge(text[..at].chars().next_back()) && edge(text[at + word.len()..].chars().next()))
                .map(|at| (at, word.len()))
        })
        .min_by_key(|(at, length)| (*at, usize::MAX - length))
}

/// Lowercase that keeps every letter where it was, so a place in one is a place in the other.
fn lower(text: &str) -> String {
    text.chars().map(|c| c.to_lowercase().next().filter(|low| low.len_utf8() == c.len_utf8()).unwrap_or(c)).collect()
}

fn links(words: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for word in words.split_whitespace() {
        let Some(at) = word.find("https://") else { continue };
        let url = word[at..].trim_end_matches([',', '.', ';', ')', ']', '>']).to_owned();
        if !found.contains(&url) {
            found.push(url);
        }
    }
    found
}

/// "BA-104" and "QA-218", the numbers employers give their openings.
fn numbers(words: &str) -> Vec<String> {
    let number = |word: &str| {
        let word = word.trim_matches(|c: char| !c.is_alphanumeric());
        let (letters, digits) = word.split_once('-')?;
        let fits = (1..=6).contains(&letters.len())
            && letters.chars().all(|c| c.is_ascii_uppercase())
            && (2..=9).contains(&digits.len())
            && digits.chars().all(|c| c.is_ascii_digit());
        fits.then(|| word.to_owned())
    };
    words.split_whitespace().filter(|word| !word.contains("://")).filter_map(number).collect()
}

/// "BA yang pakai OPICS" as two things to look for.
fn wishes(text: &str) -> Vec<String> {
    let mut parts = listed(text);
    for mark in [
        " yang pakai ", " yang pake ", " yang menggunakan ", " yang butuh ", " yang ", " pakai ", " pake ", " di ", " with ",
        " using ", " that use ", " who use ", " untuk ", " for ",
    ] {
        parts = parts.iter().flat_map(|part| part.split(mark).map(str::to_owned).collect::<Vec<_>>()).collect();
    }
    const FILL: &[&str] = &[
        "posisi", "role", "roles", "lowongan", "pekerjaan", "di", "pada", "ke", "yang", "ada", "mention", "menyebut", "ya",
        "dong", "sistem", "atas", "paling", "mencakup", "dapat",
    ];
    let trim = |part: String| {
        let mut words: Vec<&str> = part.split_whitespace().collect();
        while words.first().is_some_and(|word| FILL.contains(&word.to_lowercase().as_str())) {
            words.remove(0);
        }
        while words.last().is_some_and(|word| FILL.contains(&word.to_lowercase().as_str())) {
            words.pop();
        }
        words.join(" ").trim_matches(|c: char| ",.;:".contains(c)).to_owned()
    };
    let mut kept: Vec<String> = Vec::new();
    for part in parts.into_iter().map(trim).filter(|part| !part.is_empty() && part.chars().count() <= 40) {
        if !kept.iter().any(|held| held.eq_ignore_ascii_case(&part)) {
            kept.push(part);
        }
    }
    kept
}

/// The rest of a sentence up to where it says something else.
fn until<'a>(text: &'a str, marks: &[&str]) -> &'a str {
    let low = lower(text);
    let end = marks.iter().filter_map(|mark| low.find(mark)).min().unwrap_or(text.len());
    &text[..end]
}

const STOPS: &[&str] = &[
    ",", " yang ", " dan kabar", " dan beri", " dan kirim", " dan kasih", " lalu ", " terus ", " kalau ", " kalo ", " jika ",
    " and tell", " and let", " and notify", " and send", " then ", " when ", " if ", " dari ", " from ", " buat ", " buat aku",
    " untuk ", " for ", " di web", " di internet", " online", " sebagai ", " as ", " posisi ", " with ",
];

const TOLD: &[&str] = &[
    " dan kabar", " dan beri", " dan kirim", " dan kasih", " kalau ", " kalo ", " jika ", " and tell", " and let", " and notify",
    " and send", " when ", " if ",
];

/// What to look for, and the searches it takes. `None` when the words are about something else.
pub fn sought(words: &str) -> Option<Ask> {
    let typed = lower(words);
    find(&typed, JOBS)?;
    find(&typed, LOOK)?;
    // "Buat tugas cari lowongan" is a task, and "jumlah jobs selesai" asks about the workspace.
    if find(&typed, &["tugas", "task", "tasks", "catatan", "note", "notes", "proyek", "project"]).is_some() {
        return None;
    }
    let mut hunt = Hunt { links: links(words), ids: numbers(words), ..Hunt::default() };
    let whole = without_schedule(words);
    let mut left = whole.split_whitespace().filter(|word| !word.contains("://")).collect::<Vec<_>>();
    while left.first().is_some_and(|word| {
        let word = word.to_lowercase();
        let word = word.trim_matches(|c: char| !c.is_alphanumeric());
        ["bro", "sis", "min", "halo", "hai", "hi", "hey", "gan", "kak", "mas", "mbak", ""].contains(&word)
    }) {
        left.remove(0);
    }
    let clear = left.join(" ");
    let mut name = String::new();
    // A comma also starts another wish when a word for it follows: ", utamakan BA".
    let mut parts: Vec<&str> = Vec::new();
    for sentence in clear.split_inclusive(['.', ';', '!', '\n']) {
        let mut rest = sentence;
        let mut from = 0;
        while let Some(at) = rest[from..].find(',').map(|at| at + from) {
            let next = lower(rest[at + 1..].trim_start());
            let starts = |list: &[&str]| find(&next, list).is_some_and(|(at, _)| at == 0);
            if starts(FIRST) || starts(WITHOUT) || starts(REPORT) {
                parts.push(&rest[..at]);
                rest = &rest[at + 1..];
                from = 0;
            } else {
                from = at + 1;
            }
        }
        parts.push(rest);
    }
    for part in parts {
        let part = part.trim().trim_matches(['.', ';', '!', ',', ' ']);
        let low = lower(part);
        if find(&low, GREETS).is_some() {
            hunt.greet = find(&low, &["tanpa", "jangan", "nggak", "tidak", "no", "without", "don't"]).is_none();
            continue;
        }
        let lead = |list: &[&str]| find(&low, list).filter(|(at, _)| *at == 0).map(|(_, length)| &part[length..]);
        if let Some(rest) = lead(FIRST) {
            hunt.first.extend(wishes(until(rest, TOLD)));
        } else if lead(REPORT).is_some() || lead(WITHOUT).is_some_and(|rest| find(&lower(rest.trim()), REPORT).is_some_and(|(at, _)| at == 0)) {
            // How to report is fixed: only what is new, changed or closed.
        } else if let Some(rest) = lead(WITHOUT) {
            hunt.without.extend(wishes(until(rest, TOLD)));
        } else if hunt.about.is_empty()
            && let Some((at, length)) = find(&low, JOBS)
        {
            let rest = &part[at + length..];
            let mut subject = until(rest, &[STOPS, &[" di ", " in "]].concat()).trim();
            if subject.is_empty() {
                // "Find IT treasury jobs in Jakarta": the subject stands before the word.
                let before = &part[..at];
                let from = find(&lower(before), LOOK).map_or(0, |(at, length)| at + length);
                subject = before[from..].trim();
            }
            let subject: Vec<&str> = subject
                .split_whitespace()
                .filter(|word| {
                    let word = word.to_lowercase();
                    !["for", "the", "me", "new", "baru", "aku", "saya", "terbaru", "public", "latest", "&", "dan", "and"].contains(&word.as_str())
                })
                .collect();
            let low_rest = lower(rest);
            if let Some((at, length)) = find(&low_rest, &["di", "in"]) {
                let place = until(rest[at + length..].trim_start(), STOPS);
                let place: Vec<&str> = place.split_whitespace().take(3).collect();
                let place = place.join(" ");
                hunt.place = place.trim_end_matches(" ya").trim_end_matches(" dong").to_owned();
            }
            if let Some((at, length)) = find(&low_rest, &["posisi", "untuk posisi", "sebagai", "position", "as"]) {
                hunt.first.splice(0..0, wishes(until(&rest[at + length..], &[" di ", " in ", " dan kabar", " kalau "])));
            }
            name = subject.join(" ");
            hunt.about = subject.iter().map(|word| (*word).trim_matches(',').to_owned()).collect();
        }
    }
    if hunt.about.is_empty() && hunt.first.is_empty() && hunt.links.is_empty() {
        return None;
    }
    let mut seen: Vec<String> = Vec::new();
    hunt.first.retain(|word| {
        let low = word.to_lowercase();
        let new = !seen.contains(&low) && !hunt.about.iter().any(|held| held.to_lowercase() == low);
        seen.push(low);
        new
    });
    hunt.first.truncate(12);
    let web = searches(&hunt, crate::i18n::spoken(words) != Some(false));
    let mut what = clear;
    if let Some(first) = what.chars().next() {
        what = first.to_uppercase().chain(what.chars().skip(1)).collect();
    }
    let what = if name.is_empty() && what.is_empty() { words.to_owned() } else { what };
    Some(Ask { what, web: (!web.is_empty()).then(|| web.join("\n")), hunt: Some(hunt), all: true, ..Ask::default() })
}

/// What a changed instruction looks for. What the user gave besides it stays.
pub fn reread(old: &Hunt, what: &str) -> Hunt {
    let Some(new) = sought(what).and_then(|ask| ask.hunt) else { return old.clone() };
    let mut hunt = Hunt { greet: old.greet || new.greet, chat: old.chat, ..new };
    for (kept, before) in [(&mut hunt.links, &old.links), (&mut hunt.ids, &old.ids)] {
        kept.extend(before.iter().filter(|held| !kept.contains(held)).cloned().collect::<Vec<_>>());
    }
    hunt
}

/// The words that go to the search page: one search for the subject and one for each of the
/// words that count most.
pub fn searches(hunt: &Hunt, indonesian: bool) -> Vec<String> {
    let line = |parts: &[&str]| {
        let join = |parts: &[&str]| parts.iter().filter(|part| !part.is_empty()).copied().collect::<Vec<_>>().join(" ");
        if indonesian { join(&["lowongan", &join(parts), &hunt.place]) } else { join(&[&join(parts), "jobs", &hunt.place]) }
    };
    let about = hunt.about.join(" ");
    let bare: Vec<&str> = hunt.about.iter().map(String::as_str).filter(|word| !word.eq_ignore_ascii_case("it")).collect();
    let bare = bare.join(" ");
    let mut found = Vec::new();
    if !about.is_empty() {
        found.push(line(&[&about]));
    }
    for word in hunt.first.iter().take(4) {
        found.push(line(&[word, &bare]));
    }
    found
}

/// A short name for the panel: "Lowongan IT Treasury di Indonesia".
pub fn title(hunt: &Hunt, request: &str) -> Option<String> {
    crate::i18n::speaking(crate::i18n::spoken(request), || name(hunt))
}

fn name(hunt: &Hunt) -> Option<String> {
    let about = if hunt.about.is_empty() { hunt.first.first()?.clone() } else { hunt.about.join(" ") };
    let words = match hunt.place.is_empty() {
        true => crate::i18n::t("{0} jobs").replace("{0}", &about),
        false => crate::i18n::t("{0} jobs in {1}").replace("{0}", &about).replace("{1}", &hunt.place),
    };
    Some(words)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hunt(words: &str) -> (Hunt, Vec<String>) {
        let ask = sought(words).unwrap_or_else(|| panic!("{words}"));
        (ask.hunt.clone().unwrap(), ask.terms().map(str::to_owned).collect())
    }

    #[test]
    fn the_sentence_from_the_request_is_read_whole() {
        let (found, web) = hunt(
            "Bro, tiap Senin sampai Jumat jam 08.45 WIB, cariin lowongan IT Treasury di Indonesia. Utamakan BA yang pakai OPICS. \
             Bandingkan sama daftar kemarin. Kabarin di chat ini kalau ada yang baru, berubah, atau tutup.",
        );
        assert_eq!(found.about, ["IT", "Treasury"]);
        assert_eq!(found.place, "Indonesia");
        assert_eq!(found.first, ["BA", "OPICS"]);
        assert!(found.without.is_empty() && !found.greet);
        assert_eq!(web, ["lowongan IT Treasury Indonesia", "lowongan BA Treasury Indonesia", "lowongan OPICS Treasury Indonesia"]);
    }

    #[test]
    fn roles_exclusions_links_and_numbers_are_kept_apart() {
        let (found, _) = hunt(
            "Setiap hari kerja jam 8 cari lowongan IT Treasury di Indonesia untuk posisi Business Analyst dan QA. Prioritaskan \
             OPICS, Murex, atau Calypso. Abaikan magang dan freelance. Daftar yang sudah ada: BA-101, \
             https://karier.bankcontoh.co.id/ba-102 dan https://karier.vendor.example/jobs",
        );
        assert_eq!(found.first, ["Business Analyst", "QA", "OPICS", "Murex", "Calypso"]);
        assert_eq!(found.without, ["magang", "freelance"]);
        assert_eq!(found.ids, ["BA-101"]);
        assert_eq!(found.links, ["https://karier.bankcontoh.co.id/ba-102", "https://karier.vendor.example/jobs"]);
    }

    #[test]
    fn short_and_english_requests_work_too() {
        let (found, web) = hunt("tiap pagi pantau loker barista di Bandung, kabari kalau ada yang baru");
        assert_eq!((found.about, found.place), (vec!["barista".to_owned()], "Bandung".to_owned()));
        assert_eq!(web, ["lowongan barista Bandung"]);
        let (found, web) = hunt("Every weekday at 9 find IT treasury jobs in Jakarta, except internships, and tell me when something is new");
        assert_eq!((found.about, found.place), (vec!["IT".to_owned(), "treasury".to_owned()], "Jakarta".to_owned()));
        assert_eq!(found.without, ["internships"]);
        assert_eq!(web, ["IT treasury jobs Jakarta"]);
        let (found, _) = hunt("tiap senin cari lowongan kerja akuntan di Surabaya. Kirim juga ringkasan pertama.");
        assert!(found.greet);
    }

    #[test]
    fn work_in_the_workspace_is_no_job_research() {
        for words in ["tiap hari cek tugas lowongan", "every day list my tasks about jobs", "tiap pagi cari berita kopi"] {
            assert!(sought(words).is_none(), "{words}");
        }
    }
}
