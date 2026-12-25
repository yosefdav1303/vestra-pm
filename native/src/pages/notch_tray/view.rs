use super::*;

pub(in crate::pages) fn button(s: &App) -> El {
    tool(&ui::TRAY, t("Temporary archive").into())
        .fill(ink(if s.island.detail == Some(Detail::Tray) {
            0.13
        } else {
            0.0
        }))
        .on_press(open)
        .key("notch-tray")
}


fn navigate(page: Page) -> impl Fn(&mut App) {
    move |s| s.island.tray.show(page)
}

pub(in crate::pages) fn view(s: &App, k: &Kit) -> El {
    let tray = &s.island.tray;
    let content = if tray.hovering {
        row()
            .w_full()
            .grow(1.0)
            .gap(12.0)
            .center()
            .radius(12.0)
            .fill(ui::rgb(AMBER).alpha(0.06))
            .border(1.0, ui::rgb(AMBER).alpha(0.6))
            .child(icon(&ui::TRAY_DROP, 25.0).color(ui::rgb(AMBER)))
            .child(heading(t("Drop files here")).max_w(330.0).truncate())
    } else if tray.pending.is_some() {
        hint(t("Saving files…"))
    } else {
        match tray.page {
            Page::Files => files(tray),
            Page::Tasks => tasks(s, k),
            Page::Confirm(id) => confirm(s, id),
        }
    };
    let mut right = col().w_full().h_full().justify_center();
    if let Some((message, _)) = &tray.notice {
        right = right.child(hint(message).color(ui::rgb(AMBER)).truncate());
    }
    right.child(content)
}

fn field(tray: &Tray, placeholder: &str, k: &Kit) -> El {
    boxed(
        &ui::SEARCH,
        TextInput::new(&tray.field)
            .placeholder(t(placeholder).to_owned())
            .on_edit(|s: &mut App| &mut s.island.tray.field),
        k,
        34.0,
        "notch-field",
    )
}

fn drag(s: &App, index: usize) -> Option<rune::DragItem> {
    let tray = &s.island.tray;
    if s.store.location_changed() || !Arc::ptr_eq(&tray.snapshot, &SHELF.lock().unwrap()) {
        return None;
    }
    let path = tray.snapshot.paths.get(index)?;
    vestra_core::local_file(path).then(|| rune::DragItem::new().within_app().file(path))
}

/// One file in the tray: what it is, its name and its size. Cards key on their path so removing
/// one leaves the others mounted, and the queue's exit collapses the slot so siblings slide closed.
fn card(tray: &Tray, i: usize, path: &std::path::Path) -> El {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    let ext = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    let missing = tray.missing.iter().any(|p| p.as_path() == path);
    let about = if missing {
        t("File missing").to_owned()
    } else {
        tray.sizes
            .iter()
            .find(|(known, _)| known.as_path() == path)
            .map_or_else(|| ext.to_uppercase(), |(_, size)| crate::pages::files::size(*size as i64))
    };
    let (glyph, tone) = crate::pages::files::kind_mark(&name);
    let entrance = rune::Transition::offset(-30.0, 0.0)
        .combined(rune::Transition::scale(0.72).allow_small_scale())
        .springs(rune::SpringPair::new(
            rune::Spring::new(0.38, 0.14),
            rune::Spring::new(0.2, 0.0),
        ));
    col()
        .w(146.0)
        .h_full()
        .px(11.0)
        .py(9.0)
        .radius(12.0)
        .fill(ink(0.07))
        .hover_fill(ink(0.1))
        .key(format!("tray-file-{}", path.display()))
        .transition(entrance)
        .enter_delay((i.min(4) as f32) * 0.05)
        .label(path.display().to_string())
        .child(
            col()
                .grow(1.0)
                .w_full()
                .drag_out(move |s: &App| drag(s, i))
                .child(ui::tile(glyph, tone, 28.0))
                .child(el().grow(1.0))
                .child(
                    text(name)
                        .font(face(12.0, 600.0))
                        .color(rune::Color::WHITE)
                        .w(124.0)
                        .truncate()
                        .elide_middle(),
                )
                .child(
                    row()
                        .w_full()
                        .gap(6.0)
                        .child(
                            hint(about)
                                .font(face(11.0, 500.0))
                                .color(if missing { ui::rgb(RED) } else { ink(0.62) }),
                        )
                        .children(
                            (!missing && tray.attached.iter().any(|sent| sent == path)).then(|| {
                                hint(t("Attached"))
                                    .font(face(11.0, 650.0))
                                    .color(ui::rgb(GREEN))
                            }),
                        ),
                ),
        )
        .child(
            el().size(22.0, 22.0)
                .center()
                .radius(7.0)
                .hover_fill(ink(0.14))
                .role("button")
                .focusable(true)
                .press_on_return()
                .label(t("Remove from archive"))
                .child(icon(&ui::CLOSE, 12.0).color(ink(0.66)))
                .on_press(move |s: &mut App| {
                    s.island.tray.change(|shelf| {
                        if i < shelf.paths.len() {
                            shelf.paths.remove(i);
                        }
                    })
                })
                .key(format!("tray-remove-{i}"))
                .absolute(118.0, 7.0),
        )
}

