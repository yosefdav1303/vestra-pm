//! Turns a page into its readable lines: sentences, list items and table rows, without menus,
//! banners or scripts.

use super::Issue;
use super::intent::mentions;
use chrono::NaiveDate;
use scraper::{ElementRef, Html, Node, Selector};

#[derive(Default, Debug)]
pub(super) struct Text {
    pub title: String,
    pub published: Option<String>,
    pub updated: Option<String>,
    /// What the page says about itself. Kept apart, because it is often older than the text.
    pub summary: String,
    pub lines: Vec<String>,
}

impl Text {
    /// The newest date the page gives for itself.
    pub fn date(&self) -> Option<&str> {
        self.updated.as_deref().max(self.published.as_deref())
    }
}

const SKIPPED: &[&str] = &[
    "script", "style", "noscript", "template", "nav", "footer", "aside", "svg", "button",
    "select", "iframe", "dialog", "head",
];
const BLOCKS: &[&str] = &[
    "p", "li", "div", "section", "article", "main", "header", "h1", "h2", "h3", "h4", "h5", "h6",
    "table", "tr", "ul", "ol", "dl", "dd", "blockquote", "pre", "figure", "figcaption", "form",
    "details", "summary", "caption", "body",
];
/// Parts of a class or id that name page furniture.
const FURNITURE: &[&str] = &[
    "cookie", "cookies", "consent", "gdpr", "newsletter", "breadcrumb", "breadcrumbs", "navbar",
    "navigation", "sidebar", "related", "share", "sharing", "social", "advert", "ads", "popup",
    "modal", "comments", "footer", "subscribe", "recommended",
];

fn select(selector: &str) -> Selector {
    Selector::parse(selector).unwrap()
}

/// Class names cannot be trusted for a wrapper that holds the page itself.
fn holds_page(element: ElementRef<'_>) -> bool {
    element.select(&select("h1, main, article, p, table")).next().is_some()
}

fn hidden(element: ElementRef<'_>) -> bool {
    let value = element.value();
    let name = value.name();
    if SKIPPED.contains(&name)
        || value.attr("hidden").is_some()
        || value.attr("aria-hidden") == Some("true")
        || value.attr("style").is_some_and(|style| {
            let style = style.replace(' ', "").to_lowercase();
            style.contains("display:none") || style.contains("visibility:hidden")
        })
    {
        return true;
    }
    // Some public offices put their whole page inside one form.
    if name == "form" {
        return !holds_page(element);
    }
    if matches!(
        value.attr("role"),
        Some("navigation" | "banner" | "contentinfo" | "dialog" | "alertdialog" | "search" | "menu")
    ) {
        return true;
    }
    if matches!(name, "html" | "body" | "main" | "article") {
        return false;
    }
    let furniture = [value.attr("class"), value.attr("id")]
        .into_iter()
        .flatten()
        .flat_map(|names| names.split(|c: char| !c.is_alphanumeric()))
        .any(|part| FURNITURE.contains(&part.to_lowercase().as_str()));
    furniture && element.select(&select("h1, main, article")).next().is_none()
}

/// Cuts a paragraph after a sentence, but not inside "Rp. 2.500" or "No. 5".
fn sentences(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut start = 0;
    for (at, mark) in text.match_indices(['.', '?', '!']) {
        let end = at + mark.len();
        let mut after = text[end..].chars();
        if after.next() != Some(' ') {
            continue;
        }
        let starts = after.next().is_some_and(|c| c.is_uppercase() || c.is_numeric() || c == '“' || c == '"');
        let last = text[start..at].rsplit(' ').next().unwrap_or_default();
        let short = last.chars().count() <= 2 && last.chars().any(char::is_alphabetic);
        let title = matches!(last.to_lowercase().as_str(), "prof" | "mrs" | "vol" | "jln" | "sdr");
        if mark == "." && (!starts || short || title) {
            continue;
        }
        found.push(text[start..end].trim().to_owned());
        start = end;
    }
    found.push(text[start..].trim().to_owned());
    found.retain(|part| !part.is_empty());
    found
}

/// Removes reference marks such as [12], which would look like Vestra's own citations.
fn unmarked(text: &str) -> String {
    let mut clean = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        clean.push_str(&rest[..open]);
        let tail = &rest[open + 1..];
        match tail.find(']') {
            Some(end) if end <= 4 && tail[..end].chars().all(char::is_alphanumeric) => {
                rest = &tail[end + 1..];
            }
            _ => {
                clean.push('[');
                rest = tail;
            }
        }
    }
    clean.push_str(rest);
    clean
}

