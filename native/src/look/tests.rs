//! What a bot may read outside Vestra, tried on real folders, documents and pages served here.

use super::*;
use std::io::{Read, Write};
use std::net::TcpListener;

/// A folder of the user, without the leading dot that marks a program's own folder.
fn folder() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::Builder::new().prefix("look").tempdir().unwrap();
    let path = real(dir.path()).unwrap();
    (dir, path)
}

fn put(folder: &Path, name: &str, text: &str) {
    let path = folder.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn said(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn allowed(folders: &[&Path]) -> Reach {
    Reach { folders: folders.iter().map(|path| path.to_path_buf()).collect(), ..Reach::default() }
}

fn see(look: &Look, reach: &Reach, asked: &str) -> String {
    match read(look, reach, asked, &|| false) {
        Ok(text) => text,
        Err(Shut::Need(need)) => panic!("needs {need:?}"),
        Err(Shut::Failed(why)) => panic!("{why}"),
    }
}

fn refused(look: &Look, reach: &Reach, asked: &str) -> String {
    match read(look, reach, asked, &|| false) {
        Err(Shut::Failed(why)) => why,
        Err(Shut::Need(need)) => panic!("needs {need:?}"),
        Ok(text) => panic!("{text}"),
    }
}

#[test]
fn names_that_stand_for_passwords_and_program_settings_are_never_read() {
    for name in [
        ".env", ".ssh", "AppData", "Windows", "server.pem", "Kunci.KDBX", "vpn.ovpn", "Password kantor.xlsx", "kata sandi.txt",
        "client_secret.json", "credentials.json", "id_rsa", "id_rsa.pub", "Login Data", "Cookies", "token-api.txt", "PIN",
    ] {
        assert!(secret_name(name), "{name}");
    }
    for name in ["Laporan 2026.pdf", "keuangan.xlsx", "monkey.png", "Keynote.pptx", "resep.txt", "Pinjaman.docx", "windows 11 tips.txt"] {
        assert!(!secret_name(name), "{name}");
    }
}

#[test]
fn a_folder_is_listed_without_what_is_kept_back() {
    let (_dir, here) = folder();
    put(&here, "Faktur Maret.txt", "Total Rp4.200.000");
    put(&here, "Password bank.txt", "rahasia");
    put(&here, ".env", "KEY=1");
    put(&here, "Foto/kucing.txt", "meong");
    let look = Look::Folder(said(&here));
    assert_eq!(missing(&look, &Reach::default(), ""), Some(Need::Folders(vec![here.clone()])));
    let text = see(&look, &allowed(&[&here]), "");
    assert!(text.starts_with(&format!("Folder {}: 1 folders, 1 files", said(&here))), "{text}");
    assert!(text.contains("Faktur Maret.txt | 17 B") && text.contains("[folder] Foto"), "{text}");
    assert!(!text.contains("Password") && !text.contains(".env") && !text.contains("rahasia"), "{text}");
    assert!(text.contains("1 items are not shown"), "{text}");
}

#[test]
fn a_permission_covers_what_lies_below_the_folder_and_nothing_else() {
    let (_dir, here) = folder();
    let (_other, there) = folder();
    put(&here, "Kerja/laporan.txt", "Laba naik");
    put(&here, "Kerja 2/lain.txt", "Tetangga");
    put(&there, "pribadi.txt", "Bukan untuk bot");
    let work = here.join("Kerja");
    let reach = allowed(&[&work]);
    assert!(see(&Look::File(said(&work.join("laporan.txt"))), &reach, "").contains("Laba naik"));
    // A folder with a similar name, one above it and a way around are all asked for.
    for (path, folder) in [
        (here.join("Kerja 2").join("lain.txt"), here.join("Kerja 2")),
        (there.join("pribadi.txt"), there.clone()),
        (work.join("..").join("Kerja 2").join("lain.txt"), here.join("Kerja 2")),
    ] {
        let look = Look::File(said(&path));
        assert_eq!(missing(&look, &reach, ""), Some(Need::Folders(vec![folder])), "{}", path.display());
        assert!(matches!(read(&look, &reach, "", &|| false), Err(Shut::Need(_))));
    }
    // A link inside the allowed folder leads outside of it, so it needs a permission too.
    #[cfg(windows)]
    {
        let link = work.join("jalan pintas");
        let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&link).arg(&there).output().unwrap();
        assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
        let look = Look::File(said(&link.join("pribadi.txt")));
        assert_eq!(missing(&look, &reach, ""), Some(Need::Folders(vec![there.clone()])));
        assert!(!see(&Look::Folder(said(&work)), &reach, "").contains("jalan pintas"));
        let found = see(&Look::Find { words: "pribadi".into(), folder: Some(said(&work)) }, &reach, "");
        assert!(found.contains(": 0 found"), "{found}");
        std::fs::remove_dir(&link).unwrap();
    }
}

#[test]
fn files_are_found_by_their_name_and_by_their_text() {
    let (_dir, here) = folder();
    put(&here, "Kontrak sewa ruko.txt", "Berlaku dua tahun");
    put(&here, "arsip/catatan.md", "Rapat vendor\nHarga sewa ruko naik 5 persen\npassword wifi: melati88");
    put(&here, "arsip/lain.txt", "Tidak ada hubungannya");
    put(&here, "node_modules/paket/sewa ruko.txt", "Milik program");
    let reach = allowed(&[&here]);
    let look = Look::Find { words: "file sewa ruko".into(), folder: None };
    let text = see(&look, &reach, "");
    assert!(text.contains(": 2 found among 3 files"), "{text}");
    let (name, words) = (text.find("Kontrak sewa ruko.txt").unwrap(), text.find("catatan.md").unwrap());
    assert!(name < words, "a file with that name comes first: {text}");
    assert!(text.contains("    Harga sewa ruko naik 5 persen") && !text.contains("melati88") && !text.contains("lain.txt"), "{text}");
    let hidden = see(&Look::Find { words: "wifi".into(), folder: None }, &reach, "");
    assert!(hidden.contains("catatan.md") && !hidden.contains("melati88"), "{hidden}");
}

#[test]
fn a_folder_named_like_a_program_s_is_only_left_out_beside_a_program() {
    let (_dir, here) = folder();
    put(&here, "Vendor/Target/harga semen.txt", "Rp62.000");
    put(&here, "aplikasi/Cargo.toml", "[package]");
    put(&here, "aplikasi/target/harga semen.txt", "Milik program");
    let text = see(&Look::Find { words: "harga semen".into(), folder: None }, &allowed(&[&here]), "");
    assert!(text.contains(": 1 found among 2 files"), "{text}");
    assert!(text.contains(&said(&here.join("Vendor").join("Target").join("harga semen.txt"))), "{text}");
}

#[test]
fn a_file_named_without_its_folder_is_searched_for() {
    let (_dir, here) = folder();
    put(&here, "Kerja/2026/Anggaran dapur.txt", "Total Rp38.000.000");
    let reach = allowed(&[&here]);
    let text = see(&Look::File("Anggaran dapur.txt".into()), &reach, "");
    assert!(text.contains(": 1 found") && text.contains(&said(&here.join("Kerja").join("2026").join("Anggaran dapur.txt"))), "{text}");
    // Such a name is never looked for, wherever it lies.
    put(&here, "Kerja/password.txt", "rahasia");
    refused(&Look::File("password.txt".into()), &reach, "");
}

#[test]
fn a_search_that_finds_nothing_names_the_usual_folders_it_left_out() {
    let (_dir, here) = folder();
    put(&here, "resep.txt", "Soto");
    let there: Vec<_> = ["Documents", "Downloads", "Desktop"].into_iter().filter(|name| known(name).and_then(|path| real(&path)).is_some()).collect();
    let find = |words: &str, folder: Option<String>| see(&Look::Find { words: words.into(), folder }, &allowed(&[&here]), "");
    let none = find("kontrak sewa", None);
    assert!(there.iter().all(|name| none.contains(name)), "{none}");
    assert_eq!(none.contains("Not searched"), !there.is_empty(), "{none}");
    assert!(!find("resep", None).contains("Not searched"), "it was found");
    assert!(!find("kontrak sewa", Some(said(&here))).contains("Not searched"), "the folder was named");
}

#[cfg(windows)]
#[test]
fn a_drive_without_a_slash_is_its_top_folder() {
    for said in ["C:", "c:", "C:/", "C:\\"] {
        assert_eq!(goal(&Look::Folder(said.into()), &Reach::default(), ""), Ok(Goal::Folder("C:\\".into())), "{said}");
    }
}

#[test]
fn a_document_is_read_without_its_secrets_and_a_long_one_by_the_question() {
    let (_dir, here) = folder();
    let reach = allowed(&[&here]);
    put(&here, "jaringan.txt", "Nama wifi: Kantor\nPassword: melati88\nPIN = 1234\nIP printer 192.168.1.9\n-----BEGIN PRIVATE KEY-----\nabcd\n-----END PRIVATE KEY-----\nSelesai");
    let text = see(&Look::File(said(&here.join("jaringan.txt"))), &reach, "");
    assert!(text.contains("Nama wifi: Kantor") && text.contains("IP printer 192.168.1.9") && text.ends_with("Selesai"), "{text}");
    for secret in ["melati88", "1234", "abcd"] {
        assert!(!text.contains(secret), "{secret}: {text}");
    }

    // A table hides every row under such a column, and ordinary sentences stay.
    for (name, table) in [
        ("akun.csv", "Akun,User,Password,Catatan\nWifi,admin,melati88,lantai 2\nBank,mira,rahasia9,\n\nMasukkan email, password, lalu tekan Enter.\nPinjaman: 5 juta, bunga 2 persen"),
        ("akun.txt", "| Akun | Kata sandi wifi |\n|---|---|\n| Kantor | melati88 |\n| Rumah | rahasia9 |\n\nMasukkan email, password, lalu tekan Enter.\nPinjaman: 5 juta, bunga 2 persen"),
        ("akun2.txt", "Akun\tPIN ATM\nBCA\tmelati88\nCadangan\nBNI\trahasia9\nMasukkan email, password, lalu tekan Enter.\nPinjaman: 5 juta, bunga 2 persen"),
        ("akun3.txt", "password wifi kantor: melati88\nKata sandi\n\nrahasia9\nMasukkan email, password, lalu tekan Enter.\nPinjaman: 5 juta, bunga 2 persen"),
    ] {
        put(&here, name, table);
        let text = see(&Look::File(said(&here.join(name))), &reach, "");
        for secret in ["melati88", "rahasia9"] {
            assert!(!text.contains(secret), "{name}, {secret}: {text}");
        }
        for plain in ["Masukkan email, password, lalu tekan Enter.", "Pinjaman: 5 juta, bunga 2 persen"] {
            assert!(text.contains(plain), "{name}, {plain}: {text}");
        }
    }

    let mut long = String::from("Laporan tahunan Toko Maju\n");
    for line in 0..3_000 {
        long += &format!("Baris {line} tentang hal yang tidak ditanyakan\n");
        if line == 2_400 {
            long += "Total utang vendor per Desember Rp12.500.000\n";
        }
    }
    put(&here, "laporan.txt", &long);
    let text = see(&Look::File(said(&here.join("laporan.txt"))), &reach, "berapa total utang vendor?");
    assert!(text.contains("Laporan tahunan Toko Maju") && text.contains("Rp12.500.000"), "{}", &text[..400]);
    assert!(text.contains("closest to the question") && text.chars().count() < 15_000);

    std::fs::write(here.join("gambar.bin"), [0_u8, 159, 146, 150, 0, 1]).unwrap();
    refused(&Look::File(said(&here.join("gambar.bin"))), &reach, "");
}

#[test]
fn places_that_are_never_read_are_refused_before_anything_is_asked() {
    let (_dir, here) = folder();
    put(&here, ".ssh/id_rsa", "kunci");
    let reach = allowed(&[&here]);
    for path in [here.join(".ssh"), here.join(".ssh").join("id_rsa")] {
        let look = Look::File(said(&path));
        assert_eq!(missing(&look, &reach, ""), None);
        assert_eq!(refused(&look, &reach, ""), t(KEPT));
    }
    for path in [r"\\server\bagi\file.txt", "//server/bagi/file.txt", r"\/server/bagi/file.txt", r"/\server\bagi\file.txt"] {
        // Windows takes every one of them for a folder on another computer.
        #[cfg(windows)]
        assert!(std::path::Path::new(path).is_absolute() && vestra_core::on_network(std::path::Path::new(path)), "{path}");
        assert_eq!(refused(&Look::File(path.into()), &reach, ""), t("Folders on another computer cannot be read yet."));
    }
    let none = refused(&Look::File(said(&here.join("tidak ada.txt"))), &reach, "");
    assert!(none.contains("tidak ada.txt"), "{none}");
}

#[test]
fn a_permission_is_given_once_and_can_be_taken_back() {
    let mut reach = Reach::default();
    let needs = [Need::Folders(vec!["C:/A".into(), "C:/B".into()]), Need::Computer, Need::Site("192.168.1.1".into())];
    for need in needs.iter().chain(&needs) {
        reach.grant(need);
    }
    assert_eq!(reach.granted().len(), 4);
    let kept: Reach = serde_json::from_str(&serde_json::to_string(&reach).unwrap()).unwrap();
    assert_eq!(kept, reach);
    for need in reach.granted() {
        reach.revoke(&need);
    }
    assert_eq!(reach, Reach::default());
}

#[test]
fn only_pages_on_the_own_network_are_opened_here() {
    for own in ["192.168.1.1", "10.0.0.8", "172.16.4.1", "127.0.0.1", "100.70.1.2", "::1", "fd12::1"] {
        assert!(page::probe::inner(own), "{own}");
    }
    for other in ["8.8.8.8", "172.32.0.1", "169.254.169.254", "0.0.0.0", "100.128.0.1", "2001:4860::1", "::ffff:8.8.8.8"] {
        assert!(!page::probe::inner(other), "{other}");
    }
    let address = |said: &str, asked: &str| page::address(said, asked).map(String::from);
    assert_eq!(address("192.168.1.1", "").as_deref(), Ok("http://192.168.1.1/"));
    assert_eq!(address("https://nas.local:5001/", "").as_deref(), Ok("https://nas.local:5001/"));
    for said in ["8.8.8.8", "169.254.169.254/latest", "file:///C:/Users", "http://admin:rahasia@192.168.1.1/", "192.168.1.1 && del"] {
        assert!(address(said, said).is_err(), "{said}");
    }
    // Some addresses act as soon as they are opened. Only the user's own typing opens those.
    for said in ["192.168.1.1/reboot.cgi", "192.168.1.1/set?wifi=off"] {
        assert!(address(said, "cek router dong").is_err(), "{said}");
        assert!(address(said, &format!("buka {said}")).is_ok(), "{said}");
    }
    assert_eq!(public(&Look::Page("router".into())), None);
    assert_eq!(public(&Look::Page("192.168.1.1".into())), None);
    assert_eq!(public(&Look::Computer), None);
    // The name of a web page is known from its words alone.
    let named = |said: &str| named(&Look::Page(said.into()));
    assert_eq!(named("tugu.example/a").as_deref(), Some("https://tugu.example/a"));
    assert_eq!(named("http://tugu.example/a").as_deref(), Some("https://tugu.example/a"));
    for said in ["router", "192.168.1.1", "nas", "nas.local", "http://nas.local:5000/", "wiki.corp."] {
        assert_eq!(named(said), None, "{said}");
    }
}

type Pages = Vec<(&'static str, &'static str)>;

/// Serves whole responses by their path, and returns the host.
fn serve(pages: Pages) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let host = listener.local_addr().unwrap().to_string();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut seen = [0; 2048];
            let size = stream.read(&mut seen).unwrap_or(0);
            let asked = String::from_utf8_lossy(&seen[..size]).into_owned();
            let path = asked.split_whitespace().nth(1).unwrap_or("/").to_owned();
            let found = pages.iter().find(|(held, _)| *held == path).map_or("404 Not Found\n\nNo", |(_, page)| *page);
            let (head, body) = found.split_once("\n\n").unwrap();
            let head = head.replace('\n', "\r\n");
            write!(stream, "HTTP/1.1 {head}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len()).ok();
        }
    });
    host
}

