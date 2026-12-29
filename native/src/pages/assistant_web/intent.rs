//! Decides what may be searched. Three questions, answered from the words alone: does this
//! need the web, is it about the user's own work, and does it hold anything private.

use super::network;
use crate::bots::Job;
use url::Url;

const ASKS: &[&str] = &[
    "web search",
    "search the web",
    "search on the web",
    "search online",
    "search the internet",
    "internet search",
    "search google",
    "check the web",
    "check online",
    "check the internet",
    "look it up online",
    "look up online",
    "look online",
    "google it",
    "googling",
    "browsing",
    "cari di web",
    "cari di google",
    "cari di internet",
    "cari online",
    "cariin di web",
    "cariin di internet",
    "cariin di google",
    "carikan di web",
    "carikan di internet",
    "carikan di google",
    "cek web",
    "cek di web",
    "cek internet",
    "cek di internet",
    "cek google",
    "cek di google",
    "cek online",
    "periksa di web",
    "periksa di internet",
    "tanya google",
    "pencarian web",
    "pencarian internet",
];

/// "Cari info beasiswa di internet": the subject stands between the verb and the place.
const VERBS: &[&str] = &[
    "cari", "cariin", "carikan", "nyari", "cek", "cekin", "periksa", "lihat", "temukan",
    "search for", "search", "look for", "look up", "find me", "find", "check",
];
const WHERE: &[&str] = &[
    "di web", "di internet", "di google", "dari web", "dari internet", "dari google",
    "lewat web", "lewat internet", "lewat google", "via web", "via internet", "via google",
    "on the web", "on the internet", "on google", "from the web", "from the internet",
    "online",
];

/// After "di web" these name a site or a job, not the public web.
const SITES: &[&str] = &[
    "project", "proyek", "app", "aplikasi", "design", "desain", "developer", "development",
    "team", "tim", "form", "portal", "klien", "client", "kita", "kami", "saya",
];

pub(super) const CURRENT_WORDS: &[&str] = &[
    "sekarang",
    "saat ini",
    "hari ini",
    "besok",
    "terkini",
    "terbaru",
    "current",
    "currently",
    "today",
    "tomorrow",
    "now",
    "latest",
    "live",
    "real-time",
];

/// Prices, rates, weather, scores, news and opening times: they change, and only the outside
/// world knows them.
const LIVE: &[&str] = &[
    "ihsg", "idx composite", "jakarta composite", "stock price", "share price", "harga saham",
    "harga emas", "gold price", "bitcoin", "ethereum", "crypto", "kripto", "exchange rate",
    "kurs", "market cap", "pasar saham", "stock market", "inflasi", "inflation", "suku bunga",
    "interest rate", "umr", "ump", "umk", "harga bbm", "harga bensin", "harga pertalite",
    "harga pertamax", "harga beras", "harga tiket", "harga iphone", "tarif listrik", "tarif tol",
    "tarif ppn", "cuaca", "weather", "gempa", "earthquake", "berita", "latest news",
    "breaking news", "news about", "news today", "today's news", "skor", "klasemen", "standings",
    "piala dunia", "world cup", "liga", "premier league", "timnas", "jadwal pertandingan",
    "jadwal bioskop", "jadwal kereta", "jadwal sholat", "jadwal salat", "jadwal imsakiyah",
    "cuti bersama", "libur nasional", "tanggal merah", "public holiday", "public holidays",
    "jam buka", "jam operasional", "opening hours", "stable version", "kode pos", "zip code",
    "postal code", "call center", "arti kata", "recipe for", "population of",
    "time is it in", "zona waktu", "time zone", "sedang tayang", "lagi tayang",
];

/// Subjects that a question turns into a question about the outside world.
const FACTS: &[&str] = &[
    "gunung", "mountain", "mount", "sungai", "river", "planet", "mars", "moons", "olimpiade",
    "olympics", "presiden", "president", "gubernur", "governor", "menteri", "minister",
    "wali kota", "walikota", "bupati", "ceo", "raja", "king", "queen", "penulis", "author",
    "wrote", "penemu", "invented", "inventor", "penyanyi", "founder", "founded", "pendiri",
    "discovered", "lebaran", "idul fitri", "idul adha", "eid", "ramadan", "ramadhan", "natal",
    "nyepi", "waisak", "imlek", "pemilu", "pilkada", "election", "museum", "candi", "monas",
    "ibu kota", "ibukota", "capital of", "populasi", "population", "jumlah penduduk",
    "kemerdekaan", "titanic", "tertinggi di dunia", "terpanjang di dunia", "terbesar di dunia",
    "tallest", "longest river", "largest country", "kepanjangan dari", "http", "jarak", "resep",
    "distance", "penerbangan", "flight", "flights", "bandara", "airport", "paspor", "passport",
    "visa", "pph", "pemenang", "juara", "won the", "gejala", "symptoms", "kalori", "calories",
];

/// Pay in general, which job sites and surveys publish.
const PAY: &[&str] = &["gaji", "upah", "salary", "salaries", "wage", "wages"];
const RANGES: &[&str] = &[
    "kisaran", "rata-rata", "rata rata", "rentang", "standar", "pasaran", "range", "average", "typical", "median", "benchmark",
];
const ROLES: &[&str] = &[
    "engineer", "developer", "programmer", "designer", "desainer", "analyst", "analis", "manager", "manajer", "admin",
    "akuntan", "accountant", "auditor", "marketing", "sales", "supervisor", "teller", "kasir", "barista", "driver", "sopir",
    "guru", "teacher", "dosen", "dokter", "doctor", "perawat", "nurse", "apoteker", "pilot", "pramugari", "pns", "asn",
    "fresh graduate", "freshgraduate", "magang", "intern", "internship", "data scientist", "product owner",
];
/// Files and lists of what real people are paid. They are private whatever stands next to them.
const PAYROLLS: &[&str] = &[
    "slip gaji", "daftar gaji", "data gaji", "data penggajian", "data payroll", "payroll data", "file payroll",
    "laporan payroll", "payroll karyawan", "payroll perusahaan", "payroll internal", "internal payroll", "payslip",
    "payslips", "salary slip", "salary list",
];

/// Openings that other people publish: jobs and scholarships.
const OPENINGS: &[&str] = &[
    "lowongan", "lowongannya", "loker", "lokernya", "beasiswa", "beasiswanya", "job opening", "job openings", "job vacancy",
    "job vacancies", "vacancies", "vacancy", "scholarship", "scholarships", "hiring",
];
/// Ends a question such as "ada lowongan kasir ga ya".
const NAYS: &[&str] = &["ga", "gak", "nggak", "ngga", "enggak", "engga", "tidak", "tak", "kagak"];
const TAILS: &[&str] = &["ya", "yah", "sih", "bro", "dong", "nih", "kah", "min", "gan"];

/// Words that mean the outside world as often as the user's own work.
const CHANGING: &[&str] = &[
    "harga", "price", "saham", "stock", "market", "version", "versi", "release", "rilis", "news",
    "berita", "tarif", "rate", "inflasi", "inflation",
];
const RELEASES: &[&str] = &[
    "latest version", "versi terbaru", "release date", "tanggal rilis", "kapan rilis",
];

const QUESTIONS: &[&str] = &[
    "siapa", "berapa", "brp", "kapan", "apa", "apakah", "di mana", "dimana", "mana", "gimana",
    "gmn", "bagaimana", "kenapa", "mengapa", "jam berapa", "cara", "how to", "who", "who's", "whos", "when's",
    "what's", "whats", "how many", "how much", "how tall", "how old", "how long", "how far",
];
/// These ask only at the start: "the museum visit is done" is no question.
const OPENERS: &[&str] = &[
    "is", "are", "was", "were", "did", "does", "do", "how", "what", "which", "where", "when",
    "who", "why",
];

