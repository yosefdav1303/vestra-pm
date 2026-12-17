use super::*;

pub(in crate::pages) fn button(s: &App) -> El {
    tool(&ui::TRAY, t("Tray").into())
        .fill(ink(if s.island.detail == Some(Detail::Tray) {
            0.15
        } else {
            0.0
        }))
        .on_press(open)
        .key("notch-tray")
}

pub(super) fn quiet(label: &str) -> El {
    el().h(31.0)
        .px(9.0)
        .center()
        .radius(8.0)
        .fill(ink(0.065))
        .hover_fill(ink(0.14))
        .role("button")
        .focusable(true)
        .press_on_return()
        .label(t(label).to_owned())
        .child(hint(t(label)).color(ink(0.92)))
}

fn navigate(page: Page) -> impl Fn(&mut App) {
    move |s| s.island.tray.show(page)
}

pub(in crate::pages) fn view(s: &App, k: &Kit) -> El {
    let tray = &s.island.tray;
    let left = col().w(150.0).gap(9.0).child(
        row()
            .w_full()
            .gap(4.0)
            .center_y()
            .child(
                row()
                    .grow(1.0)
                    .min_w(0.0)
                    .h(32.0)
                    .gap(5.0)
                    .center_y()
                    .radius(7.0)
                    .hover_fill(ink(0.09))
                    .child(icon(&ui::POCKET, 16.0).color(ui::rgb(AMBER)))
                    .child(title_of(&tray.pocket().name))
                    .child(
                        text(tray.pocket().paths.len().to_string())
                            .font(face(12.0, 480.0))
                            .color(ink(0.70))
                            .key(format!("tray-count-{}", tray.pocket().paths.len()))
                            .transition(rune::Transition::roll(rune::Edge::Top)),
                    )
                    .child(icon(&ui::CHEVRON_DOWN, 13.0).color(ink(0.8)))
                    .role("button")
                    .focusable(true)
                    .press_on_return()
                    .label(t("Choose a pocket"))
                    .on_press(navigate(Page::Pockets))
                    .key("tray-switch"),
            )
            .child(
                tool(&ui::PLUS, t("New pocket").into())
                    .on_press(navigate(Page::New))
                    .key("tray-add"),
            ),
    );
    let pocket = tray.pocket();
    let content = if tray.hovering {
        let target = if tray.gesture.turns >= 3 {
            t("New pocket")
        } else {
            &pocket.name
        };
        row()
            .w_full()
            .h(76.0)
            .gap(12.0)
            .center()
            .radius(12.0)
            .fill(ui::rgb(AMBER).alpha(0.06))
            .border(1.0, ui::rgb(AMBER).alpha(0.6))
            .child(icon(&ui::TRAY_DROP, 25.0).color(ui::rgb(AMBER)))
            .child(
                heading(&format!("{} {target}", t("Drop into")))
                    .max_w(330.0)
                    .truncate(),
            )
    } else if tray.pending.is_some() {
        hint(t("Saving files…"))
    } else {
        match tray.page {
            Page::Files => files(tray),
            Page::Pockets | Page::Move(_) => pockets(tray),
            Page::New | Page::Rename => name_form(tray, k),
            Page::Delete => row()
                .gap(12.0)
                .center_y()
                .child(
                    hint(t("Remove this pocket? Originals stay in place."))
                        .max_w(250.0)
                        .wrap(),
                )
                .child(
                    action(t("Remove pocket"))
                        .on_press(|s: &mut App| {
                            s.island.tray.change(|shelf, i| {
                                if i != 0 {
                                    shelf.pockets.remove(i);
                                }
                                Ok(0)
                            })
                        })
                        .key("tray-delete"),
                ),
            Page::Projects => projects(s),
            Page::Tasks => tasks(s, k),
            Page::Confirm(id) => confirm(s, id),
        }
    };
    let mut right = col().grow(1.0).min_w(0.0).h_full().justify_center();
    if let Some((message, _)) = &tray.notice {
        right = right.child(hint(message).color(ui::rgb(AMBER)).truncate());
    }
    row()
        .w_full()
        .h_full()
        .gap(14.0)
        .center_y()
        .child(left)
        .child(divider())
        .child(right.child(content))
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

fn drag(s: &App, index: Option<usize>) -> Option<rune::DragItem> {
    let tray = &s.island.tray;
    if s.store.location_changed() || !Arc::ptr_eq(&tray.snapshot, &SHELF.lock().unwrap()) {
        return None;
    }
    let paths = &tray.pocket().paths;
    let files = match index {
        Some(i) => std::slice::from_ref(paths.get(i)?),
        None => paths.as_slice(),
    };
    if files.is_empty() || !files.iter().all(|path| vestra_core::local_file(path)) {
        return None;
    }
    Some(
        files
            .iter()
            .fold(rune::DragItem::new().within_app(), |item, path| {
                item.file(path)
            }),
    )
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

/// A small corner button on a card, hidden until the card is hovered.
fn card_button(
    glyph: &'static rune::Icon,
    label: &str,
    key: String,
    press: impl Fn(&mut App) + Send + 'static,
) -> El {
    el().size(16.0, 16.0)
        .center()
        .radius(4.0)
        .hover_fill(ink(0.16))
        .group_opacity(0.0, 1.0)
        .role("button")
        .focusable(true)
        .press_on_return()
        .label(label.to_owned())
        .child(icon(glyph, 10.0).color(ink(0.78)))
        .on_press(press)
        .key(key)
}

/// One file in the tray queue: an 80x84 card with the type tile, name and extension. Cards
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
        .w(80.0)
        .h(84.0)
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
            row()
                .w_full()
                .h(14.0)
                .px(4.0)
                .center_y()
                .child(
                    icon(&ui::GRIP, 9.0)
                        .color(ink(0.35))
                        .group_opacity(0.0, 1.0),
                )
                .child(el().grow(1.0))
                .child(card_button(
                    &ui::MOVE_FILE,
                    t("Move to pocket"),
                    format!("tray-move-{i}"),
                    navigate(Page::Move(i)),
                ))
                .child(card_button(
                    &ui::CLOSE,
                    t("Remove from tray"),
                    format!("tray-remove-{i}"),
                    move |s: &mut App| {
                        s.island.tray.change(|shelf, index| {
                            shelf.pockets[index].paths.remove(i);
                            Ok(index)
                        })
                    },
                )),
        )
        .child(
            col()
                .grow(1.0)
                .w_full()
                .center()
                .gap(2.0)
                .drag_out(move |s: &App| drag(s, Some(i)))
                .child(
                    el().size(28.0, 28.0)
                        .center()
                        .radius(8.0)
                        .fill(tone.alpha(0.13))
                        .child(icon(glyph, 15.0).color(tone)),
                )
                .child(
                    el().w_full().px(3.0).center().child(
                        text(name)
                            .font(face(10.0, 620.0))
                            .color(ink(0.96))
                            .max_lines(2)
                            .wrap_anywhere()
                            .align(rune::Align::Center),
                    ),
                )
                .child(if missing {
                    text(t("File missing").to_owned())
                        .font(face(8.0, 650.0))
                        .color(ui::rgb(AMBER))
                } else {
                    text(upper).font(face(8.0, 700.0)).color(tone)
                }),
        )
}