const STATUS: &str = "200 OK\ncontent-type: text/html\n\n<html><head><title>Router Kantor</title><style>p{}</style></head><body><nav>Status Jaringan</nav>\
    <h1>Status</h1><table><tr><th>WAN</th><td>Terhubung</td></tr><tr><th>Perangkat</th><td>7</td></tr></table>\
    <p hidden>rahasia</p><p>Waktu menyala <b>3 hari</b> 4 jam</p><p>Password: melati88</p><script>var a=1</script></body></html>";

#[test]
fn a_page_on_the_own_network_is_read_after_the_user_allows_it() {
    let host = serve(vec![
        ("/", "302 Found\nLocation: /status\n\n"),
        ("/status", STATUS),
        ("/masuk", "200 OK\ncontent-type: text/html\n\n<h1>Router</h1><p>Silakan masuk dengan akun admin untuk melihat halaman ini lebih lanjut.</p><form><input type=\"password\"></form>"),
        ("/tolak", "401 Unauthorized\n\n"),
        ("/data", "200 OK\ncontent-type: application/json\n\n{\"suhu\":41}"),
        ("/foto", "200 OK\ncontent-type: image/png\n\nx"),
        ("/kosong", "200 OK\ncontent-type: text/html\n\n<div id=app></div>"),
    ]);
    let look = |path: &str| Look::Page(format!("{host}{path}"));
    let none = Reach::default();
    assert_eq!(missing(&look("/"), &none, ""), Some(Need::Site(host.clone())));
    assert!(matches!(read(&look("/"), &none, "", &|| false), Err(Shut::Need(Need::Site(_)))));
    let mut reach = none;
    reach.grant(&Need::Site(host.clone()));

    let text = see(&look("/"), &reach, "");
    assert!(text.starts_with(&format!("Page http://{host}/status Router Kantor\n\n")), "{text}");
    for line in ["WAN | Terhubung", "Perangkat | 7", "Waktu menyala 3 hari 4 jam"] {
        assert!(text.lines().any(|held| held == line), "{line}: {text}");
    }
    for gone in ["rahasia", "melati88", "var a", "p{}"] {
        assert!(!text.contains(gone), "{gone}: {text}");
    }
    assert!(see(&look("/data"), &reach, "").contains("{\"suhu\":41}"));
    // A page with a sign-in, or one that only a browser can show, opens a window for the user.
    for path in ["/masuk", "/tolak", "/kosong"] {
        match read(&look(path), &reach, "", &|| false) {
            Err(Shut::Need(Need::Window(url))) => assert_eq!(url.path(), path),
            Err(Shut::Need(need)) => panic!("{path}: {need:?}"),
            Err(Shut::Failed(why)) => panic!("{path}: {why}"),
            Ok(text) => panic!("{path}: {text}"),
        }
    }
    assert!(refused(&look("/tidakada"), &reach, "").contains("404"));
    refused(&look("/foto"), &reach, "");
    let gone = Look::Page("127.0.0.1:9".into());
    reach.grant(&Need::Site("127.0.0.1:9".into()));
    refused(&gone, &reach, "");
}

