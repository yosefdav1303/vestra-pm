//! Web search for the Assistant, as the React app does it: only when the question asks for
//! it in so many words, through Brave's result page, with the sources listed under the answer.

use base64::Engine;

use crate::i18n::t;

const ASKS: [&str; 10] = [
    "web search",
    "search the web",
    "search online",
    "search the internet",
    "internet search",
    "cari di web",
    "cari di internet",
    "cari online",
    "pencarian web",
    "pencarian internet",
];
const MOST: usize = 5;
const AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0 Safari/537.36";
const LIVE_TOPICS: [&str; 17] = [
    "ihsg",
    "idx composite",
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
];
const PRICE_WORDS: [&str; 5] = ["harga", "price", "saham", "stock", "market"];
const CURRENT_WORDS: [&str; 10] = [
    "sekarang",
    "saat ini",
    "hari ini",
    "terkini",
    "current",
    "today",
    "now",
    "latest",
    "live",
    "real-time",
];
const PRIVATE_WORDS: [&str; 19] = [
    "my",
    "saya",
    "aku",
    "task",
    "tasks",
    "tugas",
    "project",
    "proyek",
    "meeting",
    "rapat",
    "note",
    "notes",
    "catatan",
    "document",
    "dokumen",
    "email",
    "password",
    "token",
    "credential",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub title: String,
    pub url: String,
    pub snippet: String,
}

/// True only for an explicit request: a question may hold private details that must not
/// reach a search engine unasked.
pub fn wants(question: &str) -> bool {
    let text = question.to_lowercase();
    ASKS.iter().any(|ask| text.contains(ask))
}

fn word(text: &str, needle: &str) -> bool {
    text.split(|letter: char| !letter.is_alphanumeric())
        .any(|part| part == needle)
}

fn mention(text: &str, needle: &str) -> bool {
    if needle.contains([' ', '-']) {
        text.contains(needle)
    } else {
        word(text, needle)
    }
}

/// True for a clearly public live-data question, such as a market price or current news.
/// Workspace-shaped or credential-shaped questions stay private even when they mention a price.
pub fn wants_current(question: &str) -> bool {
    let text = question.to_lowercase();
    if PRIVATE_WORDS.iter().any(|needle| word(&text, needle))
        || text.contains("api key")
    {
        return false;
    }
    if LIVE_TOPICS.iter().any(|topic| mention(&text, topic)) {
        return true;
    }
    PRICE_WORDS.iter().any(|needle| word(&text, needle))
        && CURRENT_WORDS.iter().any(|current| mention(&text, current))
}

/// The search engine reads public facts better without chat filler and texting shorthand.
pub fn query(question: &str) -> String {
    let parts: Vec<&str> = question.split_whitespace().collect();
    let cleaned: Vec<String> = parts
        .iter()
        .enumerate()
        .filter_map(|(index, part)| {
            let word = part
                .trim_matches(|letter: char| !letter.is_alphanumeric())
                .to_lowercase();
            let vocative = matches!(word.as_str(), "bro" | "masbro") && index == 0;
            let particle = matches!(word.as_str(), "dong" | "dongh" | "kok" | "kog" | "sih")
                || (word == "tolong" && index == 0);
            if vocative || particle {
                return None;
            }
            Some(if word == "brp" {
                "berapa".to_owned()
            } else {
                word
            })
        })
        .collect();
    if cleaned.is_empty() {
        question.trim().to_owned()
    } else {
        cleaned.join(" ")
    }
}

fn encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            b' ' => out.push('+'),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// Text without tags or entities; square brackets become round so a publisher's title
/// cannot smuggle a Markdown link into the answer.
fn plain(html: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for letter in html.chars() {
        match letter {
            '<' => tag = true,
            '>' => tag = false,
            _ if !tag => out.push(letter),
            _ => {}
        }
    }
    let out = out
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#x27;", "'")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
        .replace('[', "(")
        .replace(']', ")");
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What sits inside the first element whose class starts with `class`, up to its `</div>`.
fn inside<'a>(block: &'a str, class: &str) -> Option<&'a str> {
    let from = block.find(&format!("class=\"{class}"))?;
    let rest = &block[from..];
    let open = rest.find('>')? + 1;
    let close = rest[open..].find("</div>")?;
    Some(&rest[open..open + close])
}

