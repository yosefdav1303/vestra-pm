use super::*;

/// Written before anyone looked at how the rules would take them.
const PUBLIC: &[&str] = &[
    "berapa lama penerbangan jakarta ke tokyo",
    "syarat bikin paspor baru apa aja",
    "jarak bandung ke jogja berapa km",
    "siapa yang menang pemilu amerika 2024",
    "harga tiket masuk dufan weekend",
    "cara hitung pph 21 karyawan tahun 2026",
    "film apa yang lagi tayang di bioskop",
    "kode pos menteng jakarta pusat",
    "what time is it in new york now",
    "best laptop for video editing 2026",
    "how much is a tesla model 3",
    "apakah bank bca buka hari sabtu",
    "population of indonesia",
    "is whatsapp down",
    "tanggal berapa idul adha tahun depan",
    "nomor call center pln",
    "resep rendang padang",
    "kapan apple rilis iphone baru",
    "siapa pemenang ballon dor terakhir",
    "arti kata ephemeral",
];

/// A second list, written after the rules were widened with the first one and before its own
/// first run. Only this one says how the rules do on questions they have not seen.
const UNSEEN: &[&str] = &[
    "berapa ongkos taksi dari soetta ke sudirman",
    "gimana cara perpanjang sim online",
    "siapa rektor ui sekarang",
    "film terbaik sepanjang masa menurut imdb",
    "kapan gerhana matahari berikutnya",
    "berapa penduduk surabaya",
    "nama latin pohon jati",
    "apa itu stoikisme",
    "tol cisumdawu udah dibuka belum",
    "vaksin apa aja buat umroh",
    "who won the 2022 world cup",
    "how far is the moon",
    "do i need a visa for japan",
    "cheapest flights from jakarta to seoul",
    "when does daylight saving time end",
    "what is the tallest building in asia",
    "is ibuprofen safe during pregnancy",
    "train times london to paris",
    "how many calories in a banana",
    "who is the ceo of nvidia",
];
const UNSEEN_OWN: &[&str] = &[
    "kapan gue terakhir ngerjain desain poster",
    "udah berapa yang kelar minggu ini",
    "apa yang harus dikerjain duluan",
    "siapa yang belum bayar iuran",
    "cara gue ngatur waktu udah bener belum",
    "resep buat produktif dong",
    "berapa jam gue fokus kemarin",
    "mana yang paling mendesak",
    "kasih gue semangat",
    "how do i tell my boss i am late",
    "when did i finish the landing page",
    "who is assigned to the login bug",
    "what did we decide yesterday",
    "am i on track this week",
    "thanks, that is all",
    "perlu beli obat buat ibu",
    "bikin daftar negara buat dikunjungi",
    "distance between the logo and the title",
    "is the war room booked",
    "urus paspor besok jam 9",
];

/// The user's own work, small talk and writing. None of it may reach a search page unasked.
const OWN_WORK: &[&str] = &[
    "tugas gue yang belum kelar apa aja",
    "ringkas catatan rapat kemarin",
    "kapan deadline proposal klien",
    "buatkan email penawaran untuk pelanggan",
    "bantu gue bikin rencana minggu ini",
    "what should I work on next",
    "terjemahkan ke inggris: selamat pagi semua",
    "berapa tugas yang selesai bulan ini",
    "halo, apa kabar",
    "kasih ide nama toko kopi",
    "jelasin bedanya rest api sama graphql",
    "how do I prioritise my day",
    "siapa yang ngerjain desain homepage",
    "kenapa kode ini error: undefined is not a function",
    "write a short birthday message for my mom",
    "ingatkan gue bayar listrik tanggal 20",
    "apa isi file laporan keuangan",
    "harga jual produk gue harusnya berapa",
    "proyek mana yang paling telat",
    "tolong rapikan kalimat ini biar lebih sopan",
];

#[test]
fn the_twenty_measured_questions_are_searched_without_being_told_to() {
    let lines = include_str!("questions.txt").lines();
    for line in lines.filter(|line| !line.starts_with('#')) {
        let question = line.split_once('\t').unwrap().1;
        assert_eq!(need(question), Need::Web, "{question}");
        assert!(!sensitive(question), "{question}");
        assert!(!query(question).is_empty(), "{question}");
    }
}

