//! Sprint intelligence: velocity, blocked aging, cycle time, workload and the completion
//! trend across recent sprints — the metrics card above the board, back from the Tauri app.

use rune::{El, col, el, row, text};
use rune_kit::Kit;
use vestra_core::{Sprint, Task};

use super::parts::face;
use crate::i18n::t;
use crate::{App, ui};

const DAY: f64 = 86_400.0;

fn median(mut values: Vec<f64>) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    Some(values[values.len() / 2])
}

fn pts(tasks: &[&Task]) -> f64 {
    tasks
        .iter()
        .map(|task| super::estimate::points(&task.estimate).unwrap_or(0.0))
        .sum()
}

fn depends(task: &Task) -> Vec<i64> {
    task.depends_on
        .split(',')
        .filter_map(|part| part.trim().parse::<i64>().ok())
        .collect()
}

pub struct Intel {
    pub velocity: f64,
    pub blocked_count: usize,
    pub blocked_aging: Option<f64>,
    pub cycle_time: Option<f64>,
    pub busiest: Option<(String, usize, f64)>,
    pub trend: Vec<(i64, i32)>,
}

pub fn compute(s: &App, sprint: &Sprint) -> Intel {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|span| span.as_secs())
        .unwrap_or(0) as f64;
    let all: Vec<&Task> = s
        .store
        .tasks
        .iter()
        .filter(|task| task.status != "cancelled" && task.deleted_at.is_none())
        .collect();
    let in_sprint: Vec<&Task> = all
        .iter()
        .filter(|task| task.sprint_id == Some(sprint.id))
        .copied()
        .collect();
    let open: Vec<&Task> = in_sprint
        .iter()
        .filter(|task| task.status != "done")
        .copied()
        .collect();
    let done: Vec<&Task> = in_sprint
        .iter()
        .filter(|task| task.status == "done")
        .copied()
        .collect();
    let done_ids: std::collections::HashSet<i64> = all
        .iter()
        .filter(|task| task.status == "done")
        .map(|task| task.id)
        .collect();
    let blocked: Vec<&&Task> = open
        .iter()
        .filter(|task| {
            task.status == "blocked" || depends(task).iter().any(|id| !done_ids.contains(id))
        })
        .collect();
    let blocked_days = blocked
        .iter()
        .map(|task| ((now - task.updated_at as f64) / DAY).max(0.0))
        .collect();
    let cycles = done
        .iter()
        .filter(|task| task.completed_at.is_some() && task.start_date.is_some())
        .map(|task| {
            ((task.completed_at.unwrap_or(task.updated_at) - task.start_date.unwrap_or(0)) as f64
                / DAY)
                .max(0.0)
        })
        .collect();
    let elapsed_weeks = match (sprint.starts_at, sprint.ends_at) {
        (Some(from), Some(_)) => ((now - from as f64) / DAY / 7.0).max(1.0),
        _ => 1.0,
    };
    let velocity = pts(&done) / elapsed_weeks;
    let mut workload: std::collections::HashMap<String, (usize, f64)> =
        std::collections::HashMap::new();
    for task in &open {
        let key = if task.owner.is_empty() {
            t("Unassigned").to_owned()
        } else {
            task.owner.clone()
        };
        let entry = workload.entry(key).or_insert((0, 0.0));
        entry.0 += 1;
        entry.1 += super::estimate::points(&task.estimate).unwrap_or(0.0);
    }
    let busiest = workload
        .into_iter()
        .max_by(|a, b| {
            a.1 .1
                .partial_cmp(&b.1 .1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.1 .0.cmp(&b.1 .0))
        })
        .map(|(name, (count, points))| (name, count, points));
    let mut recent: Vec<&Sprint> = s.store.sprints.iter().collect();
    recent.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    let trend: Vec<(i64, i32)> = recent
        .into_iter()
        .take(5)
        .map(|entry| {
            let items: Vec<&&Task> = all
                .iter()
                .filter(|task| task.sprint_id == Some(entry.id))
                .collect();
            let total = pts(&items.iter().copied().copied().collect::<Vec<&Task>>());
            let done_points = pts(
                &items
                    .iter()
                    .filter(|task| task.status == "done")
                    .copied()
                    .copied()
                    .collect::<Vec<&Task>>(),
            );
            let value = if total > 0.0 {
                (done_points / total * 100.0).round() as i32
            } else {
                0
            };
            (entry.id, value)
        })
        .collect();
    Intel {
        velocity,
        blocked_count: blocked.len(),
        blocked_aging: median(blocked_days),
        cycle_time: median(cycles),
        busiest,
        trend,
    }
}

