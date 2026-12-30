use std::path::Path;

use super::*;

#[test]
fn a_markdown_file_is_named_by_its_first_heading_else_by_the_file() {
    assert_eq!(
        page_from("\n# Launch plan\n\nShip it.\n", "file"),
        ("Launch plan".to_owned(), "Ship it.".to_owned())
    );
    assert_eq!(
        page_from("Just text\nmore", "Meeting"),
        ("Meeting".to_owned(), "Just text\nmore".to_owned())
    );
}

#[test]
fn markdown_links_follow_the_imported_source_even_if_its_old_id_is_taken() {
    let mut db = vestra_core::open_database(Path::new(":memory:")).unwrap();
    let page = |id, title: &str, body: &str| ImportedPage {
        export_id: Some((100, id)),
        title: title.into(),
        body: body.into(),
    };
    insert_pages(&mut db, vec![page(1, "Other", "Keep")]).unwrap();
    let example = concat!(
        "```md title=example\n[Source](vestra-note:1)\n```\n",
        "~~~\n[Demo](vestra-note:3)\n~~~\n",
        "```sql SELECT 1\n``` print('hello')\n\n---"
    );
    insert_pages(
        &mut db,
        vec![
            page(
                2,
                "Decision",
                &format!("{example}\n[Source](vestra-note:1)\n[Other](vestra-note:3)"),
            ),
            page(1, "Meeting", "Notes"),
        ],
    )
    .unwrap();
    assert_eq!(vestra_core::get_note(&db, 1).unwrap().body, "Keep");
    assert_eq!(
        vestra_core::get_note(&db, 2).unwrap().body,
        format!(
            "{example}\n[Source](vestra-note:3)\nOther · #3 ({})",
            t("unavailable")
        )
    );
}

#[test]
fn only_pages_from_the_same_export_can_supply_a_source() {
    use std::io::Read;

    let root = tempfile::tempdir().unwrap();
    vestra_core::ensure_layout(root.path()).unwrap();
    let mut db = vestra_core::open_database(&vestra_core::database_path(root.path())).unwrap();
    let link = "[Source](vestra-note:1)";
    insert_pages(&mut db, vec![imported_page("Minutes", "Meeting")]).unwrap();
    vestra_core::create_note(
        &db,
        "Decision".into(),
        String::new(),
        String::new(),
        link.into(),
        None,
        None,
    )
    .unwrap();
    let path = vestra_core::export_notes_markdown_zip(root.path()).unwrap();
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    let mut read = |name| {
        let mut text = String::new();
        zip.by_name(name)
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        imported_page(&text, "Renamed")
    };
    let meeting = read("Inbox/Meeting-1.md");
    let decision = read("Inbox/Decision-2.md");
    assert_eq!(meeting.body, "Minutes");
    assert_eq!(decision.body, link);
    assert_eq!(meeting.export_id.unwrap().0, decision.export_id.unwrap().0);
    let mut other = read("Inbox/Meeting-1.md");
    other.export_id.as_mut().unwrap().0 ^= 1;
    insert_pages(
        &mut db,
        vec![decision, other, imported_page("Other", "Roadmap-1")],
    )
    .unwrap();
    assert_eq!(
        vestra_core::get_note(&db, 3).unwrap().body,
        format!("Source · #1 ({})", t("unavailable"))
    );
    insert_pages(&mut db, vec![meeting, read("Inbox/Decision-2.md")]).unwrap();
    assert_eq!(
        vestra_core::get_note(&db, 7).unwrap().body,
        "[Source](vestra-note:6)"
    );
}

#[test]
fn a_notion_file_name_loses_its_id() {
    assert_eq!(
        page_name(Path::new("Roadmap 0123456789abcdef0123456789abcdef.md")),
        "Roadmap"
    );
    assert_eq!(page_name(Path::new("Two words.md")), "Two words");
}

#[test]
fn csv_cells_keep_commas_quotes_and_line_breaks_inside_quotes() {
    let rows = csv_rows("title,notes\r\n\"Pay, then file\",\"say \"\"hi\"\"\nagain\"\n\n");
    assert_eq!(
        rows,
        vec![
            vec!["title".to_owned(), "notes".to_owned()],
            vec!["Pay, then file".to_owned(), "say \"hi\"\nagain".to_owned()],
        ]
    );
}

