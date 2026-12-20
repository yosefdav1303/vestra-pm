use super::*;

pub(in crate::pages) fn button(s: &App) -> El {
    tool(&ui::TRAY, t("Temporary archive").into())
        .fill(ink(if s.island.detail == Some(Detail::Tray) {
            0.15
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
            .h(90.0)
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

/// The file-type tile glyph, accent and extension label a card shows, by extension.
fn kind_of(path: &std::path::Path) -> (&'static rune::Icon, rune::Color, String) {
    let ext = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    let (glyph, hex) = match ext.as_str() {
        "pdf" => (&ui::NOTES, "#f87171"),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" | "ico" | "heic" => {
            (&ui::IMAGE, "#c084fc")
        }
        "doc" | "docx" | "txt" | "md" | "rtf" | "odt" => (&ui::NOTES, "#60a5fa"),
        "xls" | "xlsx" | "csv" | "ods" | "numbers" => (&ui::SHEET, "#4ade80"),
        "zip" | "rar" | "7z" | "tar" | "gz" => (&ui::ARCHIVE, "#edbe5a"),
        "mp4" | "mov" | "mkv" | "avi" | "webm" => (&ui::PLAY, "#f472b6"),
        "mp3" | "wav" | "flac" | "m4a" | "ogg" | "aac" => (&ui::MUSIC, "#2dd4bf"),
        _ => (&ui::FILES, "#94a3b8"),
    };
    (glyph, ui::rgb(hex), ext)
}

/// The close button on a card, hidden until the card is hovered.
fn card_button(
    glyph: &'static rune::Icon,
    label: &str,
    key: String,
    press: impl Fn(&mut App) + Send + 'static,
) -> El {
    el().size(20.0, 20.0)
        .center()
        .radius(10.0)
        .fill(ink(0.12))
        .border(1.0, ink(0.16))
        .hover_fill(ui::rgb(AMBER).alpha(0.28))
        .group_opacity(0.0, 1.0)
        .role("button")
        .focusable(true)
        .press_on_return()
        .label(label.to_owned())
        .child(icon(glyph, 10.0).color(ink(0.94)))
        .on_press(press)
        .key(key)
}

/// One file in the tray queue: an 86x90 card with the type tile, name and extension. Cards
/// key on their path so removing one leaves the others mounted, and the queue's exit collapses
/// the slot so siblings slide closed.
fn card(tray: &Tray, i: usize, path: &std::path::Path) -> El {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    let (glyph, tone, ext) = kind_of(path);
    let missing = tray.missing.iter().any(|p| p.as_path() == path);
    let upper = if ext.is_empty() {
        "file".to_owned()
    } else {
        ext.to_uppercase()
    };
    let entrance = rune::Transition::offset(-30.0, 0.0)
        .combined(rune::Transition::scale(0.72).allow_small_scale())
        .springs(rune::SpringPair::new(
            rune::Spring::new(0.38, 0.14),
            rune::Spring::new(0.2, 0.0),
        ));
    col()
        .w(86.0)
        .h(90.0)
        .radius(11.0)
        .fill(ink(0.045))
        .border(1.0, ink(0.09))
        .hover_group()
        .hover_fill(ink(0.065))
        .hover_border(ui::rgb(AMBER).alpha(0.45))
        .key(format!("tray-file-{}", path.display()))
        .transition(entrance)
        .enter_delay((i.min(4) as f32) * 0.05)
        .label(path.display().to_string())
        .child(
            col()
                .grow(1.0)
                .w_full()
                .center()
                .gap(3.0)
                .drag_out(move |s: &App| drag(s, i))
                .child(
                    el().size(28.0, 28.0)
                        .center()
                        .radius(9.0)
                        .fill(tone.alpha(0.13))
                        .child(icon(glyph, 15.0).color(tone)),
                )
                .child(
                    text(name)
                        .font(face(9.8, 620.0))
                        .color(ink(0.96))
                        .w(76.0)
                        .max_lines(2)
                        .elide_middle()
                        .align(rune::Align::Center),
                )
                .child(if missing {
                    text(t("File missing").to_owned())
                        .font(face(8.0, 650.0))
                        .color(ui::rgb(AMBER))
                } else {
                    text(upper).font(face(8.0, 700.0)).color(tone)
                }),
        )
        .child(
            card_button(
                &ui::CLOSE,
                t("Remove from archive"),
                format!("tray-remove-{i}"),
                move |s: &mut App| {
                    s.island.tray.change(|shelf| {
                        if i < shelf.paths.len() {
                            shelf.paths.remove(i);
                        }
                    })
                },
            )
            .absolute(62.0, 4.0),
        )
}

fn files(tray: &Tray) -> El {
    if tray.snapshot.paths.is_empty() {
        return row()
            .w_full()
            .h(90.0)
            .gap(14.0)
            .center()
            .radius(13.0)
            .border(1.5, ink(0.18))
            .border_dash(5.0, 4.0)
            .child(
                el().size(34.0, 34.0)
                    .center()
                    .radius(9.0)
                    .fill(ui::rgb(AMBER).alpha(0.14))
                    .child(icon(&ui::TRAY_DROP, 17.0).color(ui::rgb(AMBER))),
            )
            .child(
                col().gap(2.0).child(heading(t("Drop files here"))).child(
                    hint(t("Clears when you quit or switch workspaces."))
                        .max_w(348.0)
                        .truncate(),
                ),
            );
    }
    let mut queue = row()
        .gap(8.0)
        .center_y()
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
        .gap(12.0)
        .center_y()
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .h_full()
                .justify_center()
                .child(queue),
        )
        .child(
            action(t("Attach to task"))
                .on_press(navigate(Page::Tasks))
                .key("tray-attach"),
        )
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
                .h(36.0)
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