/// "Paspor udah jadi belum" asks how far something of the user is.
const DONE: &[&str] = &["udah", "sudah", "belum", "already", "booked"];

/// A message that starts with one of these wants something done, not something looked up.
const ORDERS: &[&str] = &[
    "buat", "buatkan", "buatin", "bikin", "bikinin", "tambah", "tambahkan", "catat", "ingat",
    "ingatkan", "ingetin", "jadwalkan", "pantau", "ubah", "ganti", "hapus", "tulis", "tuliskan",
    "terjemahkan", "ringkas", "rangkum", "kirim", "kirimkan", "tandai", "selesaikan", "pindahkan",
    "susun", "jelaskan", "create", "add", "make", "remind", "remember", "schedule", "monitor",
    "watch", "write", "translate", "summarize", "delete", "change", "draft", "note", "send",
    "mark", "move", "plan", "explain",
];

/// Words that name the user's own work. A public subject next to one is not searched unasked.
const OWN: &[&str] = &[
    "tugas", "tugasku", "task", "tasks", "workspace", "proyek", "proyekku", "project",
    "projects", "meeting", "meetings", "rapat", "notulen", "catatan", "catatanku", "note",
    "notes", "dokumen", "document", "documents", "file", "files", "pdf", "lampiran",
    "attachment", "klien", "client", "invoice", "berkas", "proposal", "presentasi", "slide",
    "slides", "draf", "draft", "deadline", "tenggat", "kontrak", "anggaran", "budget", "omzet",
    "tim", "team", "laporan", "reminder", "pengingat", "kalender", "calendar", "agenda",
    "rencana", "sprint", "backlog", "milestone", "todo", "berita acara", "vestra",
];

pub(super) fn word(text: &str, needle: &str) -> bool {
    text.split(|letter: char| !letter.is_alphanumeric())
        .any(|part| part == needle)
}

/// Whether any term stands in `text` as whole words. `text` must be lowercase.
pub(super) fn mentions(text: &str, terms: &[&str]) -> bool {
    terms.iter().any(|term| holds(text, term))
}

fn spot(text: &str, term: &str) -> Option<usize> {
    if term.is_empty() {
        return None;
    }
    let edge = |letter: Option<char>| letter.is_none_or(|c| !c.is_alphanumeric());
    text.match_indices(term).map(|(at, _)| at).find(|at| {
        edge(text[..*at].chars().next_back()) && edge(text[at + term.len()..].chars().next())
    })
}

pub(in crate::pages) fn holds(text: &str, term: &str) -> bool {
    spot(text, term).is_some()
}

/// The bare words of a search or an address, however they are joined or escaped.
pub(in crate::pages) fn spelled(text: &str) -> String {
    let open: String = url::form_urlencoded::parse(text.as_bytes()).map(|(name, value)| format!("{name} {value} ")).collect();
    let lower = open.to_lowercase();
    lower.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ")
}