#[test]
fn tasks_are_read_by_column_name_and_rows_without_a_title_are_skipped() {
    let rows = csv_rows("Priority,Task,Body\nHigh,Send invoice,today\nlow,,nothing\n");
    assert_eq!(
        tasks_from(&rows).unwrap(),
        vec![(
            "Send invoice".to_owned(),
            "today".to_owned(),
            "high".to_owned()
        )]
    );
    assert!(tasks_from(&csv_rows("owner,when\nme,now\n")).is_err());
    assert!(tasks_from(&csv_rows("title\n")).is_err());
}

// Real Settings backup/export/restore entry points. All fixture procedures and
// attachment bytes are synthetic; approved versions are created by the native
// managed publisher, never by manually constructing approval rows.
#[derive(Clone)]
struct KnownSkill {
    bot: i64,
    id: i64,
    active: i64,
    paused: bool,
    raw: Vec<(i64, String)>,
}

const FIXTURE_ATTACHMENT: &[u8] = b"synthetic backup attachment";

fn skill_backup_fixture() -> (tempfile::TempDir, App, Vec<KnownSkill>, String) {
    use crate::bots::{Origin, Procedure, skill_files};
    let root = tempfile::tempdir().unwrap();
    let mut app = crate::test_app(root.path());
    super::super::bot_view::load(&mut app);
    let asset = app
        .store
        .write(|db| {
            vestra_core::write_setting(db, "native.onboarded", "1")?;
            vestra_core::import_file_bytes(
                root.path(),
                db,
                "fixture.txt",
                "text/plain",
                FIXTURE_ATTACHMENT,
                "Files",
            )
        })
        .unwrap();
    let bot = super::super::bot_view::change(&mut app, |fleet, db| {
        fleet.add_scoped_with_floor(db, "Synthetic skill owner".into(), String::new(), None, 0)
    })
    .unwrap();
    let origin = Origin {
        manual: true,
        ..Default::default()
    };
    let mut known = Vec::new();
    for (owner, paused) in [(0, false), (bot, true)] {
        let mut body = Procedure {
            name: format!("Synthetic classification {owner}"),
            purpose: "Classify labels".into(),
            triggers: vec!["classify labels".into()],
            steps: vec!["Use uppercase labels".into()],
            limits: vec!["Only classify supplied words".into()],
            stops: vec![],
        };
        let (id, v1) = super::super::bot_view::change(&mut app, |fleet, db| {
            fleet.publish_manual_skill(db, root.path(), owner, None, None, &body, &origin, None)
        })
        .unwrap();
        assert_eq!(v1, 1);
        let first = skill_files::read_managed(root.path(), owner, id)
            .unwrap()
            .unwrap();
        body.steps.push("Include the count".into());
        let (_, v2) = super::super::bot_view::change(&mut app, |fleet, db| {
            fleet.publish_manual_skill(db, root.path(), owner, None, Some(id), &body, &origin, None)
        })
        .unwrap();
        assert_eq!(v2, 2);
        let second = skill_files::read_managed(root.path(), owner, id)
            .unwrap()
            .unwrap();
        if paused {
            super::super::bot_view::change(&mut app, |fleet, db| {
                fleet.pause_skill(db, owner, id, true)
            })
            .unwrap();
        }
        known.push(KnownSkill {
            bot: owner,
            id,
            active: v2,
            paused,
            raw: vec![(v1, first), (v2, second)],
        });
    }
    app.page = crate::Page::Settings;
    super::super::settings::load_settings(&mut app);
    super::super::settings::select_settings(&mut app, 5);
    app.set.advanced = true;
    (root, app, known, asset.relative_path)
}

fn skill_backup_window(app: App) -> rune::Runtime<App> {
    let mut rt = rune::Runtime::new(app, crate::view, (1560., 2600.), rune::Env::new(true, 1.));
    for _ in 0..6 {
        rt.frame(1. / 60.);
    }
    rt
}