#[derive(Default)]
struct Writer {
    lines: Vec<String>,
    block: String,
    linked: usize,
    in_link: usize,
    row: bool,
}

impl Writer {
    fn text(&mut self, text: &str) {
        if self.in_link > 0 {
            self.linked += text.trim().len();
        }
        self.block.push_str(text);
    }

    fn flush(&mut self) {
        let block = std::mem::take(&mut self.block);
        let linked = std::mem::take(&mut self.linked);
        let text = unmarked(&block).split_whitespace().collect::<Vec<_>>().join(" ");
        let text = text.trim_matches(|c: char| c == '|' || c == ':' || c.is_whitespace());
        // A short line that is only a link is a menu entry.
        if text.is_empty() || !self.row && text.len() < 40 && linked * 5 > text.len() * 4 {
            return;
        }
        if self.row {
            self.lines.push(text.to_owned());
        } else {
            self.lines.extend(sentences(text));
        }
    }
}

fn walk(document: &Html) -> Vec<String> {
    let root = document.root_element();
    let mut out = Writer::default();
    let mut node = *root;
    // Hostile pages can nest deeper than a recursive walk survives.
    'page: loop {
        let element = ElementRef::wrap(node);
        let mut skipped = false;
        if let Node::Text(text) = node.value() {
            out.text(text);
        } else if let Some(element) = element {
            let name = element.value().name();
            skipped = hidden(element);
            if !skipped {
                match name {
                    "a" => out.in_link += 1,
                    "br" => out.text(" "),
                    "td" | "th" => {
                        if !out.block.trim().is_empty() {
                            out.text(" | ");
                        }
                    }
                    // Cells may hold blocks of their own, which stay on the row's line.
                    _ if out.row && name != "tr" && name != "table" => out.text(" "),
                    _ if BLOCKS.contains(&name) => {
                        out.flush();
                        out.row = name == "tr";
                    }
                    "dt" => out.flush(),
                    _ => {}
                }
            }
        }
        if !skipped && let Some(child) = node.first_child() {
            node = child;
            continue;
        }
        loop {
            if let Some(element) = ElementRef::wrap(node).filter(|_| !skipped) {
                match element.value().name() {
                    "a" => out.in_link = out.in_link.saturating_sub(1),
                    "dt" => out.text(": "),
                    "tr" => {
                        out.flush();
                        out.row = false;
                    }
                    name if !out.row && BLOCKS.contains(&name) => out.flush(),
                    _ => {}
                }
            }
            skipped = false;
            if node.id() == root.id() {
                break 'page;
            }
            if let Some(next) = node.next_sibling() {
                node = next;
                break;
            }
            let Some(parent) = node.parent() else {
                break 'page;
            };
            node = parent;
        }
    }
    out.flush();
    out.lines
}

fn day(value: &str) -> Option<String> {
    let day = NaiveDate::parse_from_str(value.trim().get(..10)?, "%Y-%m-%d").ok()?;
    (day >= NaiveDate::from_ymd_opt(1995, 1, 1)?).then(|| day.to_string())
}

/// Dates and a few facts a publisher states for machines, which scripts often hide from readers.
fn stated(document: &Html, page: &mut Text) {
    const FACTS: &[&str] = &["price", "lowPrice", "priceCurrency", "openingHours", "softwareVersion"];
    let mut facts = Vec::new();
    for script in document.select(&select("script[type='application/ld+json']")).take(8) {
        let raw = script.text().collect::<String>();
        let Ok(data) = serde_json::from_str::<serde_json::Value>(raw.trim()) else {
            continue;
        };
        let mut open = vec![&data];
        while let Some(value) = open.pop() {
            match value {
                serde_json::Value::Array(items) => open.extend(items),
                serde_json::Value::Object(fields) => {
                    for (key, value) in fields {
                        let text = value.as_str().map(str::to_owned).or_else(|| value.as_f64().map(|n| n.to_string()));
                        match (key.as_str(), text) {
                            ("datePublished", Some(text)) if page.published.is_none() => page.published = day(&text),
                            ("dateModified", Some(text)) if page.updated.is_none() => page.updated = day(&text),
                            (key, Some(text)) if FACTS.contains(&key) && facts.len() < 12 && text.len() < 80 => {
                                facts.push(format!("{key}: {text}"));
                            }
                            _ => open.push(value),
                        }
                    }
                }
                _ => {}
            }
        }
    }
    if !facts.is_empty() {
        page.lines.push(facts.join(" | "));
    }
}