fn plain(question: &str) -> String {
    let lower = question.to_lowercase().replace(['’', '‘'], "'");
    lower.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn parts(text: &str) -> Vec<&str> {
    text.split(|c: char| !c.is_alphanumeric() && c != '\'' && c != '-')
        .filter(|part| !part.is_empty())
        .collect()
}

/// The user wants an answer from this device. "No" counts only when it is about the web, so
/// "cari di web, jangan blog" and "why is my internet not working" are not mistaken for it.
pub(in crate::pages) fn local_only(question: &str) -> bool {
    const NET: &[&str] = &["internet", "web", "online", "browser", "cloud", "google", "googling"];
    let text = plain(question);
    if mentions(
        &text,
        &[
            "lokal saja", "lokal aja", "hanya lokal", "local only", "only locally", "offline saja",
            "offline aja", "offline only", "secara offline", "stay offline", "work offline",
            "keep it offline", "workspace only", "my notes only", "catatanku saja",
            "catatanku aja", "catatan saja", "hanya di catatan", "hanya di workspace",
        ],
    ) || matches!(text.trim_end_matches(['.', '!']), "offline")
        || text.ends_with(", offline")
        || text.starts_with("offline,")
    {
        return true;
    }
    let words = parts(&text);
    words.iter().enumerate().any(|(at, found)| {
        if !NET.contains(found) {
            return false;
        }
        let before = &words[at.saturating_sub(5)..at];
        let refused = before.iter().enumerate().any(|(n, said)| {
            let next = before.get(n + 1).copied().unwrap_or(found);
            let gap = before.len() - n;
            match *said {
                "jangan" | "tanpa" | "don't" | "dont" | "never" | "without" => true,
                "tidak" | "nggak" | "gak" | "ga" | "tak" => matches!(next, "usah" | "perlu"),
                "do" => next == "not",
                "no" | "not" => gap <= 2,
                _ => false,
            }
        });
        refused || words.get(at + 1).is_some_and(|next| ["jangan", "off"].contains(next))
    })
}

/// Whether the word is an address on the user's own network, such as 192.168.1.1 or
/// http://intranet.
pub(in crate::pages) fn inner(word: &str) -> bool {
    const LOCAL: &[&str] = &[".local", ".lan", ".home", ".internal", ".localdomain", ".intranet", ".corp"];
    let typed = word.split_once("://").filter(|(kind, _)| ["http", "https"].contains(kind));
    let bare = typed.map_or(word, |(_, rest)| rest);
    let host = bare.split([':', '/', '?', ',', ')', '!']).next().unwrap_or_default().trim_end_matches('.');
    host == "localhost"
        || host.parse::<std::net::Ipv4Addr>().is_ok_and(|ip| ip.is_private() || ip.is_loopback())
        || LOCAL.iter().any(|end| host.len() > end.len() && host.ends_with(end))
        || typed.is_some() && !host.is_empty() && !host.contains('.')
}

/// Whether the text starts with a place on a drive, such as "D:\Kerja".
pub(in crate::pages) fn drive_path(text: &str) -> bool {
    let mut letters = text.chars();
    letters.next().is_some_and(|c| c.is_ascii_alphabetic())
        && letters.next() == Some(':')
        && letters.next().is_some_and(|c| c == '\\' || c == '/' && letters.next() != Some('/'))
}

/// The folder or drive the message names in a way everyone knows: "folder download", "my
/// Downloads folder", "drive D".
pub(in crate::pages) fn folder_named(question: &str) -> Option<String> {
    const FOLDERS: &[&str] = &[
        "download", "downloads", "unduhan", "desktop", "documents", "dokumen", "pictures", "gambar", "foto", "photos",
        "videos", "video", "music", "musik",
    ];
    // These need no "folder" next to them.
    const PLACES: &[&str] = &["download", "downloads", "unduhan", "desktop"];
    let text = plain(question);
    let folder = |word: &str| ["folder", "folders"].contains(&word);
    let inside = |word: &str| ["di", "dari", "in", "from", "my"].contains(&word);
    parts(&text).windows(2).find_map(|pair| {
        let letter = pair[1].len() == 1 && pair[1].starts_with(|c: char| c.is_ascii_alphabetic());
        match (pair[0], pair[1]) {
            ("drive", letter_d) if letter => Some(format!("{letter_d}:")),
            (first, name) if folder(first) && FOLDERS.contains(&name) => Some(name.to_owned()),
            (name, second) if folder(second) && FOLDERS.contains(&name) => Some(name.to_owned()),
            (first, name) if inside(first) && PLACES.contains(&name) => Some(name.to_owned()),
            _ => None,
        }
    })
}

/// Whether the message is only a verb and the thing at this place in it: "buka router", "tolong
/// cek koneksi internet dong". The user's own is meant, also when it does not say so.
fn alone_with(words: &[&str], at: usize) -> bool {
    const LEADS: &[&str] = &["tolong", "coba", "please", "bro", "vestra", "bot", "eh", "ok", "oke", "bisa"];
    const VERBS: &[&str] = &[
        "cek", "cekin", "periksa", "lihat", "liat", "liatin", "buka", "bukain", "akses", "check", "open",
    ];
    const PARTS: &[&str] = &[
        "halaman", "website", "web", "page", "admin", "setting", "settingan", "isi", "status", "kondisi", "keadaan", "koneksi",
        "jaringan", "the",
    ];
    const ENDS: &[&str] = &["dong", "ya", "yuk", "deh", "bro", "coba", "please", "now", "sekarang"];
    let from = words.iter().position(|word| !LEADS.contains(word)).unwrap_or_default();
    from < at
        && VERBS.contains(&words[from])
        && words[from + 1..at].iter().all(|word| PARTS.contains(word))
        && words[at + 1..].iter().all(|word| ENDS.contains(word))
}

/// Whether the message names this computer, its folders or the network it is on: "laptop gue",
/// "my router", "folder download", "internet lemot". Vestra looks at those itself, so a search
/// page cannot answer it.
fn nearby(text: &str) -> bool {
    const LINKS: &[&str] = &["internet", "wifi", "wi-fi", "koneksi", "jaringan", "connection", "network"];
    const THINGS: &[&str] = &[
        "laptop", "komputer", "computer", "pc", "router", "modem", "ram", "disk", "harddisk", "hardisk", "ssd", "drive",
    ];
    // Indonesian puts the owner behind the thing, English in front of it.
    const AFTER: &[&str] = &["gue", "gua", "gw", "saya", "aku", "kita", "kami", "ini"];
    const BEFORE: &[&str] = &["my", "our", "this"];
    const TROUBLE: &[&str] = &[
        "lemot", "lambat", "lelet", "ngelag", "lag", "putus", "putus-putus", "terputus", "mati", "gangguan", "slow", "down",
        "disconnected", "dropping",
    ];
    const HERE: &[&str] = &[
        "di laptop", "di komputer", "di pc", "isi laptop", "isi komputer", "isi pc", "on the laptop", "on the computer",
        "on the pc",
    ];
    let words = parts(text);
    let owned = |at: usize| {
        words[at + 1..].iter().take(2).any(|word| AFTER.contains(word))
            || words[at.saturating_sub(2)..at].iter().any(|word| BEFORE.contains(word))
    };
    let troubled = words.iter().any(|word| TROUBLE.contains(word));
    // "Berita internet mati di Papua" is about somewhere else.
    if mentions(text, &["berita", "news"]) {
        return false;
    }
    mentions(text, HERE)
        || text.split(' ').any(|word| inner(word) || drive_path(word))
        || folder_named(text).is_some()
        || words.iter().enumerate().any(|(at, word)| {
            let link = LINKS.contains(word);
            (link || THINGS.contains(word)) && (owned(at) || alone_with(&words, at)) || link && troubled
        })
}

/// The user wants Vestra to look at this computer, its folders or their own network. Their
/// notes and tasks about these are not meant.
pub(in crate::pages) fn on_device(question: &str) -> bool {
    const LOOKS: &[&str] = &[
        "cek", "cekin", "periksa", "lihat", "liat", "liatin", "buka", "bukain", "baca", "bacain", "cari", "cariin", "carikan",
        "nyari", "temukan", "akses", "check", "look", "open", "read", "find", "search", "access", "list", "show", "file",
        "files", "folder", "folders", "isi", "dokumen", "document", "documents", "program", "aplikasi", "apps", "sisa",
        "left", "free", "space", "penuh", "full", "ram", "memori", "memory", "storage", "spek", "spesifikasi", "specs", "ip",
        "lemot", "lambat", "lelet", "ngelag", "lag", "putus", "putus-putus", "terputus", "mati", "gangguan", "slow", "down",
        "disconnected", "dropping",
    ];
    const KEPT: &[&str] = &[
        "tugas", "tugasku", "task", "tasks", "catatan", "catatanku", "note", "notes", "proyek", "proyekku", "project",
        "projects", "board", "reminder", "pengingat", "di vestra", "dalam vestra", "in vestra",
    ];
    let text = plain(question);
    nearby(&text) && mentions(&text, LOOKS) && !mentions(&text, KEPT) && !wants(question)
}

/// The public address a word names without its "https://", such as "vstra.id" or
/// "www.example.com/harga". Names of files and code, such as "node.js", are none.
pub(in crate::pages) fn typed_site(word: &str) -> Option<Url> {
    const ENDS: &[&str] = &[
        "com", "org", "net", "id", "io", "ai", "dev", "app", "co", "gov", "edu", "info", "xyz", "tech", "store", "shop",
        "cloud", "uk", "sg", "jp", "de", "au", "eu",
    ];
    let bare = word.trim_matches(|c: char| !c.is_alphanumeric() && c != '/').trim_end_matches('/');
    let host = bare.split(['/', '?', '#']).next().unwrap_or_default().to_ascii_lowercase();
    let labels: Vec<&str> = host.split('.').collect();
    let label = |label: &&str| {
        !label.is_empty() && !label.starts_with('-') && !label.ends_with('-')
            && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    };
    let named = labels.len() >= 2 && labels.iter().all(|part| label(&part)) && ENDS.contains(labels.last()?);
    // "2.id" is no site, and an address with '@' or ':' is another kind of address.
    let worded = labels.iter().rev().nth(1).is_some_and(|name| name.len() >= 2 && name.contains(|c: char| c.is_ascii_alphabetic()));
    let link = format!("https://{bare}");
    (named && worded && !word.contains(['@', ':']) && open_link(&link)).then(|| network::public_url(&link))?
}

/// The message gives a public page to read, such as "ringkas https://...".
pub(in crate::pages) fn reads(question: &str) -> bool {
    const READS: &[&str] = &[
        "ringkas", "rangkum", "jelaskan", "terjemahkan", "summarize", "explain", "translate",
    ];
    let text = plain(question);
    let first = text.split(' ').next().unwrap_or_default();
    text.contains("https://")
        && !local_only(question)
        && !text.split(' ').any(inner)
        && (!ORDERS.contains(&first) || READS.contains(&first))
}

/// How sure Vestra is that a message asks for something only the outside world knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pages) enum Need {
    No,
    /// It can also be about the user's own work, so Vestra asks before it searches.
    Unsure,
    Web,
}

/// The user asks for the web in so many words.
pub(in crate::pages) fn wants(question: &str) -> bool {
    // "Cari tugas di web project" looks through the user's own work.
    let apart = || between(lead(question)).is_some_and(|subject| !own(&subject));
    let text = plain(question);
    // "Cek internet gue, lemot" is about the connection itself.
    let link = nearby(&text);
    let itself = |ask: &str| link && ["cek internet", "check the internet"].contains(&ask);
    // "Cek di web klien" is about the client's site.
    let named = ASKS.iter().any(|ask| {
        !itself(ask) && spot(&text, ask).is_some_and(|at| {
            let next = parts(&text[at + ask.len()..]).first().copied().unwrap_or_default();
            !SITES.contains(&next)
        })
    });
    !local_only(question) && (named || apart())
}

