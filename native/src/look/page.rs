//! Pages on the user's own network, such as the router. Public pages belong to the web reader.
//! Vestra only asks for a page; it never fills in a form, follows a link or presses a button.

use super::{Need, Reach, Shut, computer, window};
use crate::i18n::t;
use scraper::{Html, Node, Selector};
use std::io::{self, Read};
use std::net::{IpAddr, SocketAddr, ToSocketAddrs};
use std::time::Duration;
use url::{Host, Url};

const LIMIT: u64 = 2 * 1024 * 1024;
const PATIENCE: Duration = Duration::from_secs(6);
/// Letters of one page that go to the model.
pub(super) const TEXT: usize = 14_000;

/// An address inside a home or office. The range computers give themselves without a network is
/// left out, because services with keys answer there.
fn inner(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            let [a, b, ..] = ip.octets();
            ip.is_private() || ip.is_loopback() || a == 100 && (64..128).contains(&b)
        }
        IpAddr::V6(ip) => match ip.to_ipv4_mapped() {
            Some(ip) => inner(IpAddr::V4(ip)),
            None => ip.is_loopback() || ip.segments()[0] & 0xfe00 == 0xfc00,
        },
    }
}

fn router(said: &str) -> bool {
    let words = said.to_lowercase();
    ["router", "modem", "gateway", "wifi", "wi-fi", "router wifi", "modem wifi", "my router", "router saya"].contains(&words.trim())
}

fn parse(said: &str) -> Option<Url> {
    let said = said.trim().trim_matches(['"', '\'', '`', '<', '>']).trim_end_matches(['.', ',']);
    let url = if said.contains("://") { Url::parse(said) } else { Url::parse(&format!("http://{said}")) }.ok()?;
    let plain = matches!(url.scheme(), "http" | "https") && url.username().is_empty() && url.password().is_none();
    (plain && url.host().is_some() && !said.contains(char::is_whitespace)).then_some(url)
}

/// Whether the name itself says that it belongs to a home or an office.
fn local(name: &str) -> bool {
    let ends = [".local", ".lan", ".home", ".internal", ".localdomain", ".home.arpa", ".intranet", ".corp"];
    !name.contains('.') || ends.iter().any(|end| name.ends_with(end))
}

/// Whether the page stands on the user's own network. A name with a dot has to be looked up,
/// because an office uses such names for its own pages too.
fn own(url: &Url) -> bool {
    match url.host() {
        Some(Host::Ipv4(ip)) => inner(ip.into()),
        Some(Host::Ipv6(ip)) => inner(ip.into()),
        Some(Host::Domain(name)) => {
            let name = name.trim_end_matches('.');
            if local(name) {
                return true;
            }
            #[cfg(test)]
            probe::LOOKED_UP.lock().unwrap_or_else(|e| e.into_inner()).push(name.to_owned());
            let found = (name, url.port_or_known_default().unwrap_or(80)).to_socket_addrs();
            found.is_ok_and(|found| {
                let found: Vec<_> = found.collect();
                !found.is_empty() && found.iter().all(|address| inner(address.ip()))
            })
        }
        None => false,
    }
}

/// The name in the permission: the host, with its port when that is not the usual one.
pub(super) fn host(url: &Url) -> String {
    let name = url.host_str().unwrap_or_default();
    url.port().map_or_else(|| name.to_owned(), |port| format!("{name}:{port}"))
}

/// Some pages act as soon as they are opened. Such an address is only used when the user typed it.
fn acts(url: &Url) -> bool {
    const WORDS: [&str; 18] = [
        "reboot", "restart", "reset", "restore", "factory", "apply", "save", "delete", "remove", "logout", "logoff", "upgrade",
        "shutdown", "poweroff", "disable", "enable", "disconnect", "clear",
    ];
    let path = url.path().to_lowercase();
    url.query().is_some() || WORDS.iter().any(|word| path.contains(word))
}