fn link(block: &str) -> Option<String> {
    let anchor = &block[block.find("<a")?..];
    let from = anchor.find("href=\"")? + 6;
    let to = anchor[from..].find('"')?;
    let url = anchor[from..from + to].replace("&amp;", "&");
    if url.starts_with('/') {
        return Some(format!("https://search.brave.com{url}"));
    }
    Some(url)
}

/// Brave renders each result server-side in a block marked `data-type="web"`.
pub fn parse(html: &str) -> Vec<Hit> {
    html.split("data-type=\"web\"")
        .skip(1)
        .take(12)
        .filter_map(|block| {
            let url = link(block)?;
            let title = plain(inside(block, "title search-snippet-title")?);
            if title.is_empty() || !url.starts_with("http") {
                return None;
            }
            let snippet = inside(block, "content desktop-default-regular")
                .map(plain)
                .unwrap_or_default();
            Some(Hit {
                title,
                url,
                snippet,
            })
        })
        .take(MOST)
        .collect()
}

fn tag_inside<'a>(block: &'a str, tag: &str) -> Option<&'a str> {
    let from = block.find(&format!("<{tag}"))?;
    let rest = &block[from..];
    let open = rest.find('>')? + 1;
    let close = rest[open..].find(&format!("</{tag}>"))?;
    Some(&rest[open..open + close])
}

/// Bing wraps result targets in a `/ck/a` redirect whose `u` parameter is `a1`
/// followed by unpadded base64url.
fn bing_target(url: &str) -> Option<String> {
    if !url.contains("bing.com/ck/a") {
        return Some(url.to_owned());
    }
    let encoded = url
        .split("u=")
        .nth(1)?
        .split('&')
        .next()?
        .strip_prefix("a1")?;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(encoded)
        .ok()?;
    let target = String::from_utf8(bytes).ok()?;
    target.starts_with("http").then_some(target)
}

fn bing_link(block: &str) -> Option<String> {
    let url = link(block)?;
    bing_target(&url).filter(|url| url.starts_with("http"))
}

/// Bing's server-rendered result cards. This is the fallback when Brave rate-limits
/// or changes its markup, so a live question still has public evidence.
pub fn parse_bing(html: &str) -> Vec<Hit> {
    html.split("<li class=\"b_algo\"")
        .skip(1)
        .take(12)
        .filter_map(|block| {
            let head = tag_inside(block, "h2")?;
            let url = bing_link(head)?;
            let title = plain(head);
            if title.is_empty() {
                return None;
            }
            let snippet = tag_inside(block, "p").map(plain).unwrap_or_default();
            Some(Hit {
                title,
                url,
                snippet,
            })
        })
        .take(MOST)
        .collect()
}

fn fetch(url: &str) -> Result<String, String> {
    ureq::get(url)
        .set("User-Agent", AGENT)
        .set("Accept-Language", "en-US,en;q=0.9")
        .set("Accept", "text/html,application/xhtml+xml")
        .timeout(std::time::Duration::from_secs(15))
        .call()
        .map_err(|error| match error {
            ureq::Error::Status(code, _) => format!("{}: HTTP {code}", t("Web search failed")),
            ureq::Error::Transport(error) => format!("{}: {error}", t("Web search failed")),
        })?
        .into_string()
        .map_err(|error| format!("{}: {error}", t("Web search failed")))
}

pub(super) fn quote_hit(body: &str, url: &str) -> Option<Hit> {
    let data: serde_json::Value = serde_json::from_str(body).ok()?;
    let meta = data["chart"]["result"].as_array()?.first()?["meta"].clone();
    let price = meta["regularMarketPrice"].as_f64()?;
    let change = meta["regularMarketChangePercent"].as_f64().unwrap_or(0.0);
    let currency = meta["currency"].as_str().unwrap_or("");
    let name = meta["longName"]
        .as_str()
        .or_else(|| meta["shortName"].as_str())
        .unwrap_or("Market index");
    let sign = if change >= 0.0 { "+" } else { "" };
    Some(Hit {
        title: format!("{name} live quote"),
        url: url.to_owned(),
        snippet: format!(
            "Latest price {price:.2} {currency} ({sign}{change:.2}%). Day range {:.2}–{:.2}.",
            meta["regularMarketDayLow"].as_f64().unwrap_or(price),
            meta["regularMarketDayHigh"].as_f64().unwrap_or(price)
        ),
    })
}

