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
    assert!(rt.state.store.error.is_none());
    assert!(rt.state.set.said.as_ref().is_some_and(|words|words.contains(t("Copied authorization records held for fresh review:"))));
    let output = one_new_root(&root.path().join("Exports"), "Workspace-");
    assert_eq!(
        skill_files::read_managed(&output, k.bot, k.id).unwrap(),
        Some(old.clone()),
        "copied journal is held, so only the original approved active bytes are reconstructed"
    );
    assert_eq!(
        skill_files::read_managed(&output, known[1].bot, known[1].id)
            .unwrap()
            .as_deref(),
        Some(known[1].raw.last().unwrap().1.as_str())
    );
    let restored = rusqlite::Connection::open(vestra_core::database_path(&output)).unwrap();
    let archived:String=restored.query_row("SELECT payload FROM bot_skill_fork_holds WHERE source_table='bot_skill_file_journal'",[],|r|r.get(0)).unwrap();
    let archived:serde_json::Value=serde_json::from_str(&archived).unwrap();
    assert_eq!(archived["skill"],k.id);
    assert_eq!(archived["raw"],next);
    assert_eq!(archived["digest"],skill_files::digest(&next));
    assert_eq!(restored.query_row("SELECT COUNT(*) FROM bot_skill_file_journal",[],|r|r.get::<_,i64>(0)).unwrap(),0);
    let source_pending=rt.state.store.read(|db|db.query_row("SELECT raw FROM bot_skill_file_journal WHERE skill=?1",[k.id],|r|r.get::<_,String>(0)).map_err(|e|e.to_string())).unwrap();
    assert_eq!(source_pending,next);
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

// Append to pages/settings_backup_tests.rs on the exact integrated tree.
#[test]
fn fork_snapshot_never_replays_pending_performance_rollback_after_opening_assistant() {
    use crate::bots::{Origin,Procedure,UseTicket,skill_files};
    let (root, mut app, mut known, attachment)=skill_backup_fixture();
    let origin=Origin{manual:true,..Default::default()};
    let body=|n|Procedure{name:"Fork formatting QA".into(),purpose:"Synthetic summary".into(),triggers:vec!["synthetic summary".into()],steps:vec![format!("Always use exactly {n} bullets")],..Default::default()};
    let route=skill_files::digest("synthetic route A");
    let (id,v1)=super::super::bot_view::change(&mut app,|fleet,db| {
        vestra_core::write_setting(db,"bot.learns","auto")?;
        fleet.publish_manual_skill(db,root.path(),0,None,None,&body(3),&origin,None)
    }).unwrap();
    assert_eq!(v1,1);
    let first=skill_files::read_managed(root.path(),0,id).unwrap().unwrap();
    let old=UseTicket{bot:0,skill:id,version:1,raw_digest:skill_files::digest(&first),model_digest:route.clone(),name:"Fork formatting QA".into(),exact_file:true,score_eligible:true,performance_trial:true};
    for n in 0..10 {
        assert!(super::super::bot_view::change(&mut app,|fleet,db|fleet.record_managed_use(db,&old,1,n,"Synthetic summary","- One\n- Two\n- Three",true,true)).unwrap().is_none());
    }
    let (_,v2)=super::super::bot_view::change(&mut app,|fleet,db|fleet.publish_manual_skill(db,root.path(),0,None,Some(id),&body(4),&origin,None)).unwrap();
    assert_eq!(v2,2);
    let second=skill_files::read_managed(root.path(),0,id).unwrap().unwrap();
    // Same synthetic historical activation receipt as skill_uses backend scoring
    // test. Actual provider activation is tested separately in reviewer fixture.
    app.store.write(|db| {
        let current_body:String=db.query_row("SELECT body FROM bot_skill_versions WHERE skill=?1 AND version=2",[id],|r|r.get(0)).map_err(|e|e.to_string())?;
        db.execute("INSERT INTO bot_skill_review_activations(candidate,bot,skill,version,body_digest,proof_digest,at) VALUES(777,0,?1,2,?2,?3,0)",rusqlite::params![id,skill_files::digest(&current_body),skill_files::digest("synthetic activation proof")]).map_err(|e|e.to_string())?;
        vestra_core::write_setting(db,"native.chats",r#"{"folders":[],"chats":[{"id":1,"title":"Synthetic retained","folder":"","turns":[[true,"old synthetic question"],[false,"old synthetic answer"]]}],"archived":[],"current":1}"#)?;
        Ok(())
    }).unwrap();
    let current=UseTicket{bot:0,skill:id,version:2,raw_digest:skill_files::digest(&second),model_digest:route,name:"Fork formatting QA".into(),exact_file:true,score_eligible:true,performance_trial:true};
    for n in 10..20 {
        let rollback=super::super::bot_view::change(&mut app,|fleet,db|fleet.record_managed_use(db,&current,1,n,"Synthetic summary","- Wrong",true,true)).unwrap();
        if n<19 {assert!(rollback.is_none());}else{assert_eq!(rollback.unwrap().previous,Some(1));}
    }
    known.push(KnownSkill{bot:0,id,active:2,paused:false,raw:vec![(1,first.clone()),(2,second.clone())]});
    let mut rt=skill_backup_window(app);
    rt.click("set-backup-now");
    assert_eq!(rt.state.set.safety.points.len(),1);
    // Normal same-root claim finishes after snapshot; its authorization is not
    // retroactively inherited by restored roots.
    super::super::assistant::load_chats(&mut rt.state);
    let read_active=|path:&Path| {
        let db=rusqlite::Connection::open(vestra_core::database_path(path)).unwrap();
        db.query_row("SELECT active FROM bot_skills WHERE id=?",[id],|r|r.get::<_,Option<i64>>(0)).unwrap()
    };
    assert_eq!(read_active(root.path()),Some(1));
    assert_eq!(skill_files::read_managed(root.path(),0,id).unwrap().as_deref(),Some(first.as_str()));
    let original_before=std::fs::read(root.path().join(&attachment)).unwrap();
    rt.click("set-point-restore-0");
    let restored=one_new_root(root.path(),"Restored-");
    assert_eq!(read_active(&restored),Some(2));
    for _ in 0..2 {
        let mut copy=crate::test_app(&restored);
        super::super::bot_view::load(&mut copy);
        copy.page=crate::Page::Assistant;
        super::super::assistant::load_chats(&mut copy);
        assert_eq!(read_active(&restored),Some(2),"restored root applied copied pending performance rollback");
        assert_eq!(copy.chat.thread.iter().map(|(mine,words)|(*mine,words.as_str())).collect::<Vec<_>>(),vec![(true,"old synthetic question"),(false,"old synthetic answer")]);
        assert_skill_backup_root(&restored,&known,&attachment);
        assert_eq!(copy.store.read(|db|db.query_row("SELECT count(*) FROM bot_skill_uses WHERE skill=?",[id],|r|r.get::<_,i64>(0)).map_err(|e|e.to_string())).unwrap(),20);
    }
    assert_eq!(read_active(root.path()),Some(1));
    assert_eq!(skill_files::read_managed(root.path(),0,id).unwrap().as_deref(),Some(first.as_str()));
    assert_eq!(std::fs::read(root.path().join(&attachment)).unwrap(),original_before);
}
// Append to exact joint pages/settings_backup_tests.rs. The ordinary parser must
// reject permission-bearing Markdown; only a receipt-bound restore may write it.
#[test]
fn fork_copy_recovers_sensitive_exact_approved_raw_only_with_consumed_permission_receipt() {
    use crate::bots::{skill_files,skill_permission};
    for receipt in ["consumed","missing","stale","rejected"] {
        let (root, mut app, known, attachment)=skill_backup_fixture();
        let active=&known[0];
        let old=active.raw.last().unwrap().1.clone();
        let raw=old.replace("permissions: []","permissions: [send]");
        assert_ne!(old,raw);
        // Real exact explicit consent pipeline, not hand-constructed accepted receipt.
        let candidate=super::super::bot_view::change(&mut app,|fleet,db|fleet.stage_sensitive_permission(db,root.path(),0,active.id,&raw)).unwrap().unwrap();
        let digest=skill_files::digest(&raw);
        super::super::bot_view::change(&mut app,|fleet,db|fleet.accept_sensitive_permission(db,root.path(),0,candidate,&digest)).unwrap();
        let version=active.active+1;
        assert_eq!(app.store.read(|db|skill_permission::accepted(db,0,active.id,version,&digest)).unwrap(),Some(skill_permission::Permission::Send));
        assert_eq!(skill_files::read_managed(root.path(),0,active.id).unwrap().as_deref(),Some(raw.as_str()));
        // Negative cases simulate a historical damaged/corrupt receipt in isolated test DB,
        // not an alternate permission pipeline. Never publish from such a record.
        app.store.write(|db| {
            if receipt=="missing" {
                db.execute("DELETE FROM bot_skill_permission_versions WHERE skill=? AND version=?",rusqlite::params![active.id,version]).map_err(|e|e.to_string())?;
            }else if receipt!="consumed" {
                db.execute("UPDATE bot_skill_permission_candidates SET state=? WHERE id=?",rusqlite::params![receipt,candidate]).map_err(|e|e.to_string())?;
            }
            Ok(())
        }).unwrap();
        let original_receipt=|db:&rusqlite::Connection| db.query_row("SELECT state,digest,permission FROM bot_skill_permission_candidates WHERE id=?",[candidate],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?))).map_err(|e|e.to_string());
        let expected_receipt=app.store.read(original_receipt).unwrap();
        let mut rt=skill_backup_window(app);
        rt.click("set-backup-export");
        let output=one_new_root(&root.path().join("Exports"),"Workspace-");
        let restored=rusqlite::Connection::open(vestra_core::database_path(&output)).unwrap();
        assert_eq!(original_receipt(&restored).unwrap(),expected_receipt);
        assert_eq!(restored.query_row("SELECT active FROM bot_skills WHERE id=?",[active.id],|r|r.get::<_,i64>(0)).unwrap(),version);
        assert_eq!(rt.state.store.read(original_receipt).unwrap(),expected_receipt);
        assert_eq!(skill_files::read_managed(root.path(),0,active.id).unwrap().as_deref(),Some(raw.as_str()));
        assert_eq!(std::fs::read(output.join(&attachment)).unwrap(),FIXTURE_ATTACHMENT);
        assert_eq!(skill_files::read_managed(&output,known[1].bot,known[1].id).unwrap().as_deref(),Some(known[1].raw.last().unwrap().1.as_str()));
        if receipt=="consumed" {
            assert_eq!(skill_permission::accepted(&restored,0,active.id,version,&digest).unwrap(),Some(skill_permission::Permission::Send));
            assert_eq!(skill_files::read_managed(&output,0,active.id).unwrap().as_deref(),Some(raw.as_str()),"exact accepted approved SKILL.md is missing");
            assert!(rt.state.store.error.is_none(),"valid exact consumed receipt should recover: {:?}",rt.state.store.error);
        }else {
            assert_eq!(skill_files::read_managed(&output,0,active.id).unwrap(),None,"receipt {receipt} must not publish a sensitive declaration");
            assert!(rt.state.store.error.is_some(),"invalid receipt must be explicitly reported");
        }
    }
}
// Append to settings_backup_tests.rs. Core-only export simulates crash before
// native fork finalization. Store::at must hold this root, but not the source.
#[test]
fn incomplete_fresh_copy_cannot_open_native_workspace_before_authority_recovery() {
    let (root, _app, known, attachment)=skill_backup_fixture();
    let creation=super::skill_backup::Creation::before(root.path(),super::skill_backup::Kind::Copy).unwrap();
    let fork=PathBuf::from(vestra_core::export_workspace_copy(root.path()).unwrap());
    let marker=fork.join(".vestra").join("skill-fork.pending");
    assert!(marker.is_file(),"fresh core copy must create durable pending marker before native recovery");
    assert!(!root.path().join(".vestra").join("skill-fork.pending").exists());
    let held=crate::store::Store::at(Some(fork.clone()),false);
    assert!(held.reader().is_none() && held.root.is_none() && held.error.is_some(),"partial fork must not load Bot DB");
    let notch=crate::store::Store::at(Some(fork.clone()),true);
    assert!(notch.reader().is_none() && notch.root.is_none() && notch.error.is_some(),"partial fork must not load through Notch");
    assert!(crate::store::Store::at(Some(root.path().to_owned()),false).reader().is_some());
    creation.recover(&fork).unwrap();
    assert!(!marker.exists(),"only successful fresh-root recovery clears marker");
    assert!(crate::store::Store::at(Some(fork.clone()),false).reader().is_some());
    assert_skill_backup_root(&fork,&known,&attachment);
    assert_skill_backup_root(root.path(),&known,&attachment);
}

