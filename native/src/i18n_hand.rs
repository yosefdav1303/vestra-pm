//! Indonesian for work that Vestra gives to other bots, the chat that goes on and the card behind
//! the name of a bot. The table in `i18n.rs` asks here after its own words.

pub(super) fn words(source: &str) -> &str {
    match source {
        "{0} is working on it" => "{0} sedang mengerjakannya",
        "Waiting for {0}" => "Menunggu {0}",
        "and" => "dan",
        "Finished" => "Selesai",
        "Did not work" => "Belum berhasil",
        "Open the chat of {0}" => "Buka chat {0}",
        "From Vestra" => "Titipan dari Vestra",
        "With help from {0}" => "Dibantu {0}",
        "Let other bots help with this?" => "Bagi pekerjaan ini ke bot lain?",
        "Each bot uses its own AI once or a few times." => "Tiap bot memakai AI-nya sendiri, sekali atau beberapa kali.",
        "Let them help" => "Ya, bagi",
        "Do it alone" => "Kerjakan sendiri",
        "I want to ask your other bots for help with this." => "Aku mau minta bantuan bot lain untuk ini.",
        "Vestra could not write one answer out of these, so here is what each bot found." => "Vestra belum bisa merangkumnya, jadi ini hasil dari tiap bot.",
        "Helps with everything" => "Bantu semua hal",
        "Helps with anything" => "Bantu apa saja",
        "About {0}" => "Tentang {0}",
        "About this bot" => "Tentang bot ini",
        "Share work with other bots" => "Bagi kerjaan ke bot lain",
        "Vestra gives a part to the bot that is good at it, and puts the answers together. Each bot uses its own AI, and gets the files you attach." => "Vestra menitip bagian ke bot yang ahlinya, lalu merangkum jawabannya. Tiap bot memakai AI-nya sendiri dan ikut menerima file yang kamu lampirkan.",
        "Vestra asks you before a part goes to another bot." => "Vestra tanya kamu dulu sebelum menitip ke bot lain.",
        "Vestra does everything by itself." => "Vestra mengerjakan semuanya sendiri.",
        "Search this chat" => "Cari di chat ini",
        "Nothing in this chat holds these words." => "Kata ini tidak ada di chat ini.",
        "Show earlier messages" => "Tampilkan pesan sebelumnya",
        other => other,
    }
}
