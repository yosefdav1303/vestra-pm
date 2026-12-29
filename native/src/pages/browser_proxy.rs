//! The dedicated browser's only network path. Grants are exact origins, not URL prefixes.
//! Resolve once before granting and connect to that address, including after redirects.
use std::{
    collections::HashMap,
    io::{self, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};
use url::{Host, Url};

const WAIT: Duration = Duration::from_secs(12);
const MAX_HEADER: usize = 32 * 1024;
const MAX_ACTIVE: usize = 32;

#[derive(Clone)]
pub(super) struct Grant {
    pub(super) origin: String,
    pub(super) addr: SocketAddr,
}
pub(super) fn url(raw: &str) -> Result<Url, &'static str> {
    if raw.len() > 2048 || raw.bytes().any(|b| b.is_ascii_control()) {
        return Err("Invalid browser address.");
    }
    let parsed = Url::parse(raw).map_err(|_| "Enter a full HTTP or HTTPS address.")?;
    if !matches!(parsed.scheme(), "http" | "https")
        || parsed.host().is_none()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || matches!(parsed.host(), Some(Host::Ipv6(_)))
    {
        return Err("Only HTTP(S) addresses without credentials are supported.");
    }
    let sensitive_key = |key: &str| {
        let key = key.to_ascii_lowercase();
        [
            "password",
            "passwd",
            "token",
            "secret",
            "credential",
            "api_key",
            "apikey",
            "auth",
            "code",
            "session",
        ]
        .iter()
        .any(|word| key.contains(word))
    };
    if parsed.query_pairs().any(|(key, _)| sensitive_key(&key))
        || parsed.fragment().is_some_and(|fragment| {
            // OAuth can put credentials in URL fragments instead of queries.
            fragment.contains('=')
                && url::form_urlencoded::parse(fragment.as_bytes())
                    .any(|(key, _)| sensitive_key(&key))
        })
    {
        return Err("Do not put sign-in credentials or tokens in browser commands.");
    }
    if parsed.host_str().is_some_and(|h| h.ends_with('.')) {
        return Err("Browser addresses with a trailing dot are not supported.");
    }
    Ok(parsed)
}
pub(super) fn origin(url: &Url) -> String {
    url.origin().ascii_serialization()
}
fn private(ip: Ipv4Addr) -> bool {
    ip.is_private()
}
fn public(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    !private(ip)
        && !ip.is_loopback()
        && !ip.is_link_local()
        && !ip.is_multicast()
        && !ip.is_unspecified()
        && a != 0
        && a < 224
        && !(a == 100 && (64..=127).contains(&b))
        && !(a == 192 && b == 0)
        && !(a == 192 && b == 88 && c == 99)
        && !(a == 198 && ((b == 18 || b == 19) || (b == 51 && c == 100)))
        && !(a == 203 && b == 0 && c == 113)
}
pub(super) fn local_requested(u: &Url) -> bool {
    matches!(u.host(), Some(Host::Ipv4(ip)) if private(ip))
}
pub(super) fn resolve(u: &Url, allow_private: bool) -> Result<Grant, &'static str> {
    let host = u.host_str().ok_or("Invalid host.")?;
    let port = u.port_or_known_default().ok_or("Invalid port.")?;
    if port == 0 {
        return Err("Invalid port.");
    }
    let addrs: Vec<_> = (host, port)
        .to_socket_addrs()
        .map_err(|_| "Could not resolve this browser address.")?
        .collect();
    let allowed = |addr: &SocketAddr| match addr {
        SocketAddr::V4(v4) => {
            public(*v4.ip()) || (allow_private && local_requested(u) && private(*v4.ip()))
        }
        _ => false,
    };
    // Reject mixed public/private IPv4 answers. Ignore IPv6 because this MVP pins only IPv4.
    if addrs.iter().any(|addr| addr.is_ipv4() && !allowed(addr)) {
        return Err(
            "Local or reserved destinations are blocked. An exact private IPv4 address requires confirmation.",
        );
    }
    let addr = addrs
        .into_iter()
        .find(allowed)
        .ok_or("No permitted IPv4 address found.")?;
    Ok(Grant {
        origin: origin(u),
        addr,
    })
}

