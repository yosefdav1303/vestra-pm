//! Tells a message that explains how to work, and matches the ways of working an earlier
//! version saved to a request. Both happen on this computer; neither calls a model.

use super::skills::{Procedure, Skill};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lesson {
    /// The message explains how to work.
    Rule,
    /// The message only says the result is wrong.
    Vague,
    Nothing,
}

fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Whether a reply to an earlier answer teaches something. Callers check there was an answer.
pub fn lesson(message: &str) -> Lesson {
    let padded = format!(" {} ", words(message).join(" "));
    let has = |list: &[&str]| -> usize {
        list.iter()
            .filter(|w| padded.contains(&format!(" {w} ")))
            .count()
    };
    let lasting = has(&[
        "selalu",
        "seharusnya",
        "mulai sekarang",
        "lain kali",
        "always",
        "from now on",
        "next time",
    ]);
    let conditions = has(&[
        "dulu", "kalau", "jika", "bila", "jangan", "harus", "pakai", "gunakan", "hanya", "first",
        "if", "when", "never", "must", "use", "only", "instead", "should",
    ]);
    if !message.trim_end().ends_with('?') && (lasting > 0 || conditions > 1) {
        return Lesson::Rule;
    }
    let wrong = has(&[
        "salah",
        "keliru",
        "kurang tepat",
        "tidak benar",
        "wrong",
        "incorrect",
        "not right",
    ]);
    if wrong > 0 && conditions == 0 && words(message).len() <= 8 {
        Lesson::Vague
    } else {
        Lesson::Nothing
    }
}

#[derive(Debug, PartialEq)]
pub enum Match<'a> {
    None,
    /// The subject fits but the action is not clear; ask before using it.
    Unsure(&'a Skill),
    One(&'a Skill),
    /// Several fit equally well; the user picks.
    Several(Vec<&'a Skill>),
}

/// Words that say what a request is about, with common endings removed.
fn keys(text: &str) -> Vec<String> {
    const SKIP: [&str; 40] = [
        "a", "an", "the", "this", "that", "these", "those", "of", "for", "to", "in", "on", "and",
        "or", "with", "my", "me", "please", "can", "you", "ini", "itu", "yang", "di", "ke", "dari",
        "dan", "atau", "untuk", "dengan", "tolong", "coba", "bisa", "aku", "saya", "ya", "dong",
        "sebuah", "is", "are",
    ];
    let mut keys: Vec<String> = words(text)
        .into_iter()
        .filter(|w| !SKIP.contains(&w.as_str()))
        .map(|w| match w.as_str() {
            "kedua" | "both" | "two" => "dua".to_owned(),
            "file" | "files" => "berkas".to_owned(),
            _ => ["kan", "nya", "ing", "s"]
                .iter()
                .find_map(|end| w.strip_suffix(end).filter(|stem| stem.len() >= 4))
                .unwrap_or(&w)
                .to_owned(),
        })
        .collect();
    keys.dedup();
    keys
}

fn same(a: &str, b: &str) -> bool {
    let bare = |w: &str| w.strip_prefix("me").filter(|r| r.len() >= 6).map(str::to_owned);
    let near = |a: &str, b: &str| {
        a == b
            || a.chars()
                .zip(b.chars())
                .take_while(|(x, y)| x == y)
                .count()
                >= 6
    };
    near(a, b)
        || bare(a).is_some_and(|a| near(&a, b))
        || bare(b).is_some_and(|b| near(a, &b))
}

/// How much of a trigger the request covers, and whether it asks for the same action.
fn fit(trigger: &str, request: &[String]) -> (f32, bool) {
    let wanted = keys(trigger);
    let Some(action) = wanted.first() else {
        return (0.0, false);
    };
    let found = |key: &String| request.iter().any(|word| same(key, word));
    let hits = wanted.iter().filter(|key| found(key)).count();
    (hits as f32 / wanted.len() as f32, found(action))
}

/// Finds the approved procedure for a request among skills already limited to its bot and
/// project. No clear match means no rule is added.
pub fn matching<'a>(skills: &'a [Skill], request: &str) -> Match<'a> {
    let request = keys(request);
    let mut clear: Vec<(f32, &Skill)> = Vec::new();
    let mut unsure = None;
    for skill in skills {
        let Some(version) = skill.in_force() else {
            continue;
        };
        let fits: Vec<_> = version.body.triggers.iter().map(|t| fit(t, &request)).collect();
        let best = fits
            .iter()
            .filter(|(_, action)| *action)
            .map(|(score, _)| *score)
            .fold(0.0, f32::max);
        if best >= 0.6 {
            clear.push((best, skill));
        } else if request.len() > 2 && fits.iter().any(|(score, _)| *score >= 0.5) {
            unsure.get_or_insert(skill);
        }
    }
    let top = clear.iter().map(|(score, _)| *score).fold(0.0, f32::max);
    clear.retain(|(score, _)| *score == top);
    match clear.as_slice() {
        [] => unsure.map_or(Match::None, Match::Unsure),
        [(_, skill)] => Match::One(skill),
        _ => Match::Several(clear.into_iter().map(|(_, skill)| skill).collect()),
    }
}

