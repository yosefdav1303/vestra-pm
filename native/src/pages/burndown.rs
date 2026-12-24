//! The points left in a sprint, day by day, against an even plan.

use chrono::NaiveDate;
use rune::shape::{LineCap, Path, Shape};
use rune::{El, canvas, col, el, row, spacer, text};
use rune_kit::Kit;
use vestra_core::{Sprint, Task};

use super::parts::face;
use super::{date_picker::short_day, estimate};
use crate::i18n::t;
use crate::ui::{self, day_of};

pub struct Burndown {
    first: NaiveDate,
    last: NaiveDate,
    /// What was left at the end of each day so far; the first entry is the start.
    left: Vec<f64>,
    total: f64,
    pub in_points: bool,
}

/// `None` without a dated sprint that has begun and holds at least one task.
pub fn burndown(sprint: &Sprint, tasks: &[Task], today: NaiveDate) -> Option<Burndown> {
    let (first, last) = (day_of(sprint.starts_at?)?, day_of(sprint.ends_at?)?);
    if last <= first || today < first {
        return None;
    }
    let inside: Vec<&Task> = tasks
        .iter()
        .filter(|task| task.sprint_id == Some(sprint.id) && task.status != "cancelled")
        .collect();
    let points = |task: &Task| estimate::points(&task.estimate).unwrap_or(0.0);
    let in_points = inside.iter().any(|task| points(task) > 0.0);
    let weight = |task: &Task| if in_points { points(task) } else { 1.0 };
    let total: f64 = inside.iter().map(|task| weight(task)).sum();
    if total <= 0.0 {
        return None;
    }
    let days = (today.min(last) - first).num_days();
    let left = (0..=days)
        .map(|step| {
            let day = first + chrono::Duration::days(step);
            let done: f64 = inside
                .iter()
                .filter(|task| {
                    task.status == "done"
                        && task.completed_at.and_then(day_of).is_none_or(|at| at <= day)
                })
                .map(|task| weight(task))
                .sum();
            total - done
        })
        .collect();
    Some(Burndown {
        first,
        last,
        left,
        total,
        in_points,
    })
}

impl Burndown {
    fn span(&self) -> f64 {
        (self.last - self.first).num_days() as f64
    }

    pub fn now(&self) -> f64 {
        self.left.last().copied().unwrap_or(self.total)
    }

    /// How far today sits above the even plan; negative when ahead of it.
    pub fn behind(&self) -> i64 {
        let passed = (self.left.len() - 1) as f64 / self.span();
        (self.now() - self.total * (1.0 - passed)).round() as i64
    }

