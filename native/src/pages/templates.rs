//! Templates: page structures, plus projects and sprints that start with tasks.

use rune::{El, Icon, col, el, row, spacer, text};
use rune_kit::{Dialog, Kit};

use super::library::{TEMPLATES, new_note};
use super::parts::{Look, btn, face, page_icon, square_chip, tab, tabs, title};
use super::templates_mine::{self as mine, Mine};
use crate::i18n::t;
use crate::{App, Page, ui};

const PAGE_ICONS: [&Icon; 6] = [
    &ui::USERS,
    &ui::CALENDAR_CHECK,
    &ui::BOOK,
    &ui::RESET,
    &ui::FLASK,
    &ui::LIST_CHECKS,
];

struct Work {
    project: bool,
    name: &'static str,
    about: &'static str,
    goal: &'static str,
    days: i64,
    tasks: &'static [(&'static str, &'static str)],
}

/// The same four the desktop app ships in `work-templates.ts`.
const WORK: [Work; 4] = [
    Work {
        project: true,
        name: "Product launch",
        about: "From scope to release day, with a first sprint ready to run.",
        goal: "Ship the first public version",
        days: 14,
        tasks: &[
            ("Write the launch scope", "high"),
            ("List release blockers", "high"),
            ("Prepare release notes", "medium"),
            ("Test the install on a clean machine", "medium"),
            ("Announce the release", "low"),
        ],
    },
    Work {
        project: true,
        name: "Client project",
        about: "Kickoff, deliverables, review rounds, and handover.",
        goal: "Deliver the first milestone",
        days: 14,
        tasks: &[
            ("Hold the kickoff call", "high"),
            ("Agree on deliverables and dates", "high"),
            ("Send the first draft", "medium"),
            ("Collect review feedback", "medium"),
            ("Hand over files and close out", "low"),
        ],
    },
    Work {
        project: false,
        name: "Two-week sprint",
        about: "Planning, mid-sprint check, demo, and retro over 14 days.",
        goal: "Finish the committed backlog items",
        days: 14,
        tasks: &[
            ("Sprint planning", "high"),
            ("Mid-sprint check", "medium"),
            ("Sprint demo", "medium"),
            ("Sprint retro", "low"),
        ],
    },
    Work {
        project: false,
        name: "Bug bash week",
        about: "One week to triage, fix, and verify open bugs.",
        goal: "Close the open bug list",
        days: 7,
        tasks: &[
            ("Triage the open bugs", "high"),
            ("Fix the high-priority bugs", "high"),
            ("Verify the fixes", "medium"),
            ("Note what caused the bugs", "low"),
        ],
    },
];

/// A project template makes the project and its first sprint; a sprint template
/// makes only the sprint. The starting tasks go into that sprint.
fn apply(s: &mut App, index: usize) {
    let work = &WORK[index];
    let name = t(work.name);
    let made = s.store.write(|connection| {
        let project = if work.project {
            Some(
                vestra_core::create_project(connection, name.into(), t(work.about).into(), None)?
                    .id,
            )
        } else {
            None
        };
        let sprint_name = if work.project {
            format!("{name}: sprint 1")
        } else {
            name.to_owned()
        };
        let sprint =
            vestra_core::create_sprint(connection, sprint_name, t(work.goal).into(), project)?;
        let start = ui::today()
            .and_hms_opt(0, 0, 0)
            .and_then(|at| at.and_local_timezone(chrono::Local).single())
            .map_or(0, |at| at.timestamp());
        vestra_core::set_sprint_dates(
            connection,
            sprint.id,
            Some(start),
            Some(start + work.days * 86400),
        )?;
        for (task, priority) in work.tasks {
            vestra_core::create_task(
                connection,
                t(task).into(),
                String::new(),
                (*priority).into(),
                project,
                Some(sprint.id),
            )?;
        }
        Ok(project.is_some())
    });
    match made {
        Some(true) => s.page = Page::Projects,
        Some(false) => s.page = Page::Scrum,
        None => {}
    }
}

/// A miniature of the template: one bar per line of its body.
fn thumb(body: &str, k: &Kit) -> El {
    let tint = k.c.text_base;
    let mut lines = col().w_full().gap(7.0);
    for line in body.lines().filter(|line| !line.trim().is_empty()).take(6) {
        let bar = |share: f32, height: f32, alpha: f32| {
            el().w(92.0 * share)
                .h(height)
                .radius(3.0)
                .fill(tint.alpha(alpha))
        };
        lines = lines.child(if line.starts_with('#') {
            bar(0.55, 7.0, 0.55)
        } else if line.starts_with("- [") || line.starts_with('[') {
            row()
                .w_full()
                .gap(5.0)
                .center_y()
                .child(
                    el().size(7.0, 7.0)
                        .radius(2.0)
                        .border(1.0, tint.alpha(0.35)),
                )
                .child(bar(0.86, 4.0, 0.16))
        } else if line.starts_with('>') {
            el().w(92.0)
                .h(14.0)
                .fill(tint.alpha(0.05))
                .border_sides([0.0, 0.0, 0.0, 2.0], tint.alpha(0.35))
        } else {
            bar(1.0, 4.0, 0.16)
        });
    }
    lines
}