#[test]
fn invalid_fresh_copy_marker_stays_closed_without_mutating_original(){
    let (root,_app,known,attachment)=skill_backup_fixture();
    let creation=super::skill_backup::Creation::before(root.path(),super::skill_backup::Kind::Copy).unwrap();
    let fork=PathBuf::from(vestra_core::export_workspace_copy(root.path()).unwrap());
    let marker=fork.join(".vestra").join("skill-fork.pending");
    assert!(marker.is_file(),"fresh root must be marked before it is available");
    std::fs::write(&marker,b"synthetic damaged marker").unwrap();
    assert!(creation.recover(&fork).is_err());
    assert_eq!(std::fs::read(&marker).unwrap(),b"synthetic damaged marker");
    let held=crate::store::Store::at(Some(fork.clone()),false);
    assert!(held.reader().is_none()&&held.error.is_some());
    assert_skill_backup_root(root.path(),&known,&attachment);
}

// Append to native/src/pages/settings_backup_tests.rs on the joint tree.
// Fake provider only; actual Settings backup/restoration and actual source correction.
// No candidate row, reviewer result, active skill or approval is fabricated.
#[test]
fn restored_pending_reviewer_authority_cannot_autospend_after_fresh_correction() {
    use crate::bots::{ModelRef, skill_files, skill_review as db_review};
    use super::super::{assistant, bot_learn, bot_view, settings, skill_review, test_model};
    use std::time::{Duration, Instant};
    let _env=super::super::migration_gate_tests::ENV.lock().unwrap_or_else(|e|e.into_inner());
    let (root,mut app,mut known,attachment)=skill_backup_fixture();
    let (base,inbox)=test_model::receiver_with_usage();
    test_model::write(&mut app,"provider.kind","ollama");
    test_model::write(&mut app,"provider.name","QA synthetic reviewer");
    test_model::write(&mut app,"provider.url",&base);
    test_model::write(&mut app,"provider.model","author");
    let reviewer=ModelRef{provider:"custom".into(),via:"custom".into(),model:"reviewer".into(),base:Some(base.clone())};
    let new_bot=|app:&mut App,name:&str|bot_view::change(app,|fleet,db|fleet.add_scoped_with_floor(db,name.into(),String::new(),None,0)).unwrap();
    let approved_bot=new_bot(&mut app,"Synthetic approved reviewer owner");
    let pending_bot=new_bot(&mut app,"Synthetic pending reviewer owner");
    for bot in [approved_bot,pending_bot]{test_model::give(&mut app,bot,&base,"author");}
    let pick=|app:&mut App,bot|{bot_view::enter(app,true);assistant::switch_bot(app,bot);bot_learn::set_mode(app,bot_learn::Mode::Auto);};
    let make_candidate=|app:&mut App,bot|{
        test_model::talk(app,&inbox,"Summarize vendor meeting","- One\n- Two");
        test_model::talk(app,&inbox,"always use exactly 3 bullets","- One\n- Two\n- Three");
        app.store.read(|db|db.query_row("SELECT id FROM bot_skill_review_candidates WHERE bot=? AND state='pending' ORDER BY id DESC LIMIT 1",[bot],|r|r.get::<_,i64>(0)).map_err(|e|e.to_string())).unwrap()
    };
    let finish=|app:&mut App,candidate|{
        let call=test_model::next(&inbox);
        assert_eq!(call.model(),"reviewer");
        assert!(call.prompt().contains("exactly 3"));
        assert!(!call.all().contains("Summarize vendor"));
        call.reply.send("- Blue notebook\n- Green kite\n- Red mug".into()).unwrap();
        let until=Instant::now()+Duration::from_secs(20);
        loop{
            skill_review::poll(app,&mut rune::Tx::default());
            if app.store.read(|db|db.query_row("SELECT EXISTS(SELECT 1 FROM bot_skill_review_activations WHERE candidate=?)",[candidate],|r|r.get::<_,bool>(0)).map_err(|e|e.to_string())).unwrap(){break;}
            assert!(Instant::now()<until,"actual reviewer did not activate source candidate");
            std::thread::sleep(Duration::from_millis(15));
        }
        let skill=app.store.read(|db|db.query_row("SELECT skill FROM bot_skill_review_activations WHERE candidate=?",[candidate],|r|r.get::<_,i64>(0)).map_err(|e|e.to_string())).unwrap();
        assert_eq!(bot_learn::kept(app).iter().find(|s|s.id==skill).unwrap().active,Some(1));
        skill
    };
    pick(&mut app,approved_bot);
    let accepted_candidate=make_candidate(&mut app,approved_bot);
    skill_review::enable(&mut app,reviewer.clone());
    skill_review::start(&mut app,accepted_candidate);
    let approved_skill=finish(&mut app,accepted_candidate);
    let approved_raw=skill_files::read_managed(root.path(),approved_bot,approved_skill).unwrap().unwrap();
    known.push(KnownSkill{bot:approved_bot,id:approved_skill,active:1,paused:false,raw:vec![(1,approved_raw.clone())]});
    let receipt=app.store.read(|db|db.query_row("SELECT body_digest,proof_digest FROM bot_skill_review_activations WHERE candidate=?",[accepted_candidate],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?))).map_err(|e|e.to_string())).unwrap();

    pick(&mut app,pending_bot);
    let pending_candidate=make_candidate(&mut app,pending_bot);
    // Configuring after staging is real user consent, but existing candidates need the
    // explicit Run button: this produces a durable unclaimed pending snapshot.
    skill_review::enable(&mut app,reviewer.clone());
    let source_config=app.store.read(|db|db_review::config(db,pending_bot)).unwrap().unwrap();
    assert!(source_config.enabled);
    assert!(app.store.read(|db|db_review::preview(db,pending_bot,pending_candidate)).is_ok());
    let old_thread=app.chat.thread.clone();
    let budget=|app:&App|app.store.read(|db|db.query_row("SELECT COUNT(*) FROM bot_skill_review_budget",[],|r|r.get::<_,i64>(0)).map_err(|e|e.to_string())).unwrap();
    assert_eq!(budget(&app),1);
    test_model::nothing(&inbox);

    app.page=crate::Page::Settings;
    settings::load_settings(&mut app);
    settings::select_settings(&mut app,5);
    app.set.advanced=true;
    let mut rt=skill_backup_window(app);
    rt.click("set-backup-now");
    assert_eq!(rt.state.set.safety.points.len(),1);
    // Source explicitly consumes the pending snapshot candidate AFTER the backup.
    skill_review::start(&mut rt.state,pending_candidate);
    let source_skill=finish(&mut rt.state,pending_candidate);
    let source_raw=skill_files::read_managed(root.path(),pending_bot,source_skill).unwrap().unwrap();
    assert_eq!(budget(&rt.state),2);
    assert_eq!(rt.state.chat.thread,old_thread);
    test_model::nothing(&inbox);
    rt.click("set-point-restore-0");
    let restored=one_new_root(root.path(),"Restored-");
    assert_ne!(restored,root.path());
    assert_skill_backup_root(&restored,&known,&attachment);
    let mut copy=crate::test_app(&restored);
    bot_view::load(&mut copy);
    bot_view::enter(&mut copy,true);
    assistant::switch_bot(&mut copy,pending_bot);
    assistant::load_chats(&mut copy);
    assert_eq!(copy.chat.thread,old_thread);
    assert_eq!(budget(&copy),1);
    assert!(bot_learn::kept(&copy).is_empty(),"copied pending work cannot activate during load");
    test_model::nothing(&inbox);
    let ordinary=test_model::talk(&mut copy,&inbox,"Summarize planning meeting","- One\n- Two");
    assert_eq!(ordinary.model(),"author");
    test_model::nothing(&inbox);
    assert_eq!(budget(&copy),1);
    assert!(bot_learn::kept(&copy).is_empty());

    // A genuinely new correction above copied after_id exposes copied auto-spend
    // authority. It must remain a local candidate until fresh explicit consent.
    let corrected=test_model::talk(&mut copy,&inbox,"always use exactly 4 bullets","- One\n- Two\n- Three\n- Four");
    assert_eq!(corrected.model(),"author");
    if let Ok(call)=inbox.recv_timeout(Duration::from_millis(800)){
        let model=call.model().to_owned();
        drop(call);
        panic!("restored fork must not dispatch copied reviewer authority after fresh eligible correction; got {model}");
    }
    assert_eq!(budget(&copy),1,"copied reviewer authorization must not reserve a new paid attempt");
    assert!(bot_learn::kept(&copy).is_empty());
    assert_eq!(&copy.chat.thread[..old_thread.len()],old_thread.as_slice());
    let restored_config=copy.store.read(|db|db_review::config(db,pending_bot)).unwrap();
    assert!(restored_config.is_none_or(|c|!c.enabled&&c.epoch>source_config.epoch),"fork must require fresh reviewer consent");
    assert_eq!(copy.store.read(|db|db.query_row("SELECT state FROM bot_skill_review_candidates WHERE id=? AND bot=?",rusqlite::params![pending_candidate,pending_bot],|r|r.get::<_,String>(0)).map_err(|e|e.to_string())).unwrap(),"stale");
    assert_eq!(copy.store.read(|db|db.query_row("SELECT body_digest,proof_digest FROM bot_skill_review_activations WHERE candidate=?",[accepted_candidate],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?))).map_err(|e|e.to_string())).unwrap(),receipt);
    drop(copy);
    let mut reopened=crate::test_app(&restored);
    bot_view::load(&mut reopened);
    bot_view::enter(&mut reopened,true);
    assistant::switch_bot(&mut reopened,pending_bot);
    assistant::load_chats(&mut reopened);
    assert_eq!(budget(&reopened),1);
    assert!(bot_learn::kept(&reopened).is_empty());
    test_model::nothing(&inbox);
    assert_skill_backup_root(&restored,&known,&attachment);
