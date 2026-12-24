//! Reads everyday spelling, Indonesian or English, as one word per meaning. The typed text
//! is kept beside it, so a title or a search term never changes.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;
use std::sync::LazyLock;

/// The words of a title or a project name.
pub(super) type Name = Rc<Vec<String>>;

/// The word used below, and the ways people type it.
const VOCABULARY: &[(&str, &str)] = &[
    ("tugas", "tugas tugasku tugasnya task tasks todo to-do kerjaan kerjaanku kerjaannya pekerjaan tgas tugasan todos to-dos chore chores assignment assignments"),
    ("subtugas", "subtask subtasks subtugas sub-task sub-tugas"),
    ("proyek", "proyek proyekku proyeknya project projects projek projekku projeknya"),
    ("catatan", "catatan catatanku catatannya catetan note notes ctt catetanku memo memos"),
    ("file", "file files filenya berkas dokumen document documents"),
    ("sprint", "sprint sprints"),
    ("kalender", "kalender calendar jadwal jadwalku jadwalnya agenda agendaku acara event events schedule"),
    ("rapat", "rapat meeting meetings miting meet"),
    ("pengingat", "pengingat pengingatku reminder reminders"),
    ("fokus", "fokus focus focused ngefokus fokusku"),
    ("berapa", "berapa brp brapa berape jumlah jumlahnya total banyaknya"),
    ("many", "many"),
    ("much", "much long"),
    ("belum", "belum belom blm blom belon blum unfinished incomplete pending outstanding undone"),
    ("tidak", "tidak gak ga nggak enggak ngga gk tdk ndak tak kagak kaga engga enggak not no don't doesn't haven't hasn't isn't aren't didn't"),
    ("tanpa", "tanpa without"),
    ("bukan", "bukan jangan"),
    ("kecuali", "kecuali selain except besides excluding"),
    ("selesai", "selesai selese kelar beres rampung tuntas done complete completed finish finished diselesaikan terselesaikan"),
    ("selesaikan", "selesaikan selesaiin selesein selesain"),
    ("telat", "telat terlambat overdue late kelewat terlewat nunggak molor ngaret mangkrak nyangkut keteteran"),
    ("lewat", "lewat past"),
    ("tenggat", "tenggat tenggatnya deadline deadlines deadlinenya due dl ddl dedlen dedline"),
    ("jatuh", "jatuh"),
    ("tempo", "tempo temponya"),
    ("batas", "batas"),
    ("waktu", "waktu time"),
    ("hari", "hari harian day days hr"),
    ("harinya", "today tdy"),
    ("ini", "ini this current currently"),
    ("besok", "besok besuk tomorrow tmrw tmr esok besoknya"),
    ("lusa", "lusa"),
    ("kemarin", "kemarin kemaren kmrn yesterday"),
    ("minggu", "minggu mingguan mgg"),
    ("pekan", "pekan week weeks"),
    ("weekend", "weekend"),
    ("bulan", "bulan month months bln"),
    ("tahun", "tahun year thn"),
    ("depan", "depan next dpn mendatang berikutnya upcoming"),
    ("lalu", "lalu last ago kemaren2"),
    ("terakhir", "terakhir belakangan"),
    ("akhir", "akhir end"),
    ("awal", "awal beginning"),
    ("lagi", "lagi lg again"),
    ("seminggu", "seminggu sepekan"),
    ("sebulan", "sebulan"),
    ("senin", "senin monday mon"),
    ("selasa", "selasa tuesday tue"),
    ("rabu", "rabu wednesday wed"),
    ("kamis", "kamis thursday thu"),
    ("jumat", "jumat jum'at jumaat friday fri jmt"),
    ("sabtu", "sabtu saturday sat"),
    ("sunday", "sunday ahad"),
    ("tanggal", "tanggal tgl date"),
    ("jam", "jam pukul pkl"),
    ("menit", "menit minute minutes"),
    ("hours", "hour hours"),
    ("tengah", "setengah half"),
    ("pagi", "pagi morning"),
    ("siang", "siang afternoon noon"),
    ("sore", "sore evening petang"),
    ("malam", "malam malem night tonight"),
    ("nanti", "nanti ntar"),
    ("prioritas", "prioritas prioritasnya prio priority priorities"),
    ("urgent", "urgent mendesak genting darurat urgen asap critical segera gawat"),
    ("tinggi", "tinggi high"),
    ("penting", "penting important terpenting pentingnya krusial"),
    ("sedang", "sedang medium normal"),
    ("rendah", "rendah low"),
    ("dikerjakan", "dikerjakan dikerjain digarap ngerjain mengerjakan progress progres progressnya progresnya wip in-progress"),
    ("kerja", "kerjakan kerjain kerja work working garap lakukan"),
    ("dimulai", "dimulai started sentuh pegang"),
    ("mulai", "mulai start begin memulai"),
    ("berjalan", "berjalan jalan ongoing"),
    ("review", "review direview ditinjau reviewed tinjau"),
    ("backlog", "backlog"),
    ("batal", "batal dibatalkan cancelled canceled dibatalin"),
    ("batalkan", "batalkan batalin cancel"),
    ("terbuka", "terbuka open aktif active"),
    ("sisa", "sisa sisanya remaining left tersisa nyisa"),
    ("semua", "semua seluruh semuanya all every"),
    ("buat", "buat bwt bikin buatkan buatin bikinin bikinkan create make add tambah tambahkan tambahin nambah"),
    ("catat", "catat catet catetin catatkan"),
    ("ingatkan", "ingatkan ingetin ingatin remind ingetkan"),
    ("tandai", "tandai tandain mark centang"),
    ("pindah", "pindah pindahin pindahkan geser geserin move reschedule jadwalkan jadwalin push bump taro taruh put"),
    ("undur", "undur undurin mundurin mundurkan tunda tundain postpone delay snooze"),
    ("majukan", "majukan majuin"),
    ("ubah", "ubah ubahin ganti gantiin gantikan rubah change set edit update modify"),
    ("naikkan", "naikkan naikin raise"),
    ("turunkan", "turunkan turunin lower"),
    ("jadi", "jadi jadikan jadiin menjadi"),
    ("sebagai", "sebagai as"),
    ("hapus", "hapus hapusin delete remove buang"),
    ("buka", "buka reopen"),
    ("status", "status statusnya"),
    ("cari", "cari carikan cariin find search temukan temuin nyari nyariin"),
    ("kapan", "kapan when"),
    ("cek", "cek check periksa"),
    ("kosong", "kosong free senggang luang"),
    ("sebelum", "sebelum before"),
    ("setelah", "setelah sesudah after sejak since"),
    ("sampai", "sampai sampe hingga until till by maksimal"),
    ("paling", "paling most top"),
    ("lambat", "lambat"),
    ("dari", "dari from"),
    ("antara", "antara between"),
    ("dalam", "dalam within"),
    ("ke", "ke to"),
    ("di", "di in on at pada untuk utk for of"),
    ("setiap", "setiap tiap each"),
    ("per", "per"),
    ("aku", "aku gue gua gw saya ane kita kami i my me mine we our aq gwe gwa sy"),
    ("kamu", "kamu lo lu elo anda you"),
    ("harus", "harus hrs perlu wajib mesti musti kudu should must need needs"),
    ("bisa", "bisa can could dapat"),
    ("bantu", "bantu bantuin help bantuan"),
    ("dulu", "dulu duluan dahulu first"),
    ("gimana", "gimana bagaimana how gmn"),
    ("mana", "mana dimana where"),
    ("apa", "apa apakah what what's which whats"),
    ("ada", "ada adakah there any"),
    ("punya", "punya have got"),
    ("sudah", "sudah udah udh sdh dah telah already"),
    ("dan", "dan sama and atau or serta &"),
    ("halo", "halo hai hi hello hey hallo helo haii hay"),
    ("tadi", "tadi td tdi"),
    ("semalam", "semalam semalem"),
    ("terima", "makasih thanks thank thx trims tengkyu mksh thankyou suwun nuhun"),
    ("kasih", "kasih"),
];