fn work_thumb(count: usize, k: &Kit) -> El {
    let tint = k.c.text_base;
    let mut lines = col().w_full().gap(7.0);
    for index in 0..count.min(5) {
        lines = lines.child(
            row()
                .w_full()
                .gap(5.0)
                .center_y()
                .child(
                    el().size(7.0, 7.0)
                        .radius(2.0)
                        .border(1.0, tint.alpha(0.45)),
                )
                .child(
                    el().w(if index % 2 == 0 { 80.0 } else { 52.0 })
                        .h(4.0)
                        .radius(2.0)
                        .fill(tint.alpha(0.22)),
                ),
        );
    }
    lines
}

fn card(
    key: String,
    glyph: &'static Icon,
    name: &str,
    kind: &str,
    about: &str,
    art: El,
    actions: El,
    k: &Kit,
) -> El {
    row()
        .key(key)
        .grow(1.0)
        .w(0.0)
        .h(118.0)
        .radius(12.0)
        .clip_rounded(12.0)
        .fill(k.c.layer_01)
        .border(1.0, k.c.border_muted)
        .child(
            col()
                .w(120.0)
                .h_full()
                .padding(14.0)
                .center_y()
                .fill(k.c.text_base.alpha(0.03))
                .border_sides([0.0, 1.0, 0.0, 0.0], k.c.border_muted)
                .child(art),
        )
        .child(
            col()
                .grow(1.0)
                .w(0.0)
                .h_full()
                .px(14.0)
                .py(12.0)
                .gap(4.0)
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .center_y()
                        .child(page_icon(glyph, k))
                        .child(
                            text(name.to_owned())
                                .font(ui::display(13.5, 800.0))
                                .color(k.c.text_base)
                                .truncate()
                                .grow(1.0)
                                .w(0.0),
                        )
                        .child(square_chip(kind.to_owned(), k)),
                )
                .child(
                    text(about.to_owned())
                        .font(face(12.0, 400.0).lh(17.0))
                        .color(k.c.text_muted)
                        .w_full()
                        .wrap()
                        .max_lines(2),
                )
                .child(spacer())
                .child(actions),
        )
}

/// A page template as the grid shows it, built in or saved.
struct PageCard {
    id: String,
    glyph: &'static Icon,
    name: String,
    about: String,
    folder: String,
    tags: String,
    body: String,
    mine: bool,
}

fn pages(saved: Vec<Mine>, builtin: bool, own: bool) -> Vec<PageCard> {
    let mut list = Vec::new();
    if own {
        list.extend(saved.into_iter().map(|item| PageCard {
            id: item.id,
            glyph: &ui::NOTES,
            name: item.name,
            about: item.about,
            folder: item.folder,
            tags: item.tags,
            body: item.body,
            mine: true,
        }));
    }
    if builtin {
        for (index, (name, about, folder, tags, body)) in TEMPLATES.into_iter().enumerate() {
            list.push(PageCard {
                id: format!("builtin-{index}"),
                glyph: PAGE_ICONS[index],
                name: t(name).to_owned(),
                about: t(about).to_owned(),
                folder: folder.to_owned(),
                tags: tags.to_owned(),
                body: body.to_owned(),
                mine: false,
            });
        }
    }
    list
}

fn use_page(s: &mut App, id: &str) {
    let Some(page) = pages(mine::load(s), true, true)
        .into_iter()
        .find(|page| page.id == id)
    else {
        return;
    };
    s.lib.preview = None;
    new_note(s, &page.name, &page.folder, &page.tags, &page.body);
}