#[test]
fn a_page_cannot_lead_to_another_place_without_being_asked_for() {
    let other = serve(vec![("/", "200 OK\ncontent-type: text/plain\n\nIsi")]);
    let port = other.rsplit(':').next().unwrap();
    let page: &'static str = Box::leak(format!("302 Found\nLocation: http://localhost:{port}/\n\n").into_boxed_str());
    let away: &'static str = "302 Found\nLocation: http://8.8.8.8/\n\n";
    let host = serve(vec![("/", page), ("/luar", away)]);
    let mut reach = Reach::default();
    reach.grant(&Need::Site(host.clone()));
    let next = format!("localhost:{port}");
    match read(&Look::Page(host.clone()), &reach, "", &|| false) {
        Err(Shut::Need(need)) => assert_eq!(need, Need::Site(next.clone())),
        _ => panic!("it went on by itself"),
    }
    reach.grant(&Need::Site(next));
    assert!(see(&Look::Page(host.clone()), &reach, "").ends_with("Isi"));
    // A public address is never followed. The user sees the page in the window instead.
    assert!(matches!(read(&Look::Page(format!("{host}/luar")), &reach, "", &|| false), Err(Shut::Need(Need::Window(_)))));
}

#[test]
fn words_of_a_page_keep_their_order_and_rows() {
    let words = page::probe::words("<body>Halo <b>dunia</b><ul><li>Satu</li><li>Dua</li></ul><div style='display: none'>x</div><select><option>y</option></select>akhir</body>");
    assert_eq!(words, "Halo dunia\nSatu\nDua\nakhir");
}