fn files(tray: &Tray) -> El {
    let pocket = tray.pocket();
    if pocket.paths.is_empty() {
        return row()
            .w_full()
            .h(84.0)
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
                    hint(t("Tray clears when you quit or switch workspaces."))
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
    for (i, path) in pocket.paths.iter().enumerate() {
        queue = queue.child(card(tray, i, path));
    }
    row()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(10.0)
        .center_y()
        .child(col().grow(1.0).min_w(0.0).h_full().justify_center().child(queue))
        .child(divider())
        .child(
            col()
                .w(172.0)
                .gap(8.0)
                .transition(rune::Transition::offset(16.0, 0.0).combined(rune::Transition::opacity()))
                .child(
                    row()
                        .w_full()
                        .gap(4.0)
                        .child(
                            quiet("Drag all")
                                .grow(1.0)
                                .drag_out(|s: &App| drag(s, None))
                                .key("tray-drag-all"),
                        )
                        .child(
                            quiet("Save")
                                .grow(1.0)
                                .label(t("Save to Files"))
                                .on_press(navigate(Page::Projects))
                                .key("tray-save"),
                        ),
                )
                .child(
                    action(t("Attach to task"))
                        .w_full()
                        .on_press(navigate(Page::Tasks))
                        .key("tray-attach"),
                ),
        )
}

fn pockets(tray: &Tray) -> El {
    let mut list = col().w_full();
    for (i, pocket) in tray.snapshot.pockets.iter().enumerate() {
        if matches!(tray.page, Page::Move(_)) && i == tray.selected {
            continue;
        }
        let mut line = row().w_full().h(38.0).gap(8.0).center_y().child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .h(32.0)
                .gap(7.0)
                .center_y()
                .hover_fill(ink(0.07))
                .child(icon(&ui::POCKET, 15.0).color(ink(0.75)))
                .child(title_of(&pocket.name))
                .child(hint(pocket.paths.len().to_string()))
                .role("button")
                .focusable(true)
                .press_on_return()
                .label(pocket.name.clone())
                .on_press(move |s: &mut App| {
                    let tray = &mut s.island.tray;
                    if let Page::Move(file) = tray.page {
                        tray.change(|shelf, from| {
                            shelf.transfer(from, i, file);
                            Ok(i)
                        });
                    } else {
                        tray.selected = i;
                        tray.show(Page::Files);
                    }
                })
                .key(format!("tray-choose-{i}")),
        );
        if i != 0 && tray.page == Page::Pockets {
            line = line
                .child(
                    tool(&ui::PENCIL, t("Rename").into())
                        .on_press(move |s: &mut App| {
                            let tray = &mut s.island.tray;
                            tray.selected = i;
                            tray.show(Page::Rename);
                            tray.field = TextEdit::new(&tray.pocket().name);
                        })
                        .key(format!("tray-rename-{i}")),
                )
                .child(
                    tool(&ui::TRASH, t("Remove pocket").into())
                        .on_press(move |s: &mut App| {
                            s.island.tray.selected = i;
                            s.island.tray.show(Page::Delete);
                        })
                        .key(format!("tray-delete-{i}")),
                );
        }
        list = list.child(line);
    }
    if matches!(tray.page, Page::Move(_)) && tray.snapshot.pockets.len() == 1 {
        return hint(t("Use + to create a pocket first."));
    }
    scroll(list)
}