/// A question that a search page understands without anything said before, and that holds
/// nothing of the user's own. Its words may be searched when the model asks for a search.
pub(in crate::pages) fn alone(question: &str) -> bool {
    let text = plain(question);
    let words = parts(&text);
    let asks = question.trim_end().ends_with('?')
        || mentions(&text, QUESTIONS)
        || words.iter().take(3).any(|said| OPENERS.contains(said));
    asks && words.len() >= 3
        && !words.first().is_some_and(|first| ORDERS.contains(first))
        && !local_only(question)
        && !own(question)
        && !sensitive(question)
        && !pointing(&words)
}

/// Whether two words differ by one letter: a wrong, missing or extra one, or two that changed
/// places. Short words are too close to each other for that.
fn slipped(typed: &str, meant: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (typed.chars().collect(), meant.chars().collect());
    if a.len() < 6 || a.len().abs_diff(b.len()) > 1 {
        return false;
    }
    let same = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let (a, b) = (&a[same..], &b[same..]);
    a == b
        || !a.is_empty() && !b.is_empty() && a[1..] == b[1..]
        || !a.is_empty() && a[1..] == *b
        || !b.is_empty() && *a == b[1..]
        || a.len() > 1 && b.len() > 1 && a[0] == b[1] && a[1] == b[0] && a[2..] == b[2..]
}

/// The opening a word names, also when it was typed too fast: "lowongna".
fn opening(word: &str) -> Option<&'static str> {
    let held = OPENINGS.iter().find(|held| **held == word);
    held.copied().or_else(|| ["lowongan", "beasiswa"].into_iter().find(|meant| slipped(word, meant)))
}

/// Whether the words are about jobs or scholarships at all.
pub(in crate::pages) fn names_opening(text: &str) -> bool {
    let text = plain(text);
    mentions(&text, OPENINGS) || parts(&text).iter().any(|word| opening(word).is_some())
}

/// Whether the user looks for a job or a scholarship that someone else offers.
pub(in crate::pages) fn seeks_opening(question: &str) -> bool {
    let text = plain(question);
    let words = parts(&text);
    names_opening(question)
        && !local_only(question)
        && !words.first().is_some_and(|first| ORDERS.contains(first))
        && !own(question)
        && !pointing(&words)
        && !Job::repeats(question)
        && !sensitive(question)
        && (question.trim_end().ends_with('?')
            || mentions(&text, QUESTIONS)
            || words.iter().take(3).any(|said| OPENERS.contains(said) || ["ada", "any"].contains(said))
            || VERBS.iter().any(|verb| lead(&text).strip_prefix(verb).is_some_and(|rest| rest.starts_with(' ')))
            || words.len() <= 6)
}

/// Reads the words only. Private words may still stand next to the public ones, and
/// `sensitive` finds those.
pub(in crate::pages) fn need(question: &str) -> Need {
    if local_only(question) {
        return Need::No;
    }
    if wants(question) {
        return Need::Web;
    }
    let text = plain(question);
    if nearby(&text) {
        return Need::No;
    }
    let words = parts(&text);
    if asks_site(question, &text, &words) {
        return Need::Web;
    }
    // "Harga emas setiap pagi" is a routine, not one answer.
    if words.first().is_some_and(|first| ORDERS.contains(first))
        || own(question)
        || pointing(&words)
        || Job::repeats(question)
    {
        return Need::No;
    }
    let asks = question.trim_end().ends_with('?')
        || mentions(&text, QUESTIONS)
        || words.iter().take(3).any(|said| OPENERS.contains(said));
    // "Cariin kisaran gaji data analyst" asks as much as a question does.
    let looks = VERBS.iter().any(|verb| lead(&text).strip_prefix(verb).is_some_and(|rest| rest.starts_with(' ')));
    if mentions(&text, PAY) && (asks || looks || words.len() <= 6) {
        if mentions(&text, RANGES) {
            return Need::Web;
        }
        // "Gaji manager Budi" can be about one person, so the words are shown first.
        if mentions(&text, ROLES) {
            return Need::Unsure;
        }
    }
    if seeks_opening(question) {
        return Need::Web;
    }
    let now = mentions(&text, CURRENT_WORDS);
    let meaning = text.starts_with("what does ") && holds(&text, "mean");
    if mentions(&text, LIVE) && (asks || now || words.len() <= 5)
        || mentions(&text, FACTS) && asks && !mentions(&text, DONE)
        || meaning
    {
        Need::Web
    } else if now && mentions(&text, CHANGING) || mentions(&text, RELEASES) {
        Need::Unsure
    } else {
        Need::No
    }
}

/// "Vstra.id itu apa?" and "ringkas example.com/harga" are about the page at that address.
fn asks_site(question: &str, text: &str, words: &[&str]) -> bool {
    const OPENS: &[&str] = &[
        "buka", "bukain", "baca", "bacain", "kunjungi", "ringkas", "rangkum", "jelaskan", "open", "visit", "read",
        "summarize", "explain",
    ];
    let start = lead(text);
    let first = parts(start).first().copied().unwrap_or_default();
    let asks = question.trim_end().ends_with('?') || mentions(text, QUESTIONS) || OPENERS.contains(&first);
    let looks = OPENS.contains(&first) || VERBS.contains(&first);
    question.split_whitespace().any(|word| typed_site(word).is_some())
        && (asks || looks)
        && (OPENS.contains(&first) || !words.first().is_some_and(|first| ORDERS.contains(first)))
        && !own(question)
        && !Job::repeats(question)
}

/// "Gunung itu" and "this release" point at something said before, which a search page
/// cannot know.
fn pointing(words: &[&str]) -> bool {
    const SPANS: &[&str] = &[
        "hari", "saat", "tahun", "bulan", "minggu", "pekan", "malam", "pagi", "siang", "sore",
        "musim", "kali", "sekarang", "dekat", "terakhir",
    ];
    const TERMS: &[&str] = &[
        "year", "week", "weekend", "month", "morning", "afternoon", "evening", "season", "time",
        "summer", "winter",
    ];
    words.iter().enumerate().any(|(at, said)| {
        let before = at.checked_sub(1).map(|i| words[i]).unwrap_or_default();
        let after = words.get(at + 1).copied().unwrap_or_default();
        match *said {
            // "Apa itu inflasi" asks for a meaning.
            "ini" | "itu" | "tersebut" => {
                !SPANS.contains(&before) && !["apa", "apakah", "siapa"].contains(&before)
            }
            "tadi" => !SPANS.contains(&after),
            "this" | "these" | "those" => !TERMS.contains(&after),
            "that" | "it" => after.is_empty(),
            _ => false,
        }
    })
}

/// Older, narrower test for a current public fact. The Notch uses it to point to the web.
pub(in crate::pages) fn wants_current(question: &str) -> bool {
    if local_only(question) || sensitive(question) {
        return false;
    }
    let text = plain(question);
    mentions(
        &text,
        &[
            "ihsg", "idx composite", "jakarta composite", "stock price", "share price",
            "harga saham", "harga emas", "gold price", "bitcoin", "crypto", "exchange rate",
            "kurs", "berita terkini", "latest news", "breaking news", "market cap",
            "pasar saham", "stock market", "berita terbaru",
        ],
    ) || mentions(&text, CURRENT_WORDS) && mentions(&text, CHANGING)
}

/// A word that marks the user's own work.
pub(in crate::pages) fn own(question: &str) -> bool {
    mentions(&unofficial(&plain(question)), OWN)
}