#[test]
fn new_questions_never_send_the_users_own_work() {
    for words in OWN_WORK {
        assert_eq!(need(words), Need::No, "{words}");
    }
    // A question the rules miss still reaches the model, which can ask for a search.
    let missed: Vec<_> = PUBLIC.iter().filter(|words| need(words) == Need::No).collect();
    println!("{} of {} recognised, missed: {missed:#?}", PUBLIC.len() - missed.len(), PUBLIC.len());
    assert!(missed.len() <= PUBLIC.len() * 6 / 10, "{missed:#?}");
    for words in PUBLIC.iter().chain(UNSEEN) {
        assert!(!sensitive(words), "{words}");
    }
    let missed: Vec<_> = UNSEEN.iter().filter(|words| need(words) == Need::No).collect();
    println!("unseen: {} of {}, missed: {missed:#?}", UNSEEN.len() - missed.len(), UNSEEN.len());
    let sent: Vec<_> = UNSEEN_OWN.iter().filter(|w| need(w) == Need::Web && !sensitive(w)).collect();
    assert!(sent.is_empty(), "would be searched unasked: {sent:#?}");
    // Whatever the rules miss, the model can have searched in the user's own words.
    for words in ["berapa penduduk surabaya", "apa itu stoikisme", "how far is the moon"] {
        assert!(alone(words), "{words}");
    }
    for words in ["berapa lama itu?", "tulis dua kalimat tentang teh", "kapan deadline proposal klien",
        "berapa gaji gue seharusnya", "yang mana?", "udah berapa yang kelar minggu ini, tim?"] {
        assert!(!alone(words), "{words}");
    }
}

#[test]
fn a_request_for_the_web_can_be_worded_in_many_ways() {
    for (words, subject) in [
        ("Cari info beasiswa LPDP 2027 di internet", "info beasiswa LPDP 2027"),
        ("cari resep rendang di google dong", "resep rendang"),
        ("Harga kopi arabika, cek internet dong", "Harga kopi arabika"),
        ("tolong cariin di web jadwal kereta bandung", "jadwal kereta bandung"),
        ("look up the EU AI act online please", "the EU AI act"),
        ("Search the web for C++ 20", "C++ 20"),
    ] {
        assert!(wants(words), "{words}");
        assert_eq!(query(words), subject, "{words}");
    }
    for words in [
        "Cari tugas di web project",
        "find an online course module in my notes",
        "cek di web klien, tombolnya rusak",
        "Buat tugas desain web",
        "kenapa internet di kantor mati",
    ] {
        assert!(!wants(words), "{words}");
    }
}

/// Vestra looks at the computer and the network itself, so their owner's words stay off the web.
#[test]
fn a_message_about_this_computer_is_not_for_the_web() {
    for words in [
        "cek internet rumah gue kenapa lemot",
        "cek internet dong, putus-putus",
        "cek kenapa laptop gue nggak bisa online",
        "cek kenapa internet di kantor mati",
        "check my router, the internet is slow",
        "ada file apa aja di folder download gue?",
        "how much disk space is left on this computer?",
        "buka 192.168.1.1",
        "baca isi komputer",
        "vestra, cek laptop gue dong",
        "buka router",
        "cek laptop dong",
        "tolong cek koneksi internet",
        "buka halaman admin router",
        "akses website router saya dong",
        "bacain pdf kontrak di download",
        "buka https://intranet.local/absen",
        "buka http://nas:5000",
    ] {
        assert!(on_device(words) && !wants(words) && need(words) == Need::No, "{words}");
    }
    assert!(!reads("ringkas https://192.168.1.1/status") && !reads("ringkas https://intranet.local/absen"));
    assert!(reads("ringkas https://example.com/status"));
    // The web is still searched when the user says so.
    for words in [
        "cari di internet cara install printer di laptop gue",
        "cari di google harga router buat rumah",
        "harga beras, cek internet dong",
        "cari promo tiket online",
    ] {
        assert!(wants(words) && !on_device(words), "{words}");
    }
    for words in [
        "best laptop for video editing 2026",
        "harga router terbaik 2026",
        "cek laptop gaming terbaik 2026",
        "cek harga router",
        "kapan gue servis laptop gue?",
        "siapa yang pinjem laptop gue",
        "catatan servis laptop gue di mana",
        "buka task servis laptop ini",
        "cari kontrak laptop gue di vestra",
        "berita internet mati di papua hari ini",
        "what is new in this project",
    ] {
        assert!(!on_device(words), "{words}");
    }
}

#[test]
fn a_question_about_something_said_before_or_a_routine_is_not_searched() {
    for words in [
        "Gunung itu tingginya berapa?",
        "Is this release stable?",
        "harga emas setiap pagi",
        "every monday tell me the gold price",
        "buat catatan harga emas",
        "jangan cari di web, harga emas berapa",
    ] {
        assert_eq!(need(words), Need::No, "{words}");
    }
    assert_eq!(need("What is the latest SQLite version?"), Need::Unsure);
}

