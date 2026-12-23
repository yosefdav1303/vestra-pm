//! Search providers supply links. Only the publisher's page or dated data can supply evidence.

use crate::i18n::t;
use chrono::{DateTime, Local, Utc};
use std::time::{Duration, Instant};
use url::Url;

#[path = "assistant_web/evidence.rs"]
mod evidence;
#[path = "assistant_web/network.rs"]
mod network;
#[path = "assistant_web/watch.rs"]
mod watch;
#[cfg(test)]
pub(super) use watch::observe_deadline;
pub use watch::{deadline, watch_url};

const ASKS: &[&str] = &[
    "web search",
    "search the web",
    "search online",
    "search the internet",
    "internet search",
    "check the web",
    "check online",
    "look up online",
    "cari di web",
    "carikan di web",
    "cek di web",
    "periksa di web",
    "cari di internet",
    "cek di internet",
    "cari online",
    "cek online",
    "pencarian web",
    "pencarian internet",
];
const CURRENT_WORDS: &[&str] = &[
    "sekarang",
    "saat ini",
    "hari ini",
    "terkini",
    "terbaru",
    "current",
    "today",
    "now",
    "latest",
    "live",
    "real-time",
];

fn word(text: &str, needle: &str) -> bool {
    text.split(|letter: char| !letter.is_alphanumeric())
        .any(|part| part == needle)
}

fn mentions(text: &str, terms: &[&str]) -> bool {
    terms.iter().any(|term| {
        if term.contains([' ', '-', '\'']) {
            text.contains(term)
        } else {
            word(text, term)
        }
    })
}

pub fn local_only(question: &str) -> bool {
    let lower = question.to_lowercase().replace('’', "'");
    let text = lower.split_whitespace().collect::<Vec<_>>().join(" ");
    mentions(
        &text,
        &[
            "lokal saja",
            "lokal aja",
            "hanya lokal",
            "local only",
            "only locally",
            "offline",
            "workspace only",
            "my notes only",
            "catatanku saja",
            "catatanku aja",
            "catatan saja",
            "hanya di catatan",
            "hanya di workspace",
        ],
    ) || (mentions(&text, &["internet", "web", "online", "browser", "cloud"])
        && mentions(
            &text,
            &[
                "jangan",
                "tanpa",
                "tidak usah",
                "tidak perlu",
                "nggak usah",
                "no",
                "not",
                "don't",
                "never",
                "without",
            ],
        ))
}

pub fn wants(question: &str) -> bool {
    !local_only(question) && mentions(&question.to_lowercase(), ASKS)
}

