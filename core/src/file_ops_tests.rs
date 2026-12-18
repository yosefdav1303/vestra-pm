use std::fs;
use std::path::PathBuf;

use super::*;

fn workspace(name: &str) -> (PathBuf, rusqlite::Connection) {
    let root = std::env::temp_dir().join(format!("vestra-fileops-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    ensure_layout(&root).unwrap();
    let connection = open_database(&database_path(&root)).unwrap();
    (root, connection)
}

#[test]
fn folder_is_limited_to_workspace_roots() {
    assert_eq!(workspace_file_folder("Files/Invoices"), "Files/Invoices");
    assert_eq!(workspace_file_folder("../etc"), "Files");
    assert_eq!(workspace_file_folder("Secret/x"), "Files");
}

#[test]
fn added_files_keep_both_copies_when_names_clash() {
    let (root, connection) = workspace("add");
    let outside = root.with_extension("src");
    fs::create_dir_all(&outside).unwrap();
    let source = outside.join("brief.txt");
    fs::write(&source, "one").unwrap();
    let first = add_file_paths(&root, &connection, &[source.clone()], "Files", None).unwrap();
    let second = add_file_paths(&root, &connection, &[source], "Files", None).unwrap();
    assert_eq!(first[0].relative_path, "Files/brief.txt");
    assert_eq!(second[0].relative_path, "Files/brief (2).txt");
    fs::remove_dir_all(outside).unwrap();
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn folder_copy_keeps_subfolders() {
    let (root, connection) = workspace("folder");
    let outside = root.with_extension("src");
    fs::create_dir_all(outside.join("Pack/inner/empty")).unwrap();
    fs::write(outside.join("Pack/a.txt"), "a").unwrap();
    fs::write(outside.join("Pack/inner/b.txt"), "b").unwrap();
    let added = add_file_folder(&root, &connection, &outside.join("Pack"), "Files", None).unwrap();
    let mut paths: Vec<_> = added
        .iter()
        .map(|file| file.relative_path.as_str())
        .collect();
    paths.sort_unstable();
    assert_eq!(paths, ["Files/Pack/a.txt", "Files/Pack/inner/b.txt"]);
    assert!(root.join("Files/Pack/inner/empty").is_dir());
    assert!(list_file_folders(&root).contains(&"Files/Pack/inner".to_owned()));
    fs::remove_dir_all(outside).unwrap();
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn rename_refuses_a_taken_name_and_delete_removes_the_file() {
    let (root, connection) = workspace("move");
    let outside = root.with_extension("src");
    fs::create_dir_all(&outside).unwrap();
    for name in ["a.txt", "b.txt"] {
        fs::write(outside.join(name), name).unwrap();
    }
    let added = add_file_paths(
        &root,
        &connection,
        &[outside.join("a.txt"), outside.join("b.txt")],
        "Files",
        None,
    )
    .unwrap();
    assert!(move_file_asset(&root, &connection, added[0].id, "b.txt", "Files").is_err());
    let moved = move_file_asset(&root, &connection, added[0].id, "c.txt", "Files/Sub").unwrap();
    assert_eq!(moved.relative_path, "Files/Sub/c.txt");
    assert!(root.join("Files/Sub/c.txt").is_file());
    delete_file_asset(&root, &connection, moved.id).unwrap();
    assert!(!root.join("Files/Sub/c.txt").exists());
    assert_eq!(list_file_assets(&root, &connection).unwrap().len(), 1);
    fs::remove_dir_all(outside).unwrap();
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn tray_upgrade_retry_detach_and_delete_keep_managed_files() {
    let (root, db) = workspace("tray-upgrade");
    db.execute_batch(
        "DROP TABLE task_files; DROP TABLE file_imports;
        UPDATE schema_migrations SET version=18;
        INSERT INTO tasks(id,title,created_at,updated_at) VALUES (21,'Test',1,1);",
    )
    .unwrap();
    drop(db);
    let mut db = open_database(&database_path(&root)).unwrap();
    let dst = Destination::Task {
        id: 21,
        project: None,
        title: "Test".into(),
    };
    let src = root.join("original.txt");
    fs::write(&src, "one").unwrap();
    for _ in 0..2 {
        assert_eq!(
            import_files(&root, &mut db, &[src.clone(), src.clone()], &dst).unwrap(),
            1
        );
    }
    drop(db);
    let mut db = open_database(&database_path(&root)).unwrap();
    let files = list_file_assets(&root, &db).unwrap();
    assert_eq!(files.len(), 1);
    let file = &files[0];
    assert_eq!(task_file_links(&db).unwrap(), vec![(21, file.id)]);
    detach_file(&db, 21, file.id).unwrap();
    assert!(task_file_links(&db).unwrap().is_empty());
    import_files(&root, &mut db, &[root.join(&file.relative_path)], &dst).unwrap();
    db.execute("DELETE FROM tasks WHERE id=21", []).unwrap();
    assert!(task_file_links(&db).unwrap().is_empty());
    assert_eq!(fs::read(&src).unwrap(), b"one");
    assert_eq!(fs::read(root.join(&file.relative_path)).unwrap(), b"one");
    assert_eq!(list_file_assets(&root, &db).unwrap().len(), 1);
    drop(db);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn tray_copies_managed_files_between_projects_once() {
    let (root, mut db) = workspace("tray-project");
    db.execute_batch(
        "INSERT INTO projects(id,name,created_at,updated_at) VALUES
        (1,'First',1,1),(2,'Second',1,1);",
    )
    .unwrap();
    let src = root.join("invoice.txt");
    fs::write(&src, "one").unwrap();
    import_files(&root, &mut db, &[src], &Destination::Files(Some(1))).unwrap();
    for _ in 0..2 {
        import_files(
            &root,
            &mut db,
            &[root.join("Files/invoice.txt")],
            &Destination::Files(Some(2)),
        )
        .unwrap();
    }
    let files = list_file_assets(&root, &db).unwrap();
    assert_eq!(files.len(), 2);
    for id in [1, 2] {
        let asset = files.iter().find(|f| f.project_id == Some(id)).unwrap();
        assert_eq!(fs::read(root.join(&asset.relative_path)).unwrap(), b"one");
    }
    drop(db);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn tray_reserves_missing_paths_across_case_changes() {
    let (root, mut db) = workspace("tray-case");
    let dst = Destination::Files(None);
    let src = root.join("Résumé.txt");
    fs::write(&src, "old").unwrap();
    import_files(&root, &mut db, &[src], &dst).unwrap();
    let missing = root.join("Files/Résumé.txt");
    fs::remove_file(&missing).unwrap();
    let other = root.join("RÉSUMÉ.txt");
    fs::write(&other, "new").unwrap();
    import_files(&root, &mut db, &[other], &dst).unwrap();
    assert!(!missing.exists());
    assert_eq!(fs::read(root.join("Files/RÉSUMÉ (2).txt")).unwrap(), b"new");
    drop(db);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn failed_comment_rolls_back_its_images_and_links() {
    let (root, mut db) = workspace("clipboard-rollback");
    db.execute(
        "INSERT INTO tasks(id,title,created_at,updated_at) VALUES (21,'Test',1,1)",
        [],
    )
    .unwrap();
    let images: &[&[u8]] = &[b"first", b"second"];
    let mut paths = Vec::new();
    let result = commit_task_images(
        db.transaction().unwrap(),
        Some(&root),
        21,
        images,
        |db, files| {
            paths.extend(files.iter().map(|file| root.join(&file.relative_path)));
            assert_eq!(task_file_links(db).unwrap().len(), 2);
            add_task_comment_with_images(db, 21, &"x".repeat(4001), files).map(|_| ())
        },
    );
    assert!(result.is_err());
    assert_eq!(paths.len(), 2);
    assert!(paths.iter().all(|p| !p.exists()));
    assert!(task_file_links(&db).unwrap().is_empty());
    assert!(list_file_assets(&root, &db).unwrap().is_empty());

    let text = "é".repeat(4000);
    commit_task_images(
        db.transaction().unwrap(),
        Some(&root),
        21,
        images,
        |db, files| {
            let comment = add_task_comment_with_images(db, 21, &text, files)?;
            assert_eq!(comment.body.lines().next(), Some(text.as_str()));
            assert_eq!(comment.body.matches("](vestra-file:").count(), 2);
            Ok(())
        },
    )
    .unwrap();
}

#[test]
fn tray_rollback_only_removes_copies_from_this_batch() {
    let (root, mut db) = workspace("tray-rollback");
    let dst = Destination::Files(None);
    let src = root.join("a.txt");
    let kept = root.join("Files/a.txt");
    fs::write(&src, "new").unwrap();
    fs::write(&kept, "old").unwrap();
    assert!(import_files(&root, &mut db, &[src.clone(), root.join("missing")], &dst).is_err());
    assert!(list_file_assets(&root, &db).unwrap().is_empty());
    assert!(!root.join("Files/a (2).txt").exists());
    assert_eq!(fs::read(&kept).unwrap(), b"old");
    fs::create_dir_all(root.join("other")).unwrap();
    let second = root.join("other/a.txt");
    fs::write(&second, "newer").unwrap();
    db.execute_batch(
        "CREATE TRIGGER fail_second BEFORE INSERT ON file_assets
         WHEN NEW.name='a (3).txt' BEGIN SELECT RAISE(ABORT, 'stop'); END;",
    )
    .unwrap();
    assert!(import_files(&root, &mut db, &[src.clone(), second.clone()], &dst).is_err());
    assert!(list_file_assets(&root, &db).unwrap().is_empty());
    assert!(!root.join("Files/a (2).txt").exists());
    assert!(!root.join("Files/a (3).txt").exists());
    assert_eq!(fs::read(&kept).unwrap(), b"old");
    db.execute_batch("DROP TRIGGER fail_second").unwrap();
    assert_eq!(
        import_files(&root, &mut db, &[src, second], &dst).unwrap(),
        2
    );
    assert_eq!(fs::read(root.join("Files/a (3).txt")).unwrap(), b"newer");
    drop(db);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn linked_files_keep_the_original_and_delete_only_detaches() {
    let (root, connection) = workspace("linked");
    let outside = root.with_extension("src");
    fs::create_dir_all(&outside).unwrap();
    let source = outside.join("specimen.pdf");
    fs::write(&source, "original").unwrap();

    let linked = link_file_paths(&root, &connection, &[source.clone()], "Files", None).unwrap();
    assert_eq!(linked.len(), 1);
    let file = &linked[0];
    assert!(file.is_linked());
    assert_eq!(file.disk_path(&root).unwrap(), fs::canonicalize(&source).unwrap());
    assert!(!root.join(&file.relative_path).exists());
    assert_eq!(fs::read(&source).unwrap(), b"original");

    let again = link_file_paths(&root, &connection, &[source.clone()], "Files", None).unwrap();
    assert_eq!(again[0].id, file.id);
    assert_eq!(list_file_assets(&root, &connection).unwrap().len(), 1);
    assert!(move_file_asset(&root, &connection, file.id, "other.pdf", "Files").is_err());
    delete_file_asset(&root, &connection, file.id).unwrap();
    assert!(source.is_file());
    assert_eq!(fs::read(&source).unwrap(), b"original");
    assert!(list_file_assets(&root, &connection).unwrap().is_empty());
    fs::remove_dir_all(outside).unwrap();
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn the_same_linked_file_can_belong_to_separate_projects() {
    let (root, connection) = workspace("linked-projects");
    connection
        .execute_batch(
            "INSERT INTO projects(id,name,created_at,updated_at) VALUES
             (1,'First',1,1),(2,'Second',1,1);",
        )
        .unwrap();
    let outside = root.with_extension("src");
    fs::create_dir_all(&outside).unwrap();
    let source = outside.join("shared.docx");
    fs::write(&source, "shared").unwrap();

    let first = link_file_paths(&root, &connection, &[source.clone()], "Files", Some(1)).unwrap();
    let second = link_file_paths(&root, &connection, &[source], "Files", Some(2)).unwrap();
    assert_ne!(first[0].id, second[0].id);
    assert_eq!(first[0].external_path, second[0].external_path);
    assert_eq!(first[0].project_id, Some(1));
    assert_eq!(second[0].project_id, Some(2));
    fs::remove_dir_all(outside).unwrap();
    fs::remove_dir_all(root).unwrap();
}