// GREEN-only insertion in restored_pending_reviewer_authority_cannot_autospend_after_fresh_correction:
// place AFTER reopen/ordinary/no-paid assertions and assert_skill_backup_root(&restored,...) near
// the end, BEFORE source_db checks. The intended RED still fails earlier on copied auto-spend.
    let (fresh,fresh_state)=reopened.store.read(|db|db.query_row(
        "SELECT id,state FROM bot_skill_review_candidates WHERE bot=? AND id<>? ORDER BY id DESC LIMIT 1",
        rusqlite::params![pending_bot,pending_candidate],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?))
    ).map_err(|e|e.to_string())).unwrap();
    assert!(fresh>pending_candidate && fresh_state=="pending","new correction must create a fresh eligible local candidate");
    let held_config=reopened.store.read(|db|db_review::config(db,pending_bot)).unwrap();
    assert!(held_config.is_none_or(|c|!c.enabled));
    // Fresh explicit consent then explicit start; enabling alone does not spend.
    skill_review::enable(&mut reopened,reviewer.clone());
    assert!(reopened.store.read(|db|db_review::preview(db,pending_bot,fresh)).is_ok());
    test_model::nothing(&inbox);
    assert_eq!(budget(&reopened),1);
    skill_review::start(&mut reopened,fresh);
    let call=test_model::next(&inbox);
    assert_eq!(call.model(),"reviewer");
    assert!(call.prompt().contains("exactly 4"));
    assert!(!call.all().contains("Summarize planning"));
    call.reply.send("- Blue notebook\n- Green kite\n- Red mug\n- Yellow pencil".into()).unwrap();
    let until=Instant::now()+Duration::from_secs(20);
    loop {
        skill_review::poll(&mut reopened,&mut rune::Tx::default());
        if reopened.store.read(|db|db.query_row("SELECT EXISTS(SELECT 1 FROM bot_skill_review_activations WHERE candidate=?)",[fresh],|r|r.get::<_,bool>(0)).map_err(|e|e.to_string())).unwrap(){break;}
        assert!(Instant::now()<until,"fresh explicit reviewer did not activate new fork candidate");
        std::thread::sleep(Duration::from_millis(15));
    }
    let fork_skill=reopened.store.read(|db|db.query_row("SELECT skill FROM bot_skill_review_activations WHERE candidate=? AND bot=?",rusqlite::params![fresh,pending_bot],|r|r.get::<_,i64>(0)).map_err(|e|e.to_string())).unwrap();
    assert_eq!(budget(&reopened),2,"exactly one fresh explicit reviewer attempt");
    let fork_raw=skill_files::read_managed(&restored,pending_bot,fork_skill).unwrap().unwrap();
    assert!(fork_raw.contains("exactly 4 bullets"));
    assert!(!fork_raw.contains("exactly 3 bullets"));
    assert_eq!(reopened.store.read(|db|db.query_row("SELECT state FROM bot_skill_review_candidates WHERE id=?",[pending_candidate],|r|r.get::<_,String>(0)).map_err(|e|e.to_string())).unwrap(),"stale");
    assert!(!reopened.store.read(|db|db.query_row("SELECT EXISTS(SELECT 1 FROM bot_skill_review_activations WHERE candidate=?)",[pending_candidate],|r|r.get::<_,bool>(0)).map_err(|e|e.to_string())).unwrap());
    test_model::nothing(&inbox);
    assert_skill_backup_root(&restored,&known,&attachment);
    // Existing source_db checks below still require original budget=2 and exact original raw.

    let source_db=vestra_core::open_database(&vestra_core::database_path(root.path())).unwrap();
    assert_eq!(source_db.query_row("SELECT COUNT(*) FROM bot_skill_review_budget",[],|r|r.get::<_,i64>(0)).unwrap(),2);
    assert_eq!(source_db.query_row("SELECT active FROM bot_skills WHERE id=? AND bot=?",rusqlite::params![source_skill,pending_bot],|r|r.get::<_,Option<i64>>(0)).unwrap(),Some(1));
    assert_eq!(skill_files::read_managed(root.path(),pending_bot,source_skill).unwrap().as_deref(),Some(source_raw.as_str()));
}
// Append to settings_backup_tests.rs. Real independent reviewer retest failure;
// capture the exact crash window between worker persist and recovery consumer.
#[test]
fn restored_verified_active_retest_failure_never_rolls_back_snapshot_version() {
    use crate::bots::{ModelRef,skill_files,skill_active_retest as db_active};
    use super::super::{assistant,bot_learn,bot_view,settings,skill_review,skill_active_retest as active_ui,test_model};
    use std::time::{Duration,Instant};
    let _env=super::super::migration_gate_tests::ENV.lock().unwrap_or_else(|e|e.into_inner());
    let (root,mut app,mut known,attachment)=skill_backup_fixture();
    let(base,inbox)=test_model::receiver_with_usage();
    test_model::write(&mut app,"provider.kind","ollama");
    test_model::write(&mut app,"provider.name","Synthetic active reviewer QA");
    test_model::write(&mut app,"provider.url",&base);
    test_model::write(&mut app,"provider.model","author");
    let reviewer=ModelRef{provider:"custom".into(),via:"custom".into(),model:"reviewer".into(),base:Some(base.clone())};
    let bot=bot_view::change(&mut app,|fleet,db|fleet.add_scoped_with_floor(db,"Synthetic active retest owner".into(),String::new(),None,0)).unwrap();
    test_model::give(&mut app,bot,&base,"author");
    bot_view::enter(&mut app,true);
    assistant::switch_bot(&mut app,bot);
    bot_learn::set_mode(&mut app,bot_learn::Mode::Auto);
    let candidate=|app:&App|app.store.read(|db|db.query_row("SELECT id FROM bot_skill_review_candidates WHERE bot=? ORDER BY id DESC LIMIT 1",[bot],|r|r.get::<_,i64>(0)).map_err(|e|e.to_string())).unwrap();
    let finish=|app:&mut App,id,words:&str|{
        let call=test_model::next(&inbox);
        assert_eq!(call.model(),"reviewer");
        call.reply.send(words.into()).unwrap();
        let until=Instant::now()+Duration::from_secs(20);
        loop{
            skill_review::poll(app,&mut rune::Tx::default());
            if app.store.read(|db|db.query_row("SELECT EXISTS(SELECT 1 FROM bot_skill_review_activations WHERE candidate=?)",[id],|r|r.get::<_,bool>(0)).map_err(|e|e.to_string())).unwrap(){break;}
            assert!(Instant::now()<until,"reviewed snapshot version did not activate");
            std::thread::sleep(Duration::from_millis(15));
        }
    };
    test_model::talk(&mut app,&inbox,"Summarize vendor meeting","- One\n- Two");
    test_model::talk(&mut app,&inbox,"always use exactly 3 bullets","- One\n- Two\n- Three");
    let initial=candidate(&app);
    skill_review::enable(&mut app,reviewer);
    skill_review::start(&mut app,initial);
    finish(&mut app,initial,"- Blue notebook\n- Green kite\n- Red mug");
    let skill=bot_learn::kept(&app)[0].id;
    let first=skill_files::read_managed(root.path(),bot,skill).unwrap().unwrap();
    test_model::talk(&mut app,&inbox,"Summarize planning meeting","- One\n- Two\n- Three");
    test_model::talk(&mut app,&inbox,"always use exactly 4 bullets","- One\n- Two\n- Three\n- Four");
    let revision=candidate(&app);
    assert_ne!(revision,initial);
    finish(&mut app,revision,"- Blue notebook\n- Green kite\n- Red mug\n- Yellow pencil");
    assert_eq!(bot_learn::kept(&app)[0].active,Some(2));
    let second=skill_files::read_managed(root.path(),bot,skill).unwrap().unwrap();
    known.push(KnownSkill{bot,id:skill,active:2,paused:false,raw:vec![(1,first.clone()),(2,second.clone())]});
    let history=app.chat.thread.clone();
    app.bot_ui.learn.open=Some(skill);
    let evidence=app.store.read(|db|db_active::active_evidence(db,bot,skill)).unwrap();
    active_ui::start(&mut app,bot,skill,2,&evidence.identity);
    let call=test_model::next(&inbox);
    assert_eq!(call.model(),"reviewer");
    assert!(call.prompt().contains("exactly 4"));
    call.reply.send("- Blue notebook\n- Green kite\n- Red mug".into()).unwrap();
    let until=Instant::now()+Duration::from_secs(20);
    let failure=loop{
        // Worker only, NOT poll_recovery: exact durable result just before crash.
        active_ui::poll(&mut app,&mut rune::Tx::default());
        let failures=app.store.read(db_active::pending_active_failures).unwrap();
        if let Some((owner,which,version,digest))=failures.first(){
            assert_eq!((*owner,*which,*version),(bot,skill,2));
            break digest.clone();
        }
        assert!(Instant::now()<until,"actual evaluated failure not persisted");
        std::thread::sleep(Duration::from_millis(15));
    };
    assert!(active_ui::verified_active_failure(&app,bot,skill,2,&failure).is_ok());
    assert_eq!(bot_learn::kept(&app)[0].active,Some(2));
    let budget=|app:&App|app.store.read(|db|db.query_row("SELECT COUNT(*) FROM bot_skill_review_budget",[],|r|r.get::<_,i64>(0)).map_err(|e|e.to_string())).unwrap();
    assert_eq!(budget(&app),3);
    // This is exactly Settings > Back up now's core action. Capture before
    // running a UI frame because normal same-root recovery would consume it.
    let snapshot=vestra_core::backup_workspace_now(root.path()).unwrap();
    assert!(std::path::Path::new(&snapshot).is_file());
    assert_eq!(vestra_core::list_workspace_snapshots(root.path()).unwrap().len(),1);
    active_ui::poll_recovery(&mut app,&mut rune::Tx::default());
    assert_eq!(bot_learn::kept(&app)[0].active,Some(1));
    assert_eq!(skill_files::read_managed(root.path(),bot,skill).unwrap().as_deref(),Some(first.as_str()));
    assert_eq!(app.store.read(|db|db.query_row("SELECT consumed FROM bot_skill_active_retests WHERE failure_digest=?",[&failure],|r|r.get::<_,i64>(0)).map_err(|e|e.to_string())).unwrap(),1);
    app.page=crate::Page::Settings;
    settings::load_settings(&mut app);
    settings::select_settings(&mut app,5);
    // The direct core backup intentionally captured the worker/consumer crash seam;
    // refresh the real Settings safety list instead of reading its pre-backup cache.
    super::refresh(&mut app);
    app.set.advanced=true;
    let mut rt=skill_backup_window(app);
    assert_eq!(rt.state.set.safety.points.len(),1);
    rt.click("set-point-restore-0");
    let restored=one_new_root(root.path(),"Restored-");
    assert_skill_backup_root(&restored,&known,&attachment);
    let mut copy=crate::test_app(&restored);
    bot_view::load(&mut copy);
    bot_view::enter(&mut copy,true);
    assistant::switch_bot(&mut copy,bot);
    assistant::load_chats(&mut copy);
    // A normal restored-root startup/poll must not consume the copied receipt.
    active_ui::poll_recovery(&mut copy,&mut rune::Tx::default());
    assert_eq!(bot_learn::kept(&copy)[0].active,Some(2),"restored fork replayed old verified active retest failure");
    assert_eq!(copy.chat.thread,history);
    assert_eq!(budget(&copy),3);
    assert_eq!(copy.store.read(|db|db.query_row("SELECT consumed,invalidated FROM bot_skill_active_retests WHERE failure_digest=?",[&failure],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,i64>(1)?))).map_err(|e|e.to_string())).unwrap(),(0,1));
    assert!(db_active::pending_active_failures(copy.store.reader().unwrap()).unwrap().is_empty());
    let ordinary=test_model::talk(&mut copy,&inbox,"Summarize vendor meeting","- One\n- Two\n- Three\n- Four");
    assert_eq!(ordinary.model(),"author");
    test_model::nothing(&inbox);
    assert_eq!(bot_learn::kept(&copy)[0].active,Some(2));
    assert_eq!(budget(&copy),3);
    assert_skill_backup_root(&restored,&known,&attachment);
    drop(copy);
    let mut reopened=crate::test_app(&restored);
    bot_view::load(&mut reopened);
    bot_view::enter(&mut reopened,true);
    assistant::switch_bot(&mut reopened,bot);
    assistant::load_chats(&mut reopened);
    active_ui::poll_recovery(&mut reopened,&mut rune::Tx::default());
    assert_eq!(bot_learn::kept(&reopened)[0].active,Some(2));
    assert_eq!(budget(&reopened),3);
    test_model::nothing(&inbox);
    assert_eq!(skill_files::read_managed(root.path(),bot,skill).unwrap().as_deref(),Some(first.as_str()));
    assert_eq!(rt.state.store.read(|db|db.query_row("SELECT consumed FROM bot_skill_active_retests WHERE failure_digest=?",[&failure],|r|r.get::<_,i64>(0)).map_err(|e|e.to_string())).unwrap(),1);
}

