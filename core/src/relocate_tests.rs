use std::fs;
use std::path::PathBuf;

use super::*;

fn scratch(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("vestra-relocate-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path
}

fn workspace(name: &str) -> PathBuf {
    let root = scratch(name);
    ensure_layout(&root).unwrap();
    let connection = open_database(&database_path(&root)).unwrap();
    create_note(
        &connection,
        "Plan".into(),
        "Inbox".into(),
        String::new(),
        "body".into(),
        None,
        None,
    )
    .unwrap();
    fs::write(root.join("Files").join("brief.txt"), "brief").unwrap();
    root
}

fn notes(root: &std::path::Path) -> i64 {
    open_database(&database_path(root))
        .unwrap()
        .query_row("SELECT COUNT(*) FROM notes", [], |row| row.get(0))
        .unwrap()
}

#[test]
fn a_move_copies_the_database_and_files_and_keeps_the_old_folder() {
    let source = workspace("copy-from");
    let target = scratch("copy-to");
    let (destination, adopted) = relocate_workspace(&source, &target).unwrap();
    assert_eq!(destination, target);
    assert!(!adopted);
    assert_eq!(notes(&destination), 1);
    assert_eq!(
        fs::read_to_string(destination.join("Files").join("brief.txt")).unwrap(),
        "brief"
    );
    assert_eq!(notes(&source), 1);
    assert!(source.join("Files").join("brief.txt").is_file());
}

#[test]
fn a_folder_with_other_files_gets_a_vestra_subfolder() {
    let source = workspace("sub-from");
    let target = scratch("sub-to");
    fs::write(target.join("holiday.jpg"), "x").unwrap();
    let (destination, adopted) = relocate_workspace(&source, &target).unwrap();
    assert_eq!(destination, target.join("Vestra"));
    assert!(!adopted);
    assert!(target.join("holiday.jpg").is_file());
}

#[test]
fn a_folder_that_already_holds_a_workspace_is_used_as_it_is() {
    let source = workspace("adopt-from");
    let target = workspace("adopt-to");
    create_note(
        &open_database(&database_path(&target)).unwrap(),
        "Second".into(),
        "Inbox".into(),
        String::new(),
        String::new(),
        None,
        None,
    )
    .unwrap();
    let (destination, adopted) = relocate_workspace(&source, &target).unwrap();
    assert!(adopted);
    assert_eq!(notes(&destination), 2);
}

#[test]
fn the_current_folder_and_folders_inside_it_are_refused() {
    let source = workspace("inside");
    assert!(relocate_workspace(&source, &source).is_err());
    assert!(relocate_workspace(&source, &source.join("Files").join("deeper")).is_err());
    assert!(!source.join("Files").join("deeper").exists());
    assert!(relocate_workspace(&source, std::path::Path::new("relative")).is_err());
}