pub fn sensitive(question: &str) -> bool {
    let text = question.to_lowercase();
    text.contains(['@', '\\', '\n', '\r'])
        || text.contains("://")
            && !text.split_whitespace().all(|s| {
                !s.contains("://")
                    || network::public_url(s)
                        .is_some_and(|u| u.query().is_none() && u.fragment().is_none())
            })
        || mentions(
            &text,
            &[
                "my",
                "our",
                "mine",
                "saya",
                "aku",
                "kami",
                "kita",
                "task",
                "tasks",
                "tugas",
                "tugasku",
                "workspace",
                "project",
                "projects",
                "proyek",
                "proyekku",
                "meeting",
                "rapat",
                "note",
                "notes",
                "catatan",
                "catatanku",
                "document",
                "dokumen",
                "attachment",
                "lampiran",
                "password",
                "token",
                "credentials",
                "credential",
                "api key",
                "api_key",
                "rahasia",
                "private",
                "internal",
                "client",
                "klien",
                "email",
                "kata sandi",
                "invoice",
                "pdf",
                "file",
                "berkas",
            ],
        )
        || text.split_whitespace().any(|s| {
            s.starts_with("sk-")
                || s.contains('=')
                || s.chars().filter(char::is_ascii_digit).count() > 8
                || s.len() >= 32 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
}

pub fn wants_current(question: &str) -> bool {
    if local_only(question) || sensitive(question) {
        return false;
    }
    let text = question.to_lowercase();
    mentions(
        &text,
        &[
            "ihsg",
            "idx composite",
            "jakarta composite",
            "stock price",
            "share price",
            "harga saham",
            "harga emas",
            "gold price",
            "bitcoin",
            "crypto",
            "exchange rate",
            "kurs",
            "berita terkini",
            "latest news",
            "breaking news",
            "market cap",
            "pasar saham",
            "stock market",
            "berita terbaru",
        ],
    ) || mentions(&text, CURRENT_WORDS)
        && mentions(
            &text,
            &[
                "harga",
                "price",
                "saham",
                "stock",
                "market",
                "version",
                "versi",
                "release",
                "rilis",
                "news",
                "berita",
                "tarif",
                "rate",
                "inflasi",
                "inflation",
            ],
        )
}

/// Strip the control phrase while keeping product names, version numbers and URL path case.
pub fn query(question: &str) -> String {
    let mut rest = question.trim();
    for _ in 0..3 {
        let lower = rest.to_ascii_lowercase();
        let Some(prefix) = ASKS
            .iter()
            .chain(["tolong", "please", "bro", "masbro", "for"].iter())
            .find(|p| {
                lower
                    .strip_prefix(**p)
                    .is_some_and(|s| !s.starts_with(char::is_alphanumeric))
            })
        else {
            break;
        };
        rest = rest[prefix.len()..]
            .trim_start_matches(|c: char| c.is_whitespace() || ",:;-".contains(c));
    }
    rest.split_whitespace()
        .filter_map(|part| {
            match part
                .trim_end_matches(['?', '!', ','])
                .to_lowercase()
                .as_str()
            {
                "dong" | "dongh" | "kok" | "kog" | "sih" => None,
                "brp" => Some("berapa"),
                _ => Some(part.trim_end_matches(['?', '!'])),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Issue {
    Offline,
    Locked,
    Unreadable,
    Empty,
    Irrelevant,
    Private,
    Cancelled,
}

impl Issue {
    fn message(self) -> &'static str {
        match self {
            Self::Offline => t("Could not reach the source. Check your connection and try again."),
            Self::Locked => t("The source restricted access. Try another public link."),
            Self::Unreadable => t("Could not read the source. Try another public link."),
            Self::Empty => t("No web results found. Try different terms or provide a public link."),
            Self::Irrelevant => {
                t("The pages did not confirm this. Try a more specific question or a public link.")
            }
            Self::Private => t("Use only public terms or a public link. Nothing was sent."),
            Self::Cancelled => t("Search stopped."),
        }
    }
}

pub fn verified(question: &str) -> Result<String, String> {
    verified_with(question, || false)
}

pub fn verified_with(question: &str, cancelled: impl Fn() -> bool) -> Result<String, String> {
    run(question, cancelled, false)
}

pub fn verified_plain(question: &str) -> Result<String, String> {
    run(question, || false, true)
}

fn run(question: &str, cancelled: impl Fn() -> bool, plain: bool) -> Result<String, String> {
    let agent = network::agent();
    let deadline = Instant::now() + Duration::from_secs(30);
    verify_using(
        question,
        |url| {
            if cancelled() {
                return Err(Issue::Cancelled);
            }
            let page = network::fetch(&agent, url, deadline, &cancelled)?;
            if cancelled() {
                return Err(Issue::Cancelled);
            }
            Ok(page)
        },
        plain,
    )
    .map_err(|issue| issue.message().to_owned())
}

fn market_quote(url: Url, body: &str, plain: bool) -> Result<String, Issue> {
    let data: serde_json::Value = serde_json::from_str(body).map_err(|_| Issue::Unreadable)?;
    let meta = &data["chart"]["result"][0]["meta"];
    if meta["symbol"].as_str() != Some("^JKSE") {
        return Err(Issue::Unreadable);
    }
    let price = meta["regularMarketPrice"]
        .as_f64()
        .ok_or(Issue::Unreadable)?;
    let observed = meta["regularMarketTime"]
        .as_i64()
        .and_then(|time| DateTime::from_timestamp(time, 0))
        .filter(|time| *time <= Utc::now())
        .ok_or(Issue::Unreadable)?;
    let wib = chrono::FixedOffset::east_opt(7 * 3600).unwrap();
    let mut text = format!("IHSG · {price:.2}");
    if let Some(currency) = meta["currency"]
        .as_str()
        .filter(|s| s.len() == 3 && s.chars().all(|c| c.is_ascii_uppercase()))
    {
        text.push_str(&format!(" {currency}"));
    }
    if let Some(change) = meta["regularMarketChangePercent"].as_f64() {
        text.push_str(&format!(" ({change:+.2}%)"));
    } else {
        text.push_str(&format!(" · {}", t("Change unavailable")));
    }
    let time = observed.with_timezone(&wib).format("%Y-%m-%d %H:%M WIB");
    let source = evidence::link(&url, "Yahoo Finance", plain);
    let mut answer = format!("{text} · {time}  \n{source}");
    if observed.with_timezone(&wib).date_naive() != Utc::now().with_timezone(&wib).date_naive() {
        answer.push_str(&format!(
            "\n\n{}",
            t("I could not confirm a current value.")
        ));
    }
    Ok(answer)
}

pub(super) fn verify_using(
    question: &str,
    read: impl Fn(Url) -> Result<(Url, String), Issue>,
    plain: bool,
) -> Result<String, Issue> {
    let terms = query(question);
    if terms.is_empty() || terms.len() > 400 || local_only(question) || sensitive(question) {
        return Err(Issue::Private);
    }
    let lower = terms.to_lowercase();
    let has_quote = mentions(&lower, &["ihsg", "idx composite", "jakarta composite"])
        && !mentions(
            &lower,
            &[
                "history",
                "historical",
                "tahun",
                "sejarah",
                "berita",
                "news",
                "compare",
                "bandingkan",
                "why",
                "mengapa",
                "kenapa",
            ],
        )
        && !lower
            .split_whitespace()
            .any(|w| w.parse::<u16>().is_ok_and(|n| (1900..=2100).contains(&n)))
        && !lower.contains("://");
    let answer = if has_quote {
        let url = Url::parse("https://query1.finance.yahoo.com/v8/finance/chart/%5EJKSE").unwrap();
        let (url, body) = read(url)?;
        market_quote(url, &body, plain)?
    } else {
        let targets: Vec<_> = terms
            .split_whitespace()
            .filter_map(network::public_url)
            .take(5)
            .collect();
        let words = terms
            .split_whitespace()
            .filter(|word| !word.contains("://"))
            .collect::<Vec<_>>()
            .join(" ");
        let sources = if targets.is_empty() {
            network::search(&words, &read)?
        } else {
            targets
        };
        evidence::report(&words, sources, &read, plain)?
    };
    Ok(format!(
        "{answer}\n\n{} · {}",
        t("Checked"),
        Local::now().format("%Y-%m-%d %H:%M %:z")
    ))
}