pub fn templates(s: &App, k: &Kit, body: El, layer: &mut Vec<El>) -> El {
    let on = s.lib.tpl_tab;
    let saved = mine::load(s);
    let own = saved.len();
    let head = row()
        .w_full()
        .center_y()
        .child(title(
            "Templates",
            t("Start a page from a ready-made structure"),
            k,
        ))
        .child(spacer())
        .child(mine::head(s, k, layer));
    let mut strip = tabs(k);
    for (index, (name, count)) in [
        (t("All"), own + TEMPLATES.len() + WORK.len()),
        (t("Built-in"), TEMPLATES.len()),
        (t("Mine"), own),
        (t("Projects and sprints"), WORK.len()),
    ]
    .into_iter()
    .enumerate()
    {
        strip = strip.child(
            tab(name, count, on == index, k)
                .key(format!("tpl-tab-{index}"))
                .on_press(move |s: &mut App| s.lib.tpl_tab = index),
        );
    }
    let shown = pages(saved, on < 2, on == 0 || on == 2);
    let mut cards = Vec::new();
    for page in &shown {
        let (id, see, gone) = (page.id.clone(), page.id.clone(), page.id.clone());
        let mut actions = row()
            .w_full()
            .gap(8.0)
            .center_y()
            .child(
                btn(None, t("Use"), Look::Outline, true, k)
                    .key(format!("use-{}", page.id))
                    .on_press(move |s: &mut App| use_page(s, &id)),
            )
            .child(
                btn(None, t("Preview"), Look::Ghost, true, k)
                    .key(format!("preview-{}", page.id))
                    .on_press(move |s: &mut App| s.lib.preview = Some(see.clone())),
            );
        if page.mine {
            actions = actions.child(spacer()).child(
                btn(Some(&ui::TRASH), "", Look::Ghost, true, k)
                    .key(format!("delete-{}", page.id))
                    .label(format!("{} {}", t("Delete template"), page.name))
                    .on_press(move |s: &mut App| mine::remove(s, &gone)),
            );
        }
        cards.push(card(
            format!("tpl-{}", page.id),
            page.glyph,
            &page.name,
            &page.folder,
            &page.about,
            thumb(&page.body, k),
            actions,
            k,
        ));
    }
    if on == 0 || on == 3 {
        for (index, work) in WORK.iter().enumerate() {
            let count = work.tasks.len();
            let actions = row()
                .gap(8.0)
                .center_y()
                .child(
                    btn(None, t("Use"), Look::Outline, true, k)
                        .key(format!("use-{}", work.name))
                        .on_press(move |s: &mut App| apply(s, index)),
                )
                .child(
                    text(format!("{count} {}", t("tasks")))
                        .font(face(11.5, 400.0))
                        .color(k.c.text_faint),
                );
            cards.push(card(
                format!("tpl-{}", work.name),
                if work.project {
                    &ui::KANBAN
                } else {
                    &ui::TIMER
                },
                t(work.name),
                if work.project { "Project" } else { "Sprint" },
                t(work.about),
                work_thumb(count, k),
                actions,
                k,
            ));
        }
    }
    let mut grid = col().w_full().gap(12.0);
    if on == 2 && own == 0 {
        grid = grid.child(
            text(t(
                "You have no templates of your own yet. Save a page as a template with the button at the top right.",
            ))
                .font(face(12.5, 400.0))
                .color(k.c.text_muted),
        );
    }
    let mut cards = cards.into_iter().peekable();
    while cards.peek().is_some() {
        let mut line = row().w_full().gap(12.0);
        for _ in 0..3 {
            line = line.child(cards.next().unwrap_or_else(|| el().grow(1.0).w(0.0)));
        }
        grid = grid.child(line);
    }
    if let Some(page) = s.lib.preview.as_ref().and_then(|id| {
        pages(mine::load(s), true, true)
            .into_iter()
            .find(|page| &page.id == id)
    }) {
        let (name, about, folder, text_body, id) =
            (page.name, page.about, page.folder, page.body, page.id);
        Dialog::new("template-preview", name)
            .width(520.0)
            .fit()
            .open(true)
            .on_close(|s: &mut App| s.lib.preview = None)
            .child(
                col()
                    .w_full()
                    .gap(10.0)
                    .child(
                        row()
                            .gap(8.0)
                            .center_y()
                            .child(square_chip(folder, k))
                            .child(text(about).font(face(12.5, 400.0)).color(k.c.text_muted)),
                    )
                    .child(
                        el().w_full()
                            .padding(12.0)
                            .radius(8.0)
                            .fill(k.c.layer_02)
                            .child(
                                text(if text_body.is_empty() {
                                    t("Empty template.").to_owned()
                                } else {
                                    text_body
                                })
                                .font(face(12.0, 400.0).lh(18.0))
                                .color(k.c.text_base)
                                .w_full()
                                .wrap(),
                            ),
                    )
                    .child(
                        row().w_full().child(spacer()).child(
                            btn(None, t("Use template"), Look::Primary, false, k)
                                .key("preview-use")
                                .on_press(move |s: &mut App| use_page(s, &id)),
                        ),
                    ),
            )
            .build(k, layer);
    }
    body.gap(14.0).child(head).child(strip).child(grid)
}