fn one_new_root(parent: &Path, prefix: &str) -> PathBuf {
    let mut found = std::fs::read_dir(parent)
        .unwrap()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_dir()
                && path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|name| name.starts_with(prefix))
        })
        .collect::<Vec<_>>();
    assert_eq!(
        found.len(),
        1,
        "expected exactly one {prefix} output in {}",
        parent.display()
    );
    found.pop().unwrap()
}

fn assert_skill_backup_root(root: &Path, known: &[KnownSkill], attachment: &str) {
    use crate::bots::{Fleet, skill_files};
    let db = vestra_core::open_database(&vestra_core::database_path(root)).unwrap();
    assert_eq!(
        db.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "ok"
    );
    assert_eq!(
        std::fs::read(root.join(attachment)).unwrap(),
        FIXTURE_ATTACHMENT,
        "known ordinary attachment preserved"
    );
    let fleet = Fleet::load(&db).unwrap();
    for k in known {
        let skill = fleet
            .skills(&db, k.bot)
            .unwrap()
            .into_iter()
            .find(|s| s.id == k.id)
            .unwrap();
        assert_eq!(
            (skill.bot, skill.active, skill.paused),
            (k.bot, Some(k.active), k.paused),
            "owner/active/paused unchanged"
        );
        assert_eq!(skill.versions.len(), k.raw.len());
        for (version, raw) in &k.raw {
            assert!(skill.version(*version).unwrap().approved);
            assert_eq!(
                fleet
                    .managed_version_markdown(&db, k.bot, k.id, *version)
                    .unwrap()
                    .as_deref(),
                Some(raw.as_str()),
                "approved history preserved"
            );
        }
        let current = &k.raw.last().unwrap().1;
        let digest = skill_files::digest(current);
        assert_eq!(
            fleet.approved_skill_markdown(&db, k.bot, k.id).unwrap(),
            Some((current.clone(), digest))
        );
        assert_eq!(
            skill_files::read_managed(root, k.bot, k.id)
                .unwrap()
                .as_deref(),
            Some(current.as_str()),
            "restored/exported approved canonical SKILL.md must exist with exact bytes, even when paused"
        );
        assert!(
            !fleet.managed_needs_sync(&db, root, k.bot).unwrap(),
            "ready to use the exact approved skill, without recovery errors"
        );
        assert_eq!(
            skill.in_force().is_some(),
            !k.paused,
            "paused status retained"
        );
    }
}

#[test]
fn backup_export_recovers_exact_approved_and_paused_skill_files() {
    let (root, app, known, attachment) = skill_backup_fixture();
    let mut rt = skill_backup_window(app);
    rt.click("set-backup-export");
    assert!(rt.state.store.error.is_none(), "{:?}", rt.state.store.error);
    let copy = one_new_root(&root.path().join("Exports"), "Workspace-");
    assert_skill_backup_root(root.path(), &known, &attachment);
    assert_skill_backup_root(&copy, &known, &attachment);
}

#[test]
fn workspace_copy_recovers_exact_approved_and_paused_skill_files() {
    let (root, app, known, attachment) = skill_backup_fixture();
    let mut rt = skill_backup_window(app);
    rt.click("set-backup-copy");
    assert!(rt.state.store.error.is_none(), "{:?}", rt.state.store.error);
    let copy = one_new_root(&root.path().join("Exports"), "Workspace-");
    assert_skill_backup_root(root.path(), &known, &attachment);
    assert_skill_backup_root(&copy, &known, &attachment);
}

#[test]
fn restore_point_recovers_exact_approved_and_paused_skill_files() {
    let (root, app, known, attachment) = skill_backup_fixture();
    let mut rt = skill_backup_window(app);
    rt.click("set-backup-now");
    assert_eq!(rt.state.set.safety.points.len(), 1);
    rt.click("set-point-restore-0");
    assert!(rt.state.store.error.is_none(), "{:?}", rt.state.store.error);
    let restored = one_new_root(root.path(), "Restored-");
    assert_skill_backup_root(root.path(), &known, &attachment);
    assert_skill_backup_root(&restored, &known, &attachment);
}