/// Verbs people bend in many ways: the root, what a request with it means ("beresin",
/// "ngeberesin", "menuntaskan"), and what the state means ("dibereskan", "terselesaikan").
const VERBS: &[(&str, &str, &str)] = &[
    ("selesai selese kelar beres rampung tuntas", "selesaikan", "selesai"),
    ("kumpul setor serah submit", "", "selesai"),
    ("kerja garap", "kerja", "dikerjakan"),
    ("review tinjau", "review", "review"),
    ("mulai", "mulai", "dimulai"),
    ("batal", "batalkan", "batal"),
    ("pindah geser masuk taruh taro balik kembali", "pindah", "pindah"),
    ("sentuh pegang", "dimulai", "dimulai"),
    ("undur mundur tunda", "undur", "undur"),
    ("maju", "majukan", "majukan"),
    ("ubah ganti rubah", "ubah", "ubah"),
    ("naik", "naikkan", "naikkan"),
    ("turun", "turunkan", "turunkan"),
    ("hapus apus buang", "hapus", "hapus"),
    ("tanda", "tandai", "tandai"),
    ("centang", "selesaikan", "selesai"),
    ("ingat inget", "ingatkan", "ingatkan"),
    ("catat catet", "catat", "catat"),
    ("cari", "cari", "cari"),
    ("tambah bikin", "buat", ""),
    ("prioritas", "prioritas", "prioritas"),
    ("tenggat deadline", "tenggat", "tenggat"),
    ("tanggal", "tanggal", "tanggal"),
];

