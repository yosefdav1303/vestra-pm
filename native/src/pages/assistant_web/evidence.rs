//! What the pages say about a question: the sentences that answer it, each with its source.

use super::intent::{CURRENT_WORDS, mentions, word};
use super::reading::Paper;
use super::text::Text;
use super::{Issue, t};
use chrono::{Local, NaiveDate};
use url::Url;

/// Words that say how something is asked, not what it is about.
const PLAIN: &[&str] = &[
    "dan", "and", "di", "yang", "yg", "untuk", "utk", "dari", "ke", "sampai", "pada", "dengan",
    "atau", "itu", "ini", "ada", "adalah", "dalam", "oleh", "juga", "akan", "nya", "siapa",
    "berapa", "brp", "apa", "apakah", "kapan", "bagaimana", "gimana", "gmn", "mana", "dimana",
    "kenapa", "mengapa", "masih", "cari", "cariin", "carikan", "cek", "terbaru", "terkini",
    "hari", "saat", "sekarang", "besok", "tahun", "bulan", "minggu", "bandingkan", "berikut",
    "resmi", "soal", "tentang", "kalau", "mau", "tahu", "tau", "tolong", "saya", "aku", "kami",
    "kita", "ringkas", "rangkum", "artikel", "the", "of", "in", "is", "are", "was", "were", "on",
    "at", "to", "by", "a", "an", "do", "does", "did", "has", "have", "how", "when", "what", "s",
    "who", "whos", "whats", "where", "which", "why", "many", "much", "mean", "next", "latest",
    "current", "currently", "official", "today", "tomorrow", "now", "compare", "with", "versus",
    "vs", "for", "this", "that", "it", "me", "i", "you", "can", "search", "web", "online",
    "check", "about", "please", "through", "from", "summarize", "article", "batas", "tanggal",
    "diperpanjang", "extended", "acara", "event", "may", "mei",
];

/// Other words that pages use for the same thing.
const ALIKE: &[(&str, &[&str])] = &[
    ("antam", &["logam mulia", "aneka tambang"]),
    ("buka", &["operasional", "pukul", "open", "opening"]),
    ("ceo", &["chief executive", "direktur utama"]),
    ("cuaca", &["weather", "prakiraan"]),
    ("dibangun", &["pembangunan", "didirikan", "built", "constructed"]),
    ("dolar", &["dollar", "usd"]),
    ("emas", &["gold"]),
    ("harga", &["price", "rp", "idr"]),
    ("ibukota", &["ibu kota", "capital"]),
    ("invented", &["inventor", "invention"]),
    ("jam", &["pukul", "hours"]),
    ("lebaran", &["idul fitri", "idulfitri", "eid"]),
    ("libur", &["cuti", "holiday"]),
    ("moons", &["satellites"]),
    ("penemu", &["menemukan", "ditemukan", "inventor"]),
    ("penulis", &["pengarang", "novelis", "ditulis", "karya", "author"]),
    ("price", &["harga", "cost"]),
    ("rupiah", &["idr", "rp"]),
    ("sink", &["sank", "sunk", "sinking"]),
    ("stable", &["lts"]),
    ("tall", &["height", "high", "elevation"]),
    ("tinggi", &["height", "elevation", "mdpl"]),
    ("version", &["release"]),
    ("weather", &["forecast"]),
    ("wrote", &["author", "written"]),
];

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
}

fn year(word: &str) -> bool {
    word.len() == 4 && word.parse::<u16>().is_ok_and(|n| (1900..=2100).contains(&n))
}

/// The words a lowercase question is about. Years are left out, because they say when.
pub(super) fn subjects(question: &str) -> Vec<&str> {
    let mut found = Vec::new();
    for word in words(question) {
        if !PLAIN.contains(&word) && !year(word) && !found.contains(&word) {
            found.push(word);
        }
    }
    found
}

/// Whether `text` uses the term, in this form or a close one. Both must be lowercase.
pub(super) fn said(text: &str, term: &str) -> bool {
    let alike = ALIKE.iter().find(|(held, _)| *held == term).map_or(&[][..], |(_, other)| other);
    let long = term.chars().count() >= 5;
    let singular = |word: &str, other: &str| {
        word.strip_suffix('s').is_some_and(|one| one.len() >= 3 && one == other)
    };
    words(text).any(|held| {
        held == term
            // "Setinggi" and "ketinggian" both hold "tinggi".
            || long && held.len() > term.len() && held.contains(term)
            || singular(term, held)
            || singular(held, term)
            || alike.contains(&held)
    }) || alike.iter().any(|other| other.contains(' ') && text.contains(other))
}

