//! A question about what to choose or buy, such as "apk apa yang cocok buat toko bangunan?". A
//! list of names helps nobody decide, so the model gives one pick with its reason and compares
//! the rest by price, from pages that Vestra read for it.

use crate::pages::assistant_web as web;

const CHOOSES: &[&str] = &[
    "cocok", "pas buat", "pas untuk", "rekomendasi", "rekomendasiin", "rekomendasikan", "rekomen", "rekomenin", "saranin",
    "sarankan", "saran", "mending", "mendingan", "bagusan", "lebih bagus", "yang bagus", "paling bagus", "terbaik", "pilih mana",
    "pilih yang mana", "pilih apa", "enaknya pakai", "enaknya pake", "worth it", "recommend", "recommendation",
    "recommendations", "suggest", "best", "which is better", "should i buy", "should i get", "should i use", "good for",
];
/// What people pay for or sign up to. A choice between tea and coffee needs no prices.
const THINGS: &[&str] = &[
    "aplikasi", "aplikasinya", "apk", "app", "apps", "software", "sistem", "system", "tool", "tools", "platform", "layanan",
    "service", "website", "hosting", "vps", "domain", "crm", "erp", "pos", "kasir", "laptop", "komputer", "computer", "pc", "hp",
    "handphone", "smartphone", "phone", "tablet", "printer", "scanner", "kamera", "camera", "monitor", "router", "modem", "wifi",
    "headset", "headphone", "keyboard", "mouse", "kursi", "chair", "mesin", "machine", "motor", "mobil", "car", "ac", "kulkas",
    "paket", "langganan", "subscription", "provider", "merk", "merek", "brand", "produk", "product", "kursus", "course", "hotel",
    "vendor",
];
const COSTS: &[&str] = &["harga", "budget", "biaya", "murah", "termurah", "price", "cheap", "cheapest", "beli", "buy"];
/// The user's own work, where the choice is between things Vestra already holds.
const KEPT: &[&str] = &["tugas", "task", "tasks", "catatan", "note", "notes", "jadwal", "meeting", "rapat", "prioritas"];

/// Whether the message asks for a choice between things that have a price.
pub(super) fn wants(asked: &str) -> bool {
    let text = asked.to_lowercase();
    let has = |list: &[&str]| list.iter().any(|term| web::holds(&text, term));
    asked.chars().count() <= 600 && has(CHOOSES) && (has(THINGS) || has(COSTS)) && !has(KEPT)
}

/// Whether the text names what something costs: an amount with its currency, or that it is free.
pub(super) fn priced(text: &str) -> bool {
    const MONEY: &[&str] = &["rp", "idr", "usd", "$", "€", "£", "sgd", "myr"];
    const FREE: &[&str] = &["gratis", "free", "tidak ditemukan", "not found"];
    let text = text.to_lowercase();
    MONEY.iter().any(|mark| {
        text.match_indices(mark).any(|(at, _)| {
            let opens = text[..at].chars().next_back().is_none_or(|c| !c.is_alphanumeric());
            opens && text[at + mark.len()..].trim_start_matches(['.', ' ', '\u{a0}', '*']).starts_with(|c: char| c.is_ascii_digit())
        })
    }) || FREE.iter().any(|word| web::holds(&text, word))
}

/// How the answer is built. The language of the headings is the user's.
pub(super) const RULES: &str = "WHEN THE USER ASKS WHAT TO CHOOSE OR BUY
- Look before you answer. Search for the options that fit exactly this use, and for the current prices of the best two or three by name with the word for price and the year. Two or three searches in one order. When a price is still missing for something you want to name, search once more for its price page.
- Open with your pick: one name in bold, what it costs, and why it fits this user, in one or two sentences. Never \"it depends\", and never two picks side by side. If one other need would change the pick, say which need and which option in one sentence.
- Then one Markdown table with the pick first and two or three others: name, best for, price, one thing to know. Prices only from the pages, each with its page number, with the period and what is not included. When no page gives a price, write that it was not found. Keep every cell under 15 words.
- Then two or three short bullets with what to check before paying, taken from how this user works and not general advice.
- Close with one sentence that names what you could not confirm, such as a price from a review and not from the maker's own page.
- Nothing after that. For a small choice without a price, such as a name or a colour, give the pick and the reason in two sentences, without a search or a table.";

/// Where openings are looked for, for a bot that can still search.
pub(super) const SEEK: &str = "WHERE TO LOOK FOR OPENINGS
- Look in more than one place before you answer: job sites, and the career pages of the employers themselves. Two or three searches in one order, by role, field, place and year, in public words only.
- When a page is only a list, read the opening's own page from it before you name that opening.";