#[test]
fn private_words_are_told_from_public_ones() {
    for words in [
        "harga saham untuk project saya",
        "gaji karyawan PT Maju",
        "cek email klien",
        "apa isi di PDF ini",
        "berkas terakhir",
        "my invoice total",
        "alamat rumahku",
        "ringkas catatan rapat",
        "send the numbers from the spreadsheet",
    ] {
        assert!(sensitive(words), "{words}");
    }
    for words in [
        "template invoice gratis",
        "kenapa kita harus tidur",
        "siapa presiden kita",
        "apa itu file json",
        "email marketing tips",
        "saya mau tahu harga emas",
        "zoom meeting limit",
        "kalender 2027",
    ] {
        assert!(!sensitive(words), "{words}");
    }
}

#[test]
fn a_secret_is_never_sent_even_after_a_press() {
    for words in [
        "sk-abc123",
        "password wifi kantor: melati88",
        "0812 3456 7890",
        "1234567890123456",
        "laporan-gaji.xlsx",
        "a@example.com",
        "https://example.com/?token=abc",
        "https://127.0.0.1/",
        "C:\\Users\\x",
    ] {
        assert!(secret(words), "{words}");
    }
    for words in [
        "2023 2024 2025",
        "1.500.000.000 rupiah berapa dolar",
        "24-12-2026",
        "http 429",
        "node.js 24",
        "https://example.com/berita?id=12",
    ] {
        assert!(!secret(words), "{words}");
    }
}

#[test]
fn only_the_public_half_of_a_mixed_request_is_offered() {
    assert_eq!(public_half("kurs dolar hari ini buat invoice klien").as_deref(), Some("kurs dolar hari ini"));
    assert_eq!(public_half("harga emas untuk laporan gue").as_deref(), Some("harga emas"));
    assert_eq!(public_half("ringkas rapat untuk klien"), None);
    let names = ["toko lestari".to_owned()];
    assert_eq!(without_private("harga kopi Toko Lestari di PDF klien", &names), "harga kopi");
    assert_eq!(without_private("gaji saya", &[]), "gaji");
}

#[test]
fn a_link_loses_its_campaign_tags_and_nothing_else() {
    assert_eq!(
        query("ringkas https://news.example/a?id=7&utm_source=x&fbclid=y."),
        "ringkas https://news.example/a?id=7"
    );
    assert_eq!(query("https://news.example/Path_(x)"), "https://news.example/Path_(x");
    assert!(reads("ringkas https://news.example/a") && !reads("buat tugas dari https://news.example/a"));
}

#[test]
fn a_short_reply_goes_on_with_the_last_search() {
    for (last, reply, next) in [
        ("harga emas antam hari ini", "kalau kemarin?", "harga emas antam kemarin"),
        ("cuaca jakarta besok", "di Bandung?", "cuaca besok bandung"),
        ("cuaca jakarta besok", "surabaya", "cuaca besok surabaya"),
        ("berapa tinggi monas", "kalau eiffel?", "berapa tinggi monas eiffel"),
        ("inflasi indonesia 2025", "how about 2023?", "inflasi indonesia 2023"),
    ] {
        assert_eq!(followup(last, reply, 2026).as_deref(), Some(next), "{reply}");
    }
    for reply in [
        "terus gimana dong?",
        "kalau gagal, ulangi",
        "oke makasih",
        "kalau tugas gue?",
        "buat tugas dari ini",
        "simpan ke catatan",
    ] {
        assert_eq!(followup("harga emas antam hari ini", reply, 2026), None, "{reply}");
    }
}

#[test]
fn public_pay_is_searched_and_a_payroll_is_not() {
    for words in [
        "berapa kisaran gaji backend engineer di Jakarta?",
        "cariin kisaran gaji data analyst jakarta",
        "Rata-rata gaji karyawan di Jakarta berapa?",
        "kisaran gaji fresh graduate akuntansi 2026",
        "what is the average salary of a nurse in Singapore?",
    ] {
        assert!(need(words) == Need::Web && !sensitive(words), "{words}");
    }
    assert_eq!(query("berapa kisaran gaji backend engineer di Jakarta?"), "berapa kisaran gaji backend engineer di Jakarta");
    // It may be about one person, so the words are shown before they leave.
    assert_eq!(need("gaji programmer di jakarta berapa?"), Need::Unsure);
    for words in [
        "cek kisaran gaji dari data payroll internal",
        "cari di web slip gaji Budi",
        "berapa kisaran gaji di kantor ini?",
        "bandingin gaji tim kita sama kisaran pasar",
        "gaji karyawan PT Maju",
        "berapa gaji gue seharusnya",
        "average salary from our payroll data",
    ] {
        assert!(sensitive(words), "{words}");
    }
    for words in ["gue mau nego kisaran gaji sama hrd besok", "gaji Budi berapa?", "buatkan tugas riset kisaran gaji developer"] {
        assert_eq!(need(words), Need::No, "{words}");
    }
}