fn typed(url: &Url, asked: &str) -> bool {
    let text = url.as_str().trim_end_matches('/').to_lowercase();
    let bare = text.split_once("://").map_or(text.as_str(), |(_, rest)| rest);
    asked.to_lowercase().contains(bare)
}

/// The page that was meant, by its address or as "router".
pub(super) fn address(said: &str, asked: &str) -> Result<Url, String> {
    if router(said) {
        let gateway = computer::gateways().into_iter().next();
        let gateway = gateway.ok_or_else(|| t("No router was found. Check that this computer is on a network.").to_owned())?;
        return Url::parse(&format!("http://{gateway}/")).map_err(|error| error.to_string());
    }
    let url = parse(said).filter(own).ok_or_else(|| t("“{0}” is not a page on your own network.").replace("{0}", said))?;
    if acts(&url) && !typed(&url, asked) {
        return Err(t("This address can change something, so it is only opened when you type it yourself.").to_owned());
    }
    Ok(url)
}

/// The web address that was named, without looking up where it leads.
pub(super) fn named(said: &str) -> Option<String> {
    let mut url = parse(said).filter(|_| !router(said))?;
    if !url.domain().is_some_and(|name| !local(name.trim_end_matches('.'))) {
        return None;
    }
    url.set_scheme("https").ok()?;
    Some(url.into())
}

/// The address of a public page, which the web reader opens instead.
pub(super) fn public(said: &str) -> Option<String> {
    if router(said) {
        return None;
    }
    let mut url = parse(said)?;
    if !url.domain().is_some_and(|name| name.contains('.')) || own(&url) {
        return None;
    }
    url.set_scheme("https").ok()?;
    Some(url.into())
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .redirects(0)
        .try_proxy_from_env(false)
        // The addresses that are really used are checked here, so a name cannot lead outside.
        .resolver(|host: &str| -> io::Result<Vec<SocketAddr>> {
            let found: Vec<_> = host.to_socket_addrs()?.filter(|address| inner(address.ip())).collect();
            if found.is_empty() { Err(io::ErrorKind::PermissionDenied.into()) } else { Ok(found) }
        })
        .timeout(PATIENCE)
        .build()
}

/// The words of one page. A page that wants a sign-in, or that only shows itself in a browser,
/// is read from a window in which the user signs in.
pub(super) fn read(url: &Url, reach: &Reach) -> Result<String, Shut> {
    if let Some(read) = window::text(&host(url)) {
        return read.map_err(Shut::Failed);
    }
    let agent = agent();
    let mut at = url.clone();
    for _ in 0..5 {
        let response = match agent.get(at.as_str()).set("Accept", "text/html,text/plain,application/json").call() {
            Ok(response) => response,
            Err(ureq::Error::Status(401 | 403 | 407, _)) => return Err(Shut::Need(Need::Window(at))),
            Err(ureq::Error::Status(code, _)) => {
                let words = t("{0} answered with error {1}.").replace("{0}", &host(&at));
                return Err(Shut::Failed(words.replace("{1}", &code.to_string())));
            }
            // A device at home signs its own certificate. The browser lets the user decide.
            Err(ureq::Error::Transport(error)) if certificate(&error) => return Err(Shut::Need(Need::Window(at))),
            Err(ureq::Error::Transport(_)) => {
                return Err(Shut::Failed(t("{0} did not answer. Check that this computer is on the same network.").replace("{0}", &host(&at))));
            }
        };
        if (300..400).contains(&response.status()) {
            let next = response.header("Location").and_then(|to| at.join(to).ok());
            let Some(next) = next.filter(|next| matches!(next.scheme(), "http" | "https")) else {
                break;
            };
            if next.host_str() != at.host_str() {
                let place = host(&next);
                if !own(&next) {
                    return Err(Shut::Need(Need::Window(at)));
                }
                if !reach.sites.contains(&place) {
                    return Err(Shut::Need(Need::Site(place)));
                }
            }
            at = next;
            continue;
        }
        let kind = response.content_type().to_owned();
        if !(kind.starts_with("text/") || kind.contains("json") || kind.contains("xml")) {
            return Err(Shut::Failed(t("{0} is not a page with text.").replace("{0}", at.as_str())));
        }
        let mut body = Vec::new();
        response.into_reader().take(LIMIT).read_to_end(&mut body).map_err(|error| Shut::Failed(error.to_string()))?;
        let body = String::from_utf8_lossy(&body);
        if !kind.contains("html") {
            return Ok(told(at.as_str(), "", &body));
        }
        let page = Html::parse_document(&body);
        let text = words(&page);
        if asks_for_sign_in(&page) || text.len() < 80 {
            return Err(Shut::Need(Need::Window(at)));
        }
        return Ok(told(at.as_str(), &title(&page), &text));
    }
    Err(Shut::Failed(t("{0} did not lead to a page.").replace("{0}", &host(url))))
}