#[test]
fn chosen_backup_file_recovers_exact_approved_and_paused_skill_files() {
    let (root, app, known, attachment) = skill_backup_fixture();
    // Old portable copy deliberately contains only approved DB bytes and attachments.
    let portable = PathBuf::from(vestra_core::export_workspace_copy(root.path()).unwrap());
    let source = vestra_core::database_path(&portable);
    let mut rt = skill_backup_window(app);
    rt.click("set-import-backup");
    assert!(rt.file_dialog().is_some(), "actual native file picker");
    rt.resolve_file_dialog_files(Some(vec![source])).unwrap();
    for _ in 0..6 {
        rt.frame(1. / 60.);
    }
    assert!(rt.state.store.error.is_none(), "{:?}", rt.state.store.error);
    let restored = one_new_root(root.path(), "Restored-");
    assert_skill_backup_root(root.path(), &known, &attachment);
    assert_skill_backup_root(&restored, &known, &attachment);
}

fn snapshot_companion(snapshot: &Path) -> PathBuf {
    snapshot.with_file_name(format!(
        "{}-files",
        snapshot.file_stem().unwrap().to_string_lossy()
    ))
}

#[test]
fn restore_point_refuses_unlisted_companion_content() {
    let (root, app, known, attachment) = skill_backup_fixture();
    let mut rt = skill_backup_window(app);
    rt.click("set-backup-now");
    let companion = snapshot_companion(Path::new(&rt.state.set.safety.points[0].path));
    std::fs::write(
        companion.join("unlisted.txt"),
        b"synthetic unlisted content",
    )
    .unwrap();
    rt.click("set-point-restore-0");
    assert_skill_backup_root(root.path(), &known, &attachment);
    assert!(
        rt.state.store.error.is_some(),
        "unexpected companion path must cause an explicit restore error, not be silently copied"
    );
    assert!(
        !std::fs::read_dir(root.path())
            .unwrap()
            .filter_map(Result::ok)
            .any(|e| e.file_name().to_string_lossy().starts_with("Restored-")),
        "known-invalid snapshot must not create a restore destination"
    );
}