/// Asking to see something says nothing about what.
const SHOW: &str = "lihat liat tampil tunjuk sebut bahas";

/// Words that carry no request of their own.
const FILLER: &str = "yang yg dong sih ya yah kok deh nih tuh kan tolong tlg mohon please pls coba \
    the a an is are was were am do does did be been it its it's itu tersebut banyak aja saja doang only \
    saat now sekarang show tampilkan tampilin liat liatin lihat lihatkan list daftar daftarkan sebutkan \
    kasih tau tahu beri informasikan give tell sebutin masih still lah nya s with dengan dgn \
    soal tentang mengenai about terkait bernama called named titled sana sini vestra workspace punyaku \
    banget bgt hanya cuma aplikasi app mau want ingin pengen pls oh ok oke eh nah have has that will \
    akan jatuh si para oleh yet anything something everything stuff things thing sesuatu hal ngapain ngapa \
    kayak kek gitu gini terus trus kan lho loh aj aje sj skrg skrang plis plz tolongin really just right \
    currently kira-kira kira sekalian kak bang cuy guys hmm btw so then sekali";

/// Real words that sit one typing mistake away from a word above.
const REAL: &str = "bukan bukti telah tegas tugu lusin harga harta hutan harum pasar bulat bayar salah \
    seluk belut belah jarum jamur malas makan ringgi tinggal sabut kabut rapet lapar dapat kamus karis \
    manis tinta tanda bunga buah selera mulas sebelah setelan jalur jalan catering batal bagus tempe \
    kerjasama tanggap rumah those these whole white where report export import worker words works world \
    parts party past dates later water latte layer list lists last light right night eight freed three \
    makes maker takes lower tower power lives given event events never stars state stats statue \
    first fires firms field files filed bread broad board weeks weeds weary early daily month mouth \
    money honey today toddy there their other order older under review reviews revise model project \
    ralat koreksi maksud proyeksi protest product produk prospek sprint print spring point paint print total tonal local \
    focal vocal pakan bekas kasus sing test teman taman jumlah pasang kumis class close clean clear closed small smell short shirt sheet sheep phone prone";

#[derive(Clone, Debug)]
pub(super) struct Word {
    /// Where the word stands in the message, without the punctuation around it.
    pub at: Range<usize>,
    /// As typed, in lower case.
    pub typed: String,
    /// The meaning, or the typed word when it has none here. Empty inside a name or quotes.
    pub is: &'static str,
    /// Read by a filter, a date or a name.
    pub used: bool,
}

impl Word {
    /// Not part of what has been understood so far.
    pub fn open(&self) -> bool {
        !self.used && !(self.is.is_empty() && filler(&self.typed))
    }
}