/// `text` without public phrases that hold a word otherwise used for the user's own work.
fn unofficial(text: &str) -> String {
    const OFFICIAL: &[&str] = &[
        "tugas presiden", "tugas dpr", "tugas menteri", "tugas gubernur", "task manager",
        "zoom meeting", "google meeting", "proyek strategis nasional", "proyek ikn",
        "proyek kereta cepat", "catatan sejarah", "catatan waktu", "rapat paripurna", "rapat dpr",
        "template invoice", "invoice template", "google calendar", "kalender jawa",
        "kalender hijriah", "tim nasional", "federal budget", "laporan cuaca", "release notes",
        "patch notes", "sticky notes",
    ];
    let mut text = text.to_owned();
    for phrase in OFFICIAL {
        while holds(&text, phrase) {
            text = drop_phrase(&text, phrase);
        }
    }
    // "Kalender 2027" is the printed one.
    let words = parts(&text);
    let printed = words.windows(2).find(|pair| {
        ["kalender", "calendar"].contains(&pair[0]) && year(pair[1]).is_some()
    });
    match printed.map(|pair| pair.join(" ")) {
        Some(phrase) => drop_phrase(&text, &phrase),
        None => text,
    }
}

fn year(word: &str) -> Option<i32> {
    word.parse().ok().filter(|n| word.len() == 4 && (1900..=2100).contains(n))
}

/// "Kita" and "our" are often everyone: "presiden kita", "kenapa kita harus tidur".
fn shared(words: &[&str], at: usize) -> bool {
    const ALL: &[&str] = &[
        "negara", "negeri", "presiden", "pemerintah", "timnas", "bangsa", "bahasa", "bumi",
        "galaksi", "planet", "tubuh", "otak", "menteri", "country", "government", "president",
        "solar", "galaxy", "sun", "moon", "earth", "body", "bodies", "brain", "ocean", "oceans",
    ];
    const DOES: &[&str] = &[
        "harus", "bisa", "perlu", "butuh", "dapat", "boleh", "tidur", "makan", "bermimpi",
        "menguap", "hidup", "tahu", "tau",
    ];
    let near = |index: Option<usize>, list: &[&str]| {
        index.and_then(|i| words.get(i)).is_some_and(|w| list.contains(w))
    };
    near(at.checked_sub(1), ALL)
        || near(Some(at + 1), if words[at] == "kita" { DOES } else { ALL })
}

/// "Saya mau tahu" and "kasih saya" are about asking, not about something owned.
fn asker(words: &[&str], at: usize) -> bool {
    words.get(at + 1).is_some_and(|next| {
        [
            "mau", "ingin", "pengen", "pengin", "pingin", "butuh", "perlu", "cari", "lagi",
            "penasaran", "bingung", "lupa",
        ]
        .contains(next)
    }) || at > 0
        && ["kasih", "beri", "bantu", "tolong", "kasihtau", "tunjukkan"].contains(&words[at - 1])
}

/// Private words, or the shape of private data. Words such as "file" and "email" are also
/// ordinary public words, so they count only when they point at something the user has.
pub(in crate::pages) fn sensitive(question: &str) -> bool {
    if secret(question) {
        return true;
    }
    let text = unofficial(&plain(question));
    let words = parts(&text);
    let mine = words.iter().enumerate().any(|(at, said)| match *said {
        "kita" | "our" | "ours" => !shared(&words, at),
        "saya" | "aku" | "gue" | "gua" | "gw" => !asker(&words, at),
        "my" | "mine" | "kami" => true,
        _ => ["ku", "mu"].iter().any(|end| {
            said.strip_suffix(end).is_some_and(|thing| {
                [
                    "tugas", "proyek", "project", "catatan", "file", "email", "dokumen", "berkas",
                    "klien", "bos", "tim", "kantor", "gaji", "rekening", "perusahaan", "toko",
                    "rumah", "alamat", "invoice",
                ]
                .contains(&thing)
            })
        }),
    });
    mine || belongs(&words) || points(&words) || payroll(&text)
}

/// What the people of one workplace are paid, unlike "rata-rata gaji karyawan di Jakarta".
fn payroll(text: &str) -> bool {
    const STAFF: &[&str] = &[
        "gaji karyawan", "gaji pegawai", "gaji staf", "gaji staff", "gaji tim", "employee salaries", "staff salaries",
    ];
    const INSIDE: &[&str] = &[
        "internal", "kantor ini", "perusahaan ini", "di kantor", "this company", "in the office",
    ];
    mentions(text, PAYROLLS)
        || mentions(text, STAFF) && !mentions(text, RANGES)
        || mentions(text, PAY) && mentions(text, INSIDE)
}

/// Words that only ever name someone's own work or a secret.
fn belongs(words: &[&str]) -> bool {
    mentions(
        &words.join(" "),
        &[
            "klien", "tugas", "proyek", "catatan", "rapat", "workspace", "lampiran", "attachment",
            "invoice", "rahasia", "confidential", "api key", "api_key", "kata sandi", "credential",
            "credentials", "internal report", "internal memo", "laporan internal",
            "dokumen internal", "client's", "tasks", "projects", "notes",
        ],
    )
}

/// "Di PDF ini", "from the document", "file terakhir": one specific thing the user holds.
fn points(words: &[&str]) -> bool {
    const THINGS: &[&str] = &[
        "file", "files", "pdf", "email", "emails", "document", "documents", "dokumen", "berkas",
        "project", "note", "task", "meeting", "client", "proposal", "kontrak", "contract",
        "spreadsheet", "password", "token",
    ];
    words.iter().enumerate().any(|(at, thing)| {
        let thing = thing.strip_suffix("nya").filter(|s| THINGS.contains(s)).map_or(*thing, |s| s);
        if !THINGS.contains(&thing) {
            return false;
        }
        let owned = words[at].ends_with("nya");
        let before = at.checked_sub(1).map(|i| words[i]).unwrap_or_default();
        let earlier = at.checked_sub(2).map(|i| words[i]).unwrap_or_default();
        let after = words.get(at + 1).copied().unwrap_or_default();
        let into = ["di", "dari", "pada", "dalam", "in", "from", "on", "for", "untuk"];
        owned
            || ["this", "that", "these", "those", "attached"].contains(&before)
            || before == "the" && into.contains(&earlier)
            || ["ini", "itu", "tersebut", "tadi", "terlampir", "terakhir", "kemarin", "attached"]
                .contains(&after)
            || ["di", "dari", "pada", "dalam"].contains(&before) && after.is_empty()
            || ["for", "untuk", "buat"].contains(&before)
                && ["client", "project", "meeting"].contains(&thing)
    })
}

/// A link may leave the device when it holds no key or session.
fn open_link(raw: &str) -> bool {
    const KEYS: &[&str] = &[
        "token", "key", "auth", "sig", "signature", "session", "sid", "code", "pass", "password",
        "pwd", "secret", "jwt", "invite", "email", "user", "access", "credential",
    ];
    network::public_url(raw).is_some_and(|url| {
        url.query_pairs().count() <= 4
            && url.query_pairs().all(|(key, value)| {
                let key = key.to_lowercase();
                let guarded = KEYS.iter().any(|held| key.ends_with(held) || word(&key, held));
                value.len() <= 32 && !guarded
            })
    })
}

