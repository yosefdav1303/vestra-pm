//! Templates: page structures, plus projects and sprints that start with tasks.

use rune::{El, col, el, row, spacer, text};
use rune_kit::{Dialog, Kit};

use super::library::{TEMPLATES, new_note};
use super::parts::{Look, btn, face, segment, segments, title};
use super::templates_mine::{self as mine, Mine};
use crate::i18n::t;
use crate::illus::{self, Shape};
use crate::ui;
use crate::{App, Page};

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

/// The drawing and colour of a built-in page template, in the order they are listed.
const PAGE_LOOKS: [(Shape, usize); 6] = [
    (Shape::Sheets, 4),
    (Shape::Card, 2),
    (Shape::Board, 5),
    (Shape::Steps, 0),
    (Shape::Drawer, 1),
    (Shape::Bars, 3),
];
const WORK_LOOKS: [(Shape, usize); 4] = [
    (Shape::Bars, 0),
    (Shape::Board, 2),
    (Shape::Steps, 1),
    (Shape::Cube, 3),
];

/// A template as the grid and the panel beside it show it: a page, a project or a sprint.
struct Item {
    id: String,
    look: (Shape, usize),
    name: String,
    about: String,
    kind: Kind,
}

enum Kind {
    Page { page: PageCard, mine: bool },
    Work(usize),
}

impl Item {
    fn badge(&self) -> (String, Option<rune::Color>) {
        match &self.kind {
            Kind::Page { mine: true, .. } => (t("Mine").to_owned(), None),
            Kind::Page { .. } => (t("Page").to_owned(), None),
            Kind::Work(index) if WORK[*index].project => {
                (t("Project").to_owned(), Some(ui::rgb("#6bbfe8")))
            }
            Kind::Work(_) => ("Sprint".to_owned(), Some(ui::rgb("#6bbfe8"))),
        }
    }

    fn size(&self) -> String {
        match &self.kind {
            Kind::Page { .. } => format!("1 {}", t("page")),
            Kind::Work(index) => format!("{} {}", WORK[*index].tasks.len(), t("tasks")),
        }
    }
}

/// What a page template writes.
struct PageCard {
    folder: String,
    tags: String,
    body: String,
}

fn items(saved: Vec<Mine>) -> Vec<Item> {
    let work = WORK.iter().enumerate().map(|(index, work)| Item {
        id: format!("work-{index}"),
        look: WORK_LOOKS[index],
        name: t(work.name).to_owned(),
        about: t(work.about).to_owned(),
        kind: Kind::Work(index),
    });
    let pages =
        TEMPLATES
            .into_iter()
            .enumerate()
            .map(|(index, (name, about, folder, tags, body))| Item {
                id: format!("builtin-{index}"),
                look: PAGE_LOOKS[index % PAGE_LOOKS.len()],
                name: t(name).to_owned(),
                about: t(about).to_owned(),
                kind: Kind::Page {
                    page: PageCard {
                        folder: folder.to_owned(),
                        tags: tags.to_owned(),
                        body: body.to_owned(),
                    },
                    mine: false,
                },
            });
    let mine = saved.into_iter().enumerate().map(|(index, item)| Item {
        id: item.id,
        look: (Shape::Drawer, index),
        name: item.name,
        about: item.about,
        kind: Kind::Page {
            page: PageCard {
                folder: item.folder,
                tags: item.tags,
                body: item.body,
            },
            mine: true,
        },
    });
    work.chain(pages).chain(mine).collect()
}

fn start(s: &mut App, id: &str) {
    let Some(item) = items(mine::load(s)).into_iter().find(|item| item.id == id) else {
        return;
    };
    s.lib.preview = None;
    match item.kind {
        Kind::Work(index) => apply(s, index),
        Kind::Page { page, .. } => {
            new_note(s, &item.name, &page.folder, &page.tags, &page.body);
        }
    }
}

