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