fn name_form(tray: &Tray, k: &Kit) -> El {
    let label = if tray.page == Page::Rename {
        "Rename"
    } else {
        "New pocket"
    };
    row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            el().grow(1.0).min_w(0.0).child(boxed(
                &ui::POCKET,
                TextInput::new(&tray.field)
                    .placeholder(t("Pocket name"))
                    .on_edit(|s: &mut App| &mut s.island.tray.field),
                k,
                38.0,
            )),
        )
        .child(
            action(t(label))
                .on_press(|s: &mut App| {
                    let tray = &mut s.island.tray;
                    let name = tray.field.text.trim().to_owned();
                    let rename = tray.page == Page::Rename;
                    tray.change(|shelf, index| {
                        if !rename {
                            return shelf.create(&name);
                        }
                        shelf.check_name(&name, Some(index))?;
                        shelf.pockets[index].name = name;
                        Ok(index)
                    });
                })
                .key("tray-name-save"),
        )
}

fn save(s: &mut App, dest: Destination, tx: &mut Tx) {
    let tray = &mut s.island.tray;
    if tray.sync() {
        tray.say("Tray changed. Try again.");
        return;
    }
    let paths = tray.pocket().paths.clone();
    import(s, dest, paths, tx);
}

fn projects(s: &App) -> El {
    let mut list = col()
        .w_full()
        .gap(6.0)
        .child(heading(t("Save to Files")))
        .child(
            quiet("Files")
                .on_press_tx(|s: &mut App, tx| save(s, Destination::Files(None), tx))
                .key("tray-general"),
        );
    for project in s.store.projects.iter().filter(|p| p.status != "archived") {
        let id = project.id;
        list = list.child(
            row()
                .w_full()
                .h(32.0)
                .hover_fill(ink(0.07))
                .center_y()
                .child(title_of(&project.name))
                .role("button")
                .focusable(true)
                .press_on_return()
                .label(project.name.clone())
                .on_press_tx(move |s: &mut App, tx| save(s, Destination::Files(Some(id)), tx))
                .key(format!("tray-project-{id}")),
        );
    }
    scroll(list)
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
    let count = s.island.tray.pocket().paths.len();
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