/// What a sentence needs before it can answer.
struct Ask<'a> {
    terms: Vec<&'a str>,
    /// A number or a date.
    figure: bool,
    /// An amount of money or a percentage.
    amount: bool,
    /// Someone's name.
    person: bool,
}

impl<'a> Ask<'a> {
    fn new(question: &'a str) -> Self {
        Ask {
            terms: subjects(question),
            figure: mentions(
                question,
                &[
                    "berapa", "brp", "how many", "how much", "how tall", "how old", "how long",
                    "how far", "how high", "kapan", "when", "when's", "jam", "opening hours",
                    "pendaftaran", "registration", "deadline", "harga", "price", "versi",
                    "version", "tarif", "rate", "kurs", "skor", "score",
                ],
            ),
            amount: mentions(
                question,
                &["harga", "price", "tarif", "rate", "kurs", "cost", "biaya", "how much is"],
            ),
            person: mentions(question, &["siapa", "who", "who's", "whos"]),
        }
    }

    /// How well a line answers, and whether nothing of the question is missing. `head` is the
    /// title and the site, which often name the subject once for the whole page.
    fn score(&self, line: &str, head: &str) -> Option<(usize, bool)> {
        if !(12..=420).contains(&line.len()) || line.contains("](") || line.contains("://") {
            return None;
        }
        let text = line.to_lowercase();
        let here = self.terms.iter().filter(|term| said(&text, term)).count();
        let known = self
            .terms
            .iter()
            .filter(|term| said(&text, term) || said(head, term))
            .count();
        let missing = self.terms.len() - known;
        if here == 0 || missing > self.terms.len() / 3 {
            return None;
        }
        let digits = numbers(&text).next().is_some();
        let named = names(line, &self.terms);
        if self.figure && !digits && !mentions(&text, COUNTS) || self.person && named == 0 {
            return None;
        }
        if self.amount && !amount(&text) {
            return None;
        }
        let marked = self.figure && mentions(&text, MARKS);
        let points = here * 10 + known * 2 + usize::from(digits) + usize::from(marked) * 5;
        Some((points + if self.person { named * 4 } else { 0 }, missing == 0))
    }
}

/// The numbers of a lowercase line. "Galeri24" is a name, "rp500" is a price.
fn numbers(text: &str) -> impl Iterator<Item = &str> {
    words(text)
        .map(|part| ["rp", "idr", "usd", "v"].iter().find_map(|c| part.strip_prefix(c)).unwrap_or(part))
        .filter(|part| part.starts_with(|c: char| c.is_ascii_digit()))
}

/// Whether a lowercase line can state a price or a rate, not just any small number.
fn amount(text: &str) -> bool {
    text.contains(['$', '€', '£', '¥', '%'])
        || mentions(text, &["rp", "idr", "usd", "rupiah", "juta", "ribu", "persen", "percent"])
        || numbers(text).any(|n| n.len() >= 3 && !year(n))
}

const COUNTS: &[&str] = &[
    "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "satu", "dua",
    "tiga", "empat", "lima", "enam", "tujuh", "delapan", "sembilan", "sepuluh",
];
/// Words next to a price, a size, a time or a date.
const MARKS: &[&str] = &[
    "rp", "idr", "usd", "juta", "ribu", "miliar", "meter", "metres", "meters", "km", "pukul",
    "wib", "am", "pm", "januari", "februari", "maret", "april", "mei", "juni", "juli", "agustus",
    "september", "oktober", "november", "desember", "january", "february", "march", "june",
    "july", "august", "october", "december",
];

/// How many capitalized words in a row name someone the question does not name: 0, 1 or 2.
fn names(line: &str, terms: &[&str]) -> usize {
    let name = |said: &str| {
        let bare = said.trim_matches(|c: char| !c.is_alphanumeric());
        bare.chars().count() >= 3
            && bare.starts_with(char::is_uppercase)
            && bare.contains(char::is_lowercase)
            && !terms.contains(&bare.to_lowercase().as_str())
    };
    let list: Vec<_> = line.split_whitespace().map(name).collect();
    if list.windows(2).any(|pair| pair == [true, true]) {
        2
    } else {
        // The first word of a sentence is always capitalized.
        usize::from(list.iter().skip(1).any(|name| *name))
    }
}

