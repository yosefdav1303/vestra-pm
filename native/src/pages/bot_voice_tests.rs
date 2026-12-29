use super::*;

fn packs() -> Vec<Skill> {
    ["antislop", "antislop-code", "antislop-copywriting", "antislop-ui", "naskah-id", "tidy"]
        .iter()
        .map(|id| Skill {
            id: (*id).to_owned(),
            title: (*id).to_owned(),
            hint: String::new(),
            prompt: format!("<{id}>{}", "x".repeat(14_000)),
            source: format!("owner/repo/{id}/SKILL.md"),
        })
        .collect()
}

fn sent(asked: &str, work: Work, called: Option<&str>) -> (Vec<String>, String) {
    let system = with("Base.".into(), &packs(), asked, work, called);
    let along = packs().into_iter().filter(|skill| system.contains(&format!("<{}>", skill.id))).map(|skill| skill.id);
    (along.collect(), system)
}

#[test]
fn an_ordinary_message_carries_no_pack() {
    for asked in ["tulis satu kalimat tentang kopi", "tugas apa yang telat hari ini?", "what is due today?", "halo"] {
        let (along, system) = sent(asked, Work::Words, None);
        assert!(along.is_empty() && system.chars().count() < 2_500, "{asked}: {along:?} {}", system.len());
    }
}

#[test]
fn a_pack_goes_along_with_the_work_it_was_written_for() {
    for (asked, pack) in [
        ("tolong rapikan abstrak skripsi saya", "naskah-id"),
        ("Cek ejaannya sesuai EYD ya", "naskah-id"),
        ("buatkan caption untuk promo toko", "antislop-copywriting"),
        ("write a landing page headline for the shop", "antislop-copywriting"),
    ] {
        assert_eq!(sent(asked, Work::Words, None).0, [pack], "{asked}");
    }
    assert_eq!(sent("layar kasir toko", Work::Design, None).0, ["antislop-ui"]);
    // The one the message names with a slash stands there already.
    assert!(sent("rapikan abstrak ini", Work::Words, Some("naskah-id")).0.is_empty());
    // Part of another word is not the word.
    assert!(sent("siapa penaskah dan pengiklan itu?", Work::Words, None).0.is_empty());
}

#[test]
fn indonesian_rules_go_along_with_indonesian_only() {
    for asked in ["gimana cara atur jadwal ini?", "tulis satu kalimat tentang kopi", "rapikan abstrak skripsi", "harga semen terbaru"] {
        assert!(sent(asked, Work::Words, None).1.contains("BAHASA INDONESIA"), "{asked}");
    }
    assert!(!sent("how do I plan my week?", Work::Words, None).1.contains("BAHASA INDONESIA"));
}