// Append to settings_backup_tests.rs. Real independent reviewer retest failure;
// capture the exact crash window between worker persist and recovery consumer.
#[test]
fn restored_first_version_failure_never_pauses_snapshot_skill() {
    use crate::bots::{ModelRef,skill_files,skill_active_retest as db_active};
    use super::super::{assistant,bot_learn,bot_view,settings,skill_review,skill_active_retest as active_ui,test_model};
    use std::time::{Duration,Instant};
    let _env=super::super::migration_gate_tests::ENV.lock().unwrap_or_else(|e|e.into_inner());
    let (root,mut app,mut known,attachment)=skill_backup_fixture();
    let(base,inbox)=test_model::receiver_with_usage();
    test_model::write(&mut app,"provider.kind","ollama");
    test_model::write(&mut app,"provider.name","Synthetic active reviewer QA");
    test_model::write(&mut app,"provider.url",&base);
    test_model::write(&mut app,"provider.model","author");
    let reviewer=ModelRef{provider:"custom".into(),via:"custom".into(),model:"reviewer".into(),base:Some(base.clone())};
    let bot=bot_view::change(&mut app,|fleet,db|fleet.add_scoped_with_floor(db,"Synthetic active retest owner".into(),String::new(),None,0)).unwrap();
    test_model::give(&mut app,bot,&base,"author");
    bot_view::enter(&mut app,true);
    assistant::switch_bot(&mut app,bot);
    bot_learn::set_mode(&mut app,bot_learn::Mode::Auto);
    let candidate=|app:&App|app.store.read(|db|db.query_row("SELECT id FROM bot_skill_review_candidates WHERE bot=? ORDER BY id DESC LIMIT 1",[bot],|r|r.get::<_,i64>(0)).map_err(|e|e.to_string())).unwrap();
    let finish=|app:&mut App,id,words:&str|{
        let call=test_model::next(&inbox);
        assert_eq!(call.model(),"reviewer");
        call.reply.send(words.into()).unwrap();
        let until=Instant::now()+Duration::from_secs(20);
        loop{
            skill_review::poll(app,&mut rune::Tx::default());
            if app.store.read(|db|db.query_row("SELECT EXISTS(SELECT 1 FROM bot_skill_review_activations WHERE candidate=?)",[id],|r|r.get::<_,bool>(0)).map_err(|e|e.to_string())).unwrap(){break;}
            assert!(Instant::now()<until,"reviewed snapshot version did not activate");
            std::thread::sleep(Duration::from_millis(15));
        }
    };
    test_model::talk(&mut app,&inbox,"Summarize vendor meeting","- One\n- Two");
    test_model::talk(&mut app,&inbox,"always use exactly 3 bullets","- One\n- Two\n- Three");
    let initial=candidate(&app);
    skill_review::enable(&mut app,reviewer);
    skill_review::start(&mut app,initial);
    finish(&mut app,initial,"- Blue notebook\n- Green kite\n- Red mug");
    let skill=bot_learn::kept(&app)[0].id;
    let first=skill_files::read_managed(root.path(),bot,skill).unwrap().unwrap();
    known.push(KnownSkill{bot,id:skill,active:1,paused:false,raw:vec![(1,first.clone())]});
    let history=app.chat.thread.clone();
    app.bot_ui.learn.open=Some(skill);
    let evidence=app.store.read(|db|db_active::active_evidence(db,bot,skill)).unwrap();
    active_ui::start(&mut app,bot,skill,1,&evidence.identity);
    let call=test_model::next(&inbox);
    assert_eq!(call.model(),"reviewer");
    assert!(call.prompt().contains("exactly 3"));
    call.reply.send("- Blue notebook\n- Green kite".into()).unwrap();
    let until=Instant::now()+Duration::from_secs(20);
    let failure=loop{
        // Worker only, NOT poll_recovery: exact durable result just before crash.
        active_ui::poll(&mut app,&mut rune::Tx::default());
        let failures=app.store.read(db_active::pending_active_failures).unwrap();
        if let Some((owner,which,version,digest))=failures.first(){
            assert_eq!((*owner,*which,*version),(bot,skill,1));
            break digest.clone();
        }
        assert!(Instant::now()<until,"actual evaluated failure not persisted");
        std::thread::sleep(Duration::from_millis(15));
    };
    assert!(active_ui::verified_active_failure(&app,bot,skill,1,&failure).is_ok());
    assert_eq!(bot_learn::kept(&app)[0].active,Some(1));
    assert!(!bot_learn::kept(&app)[0].paused);
    let budget=|app:&App|app.store.read(|db|db.query_row("SELECT COUNT(*) FROM bot_skill_review_budget",[],|r|r.get::<_,i64>(0)).map_err(|e|e.to_string())).unwrap();
    assert_eq!(budget(&app),2);
    // This is exactly Settings > Back up now's core action. Capture before
    // running a UI frame because normal same-root recovery would consume it.
    let snapshot=vestra_core::backup_workspace_now(root.path()).unwrap();
    assert!(std::path::Path::new(&snapshot).is_file());
    assert_eq!(vestra_core::list_workspace_snapshots(root.path()).unwrap().len(),1);
    active_ui::poll_recovery(&mut app,&mut rune::Tx::default());
    assert_eq!(bot_learn::kept(&app)[0].active,Some(1));
    assert!(bot_learn::kept(&app)[0].paused,"source first version must be paused by genuine failed retest");
    assert_eq!(skill_files::read_managed(root.path(),bot,skill).unwrap().as_deref(),Some(first.as_str()));
    assert_eq!(app.store.read(|db|db.query_row("SELECT consumed FROM bot_skill_active_retests WHERE failure_digest=?",[&failure],|r|r.get::<_,i64>(0)).map_err(|e|e.to_string())).unwrap(),1);
    app.page=crate::Page::Settings;
    settings::load_settings(&mut app);
    settings::select_settings(&mut app,5);
    // The direct core backup intentionally captured the worker/consumer crash seam;
    // refresh the real Settings safety list instead of reading its pre-backup cache.
    super::refresh(&mut app);
    app.set.advanced=true;
    let mut rt=skill_backup_window(app);
    assert_eq!(rt.state.set.safety.points.len(),1);
    rt.click("set-point-restore-0");
    let restored=one_new_root(root.path(),"Restored-");
    assert_skill_backup_root(&restored,&known,&attachment);
    let mut copy=crate::test_app(&restored);
    bot_view::load(&mut copy);
    bot_view::enter(&mut copy,true);
    assistant::switch_bot(&mut copy,bot);
    assistant::load_chats(&mut copy);
    // A normal restored-root startup/poll must not consume the copied receipt.
    active_ui::poll_recovery(&mut copy,&mut rune::Tx::default());
    assert_eq!(bot_learn::kept(&copy)[0].active,Some(1));
    assert!(!bot_learn::kept(&copy)[0].paused,"restored fork replayed copied first-version pause");
    assert_eq!(copy.chat.thread,history);
    assert_eq!(budget(&copy),2);
    assert_eq!(copy.store.read(|db|db.query_row("SELECT consumed,invalidated FROM bot_skill_active_retests WHERE failure_digest=?",[&failure],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,i64>(1)?))).map_err(|e|e.to_string())).unwrap(),(0,1));
    assert!(db_active::pending_active_failures(copy.store.reader().unwrap()).unwrap().is_empty());
    let ordinary=test_model::talk(&mut copy,&inbox,"Summarize vendor meeting","- One\n- Two\n- Three");
    assert_eq!(ordinary.model(),"author");
    test_model::nothing(&inbox);
    assert_eq!(bot_learn::kept(&copy)[0].active,Some(1));
    assert!(!bot_learn::kept(&copy)[0].paused);
    assert_eq!(budget(&copy),2);
    assert_skill_backup_root(&restored,&known,&attachment);
    drop(copy);
    let mut reopened=crate::test_app(&restored);
    bot_view::load(&mut reopened);
    bot_view::enter(&mut reopened,true);
    assistant::switch_bot(&mut reopened,bot);
    assistant::load_chats(&mut reopened);
    active_ui::poll_recovery(&mut reopened,&mut rune::Tx::default());
    assert_eq!(bot_learn::kept(&reopened)[0].active,Some(1));
    assert!(!bot_learn::kept(&reopened)[0].paused);
    assert_eq!(budget(&reopened),2);
    test_model::nothing(&inbox);
    assert_eq!(skill_files::read_managed(root.path(),bot,skill).unwrap().as_deref(),Some(first.as_str()));
    assert_eq!(rt.state.store.read(|db|db.query_row("SELECT paused FROM bot_skills WHERE id=?",[skill],|r|r.get::<_,bool>(0)).map_err(|e|e.to_string())).unwrap(),true);
    assert_eq!(rt.state.store.read(|db|db.query_row("SELECT consumed FROM bot_skill_active_retests WHERE failure_digest=?",[&failure],|r|r.get::<_,i64>(0)).map_err(|e|e.to_string())).unwrap(),1);
}

