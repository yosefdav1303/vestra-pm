use std::collections::HashSet;

use super::*;

fn task(id: i64, status: &str) -> Task {
    Task {
        id,
        status: status.into(),
        ..Task::default()
    }
}

#[test]
fn only_ticked_tasks_that_may_move_are_eligible() {
    let tasks = [task(1, "todo"), task(2, "done"), task(3, "todo")];
    let picked: HashSet<i64> = [1, 2].into();
    let moving: Vec<i64> = eligible(&tasks, &picked, "in_progress")
        .iter()
        .map(|task| task.id)
        .collect();
    let expected: Vec<i64> = [1, 2]
        .into_iter()
        .filter(|id| {
            vestra_core::transition_allowed(&tasks[(*id - 1) as usize].status, "in_progress")
        })
        .collect();
    assert_eq!(moving, expected);
    assert!(moving.contains(&1));
}

#[test]
fn undo_skips_a_task_changed_since() {
    let snapshot = Snapshot {
        id: 1,
        status: "todo".into(),
        completed_at: None,
        target: "done",
        target_completed_at: Some(7),
    };
    let mut after = task(1, "done");
    after.completed_at = Some(7);
    assert!(untouched(&after, &snapshot));
    after.completed_at = Some(9);
    assert!(!untouched(&after, &snapshot));
    assert!(!untouched(&task(1, "blocked"), &snapshot));
}
