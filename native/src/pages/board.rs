//! Scrum and Projects.

use rune::{El, Tx, row, text};
use rune_kit::{Button, ButtonVariant, Kit, SelectOption, TextInput};
use vestra_core::Task;

use crate::i18n::t;
use crate::ui;
use crate::{App, select};

fn add_row(
    edit: &rune::TextEdit,
    placeholder: &str,
    access: fn(&mut App) -> &mut rune::TextEdit,
    submit: fn(&mut App, &mut Tx),
    action: &str,
    k: &Kit,
) -> El {
    row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            row().grow(1.0).child(
                TextInput::new(edit)
                    .placeholder(placeholder)
                    .large()
                    .width(None)
                    .on_edit(access)
                    .on_submit(submit)
                    .build(k),
            ),
        )
        .child(
            Button::new(action)
                .variant(ButtonVariant::Outline)
                .on_press_tx(submit)
                .build(k),
        )
}

fn add_project(s: &mut App, _: &mut Tx) {
    let name = s.new_project.text.trim().to_owned();
    if name.is_empty() {
        return;
    }
    if s.store
        .write(|connection| vestra_core::create_project(connection, name, String::new(), None))
        .is_some()
    {
        s.new_project = rune::TextEdit::new("");
    }
}

fn project_status_label(status: &str) -> &'static str {
    match status {
        "planned" => t("Planned"),
        "paused" => t("Paused"),
        "done" => t("Done"),
        _ => t("Active"),
    }
}

pub fn projects(s: &App, k: &Kit, layer: &mut Vec<El>, body: El) -> El {
    let mut body = body.child(add_row(
        &s.new_project,
        t("New project name"),
        |s| &mut s.new_project,
        add_project,
        t("Add project"),
        k,
    ));
    let live: Vec<_> = s
        .store
        .projects
        .iter()
        .filter(|project| project.status != "archived")
        .collect();
    if live.is_empty() && s.store.error.is_none() {
        return body.child(ui::muted(t("No projects yet"), k));
    }
    for project in live {
        let id = project.id;
        let tasks: Vec<&Task> = s
            .store
            .tasks
            .iter()
            .filter(|task| task.status != "cancelled" && task.project_id == Some(id))
            .collect();
        let done = tasks.iter().filter(|task| task.status == "done").count();
        let statuses = ["planned", "active", "paused", "done"]
            .iter()
            .map(|status| SelectOption::new(*status, project_status_label(status)))
            .collect();
        let head = row()
            .w_full()
            .gap(12.0)
            .center_y()
            .child(
                rune::el()
                    .size(10.0, 10.0)
                    .radius(5.0)
                    .fill(rune::color::hex(&project.color).unwrap_or(k.c.icon_faint)),
            )
            .child(
                text(project.name.clone())
                    .font(k.ty.ui_medium)
                    .color(k.c.text_base)
                    .grow(1.0),
            )
            .child(
                select(
                    s,
                    &format!("project-status-{id}"),
                    statuses,
                    Some(&project.status),
                    move |s, value| {
                        let status = value.to_owned();
                        s.store.write(|connection| {
                            vestra_core::set_project_status(connection, id, status)
                        });
                    },
                )
                .build(k, layer),
            )
            .child(
                Button::new(t("Archive"))
                    .variant(ButtonVariant::GhostMuted)
                    .on_press(move |s: &mut App| {
                        s.store
                            .write(|connection| vestra_core::archive_project(connection, id));
                    })
                    .build(k),
            );
        let mut block = ui::card(k)
            .key(format!("project-{id}"))
            .w_full()
            .padding(16.0)
            .gap(12.0)
            .child(head);
        if !project.description.is_empty() {
            block = block.child(
                text(project.description.clone())
                    .font(k.ty.ui)
                    .color(k.c.text_muted)
                    .wrap(),
            );
        }
        body = body.child(block.child(ui::bar(done, tasks.len(), k)).child(ui::label(
            format!("{done}/{} {}", tasks.len(), t("tasks done")),
            k,
        )));
    }
    body
}
