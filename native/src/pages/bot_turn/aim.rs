//! What a message about this computer asks Vestra to look at, read from its words. This is for
//! a model that answers without looking, or says that it cannot.

use crate::bots::orders::Look;
use crate::pages::assistant_web as web;

const FINDS: &str = " cari cariin carikan nyari temukan temuin find search ";
const OPENS: &str = " cek cekin periksa lihat liat liatin buka bukain baca bacain akses check open read show list look access ";
const READS: &str = " buka bukain baca bacain open read ";
const FILES: &str = " file files filenya berkas dokumen document documents pdf ";
const TROUBLE: &str = " lemot lambat lelet ngelag lag berat panas penuh full slow putus putus-putus terputus mati down ";
const STATE: &str = " sisa ram memori memory disk harddisk hardisk ssd storage space kapasitas spek spesifikasi specs internet wifi \
    wi-fi koneksi jaringan connection network ip ";
const PROGRAMS: &str = " program aplikasi apps ";
const COMPUTERS: &str = " laptop komputer computer pc ";
/// What Vestra does not do outside itself. The model says so.
const ACTS: &str = " kirim kirimin kirimkan send hapus hapusin delete print cetak cetakin upload unggah pindah pindahin pindahkan move \
    rename copy salin install pasang ";
/// Words that say where to look or how, and never what the file is about.
const SMALL: &str = " file files filenya berkas dokumen document documents folder folders laptop komputer computer pc drive disk di ke dari \
    on in my our the this a an of gue gua gw saya aku kita kami ini itu dong ya deh sih kok nih tolong coba please bro vestra bot lo lu \
    kamu bisa can you could yang buat untuk for me ada apa apakah berapa mana isi isinya kondisi keadaan status semua all jangan web \
    website internet online tapi \
    dan and atau or terus lalu cepat sekarang now ga gak nggak ngga enggak kah kan not ";

/// What the words point at. A model that says it cannot look has `denied`, and then every hint
/// counts. Otherwise the message has to be a clear order, so "gimana cara buka router gue?" and
/// "bisa baca file di laptop gue?" keep their answer.
pub(super) fn look(asked: &str, denied: bool) -> Option<Look> {
    let words = super::parts(asked);
    let has = |list: &str| words.iter().any(|word| super::among(list, word));
    // "Laptop gue nggak bisa buka file pdf" is a complaint, not an order.
    let barred = |at: usize| {
        let before = |back: usize| at.checked_sub(back).map(|at| words[at].as_str()).unwrap_or_default();
        super::among(" gabisa gakbisa cannot t ", before(1))
            || super::among(" bisa dapat ", before(1)) && super::among(" nggak ngga enggak gak ga tidak tak belum ", before(2))
    };
    let orders = |list: &str| words.iter().enumerate().any(|(at, word)| super::among(list, word) && !barred(at));
    let told = !has(" cara caranya how tips ") && !asked.trim_end().ends_with('?') && (orders(FINDS) || orders(OPENS));
    let device = web::on_device(asked);
    if has(ACTS) || !(denied || told && device) {
        return None;
    }
    if !device {
        // "Harga pensil di file daftar harga berapa?"
        let at = words.iter().position(|word| super::among(FILES, word))?;
        return Some(Look::Find { words: subject(&words[at + 1..])?, folder: None });
    }
    if let Some(path) = path(asked) {
        return Some(Look::File(path));
    }
    if let Some(address) = asked.split_whitespace().find(|word| web::inner(word)) {
        return Some(Look::Page(address.trim_end_matches([',', '.', '?', '!', ')']).to_owned()));
    }
    if has(" router modem gateway ") {
        return Some(Look::Page("router".to_owned()));
    }
    let folder = web::folder_named(asked);
    let named: Vec<String> = folder.iter().flat_map(|name| super::parts(name)).collect();
    let wanted: Vec<String> = words.iter().filter(|word| !named.contains(word)).cloned().collect();
    if has(TROUBLE) && folder.is_none() {
        return Some(Look::Computer);
    }
    if (orders(FINDS) || orders(READS) && has(FILES)) && let Some(words) = subject(&wanted) {
        return Some(Look::Find { words, folder });
    }
    // "Cek laptop dong" names nothing more.
    let whole = has(COMPUTERS) && orders(OPENS) && !has(FILES) && subject(&wanted).is_none();
    let state = has(STATE) || has(PROGRAMS) && !has(READS) || whole;
    folder.map(Look::Folder).or_else(|| state.then_some(Look::Computer))
}

