use super::Issue;
use super::evidence::subjects;
use super::intent::mentions;
use super::reading::{Hit, site};
use base64::Engine;
use scraper::{ElementRef, Html, Selector};
use std::io::{self, Read};
use std::net::{IpAddr, SocketAddr, ToSocketAddrs};
use std::time::{Duration, Instant};
use url::Url;

const LIMIT: u64 = 2 * 1024 * 1024;

pub(super) fn public_url(raw: &str) -> Option<Url> {
    // A browser also takes "https:example.com". Everything that looks for addresses in a text
    // goes by "://", so only the full form counts as one.
    if !raw.get(..8)?.eq_ignore_ascii_case("https://") {
        return None;
    }
    let url = Url::parse(raw).ok()?;
    let name = url.domain()?.trim_end_matches('.');
    if url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || !name.contains('.')
        || raw.len() > 2048
        || [
            ".local",
            ".localhost",
            ".internal",
            ".lan",
            ".home",
            ".onion",
        ]
        .iter()
        .any(|s| name.ends_with(s))
    {
        return None;
    }
    Some(url)
}

pub(super) fn public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, c, _] = v4.octets();
            a > 0
                && a < 224
                && !v4.is_private()
                && !v4.is_loopback()
                && !v4.is_link_local()
                && !v4.is_documentation()
                && !matches!(
                    (a, b, c),
                    (100, 64..=127, _) | (192, 0, 0) | (192, 88, 99) | (198, 18..=19, _)
                )
        }
        IpAddr::V6(v6) => {
            let [a, b, ..] = v6.segments();
            (0x2000..=0x3fff).contains(&a)
                && !matches!(
                    (a, b),
                    (0x2001, 0..=0x1ff | 0xdb8) | (0x2002, _) | (0x3fff, 0..=0xfff)
                )
        }
    }
}

/// What the pages of job sites get to know about who asks, so they can turn it away.
pub(super) const NAME: &str = concat!("Mozilla/5.0 (compatible; VestraBot/", env!("CARGO_PKG_VERSION"), "; +https://vstra.id)");

pub(super) fn agent() -> ureq::Agent {
    agent_as("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0 Safari/537.36")
}

pub(super) fn agent_as(name: &str) -> ureq::Agent {
    ureq::AgentBuilder::new().https_only(true).redirects(0).try_proxy_from_env(false)
        // Filter the addresses actually used to connect. A separate DNS preflight can go stale.
        .resolver(|host: &str| -> io::Result<Vec<SocketAddr>> {
            let addrs = host.to_socket_addrs()?.filter(|a| public_ip(a.ip()) && a.port() == 443).collect::<Vec<_>>();
            if addrs.is_empty() {
                return Err(io::Error::from(io::ErrorKind::PermissionDenied));
            }
            Ok(addrs)
        })
        .user_agent(name)
        .build()
}