#[test]
fn restore_point_refuses_companion_directory_alias() {
    let (root, app, known, attachment) = skill_backup_fixture();
    let mut rt = skill_backup_window(app);
    rt.click("set-backup-now");
    let companion = snapshot_companion(Path::new(&rt.state.set.safety.points[0].path));
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(
        outside.path().join("fixture.txt"),
        b"synthetic external substitute",
    )
    .unwrap();
    std::fs::write(
        outside.path().join("unlisted.txt"),
        b"synthetic unlisted content",
    )
    .unwrap();
    let files = companion.join("Files");
    std::fs::remove_dir_all(&files).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(outside.path(), &files).unwrap();
    #[cfg(windows)]
    {
        // Directory junctions require no elevation; this tests the Windows reparse boundary.
        let result = std::process::Command::new("cmd.exe")
            .args(["/C", "mklink", "/J"])
            .arg(&files)
            .arg(outside.path())
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "synthetic Windows junction setup failed: {}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
    rt.click("set-point-restore-0");
    #[cfg(unix)]
    std::fs::remove_file(&files).unwrap();
    #[cfg(windows)]
    std::fs::remove_dir(&files).unwrap();
    assert_skill_backup_root(root.path(), &known, &attachment);
    assert!(
        rt.state.store.error.is_some(),
        "linked/reparse companion must cause an explicit restore error"
    );
    assert!(
        !std::fs::read_dir(root.path())
            .unwrap()
            .filter_map(Result::ok)
            .any(|e| e.file_name().to_string_lossy().starts_with("Restored-")),
        "unsafe snapshot must not create a restore destination"
    );
}

#[test]
fn recovery_never_overwrites_unknown_canonical_file_or_existing_workspace() {
    use crate::bots::skill_files;
    let (root, _app, known, attachment) = skill_backup_fixture();
    let before =
        super::skill_backup::Creation::before(root.path(), super::skill_backup::Kind::Copy)
            .unwrap();
    let output = PathBuf::from(vestra_core::export_workspace_copy(root.path()).unwrap());
    let current = known[0].raw.last().unwrap().1.clone();
    let unknown = current.replace("Include the count", "Unreviewed local phrase");
    assert_ne!(unknown, current);
    skill_files::publish_managed(&output, known[0].bot, known[0].id, None, &unknown).unwrap();
    let report = before.recover(&output).unwrap();
    assert_eq!(
        report.unresolved.into_iter().collect::<Vec<_>>(),
        vec![(known[0].bot, known[0].id)]
    );
    assert_eq!(
        report.recovered, 1,
        "other valid paused skill still recovered"
    );
    assert_eq!(
        skill_files::read_managed(&output, known[0].bot, known[0].id).unwrap(),
        Some(unknown.clone())
    );
    let later = super::skill_backup::Creation::before(root.path(), super::skill_backup::Kind::Copy)
        .unwrap();
    assert!(
        later.recover(&output).is_err(),
        "preexisting output is never in scope"
    );
    assert_eq!(
        skill_files::read_managed(&output, known[0].bot, known[0].id).unwrap(),
        Some(unknown)
    );
    assert_skill_backup_root(root.path(), &known, &attachment);
}

#[test]
fn unresolved_publication_journal_is_reported_and_never_replayed_by_export() {
    use crate::bots::skill_files;
    let (root, mut app, known, attachment) = skill_backup_fixture();
    let k = &known[0];
    let old = &k.raw.last().unwrap().1;
    let next = old.replace("Include the count", "Unfinished review step");
    app.store.write(|db|{
        db.execute("INSERT INTO bot_skill_file_journal(skill,bot,base,expected_next,expected_digest,version,raw,digest,operation,created) VALUES(?1,?2,2,3,?3,3,?4,?5,'publish',1)",
            rusqlite::params![k.id,k.bot,skill_files::digest(old),next,skill_files::digest(&next)]).map_err(|e|e.to_string())?;
        Ok(())
    }).unwrap();
    let mut rt = skill_backup_window(app);
    rt.click("set-backup-export");
    assert!(
        rt.state
            .store
            .error
            .as_ref()
            .is_some_and(|e| e.contains(t("Unresolved bot/skill IDs:")))
    );
    let output = one_new_root(&root.path().join("Exports"), "Workspace-");
    assert_eq!(
        skill_files::read_managed(&output, k.bot, k.id).unwrap(),
        None,
        "unresolved journal does not activate, replay or synthesize a file"
    );
    assert_eq!(
        skill_files::read_managed(&output, known[1].bot, known[1].id)
            .unwrap()
            .as_deref(),
        Some(known[1].raw.last().unwrap().1.as_str())
    );
    let restored = rusqlite::Connection::open(vestra_core::database_path(&output)).unwrap();
    let recorded: String = restored
        .query_row(
            "SELECT raw FROM bot_skill_file_journal WHERE skill=?1",
            [k.id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(recorded, next);
    assert_eq!(
        restored
            .query_row("SELECT active FROM bot_skills WHERE id=?1", [k.id], |r| r
                .get::<_, i64>(
                0
            ))
            .unwrap(),
        2
    );
    assert_eq!(
        skill_files::read_managed(root.path(), k.bot, k.id)
            .unwrap()
            .as_deref(),
        Some(old.as_str())
    );
    assert_eq!(
        std::fs::read(root.path().join(&attachment)).unwrap(),
        FIXTURE_ATTACHMENT
    );
}

#[test]
fn conflicting_approved_digest_is_not_reconstructed_from_the_backup() {
    use crate::bots::skill_files;
    let (root, _app, known, attachment) = skill_backup_fixture();
    let before =
        super::skill_backup::Creation::before(root.path(), super::skill_backup::Kind::Copy)
            .unwrap();
    let output = PathBuf::from(vestra_core::export_workspace_copy(root.path()).unwrap());
    let db = rusqlite::Connection::open(vestra_core::database_path(&output)).unwrap();
    db.execute(
        "UPDATE bot_skill_file_heads SET current_digest='bad-digest' WHERE skill=?1",
        [known[0].id],
    )
    .unwrap();
    drop(db);
    let report = before.recover(&output).unwrap();
    assert!(report.unresolved.contains(&(known[0].bot, known[0].id)));
    assert_eq!(
        skill_files::read_managed(&output, known[0].bot, known[0].id).unwrap(),
        None
    );
    assert_skill_backup_root(root.path(), &known, &attachment);
}

#[test]
fn a_legacy_database_without_canonical_tables_requires_no_skill_recovery() {
    let root = tempfile::tempdir().unwrap();
    vestra_core::ensure_layout(root.path()).unwrap();
    drop(vestra_core::open_database(&vestra_core::database_path(root.path())).unwrap());
    let before =
        super::skill_backup::Creation::before(root.path(), super::skill_backup::Kind::Copy)
            .unwrap();
    let output = PathBuf::from(vestra_core::export_workspace_copy(root.path()).unwrap());
    assert!(!before.recover(&output).unwrap().affected());
    assert!(!output.join("bots").exists());
}

#[test]
fn choosing_snapshot_database_preserves_its_known_attachments_and_approved_skills() {
    let (root, app, known, attachment) = skill_backup_fixture();
    let mut rt = skill_backup_window(app);
    rt.click("set-backup-now");
    let snapshot = PathBuf::from(&rt.state.set.safety.points[0].path);
    rt.click("set-restore-file");
    rt.resolve_file_dialog_files(Some(vec![snapshot])).unwrap();
    for _ in 0..6 {
        rt.frame(1. / 60.);
    }
    assert!(rt.state.store.error.is_none(), "{:?}", rt.state.store.error);
    assert_skill_backup_root(&one_new_root(root.path(), "Restored-"), &known, &attachment);
    assert_skill_backup_root(root.path(), &known, &attachment);
}

#[test]
fn snapshot_missing_or_checksum_changed_attachment_is_explicitly_refused() {
    for missing in [false, true] {
        let (root, app, known, attachment) = skill_backup_fixture();
        let mut rt = skill_backup_window(app);
        rt.click("set-backup-now");
        let companion = snapshot_companion(Path::new(&rt.state.set.safety.points[0].path));
        let file = companion.join(&attachment);
        if missing {
            std::fs::remove_file(file).unwrap();
        } else {
            std::fs::write(file, b"synthetic substituted attachment").unwrap();
        }
        rt.click("set-point-restore-0");
        assert!(
            rt.state.store.error.is_some(),
            "changed/missing recorded file must be reported"
        );
        assert!(
            !std::fs::read_dir(root.path())
                .unwrap()
                .filter_map(Result::ok)
                .any(|e| e.file_name().to_string_lossy().starts_with("Restored-"))
        );
        assert_skill_backup_root(root.path(), &known, &attachment);
    }
}

#[test]
fn selected_portable_backup_refuses_directory_alias_before_new_root() {
    let (root, app, known, attachment) = skill_backup_fixture();
    let portable = PathBuf::from(vestra_core::export_workspace_copy(root.path()).unwrap());
    let source = vestra_core::database_path(&portable);
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(
        outside.path().join("fixture.txt"),
        b"synthetic external substitute",
    )
    .unwrap();
    let files = portable.join("Files");
    std::fs::remove_dir_all(&files).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(outside.path(), &files).unwrap();
    #[cfg(windows)]
    {
        let result = std::process::Command::new("cmd.exe")
            .args(["/C", "mklink", "/J"])
            .arg(&files)
            .arg(outside.path())
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "synthetic Windows junction setup failed: {}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
    let mut rt = skill_backup_window(app);
    rt.click("set-import-backup");
    rt.resolve_file_dialog_files(Some(vec![source])).unwrap();
    for _ in 0..6 {
        rt.frame(1. / 60.);
    }
    #[cfg(unix)]
    std::fs::remove_file(&files).unwrap();
    #[cfg(windows)]
    std::fs::remove_dir(&files).unwrap();
    assert!(
        rt.state.store.error.is_some(),
        "linked portable path must cause explicit error"
    );
    assert!(
        !std::fs::read_dir(root.path())
            .unwrap()
            .filter_map(Result::ok)
            .any(|e| e.file_name().to_string_lossy().starts_with("Restored-"))
    );
    assert_skill_backup_root(root.path(), &known, &attachment);
}