pub(super) fn filler(word: &str) -> bool {
    static ALL: LazyLock<HashSet<&str>> = LazyLock::new(|| FILLER.split_whitespace().collect());
    ALL.contains(word) || bent(word, SHOW).is_some()
}

/// Whether `word` is one of these roots with Indonesian endings around it, and if so whether it
/// tells a state ("dikerjain") instead of an action ("ngerjain").
fn bent(word: &str, roots: &str) -> Option<bool> {
    /// The start, whether it makes a state, and the letter it swallows.
    const STARTS: [(&str, bool, &str); 22] = [
        ("diper", true, ""), ("di", true, ""), ("ter", true, ""), ("ke", true, ""), ("ber", true, ""),
        ("memper", false, ""), ("per", false, ""), ("menge", false, ""), ("meng", false, ""), ("meng", false, "k"), ("meny", false, "s"),
        ("mem", false, ""), ("men", false, ""), ("me", false, ""), ("nge", false, ""), ("ng", false, ""), ("ng", false, "k"),
        ("ny", false, "s"), ("n", false, "t"), ("m", false, "p"), ("men", false, "t"), ("", false, ""),
    ];
    const ENDS: [&str; 9] = ["", "n", "kan", "in", "i", "nya", "kannya", "innya", "ku"];
    // Most words hold none of the roots. The first letter may be swallowed.
    if !roots.split_whitespace().any(|root| word.contains(root.char_indices().nth(1).map_or("", |(at, _)| &root[at..]))) {
        return None;
    }
    STARTS.iter().find_map(|(start, state, letter)| {
        let rest = word.strip_prefix(start)?;
        let fits = |end: &&str| {
            rest.strip_suffix(*end).is_some_and(|root| {
                // A bare root has its own entry, and a lone "n" is a typing mistake ("kerjan").
                let plain = start.is_empty() && ["", "n"].contains(end);
                !plain && roots.split_whitespace().any(|item| item.strip_prefix(letter) == Some(root))
            })
        };
        ENDS.iter().any(|end| fits(end)).then_some(*state)
    })
}

/// "Liatin", "tampilkan", "perlihatkan".
pub(super) fn shows(word: &str) -> bool {
    SHOW.split_whitespace().any(|item| item == word) || bent(word, SHOW).is_some()
}

fn verb(word: &str) -> Option<&'static str> {
    VERBS.iter().find_map(|(roots, act, state)| {
        let is = if bent(word, roots)? { *state } else { *act };
        (!is.is_empty()).then_some(is)
    })
}

fn skeleton(word: &str) -> String {
    word.chars().filter(|c| !"aiueo".contains(*c)).collect()
}

/// One letter missing, extra, wrong or swapped with its neighbour.
pub(super) fn near(a: &str, b: &str) -> bool {
    if a.is_ascii() && b.is_ascii() && a.len().abs_diff(b.len()) > 1 {
        return false;
    }
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let (long, short) = if a.len() >= b.len() { (&a, &b) } else { (&b, &a) };
    if long.len() - short.len() > 1 {
        return false;
    }
    let head = long.iter().zip(short.iter()).take_while(|(x, y)| x == y).count();
    if head == long.len() {
        return true;
    }
    if long.len() > short.len() {
        return long[head + 1..] == short[head..];
    }
    long[head + 1..] == short[head + 1..]
        || head + 1 < long.len()
            && long[head] == short[head + 1]
            && long[head + 1] == short[head]
            && long[head + 2..] == short[head + 2..]
}

/// The same word with one vowel left out.
fn shortened(word: &str, form: &str) -> bool {
    form.char_indices().any(|(at, c)| {
        "aiueo".contains(c) && word.starts_with(&form[..at]) && word.ends_with(&form[at + 1..])
    })
}

/// The same letters in another order, with at most one too many or too few: "teralt".
fn scrambled(word: &str, form: &str) -> bool {
    let ends = |text: &str| (text.chars().next(), text.chars().next_back());
    if word.len() < 5 || ends(word) != ends(form) || word.len().abs_diff(form.len()) > usize::from(word.len() > 5) {
        return false;
    }
    let (long, short) = if word.len() > form.len() { (word, form) } else { (form, word) };
    let mut left: Vec<char> = long.chars().collect();
    short.chars().all(|c| left.iter().position(|v| *v == c).map(|at| left.swap_remove(at)).is_some())
}