pub(super) fn fetch(
    agent: &ureq::Agent,
    mut url: Url,
    deadline: Instant,
    cancelled: &impl Fn() -> bool,
) -> Result<(Url, String), Issue> {
    // Tests press the same buttons as users do, and none of them may reach a real site.
    #[cfg(test)]
    if std::env::var_os("VESTRA_PUBLIC_NETWORK").is_none() {
        return Err(Issue::Offline);
    }
    #[cfg(feature = "dev-install")]
    if let Some(folder) = std::env::var_os("VESTRA_WEB_PAGES") {
        return saved(std::path::Path::new(&folder), url, cancelled);
    }
    for _ in 0..4 {
        if cancelled() {
            return Err(Issue::Cancelled);
        }
        let remaining = deadline
            .checked_duration_since(Instant::now())
            .ok_or(Issue::Offline)?;
        let mut request = agent.get(url.as_str());
        // Wikimedia turns away programs that call themselves a browser.
        if url.domain().is_some_and(|host| host.ends_with(".wikipedia.org")) {
            request = request.set("User-Agent", "desktop-search-client/1.0");
        }
        let response = request
            .set("Accept", "text/html,application/xhtml+xml,application/json")
            .set("Cache-Control", "no-cache")
            .timeout(remaining.min(Duration::from_secs(7)))
            .call()
            .map_err(|error| match error {
                ureq::Error::Status(status, _) => Issue::Status(status),
                ureq::Error::Transport(_) => Issue::Offline,
            })?;
        if (300..400).contains(&response.status()) {
            let next = response
                .header("Location")
                .and_then(|loc| url.join(loc).ok())
                .ok_or(Issue::Unreadable)?;
            url = public_url(next.as_str()).ok_or(Issue::Unreadable)?;
            continue;
        }
        if !matches!(
            response.content_type(),
            "text/html" | "application/xhtml+xml" | "application/json" | "text/plain"
        ) {
            return Err(Issue::Unreadable);
        }
        let mut body = Vec::new();
        response
            .into_reader()
            .take(LIMIT + 1)
            .read_to_end(&mut body)
            .map_err(|_| Issue::Unreadable)?;
        if body.len() as u64 > LIMIT {
            return Err(Issue::Unreadable);
        }
        // An older page in another encoding loses a few letters, not all of its text.
        let body = String::from_utf8_lossy(&body).into_owned();
        if body.trim().is_empty() {
            return Err(Issue::Unreadable);
        }
        return Ok((url, body));
    }
    Err(Issue::Unreadable)
}

fn target(url: Url) -> Option<Url> {
    if matches!(url.domain()?, "www.bing.com" | "bing.com") && url.path() == "/ck/a" {
        let (_, value) = url.query_pairs().find(|(key, _)| key == "u")?;
        let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(value.strip_prefix("a1")?)
            .ok()?;
        return public_url(std::str::from_utf8(&bytes).ok()?);
    }
    if url.domain()?.ends_with("duckduckgo.com") && url.path() == "/l/" {
        let (_, value) = url.query_pairs().find(|(key, _)| key == "uddg")?;
        return public_url(&value);
    }
    public_url(url.as_str())
}

