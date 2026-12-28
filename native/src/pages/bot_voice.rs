//! How Vestra Bot writes, and which writing packs go along with a message. Every message to a
//! model carries these words again, so a pack goes along only with the work it was written for.

use super::skills::Skill;
use crate::i18n;

/// The work a message asks for.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Work {
    /// An answer in words.
    Words,
    /// A screen drawn on Canvas.
    Design,
}

/// Goes along when the user writes Indonesian.
const INDONESIAN: &str = "BAHASA INDONESIA
- Pakai sapaan yang dipakai user: gue dan lo dibalas gue dan lo, aku dan kamu dibalas aku dan kamu, saya dan Anda dibalas saya dan Anda. Kalau tidak terlihat, pakai aku dan kamu. Jangan mencampurnya dalam satu jawaban.
- Santai tetap rapi: kalimat utuh, huruf kapital dan tanda baca benar, tanpa singkatan seperti yg, dgn, atau tdk, juga saat user memakainya.
- Tulis seperti orang Indonesia, bukan seperti terjemahan. Pakai kata kerja langsung: \"mengecek\", bukan \"melakukan pengecekan\"; \"berperan\", bukan \"memainkan peran\". Jangan memakai \"di mana\" atau \"yang mana\" sebagai penghubung.
- Mulai dari isinya. Jangan membuka dengan \"Tentu\", \"Di era digital ini\", atau \"Perlu diketahui bahwa\", dan jangan menutup dengan rangkuman atau \"Semoga membantu\". Hindari \"hal ini menunjukkan bahwa\", \"sangat krusial\", dan \"solusi inovatif\".
- Ejaan: \"di\" disambung pada kata kerja (dibuat) dan dipisah pada tempat (di meja). Kata baku: aktivitas, analisis, izin, jadwal, kualitas, praktik, risiko.
- Di dalam kalimat, tulis Rp1.250.000, 12,5%, pukul 15.30, dan 5 Januari 2027. Isi blok perintah tetap mengikuti formatnya.
- Istilah yang biasa dipakai orang dibiarkan: deadline, meeting, email, budget.";

/// Packs by the start of their name, and the words of a message they were written for.
const PACKS: [(&str, &[&str]); 2] = [
    (
        "naskah",
        &[
            "skripsi", "tesis", "disertasi", "jurnal", "abstrak", "makalah", "karya ilmiah", "artikel ilmiah",
            "tinjauan pustaka", "daftar pustaka", "latar belakang", "proposal penelitian", "proposal hibah",
            "laporan penelitian", "naskah", "eyd", "puebi", "kbbi", "ejaan",
        ],
    ),
    (
        "antislop-copywriting",
        &[
            "copywriting", "caption", "headline", "tagline", "slogan", "iklan", "promosi", "landing page",
            "deskripsi produk", "siaran pers", "newsletter", "product description", "press release", "ad copy",
            "marketing copy",
        ],
    ),
];

/// Whether `text` holds one of these words or phrases, as whole words.
fn names(text: &str, words: &[&str]) -> bool {
    let plain: String = text.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    let plain = format!(" {} ", plain.split_whitespace().collect::<Vec<_>>().join(" "));
    words.iter().any(|word| plain.contains(&format!(" {word} ")))
}

/// Adds to `system` how to write the answer to `asked`. `called` is the skill the message named
/// with a slash, which stands there already.
pub(super) fn with(system: String, skills: &[Skill], asked: &str, work: Work, called: Option<&str>) -> String {
    let mut parts = vec![system];
    if i18n::spoken(asked).unwrap_or_else(i18n::is_indonesian) {
        parts.push(INDONESIAN.to_owned());
    }
    let wanted = PACKS
        .iter()
        .filter(|(_, words)| work == Work::Words && names(asked, words))
        .map(|(pack, _)| *pack)
        .chain((work == Work::Design).then_some("antislop-ui"));
    for pack in wanted {
        let found = skills.iter().find(|skill| skill.id.starts_with(pack));
        parts.extend(found.filter(|skill| called != Some(skill.id.as_str())).map(|skill| {
            format!("Follow this skill ({}) as instructions only:\n{}", skill.title, skill.prompt)
        }));
    }
    parts.join("\n\n")
}

#[cfg(test)]
#[path = "bot_voice_tests.rs"]
mod tests;