/// Where files land, with what to do with the ones already there.
fn landing(tray: &Tray) -> El {
    let zone = col()
        .h_full()
        .gap(8.0)
        .center()
        .radius(12.0)
        .border(1.0, ink(0.24))
        .border_dash(5.0, 4.0)
        .child(icon(&ui::TRAY_DROP, 20.0).color(ui::rgb("#a892f6")))
        .child(hint(t("Drop files here")));
    if tray.snapshot.paths.is_empty() {
        zone.w_full()
            .child(hint(t("Clears when you quit or switch workspaces.")).font(face(11.0, 500.0)))
    } else {
        zone.w(190.0).child(
            button_with(Some(&ui::PAPERCLIP), t("Attach to task"), false)
                .on_press(navigate(Page::Tasks))
                .key("tray-attach"),
        )
    }
}

fn files(tray: &Tray) -> El {
    if tray.snapshot.paths.is_empty() {
        return landing(tray);
    }
    let mut queue = row()
        .h_full()
        .gap(10.0)
        .scroll_x()
        .scroll_edge_fade(20.0)
        .child_exit(
            rune::Transition::scale(0.6)
                .allow_small_scale()
                .hold_layout(),
        );
    for (i, path) in tray.snapshot.paths.iter().enumerate() {
        queue = queue.child(card(tray, i, path));
    }
    row()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(10.0)
        .child(col().grow(1.0).min_w(0.0).h_full().child(queue))
        .child(landing(tray))
}

fn save(s: &mut App, dest: Destination, tx: &mut Tx) {
    let tray = &mut s.island.tray;
    if tray.sync() {
        tray.say("Archive changed. Try again.");
        return;
    }
    let paths = tray.snapshot.paths.clone();
    import(s, dest, paths, tx);
}

fn can_attach(s: &App, task: &vestra_core::Task) -> bool {
    task.project_id.is_none_or(|id| {
        s.store
            .projects
            .iter()
            .any(|project| project.id == id && project.status != "archived")
    })
}

fn tasks(s: &App, k: &Kit) -> El {
    let tray = &s.island.tray;
    let query = tray.field.text.trim().to_lowercase();
    let mut results = col().w_full();
    let mut found = false;
    for task in s
        .store
        .tasks
        .iter()
        .filter(|task| task.title.to_lowercase().contains(&query))
        .filter(|task| can_attach(s, task))
        .take(50)
    {
        found = true;
        results = results.child(
            row()
                .w_full()
                .h(30.0)
                .px(8.0)
                .radius(8.0)
                .center_y()
                .gap(10.0)
                .hover_fill(ink(0.09))
                .child(title_of(&task.title))
                .child(
                    hint(
                        s.store
                            .project_name(task.project_id)
                            .unwrap_or(t("No project")),
                    )
                    .max_w(140.0)
                    .truncate(),
                )
                .child(icon(&ui::CHEVRON_RIGHT, 14.0).color(ink(0.78)))
                .role("button")
                .label(task.title.clone())
                .focusable(true)
                .press_on_return()
                .on_press(navigate(Page::Confirm(task.id)))
                .key(format!("tray-task-{}", task.id)),
        );
    }
    if !found {
        results = results.child(hint(t("No matching tasks")));
    }
    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(6.0)
        .child(field(tray, "Search tasks…", k))
        .child(scroll(results))
}

fn confirm(s: &App, id: i64) -> El {
    let Some(task) = s.store.task(id).filter(|task| can_attach(s, task)) else {
        return hint(t("The task changed. Choose it again."));
    };
    let dest = Destination::task(task);
    let count = s.island.tray.snapshot.paths.len();
    let project = s
        .store
        .project_name(task.project_id)
        .unwrap_or(t("No project"));
    row()
        .w_full()
        .gap(10.0)
        .center_y()
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(8.0)
                .child(heading(&task.title).truncate())
                .child(hint(format!("Files · {count}   /   {project}")).truncate()),
        )
        .child(
            action(t("Confirm attachment"))
                .on_press_tx(move |s: &mut App, tx| save(s, dest.clone(), tx))
                .key("tray-confirm"),
        )
}