struct Passage<'a> {
    paper: &'a Paper,
    quote: &'a str,
    points: usize,
    whole: bool,
}

/// The best line of a page about one period. `alone` is false when periods are compared, and
/// then the line itself must name its year.
fn best<'a>(ask: &Ask, paper: &'a Paper, period: &str, alone: bool) -> Option<Passage<'a>> {
    let host = paper.url.domain().unwrap_or_default().replace('.', " ");
    let head = format!("{} {host}", paper.text.title.to_lowercase());
    let dated = |line: &str| period.is_empty() || word(line, period) || alone && word(&head, period);
    let mut found: Option<Passage<'a>> = None;
    for line in paper.text.lines.iter().filter(|line| dated(line)) {
        let Some((points, whole)) = ask.score(line, &head) else {
            continue;
        };
        if found.as_ref().is_none_or(|held| (whole, points) > (held.whole, held.points)) {
            found = Some(Passage { paper, quote: line, points, whole });
        }
    }
    found
}

fn markdown_text(text: &str) -> String {
    let mut escaped = String::new();
    for c in text.chars() {
        if matches!(c, '[' | ']' | '*' | '_' | '<' | '>' | '\\' | '\u{60}' | '|' | '~' | '#') {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    escaped
}

/// A page's address as a Markdown link can hold it.
pub(super) fn address(url: &Url) -> String {
    url.as_str().replace('(', "%28").replace(')', "%29")
}

pub(super) fn link(url: &Url, title: &str, plain: bool) -> String {
    let host = url.domain().unwrap_or_default();
    let title: String = title.chars().take(100).collect();
    let name = if plain {
        title.replace("](", "] (")
    } else {
        markdown_text(&title).replace('(', "\\(").replace(')', "\\)")
    };
    let label = if name.is_empty() {
        host.to_owned()
    } else {
        format!("{name} · {host}")
    };
    if plain {
        return format!("{label}\n{url}");
    }
    format!("[{label}]({})", address(url))
}

/// One line of the list under an answer: the page and its date.
pub(super) fn source(paper: &Paper) -> String {
    let date = paper.text.date().unwrap_or(t("no date"));
    format!("{} · {date}", link(&paper.url, &paper.text.title, false))
}

/// Opens the page at the quoted words. A long quote is named by its first and last words.
fn spot(url: &Url, quote: &str) -> Url {
    let mut url = url.clone();
    let encoded = |words: &[&str]| {
        url::form_urlencoded::byte_serialize(words.join(" ").as_bytes())
            .collect::<String>()
            .replace('+', "%20")
            .replace('-', "%2D")
    };
    let words: Vec<&str> = quote.split_whitespace().collect();
    // Vestra puts the bars between table cells, so the page does not hold them.
    if !words.contains(&"|") {
        let marked = if words.len() > 14 {
            format!("{},{}", encoded(&words[..5]), encoded(&words[words.len() - 5..]))
        } else {
            encoded(&words)
        };
        url.set_fragment(Some(&format!(":~:text={marked}")));
    }
    url
}

pub(super) fn cite(url: &Url, page: &Text, quote: &str, plain: bool) -> String {
    let url = if plain { url.clone() } else { spot(url, quote) };
    let source = link(&url, &page.title, plain);
    let date = page
        .date()
        .map(|day| format!(" · {} {day}", t("Published")))
        .unwrap_or_default();
    let quote = if plain { quote.to_owned() } else { markdown_text(quote) };
    format!("“{quote}”  \n{source}{date}")
}

fn normal(text: &str) -> String {
    words(&text.to_lowercase()).collect::<Vec<_>>().join(" ")
}

/// Numbers with the word that says what they count: "132 meter", "May 15", "Rp 2.650.000".
fn figures(text: &str) -> Vec<(String, String)> {
    let lower = text.to_lowercase();
    let list: Vec<&str> = lower
        .split_whitespace()
        .map(|part| part.trim_matches(|c: char| !c.is_alphanumeric()))
        .collect();
    let unit = |at: Option<usize>| {
        at.and_then(|at| list.get(at))
            .filter(|part| part.len() > 1 && part.chars().all(char::is_alphabetic))
    };
    let mut found = Vec::new();
    for (at, part) in list.iter().enumerate() {
        let number: String = part.chars().filter(char::is_ascii_digit).collect();
        if number.is_empty() || part.contains(char::is_alphabetic) || year(part) {
            continue;
        }
        if let Some(unit) = unit(Some(at + 1)).or_else(|| unit(at.checked_sub(1))) {
            found.push(((*unit).to_owned(), number));
        }
    }
    found
}

/// Two sentences count the same thing and give different numbers.
fn differs(left: &str, right: &str) -> bool {
    let (left, right) = (figures(left), figures(right));
    left.iter().any(|(unit, number)| {
        let same: Vec<_> = right.iter().filter(|(held, _)| held == unit).collect();
        !same.is_empty() && same.iter().all(|(_, held)| held != number)
    })
}

/// The few sentences that answer the question, each with its page. `papers` come best first.
pub(super) fn report(question: &str, papers: &[Paper], plain: bool) -> Result<String, Issue> {
    let question = question.to_lowercase();
    let ask = Ask::new(&question);
    let mut periods: Vec<&str> = words(&question).filter(|word| year(word)).collect();
    periods.dedup();
    let alone = periods.len() < 2;
    if periods.is_empty() {
        periods.push("");
    }
    let mut output = Vec::new();
    let (mut count, mut fresh) = (0, false);
    for period in periods {
        let mut found: Vec<_> = papers
            .iter()
            .enumerate()
            .filter_map(|(at, paper)| {
                let mut found = best(&ask, paper, period, alone)?;
                found.points += 3 * papers.len().saturating_sub(at);
                Some(found)
            })
            .collect();
        // A line that leaves out part of the question only helps when no other line is better.
        if found.iter().any(|passage| passage.whole) {
            found.retain(|passage| passage.whole);
        }
        found.sort_by_key(|passage| std::cmp::Reverse(passage.points));
        let mut used: Vec<Passage> = Vec::new();
        for passage in found {
            if used.len() < 3 && !used.iter().any(|held| normal(held.quote) == normal(passage.quote)) {
                used.push(passage);
            }
        }
        if used.is_empty() {
            if !alone {
                output.push(format!("{period} · {}", t("Could not verify")));
            }
            continue;
        }
        count += used.len();
        fresh |= used.iter().any(|passage| recent(passage.paper.text.date()));
        output.extend(used.iter().map(|p| cite(&p.paper.url, &p.paper.text, p.quote, plain)));
        if used.iter().any(|a| used.iter().any(|b| differs(a.quote, b.quote))) {
            output.push(
                t("The sources disagree. I could not confirm which value applies.").to_owned(),
            );
        }
    }
    if count == 0 {
        return Err(Issue::Irrelevant);
    }
    let claim = &["benar", "hoaks", "hoax", "verify", "true", "claim", "berita", "news"];
    if count == 1 && mentions(&question, claim) {
        output.push(t("I could not find independent confirmation.").to_owned());
    }
    if !fresh && mentions(&question, CURRENT_WORDS) {
        output.push(t("I could not confirm a current value.").to_owned());
    }
    Ok(output.join("\n\n"))
}

fn recent(date: Option<&str>) -> bool {
    date.and_then(|date| NaiveDate::parse_from_str(date, "%Y-%m-%d").ok())
        .is_some_and(|date| (-1..=2).contains(&(Local::now().date_naive() - date).num_days()))
}

/// The start of pages the user linked, for a request that names nothing to look for.
pub(super) fn gist(papers: &[Paper], plain: bool) -> Result<String, Issue> {
    let quotes: Vec<_> = papers
        .iter()
        .filter_map(|paper| {
            let first = || paper.text.lines.iter().find(|line| line.len() >= 60);
            let quote = Some(&paper.text.summary).filter(|text| text.len() >= 40).or_else(first)?;
            let quote: String = quote.chars().take(400).collect();
            Some(cite(&paper.url, &paper.text, &quote, plain))
        })
        .collect();
    if quotes.is_empty() { Err(Issue::Irrelevant) } else { Ok(quotes.join("\n\n")) }
}

#[cfg(test)]
#[path = "evidence_tests.rs"]
mod tests;