fn certificate(error: &ureq::Transport) -> bool {
    let words = error.to_string().to_lowercase();
    ["certificate", "tls", "handshake", "unknownissuer", "notvalidforname"].iter().any(|word| words.contains(word))
}

/// What the model gets of a page.
pub(super) fn told(address: &str, title: &str, text: &str) -> String {
    let safe = super::without_secrets(text);
    let kept: String = safe.chars().take(TEXT).collect();
    let cut = if safe.chars().count() > TEXT { "\n… the page goes on" } else { "" };
    format!("Page {address} {title}\n\n{kept}{cut}")
}

fn asks_for_sign_in(page: &Html) -> bool {
    page.select(&Selector::parse("input[type=password i]").unwrap()).next().is_some()
}

fn title(page: &Html) -> String {
    let found = page.select(&Selector::parse("title").unwrap()).next();
    found.map(|title| title.text().collect::<String>().trim().to_owned()).unwrap_or_default()
}

/// The words of a page in reading order, one line for each block or table row. Menus stay,
/// because they say where something is found.
fn words(page: &Html) -> String {
    const HIDDEN: [&str; 7] = ["script", "style", "noscript", "template", "svg", "head", "option"];
    const BLOCKS: [&str; 24] = [
        "p", "li", "div", "section", "article", "main", "header", "footer", "nav", "h1", "h2", "h3", "h4", "h5", "h6", "td", "th",
        "dt", "dd", "pre", "form", "label", "fieldset", "body",
    ];
    let mut out = String::new();
    let mut last = None;
    for node in page.root_element().descendants() {
        let Node::Text(text) = node.value() else { continue };
        let said = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if said.is_empty() {
            continue;
        }
        let (mut block, mut row, mut hidden) = (None, None, false);
        for above in node.ancestors() {
            let Some(element) = above.value().as_element() else { continue };
            let name = element.name();
            let style = element.attr("style").unwrap_or_default().replace(' ', "").to_lowercase();
            hidden |= HIDDEN.contains(&name) || element.attr("hidden").is_some() || style.contains("display:none");
            if block.is_none() && BLOCKS.contains(&name) {
                block = Some(above.id());
            }
            if row.is_none() && name == "tr" {
                row = Some(above.id());
            }
        }
        if hidden {
            continue;
        }
        out.push_str(match last {
            None => "",
            Some((held, _)) if held == block => " ",
            Some((_, held)) if row.is_some() && held == row => " | ",
            Some(_) => "\n",
        });
        out.push_str(&said);
        last = Some((block, row));
    }
    out
}

#[cfg(test)]
pub(crate) mod probe {
    /// Names that were looked up on the network.
    pub static LOOKED_UP: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

    pub fn inner(address: &str) -> bool {
        super::inner(address.parse().unwrap())
    }

    pub fn words(html: &str) -> String {
        super::words(&super::Html::parse_document(html))
    }
}