/// Whether a word of a title is the one that was typed. A short word has to start it, because
/// "mana" is not about "keamanan".
pub(super) fn matches(title: &str, typed: &str) -> bool {
    title.split(|c: char| !c.is_alphanumeric()).any(|part| part.starts_with(typed))
        || title.starts_with(typed)
        || typed.len() >= 5 && (title.contains(typed) || near(title, typed))
        // "Udah dikirim" is about "Kirim invoice".
        || title.len() >= 4 && typed.len() > title.len() && bent(typed, title).is_some()
}

fn exact(word: &str) -> Option<&'static str> {
    static ALL: LazyLock<HashMap<&str, &str>> = LazyLock::new(|| {
        let forms = |(is, forms): &(&'static str, &'static str)| forms.split_whitespace().map(|form| (form, *is)).collect::<Vec<_>>();
        // The first entry of a word counts.
        VOCABULARY.iter().rev().flat_map(forms).collect()
    });
    ALL.get(word).copied()
}

/// The meaning of a typed word. `known` holds the words of the user's own names, which are
/// never taken for a typing mistake.
fn meaning(word: &str, known: &[Name]) -> &'static str {
    if let Some(is) = exact(word) {
        return is;
    }
    if let Some(is) = word.strip_suffix("nya").and_then(exact) {
        return is;
    }
    // "How's" and "deadline's".
    if let Some(is) = word.strip_suffix("'s").and_then(exact) {
        return is;
    }
    // "Focusing", "changed", "creating".
    let root = word.strip_suffix("ing").or(word.strip_suffix("ed")).filter(|root| root.len() > 3);
    if let Some(is) = root.and_then(|root| exact(root).or_else(|| exact(&format!("{root}e")))) {
        return is;
    }
    // "Tugas-tugas" and "tugas2".
    let twice = word.split_once('-').filter(|(a, b)| a == b).map(|(a, _)| a).or(word.strip_suffix('2'));
    if let Some(is) = twice.and_then(exact) {
        return is;
    }
    if let Some(is) = verb(word) {
        return is;
    }
    if filler(word)
        || word.len() < 3
        || !word.chars().all(char::is_alphabetic)
        || holds(known, word)
        || REAL.split_whitespace().any(|real| real == word)
    {
        return "";
    }
    let one = |fits: &dyn Fn(&str) -> bool| {
        let mut found = VOCABULARY
            .iter()
            .filter(|(_, forms)| forms.split_whitespace().any(fits))
            .map(|(is, _)| *is);
        match (found.next(), found.next()) {
            (Some(is), None) => is,
            _ => "",
        }
    };
    if !word.contains(['a', 'i', 'u', 'e', 'o']) {
        return one(&|form| form.len() > 3 && skeleton(form) == word);
    }
    if word.len() < 5 {
        // "Hri" for "hari": a dropped vowel leaves two consonants at the start.
        // "Tugs" for "tugas" leaves them at the end.
        let pair = |found: &mut dyn Iterator<Item = char>| found.take(2).all(|c| !"aiueo".contains(c));
        let gap = pair(&mut word.chars()) || word.len() == 4 && pair(&mut word.chars().rev());
        return if gap { one(&|form| form.len() == word.len() + 1 && shortened(word, form)) } else { "" };
    }
    // "Kerjan" for "kerjaan": a doubled letter typed once, before other mistakes.
    let single = |text: &str| {
        let mut letters: Vec<char> = text.chars().collect();
        letters.dedup();
        letters
    };
    let once = one(&|form| form.len() >= 5 && single(form) == single(word));
    if !once.is_empty() {
        return once;
    }
    match one(&|form| form.len() >= 5 && near(form, word)) {
        "" => one(&|form| form.len() >= 5 && scrambled(word, form)),
        is => is,
    }
}

fn holds(known: &[Name], word: &str) -> bool {
    known.iter().any(|name| name.iter().any(|part| part == word))
}