pub(super) struct Proxy {
    pub(super) port: u16,
    allowed: Arc<Mutex<HashMap<String, SocketAddr>>>,
    stop: Arc<AtomicBool>,
    clients: Arc<Mutex<HashMap<usize, TcpStream>>>,
}
fn close_clients(clients: &Mutex<HashMap<usize, TcpStream>>) {
    if let Ok(mut entries) = clients.lock() {
        for (_, socket) in entries.drain() {
            let _ = socket.shutdown(std::net::Shutdown::Both);
        }
    }
}
impl Proxy {
    #[cfg(test)]
    pub(super) fn start() -> io::Result<Self> {
        Self::start_with_cancel(Arc::new(AtomicBool::new(false)))
    }
    pub(super) fn start_with_cancel(stop: Arc<AtomicBool>) -> io::Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let port = listener.local_addr()?.port();
        listener.set_nonblocking(true)?;
        let allowed = Arc::new(Mutex::new(HashMap::new()));
        let clients = Arc::new(Mutex::new(HashMap::<usize, TcpStream>::new()));
        let (rules, halt, sockets) = (allowed.clone(), stop.clone(), clients.clone());
        thread::spawn(move || {
            let mut next_id = 0usize;
            while !halt.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut sock, _)) => {
                        let Ok(tracked) = sock.try_clone() else {
                            continue;
                        };
                        let Ok(mut entries) = sockets.lock() else {
                            break;
                        };
                        if halt.load(Ordering::Relaxed) || entries.len() >= MAX_ACTIVE {
                            drop(entries);
                            let _ = deny(&mut sock);
                            continue;
                        }
                        let id = next_id;
                        next_id = next_id.wrapping_add(1);
                        entries.insert(id, tracked);
                        drop(entries);
                        let (rules, sockets) = (rules.clone(), sockets.clone());
                        thread::spawn(move || {
                            let _ = connect(sock, &rules);
                            if let Ok(mut entries) = sockets.lock() {
                                entries.remove(&id);
                            }
                        });
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(20))
                    }
                    Err(_) => break,
                }
            }
            // Revoke existing sockets even if CDP is waiting for a response.
            close_clients(&sockets);
        });
        Ok(Self {
            port,
            allowed,
            stop,
            clients,
        })
    }
    pub(super) fn permit(&self, grant: Grant) {
        if let Ok(mut map) = self.allowed.lock() {
            map.insert(grant.origin, grant.addr);
        }
    }
    pub(super) fn has(&self, u: &Url) -> bool {
        self.allowed
            .lock()
            .is_ok_and(|map| map.contains_key(&origin(u)))
    }
}
impl Drop for Proxy {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        close_clients(&self.clients);
        if let Ok(mut map) = self.allowed.lock() {
            map.clear();
        }
    }
}
fn deny(sock: &mut TcpStream) -> io::Result<()> {
    sock.write_all(b"HTTP/1.1 403 Forbidden\r\nConnection: close\r\nContent-Length: 0\r\n\r\n")
}
fn header(sock: &mut TcpStream) -> io::Result<String> {
    let mut bytes = Vec::new();
    // No bytes past the header are consumed. This also bounds header memory.
    while bytes.len() < MAX_HEADER {
        let mut b = [0u8; 1];
        sock.read_exact(&mut b)?;
        bytes.push(b[0]);
        if bytes.ends_with(b"\r\n\r\n") {
            return String::from_utf8(bytes).map_err(|_| io::ErrorKind::InvalidData.into());
        }
    }
    Err(io::ErrorKind::InvalidData.into())
}
fn requested(method: &str, target: &str) -> Option<Url> {
    if method == "CONNECT" {
        let u = url(&format!("https://{target}/")).ok()?;
        if u.path() != "/" || u.query().is_some() || u.fragment().is_some() {
            return None;
        }
        // A tunnel is a host and explicit port only.
        if target != format!("{}:{}", u.host_str()?, u.port_or_known_default()?) {
            return None;
        }
        Some(u)
    } else {
        let u = url(target).ok()?;
        (u.scheme() == "http" && matches!(method, "GET" | "HEAD" | "POST")).then_some(u)
    }
}
fn connect(mut client: TcpStream, allowed: &Mutex<HashMap<String, SocketAddr>>) -> io::Result<()> {
    client.set_read_timeout(Some(WAIT))?;
    client.set_write_timeout(Some(WAIT))?;
    let head = header(&mut client)?;
    let mut lines = head.split("\r\n");
    let Some(first) = lines.next() else {
        return deny(&mut client);
    };
    let mut request = first.split_whitespace();
    let (Some(method), Some(target), Some(version)) =
        (request.next(), request.next(), request.next())
    else {
        return deny(&mut client);
    };
    if !matches!(version, "HTTP/1.0" | "HTTP/1.1") || request.next().is_some() {
        return deny(&mut client);
    }
    let Some(u) = requested(method, target) else {
        return deny(&mut client);
    };
    let addr = allowed
        .lock()
        .ok()
        .and_then(|m| m.get(&origin(&u)).copied());
    let Some(addr) = addr else {
        return deny(&mut client);
    };
    let mut upstream = TcpStream::connect_timeout(&addr, WAIT)?;
    upstream.set_read_timeout(Some(WAIT))?;
    upstream.set_write_timeout(Some(WAIT))?;
    if method == "CONNECT" {
        client.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")?;
        let (mut from, mut to) = (client.try_clone()?, upstream.try_clone()?);
        let forward = thread::spawn(move || {
            let _ = io::copy(&mut from, &mut to);
            let _ = to.shutdown(std::net::Shutdown::Write);
        });
        let _ = io::copy(&mut upstream, &mut client);
        let _ = client.shutdown(std::net::Shutdown::Both);
        let _ = upstream.shutdown(std::net::Shutdown::Both);
        let _ = forward.join();
        return Ok(());
    }
    // Forward only one HTTP request. Never let a second absolute-form request ride
    // an open upstream connection. Reject ambiguous/chunked request bodies.
    let mut body = 0usize;
    let mut content_length = false;
    let mut path = u.path().to_owned();
    if let Some(query) = u.query() {
        path.push('?');
        path.push_str(query);
    }
    let mut outgoing = format!(
        "{method} {path} HTTP/1.1\r\nHost: {}:{}\r\nConnection: close\r\n",
        u.host_str().unwrap_or_default(),
        u.port_or_known_default().unwrap_or(80)
    );
    for line in lines.filter(|l| !l.is_empty()) {
        let Some((name, value)) = line.split_once(':') else {
            return deny(&mut client);
        };
        if !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
            return deny(&mut client);
        }
        let lower = name.to_ascii_lowercase();
        if lower == "transfer-encoding" || lower == "upgrade" || lower == "expect" {
            return deny(&mut client);
        }
        if lower == "content-length" {
            if content_length {
                return deny(&mut client);
            }
            let Ok(n) = value.trim().parse::<usize>() else {
                return deny(&mut client);
            };
            if n > 1024 * 1024 {
                return deny(&mut client);
            }
            body = n;
            content_length = true;
        }
        if matches!(
            lower.as_str(),
            "host"
                | "connection"
                | "proxy-connection"
                | "keep-alive"
                | "proxy-authorization"
                | "te"
                | "trailer"
        ) {
            continue;
        }
        if value.bytes().any(|b| b.is_ascii_control() && b != b'\t') {
            return deny(&mut client);
        }
        outgoing.push_str(line);
        outgoing.push_str("\r\n");
    }
    outgoing.push_str("\r\n");
    upstream.write_all(outgoing.as_bytes())?;
    if body > 0 {
        if io::copy(
            &mut Read::by_ref(&mut client).take(body as u64),
            &mut upstream,
        )? != body as u64
        {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
    }
    let _ = io::copy(&mut upstream, &mut client);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restrictive_addresses() {
        for bad in [
            "file:///a",
            "data:text/html,x",
            "javascript:alert(1)",
            "http://u:p@example.com",
            "http://[::1]",
            "http://x./",
            "https://example.test/?access_token=synthetic",
            "https://example.test/#access_token=synthetic",
            "https://example.test/#%74oken=synthetic",
        ] {
            assert!(url(bad).is_err(), "{bad}");
        }
        for bad in [
            "http://127.0.0.1",
            "http://169.254.169.254",
            "http://10.0.0.1",
            "http://100.64.0.1",
            "http://192.0.2.1",
        ] {
            assert!(resolve(&url(bad).unwrap(), false).is_err(), "{bad}");
        }
        assert!(url("https://example.test/#about").is_ok());
        assert!(resolve(&url("http://192.168.0.1").unwrap(), true).is_ok());
        assert!(resolve(&url("http://127.0.0.1").unwrap(), true).is_err());
    }
    #[test]
    fn cancelling_session_closes_in_flight_proxy_socket() {
        let fixture = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = fixture.local_addr().unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        let proxy = Proxy::start_with_cancel(cancel.clone()).unwrap();
        let allowed = format!("http://synthetic.test:{}", addr.port());
        proxy.permit(Grant {
            origin: allowed.clone(),
            addr,
        });
        let (ready, wait) = std::sync::mpsc::channel();
        let (finish, done) = std::sync::mpsc::channel();
        let serve = thread::spawn(move || {
            let (mut stream, _) = fixture.accept().unwrap();
            assert!(
                header(&mut stream)
                    .unwrap()
                    .starts_with("GET /slow HTTP/1.1")
            );
            ready.send(()).unwrap();
            let _ = done.recv_timeout(Duration::from_secs(5));
        });
        let mut client = TcpStream::connect(("127.0.0.1", proxy.port)).unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        write!(
            client,
            "GET {allowed}/slow HTTP/1.1\r\nHost: ignore.test\r\n\r\n"
        )
        .unwrap();
        wait.recv_timeout(Duration::from_secs(3)).unwrap();
        cancel.store(true, Ordering::Relaxed);
        let mut one = [0u8; 1];
        let result = client.read(&mut one);
        finish.send(()).unwrap();
        serve.join().unwrap();
        match result {
            Ok(0) => {}
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::ConnectionReset
                        | io::ErrorKind::ConnectionAborted
                        | io::ErrorKind::BrokenPipe
                ) => {}
            got => panic!("cancelled client socket should close: {got:?}"),
        }
    }
    #[test]
    fn proxy_denies_other_origins_and_pins_fixture() {
        let fixture = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = fixture.local_addr().unwrap();
        let proxy = Proxy::start().unwrap();
        let allowed = format!("http://synthetic.test:{}", addr.port());
        proxy.permit(Grant {
            origin: allowed.clone(),
            addr,
        });
        let serve = thread::spawn(move || {
            let (mut stream, _) = fixture.accept().unwrap();
            let h = header(&mut stream).unwrap();
            assert!(h.starts_with("GET /form HTTP/1.1"));
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nOK")
                .unwrap();
        });
        let req = |target: &str| {
            let mut s = TcpStream::connect(("127.0.0.1", proxy.port)).unwrap();
            s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
            write!(s, "GET {target} HTTP/1.1\r\nHost: ignore.test\r\n\r\n").unwrap();
            let mut out = String::new();
            s.read_to_string(&mut out).unwrap();
            out
        };
        assert!(req("http://unexpected.test/").contains("403"));
        assert!(req(&format!("{allowed}/form")).ends_with("OK"));
        serve.join().unwrap();
    }
}