pub(super) fn read(html: &str) -> Result<Text, Issue> {
    let document = Html::parse_document(html);
    let first = |selector: &str| {
        document
            .select(&select(selector))
            .map(|e| e.text().collect::<String>().split_whitespace().collect::<Vec<_>>().join(" "))
            .find(|s| !s.is_empty())
    };
    let meta = |selector: &str| {
        document
            .select(&select(selector))
            .filter_map(|e| e.attr("content").or_else(|| e.attr("datetime")))
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let mut page = Text {
        title: first("title").or_else(|| first("h1")).unwrap_or_default(),
        published: meta("meta[property='article:published_time'], meta[name='date'], meta[itemprop='datePublished'], meta[name='publishdate'], meta[name='pubdate'], meta[name='content_PublishedDate']")
            .iter().find_map(|value| day(value)),
        updated: meta("meta[property='article:modified_time'], meta[property='og:updated_time'], meta[itemprop='dateModified'], meta[name='last-modified']")
            .iter().find_map(|value| day(value)),
        summary: meta("meta[name='description'], meta[property='og:description']")
            .into_iter().next().unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" "),
        lines: walk(&document),
    };
    stated(&document, &mut page);
    if page.date().is_none() {
        page.published = meta("time[datetime]").iter().find_map(|value| day(value));
    }
    let text = page.lines.join(" ").to_lowercase();
    let gate = &[
        "sign in to continue",
        "log in to continue",
        "subscribe to read",
        "masuk untuk melanjutkan",
        "verify you are human",
        "enable javascript and cookies to continue",
    ];
    // A sign-in box beside a full article does not hide the article.
    let walled = text.len() < 800 && mentions(&text, gate);
    let title = page.title.to_lowercase();
    if walled || mentions(&title, &["captcha", "access denied", "just a moment", "sign in to continue"]) {
        return Err(Issue::Locked);
    }
    Ok(page)
}

/// The parts of a page that matter for `terms`, within `limit` bytes and in reading order.
pub(super) fn focus(page: &Text, terms: &[&str], limit: usize) -> String {
    let mut kept = vec![false; page.lines.len()];
    let mut used = page.summary.len().min(400);
    let mut keep = |at: usize, limit: usize| {
        let Some(line) = page.lines.get(at) else {
            return true;
        };
        if kept[at] {
            return true;
        }
        if used + line.len() + 1 > limit {
            return false;
        }
        used += line.len() + 1;
        kept[at] = true;
        true
    };
    for at in 0..page.lines.len() {
        if !keep(at, limit / 4) {
            break;
        }
    }
    let mut ranked: Vec<_> = page
        .lines
        .iter()
        .enumerate()
        .map(|(at, line)| {
            let line = line.to_lowercase();
            let hits = terms.iter().filter(|term| super::evidence::said(&line, term)).count();
            (hits * 2 + usize::from(hits > 0 && line.chars().any(|c| c.is_ascii_digit())), at)
        })
        .filter(|(score, _)| *score > 0)
        .collect();
    ranked.sort_by_key(|(score, at)| (std::cmp::Reverse(*score), *at));
    for (_, at) in ranked {
        // A heading or a table's first row explains the lines after it.
        for near in [at, at.saturating_sub(1), at + 1, at + 2] {
            keep(near, limit);
        }
    }
    for at in 0..page.lines.len() {
        if !keep(at, limit) {
            break;
        }
    }
    let mut text: String = page.summary.chars().take(300).collect();
    let mut gap = false;
    for (line, kept) in page.lines.iter().zip(&kept) {
        if *kept {
            text.push_str(if gap { "\n…\n" } else { "\n" });
            text.push_str(line);
        }
        gap = !kept;
    }
    // Brackets inside a page could imitate the numbers Vestra gives to pages.
    text.trim().replace('[', "(").replace(']', ")")
}

#[cfg(test)]
#[path = "text_tests.rs"]
mod tests;