fn ihsg_hit() -> Option<Hit> {
    let symbol = "%5EJKSE";
    let url = format!("https://query1.finance.yahoo.com/v8/finance/chart/{symbol}");
    let body = ureq::get(&url)
        .set("User-Agent", AGENT)
        .timeout(std::time::Duration::from_secs(8))
        .call()
        .ok()?
        .into_string()
        .ok()?;
    quote_hit(&body, "https://finance.yahoo.com/quote/%5EJKSE")
}

/// Exact public market data beats a scraped result page when the question names IHSG.
fn direct_live_hit(question: &str) -> Option<Hit> {
    let text = question.to_lowercase();
    (text.contains("ihsg")
        || text.contains("idx composite")
        || text.contains("jakarta composite"))
    .then(ihsg_hit)
    .flatten()
}

fn search_brave(query: &str) -> Result<Vec<Hit>, String> {
    let base = std::env::var("VESTRA_SEARCH_URL")
        .unwrap_or_else(|_| "https://search.brave.com/search".to_owned());
    fetch(&format!("{base}?q={}&source=web", encode(query.trim()))).map(|page| parse(&page))
}

fn search_bing(query: &str) -> Result<Vec<Hit>, String> {
    let base = std::env::var("VESTRA_BING_SEARCH_URL")
        .unwrap_or_else(|_| "https://www.bing.com/search".to_owned());
    fetch(&format!(
        "{base}?q={}&ensearch=1&adlt=strict",
        encode(query.trim())
    ))
    .map(|page| parse_bing(&page))
}

pub fn search(question: &str) -> Result<Vec<Hit>, String> {
    let cleaned = query(question);
    if let Some(hit) = direct_live_hit(&cleaned) {
        return Ok(vec![hit]);
    }
    let brave = search_brave(&cleaned);
    if brave.as_ref().is_ok_and(|hits| !hits.is_empty()) {
        return brave;
    }
    let bing = search_bing(&cleaned);
    if bing.as_ref().is_ok_and(|hits| !hits.is_empty()) {
        return bing;
    }
    match (brave, bing) {
        (Err(brave), Err(bing)) => Err(format!("{brave}; Bing: {bing}")),
        (Err(brave), Ok(_)) => Err(brave),
        (Ok(_), Err(bing)) => Err(bing),
        (Ok(_), Ok(_)) => Ok(Vec::new()),
    }
}

/// The results as the provider reads them, ahead of the question.
pub fn context(hits: &[Hit], prompt: &str) -> String {
    if hits.is_empty() {
        return prompt.to_owned();
    }
    let list: Vec<String> = hits
        .iter()
        .enumerate()
        .map(|(index, hit)| {
            let snippet = if hit.snippet.is_empty() {
                "No snippet available."
            } else {
                &hit.snippet
            };
            format!("[{}] {}\n{snippet}\n{}", index + 1, hit.title, hit.url)
        })
        .collect();
    format!("Web search results:\n{}\n\n{prompt}", list.join("\n\n"))
}

/// The answer with its sources listed underneath.
pub fn cited(answer: String, hits: &[Hit]) -> String {
    if hits.is_empty() {
        return answer;
    }
    let list: Vec<String> = hits
        .iter()
        .enumerate()
        .map(|(index, hit)| format!("{}. [{}]({})", index + 1, hit.title, hit.url))
        .collect();
    format!("{answer}\n\n{}:\n{}", t("Answer sources"), list.join("\n"))
}

/// Sources in plain text for surfaces like the Notch that do not render Markdown.
pub fn cited_plain(answer: String, hits: &[Hit]) -> String {
    if hits.is_empty() {
        return answer;
    }
    let list: Vec<String> = hits
        .iter()
        .enumerate()
        .map(|(index, hit)| format!("{}. {} — {}", index + 1, hit.title, hit.url))
        .collect();
    format!("{answer}\n\n{}:\n{}", t("Answer sources"), list.join("\n"))
}
