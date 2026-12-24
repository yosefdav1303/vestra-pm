//! Task editor and discussion.

use chrono::{Local, TimeZone};
use rune::{El, Icon, Key, KeyEvent, TextEdit, Tx, col, el, icon, row, spacer, text};
use rune_kit::{DateValue, Kit, SelectOption, TextArea, TextInput};
use vestra_core::{Task, TaskComment};

use super::date_picker::{self, Style, naive_date};
use super::parts::{Look, btn, tool};
use super::project_options;
use crate::i18n::t;
use crate::ui::{self, Finish};
use crate::{App, select};

const STATUSES: [&str; 5] = ["backlog", "todo", "in_progress", "review", "done"];
const REPEATS: [(&str, &str); 5] = [
    ("", "Does not repeat"),
    ("daily", "Daily"),
    ("weekdays", "Weekdays"),
    ("weekly", "Weekly"),
    ("monthly", "Monthly"),
];

/// The typed fields of the open task, and what was read for it.
#[derive(Default)]
pub struct Edits {
    original: Task,
    pub start: rune_kit::DateFieldState,
    pub due: rune_kit::DateFieldState,
    pub owner: TextEdit,
    pub estimate: TextEdit,
    pub duration: TextEdit,
    pub due_time: TextEdit,
    pub status: String,
    pub recurrence: String,
    pub requirement: TextEdit,
    pub custom: TextEdit,
    pub subtask: TextEdit,
    pub comment: TextEdit,
    pub comments: Vec<TaskComment>,
    description_images: Vec<DraftImage>,
    comment_images: Vec<DraftImage>,
    /// The attached picture being looked at large.
    pub(super) zoom: Option<super::notes_images::Zoom>,
}

struct DraftImage {
    source: rune::ClipboardImage,
    preview: rune::Image,
}

fn paste_image(images: &mut Vec<DraftImage>, content: &rune::ClipboardContent) -> bool {
    let Some(image) = content.image() else {
        return false;
    };
    images.push(DraftImage {
        source: image.clone(),
        preview: super::notes_images::cache().load_scaled(image.png(), 240., 1.),
    });
    true
}

fn drafts(images: &[DraftImage], comment: bool, k: &Kit) -> Option<El> {
    if images.is_empty() {
        return None;
    }
    let mut strip = row().w_full().h(68.).gap(6.).scroll_x();
    for (i, image) in images.iter().enumerate() {
        strip = strip.child(
            row()
                .gap(2.)
                .center_y()
                .child(
                    el().size(100., 66.)
                        .pixels_fit(image.preview.pixels(), rune::SurfaceFit::Fit),
                )
                .child(
                    super::parts::btn(
                        Some(&ui::TRASH),
                        t("Detach"),
                        super::parts::Look::Ghost,
                        false,
                        k,
                    )
                    .on_press(move |s: &mut App| {
                        let list = if comment {
                            &mut s.edits.comment_images
                        } else {
                            &mut s.edits.description_images
                        };
                        if i < list.len() {
                            list.remove(i);
                        }
                    }),
                ),
        );
    }
    Some(strip)
}

/// Widest and tallest an attached picture is drawn in the task.
const PICTURE: (f32, f32) = (568.0, 460.0);

/// An attached picture across the column it sits in, in its own shape; a press shows it whole.
fn picture(s: &App, id: i64, wide: f32) -> Option<El> {
    let task = s.detail.as_ref()?.id;
    if !s.store.attachments.contains(&(task, id)) {
        return None;
    }
    let asset = s
        .store
        .files
        .iter()
        .find(|f| f.id == id && super::notes_images::is_picture(&f.name))?;
    let path = asset.disk_path(s.store.root.as_ref()?).ok()?;
    let shape = super::notes_images::shape(&path);
    let tall = (wide * shape).min(PICTURE.1);
    // Scaling limits the longest side, so a tall picture needs more to keep its width sharp.
    let preview = super::notes_images::cache().file_scaled(path, wide * shape.clamp(1.0, 2.0), 2.0);
    Some(
        el().w_full()
            .h(tall)
            .clip_rounded(10.0)
            .pixels_fit(preview.pixels(), rune::SurfaceFit::Fit)
            .key(format!("detail-picture-{id}"))
            .role("button")
            .label(asset.name.clone())
            .focusable(true)
            .press_on_return()
            .on_press(move |s: &mut App| {
                s.edits.zoom = Some(super::notes_images::Zoom::open(s, id));
            }),
    )
}