// Append to native/src/pages/settings_backup_tests.rs on the exact joint tree that
// includes #417. Test-only: actual native Settings restore-point UI, actual scheduler,
// fake local HTTP provider, disposable synthetic source/copy. No production mutation.
#[test]
#[cfg(any(windows,target_os="linux"))]
fn copied_pending_routine_and_running_claim_are_held_until_fresh_enable() {
    use crate::bots::{events,history::{Came,Cost},routine::{Ask,When,Ended},routine_models::{Attempt,TokenUsage},Job,ModelRef};
    use super::super::{bot_routine,bot_view,test_model};
    use std::time::{Duration,Instant};
    use chrono::Local;
    let _env=super::super::migration_gate_tests::ENV.lock().unwrap_or_else(|e|e.into_inner());
    let (root,mut app,known,attachment)=skill_backup_fixture();
    let watched=tempfile::tempdir().unwrap();
    let other_watch=tempfile::tempdir().unwrap();
    let (base,inbox)=test_model::receiver();
    // The real custom route resolves only against the workspace's configured provider.
    for (key,value) in [("provider.kind","ollama"),("provider.name","Synthetic fork QA"),("provider.url",base.as_str()),("provider.model","synthetic-fork-model")]{
        test_model::write(&mut app,key,value);
    }
    test_model::give(&mut app,0,&base,"synthetic-fork-model");
    let now=Local::now();
    let save=|app:&mut App,words:&str|{
        let mut job=Job::asking(0,Ask{what:words.into(),..Default::default()},When::Every(60),now).unwrap();
        job.approve(now);
        bot_view::change(app,|fleet,db|fleet.save_job(db,&job)).unwrap()
    };
    let pending=save(&mut app,"Synthetic fork pending report");
    let running=save(&mut app,"Synthetic fork in flight report");
    let unrelated=save(&mut app,"Synthetic unrelated future routine");
    app.store.write(|db|{
        for (job,folder) in [(pending,watched.path()),(running,other_watch.path())]{
            events::save_trigger(db,&events::Watch{job,folder:folder.display().to_string(),filter:events::Filter{extensions:vec!["xlsx".into()],..Default::default()},hourly:None,budget:None},"")?;
        }
        Ok(())
    }).unwrap();

    // Synthetic already-delivered report and known historical audit rows, through actual
    // Fleet claim/settle APIs. The restore must retain exact old IDs/body/usage.
    let earlier=now-chrono::Duration::hours(2);
    let mut historical=bot_view::change(&mut app,|fleet,db|fleet.claim_now(db,pending,earlier)).unwrap();
    let historical_id=historical.execution_id();
    historical.cost=Cost::call(Some(10));
    historical.attempts=vec![Attempt::new(ModelRef{provider:"custom".into(),via:"custom".into(),model:"synthetic-fork-model".into(),base:Some(base.clone())},TokenUsage{input:Some(6),output:Some(4),total:Some(10)},"Answered",true)];
    bot_view::change(&mut app,|fleet,db|fleet.settle(db,historical,Ended::Answer{body:"SYNTHETIC_FORK_HISTORICAL_REPORT".into(),tasks:vec![]},earlier+chrono::Duration::seconds(1))).unwrap();

    // Actual source worker starts and waits at a fake localhost provider. Keep the
    // single worker busy across backup/restore, preventing the pending batch from
    // being consumed in the source while the snapshot is taken.
    bot_routine::run_now(&mut app,running);
    let source_call=test_model::next(&inbox);
    assert!(source_call.prompt().contains("Synthetic fork in flight report"));
    assert!(bot_routine::busy());
    let running_id=app.store.reader().unwrap().query_row(
        "SELECT id FROM bot_executions WHERE job=? AND came='running'",[running],|r|r.get::<_,i64>(0)).unwrap();
    assert_eq!(app.store.reader().unwrap().query_row(
        "SELECT tokens FROM bot_event_costs WHERE execution=?",[running_id],|r|r.get::<_,Option<i64>>(0)).unwrap(),None);
    std::fs::write(watched.path().join("fork-pending.xlsx"),b"synthetic file bytes").unwrap();
    let mut engine=events::Engine::default();
    app.store.write(|db|engine.file(db,&events::FileEvent{job:pending,name:"fork-pending.xlsx".into(),change:events::Change::Created},(now.timestamp_millis()-60_000).max(0) as u64)).unwrap();
    assert_eq!(app.store.reader().unwrap().query_row(
        "SELECT count(*) FROM bot_event_pending WHERE job=?",[pending],|r|r.get::<_,i64>(0)).unwrap(),1);

    // Use the actual Settings button paths, not a direct DB/file copy.
    let mut rt=skill_backup_window(app);
    rt.click("set-backup-now");
    assert_eq!(rt.state.set.safety.points.len(),1);
    assert!(rt.state.store.error.is_none(),"{:?}",rt.state.store.error);
    rt.click("set-point-restore-0");
    assert!(rt.state.store.error.is_none(),"{:?}",rt.state.store.error);
    let restored=one_new_root(root.path(),"Restored-");
    assert_ne!(restored,root.path());
    // The source worker finishes legitimately only after the snapshot and restore.
    // This normal source completion is not a copied-root effect.
    source_call.reply.send("SYNTHETIC_SOURCE_COMPLETED_AFTER_SNAPSHOT".into()).unwrap();
    let until=Instant::now()+Duration::from_secs(20);
    while bot_routine::busy(){
        bot_routine::poll(&mut rt.state,&mut rune::Tx::default());
        assert!(Instant::now()<until);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(rt.state.store.reader().unwrap().query_row(
        "SELECT count(*) FROM bot_event_pending WHERE job=?",[pending],|r|r.get::<_,i64>(0)).unwrap(),1,
        "original pending event must still be in original source");
    let oracle=|path:&Path| {
        let db=rusqlite::Connection::open(vestra_core::database_path(path)).unwrap();
        [
            "SELECT json_group_array(json_array(id,enabled,config,last,period)) FROM (SELECT * FROM bot_jobs ORDER BY id)",
            "SELECT json_group_array(json_array(job,watch,first,last,files)) FROM (SELECT * FROM bot_event_pending ORDER BY job)",
            "SELECT json_group_array(json_array(id,job,at,kind,name)) FROM (SELECT * FROM bot_event_log ORDER BY id)",
            "SELECT json_group_array(json_array(execution,job,calls,tokens)) FROM (SELECT * FROM bot_event_costs ORDER BY execution)",
            "SELECT json_group_array(json_array(execution,job,details)) FROM (SELECT * FROM bot_routine_attempts ORDER BY execution)",
            "SELECT json_group_array(json_array(id,job,came,words,calls,tokens,run)) FROM (SELECT * FROM bot_executions ORDER BY id)",
            "SELECT json_group_array(json_array(id,job,title,body)) FROM (SELECT * FROM bot_runs ORDER BY id)",
        ].iter().map(|sql|db.query_row(sql,[],|r|r.get::<_,String>(0)).unwrap()).collect::<Vec<_>>()
    };
    let original=oracle(root.path());
    drop(rt);

    // On an unguarded copy, Engine::restore reads the copied enabled pending row
    // even though the DB path is different; exercise the actual scheduler and
    // capture any real request. Reply and drain before asserting, so an expected
    // RED never leaves a blocked global worker behind.
    let mut copied_calls=Vec::new();
    for _ in 0..2 {
        let mut copy=crate::test_app(&restored);
        bot_view::load(&mut copy);
        copy.page=crate::Page::Assistant;
        super::super::assistant::load_chats(&mut copy);
        let until=Instant::now()+Duration::from_secs(4);
        while Instant::now()<until || bot_routine::busy(){
            bot_routine::poll(&mut copy,&mut rune::Tx::default());
            while let Ok(call)=inbox.try_recv(){
                copied_calls.push(call.prompt().to_owned());
                call.reply.send("SYNTHETIC_COPIED_REPLAY".into()).unwrap();
            }
            if Instant::now()>until+Duration::from_secs(20){panic!("unsettled copied worker");}
            std::thread::sleep(Duration::from_millis(20));
        }
        if !copied_calls.is_empty(){break;}
    }
    assert!(copied_calls.is_empty(),"copied enabled pending event reached actual localhost provider: {copied_calls:?}");
    assert_eq!(oracle(root.path()),original,"fork must not alter original root");
    let mut copy=crate::test_app(&restored);
    bot_view::load(&mut copy);
    copy.page=crate::Page::Assistant;
    super::super::assistant::load_chats(&mut copy);
    let db=copy.store.reader().unwrap();
    let enabled=|id|db.query_row("SELECT enabled FROM bot_jobs WHERE id=?",[id],|r|r.get::<_,bool>(0)).unwrap();
    assert!(!enabled(pending)&&!enabled(running)&&enabled(unrelated),
        "hold only copied pending/in-flight routines; unrelated future schedule unchanged");
    assert_eq!(db.query_row("SELECT count(*) FROM bot_event_pending WHERE job=?",[pending],|r|r.get::<_,i64>(0)).unwrap(),0);
    assert_eq!(db.query_row("SELECT count(*) FROM bot_asks WHERE job=? AND (lease<>0 OR next<>0 OR period IS NOT NULL)",[running],|r|r.get::<_,i64>(0)).unwrap(),0);
    let held=db.query_row("SELECT came,words,calls,tokens,ended FROM bot_executions WHERE id=?",[running_id],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,Option<i64>>(2)?,r.get::<_,Option<i64>>(3)?,r.get::<_,Option<i64>>(4)?))).unwrap();
    assert_eq!(held.0,"stopped");assert!(!held.1.trim().is_empty());assert_eq!((held.2,held.3),(None,None));assert!(held.4.is_some());
    assert_eq!(db.query_row("SELECT tokens FROM bot_event_costs WHERE execution=?",[running_id],|r|r.get::<_,Option<i64>>(0)).unwrap(),None,
        "copied claimed cost must not become a fabricated zero");
    assert_eq!(db.query_row("SELECT count(*) FROM bot_runs WHERE body='SYNTHETIC_FORK_HISTORICAL_REPORT'",[],|r|r.get::<_,i64>(0)).unwrap(),1);
    assert_eq!(db.query_row("SELECT tokens FROM bot_event_costs WHERE execution=?",[historical_id],|r|r.get::<_,i64>(0)).unwrap(),10);
    assert_eq!(crate::bots::routine_models::attempts(db,historical_id)[0].usage.total,Some(10));
    assert!(crate::bots::history::of(db,pending,8).iter().any(|entry|entry.came==Came::Stopped&&!entry.words.trim().is_empty()),
        "preserve visible held pending evidence rather than silently discarding it");
    assert_eq!(db.query_row("SELECT count(*) FROM bot_event_log WHERE job=? AND name='fork-pending.xlsx'",[pending],|r|r.get::<_,i64>(0)).unwrap(),1);
    assert_skill_backup_root(&restored,&known,&attachment);

    // Genuine fresh enable from the actual routine detail control, then OS
    // watcher receives one new matching file. Old copied filename never leaves.
    super::super::bot_routine_view::open(&mut copy,pending);
    let mut win=rune::Runtime::new(copy,crate::view,(1440.,900.),rune::Env::new(true,1.));
    for _ in 0..12{win.frame(1./60.);}
    win.click("routine-switch");
    for _ in 0..12{win.frame(1./60.);}
    assert!(win.state.store.reader().unwrap().query_row("SELECT enabled FROM bot_jobs WHERE id=?",[pending],|r|r.get::<_,bool>(0)).unwrap());
    bot_routine::poll(&mut win.state,&mut rune::Tx::default());
    std::thread::sleep(Duration::from_millis(300));
    std::fs::write(watched.path().join("fork-fresh.xlsx"),b"new synthetic file").unwrap();
    let until=Instant::now()+Duration::from_secs(20);
    let call=loop{
        bot_routine::poll(&mut win.state,&mut rune::Tx::default());
        if let Ok(call)=inbox.try_recv(){break call;}
        assert!(Instant::now()<until,"fresh authorized event never reached provider");
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(call.prompt().contains("fork-fresh.xlsx")&&!call.prompt().contains("fork-pending.xlsx"));
    call.reply.send("SYNTHETIC_FRESH_AUTHORIZED_REPORT".into()).unwrap();
    let until=Instant::now()+Duration::from_secs(20);
    while bot_routine::busy(){
        bot_routine::poll(&mut win.state,&mut rune::Tx::default());
        assert!(Instant::now()<until);std::thread::sleep(Duration::from_millis(20));
    }
    test_model::nothing(&inbox);
    let db=win.state.store.reader().unwrap();
    assert_eq!(db.query_row("SELECT count(*) FROM bot_runs WHERE body='SYNTHETIC_FRESH_AUTHORIZED_REPORT'",[],|r|r.get::<_,i64>(0)).unwrap(),1);
    assert_eq!(db.query_row("SELECT count(*) FROM bot_runs WHERE body='SYNTHETIC_COPIED_REPLAY'",[],|r|r.get::<_,i64>(0)).unwrap(),0);
    assert!(!db.query_row("SELECT enabled FROM bot_jobs WHERE id=?",[running],|r|r.get::<_,bool>(0)).unwrap());
    assert_eq!(oracle(root.path()),original,"target fresh enable/event cannot mutate original source");
}