/// The rule as the provider reads it, without ids, owner or scope.
pub fn instructions(procedure: &Procedure) -> String {
    let list = |title: &str, items: &[String]| {
        if items.is_empty() {
            String::new()
        } else {
            format!("\n{title}:\n- {}", items.join("\n- "))
        }
    };
    format!(
        "The user approved this way of working. Follow it unless their current message or the bot instructions say otherwise. Keep the required output format.\n{}{}{}{}",
        procedure.name,
        list("Steps", &procedure.steps),
        list("Limits", &procedure.limits),
        list("Stop and ask when", &procedure.stops),
    )
}

#[cfg(test)]
mod tests {
    use super::super::skills::{Origin, Version};
    use super::*;

    fn procedure(name: &str, triggers: &[&str], steps: &[&str]) -> Procedure {
        let owned = |list: &[&str]| list.iter().map(|s| (*s).to_owned()).collect();
        Procedure {
            name: name.into(),
            purpose: "Same method each time".into(),
            triggers: owned(triggers),
            steps: owned(steps),
            limits: Vec::new(),
            stops: vec!["Kandidat lebih dari satu".into()],
        }
    }

    fn reconcile() -> Procedure {
        procedure(
            "Rekonsiliasi transaksi",
            &["rekonsiliasi dua berkas transaksi", "reconcile two files"],
            &["Cocokkan nomor referensi dulu"],
        )
    }

    fn skill(id: i64, body: Procedure) -> Skill {
        Skill {
            id,
            bot: 1,
            project: None,
            paused: false,
            active: Some(1),
            versions: vec![Version {
                number: 1,
                body,
                origin: Origin::default(),
                approved: true,
                base: None,
                at: 0,
            }],
        }
    }

    #[test]
    fn corrections_with_a_rule_are_told_from_complaints_and_questions() {
        for rule in [
            "Cocokkan nomor referensi dulu. Kalau kosong, pakai tanggal dan nominal. Tandai kalau ada dua kandidat.",
            "Untuk rekonsiliasi, pakai nomor referensi dulu. Hanya kalau referensi bank kosong, gunakan tanggal dan nominal. Kalau kandidatnya lebih dari satu, minta aku periksa.",
            "Always list decisions before tasks",
        ] {
            assert_eq!(lesson(rule), Lesson::Rule, "{rule}");
        }
        for vague in ["Salah", "Hasilnya salah nih", "That is wrong"] {
            assert_eq!(lesson(vague), Lesson::Vague, "{vague}");
        }
        for other in [
            "Rekonsiliasi kedua berkas ini",
            "Kalau besok libur, tugas apa yang harus selesai dulu?",
            "Thanks",
        ] {
            assert_eq!(lesson(other), Lesson::Nothing, "{other}");
        }
    }

    #[test]
    fn a_request_uses_a_rule_only_when_the_action_fits() {
        let skills = [
            skill(1, reconcile()),
            skill(
                2,
                procedure(
                    "Meeting summary",
                    &["summarize a meeting", "ringkas rapat"],
                    &["List decisions before tasks"],
                ),
            ),
        ];
        for (request, id) in [
            ("Rekonsiliasi kedua berkas ini", 1),
            ("Tolong merekonsiliasi dua berkas transaksi", 1),
            ("Reconcile these two files", 1),
            ("Summarize this meeting please", 2),
            ("Ringkaskan rapat tadi", 2),
        ] {
            assert_eq!(
                matching(&skills, request),
                Match::One(&skills[id - 1]),
                "{request}"
            );
        }
        assert_eq!(
            matching(&skills, "Cocokkan kedua berkas ini"),
            Match::Unsure(&skills[0])
        );
        for request in ["What is due today?", "Tugas apa yang telat?", ""] {
            assert_eq!(matching(&skills, request), Match::None, "{request}");
        }
        let twins = [skill(1, reconcile()), skill(2, reconcile())];
        assert!(matches!(
            matching(&twins, "Rekonsiliasi kedua berkas ini"),
            Match::Several(list) if list.len() == 2
        ));
        let mut paused = skill(1, reconcile());
        paused.paused = true;
        assert_eq!(
            matching(&[paused], "Rekonsiliasi kedua berkas ini"),
            Match::None
        );
    }

    #[test]
    fn the_provider_reads_the_rule_without_internal_details() {
        let text = instructions(&reconcile());
        assert!(text.contains("Cocokkan nomor referensi dulu"));
        assert!(text.contains("Kandidat lebih dari satu"));
        assert!(!text.contains("Limits"));
    }
}