/// The picture of the task shown large, with a way to open its file.
fn zoomed(s: &App, open: &super::notes_images::Zoom, room: f32, k: &Kit, layer: &mut Vec<El>) {
    let Some(file) = s.store.files.iter().find(|file| file.id == open.id) else {
        return;
    };
    let relative = file.relative_path.clone();
    let tall = open
        .full()
        .and_then(rune::Image::intrinsic_size)
        .map_or(320.0, |[w, h]| 860.0 * h / w.max(1.0))
        .min((room - 220.0).max(160.0));
    let body = open.full().map_or_else(
        || ui::muted(file.name.clone(), k),
        |image| {
            el().key("task-picture-full")
                .w_full()
                .pixels_fit(image.pixels(), rune::SurfaceFit::Fit)
                .h(tall)
        },
    );
    rune_kit::Dialog::new("task-picture", file.name.clone())
        .open(true)
        .width(900.0)
        .fit()
        .on_close(|s: &mut App| s.edits.zoom = None)
        .child(body)
        .footer(
            btn(
                Some(&ui::ARROW_UP_RIGHT),
                t("Open file"),
                Look::Outline,
                true,
                k,
            )
            .key("task-picture-open")
            .on_press(move |s: &mut App| super::files::open_file(s, &relative, false)),
        )
        .build(k, layer);
}

fn description_pictures(s: &App, task: i64) -> Vec<El> {
    let in_comments: std::collections::HashSet<_> = s
        .edits
        .comments
        .iter()
        .flat_map(|c| c.body.lines())
        .filter_map(super::notes_images::reference)
        .map(|(_, id)| id)
        .collect();
    s.store
        .attachments
        .iter()
        .filter(|(owner, id)| *owner == task && !in_comments.contains(id))
        .filter_map(|&(_, id)| picture(s, id, PICTURE.0))
        .collect()
}

fn comment_body(s: &App, body: &str, k: &Kit) -> El {
    let plain = |words: &str| {
        text(words.to_owned())
            .font(k.ty.ui)
            .color(k.c.text_base)
            .w_full()
            .wrap()
    };
    if !body.contains("](vestra-file:") {
        return plain(body);
    }
    let mut content = col().w_full().gap(4.);
    for line in body.split('\n') {
        content = content.child(match super::notes_images::reference(line) {
            Some((name, id)) => picture(s, id, 296.0)
                .unwrap_or_else(|| plain(&format!("{} · {name}", t("File missing")))),
            None => plain(line),
        });
    }
    content
}

/// Clearing the date clears the timestamp. A new date keeps the local time.
pub fn picked_date(value: Option<DateValue>, before: Option<i64>) -> Option<i64> {
    let day = value.and_then(naive_date)?;
    super::planning::on_date(day, before)
}