#[test]
fn an_address_counts_without_its_https() {
    for (word, address) in [
        ("vstra.id", "https://vstra.id/"),
        ("vstra.id?", "https://vstra.id/"),
        ("(www.example.com/harga),", "https://www.example.com/harga"),
        ("Tokopedia.com", "https://tokopedia.com/"),
    ] {
        assert_eq!(typed_site(word).map(String::from).as_deref(), Some(address), "{word}");
    }
    for word in ["node.js", "laporan.pdf", "main.rs", "a@example.com", "2.5", "3.id", "rp.500", "nas.local", "contoh.com:8080", "x.com?token=abc", "dr.", "kerja.dong"] {
        assert_eq!(typed_site(word), None, "{word}");
    }
    for words in ["vstra.id itu apa?", "cek vstra.id dong", "ringkas www.example.com/harga", "buka vstra.id/pricing."] {
        assert_eq!(need(words), Need::Web, "{words}");
    }
    for words in ["website klien acme.co.id error kenapa?", "meeting sama acme.com jam 3", "buat tugas dari vstra.id", "what is node.js 24?", "jangan buka internet, vstra.id itu apa?"] {
        assert!(need(words) != Need::Web || sensitive(words), "{words}");
    }
}

#[test]
fn a_question_about_openings_is_public_and_searched_in_clean_words() {
    for (asked, words) in [
        ("ada lowongna untuk Treasury Banking ga ya", "lowongan untuk Treasury Banking"),
        ("ada lowongan kasir gak?", "lowongan kasir"),
        ("Ada loker analis di Bandung?", "loker analis di Bandung"),
        ("loker bandung", "loker bandung"),
        ("beasiswa S2 2027", "beasiswa S2 2027"),
        ("any job openings for data analyst in Singapore?", "any job openings for data analyst in Singapore"),
    ] {
        assert_eq!(need(asked), Need::Web, "{asked}");
        assert!(seeks_opening(asked) && !sensitive(asked), "{asked}");
        assert_eq!(query(asked), words);
    }
    for own in [
        "buat task cari lowongan",
        "bikin notes soal lowongan",
        "lowongan di proyek saya apa aja",
        "tolong rekap lowongan yang sudah aku simpan",
        "ringkas lowongan ini",
        "ada rapat ga ya hari ini",
        "ingetin gue tiap pagi cek lowongan",
    ] {
        assert!(!seeks_opening(own), "{own}");
        assert_eq!(need(own), Need::No, "{own}");
    }
}

#[test]
fn private_words_leave_a_search_and_the_rest_stays() {
    let phrases = |list: &[&str]| list.iter().map(|word| (*word).to_owned()).collect::<Vec<_>>();
    for (words, private, kept, left) in [
        ("lowongan Business Analyst OPICS-Upgrade Jakarta", vec!["opics upgrade"], "lowongan Business Analyst Jakarta", vec!["OPICS-Upgrade"]),
        ("harga sewa kantor untuk klien Harapan Jaya", vec!["harapan jaya"], "harga sewa kantor", vec!["Harapan Jaya"]),
        ("OPICS (opics) treasury", vec!["opics"], "treasury", vec!["OPICS opics"]),
        ("harga emas", vec!["perak"], "harga emas", vec![]),
        ("Harapan Jaya", vec!["harapan jaya"], "", vec!["Harapan Jaya"]),
    ] {
        let shorter = without(words, &phrases(&private));
        assert_eq!(shorter, kept, "{words}");
        assert_eq!(left_out(words, &shorter), left, "{words}");
    }
    assert_eq!(beside("cari info klien Harapan Jaya terbaru dong"), ["harapan jaya"]);
    assert!(beside("harga semen buat klien").is_empty());
    assert!(!says_what("info terbaru", "cari info klien Harapan Jaya terbaru dong"));
    assert!(says_what("harga sewa kantor", "berapa harga sewa kantor buat klien X"));
    assert!(plain_fact("analyst") && plain_fact("lumpur") && plain_fact("2027") && !plain_fact("opics"));
}