#[test]
fn copied_workflow_launch_and_pending_batch_hold_until_fresh_root_enable(){
    use crate::bots::{Fleet,Origin,Procedure,ModelRef,events::{FileEvent,Change}};
    use super::super::{canvas_workflow as graph,canvas_workflow_live as live,canvas_workflow_run,canvas_workflow_triggers as triggers};
    let _env=super::super::migration_gate_tests::ENV.lock().unwrap_or_else(|e|e.into_inner());
    let(root,mut app,known,attachment)=skill_backup_fixture();
    let watched=tempfile::tempdir().unwrap();let fresh_folder=tempfile::tempdir().unwrap();
    for(k,v)in[("provider.kind","ollama"),("provider.name","Synthetic trigger"),("provider.model","fake"),("provider.url","http://127.0.0.1:11434")]{app.store.write(|db|vestra_core::write_setting(db,k,v)).unwrap();}
    let canvas=app.store.canvas;
    let bind=app.store.write(|db|{
        let mut fleet=Fleet::load(db)?;let bot=fleet.add(db,"Trigger copy QA".into(),String::new())?;
        let(skill,version)=fleet.publish_manual_skill(db,root.path(),bot,None,None,&Procedure{name:"Portable trigger QA".into(),purpose:"Synthetic current text only".into(),steps:vec!["Return one sentence".into()],..Default::default()},&Origin{manual:true,..Default::default()},None)?;
        let(_,skill_digest)=fleet.approved_skill_markdown(db,bot,skill)?.unwrap();
        Ok(live::Bind{bot,name:"Trigger copy QA".into(),project:None,off:String::new(),skill,version,skill_digest,model:ModelRef{provider:"custom".into(),via:"custom".into(),model:"fake".into(),base:Some("http://127.0.0.1:11434".into())},route_digest:live::digest("Synthetic exact route")})
    }).unwrap();
    let def=graph::Definition{nodes:vec![
        graph::Node{id:1,label:"File".into(),kind:graph::Kind::Trigger{source:graph::Trigger::File,pattern:".xlsx".into()}},
        graph::Node{id:2,label:"Bot".into(),kind:graph::Kind::BotStep{bot_id:bind.bot,skill:bind.skill_ref(),cloud_model:bind.model_ref(),sample:"not forwarded".into(),fail_sample:false}},
        graph::Node{id:3,label:"Note".into(),kind:graph::Kind::Action{output:graph::Action::Note,title:"Copy QA".into()}}],edges:vec![graph::Edge{from:1,to:2,route:graph::Route::Next},graph::Edge{from:2,to:3,route:graph::Route::Next}],hop_limit:8,timeout_ms:30000};
    let revision=app.store.write(|db|graph::save(db,canvas,0,&def)).unwrap();
    let ctx=canvas_workflow_run::context(&app).unwrap();let now=chrono::Local::now().timestamp_millis() as u64;
    let config=app.store.write(|db|triggers::arm(db,&ctx,canvas,revision,&def,&bind,triggers::Mode::File{folder:watched.path().canonicalize().unwrap().display().to_string(),extension:".xlsx".into(),hourly:4},now-10_000)).unwrap();
    std::fs::write(watched.path().join("old-offer.xlsx"),b"private synthetic source only").unwrap();
    std::fs::write(watched.path().join("old-pending.xlsx"),b"private synthetic pending only").unwrap();
    app.store.write(|db|triggers::observe(db,&ctx,&FileEvent{job:triggers::watch_id(&config).unwrap(),name:"old-offer.xlsx".into(),change:Change::Created},now-5_000)).unwrap();
    assert_eq!(app.store.write(|db|triggers::stage_due(db,&ctx,now)).unwrap(),1);
    let prior=app.store.read(|db|triggers::pending(db,&ctx,now)).unwrap().pop().unwrap();
    app.store.write(|db|triggers::observe(db,&ctx,&FileEvent{job:triggers::watch_id(&config).unwrap(),name:"old-pending.xlsx".into(),change:Change::Created},now-1_000)).unwrap();
    let oracle=|db:&rusqlite::Connection|["canvas_workflow_trigger_configs","canvas_workflow_trigger_batches","canvas_workflow_launch_intents"].iter().map(|table|db.query_row(&format!("SELECT json_group_array(record) FROM {table}"),[],|r|r.get::<_,String>(0)).unwrap()).collect::<Vec<_>>();
    let before=oracle(app.store.reader().unwrap());
    // Actual Settings backup/restore controls, not a direct SQLite copy.
    let mut rt=skill_backup_window(app);rt.click("set-backup-now");assert_eq!(rt.state.set.safety.points.len(),1);
    rt.click("set-point-restore-0");assert!(rt.state.store.error.is_none(),"{:?}",rt.state.store.error);
    assert!(rt.state.set.said.as_deref().is_some_and(|words|words.contains("Copied workflow triggers held for fresh review: 1")));
    let restored=one_new_root(root.path(),"Restored-");assert_ne!(restored,root.path());
    assert_eq!(oracle(rt.state.store.reader().unwrap()),before,"source trigger authority and batch remain exact");
    assert_skill_backup_root(&restored,&known,&attachment);
    let mut copied=crate::test_app(&restored);let copied_ctx=canvas_workflow_run::context(&copied).unwrap();
    assert!(!copied.store.read(|db|triggers::config(db,canvas)).unwrap().unwrap().enabled);
    assert_eq!(copied.store.read(|db|triggers::get(db,prior.id)).unwrap().unwrap().phase,triggers::Phase::Held);
    assert_eq!(copied.store.read(|db|db.query_row("SELECT count(*) FROM canvas_workflow_trigger_batches",[],|r|r.get::<_,i64>(0)).map_err(|e|e.to_string())).unwrap(),0);
    assert!(copied.store.read(|db|db.query_row("SELECT count(*) FROM canvas_workflow_trigger_holds",[],|r|r.get::<_,i64>(0)).map_err(|e|e.to_string())).unwrap()>=3);
    assert!(copied.store.read(|db|triggers::pending(db,&copied_ctx,now+20_000)).unwrap().is_empty());
    assert_eq!(copied.store.write(|db|triggers::stage_due(db,&copied_ctx,now+20_000)).unwrap(),0);
    assert!(copied.store.read(|db|live::active(db,&copied_ctx)).unwrap().is_none());
    assert!(copied.store.write(|db|triggers::consume(db,&copied_ctx,&prior.reference(),&def,&bind,"never replay",now+20_000)).is_none());
    let new=copied.store.write(|db|triggers::arm(db,&copied_ctx,canvas,revision,&def,&bind,triggers::Mode::File{folder:fresh_folder.path().canonicalize().unwrap().display().to_string(),extension:".xlsx".into(),hourly:4},now+20_001)).unwrap();
    assert!(new.epoch>config.epoch);assert_eq!(copied.store.write(|db|triggers::stage_due(db,&copied_ctx,now+20_002)).unwrap(),0);
    std::fs::write(fresh_folder.path().join("fresh-only.xlsx"),b"fresh synthetic data").unwrap();
    assert!(copied.store.write(|db|triggers::observe(db,&copied_ctx,&FileEvent{job:triggers::watch_id(&new).unwrap(),name:"fresh-only.xlsx".into(),change:Change::Created},now+20_003)).unwrap());
    assert_eq!(copied.store.write(|db|triggers::stage_due(db,&copied_ctx,now+22_003)).unwrap(),1);
    let fresh=copied.store.read(|db|triggers::pending(db,&copied_ctx,now+22_003)).unwrap().pop().unwrap();
    assert_eq!(fresh.files,vec!["fresh-only.xlsx"]);assert!(copied.store.read(|db|live::active(db,&copied_ctx)).unwrap().is_none());
    assert_eq!(oracle(rt.state.store.reader().unwrap()),before);assert_eq!(std::fs::read(watched.path().join("old-offer.xlsx")).unwrap(),b"private synthetic source only");
}