/// The words that say what the file is about.
fn subject(words: &[String]) -> Option<String> {
    let kept = words.iter().filter(|word| ![SMALL, FINDS, OPENS].iter().any(|list| super::among(list, word)));
    let kept: Vec<&str> = kept.map(String::as_str).collect();
    (!kept.is_empty()).then(|| kept.join(" "))
}

/// A path the user typed, up to its file type when it holds spaces.
fn path(asked: &str) -> Option<String> {
    let at = asked.char_indices().map(|(at, _)| at).find(|at| web::drive_path(&asked[*at..]))?;
    let line = asked[at..].lines().next().unwrap_or_default();
    let ends = line.match_indices('.').filter_map(|(dot, _)| {
        let kind = line[dot + 1..].chars().take_while(|c| c.is_ascii_alphanumeric()).count();
        let end = dot + 1 + kind;
        let last = line[end..].chars().next().is_none_or(|c| c.is_whitespace() || ",?!)\"".contains(c));
        ((2..=5).contains(&kind) && last).then_some(end)
    });
    let end = ends.min().or_else(|| line.find(char::is_whitespace)).unwrap_or(line.len());
    Some(line[..end].trim_end_matches([',', '?', '!', '"']).to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find(words: &str, folder: Option<&str>) -> Option<Look> {
        Some(Look::Find { words: words.into(), folder: folder.map(str::to_owned) })
    }

    #[test]
    fn a_clear_order_says_what_to_look_at() {
        for (asked, wanted) in [
            ("cari file kontrak sewa di laptop gue", find("kontrak sewa", None)),
            ("cariin dokumen garansi kulkas di komputer ini, jangan di web", find("garansi kulkas", None)),
            ("find the lease contract on my computer", find("lease contract", None)),
            ("cari foto ktp di folder download", find("foto ktp", Some("download"))),
            ("cari file pajak di drive d", find("pajak", Some("d:"))),
            ("cek router gue dong, internet lambat", Some(Look::Page("router".into()))),
            ("buka 192.168.1.1 dong", Some(Look::Page("192.168.1.1".into()))),
            ("laptop gue kok lemot ya, cek dong", Some(Look::Computer)),
            ("cek internet rumah gue kenapa lemot", Some(Look::Computer)),
            ("cek apa ada file dobel di folder download", Some(Look::Folder("download".into()))),
            ("buka file kontrak kios di laptop gue", find("kontrak kios", None)),
            ("cari tau kenapa laptop gue lemot", Some(Look::Computer)),
            ("cek program yang jalan di laptop gue", Some(Look::Computer)),
            ("laptop gue nggak bisa connect wifi, cek dong", Some(Look::Computer)),
            ("cek laptop dong", Some(Look::Computer)),
            ("baca isi komputer saya", Some(Look::Computer)),
            ("cek wifi dong", Some(Look::Computer)),
            ("buka router", Some(Look::Page("router".into()))),
            ("akses website router saya dong", Some(Look::Page("router".into()))),
            ("buka http://nas:5000 dong", Some(Look::Page("http://nas:5000".into()))),
            ("bacain pdf kontrak di download", find("pdf kontrak", Some("download"))),
            ("baca D:\\Data Kerja\\laporan akhir.pdf dong", Some(Look::File("D:\\Data Kerja\\laporan akhir.pdf".into()))),
        ] {
            assert_eq!(look(asked, false), wanted, "{asked}");
        }
    }

    #[test]
    fn a_question_is_looked_up_only_when_the_model_could_not() {
        for (asked, wanted) in [
            ("ada file apa aja di folder download gue?", Some(Look::Folder("download".into()))),
            ("berapa sisa ram laptop gue sekarang?", Some(Look::Computer)),
            ("spek laptop gue apa?", Some(Look::Computer)),
            ("harga pensil di file daftar harga berapa?", find("daftar harga", None)),
            ("gimana cara buka router gue?", Some(Look::Page("router".into()))),
            // These name nothing to look at, or something Vestra does not do.
            ("lo bisa baca file di komputer gue ga?", None),
            ("berapa tinggi monas?", None),
            ("kirim file laporan ke budi", None),
            ("hapus file sampah di laptop gue", None),
            ("laptop gue nggak bisa buka file pdf", None),
            ("cek laptop gaming terbaik 2026", None),
            ("buka youtube di laptop gue", None),
            ("buka aplikasi kalkulator di laptop gue", None),
            ("cariin laptop buat gue", None),
        ] {
            assert_eq!(look(asked, false), None, "{asked}");
            assert_eq!(look(asked, true), wanted, "{asked}");
        }
        // The user wants advice, also when it says "cari".
        assert_eq!(look("cari cara bikin laptop gue cepet", false), None);
    }
}