pub fn card(_s: &App, k: &Kit, intel: &Intel) -> El {
    let c = &k.c;
    let metric = |label: String, value: String, small: String| {
        col()
            .grow(1.0)
            .min_w(0.0)
            .gap(2.0)
            .px(12.0)
            .py(10.0)
            .radius(10.0)
            .fill(c.layer_02)
            .child(text(label).font(face(10.5, 600.0)).color(c.text_muted))
            .child(
                text(value)
                    .font(face(19.0, 700.0))
                    .color(c.text_base)
                    .truncate(),
            )
            .child(text(small).font(face(10.5, 500.0)).color(c.text_faint))
    };
    let mut metrics = row().w_full().gap(8.0).child(metric(
        t("Velocity").to_owned(),
        format!("{:.1}", intel.velocity),
        t("points/week").to_owned(),
    ));
    metrics = metrics.child(metric(
        t("Blocked aging").to_owned(),
        intel
            .blocked_aging
            .map_or("—".to_owned(), |days| t("{0}d").replace("{0}", &format!("{days:.1}"))),
        t("{0} blocked").replace("{0}", &intel.blocked_count.to_string()),
    ));
    metrics = metrics.child(metric(
        t("Cycle time").to_owned(),
        intel
            .cycle_time
            .map_or("—".to_owned(), |days| t("{0}d").replace("{0}", &format!("{days:.1}"))),
        t("median").to_owned(),
    ));
    metrics = metrics.child(metric(
        t("Workload").to_owned(),
        intel
            .busiest
            .as_ref()
            .map_or("—".to_owned(), |(name, _, _)| name.clone()),
        match &intel.busiest {
            Some((_, count, points)) => t("{0} open · {1} pts")
                .replace("{0}", &count.to_string())
                .replace("{1}", &format!("{points:.0}")),
            None => t("No open tasks").to_owned(),
        },
    ));
    let mut bars = row().h(44.0).gap(4.0).center_y();
    for (id, value) in &intel.trend {
        bars = bars.child(
            el().w(10.0)
                .h((44.0 * (*value).max(8) as f32 / 100.0).max(6.0))
                .radius(2.0)
                .fill(ui::rgb(super::scrum::BLUE).alpha(0.75))
                .key(format!("trend-{id}")),
        );
    }
    col()
        .w_full()
        .gap(10.0)
        .px(14.0)
        .py(12.0)
        .radius(14.0)
        .fill(c.layer_01)
        .border(1.0, c.border_muted)
        .child(
            row().w_full().center_y().child(
                col().gap(2.0).child(
                    text(t("Sprint intelligence"))
                        .font(face(14.0, 700.0))
                        .color(c.text_base),
                )
                .child(
                    text(t("Velocity, blocked aging, cycle time, and workload for this sprint."))
                        .font(face(11.0, 400.0))
                        .color(c.text_muted),
                ),
            )
            .child(el().grow(1.0))
            .child(
                row().h(20.0).px(8.0).center().radius(6.0)
                    .fill(ui::rgb(super::scrum::OK).alpha(0.14))
                    .child(
                        text(t("Live"))
                            .font(face(10.0, 700.0))
                            .color(ui::rgb(super::scrum::OK)),
                    ),
            ),
        )
        .child(metrics)
        .child(bars)
        .key("sprint-intel")
}