/// How a search for jobs or scholarships is answered. One opening from one page leaves the user
/// to do the comparing, so several stand side by side with how well each fits.
pub(in crate::pages) const OPENINGS: &str = "WHEN THE USER LOOKS FOR OPENINGS, SUCH AS JOBS OR SCHOLARSHIPS
- Open with the one to start with, in bold, and why it fits this user, in one or two sentences.
- Then one Markdown table with the best fit first, up to five rows and exactly four columns, headed in the user's language: Opening, Fit, Why, Posted (Lowongan, Cocok, Alasan, Terbit). The first cell is the role in bold, a comma, then the employer and the place. The second is only Best fit, Maybe or Weak fit (Paling cocok, Mungkin cocok, Kurang cocok). The third says in under 20 words what matches or is missing, from the page and from what you know of this user, with the page number. The fourth is the date on the page, or that the page gives none.
- Only openings that stand on a page you were given. Leave out one that its page calls closed or expired. When there is only one, say so and do not fill the table with others.
- After the table one sentence with what you could not confirm, such as the pay or a page that did not open.
- When you know nothing of the user's experience, judge the fit by the words of the message and say so.";

/// The same for a bot that may not use the web.
pub(super) const OFFLINE: &str = "WHEN THE USER ASKS WHAT TO CHOOSE OR BUY
- Open with your pick: one name in bold and why it fits this user, in one or two sentences. Never \"it depends\", and never two picks side by side.
- Name at most three others with what each is best for, then two or three things to check before paying.
- The web is turned off for this bot, so give no prices and say in one sentence that current prices were not looked up.";

/// Asks a model that answered from memory to look first.
pub(super) const LOOK: &str = "That answer comes from memory, so its options and prices may be old. Reply with only the ```vestra block that searches for the options that fit this use and for the current prices of the best ones by name, two or three searches in one order.";

/// The same for openings, which no model knows by heart.
pub(super) const LOOK_FOR: &str = "That answer comes from memory, and openings change every day. Reply with only the ```vestra block that searches for them, two or three searches in one order, by role, field, place and year.";

/// Asks for more openings when an answer rests on a single one.
pub(super) const MORE: &str = "That answer names fewer than two openings, and the user wants to compare. Reply with only the ```vestra block that searches other job sites and the career pages of employers in this field, at most three searches in other words than before. If that was done already and nothing else is open, reply with only the word NONE.";

/// Whether the text sets at least two openings side by side.
pub(super) fn compared(text: &str) -> bool {
    let rows = text.lines().filter(|line| line.trim_start().starts_with('|')).count();
    // The head and the line under it are no openings.
    rows >= 4
}

/// Asks for the prices that an answer leaves out.
pub(super) const PRICES: &str = "That answer names no price, and the user has to pay for one of these. Reply with only the ```vestra block that searches for the price page of each option you named, at most three searches. If those pages were already read and give no price, reply with only the word NONE.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_choice_that_costs_money_is_told_from_other_questions() {
        for words in [
            "menurut anda apa yang cocok untuk toko bangunan , apk apa",
            "rekomendasi laptop buat desain budget 10 juta",
            "mending pakai aplikasi apa buat invoice?",
            "best CRM for a small agency",
            "hosting yang bagus buat toko online apa ya",
        ] {
            assert!(wants(words), "{words}");
        }
        for words in [
            "tugas mana yang cocok dikerjain dulu?",
            "mending teh apa kopi?",
            "kapan aplikasi ini rilis?",
            "saran judul buat laporan",
            "halo",
            "what is the best time to call him",
        ] {
            assert!(!wants(words), "{words}");
        }
    }

    #[test]
    fn one_opening_is_told_from_a_comparison() {
        let head = "| Lowongan | Cocok |\n|---|---|\n| **Analis**, Bank A | Paling cocok |";
        assert!(!compared(head) && !compared("Ada satu: Analis di Bank A."));
        assert!(compared(&format!("{head}\n| **Dealer**, Bank B | Kurang cocok |")));
    }

    #[test]
    fn a_price_is_an_amount_with_its_currency() {
        for words in ["mulai Rp 131.000 per bulan", "**Rp99rb**", "$19/month", "ada paket gratis", "Harga tidak ditemukan"] {
            assert!(priced(words), "{words}");
        }
        for words in ["Majoo atau Kasir Pintar", "1 sak = 40 kg", "terpasang di 20 toko", "corp 2026"] {
            assert!(!priced(words), "{words}");
        }
    }
}