/// Addresses, keys, passwords, account numbers and names of files. They never leave the
/// device, not even when the user presses the button.
pub(in crate::pages) fn secret(question: &str) -> bool {
    const ENDS: &[&str] = &[
        ".pdf", ".doc", ".docx", ".xls", ".xlsx", ".csv", ".ppt", ".pptx", ".txt", ".md", ".zip",
        ".png", ".jpg", ".jpeg",
    ];
    let text = plain(question);
    if question.contains(['@', '\\', '\n', '\r'])
        || text.split_whitespace().any(|s| s.contains("://") && !open_link(s))
    {
        return true;
    }
    // "2023 2024 2025" are years, "24-12-2026" is a date and "1.500.000.000" is an amount.
    let dated = |s: &str| s.matches(['-', '.']).count() == 2 && s.len() <= 10;
    let grouped = |s: &str| {
        let mut groups = s.split(['.', ',']);
        groups.next().is_some_and(|first| (1..=3).contains(&first.len()))
            && s.contains(['.', ','])
            && groups.all(|group| group.len() == 3)
    };
    let mut run = 0;
    let long_number = text.split_whitespace().any(|s| {
        let s = s.trim_end_matches(['?', '!', ',', '.']);
        let digits = s.chars().filter(char::is_ascii_digit).count();
        let numeric = s.chars().all(|c| c.is_ascii_digit() || "+-.,()".contains(c));
        let known = year(s).is_some() || grouped(s) || dated(s);
        run = if numeric && digits > 0 && !known { run + digits } else { 0 };
        run >= 10
    });
    // "Password wifi kantor: melati88" holds the password itself.
    let locked = mentions(&text, &["password", "kata sandi", "sandi", "pin", "otp"]);
    let keyed = mentions(&text, &["token", "api key", "api_key", "key"]);
    long_number
        || text.split_whitespace().filter(|s| !s.contains("://")).any(|s| {
            let bare = s.trim_end_matches(['?', '!', ',', '.', ')']);
            let digits = s.chars().filter(char::is_ascii_digit).count();
            let least = if digits == bare.len() { 4 } else { 6 };
            s.starts_with("sk-")
                || s.contains('=')
                || digits > 8 && !grouped(bare)
                || s.len() >= 32 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                || ENDS.iter().any(|end| bare.len() > end.len() && bare.ends_with(end))
                || locked && digits > 0 && bare.len() >= least && year(bare).is_none()
                || keyed && digits > 0 && bare.len() >= 16
        })
}

/// Words that every search page knows, so a note called "Harga emas" does not make them private.
pub(in crate::pages) fn common(name: &str) -> bool {
    [LIVE, FACTS, CHANGING, QUESTIONS, CURRENT_WORDS, OPENINGS]
        .iter()
        .any(|list| list.iter().any(|term| holds(term, name)))
}

/// Leaves the words that are safe to offer for editing on the card.
pub(in crate::pages) fn without_private(question: &str, names: &[String]) -> String {
    let mut kept = question.to_owned();
    for name in names {
        while holds(&kept.to_lowercase(), name) {
            let shorter = drop_phrase(&kept, name);
            if shorter.len() >= kept.len() {
                return String::new();
            }
            kept = shorter;
        }
    }
    let kept: Vec<_> = kept
        .split_whitespace()
        .filter(|part| {
            let bare = plain(part);
            let bare = bare.trim_matches(|c: char| !c.is_alphanumeric());
            !sensitive(part)
                && !mentions(bare, OWN)
                && ![
                    "internal", "untuk", "utk", "buat", "punya", "for", "email", "private", "di",
                    "in", "from", "dari", "ini",
                ]
                .contains(&bare)
        })
        .collect();
    let words = kept.join(" ");
    if sensitive(&words) { String::new() } else { words }
}

/// The public first half of "kurs dolar buat invoice klien". Only that half is offered.
pub(in crate::pages) fn public_half(question: &str) -> Option<String> {
    let words = query(question);
    let lower = words.to_lowercase();
    let at = [" untuk ", " utk ", " buat ", " for ", ", "]
        .iter()
        .filter_map(|join| lower.find(join))
        .min()?;
    let half = words.get(..at)?.trim();
    (need(half) == Need::Web && !sensitive(half)).then(|| half.to_owned())
}

/// Skips "tolong", "bro" and the like in front of a request.
fn lead(question: &str) -> &str {
    strip(question.trim(), &[
        "tolong", "coba", "please", "bro", "masbro", "mas", "min", "halo", "hai", "hi", "hey",
        "bisa", "bantu", "can you", "could you",
    ])
}

fn strip<'a>(mut rest: &'a str, words: &[&str]) -> &'a str {
    for _ in 0..4 {
        let lower = rest.to_ascii_lowercase();
        let Some(prefix) = words
            .iter()
            .filter(|p| {
                lower
                    .strip_prefix(**p)
                    .is_some_and(|s| !s.starts_with(char::is_alphanumeric))
            })
            .max_by_key(|p| p.len())
        else {
            break;
        };
        rest = rest[prefix.len()..]
            .trim_start_matches(|c: char| c.is_whitespace() || ",:;-".contains(c));
    }
    rest
}

/// The subject of "cari info beasiswa di internet".
fn between(request: &str) -> Option<String> {
    let lower = request.to_ascii_lowercase();
    let from = VERBS
        .iter()
        .filter(|verb| lower.strip_prefix(**verb).is_some_and(|s| s.starts_with(' ')))
        .map(|verb| verb.len())
        .max()?;
    let (at, to) = WHERE
        .iter()
        .filter_map(|place| {
            let at = spot(&lower, place).filter(|at| *at > from)?;
            let to = at + place.len();
            let next = parts(&lower[to..]);
            let next = next.first().copied().unwrap_or_default();
            // "Find an online course" names a kind of course, "nggak bisa online" a state, and
            // "di web klien" a thing.
            const STATE: [&str; 14] = [
                "bisa", "nggak", "gak", "ga", "tidak", "masih", "lagi", "is", "be", "are", "go", "not", "still", "stay",
            ];
            let before = parts(&lower[from..at]).last().copied().unwrap_or_default().to_owned();
            let stands = match *place {
                "online" => {
                    ["", "dong", "ya", "please", "now", "sekarang"].contains(&next) && !STATE.contains(&before.as_str())
                }
                _ => !SITES.contains(&next),
            };
            stands.then_some((at, to))
        })
        .min()?;
    let subject = format!("{} {}", request[from..at].trim(), request[to..].trim_start_matches([' ', ',', ':']));
    let subject = subject.trim();
    subject.chars().any(char::is_alphanumeric).then(|| subject.to_owned())
}