pub(super) fn split(text: &str, known: &[Name]) -> Vec<Word> {
    let mut words = Vec::new();
    for word in read(text, &|word| meaning(word, known)) {
        match glued(&word.typed).filter(|_| word.is.is_empty() && !holds(known, &word.typed)) {
            Some(at) if word.at.len() == word.typed.len() => {
                for part in [0..at, at..word.typed.len()] {
                    let typed = word.typed[part.clone()].to_owned();
                    let is = if typed == "da" { "ada" } else { exact(&typed).unwrap_or("") };
                    words.push(Word { at: word.at.start + part.start..word.at.start + part.end, is, used: false, typed });
                }
            }
            _ => words.push(word),
        }
    }
    words
}

/// Where "gapunya", "gada" and "nggakbisa" are two words.
fn glued(word: &str) -> Option<usize> {
    ["nggak", "ngga", "gak", "ga"]
        .iter()
        .find(|no| word.strip_prefix(**no).is_some_and(|rest| ["punya", "ada", "da", "bisa", "jadi", "perlu"].contains(&rest)))
        .map(|no| no.len())
}

fn read(text: &str, meaning: &dyn Fn(&str) -> &'static str) -> Vec<Word> {
    let mut words = Vec::new();
    let mut quoted = false;
    let mut from = 0;
    for chunk in text.split_inclusive(char::is_whitespace) {
        let start = from;
        from += chunk.len();
        let part = chunk.trim_end();
        let lead = part.len() - part.trim_start_matches(edge).len();
        let body = part[lead..].trim_end_matches(edge);
        let quote = |text: &str| text.chars().filter(|c| "\"“”".contains(*c)).count() % 2 == 1;
        quoted ^= quote(&part[..lead]);
        if !body.is_empty() {
            let typed = calm(&body.to_lowercase().replace('’', "'"));
            words.push(Word {
                at: start + lead..start + lead + body.len(),
                is: if quoted { "" } else { meaning(&typed) },
                used: false,
                typed,
            });
        }
        quoted ^= quote(&part[(lead + body.len()).min(part.len())..]);
    }
    words
}

/// "Halooo" and "dongggg" with the letter once. Two of a letter may be right.
fn calm(word: &str) -> String {
    let letters: Vec<char> = word.chars().collect();
    let run = |at: usize| {
        let same = |i: &usize| letters[*i] == letters[at];
        (0..at).rev().take_while(same).count() + (at..letters.len()).take_while(same).count()
    };
    let first = |at: usize| at == 0 || letters[at - 1] != letters[at];
    (0..letters.len())
        .filter(|at| !letters[*at].is_alphabetic() || run(*at) < 3 || first(*at))
        .map(|at| letters[at])
        .collect()
}

fn edge(c: char) -> bool {
    !c.is_alphanumeric() && c != '#' && c != '&'
}

/// The words of a name, for finding it in a message.
pub(super) fn name(text: &str) -> Name {
    /// One message looks at every title many times, so the words of a title are kept.
    const KEPT: usize = 20_000;
    thread_local!(static NAMES: RefCell<HashMap<String, Name>> = RefCell::default());
    NAMES.with_borrow_mut(|names| {
        if let Some(name) = names.get(text) {
            return name.clone();
        }
        if names.len() >= KEPT {
            names.clear();
        }
        let name: Name = Rc::new(read(text, &|_| "").into_iter().map(|word| word.typed).collect());
        names.insert(text.to_owned(), name.clone());
        name
    })
}

/// Whether every word of a name also means something else, such as a project called "Review".
pub(super) fn common(name: &[String]) -> bool {
    name.iter().all(|word| exact(word).is_some() || filler(word))
}

/// Where the name stands, allowing one typing mistake in a longer word.
pub(super) fn place(words: &[Word], name: &[String]) -> Option<Range<usize>> {
    if name.is_empty() || words.len() < name.len() {
        return None;
    }
    let fits = |same: &dyn Fn(&str, &str) -> bool| {
        (0..=words.len() - name.len()).find(|at| {
            words[*at..*at + name.len()]
                .iter()
                .zip(name)
                .all(|(word, part)| !word.used && same(&word.typed, part))
        })
    };
    fits(&|word, part| word == part)
        .or_else(|| {
            fits(&|word, part| {
                word == part || part.len() >= 5 && word.len() >= 5 && near(word, part)
            })
        })
        .map(|at| at..at + name.len())
}