    /// The chart, as wide as its card.
    pub fn view(&self, height: f32, k: &Kit) -> El {
        const WIDE: f32 = 1000.0;
        let top = nice(self.total);
        let x = |step: f64| (step / self.span()) as f32 * WIDE;
        let y = |left: f64| (1.0 - (left / top) as f32) * height;
        let tone = ui::rgb("#ff9f5a");
        let mut plot = Shape::new();
        for share in [0.0, 0.5, 1.0] {
            let at = (share * height).clamp(0.5, height - 0.5);
            plot = plot.line([0.0, at], [WIDE, at], 1.0, LineCap::Butt, k.c.border_muted);
        }
        // The even plan, dashed.
        let dashes = 28;
        for dash in 0..dashes {
            let (from, to) = (
                f64::from(dash) / f64::from(dashes),
                (f64::from(dash) + 0.55) / f64::from(dashes),
            );
            plot = plot.line(
                [x(from * self.span()), y(self.total * (1.0 - from))],
                [x(to * self.span()), y(self.total * (1.0 - to))],
                1.5,
                LineCap::Round,
                k.c.text_faint.alpha(0.7),
            );
        }
        let line: Vec<[f32; 2]> = self
            .left
            .iter()
            .enumerate()
            .map(|(step, left)| [x(step as f64), y(*left).clamp(1.0, height - 1.0)])
            .collect();
        let end = line.last().copied().unwrap_or([0.0, 0.0]);
        if line.len() > 1 {
            let mut under = line.clone();
            under.push([end[0], height]);
            under.push([0.0, height]);
            plot = plot
                .fill_path(&Path::new().polygon(under), tone.alpha(0.08))
                .stroke(line, 2.5, tone);
        }
        let share = end[0] / WIDE;
        let tag = row()
            .h(22.0)
            .px(8.0)
            .center()
            .radius(6.0)
            .fill(tone)
            .child(
                text(format!("{} {}", number(self.now()), t("left")))
                    .font(face(12.0, 500.0))
                    .color(ui::rgb("#171717")),
            );
        let at = |share: f32, item: El| {
            row()
                .absolute(0.0, 0.0)
                .w_full()
                .child(el().grow(share.max(0.0001)))
                .child(item)
                .child(el().grow((1.0 - share).max(0.0001)))
        };
        let scale = |words: String| text(words).font(face(12.0, 400.0)).color(k.c.text_faint);
        let mut marks = row().w_full().pt(6.0).child(scale(short_day(self.first)));
        marks = marks.child(spacer()).child(scale(short_day(self.last)));
        row()
            .w_full()
            .gap(8.0)
            .child(
                col()
                    .w(24.0)
                    .h(height)
                    .child(scale(number(top)).mt(-8.0))
                    .child(spacer())
                    .child(scale(number(top / 2.0)))
                    .child(spacer())
                    .child(scale("0".into()).mb(-8.0)),
            )
            .child(
                col()
                    .grow(1.0)
                    .w(0.0)
                    .child(
                        col()
                            .w_full()
                            .h(height)
                            .child(canvas(plot.view_box(WIDE, height)).w_full().h(height))
                            .child(
                                at(
                                    share,
                                    el().size(0.0, 0.0).child(
                                        el().absolute(-5.0, end[1] - 5.0)
                                            .size(10.0, 10.0)
                                            .radius(5.0)
                                            .fill(tone)
                                            .border(2.0, k.c.layer_01),
                                    ),
                                ),
                            )
                            .child(at(
                                share.clamp(0.0, 0.8),
                                tag.mt((end[1] - 34.0).clamp(0.0, height - 24.0)),
                            )),
                    )
                    .child(marks),
            )
    }
}

fn number(value: f64) -> String {
    if (value - value.round()).abs() < 0.05 {
        format!("{value:.0}")
    } else {
        format!("{value:.1}")
    }
}

/// The scale's top: the next even step above the total.
fn nice(total: f64) -> f64 {
    let step = [2.0, 4.0, 10.0, 20.0, 30.0, 40.0, 50.0, 60.0, 80.0, 100.0]
        .into_iter()
        .find(|step| *step >= total);
    step.unwrap_or_else(|| (total / 100.0).ceil() * 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(day: u32) -> i64 {
        ui::noon(NaiveDate::from_ymd_opt(2026, 12, day).unwrap()).unwrap()
    }

    #[test]
    fn it_counts_down_finished_points_and_compares_with_the_even_plan() {
        let sprint = Sprint {
            id: 1,
            starts_at: Some(at(1)),
            ends_at: Some(at(11)),
            status: "active".into(),
            project_id: None,
            name: "Sprint".into(),
            goal: String::new(),
            updated_at: 0,
        };
        let task = |points: &str, done: Option<u32>| Task {
            sprint_id: Some(1),
            estimate: points.into(),
            status: if done.is_some() { "done" } else { "todo" }.into(),
            completed_at: done.map(at),
            ..Default::default()
        };
        let tasks = [task("5", Some(3)), task("3", None), task("2", Some(6))];
        let day = |day: u32| NaiveDate::from_ymd_opt(2026, 12, day).unwrap();
        let chart = burndown(&sprint, &tasks, day(6)).unwrap();
        assert_eq!(chart.left, [10.0, 10.0, 5.0, 5.0, 5.0, 3.0]);
        assert!(chart.in_points);
        assert_eq!(chart.behind(), -2);
        assert!(burndown(&sprint, &[], day(6)).is_none());
        assert!(burndown(&sprint, &tasks, NaiveDate::from_ymd_opt(2026, 11, 1).unwrap()).is_none());
        // Without estimates every task counts as one.
        let plain = [task("", Some(2)), task("", None)];
        assert_eq!(burndown(&sprint, &plain, day(2)).unwrap().now(), 1.0);
    }
}