/// Undoes what `frame` does to a message, and packs it the way a server answers.
fn plain(frame: &[u8]) -> Vec<u8> {
    let (size, at) = match frame[1] & 0x7f {
        126 => (u16::from_be_bytes([frame[2], frame[3]]) as usize, 4),
        127 => (u64::from_be_bytes(frame[2..10].try_into().unwrap()) as usize, 10),
        size => (size as usize, 2),
    };
    let mask = &frame[at..at + 4];
    let text: Vec<u8> = frame[at + 4..].iter().zip(mask.iter().cycle()).map(|(byte, mask)| byte ^ mask).collect();
    assert_eq!((text.len(), frame[0], frame[1] & 0x80), (size, 0x81, 0x80));
    text
}

fn packed(kind: u8, text: &[u8]) -> Vec<u8> {
    let mut out = vec![kind];
    match text.len() {
        n @ 0..126 => out.push(n as u8),
        n => {
            out.push(126);
            out.extend((n as u16).to_be_bytes());
        }
    }
    out.extend(text);
    out
}

#[test]
fn the_window_is_asked_and_answers_in_whole_messages() {
    for size in [0, 5, 125, 126, 300, 70_000] {
        let text = vec![b'a'; size];
        assert_eq!(plain(&window::frame(&text)), text);
    }
    // Parts, with a ping between them.
    let mut stream = [packed(0x01, b"hal"), packed(0x89, b"?"), packed(0x80, b"aman")].concat();
    stream.extend(packed(0x88, b""));
    let mut stream = stream.as_slice();
    assert_eq!(window::message(&mut stream).unwrap(), b"halaman");
    assert!(window::message(&mut stream).is_err(), "a closed window ends the reading");

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let served = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut seen = Vec::new();
        let mut byte = [0];
        while !seen.ends_with(b"\r\n\r\n") {
            stream.read_exact(&mut byte).unwrap();
            seen.push(byte[0]);
        }
        stream.write_all(b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\n\r\n").unwrap();
        let mut asked = vec![0; 4096];
        let size = stream.read(&mut asked).unwrap();
        let asked: serde_json::Value = serde_json::from_slice(&plain(&asked[..size])).unwrap();
        // An event of the browser may come before the answer.
        stream.write_all(&packed(0x81, br#"{"method":"Runtime.consoleAPICalled"}"#)).unwrap();
        stream.write_all(&packed(0x81, br#"{"id":1,"result":{"result":{"type":"string","value":"halo"}}}"#)).unwrap();
        (String::from_utf8(seen).unwrap(), asked)
    });
    let told = window::evaluate(port, "/devtools/page/1", "document.title").unwrap();
    let (head, asked) = served.join().unwrap();
    assert_eq!(told, "halo");
    assert!(head.starts_with("GET /devtools/page/1 HTTP/1.1\r\n"), "{head}");
    assert_eq!((asked["method"].as_str(), asked["params"]["expression"].as_str()), (Some("Runtime.evaluate"), Some("document.title")));
}

#[cfg(windows)]
#[test]
fn closing_the_window_ends_its_browser_and_leaves_nothing_behind() {
    let quiet = std::process::Stdio::null;
    let browser = std::process::Command::new("ping").args(["-n", "60", "127.0.0.1"]).stdout(quiet()).spawn().unwrap();
    let folder = window::pretend(browser);
    std::fs::write(folder.join("Cookies"), "session").unwrap();
    let started = std::time::Instant::now();
    close().unwrap().join().unwrap();
    assert!(!folder.exists());
    assert!(started.elapsed().as_secs() < 20, "it does not wait for the browser to end by itself");
    assert!(close().is_none(), "there is no window any more");
}

/// A browser lets go of its files a moment after it ended.
#[cfg(windows)]
#[test]
fn the_folder_of_the_window_goes_once_its_files_are_free() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("profile");
    std::fs::create_dir_all(&folder).unwrap();
    let held = std::fs::OpenOptions::new().write(true).create_new(true).share_mode(0).open(folder.join("Cookies")).unwrap();
    let freed = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(350));
        drop(held);
    });
    window::clear(&folder);
    freed.join().unwrap();
    assert!(!folder.exists());
}
