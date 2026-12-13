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
    let clip = tray.page == Page::Clipboard;
    let mut left = col().w(192.0).gap(9.0).child(
        row()
            .w_full()
            .gap(4.0)
            .child(
                segment(t("Files"), !clip)
                    .on_press(navigate(Page::Files))
                    .key("tray-files"),
            )
            .child(
                segment(t("Clipboard"), clip)
                    .on_press_tx(clipboard::refresh)
                    .key("tray-clipboard"),
            ),
    );
    let pocket = tray.pocket();
    if clip {
        left = left.child(
            row()
                .w_full()
                .gap(4.0)
                .center_y()
                .child(
                    el().grow(1.0)
                        .min_w(0.0)
                        .child(field(tray, "Search text…", k)),
                )
                .child(
                    tool(&ui::REFRESH, t("Refresh").into())
                        .on_press_tx(clipboard::refresh)
                        .key("tray-refresh"),
                ),
        );
    } else {
        left = left.child(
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
                        .child(title_of(&pocket.name))
                        .child(hint(pocket.paths.len().to_string()))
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
    }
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
    } else if tray.pending.is_some() && !clip {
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
            Page::Clipboard => clipboard::view(tray),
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

fn files(tray: &Tray) -> El {
    let pocket = tray.pocket();
    if pocket.paths.is_empty() {
        return row()
            .gap(16.0)
            .center_y()
            .child(icon(&ui::TRAY_DROP, 28.0).color(ui::rgb(AMBER)))
            .child(
                col().gap(7.0).child(heading(t("Drop files here"))).child(
                    hint(t("Tray clears when you quit or switch workspaces."))
                        .max_w(348.0)
                        .wrap(),
                ),
            );
    }
    let mut list = col().w_full();
    for (i, path) in pocket.paths.iter().enumerate() {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let parent = path
            .parent()
            .and_then(|p| p.file_name())
            .unwrap_or_default()
            .to_string_lossy();
        list = list.child(
            row()
                .w_full()
                .h(40.0)
                .gap(4.0)
                .center_y()
                .child(
                    row()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(6.0)
                        .center_y()
                        .radius(6.0)
                        .hover_fill(ink(0.065))
                        .child(icon(&ui::GRIP, 14.0).color(ink(0.56)))
                        .child(icon(&ui::NOTES, 16.0).color(ink(0.85)))
                        .child(
                            col()
                                .grow(1.0)
                                .min_w(0.0)
                                .child(
                                    text(name.to_string())
                                        .font(face(13.0, 620.0))
                                        .color(ink(0.98))
                                        .truncate(),
                                )
                                .child(if tray.missing.contains(path) {
                                    hint(t("File missing")).color(ui::rgb(AMBER))
                                } else {
                                    hint(parent.to_string()).truncate()
                                }),
                        )
                        .label(path.display().to_string())
                        .drag_out(move |s: &App| drag(s, Some(i))),
                )
                .child(
                    tool(&ui::MOVE_FILE, t("Move to pocket").into())
                        .on_press(navigate(Page::Move(i)))
                        .key(format!("tray-move-{i}")),
                )
                .child(
                    tool(&ui::CLOSE, t("Remove from tray").into())
                        .on_press(move |s: &mut App| {
                            s.island.tray.change(|shelf, index| {
                                shelf.pockets[index].paths.remove(i);
                                Ok(index)
                            })
                        })
                        .key(format!("tray-remove-{i}")),
                )
                .key(format!("tray-item-{i}")),
        );
    }
    row()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(10.0)
        .center_y()
        .child(col().grow(1.0).min_w(0.0).h_full().child(scroll(list)))
        .child(divider())
        .child(
            col()
                .w(172.0)
                .gap(8.0)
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