/// Plays back pages from a folder, so the window scripts of a Dev build never use the network.
/// Its `pages.json` maps an address without its query to a body, a delay or a problem, and
/// `asked.log` receives every address that would have left this computer.
#[cfg(feature = "dev-install")]
fn saved(
    folder: &std::path::Path,
    url: Url,
    cancelled: &impl Fn() -> bool,
) -> Result<(Url, String), Issue> {
    let log = std::fs::OpenOptions::new().create(true).append(true).open(folder.join("asked.log"));
    if let Ok(mut log) = log {
        io::Write::write_all(&mut log, format!("{url}\n").as_bytes()).ok();
    }
    let file = std::fs::read_to_string(folder.join("pages.json")).map_err(|_| Issue::Offline)?;
    let pages: serde_json::Value = serde_json::from_str(&file).map_err(|_| Issue::Offline)?;
    let address = format!("{}{}", url.domain().unwrap_or_default(), url.path());
    let page = &pages[address.trim_end_matches('/')];
    let until = Instant::now() + Duration::from_millis(page["wait"].as_u64().unwrap_or(0));
    while Instant::now() < until {
        if cancelled() {
            return Err(Issue::Cancelled);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    match (page["body"].as_str(), page["problem"].as_str()) {
        (Some(body), _) => Ok((url, body.to_owned())),
        (None, Some("locked")) => Err(Issue::Locked),
        (None, Some(status)) if status.parse::<u16>().is_ok() => Err(Issue::Status(status.parse().unwrap_or(500))),
        // A site without rules for programs says so with a missing page.
        _ if url.path() == "/robots.txt" => Err(Issue::Status(404)),
        _ => Err(Issue::Offline),
    }
}

/// The search pages in the order they are asked. The next one is only used when the one
/// before refuses, fails or stays silent, so the words reach as few places as possible.
pub(super) fn search_pages(terms: &str) -> Vec<Url> {
    [
        ("VESTRA_DDG_SEARCH_URL", "https://html.duckduckgo.com/html/"),
        ("VESTRA_SEARCH_URL", "https://search.brave.com/search"),
        // Bing often answers a program with pages about one stray word, so it comes late.
        ("VESTRA_BING_SEARCH_URL", "https://www.bing.com/search"),
    ]
    .iter()
    .filter_map(|(env, base)| {
        let endpoint = std::env::var(env).unwrap_or_else(|_| (*base).to_owned());
        let mut url = public_url(&endpoint)?;
        url.query_pairs_mut().append_pair("q", terms);
        if url.domain() == Some("www.bing.com") {
            let (language, country) = if crate::i18n::is_indonesian() {
                ("id-ID", "id")
            } else {
                ("en-US", "us")
            };
            url.query_pairs_mut()
                .append_pair("setlang", language)
                .append_pair("cc", country);
        }
        Some(url)
    })
    .chain(encyclopedia(terms))
    .collect()
}

/// Wikipedia's own search, for facts when every search page refuses. It matches words, so it
/// gets the subject without the question around it.
fn encyclopedia(terms: &str) -> Option<Url> {
    let lower = terms.to_lowercase();
    let subject = subjects(&lower).join(" ");
    let english = ["the", "of", "is", "what", "who", "how", "when", "what's", "who's"];
    let language = if mentions(&lower, &english) { "en" } else { "id" };
    let mut url = Url::parse(&format!("https://{language}.wikipedia.org/w/api.php")).ok()?;
    url.query_pairs_mut()
        .append_pair("action", "query")
        .append_pair("list", "search")
        .append_pair("format", "json")
        .append_pair("srlimit", "5")
        .append_pair("srsearch", &subject);
    (!subject.is_empty()).then_some(url)
}

fn articles(page: &Url, json: &str) -> Result<Vec<Hit>, Issue> {
    let found: serde_json::Value = serde_json::from_str(json).map_err(|_| Issue::Unreadable)?;
    let host = page.domain().unwrap_or_default();
    let hits: Vec<_> = found["query"]["search"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|article| {
            let title = article["title"].as_str()?;
            let mut url = Url::parse(&format!("https://{host}/wiki/")).ok()?;
            url.path_segments_mut().ok()?.pop_if_empty().push(&title.replace(' ', "_"));
            let snippet = Html::parse_fragment(article["snippet"].as_str().unwrap_or_default());
            Some(Hit {
                site: host.to_owned(),
                title: title.to_owned(),
                snippet: said(snippet.root_element()),
                url,
            })
        })
        .collect();
    if hits.is_empty() { Err(Issue::Empty) } else { Ok(hits) }
}

fn said(element: ElementRef<'_>) -> String {
    let text: String = element.text().collect();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The results on a search page. A page that shows a puzzle, or results without their
/// addresses, has refused the request and is told apart from one that found nothing.
pub(super) fn results(page: &Url, html: &str) -> Result<Vec<Hit>, Issue> {
    const FOUND: usize = 12;
    if page.path() == "/w/api.php" {
        return articles(page, html);
    }
    let doc = Html::parse_document(html);
    let select = |selector: &str| Selector::parse(selector).unwrap();
    let blocks = select("[data-type='web'], li.b_algo, .result");
    let snippet = select(".generic-snippet, .snippet-description, .b_caption p, .result__snippet, p");
    let anchors = select("[data-type='web'] a[href], li.b_algo h2 a[href], a.result__a[href]");
    let mut hits: Vec<Hit> = Vec::new();
    for anchor in doc.select(&anchors).take(60) {
        let Some(mut url) = anchor
            .attr("href")
            .and_then(|v| page.join(v).ok())
            .and_then(target)
        else {
            continue;
        };
        // Advertisements and hidden addresses lead back to the search page itself.
        let host = url.domain().unwrap_or_default().to_owned();
        if page.domain().is_some_and(|own| site(own) == site(&host)) {
            continue;
        }
        url.set_fragment(None);
        if hits.iter().any(|held| held.url == url) {
            continue;
        }
        let block = anchor.ancestors().filter_map(ElementRef::wrap).find(|e| blocks.matches(e));
        let text = block.and_then(|block| block.select(&snippet).next()).map(said);
        hits.push(Hit {
            site: host.trim_start_matches("www.").to_owned(),
            title: said(anchor),
            snippet: text.unwrap_or_default(),
            url,
        });
        if hits.len() == FOUND {
            break;
        }
    }
    if !hits.is_empty() {
        return Ok(hits);
    }
    let puzzle = ["captcha", "challenge-form", "anomaly-modal", "unusual traffic"];
    let refused = doc.select(&blocks).next().is_some() || puzzle.iter().any(|mark| html.contains(mark));
    Err(if refused { Issue::Locked } else { Issue::Empty })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_public_https_pages_and_public_addresses_are_eligible() {
        for invalid in [
            "file:///a",
            "https://user:pass@example.com/",
            "http://example.com",
            "https://example.com:9000/",
            "https://127.0.0.1",
            "https://printer.local",
            "https://[::1]",
            "javascript:alert(1)",
            "https:example.com/a",
            "https:/example.com/a",
            "HTTPS:/example.com/a",
        ] {
            assert!(public_url(invalid).is_none(), "{invalid}");
        }
        assert!(public_url("HTTPS://example.com/a").is_some());
        for invalid in [
            "127.0.0.1",
            "10.0.0.1",
            "169.254.169.254",
            "192.168.1.1",
            "100.64.1.1",
            "172.16.1.1",
            "::1",
            "::ffff:10.0.0.1",
            "fc00::1",
            "fe80::123",
            "2001:db8::1",
        ] {
            assert!(!public_ip(invalid.parse().unwrap()), "{invalid}");
        }
        assert!(public_ip("8.8.8.8".parse().unwrap()));
        assert!(public_ip("2606:4700:4700::1111".parse().unwrap()));
    }

    #[test]
    fn wikipedia_answers_as_data() {
        let page = Url::parse("https://id.wikipedia.org/w/api.php").unwrap();
        let json = r#"{"query":{"search":[{"title":"Gubernur Bank Indonesia","snippet":"<span class=\"searchmatch\">Gubernur</span> Bank"}]}}"#;
        let hits = results(&page, json).unwrap();
        assert_eq!(hits[0].url.as_str(), "https://id.wikipedia.org/wiki/Gubernur_Bank_Indonesia");
        assert_eq!(hits[0].snippet, "Gubernur Bank");
        assert_eq!(results(&page, r#"{"query":{"search":[]}}"#).err(), Some(Issue::Empty));
        let asked = encyclopedia("siapa gubernur bank indonesia sekarang").unwrap();
        assert!(asked.as_str().ends_with("srsearch=gubernur+bank+indonesia"), "{asked}");
        assert!(encyclopedia("who invented the web").unwrap().as_str().starts_with("https://en."));
    }

    #[test]
    fn provider_markup_is_used_only_for_safe_destination_urls() {
        let html = r#"<div data-type="web"><a href="https://example.com/a?x=1&amp;y=2">A</a></div>
            <div data-type="web"><a href="javascript:x">Bad</a></div>
            <li class="b_algo"><h2><a href="https://www.bing.com/ck/a?p=x&amp;u=a1aHR0cHM6Ly9leGFtcGxlLmNvbS9h&amp;ntb=1">B</a></h2></li>
            <a class="result__a" href="https://duckduckgo.com/l/?uddg=https%3A%2F%2Fexample.com%2Fa">C</a>"#;
        let brave = Url::parse("https://search.brave.com/search").unwrap();
        let links = results(&brave, html).unwrap();
        assert_eq!(
            links.iter().map(|hit| hit.url.as_str()).collect::<Vec<_>>(),
            ["https://example.com/a?x=1&y=2", "https://example.com/a"]
        );
    }
}
