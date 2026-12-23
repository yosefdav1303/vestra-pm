use super::Issue;
use base64::Engine;
use scraper::{Html, Selector};
use std::io::{self, Read};
use std::net::{IpAddr, SocketAddr, ToSocketAddrs};
use std::time::{Duration, Instant};
use url::Url;

const LIMIT: u64 = 2 * 1024 * 1024;

pub(super) fn public_url(raw: &str) -> Option<Url> {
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

pub(super) fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().https_only(true).redirects(0).try_proxy_from_env(false)
        // Filter the addresses actually used to connect. A separate DNS preflight can go stale.
        .resolver(|host: &str| -> io::Result<Vec<SocketAddr>> {
            let addrs = host.to_socket_addrs()?.filter(|a| public_ip(a.ip()) && a.port() == 443).collect::<Vec<_>>();
            if addrs.is_empty() {
                return Err(io::Error::from(io::ErrorKind::PermissionDenied));
            }
            Ok(addrs)
        })
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0 Safari/537.36")
        .build()
}

pub(super) fn fetch(
    agent: &ureq::Agent,
    mut url: Url,
    deadline: Instant,
    cancelled: &impl Fn() -> bool,
) -> Result<(Url, String), Issue> {
    for _ in 0..4 {
        if cancelled() {
            return Err(Issue::Cancelled);
        }
        let remaining = deadline
            .checked_duration_since(Instant::now())
            .ok_or(Issue::Offline)?;
        let response = agent
            .get(url.as_str())
            .set("Accept", "text/html,application/xhtml+xml,application/json")
            .set("Cache-Control", "no-cache")
            .timeout(remaining.min(Duration::from_secs(7)))
            .call()
            .map_err(|error| match error {
                ureq::Error::Status(401 | 403 | 407 | 429 | 451, _) => Issue::Locked,
                ureq::Error::Status(_, _) => Issue::Unreadable,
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
        let mut body = String::new();
        response
            .into_reader()
            .take(LIMIT + 1)
            .read_to_string(&mut body)
            .map_err(|_| Issue::Unreadable)?;
        if body.len() as u64 > LIMIT || body.trim().is_empty() {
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

pub(super) fn candidates(page: &Url, html: &str) -> Vec<Url> {
    let doc = Html::parse_document(html);
    let selector =
        Selector::parse("[data-type='web'] a[href], li.b_algo h2 a[href], a.result__a[href]")
            .unwrap();
    let mut links = Vec::new();
    for anchor in doc.select(&selector).take(32) {
        let Some(mut link) = anchor
            .attr("href")
            .and_then(|v| page.join(v).ok())
            .and_then(target)
        else {
            continue;
        };
        if link.domain() == page.domain() {
            continue;
        }
        link.set_fragment(None);
        if !links.contains(&link) {
            links.push(link);
        }
        if links.len() == 5 {
            break;
        }
    }
    links
}

pub(super) fn search(
    terms: &str,
    read: &impl Fn(Url) -> Result<(Url, String), Issue>,
) -> Result<Vec<Url>, Issue> {
    let mut issue = Issue::Empty;
    for (env, base) in [
        ("VESTRA_DDG_SEARCH_URL", "https://html.duckduckgo.com/html/"),
        ("VESTRA_SEARCH_URL", "https://search.brave.com/search"),
        ("VESTRA_BING_SEARCH_URL", "https://www.bing.com/search"),
    ] {
        let endpoint = std::env::var(env).unwrap_or_else(|_| base.to_owned());
        let Some(mut url) = public_url(&endpoint) else {
            continue;
        };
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
        match read(url) {
            Ok((page, body)) => {
                let found = candidates(&page, &body);
                if !found.is_empty() {
                    return Ok(found);
                }
                if body.contains("captcha") || body.contains("challenge-form") {
                    issue = Issue::Locked;
                }
            }
            Err(Issue::Cancelled) => return Err(Issue::Cancelled),
            Err(error) => issue = error,
        }
    }
    Err(issue)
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
        ] {
            assert!(public_url(invalid).is_none(), "{invalid}");
        }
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
    fn provider_markup_is_used_only_for_safe_destination_urls() {
        let html = r#"<div data-type="web"><a href="https://example.com/a?x=1&amp;y=2">A</a></div>
            <div data-type="web"><a href="javascript:x">Bad</a></div>
            <li class="b_algo"><h2><a href="https://www.bing.com/ck/a?p=x&amp;u=a1aHR0cHM6Ly9leGFtcGxlLmNvbS9h&amp;ntb=1">B</a></h2></li>
            <a class="result__a" href="https://duckduckgo.com/l/?uddg=https%3A%2F%2Fexample.com%2Fa">C</a>"#;
        let links = candidates(
            &Url::parse("https://search.brave.com/search").unwrap(),
            html,
        );
        assert_eq!(
            links.iter().map(Url::as_str).collect::<Vec<_>>(),
            ["https://example.com/a?x=1&y=2", "https://example.com/a"]
        );
    }
}
