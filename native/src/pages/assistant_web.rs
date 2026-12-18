//! Web search for the Assistant and the Notch's quick answers, through Brave's result page,
//! with the sources listed under the answer.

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
const CURRENT: [&str; 8] = [
    "current", "latest", "now", "today", "sekarang", "terbaru", "terkini", "hari ini",
];
const PUBLIC_FACTS: [&str; 18] = [
    "stock",
    "share price",
    "market",
    "news",
    "crypto",
    "bitcoin",
    "gold",
    "exchange rate",
    "oil price",
    "saham",
    "ihsg",
    "berita",
    "kurs",
    "emas",
    "bensin",
    "bbm",
    "minyak",
    "kripto",
];
const MOST: usize = 5;
const AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0 Safari/537.36";

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub title: String,
    pub url: String,
    pub snippet: String,
}

fn mentions(text: &str, phrase: &str) -> bool {
    if phrase.contains(' ') {
        return text.contains(phrase);
    }
    text.split(|letter: char| !letter.is_alphanumeric())
        .any(|word| word == phrase)
}

/// True for an explicit request or an obviously public current fact, such as a stock price.
/// Broader questions still go only to the provider because they may hold private details.
pub fn wants(question: &str) -> bool {
    let text = question.to_lowercase();
    ASKS.iter().any(|ask| text.contains(ask))
        || (CURRENT.iter().any(|word| mentions(&text, word))
            && PUBLIC_FACTS.iter().any(|topic| mentions(&text, topic)))
}

/// The search engine reads public facts better without chat filler and texting shorthand.
pub fn query(question: &str) -> String {
    let cleaned: Vec<String> = question
        .split_whitespace()
        .filter_map(|word| {
            let word = word
                .trim_matches(|letter: char| !letter.is_alphanumeric())
                .to_lowercase();
            if matches!(
                word.as_str(),
                "bro" | "masbro" | "dong" | "dongh" | "kok" | "kog" | "sih" | "tolong"
            ) {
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

pub fn search(question: &str) -> Result<Vec<Hit>, String> {
    let base = std::env::var("VESTRA_SEARCH_URL")
        .unwrap_or_else(|_| "https://search.brave.com/search".to_owned());
    let page = ureq::get(&format!("{base}?q={}&source=web", encode(&query(question))))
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

/// Sources as plain lines for surfaces such as the Notch that do not render Markdown.
pub fn plain_cited(answer: String, hits: &[Hit]) -> String {
    if hits.is_empty() {
        return answer;
    }
    let list: Vec<String> = hits
        .iter()
        .enumerate()
        .map(|(index, hit)| format!("{}. {}\n{}", index + 1, hit.title, hit.url))
        .collect();
    format!("{answer}\n\n{}:\n{}", t("Answer sources"), list.join("\n"))
}
