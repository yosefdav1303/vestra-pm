//! Indonesian for how a bot learns and the ways of working it keeps. The table in `i18n.rs`
//! asks here after its own words.

pub(super) fn words(source: &str) -> &str {
    match source {
        "You have corrected work like this {0} times: {1}. Shall I always do it that way from now on?" => "Sudah {0} kali kamu mengoreksi pekerjaan seperti ini: {1}. Mau aku selalu kerjakan begitu mulai sekarang?",
        "Okay, I will work this way from now on." => "Oke, mulai sekarang aku kerjakan begitu.",
        "Okay, I will not make it a habit, and I will not ask about this again." => "Oke, tidak aku jadikan kebiasaan, dan aku tidak akan tanya soal ini lagi.",
        "Skill" => "Skill",
        "Skill: {0}" => "Skill: {0}",
        "Skill saved" => "Skill disimpan",
        "Skill updated" => "Skill diperbarui",
        "Delete skill" => "Hapus skill",
        "Delete this skill with all its versions?" => "Hapus skill ini beserta semua versinya?",
        "How it learns" => "Cara bot belajar",
        "Ask first" => "Tanya dulu",
        "Automatic" => "Otomatis",
        "It notes what you correct in chat, and asks once before a repeated way of working becomes a skill." => "Bot mencatat koreksi yang kamu ketik di chat, lalu bertanya sekali sebelum cara kerja yang berulang jadi skill.",
        "It saves skills by itself and says so under the answer, with Undo." => "Bot menyimpan skill sendiri dan memberi tahu di bawah jawabannya, lengkap dengan Urungkan.",
        "It only keeps what you tell it to remember." => "Bot hanya menyimpan yang kamu minta untuk diingat.",
        "Nothing yet. A way of working you correct a few times can become a skill." => "Belum ada. Cara kerja yang beberapa kali kamu koreksi bisa jadi skill.",
        "Back to Bot profile" => "Kembali ke profil bot",
        "When it is used" => "Kapan dipakai",
        "It asks you when" => "Bertanya kepadamu kalau",
        "Paused. It does not go along with your messages until you resume it." => "Dijeda. Skill ini tidak dipakai sampai kamu lanjutkan.",
        "Edit steps" => "Ubah langkah",
        "One step on each line" => "Satu langkah per baris",
        "Write 1 to 12 short steps, one on each line." => "Tulis 1 sampai 12 langkah pendek, satu per baris.",
        "Versions" => "Versi",
        "In use" => "Dipakai",
        "Use this" => "Pakai ini",
        "You edited it" => "Kamu ubah sendiri",
        "From your corrections" => "Dari koreksimu",
        "From a later correction" => "Dari koreksi berikutnya",
        other => crate::i18n_routines::words(other),
    }
}