/// `client: Acme` lines for a custom fields object.
pub fn custom_lines(json: &str) -> String {
    let Ok(serde_json::Value::Object(map)) = serde_json::from_str(json) else {
        return String::new();
    };
    map.iter()
        .map(|(key, value)| match value {
            serde_json::Value::String(words) => format!("{key}: {words}"),
            other => format!("{key}: {other}"),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The custom fields object for `client: Acme` lines; lines without a key are dropped.
pub fn custom_json(lines: &str) -> String {
    let map: serde_json::Map<String, serde_json::Value> = lines
        .lines()
        .filter_map(|line| line.split_once(':'))
        .map(|(key, value)| (key.trim().to_owned(), value.trim().into()))
        .filter(|(key, _)| !key.is_empty())
        .collect();
    serde_json::Value::Object(map).to_string()
}

/// A start after the due date moves the due date to it.
pub fn ordered(start: Option<i64>, due: Option<i64>) -> (Option<i64>, Option<i64>) {
    match (start, due) {
        (Some(from), Some(to)) if from > to => (start, start),
        _ => (start, due),
    }
}

pub fn edits(s: &App, task: &Task) -> Edits {
    Edits {
        original: task.clone(),
        start: date_picker::from_timestamp(task.start_date),
        due: date_picker::from_timestamp(task.due_date),
        owner: TextEdit::new(task.owner.clone()),
        estimate: TextEdit::new(
            super::estimate::points(&task.estimate)
                .map(|v| v.to_string())
                .unwrap_or_default(),
        ),
        duration: TextEdit::new(
            super::estimate::duration(task)
                .map(|v| v.to_string())
                .unwrap_or_default(),
        ),
        due_time: TextEdit::new(
            task.due_date
                .map(super::calendar::clock)
                .unwrap_or_else(|| "12:00".into()),
        ),
        status: task.status.clone(),
        recurrence: task.recurrence.clone(),
        requirement: TextEdit::new(task.requirement.clone()),
        custom: TextEdit::new(custom_lines(&task.custom_fields)),
        comments: s.store.comments(task.id),
        ..Edits::default()
    }
}

/// Writes the dialog's fields. An empty title keeps the task's own.
pub(super) fn save(s: &mut App) -> bool {
    let Some(detail) = &s.detail else {
        return true;
    };
    let id = detail.id;
    let task = &s.edits.original;
    let title = match s.detail_title.text.trim() {
        "" => task.title.clone(),
        typed => typed.to_owned(),
    };
    let duration = super::estimate::minutes(&s.edits.duration.text);
    let points = s.edits.estimate.text.trim();
    if (!s.edits.duration.text.trim().is_empty() && duration.is_none())
        || (!points.is_empty() && super::estimate::points(points).is_none())
    {
        s.store.error = Some(t("Enter numeric points and a duration in minutes or hours.").into());
        return false;
    }
    let status = (s.edits.status != task.status).then(|| s.edits.status.clone());
    let recurrence = (s.edits.recurrence != task.recurrence).then(|| s.edits.recurrence.clone());
    let start = picked_date(s.edits.start.value(), task.start_date);
    let mut due = picked_date(s.edits.due.value(), task.due_date);
    if let Some(day) = s.edits.due.value().and_then(naive_date) {
        if due.map(super::calendar::clock).as_deref() != Some(s.edits.due_time.text.trim()) {
            due = super::planning::at(day, &s.edits.due_time.text);
        }
        if due.is_none() {
            s.store.error = Some(t("Enter a valid date and time (HH:MM).").into());
            return false;
        }
    }
    if s.edits.start.value().is_some() && start.is_none() {
        s.store.error = Some(t("Invalid local time").into());
        return false;
    }
    let (start, due) = if start == task.start_date && due != task.due_date {
        (start, due)
    } else {
        ordered(start, due)
    };
    let custom = custom_json(&s.edits.custom.text);
    let custom_changed = custom_lines(&task.custom_fields) != custom_lines(&custom);
    let description = s.detail_description.text.clone();
    let (priority, project, sprint) =
        (detail.priority.clone(), detail.project_id, detail.sprint_id);
    let (owner, estimate, requirement) = (
        s.edits.owner.text.clone(),
        super::estimate::stored_estimate(&task.estimate, points, duration),
        s.edits.requirement.text.clone(),
    );
    let root = s.store.root.clone();
    let images: Vec<_> = s
        .edits
        .description_images
        .iter()
        .map(|i| i.source.png())
        .collect();
    s.store
        .write(|db| {
            let tx = db.transaction().map_err(|e| e.to_string())?;
            if vestra_core::get_task(&tx, id)? != *task {
                return Err(t("Task changed. Review it again.").to_owned());
            }
            let connection = &tx;
            vestra_core::update_task(
                connection,
                id,
                title,
                description,
                priority,
                owner,
                estimate,
                requirement,
                project,
                sprint,
                due,
                start,
                None,
            )?;
            if custom_changed {
                vestra_core::set_task_custom_fields(connection, id, custom)?;
            }
            connection
                .execute(
                    "UPDATE tasks SET duration_minutes=?1 WHERE id=?2",
                    rusqlite::params![duration, id],
                )
                .map_err(|e| e.to_string())?;
            if let Some(value) = recurrence {
                vestra_core::set_task_recurrence(connection, id, value)?;
            }
            if let Some(value) = status {
                vestra_core::set_status_in(&tx, id, value)?;
            }
            vestra_core::commit_task_images(tx, root.as_deref(), id, &images, |_, _| Ok(()))
        })
        .is_some()
}

pub(super) fn dismiss(s: &mut App) {
    s.edits = Edits::default();
    s.detail = None;
    s.open = None;
}

fn close(s: &mut App) {
    if save(s) {
        dismiss(s);
    }
}

fn add_subtask(s: &mut App, _: &mut Tx) {
    let Some(id) = s.detail.as_ref().map(|detail| detail.id) else {
        return;
    };
    let title = s.edits.subtask.text.clone();
    if s.store
        .write(|connection| vestra_core::create_subtask(connection, id, title))
        .is_some()
    {
        s.edits.subtask = TextEdit::new("");
    }
}

fn post(s: &mut App, tx: &mut Tx) {
    let Some(id) = s.detail.as_ref().map(|detail| detail.id) else {
        return;
    };
    let body = &s.edits.comment.text;
    let images: Vec<_> = s
        .edits
        .comment_images
        .iter()
        .map(|i| i.source.png())
        .collect();
    if body.trim().is_empty() && images.is_empty() {
        return;
    }
    let root = s.store.root.clone();
    if s.store
        .write(|db| {
            let tx = db.transaction().map_err(|e| e.to_string())?;
            vestra_core::commit_task_images(tx, root.as_deref(), id, &images, |db, assets| {
                vestra_core::add_task_comment_with_images(db, id, body, assets).map(|_| ())
            })
        })
        .is_some()
    {
        s.edits.comment_images.clear();
        s.edits.comment = TextEdit::new("");
        s.edits.comments = s.store.comments(id);
        tx.scroll_to_bottom("detail-comments");
    }
}

/// One property: its glyph and name, then the control that changes it.
fn property(glyph: &'static Icon, name: &str, control: El, k: &Kit) -> El {
    row()
        .w_full()
        .min_h(32.0)
        .gap(8.0)
        .center_y()
        .child(icon(glyph, 14.0).color(k.c.text_muted))
        .child(
            text(name.to_owned())
                .font(rune::TextStyle::new(13.0, 400.0))
                .color(k.c.text_muted)
                .w(84.0),
        )
        .child(
            row()
                .grow(1.0)
                .w(0.0)
                .center_y()
                .child(control.shrink().min_w(0.0)),
        )
}

/// A property's own colour in front of its choice.
fn marked(mark: El, control: El) -> El {
    row()
        .w_full()
        .center_y()
        .child(mark)
        .child(control.shrink().min_w(0.0))
}

/// A section of the task: its small heading over what it holds.
fn part(name: &str, control: El, k: &Kit) -> El {
    col()
        .w_full()
        .gap(8.0)
        .child(ui::eyebrow(name, k))
        .child(control)
}

/// The tasks that wait for this one to finish.
fn waiting(s: &App, id: i64, k: &Kit) -> Option<El> {
    let mut list = col().w_full().gap(6.0);
    let mut any = false;
    for task in s.store.tasks.iter().filter(|task| {
        ui::is_open(task)
            && task
                .depends_on
                .split(|at: char| !at.is_ascii_digit())
                .any(|part| part.parse() == Ok(id))
    }) {
        any = true;
        list = list.child(
            row()
                .w_full()
                .h(38.0)
                .px(12.0)
                .gap(8.0)
                .center_y()
                .radius(9.0)
                .fill(ui::sunk(k))
                .border(1.0, k.c.border_muted)
                .child(
                    icon(ui::status_icon(&task.status), 14.0).color(ui::status_tone(&task.status)),
                )
                .child(
                    text(format!("TSK-{:03}", task.id))
                        .font(rune::TextStyle::new(12.0, 400.0))
                        .color(k.c.text_faint),
                )
                .child(
                    text(task.title.clone())
                        .font(rune::TextStyle::new(13.0, 500.0))
                        .color(k.c.text_base)
                        .truncate()
                        .grow(1.0)
                        .w(0.0),
                )
                .child(
                    text(task.owner.clone())
                        .font(rune::TextStyle::new(12.0, 400.0))
                        .color(k.c.text_muted),
                ),
        );
    }
    any.then(|| part(t("Waiting on this"), list, k))
}

fn subtasks(s: &App, task: &Task, k: &Kit) -> El {
    let children: Vec<&Task> = s
        .store
        .tasks
        .iter()
        .filter(|item| item.parent_id == Some(task.id) && item.status != "cancelled")
        .collect();
    let done = children.iter().filter(|item| item.status == "done").count();
    let mut list = col().w_full().gap(2.0);
    for item in &children {
        let (id, finished) = (item.id, item.status == "done");
        list = list.child(
            row()
                .w_full()
                .h(28.0)
                .gap(8.0)
                .center_y()
                .child(
                    ui::tick(finished, k)
                        .key(format!("subtask-{id}"))
                        .label(item.title.clone())
                        .on_press(move |s: &mut App| {
                            let next = if finished { "todo" } else { "done" }.to_owned();
                            s.store.write(|connection| {
                                vestra_core::set_task_status(connection, id, next)
                            });
                        }),
                )
                .child(
                    text(item.title.clone())
                        .font(rune::TextStyle::new(13.0, 400.0))
                        .color(if finished {
                            k.c.text_faint
                        } else {
                            k.c.text_base
                        })
                        .grow(1.0)
                        .min_w(0.0)
                        .truncate(),
                ),
        );
    }
    col()
        .w_full()
        .gap(8.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(ui::eyebrow(t("Subtasks"), k))
                .children((!children.is_empty()).then(|| {
                    row()
                        .gap(8.0)
                        .center_y()
                        .child(row().w(120.0).child(ui::bar(done, children.len(), k)))
                        .child(
                            text(format!("{done}/{}", children.len()))
                                .font(rune::TextStyle::new(12.0, 500.0))
                                .color(k.c.text_muted),
                        )
                })),
        )
        .child(list)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    TextInput::new(&s.edits.subtask)
                        .width(None)
                        .placeholder(t("Add subtask"))
                        .on_edit(|s: &mut App| &mut s.edits.subtask)
                        .on_submit(add_subtask)
                        .build(k)
                        .key("detail-subtask")
                        .grow(1.0)
                        .min_w(0.0),
                )
                .child(
                    btn(None, t("Add"), Look::Outline, false, k)
                        .key("detail-subtask-add")
                        .on_press_tx(add_subtask),
                ),
        )
}

fn moves(s: &App, task: &Task, k: &Kit) -> El {
    let mut chips = row().w_full().gap(8.0);
    for status in STATUSES {
        let active = s.edits.status == status;
        let allowed = active
            || task.status == status
            || vestra_core::transition_allowed(&task.status, status);
        let mut button = row()
            .key(format!("detail-move-{status}"))
            .grow(1.0)
            .w(0.0)
            .h(32.0)
            .gap(6.0)
            .center()
            .radius(8.0)
            .border(
                1.0,
                if active {
                    k.c.text_base
                } else {
                    k.c.border_muted
                },
            )
            .role("button")
            .label(ui::status_label(status))
            .child(icon(ui::status_icon(status), 14.0).color(ui::status_tone(status)))
            .child(
                text(ui::status_label(status))
                    .font(rune::TextStyle::new(12.0, 500.0))
                    .color(if active {
                        k.c.text_base
                    } else {
                        k.c.text_muted
                    })
                    .truncate(),
            );
        if active {
            button = button.fill(ui::sunk(k));
        } else if allowed {
            button = button
                .focusable(true)
                .press_on_return()
                .hover_fill(k.c.hover)
                .on_press(move |s: &mut App| s.edits.status = status.to_owned());
        } else {
            button = button.opacity(0.45);
        }
        chips = chips.child(button);
    }
    chips
}

fn comments(s: &App, k: &Kit) -> El {
    let mut list = col()
        .key("detail-comments")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(8.0)
        .scroll(rune::ScrollSpec::default());
    if s.edits.comments.is_empty() {
        list = list.child(
            ui::muted(
                t("No comments yet. Write progress, blockers, or decisions here."),
                k,
            )
            .w_full()
            .wrap(),
        );
    }
    for comment in &s.edits.comments {
        let activity = comment.kind == "activity";
        let mut when = Local
            .timestamp_opt(comment.created_at, 0)
            .single()
            .map(|at| at.format("%d %b, %H:%M").to_string())
            .unwrap_or_default();
        if activity {
            when = format!("{when} · {}", t("Activity"));
        }
        list = list.child(
            col()
                .w_full()
                .padding(10.0)
                .gap(4.0)
                .radius(9.0)
                .border(1.0, k.c.border_muted)
                .fill(ui::sunk(k))
                .child(comment_body(s, &comment.body, k))
                .child(ui::muted(when, k)),
        );
    }
    col()
        .w_full()
        .gap(10.0)
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(ui::eyebrow(t("Comments"), k))
                .child(ui::muted(s.edits.comments.len().to_string(), k)),
        )
        .child(list)
        .children(drafts(&s.edits.comment_images, true, k))
        .child(
            TextArea::new(&s.edits.comment)
                .rows(2)
                .placeholder(t("Write a progress comment…"))
                .on_edit(|s: &mut App| &mut s.edits.comment)
                .on_input_paste(|s: &mut App, content, _| {
                    paste_image(&mut s.edits.comment_images, content)
                })
                .on_key(|s: &mut App, key: &KeyEvent, tx: &mut Tx| {
                    let posts = key.key == Key::Enter && !key.mods.shift;
                    if posts {
                        post(s, tx);
                    }
                    posts
                })
                .build(k)
                .key("detail-comment")
                .w_full(),
        )
        .child(
            row().w_full().child(spacer()).child(
                btn(None, t("Post"), Look::Primary, true, k)
                    .key("detail-post")
                    .on_press_tx(post),
            ),
        )
}

