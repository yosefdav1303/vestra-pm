//! Web search for the Assistant, as the React app does it: only when the question asks for
//! it in so many words, through Brave's result page, with the sources listed under the answer.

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

pub fn search(query: &str) -> Result<Vec<Hit>, String> {
    let base = std::env::var("VESTRA_SEARCH_URL")
        .unwrap_or_else(|_| "https://search.brave.com/search".to_owned());
    let page = ureq::get(&format!("{base}?q={}&source=web", encode(query.trim())))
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
        .map_err(|error| format!("{}: {error}", t("Web search failed")))?;
    Ok(parse(&page))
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
