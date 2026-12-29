use super::*;

fn file(path: &str, words: &str) -> (String, String) {
    (path.to_owned(), words.to_owned())
}

#[test]
fn a_repository_is_named_by_owner_and_name() {
    assert_eq!(repo_slug("owner/repo").as_deref(), Some("owner/repo"));
    assert_eq!(
        repo_slug(" https://github.com/Owner/re.po.git/ ").as_deref(),
        Some("Owner/re.po")
    );
    assert_eq!(repo_slug("owner"), None);
    assert_eq!(repo_slug("https://example.com/owner/repo"), None);
    assert_eq!(repo_slug("owner/repo/tree/main"), None);
}

#[test]
fn only_skill_files_are_read() {
    assert!(is_skill_path("skills/review/SKILL.md"));
    assert!(is_skill_path("SKILL.md"));
    assert!(is_skill_path("docs/antislop.md"));
    assert!(!is_skill_path("skills/review/run.sh"));
    assert!(!is_skill_path("README.md"));
}

#[test]
fn a_skill_takes_its_name_and_hint_from_the_front_block() {
    let files = [file(
        "skills/review/SKILL.md",
        "---\nname: \"Code Review\"\ndescription: Reads a diff\n---\n\nCheck the diff.\n",
    )];
    let made = gather("owner/repo", &files, &[]);
    assert_eq!(made.len(), 1);
    assert_eq!(made[0].id, "code-review");
    assert_eq!(made[0].title, "Code Review");
    assert_eq!(made[0].hint, "Reads a diff");
    assert_eq!(made[0].prompt, "Check the diff.");
    assert_eq!(made[0].source, "owner/repo/skills/review/SKILL.md");
}

#[test]
fn a_skill_without_a_front_block_is_named_by_its_folder() {
    let made = gather(
        "owner/repo",
        &[file("skills/tidy/SKILL.md", "Tidy it.")],
        &[],
    );
    assert_eq!(made[0].id, "tidy");
    assert_eq!(made[0].hint, "Skill from owner/repo");
}

#[test]
fn a_name_another_repository_holds_gets_the_owner() {
    let held = gather("first/pack", &[file("skills/tidy/SKILL.md", "One.")], &[]);
    let made = gather(
        "second/pack",
        &[file("skills/tidy/SKILL.md", "Two.")],
        &held,
    );
    assert_eq!(made[0].id, "tidy-second");
    let again = gather(
        "first/pack",
        &[file("skills/tidy/SKILL.md", "Three.")],
        &held,
    );
    assert_eq!(again[0].id, "tidy");
    let kept = gather("owner/repo", &[file("skills/task/SKILL.md", "Four.")], &[]);
    assert_eq!(kept[0].id, "task-owner");
}

#[test]
fn stored_skills_come_back_the_same() {
    let made = gather(
        "owner/repo",
        &[file("skills/tidy/SKILL.md", "Tidy it.")],
        &[],
    );
    assert_eq!(parse(&stored(&made)), made);
    assert!(parse("not json").is_empty());
    assert!(parse(r#"[{"id":"x"}]"#).is_empty());
}

#[test]
fn a_prompt_calls_a_skill_by_its_slash_name() {
    let made = gather(
        "owner/repo",
        &[file("skills/tidy/SKILL.md", "Tidy it.")],
        &[],
    );
    let (skill, task) = called(&made, "/tidy the launch plan").unwrap();
    assert_eq!((skill.id.as_str(), task), ("tidy", "the launch plan"));
    assert!(called(&made, "/other thing").is_none());
    assert!(called(&made, "tidy the plan").is_none());
}

#[test]
fn a_root_skill_file_uses_its_front_matter_name() {
    let made = gather(
        "nothinx/naskah-id",
        &[file(
            "SKILL.md",
            "---\nname: naskah-id\ndescription: Indonesian academic writing\n---\n\nFollow EYD V.\n",
        )],
        &[],
    );
    assert_eq!(made[0].id, "naskah-id");
    assert_eq!(made[0].source, "nothinx/naskah-id/SKILL.md");
}

/// A pack goes into the Bot's instructions, so Vestra never brings one in by itself.
#[test]
fn a_pack_comes_in_only_after_a_press_on_install() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = crate::test_app(dir.path());
    load_skills(&mut app);
    let pack = || Ok(("owner/repo".to_owned(), vec![file("skills/tidy/SKILL.md", "Tidy it.")]));
    assert!(!land(&mut app, pack()));
    assert!(app.set.pack.skills.is_empty() && app.store.setting(SETTING).is_none());

    app.set.pack.busy = true;
    assert!(land(&mut app, pack()));
    assert_eq!(app.set.pack.skills.iter().map(|skill| skill.id.as_str()).collect::<Vec<_>>(), ["tidy"]);
    // One pack never brings another along.
    assert!(!app.set.pack.busy);
}