fn input(
    edit: &TextEdit,
    key: &'static str,
    hint: &str,
    on: fn(&mut App) -> &mut TextEdit,
    k: &Kit,
) -> El {
    TextInput::new(edit)
        .width(None)
        .placeholder(hint)
        .on_edit(on)
        .build(k)
        .key(key)
}

/// A property typed in place: bare until it holds the caret.
fn value(
    edit: &TextEdit,
    key: &'static str,
    hint: &str,
    on: fn(&mut App) -> &mut TextEdit,
    k: &Kit,
) -> El {
    TextInput::new(edit)
        .plain()
        .text_style(rune::TextStyle::new(12.0, 500.0))
        .width(None)
        .placeholder(hint)
        .on_edit(on)
        .build(k)
        .key(key)
        .w_full()
        .radius(7.0)
        .hover_fill(k.c.hover)
}

pub fn detail_dialog(s: &App, k: &Kit, layer: &mut Vec<El>, window: (f32, f32)) {
    let Some(detail) = &s.detail else { return };
    let Some(task) = s.store.task(detail.id) else {
        return;
    };
    let id = detail.id;
    // Menus join the layer after the dialog so they draw above it.
    let mut menus = Vec::new();
    let project = detail.project_id.map(|id| id.to_string());
    let sprint = detail.sprint_id.map(|id| id.to_string());
    let mut sprints = vec![SelectOption::new("", t("No sprint"))];
    sprints.extend(
        s.store
            .sprints
            .iter()
            .map(|sprint| SelectOption::new(sprint.id.to_string(), sprint.name.clone())),
    );
    let priorities = ui::PRIORITIES
        .iter()
        .map(|level| SelectOption::new(*level, ui::priority_label(level)))
        .collect();
    let repeats = REPEATS
        .iter()
        .map(|(value, name)| SelectOption::new(*value, t(name)))
        .collect();
    let mark = |words: String| {
        row()
            .h(22.0)
            .px(8.0)
            .gap(6.0)
            .center_y()
            .radius(6.0)
            .border(1.0, k.c.border_muted)
            .child(el().size(4.0, 4.0).radius(1.0).fill(k.c.text_base))
            .child(
                text(words)
                    .font(rune::TextStyle::new(12.0, 500.0))
                    .color(k.c.text_base),
            )
    };
    let mut chips = row()
        .w_full()
        .gap(6.0)
        .center_y()
        .child(mark(format!("TSK-{id:03}")));
    if !task.requirement.is_empty() {
        chips = chips.child(mark(task.requirement.clone()));
    }
    let late = task
        .due_date
        .and_then(ui::day_of)
        .map_or(0, |day| (ui::today() - day).num_days());
    if late > 0 && ui::is_open(task) {
        chips = chips.child(ui::pill(
            if late == 1 {
                t("1 day late").to_owned()
            } else {
                format!("{late} {}", t("days late"))
            },
            Some(ui::rgb("#f2716b")),
            k,
        ));
    }
    chips = chips.child(spacer());
    if ui::is_open(task) {
        chips = chips.child(
            btn(Some(&ui::TIMER), t("Start focus"), Look::Outline, true, k)
                .key("detail-focus")
                .on_press_tx(move |s: &mut App, tx: &mut Tx| {
                    close(s);
                    super::notch::start_focus(s, Some(id), tx);
                    s.page = crate::Page::Focus;
                }),
        );
    }
    let mut fields = col().w_full().gap(16.0).child(chips).child(
        TextInput::new(&s.detail_title)
            .plain()
            .text_style(ui::display(21.0, 500.0))
            .width(None)
            .on_edit(|s: &mut App| &mut s.detail_title)
            .build(k)
            .key("detail-title")
            .ml(-8.0),
    );
    if s.detail_title.text.trim().is_empty() {
        fields = fields.child(ui::muted(
            t("A title is required — the previous title is kept when saving"),
            k,
        ));
    }
    if let Some(parent) = task.parent_id.and_then(|parent| s.store.task(parent)) {
        fields = fields.child(ui::muted(
            format!("{} {}", t("Subtask of"), parent.title),
            k,
        ));
    }
    let fields = fields
        .child(part(t("Move to"), moves(s, task, k), k))
        .child(
            col()
                .w_full()
                .gap(8.0)
                .child(ui::eyebrow(t("Description"), k))
                .child(
                    TextArea::new(&s.detail_description)
                        .rows(3)
                        .placeholder(t("Context, scenarios, recovery path…"))
                        .on_edit(|s: &mut App| &mut s.detail_description)
                        .on_input_paste(|s: &mut App, content, _| {
                            paste_image(&mut s.edits.description_images, content)
                        })
                        .build(k)
                        .key("detail-description")
                        .w_full(),
                )
                .children(drafts(&s.edits.description_images, false, k))
                .children(description_pictures(s, id)),
        )
        .children(super::checklist::source(s, id, k))
        .child(subtasks(s, task, k))
        .children(waiting(s, id, k))
        .child(super::notch_tray::attachments(s, id, k));
    let extra = |name: &str, control: El| {
        col()
            .grow(1.0)
            .w(0.0)
            .gap(8.0)
            .child(ui::eyebrow(name, k))
            .child(control)
    };
    let fields = fields.child(
        row()
            .w_full()
            .gap(12.0)
            .child(extra(
                t("Requirement"),
                input(
                    &s.edits.requirement,
                    "detail-requirement",
                    "REQ-014",
                    |s| &mut s.edits.requirement,
                    k,
                ),
            ))
            .child(extra(
                t("Custom fields"),
                TextArea::new(&s.edits.custom)
                    .rows(2)
                    .placeholder(t("One per line: client: Acme"))
                    .on_edit(|s: &mut App| &mut s.edits.custom)
                    .build(k)
                    .key("detail-custom")
                    .w_full(),
            )),
    );
    let date = |key: &'static str,
                label: &'static str,
                state: &rune_kit::DateFieldState,
                access: fn(&mut App) -> &mut rune_kit::DateFieldState,
                menus: &mut Vec<El>| {
        date_picker::field(state, key, label, Style::Plain, access, k, menus)
    };
    let mut properties = col()
        .w_full()
        .gap(2.0)
        .child(el().pb(6.0).child(ui::eyebrow(t("Properties"), k)))
        .child(property(
            &ui::FLAG,
            t("Priority"),
            marked(
                el().size(8.0, 8.0)
                    .radius(4.0)
                    .fill(ui::priority_tone(&detail.priority).unwrap_or(k.c.text_faint)),
                select(
                    s,
                    "detail-priority",
                    priorities,
                    Some(&detail.priority),
                    |s, value| {
                        if let Some(detail) = &mut s.detail {
                            detail.priority = value.to_owned();
                        }
                    },
                )
                .build(k, &mut menus),
            ),
            k,
        ))
        .child(property(
            &ui::USER,
            t("Owner"),
            value(
                &s.edits.owner,
                "detail-owner",
                t("not set"),
                |s| &mut s.edits.owner,
                k,
            ),
            k,
        ))
        .child(property(
            &ui::CALENDAR,
            t("Start date"),
            date(
                "detail-start",
                t("Start date"),
                &s.edits.start,
                |s| &mut s.edits.start,
                &mut menus,
            ),
            k,
        ))
        .child(property(
            &ui::CALENDAR_CHECK,
            t("Due date"),
            row()
                .w_full()
                .gap(6.0)
                .child(el().child(date(
                    "detail-due",
                    t("Due date"),
                    &s.edits.due,
                    |s| &mut s.edits.due,
                    &mut menus,
                )))
                .child(el().w(64.0).child(value(
                    &s.edits.due_time,
                    "detail-due-time",
                    "HH:MM",
                    |s| &mut s.edits.due_time,
                    k,
                ))),
            k,
        ))
        .child(property(
            &ui::PROJECTS,
            t("Project"),
            marked(
                ui::task_tile(
                    s.store
                        .projects
                        .iter()
                        .find(|project| Some(project.id) == detail.project_id),
                    18.0,
                ),
                select(
                    s,
                    "detail-project",
                    project_options(s, t("No project")),
                    Some(project.as_deref().unwrap_or("")),
                    |s, value| {
                        if let Some(detail) = &mut s.detail {
                            detail.project_id = value.parse().ok();
                        }
                    },
                )
                .build(k, &mut menus),
            ),
            k,
        ))
        .child(property(
            &ui::KANBAN,
            "Sprint",
            select(
                s,
                "detail-sprint",
                sprints,
                Some(sprint.as_deref().unwrap_or("")),
                |s, value| {
                    if let Some(detail) = &mut s.detail {
                        detail.sprint_id = value.parse().ok();
                    }
                },
            )
            .build(k, &mut menus),
            k,
        ))
        .child(property(
            &ui::GAUGE,
            t("Points"),
            value(
                &s.edits.estimate,
                "detail-estimate",
                "—",
                |s| &mut s.edits.estimate,
                k,
            ),
            k,
        ))
        .child(property(
            &ui::TIMER,
            t("Minutes"),
            value(
                &s.edits.duration,
                "detail-duration",
                "—",
                |s| &mut s.edits.duration,
                k,
            ),
            k,
        ))
        .child(property(
            &ui::REPEAT,
            t("Repeat"),
            select(
                s,
                "detail-repeat",
                repeats,
                Some(&s.edits.recurrence),
                |s, value| s.edits.recurrence = value.to_owned(),
            )
            .build(k, &mut menus),
            k,
        ));
    if !task.estimate.is_empty() && super::estimate::points(&task.estimate).is_none() {
        properties = properties.child(
            ui::muted(format!("{} · {}", t("Previous estimate"), task.estimate), k)
                .wrap()
                .w_full(),
        );
    }
    let width = (window.0 - 48.0).clamp(280.0, 940.0);
    let height = (window.1 - 64.0).clamp(250.0, 760.0);
    let wide = width >= 810.0 && height >= 450.0;
    let rule = || el().w_full().h(1.0).fill(k.c.border_muted);
    let (fields, side) = if wide {
        let side = col()
            .w(328.0)
            .h_full()
            .px(16.0)
            .pt(18.0)
            .pb(12.0)
            .gap(12.0)
            .fill(ui::side())
            .clip_corners([0.0, 17.0, 0.0, 0.0])
            .border_sides([0.0, 0.0, 0.0, 1.0], k.c.border_muted)
            .child(properties)
            .child(rule())
            .child(comments(s, k).grow(1.0).min_h(0.0));
        (fields, Some(side))
    } else {
        (
            fields
                .child(rule())
                .child(properties)
                .child(rule())
                .child(comments(s, k).h(360.0)),
            None,
        )
    };
    let actions = row()
        .w_full()
        .h(60.0)
        .px(12.0)
        .gap(8.0)
        .center_y()
        .border_sides([1., 0., 0., 0.], k.c.border_muted)
        .child(
            tool(&ui::TRASH, t("Move to trash"), false, k)
                .key("detail-trash")
                .on_press(move |s: &mut App| {
                    if s.store
                        .write(|connection| vestra_core::delete_task(connection, id))
                        .is_some()
                    {
                        dismiss(s);
                    }
                }),
        )
        .child(
            btn(Some(&ui::ARCHIVE), t("Archive"), Look::Ghost, false, k)
                .key("detail-archive")
                .on_press(move |s: &mut App| {
                    if s.store
                        .write(|connection| vestra_core::archive_task(connection, id))
                        .is_some()
                    {
                        dismiss(s);
                    }
                }),
        )
        .child(spacer())
        .child(
            btn(None, t("Cancel"), Look::Outline, false, k)
                .key("detail-cancel")
                .on_press(dismiss),
        )
        .child(
            btn(None, t("Save changes"), Look::Primary, false, k)
                .key("detail-done")
                .on_press(close),
        );
    let panel = col()
        .key("detail-popup")
        .size(width, height)
        .radius(18.0)
        .floating(k)
        .child(
            row()
                .w_full()
                .grow(1.)
                .min_h(0.)
                .child(
                    col()
                        .key("detail-fields")
                        .grow(1.)
                        .w(0.)
                        .h_full()
                        .px(22.)
                        .py(18.)
                        .scroll(rune::ScrollSpec::default())
                        .child(fields),
                )
                .children(side),
        )
        .children(
            s.store
                .error
                .as_ref()
                .map(|e| text(e.clone()).px(16.).color(k.c.danger.fg).w_full().wrap()),
        )
        .child(actions);
    rune_kit::headless::Dialog::new("task-detail")
        .open(true)
        .label(t("Task details"))
        .scrim(el().fill(super::quick_sheet::scrim()))
        .layer_box(col().center())
        .content(panel)
        .click_outside(false)
        .on_close(dismiss)
        .build(layer);
    layer.append(&mut menus);
    if let Some(open) = &s.edits.zoom {
        zoomed(s, open, window.1, k, layer);
    }
}

#[cfg(test)]
#[path = "task_detail_tests.rs"]
mod tests;