fn card(item: &Item, on: bool, k: &Kit) -> El {
    let (words, tone) = item.badge();
    let (see, pick) = (item.id.clone(), item.id.clone());
    let mut made = ui::bezel(k)
        .key(format!("tpl-{}", item.id))
        .grow(1.0)
        .w(0.0)
        .role("button")
        .label(item.name.clone())
        .focusable(true)
        .press_on_return()
        .on_press(move |s: &mut App| s.lib.preview = Some(see.clone()))
        .child(
            illus::stage(item.look.0, ui::tone(item.look.1), 112.0, k).child(
                row()
                    .w_full()
                    .px(8.0)
                    .absolute(0.0, 8.0)
                    .child(spacer())
                    .child(ui::pill(words, tone, k)),
            ),
        )
        .child(
            col()
                .w_full()
                .px(10.0)
                .pt(10.0)
                .pb(6.0)
                .child(
                    text(item.name.clone())
                        .font(ui::display(14.0, 500.0).lh(20.0))
                        .color(k.c.text_base)
                        .truncate()
                        .w_full(),
                )
                .child(
                    text(item.about.clone())
                        .font(face(12.0, 400.0).lh(17.0))
                        .color(k.c.text_muted)
                        .truncate()
                        .w_full(),
                )
                .child(
                    row()
                        .w_full()
                        .pt(8.0)
                        .center_y()
                        .child(
                            text(item.size())
                                .font(face(12.0, 400.0))
                                .color(k.c.text_faint),
                        )
                        .child(spacer())
                        .child(
                            btn(None, t("Use"), Look::Outline, true, k)
                                .key(format!("use-{}", item.id))
                                .on_press(move |s: &mut App| start(s, &pick)),
                        ),
                ),
        );
    if on {
        made = made.border(1.0, k.c.text_base);
    }
    made
}

/// What the template makes: its tasks, or its page as written.
fn contents(item: &Item, k: &Kit) -> El {
    let c = &k.c;
    match &item.kind {
        Kind::Work(index) => {
            let work = &WORK[*index];
            let mut table = ui::bezel(k).w_full().child(
                ui::table_head(k)
                    .w_full()
                    .h(32.0)
                    .px(12.0)
                    .center_y()
                    .child(text(t("Task")).font(face(12.0, 400.0)).color(c.text_muted))
                    .child(spacer())
                    .child(
                        text(t("Priority"))
                            .font(face(12.0, 400.0))
                            .color(c.text_muted),
                    ),
            );
            for (index, (name, priority)) in work.tasks.iter().enumerate() {
                table = table.child(
                    ui::line(index == 0, 40.0, k)
                        .child(
                            text(t(name))
                                .font(face(13.0, 500.0))
                                .color(c.text_base)
                                .truncate()
                                .grow(1.0)
                                .w(0.0),
                        )
                        .child(
                            text(ui::priority_label(priority))
                                .font(face(12.0, 400.0))
                                .color(c.text_muted),
                        ),
                );
            }
            table
        }
        Kind::Page { page, .. } => ui::inset(k).w_full().padding(14.0).child(
            text(if page.body.is_empty() {
                t("Empty template.").to_owned()
            } else {
                page.body.clone()
            })
            .font(face(13.0, 400.0).lh(20.0))
            .color(c.text_base)
            .w_full()
            .wrap(),
        ),
    }
}

/// One line on where the template comes from and what it covers.
fn origin(item: &Item) -> String {
    match &item.kind {
        Kind::Work(index) => format!(
            "{}, {} {} {} {}",
            t("Built in"),
            WORK[*index].tasks.len(),
            t("tasks over"),
            WORK[*index].days,
            t("days")
        ),
        Kind::Page { page, mine } => format!(
            "{}, {} {}",
            if *mine { t("Yours") } else { t("Built in") },
            t("goes to"),
            page.folder
        ),
    }
}

fn panel(item: &Item, k: &Kit) -> El {
    let (pick, gone) = (item.id.clone(), item.id.clone());
    let mut foot = row().w_full().gap(8.0).center_y();
    if matches!(item.kind, Kind::Page { mine: true, .. }) {
        foot = foot.child(
            btn(Some(&ui::TRASH), t("Delete"), Look::Outline, false, k)
                .key("preview-delete")
                .label(format!("{} {}", t("Delete template"), item.name))
                .on_press(move |s: &mut App| {
                    super::notes_tools::ask_delete(
                        s,
                        super::notes_tools::PendingDelete::Template(gone.clone()),
                    );
                }),
        );
    }
    foot = foot.child(spacer()).child(
        btn(None, t("Use template"), Look::Primary, false, k)
            .key("preview-use")
            .on_press(move |s: &mut App| start(s, &pick)),
    );
    col()
        .key("tpl-panel")
        .w(378.0)
        .h_full()
        .padding(20.0)
        .gap(16.0)
        .fill(ui::side())
        .border_sides([0.0, 0.0, 0.0, 1.0], k.c.border_muted)
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .gap(16.0)
                .scroll(rune::ScrollSpec::default())
                .child(illus::stage(item.look.0, ui::tone(item.look.1), 166.0, k))
                .child(
                    col()
                        .w_full()
                        .gap(2.0)
                        .child(
                            text(item.name.clone())
                                .font(ui::display(17.0, 500.0))
                                .color(k.c.text_base),
                        )
                        .child(
                            text(origin(item))
                                .font(face(13.0, 400.0))
                                .color(k.c.text_muted),
                        ),
                )
                .child(contents(item, k)),
        )
        .child(foot)
}