/// Whether the words at `at` mean this phrase.
pub(super) fn says(words: &[Word], at: usize, phrase: &str) -> bool {
    let mut parts = phrase.split(' ').enumerate();
    parts.all(|(i, part)| words.get(at + i).is_some_and(|w| !w.used && w.is == part))
}

pub(super) fn has(words: &[Word], meaning: &str) -> bool {
    words.iter().any(|word| !word.used && word.is == meaning)
}

/// Marks the first of these phrases as read.
pub(super) fn take(words: &mut [Word], phrases: &[&str]) -> bool {
    for phrase in phrases {
        if let Some(at) = (0..words.len()).find(|at| says(words, *at, phrase)) {
            let len = phrase.split(' ').count();
            words[at..at + len].iter_mut().for_each(|word| word.used = true);
            return true;
        }
    }
    false
}

/// The same with small words between: "lagi gue garap", "belum aku selesaikan".
pub(super) fn take_apart(words: &mut [Word], phrases: &[&str]) -> bool {
    if take(words, phrases) {
        return true;
    }
    for phrase in phrases.iter().filter(|phrase| phrase.contains(' ')) {
        'start: for start in 0..words.len() {
            let mut hits = Vec::new();
            let mut at = start;
            for part in phrase.split(' ') {
                while !hits.is_empty()
                    && words.get(at).is_some_and(|w| w.is == "aku" || w.is.is_empty() && filler(&w.typed))
                {
                    at += 1;
                }
                if !says(words, at, part) {
                    continue 'start;
                }
                hits.push(at);
                at += 1;
            }
            hits.into_iter().for_each(|at| words[at].used = true);
            return true;
        }
    }
    false
}

/// Marks every one of these words as read.
pub(super) fn drop(words: &mut [Word], meanings: &[&str]) {
    for word in words {
        word.used |= meanings.contains(&word.is);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mistakes_are_read_and_real_words_are_left_alone() {
        let is = |word: &str| split(word, &[])[0].is;
        for (typed, meaning) in [
            ("tgas", "tugas"),
            ("tgs", "tugas"),
            ("belom", "belum"),
            ("deadlnie", "tenggat"),
            ("projek", "proyek"),
            ("prioritsa", "prioritas"),
            ("tugasnya", "tugas"),
            ("bsk", "besok"),
            ("hri", "hari"),
            ("telah", "sudah"),
            ("tugs", "tugas"),
            ("diselesain", "selesai"),
            ("masukin", "pindah"),
            ("how's", "gimana"),
            ("teralt", "telat"),
            ("kerjan", "tugas"),
            ("focusing", "fokus"),
            ("balikin", "pindah"),
            ("kesentuh", "dimulai"),
            ("tugas-tugas", "tugas"),
            ("halooo", "halo"),
            ("berprioritas", "prioritas"),
            ("ngeberesin", "selesaikan"),
            ("menyelesaikan", "selesaikan"),
            ("mindahin", "pindah"),
            ("nandain", "tandai"),
            ("dikumpulin", "selesai"),
            ("diselesein", "selesai"),
            ("ditunda", "undur"),
            ("turunin", "turunkan"),
        ] {
            assert_eq!(is(typed), meaning, "{typed}");
        }
        for word in ["harga", "bayar", "hal", "stok", "lupa", "lusin", "water", "listrik", "kontrak", "proposal", "vendor"] {
            assert_eq!(is(word), "", "{word}");
        }
        assert!(matches("kirim", "dikirim") && matches("beli", "kebeli") && !matches("cek", "dicekal"));
        assert!(["perlihatkan", "tunjukin", "tampilkan", "diliatin"].iter().all(|word| filler(word)));
        let glued: Vec<&str> = split("yang gapunya", &[]).iter().map(|word| word.is).collect();
        assert_eq!(glued, ["", "tidak", "punya"]);
        assert_eq!(split("tuags", &[name("tuags")])[0].is, "");
        assert!(split("\"rapat besok\"", &[]).iter().all(|word| word.is.is_empty()));
    }
}
