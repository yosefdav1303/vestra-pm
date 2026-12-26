use super::status_choices;

#[test]
fn status_menus_show_only_the_current_status_and_valid_moves() {
    assert_eq!(
        status_choices("backlog"),
        ["backlog", "todo", "in_progress", "done"]
    );
    assert_eq!(
        status_choices("todo"),
        ["backlog", "todo", "in_progress", "done"]
    );
    assert_eq!(
        status_choices("in_progress"),
        ["todo", "in_progress", "review", "done"]
    );
    assert_eq!(
        status_choices("review"),
        ["todo", "in_progress", "review", "done"]
    );
    assert_eq!(
        status_choices("done"),
        ["backlog", "todo", "in_progress", "review", "done"]
    );
    assert_eq!(status_choices("cancelled"), ["todo", "cancelled"]);
}

#[test]
fn task_titles_keep_space_before_status_with_all_properties_visible() {
    for width in [960., 1155., 1440.] {
        let root = tempfile::tempdir().unwrap();
        let mut app = crate::test_app(root.path());
        let task = app.store.write(|db| vestra_core::create_task(
            db, "Verify the project schedule with the production team".into(),
            String::new(), "medium".into(), None, None,
        )).unwrap();
        app.page = crate::Page::Tasks;
        app.tasks.hidden.clear();
        let mut rt = rune::Runtime::new(app, crate::view, (width, 850.), rune::Env::new(true, 1.0));
        for _ in 0..4 {
            rt.frame(1.0 / 60.0);
        }
        let elements = rt.elements();
        let rect = |key: String| elements.iter()
            .find(|el| el.key.as_ref() == Some(&key)).unwrap().rect;
        let title = rect(format!("task-title-{}", task.id));
        let status = rect(format!("task-status-trigger-{}", task.id));
        assert!(title[2] >= 240., "{width}: {title:?}");
        assert!(title[0] + title[2] <= status[0], "{title:?} {status:?}");
    }
}