pub fn templates(s: &App, k: &Kit, room: f32, layer: &mut Vec<El>) -> El {
    let on = s.lib.tpl_tab;
    let list = items(mine::load(s));
    let wide = room >= 1080.0;
    let head = row()
        .w_full()
        .center_y()
        .child(title(
            "Templates",
            t("Start a page or project from a ready structure"),
            k,
        ))
        .child(spacer())
        .child(mine::head(s, k, layer));
    let mut strip = segments(k);
    for (index, name) in [
        (0, t("All")),
        (3, t("Projects and sprints")),
        (1, t("Pages")),
        (2, t("Mine")),
    ] {
        strip = strip.child(
            segment(name, on == index, k)
                .key(format!("tpl-tab-{index}"))
                .on_press(move |s: &mut App| s.lib.tpl_tab = index),
        );
    }
    let shown: Vec<&Item> = list
        .iter()
        .filter(|item| match on {
            1 => matches!(item.kind, Kind::Page { mine: false, .. }),
            2 => matches!(item.kind, Kind::Page { mine: true, .. }),
            3 => matches!(item.kind, Kind::Work(_)),
            _ => true,
        })
        .collect();
    let asked = s
        .lib
        .preview
        .as_ref()
        .and_then(|id| shown.iter().find(|item| &item.id == id))
        .copied();
    let current = asked.or(if wide { shown.first().copied() } else { None });
    let mut grid = col().w_full().gap(12.0);
    if shown.is_empty() {
        grid = grid.child(
            text(t(
                "You have no templates of your own yet. Save a page as a template with the button at the top right.",
            ))
            .font(face(13.0, 400.0))
            .color(k.c.text_muted)
            .w_full()
            .wrap(),
        );
    }
    for chunk in shown.chunks(3) {
        let mut line = row().w_full().gap(12.0);
        for index in 0..3 {
            line = line.child(match chunk.get(index) {
                Some(item) => card(
                    item,
                    wide && current.is_some_and(|picked| picked.id == item.id),
                    k,
                ),
                None => el().grow(1.0).w(0.0).padding(4.0),
            });
        }
        grid = grid.child(line);
    }
    if !wide && let Some(item) = asked {
        let pick = item.id.clone();
        Dialog::new("template-preview", item.name.clone())
            .width(520.0)
            .fit()
            .open(true)
            .on_close(|s: &mut App| s.lib.preview = None)
            .child(
                col()
                    .w_full()
                    .gap(12.0)
                    .child(
                        text(origin(item))
                            .font(face(13.0, 400.0))
                            .color(k.c.text_muted),
                    )
                    .child(contents(item, k))
                    .child(
                        row().w_full().child(spacer()).child(
                            btn(None, t("Use template"), Look::Primary, false, k)
                                .key("preview-use")
                                .on_press(move |s: &mut App| start(s, &pick)),
                        ),
                    ),
            )
            .build(k, layer);
    }
    let mut main = col()
        .grow(1.0)
        .w(0.0)
        .h_full()
        .px(28.0)
        .py(22.0)
        .gap(16.0)
        .scroll(rune::ScrollSpec::default());
    if let Some(error) = &s.store.error {
        main = main.child(
            text(error.clone())
                .font(face(13.0, 400.0))
                .color(k.c.danger.fg)
                .wrap(),
        );
    }
    let main = main
        .child(head)
        .child(row().w_full().child(strip))
        .child(grid);
    let mut page = row().key("page").w_full().h_full().child(main);
    if wide && let Some(item) = current {
        page = page.child(panel(item, k));
    }
    page
}