/// Strip the control phrase while keeping product names, version numbers and URL path case.
pub(in crate::pages) fn query(question: &str) -> String {
    let start = lead(question);
    let subject = between(start);
    let mut rest = match &subject {
        Some(subject) => subject.as_str(),
        None => strip(strip(start, ASKS), &[
            "for", "tentang", "soal", "about", "cari", "cariin", "carikan", "cek", "cekin",
            "search for", "look up",
        ]),
    };
    if !rest.contains(char::is_alphanumeric) {
        return String::new();
    }
    // "Harga kopi, cek internet dong" ends with the request.
    let lower = rest.to_ascii_lowercase();
    let bare = lower.trim_end_matches(['?', '!', '.', ' ']);
    let bare = [" dong", " ya", " please"]
        .iter()
        .fold(bare, |s, end| s.strip_suffix(end).unwrap_or(s));
    if let Some(start) = ASKS
        .iter()
        .filter_map(|ask| bare.strip_suffix(ask).filter(|s| s.ends_with([' ', ','])).map(str::len))
        .min()
        .filter(|start| *start > 1)
    {
        rest = rest[..start].trim_end_matches([' ', ',', ';']);
    }
    let lower = rest.to_ascii_lowercase();
    let bare = lower.trim_end_matches(['?', '!', '.', ' ']);
    if let Some(start) = [" please", " ya"].iter().find_map(|end| bare.strip_suffix(end)) {
        rest = &rest[..start.len()];
    }
    let kept = asked_for(rest);
    kept.into_iter()
        .filter_map(|part| {
            if part.contains("://") {
                return Some(link(part));
            }
            if let Some(meant) = opening(&part.to_lowercase()).filter(|meant| slipped(&part.to_lowercase(), meant)) {
                return Some(meant.to_owned());
            }
            match part
                .trim_end_matches(['?', '!', ','])
                .to_lowercase()
                .as_str()
            {
                "dong" | "dongh" | "kok" | "kog" | "sih" => None,
                "brp" => Some("berapa".to_owned()),
                _ => Some(part.trim_end_matches(['?', '!']).to_owned()),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// "Ada lowongan kasir ga ya" without the words that only make it a question.
fn asked_for(text: &str) -> Vec<&str> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let bare = |word: &str| word.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    if words.first().is_none_or(|first| bare(first) != "ada") {
        return words;
    }
    let mut end = words.len();
    while end > 1 && TAILS.contains(&bare(words[end - 1]).as_str()) {
        end -= 1;
    }
    if end > 2 && NAYS.contains(&bare(words[end - 1]).as_str()) {
        return words[1..end - 1].to_vec();
    }
    let opens = words.get(1).is_some_and(|word| opening(&bare(word)).is_some());
    if opens { words[1..end].to_vec() } else { words }
}

/// Words that hang in the air once the word behind them is gone.
const JOINS: &[&str] = &["untuk", "utk", "buat", "for", "di", "in", "dari", "from", "of", "at", "dan", "and", "klien", "client"];

/// `words` without every place where one of the phrases stands. The phrases are bare words, as
/// `spelled` gives them, so "OPICS-Upgrade" does not get past "opics upgrade".
pub(in crate::pages) fn without(words: &str, phrases: &[String]) -> String {
    let tokens: Vec<&str> = words.split_whitespace().collect();
    let flat: Vec<(usize, String)> = tokens
        .iter()
        .enumerate()
        .flat_map(|(at, token)| spelled(token).split(' ').filter(|part| !part.is_empty()).map(|part| (at, part.to_owned())).collect::<Vec<_>>())
        .collect();
    let mut gone = vec![false; tokens.len()];
    for phrase in phrases {
        let wanted: Vec<&str> = phrase.split_whitespace().collect();
        if wanted.is_empty() {
            continue;
        }
        for run in flat.windows(wanted.len()).filter(|run| run.iter().zip(&wanted).all(|((_, part), want)| part == want)) {
            run.iter().for_each(|(at, _)| gone[*at] = true);
        }
    }
    let mut kept: Vec<&str> = tokens.iter().zip(&gone).filter(|(_, gone)| !**gone).map(|(token, _)| *token).collect();
    if gone.contains(&true) {
        while kept.last().is_some_and(|last| JOINS.contains(&last.to_lowercase().as_str())) {
            kept.pop();
        }
    }
    kept.join(" ")
}

/// The words that went missing between the two, runs that stood together kept together:
/// "OPICS, Harapan Jaya".
pub(in crate::pages) fn left_out(before: &str, after: &str) -> Vec<String> {
    let after = spelled(after);
    let mut runs: Vec<Vec<&str>> = vec![Vec::new()];
    for token in before.split_whitespace() {
        let bare = token.trim_matches(|c: char| !c.is_alphanumeric());
        let gone = !bare.is_empty() && !holds(&after, &spelled(bare)) && !JOINS.contains(&bare.to_lowercase().as_str());
        match gone {
            true => runs.last_mut().unwrap().push(bare),
            false => runs.push(Vec::new()),
        }
    }
    runs.iter().filter(|run| !run.is_empty()).map(|run| run.join(" ")).collect()
}

/// The names that stand right behind a word for someone the user works with: "klien Harapan
/// Jaya". Vestra may not hold them anywhere, so only the message says that they are private.
pub(in crate::pages) fn beside(question: &str) -> Vec<String> {
    const WITH: &[&str] = &[
        "klien", "client", "pelanggan", "customer", "karyawan", "pegawai", "pasien", "invoice", "bos", "atasan", "vendor",
    ];
    let tokens: Vec<&str> = question.split_whitespace().collect();
    let bare = |token: &str| token.trim_matches(|c: char| !c.is_alphanumeric()).to_owned();
    let named = |token: &&&str| bare(token).starts_with(char::is_uppercase);
    let after = |at: usize| tokens[at + 1..].iter().take_while(named).take(4).map(|token| spelled(token)).collect::<Vec<_>>().join(" ");
    let held = tokens.iter().enumerate().filter(|(_, token)| WITH.contains(&bare(token).to_lowercase().as_str()));
    held.map(|(at, _)| after(at)).filter(|name| !name.is_empty()).collect()
}

/// Whether the words still say what to look for, after the private ones were taken out: at
/// least one of them has to come from the user's own message.
pub(in crate::pages) fn says_what(words: &str, asked: &str) -> bool {
    const EMPTY: &[&str] = &[
        "info", "infonya", "informasi", "soal", "tentang", "about", "detail", "data", "terbaru", "latest", "tolong", "please",
        "siapa", "berapa", "kapan", "gimana", "bagaimana", "yang", "what", "with", "from", "mana", "untuk",
    ];
    let typed = spelled(&query(asked));
    let kept = spelled(words);
    kept.split(' ').any(|word| {
        word.chars().count() > 2 && holds(&typed, word) && !EMPTY.contains(&word) && !VERBS.contains(&word) && !TIMES.contains(&word)
    })
}

/// A word that names nobody: a place, a month, a year, a kind of work.
pub(in crate::pages) fn plain_fact(word: &str) -> bool {
    const WORK: &[&str] = &[
        "business", "bisnis", "bank", "banking", "perbankan", "finance", "keuangan", "software", "system", "systems", "sistem",
        "remote", "hybrid", "senior", "junior", "lead", "staff", "officer", "specialist", "consultant", "konsultan", "career",
        "careers", "karier", "karir", "kerja", "jobs", "work", "company", "perusahaan", "official", "resmi", "website",
    ];
    const MONTHS: &[&str] = &[
        "januari", "februari", "maret", "april", "juni", "juli", "agustus", "september", "oktober", "november", "desember",
        "january", "february", "march", "june", "july", "august", "october", "december",
    ];
    const FIELDS: &[&str] = &[
        "treasury", "settlement", "risk", "risiko", "credit", "kredit", "audit", "pajak", "legal", "hukum", "trading", "dealer",
        "operations", "operation", "operasional", "accounting", "akuntansi", "insurance", "asuransi", "teknologi", "technology",
        "digital", "security", "keamanan", "cloud", "data", "network", "jaringan", "hardware", "produksi", "logistik", "logistics",
        "pendidikan", "education", "kesehatan", "health", "pariwisata", "travel", "restoran", "restaurant", "konstruksi",
        "construction", "energi", "energy", "retail", "design", "desain", "media", "marketing", "pemasaran", "sales", "penjualan",
    ];
    // Words that a search is made of, whatever it is about. A note that holds one is no reason to
    // leave it out.
    const SEARCHED: &[&str] = &[
        "aplikasi", "application", "project", "proyek", "task", "tugas", "kantor", "office", "rumah", "home", "toko", "store", "shop",
        "laptop", "komputer", "computer", "printer", "handphone", "kamera", "camera", "monitor", "motor", "mobil", "sepeda",
        "terbaik", "best", "terbaru", "newest", "murah", "cheap", "termurah", "mahal", "gratis", "free", "bagus", "good", "ringan",
        "review", "ulasan", "rekomendasi", "recommendation", "recommended", "perbandingan", "bandingkan", "comparison", "compare",
        "versus", "spesifikasi", "specs", "fitur", "features", "kelebihan", "kekurangan", "pros", "cons", "cara", "tutorial",
        "panduan", "guide", "contoh", "example", "examples", "template", "tips", "syarat", "requirements", "requirement",
        "jadwal", "schedule", "lokasi", "location", "alamat", "address", "kontak", "contact", "online", "offline", "internet",
        "daftar", "list", "jenis", "types", "ukuran", "size", "warna", "color", "bahan", "material", "resep", "recipe", "manfaat",
        "benefits", "arti", "meaning", "definisi", "definition", "sejarah", "history", "proses", "process", "management",
        "manajemen", "tools", "platform", "layanan", "service", "services", "produk", "product", "products", "paket", "package",
        "promo", "diskon", "discount", "beli", "sewa", "rent", "jual", "sell", "pengalaman", "experience", "tahun", "years", "year",
        "bulan", "month", "minggu", "week", "hari", "days", "untuk", "dengan", "tanpa", "yang", "dari", "pada", "atau", "karena",
        "with", "without", "from", "that", "this", "your", "about", "between", "into", "over", "near", "dekat", "dalam", "luar",
        "baru", "lama", "besar", "kecil", "open", "opening", "openings", "apply", "lamar", "lamaran", "vacancies", "recruitment",
        "rekrutmen", "karyawan", "pegawai", "employee",
    ];
    let named = [PLACES, ROLES].iter().any(|list| list.iter().any(|term| holds(term, word)));
    named || [WORK, FIELDS, SEARCHED].iter().any(|list| list.contains(&word)) || MONTHS.contains(&word) || year(word).is_some() || common(word)
}

/// A pasted link without the marks around it and without the campaign tags behind it.
fn link(raw: &str) -> String {
    let bare = raw.trim_end_matches(['?', '!', ',', '.', ')', ';', ':']);
    let Ok(mut url) = Url::parse(bare) else {
        return raw.to_owned();
    };
    let tag = |key: &str| {
        key.starts_with("utm_") || ["fbclid", "gclid", "igshid", "si", "ref", "source"].contains(&key)
    };
    if url.query_pairs().any(|(key, _)| tag(&key)) {
        let kept: Vec<(String, String)> = url
            .query_pairs()
            .filter(|(key, _)| !tag(key))
            .map(|(key, value)| (key.into_owned(), value.into_owned()))
            .collect();
        url.set_query(None);
        if !kept.is_empty() {
            url.query_pairs_mut().extend_pairs(kept);
        }
    } else if url.fragment().is_none() {
        return bare.to_owned();
    }
    url.set_fragment(None);
    url.into()
}

const PLACES: &[&str] = &[
    "jakarta", "bandung", "surabaya", "medan", "semarang", "yogyakarta", "jogja", "solo",
    "surakarta", "malang", "denpasar", "bali", "makassar", "palembang", "bogor", "depok",
    "bekasi", "tangerang", "padang", "pekanbaru", "batam", "banjarmasin", "balikpapan",
    "samarinda", "pontianak", "manado", "ambon", "jayapura", "mataram", "kupang", "lampung",
    "indonesia", "malaysia", "kuala lumpur", "singapore", "singapura", "thailand", "bangkok",
    "japan", "jepang", "tokyo", "osaka", "seoul", "korea", "china", "beijing", "india", "delhi",
    "australia", "sydney", "melbourne", "london", "paris", "berlin", "amsterdam", "new york",
    "los angeles", "dubai", "mecca", "mekah",
];
const TIMES: &[&str] = &[
    "hari ini", "saat ini", "tahun ini", "bulan ini", "minggu ini", "sekarang", "terbaru",
    "terkini", "besok", "lusa", "kemarin", "this year", "today", "tomorrow", "yesterday", "now",
    "latest", "current",
];

/// `text` without the first place where `phrase` stands as whole words.
fn drop_phrase(text: &str, phrase: &str) -> String {
    let lower = text.to_lowercase();
    // Lowercasing can move byte positions in a few scripts. Then the text stays as it is.
    let Some(at) = spot(&lower, phrase).filter(|_| lower.len() == text.len()) else {
        return text.to_owned();
    };
    match (text.get(..at), text.get(at + phrase.len()..)) {
        (Some(before), Some(after)) => {
            let joined = format!("{before} {after}");
            joined.split_whitespace().collect::<Vec<_>>().join(" ")
        }
        _ => text.to_owned(),
    }
}

/// Completes a short follow-up such as "kalau tahun lalu?" with the previous search.
pub(in crate::pages) fn followup(last: &str, prompt: &str, this_year: i32) -> Option<String> {
    let text = plain(prompt);
    let text = text.trim_end_matches(['?', '!', '.', ' ']);
    if parts(text).len() > 8 || last.trim().is_empty() || last.contains("://") {
        return None;
    }
    let mut rest = text;
    // A time or a place alone is a follow-up of its own.
    let mut led = TIMES.contains(&text) || PLACES.contains(&text);
    for _ in 0..4 {
        let Some(tail) = [
            "bagaimana dengan", "gimana dengan", "how about", "what about", "bandingkan dengan",
            "compare with", "compare to", "kalau yang", "kalau", "kalo", "terus", "trus",
            "gimana", "bagaimana", "and", "dan", "yang", "untuk", "for", "di", "in", "dengan",
        ]
        .iter()
        .find_map(|lead| rest.strip_prefix(lead).filter(|s| s.is_empty() || s.starts_with(' ')))
        else {
            break;
        };
        // "Di Bandung" alone is a follow-up only as the start of a very short message.
        led |= !matches!(rest.split(' ').next(), Some("for" | "untuk" | "dan" | "and"))
            || parts(text).len() <= 4;
        rest = tail.trim_start();
    }
    // "Terus gimana dong?" names nothing to search for.
    let fillers = ["dong", "ya", "sih", "nih", "deh", "bro", "please"];
    while let Some(last) = rest.split(' ').next_back().filter(|last| fillers.contains(last)) {
        rest = rest[..rest.len() - last.len()].trim_end();
    }
    if !led || rest.is_empty() || parts(rest).len() > 4 {
        return None;
    }
    let past = mentions(rest, &["tahun lalu", "tahun sebelumnya", "last year", "previous year"]);
    let compares = mentions(text, &["bandingkan", "compare"]);
    let named = parts(rest).iter().find_map(|w| year(w));
    let time = past || named.is_some() || TIMES.contains(&rest);
    let place = PLACES.iter().find(|place| holds(rest, place));
    // Anything else must be a bare name, so "kalau gagal, ulangi" is not taken for a search.
    if !time
        && place.is_none()
        && (own(rest) || parts(rest).len() > 3 || text.contains(',') || !prompt.trim().ends_with('?'))
    {
        return None;
    }
    let mut base = last.trim_end_matches(['?', '!', '.']).to_owned();
    if time {
        let held = parts(&base.to_lowercase()).iter().find_map(|w| year(w));
        for phrase in TIMES {
            base = drop_phrase(&base, phrase);
        }
        if let Some(held) = held {
            base = drop_phrase(&base, &held.to_string());
        }
        if base.is_empty() {
            return None;
        }
        let from = held.unwrap_or(this_year);
        return Some(match (past, compares, named) {
            (true, true, _) => format!("{base} {} {from}", from - 1),
            (true, false, _) => format!("{base} {}", from - 1),
            (_, _, Some(named)) => format!("{base} {named}"),
            _ => format!("{base} {rest}"),
        });
    }
    if place.is_some() {
        for old in PLACES {
            base = drop_phrase(&base, &format!("di {old}"));
            base = drop_phrase(&base, &format!("in {old}"));
            base = drop_phrase(&base, old);
        }
    }
    Some(format!("{base} {rest}"))
}

#[cfg(test)]
#[path = "intent_tests.rs"]
mod tests;
