//! Settings that reach outside the workspace database: where the workspace lives,
//! starting with Windows, and app updates.

use rune::{El, Tx, col, el, row, text};
use rune_kit::Kit;

use super::parts::{Look, btn, face};
use super::settings::{board, chip, head, line, muted, open_folder, root, schema, toggle};
use crate::i18n::t;
use crate::update::State;
use crate::{App, ui};

const OK: &str = "#4ade80";

fn green(words: &str, k: &Kit) -> El {
    ui::pill(words.to_owned(), Some(ui::rgb(OK)), k)
}

fn relocate(s: &mut App, target: Option<std::path::PathBuf>) {
    // A running or paused session holds a task of the old workspace.
    if s.timer.running.is_some() || s.timer.paused.is_some() {
        s.store.error = Some(t("Stop the focus timer before changing the location").to_owned());
        return;
    }
    if !super::leave_note(s) || !super::commit_editing(s) {
        return;
    }
    match s.store.move_to(target.as_deref()) {
        Ok(adopted) => {
            s.timer.task = None;
            let canvas = s.store.canvases.last().map_or(1, |canvas| canvas.id);
            s.store.canvas = canvas;
            s.store.reload();
            super::show_canvas(s, canvas);
            s.tasks = super::TaskView { hidden: std::mem::take(&mut s.tasks.hidden), ..Default::default() };
            s.edits = Default::default();
            s.project_filter = None;
            s.projects = Default::default();
            s.scrum = Default::default();
            s.sprint = None;
            s.nv.extract = None;
            s.cal = Default::default();
            s.month = s.cal.selected;
            s.day = Default::default();
            s.detail = None;
            if adopted {
                super::notes::close_note(s);
                // A city draft belongs to the workspace where it was typed.
                s.set.city = rune::TextEdit::new(super::settings::saved(s, super::notch::CITY, ""));
            }
            super::bot_view::load(s);
            super::load_chats(s);
            super::settings_ai::read_choice(s);
            s.set.said = Some(format!(
                "{} {}",
                t(if adopted {
                    "Now using the workspace already in"
                } else {
                    "Workspace copied to"
                }),
                root(s)
            ));
            super::focus::wake_windows();
        }
        Err(error) => s.store.error = Some(t(&error).to_owned()),
    }
}

fn choose_location(_: &mut App, tx: &mut Tx) {
    tx.open_folder(
        rune::FileDialogOptions::new(),
        |s: &mut App, picked: rune::FileDialogResult, _: &mut Tx| match picked {
            Ok(Some(folder)) => relocate(s, Some(folder)),
            Ok(None) => {}
            Err(error) => s.store.error = Some(error.0),
        },
    );
}

pub(super) fn workspace(s: &App, k: &Kit) -> El {
    let database = s.store.root.as_ref().map_or_else(
        || "–".to_owned(),
        |root| vestra_core::display_path(&vestra_core::database_path(root)),
    );
    let folders = ["Notes", "Projects", "Files", "Exports"]
        .iter()
        .fold(row().gap(6.0).pt(14.0), |line, name| {
            line.child(chip(name, false, k))
        });
    let provider = if s.store.setting("provider.kind").is_some() {
        green(t("yes"), k)
    } else {
        chip(t("not yet"), false, k)
    };
    let mut actions = row()
        .w_full()
        .flex_wrap()
        .gap(8.0)
        .pt(14.0)
        .child(
            btn(None, t("Open folder"), Look::Outline, false, k)
                .key("set-open-root")
                .on_press(|s: &mut App| open_folder(s, "")),
        )
        .child(
            btn(None, t("Open Exports"), Look::Outline, false, k)
                .key("set-open-exports")
                .on_press(|s: &mut App| open_folder(s, "Exports")),
        )
        .child(
            btn(None, t("Change location…"), Look::Outline, false, k)
                .key("set-move")
                .on_press_tx(choose_location),
        );
    if s.store.custom_root() {
        actions = actions.child(
            btn(None, t("Use default folder"), Look::Outline, false, k)
                .key("set-move-default")
                .on_press(|s: &mut App| relocate(s, None)),
        );
    }
    let lines = col()
        .child(line("Root", "", Some(muted(root(s), k)), k))
        .child(line("Database", "", Some(muted(database, k)), k))
        .child(line(
            t("SQLite schema"),
            "",
            Some(chip(&schema(s), false, k)),
            k,
        ))
        .child(line(t("AI provider saved"), "", Some(provider), k));
    let mut page = col()
        .w_full()
        .child(head(
            "Workspace",
            &format!(
                "{} {}",
                t("All data is stored locally in this folder."),
                t(
                    "Changing the location copies your notes, files, and database to the new folder. The old folder is kept as a backup."
                )
            ),
            k,
        ))
        .child(board(lines, k))
        .child(actions)
        .child(folders);
    if let Some(said) = &s.set.said {
        page = page.child(
            col().w_full().pt(12.0).child(
                text(said.clone())
                    .font(face(12.0, 500.0))
                    .color(ui::rgb(OK))
                    .wrap(),
            ),
        );
    }
    if let Some(error) = &s.store.error {
        page = page.child(
            col().w_full().pt(12.0).child(
                text(error.clone())
                    .font(face(12.0, 500.0))
                    .color(k.c.danger.fg)
                    .wrap(),
            ),
        );
    }
    page
}

/// The "Start with Windows" row, where Windows can do it.
pub(super) fn startup(s: &App, k: &Kit) -> Option<El> {
    if !crate::autostart::supported() {
        return None;
    }
    let lit = s.set.autostart;
    Some(line(
        t("Start with Windows"),
        t("After sign-in Vestra runs in the background and only the Notch appears."),
        Some(
            toggle(lit, t("Start Vestra when Windows starts"), k)
                .key("set-autostart")
                .on_press(move |s: &mut App| match crate::autostart::set(!lit) {
                    Ok(()) => s.set.autostart = crate::autostart::enabled(),
                    Err(error) => s.store.error = Some(t(&error).to_owned()),
                }),
        ),
        k,
    ))
}

/// Takes in what the update check or download found. True when the page should be redrawn.
pub fn tick_update(s: &mut App, tx: &mut Tx) -> bool {
    if cfg!(feature = "dev-install") || !crate::update::enabled() {
        return false;
    }
    // Every window asks, so a new version is also found while only the Notch is open.
    if s.store.setting("updates.auto").as_deref() != Some("false") {
        let wait = crate::update::keep_checking(super::focus::wake_windows);
        tx.wake_after(std::time::Duration::from_secs(wait.max(1)));
    }
    let state = crate::update::read();
    if state == s.set.update {
        super::update_notice::tick(s);
        return false;
    }
    s.set.update = state;
    super::update_notice::tick(s);
    if s.set.update == State::Installing {
        super::flush_note(s);
        tx.quit();
    }
    true
}

pub(super) fn open_page(s: &mut App) {
    if crate::update::prerelease() { return; }
    let page = s
        .set
        .update
        .info()
        .map(|info| info.page.clone())
        .filter(|page| !page.is_empty())
        .unwrap_or_else(|| crate::update::RELEASES_PAGE.to_owned());
    if let Err(error) = vestra_core::open_in_os(std::path::Path::new(&page)) {
        s.store.error = Some(error);
    }
}

pub(super) fn updates(s: &App, k: &Kit) -> El {
    if cfg!(feature = "dev-install") {
        return muted(t("Updates are disabled in Vestra Dev.").into(), k);
    }
    if crate::update::prerelease() {
        return col().w_full().gap(8.)
            .child(text(format!("{} · v{}", t("Installed version"), env!("CARGO_PKG_VERSION"))).font(ui::display(22., 500.)).color(k.c.text_base).key("rc-version"))
            .child(muted(t("Release candidate for testing. Updates are disabled; install a verified installer manually.").into(), k).key("rc-updates-disabled"));
    }
    if !crate::update::enabled() {
        return muted(
            t("The Microsoft Store keeps this version of Vestra up to date.").into(),
            k,
        );
    }
    let state = &s.set.update;
    let info = state.info();
    let busy = state.busy();
    let auto = s.store.setting("updates.auto").as_deref() != Some("false");
    let date = |v| {
        chrono::DateTime::from_timestamp(v, 0)
            .map(|d| {
                d.with_timezone(&chrono::Local)
                    .format("%d/%m %H:%M")
                    .to_string()
            })
            .unwrap_or_default()
    };
    let found = match state {
        State::Limited(retry) if auto => format!(
            "{} {}.",
            t("GitHub is limiting requests. Retrying at"),
            date(*retry)
        ),
        State::Limited(_) => t("GitHub is limiting requests. Try again later.").to_owned(),
        State::Failed(error, _) => t(error).to_owned(),
        State::Checking => t("Checking…").to_owned(),
        State::Downloading(_) => t("Downloading…").to_owned(),
        State::Installing => t("Installing…").to_owned(),
        State::Known(info) if info.available => t("Update available").to_owned(),
        State::Known(_) => t("Vestra is up to date").to_owned(),
        State::Unchecked => t("Not checked yet").to_owned(),
    };
    let mut check = btn(
        None,
        t(if *state == State::Checking {
            "Checking…"
        } else {
            "Check for updates"
        }),
        Look::Outline,
        false,
        k,
    )
    .key("set-update-check");
    if !busy {
        check = check.on_press(|_: &mut App| crate::update::check(super::focus::wake_windows));
    }
    let version = env!("CARGO_PKG_VERSION");
    let versions = if let Some(new) = info.filter(|i| i.available) {
        format!("v{version} → v{}", new.latest)
    } else {
        format!("{} · v{version}", t("Installed version"))
    };
    let mut status = ui::card(k)
        .w_full()
        .padding(22.)
        .gap(14.)
        .child(
            text(found)
                .font(face(14.0, 500.0))
                .color(if matches!(state, State::Failed(..) | State::Limited(_)) {
                    k.c.danger.fg
                } else {
                    k.c.text_muted
                })
                .w_full()
                .wrap(),
        )
        .child(
            text(versions)
                .font(ui::display(22., 500.0))
                .color(k.c.text_base),
        );
    if let Some(last) = crate::update::last_check() {
        status = status.child(ui::muted(
            format!("{} · {}", t("Last checked"), date(last)),
            k,
        ));
    }
    if matches!(state, State::Limited(_) | State::Failed(_, None)) {
        status = status.child(
            btn(
                Some(&ui::ARROW_UP_RIGHT),
                t("Open GitHub releases"),
                Look::Primary,
                false,
                k,
            )
            .key("update-releases")
            .on_press(open_page),
        );
    }
    let mut page = col().w_full().gap(12.).child(
        row()
            .w_full()
            .center_y()
            .child(
                text(t("Updates"))
                    .font(ui::display(26., 500.0))
                    .color(k.c.text_base),
            )
            .child(el().grow(1.))
            .child(check),
    );
    if let Some(info) = info.filter(|info| info.available) {
        let note = if info.installable {
            let size = if info.size > 0 {
                format!(" ({:.1} MB)", info.size as f64 / 1_048_576.0)
            } else {
                String::new()
            };
            format!(
                "{}{size}, {}",
                t("Downloads the installer"),
                t("closes Vestra, installs, and opens it again")
            )
        } else {
            t("Opens the download page in your browser").to_owned()
        };
        let mut install = btn(
            None,
            t(if matches!(state, State::Downloading(_)) {
                "Downloading…"
            } else if info.installable {
                "Download and install"
            } else {
                "Open download page"
            }),
            Look::Primary,
            false,
            k,
        )
        .key("set-update-install");
        if !busy {
            install = if info.installable {
                install.on_press(|_: &mut App| crate::update::install(super::focus::wake_windows))
            } else {
                install.on_press(open_page)
            };
        }
        status = status
            .child(ui::muted(note, k).w_full().wrap())
            .child(install);
    }
    page = page.child(status).child(board(
        col().child(line(
            t("Check automatically"),
            t("When Vestra opens and every 4 hours. You choose when to install."),
            Some(
                toggle(auto, t("Check for updates automatically"), k)
                    .key("set-switch-updates.auto")
                    .on_press(move |s: &mut App| {
                        super::settings::save(
                            s,
                            "updates.auto",
                            if auto { "false" } else { "true" },
                        );
                    }),
            ),
            k,
        )),
        k,
    ));
    let Some(info) = info.filter(|info| !info.notes.trim().is_empty()) else {
        return page;
    };
    page = page.child(
        el().pt(16.0)
            .pb(6.0)
            .child(ui::eyebrow(t("What's new in this version"), k)),
    );
    let groups = crate::update::notes(&info.notes);
    if groups.is_empty() {
        return page.child(
            text(t("No detailed notes are available for this release."))
                .font(face(13.0, 400.0))
                .color(k.c.text_muted),
        );
    }
    let mut cards = col().w_full().gap(8.0);
    for (title, items) in groups {
        let mut card = ui::card(k).w_full().px(10.0).py(10.0).gap(3.0).child(
            text(title)
                .font(face(13.0, 500.0))
                .color(k.c.text_base)
                .wrap(),
        );
        for item in items {
            card = card.child(
                row()
                    .w_full()
                    .gap(7.0)
                    .pl(6.0)
                    .child(text("•").font(face(12.0, 400.0)).color(k.c.text_muted))
                    .child(
                        col().grow(1.0).w(0.0).child(
                            text(item)
                                .font(face(12.0, 400.0).lh(17.0))
                                .color(k.c.text_muted)
                                .wrap(),
                        ),
                    ),
            );
        }
        cards = cards.child(card);
    }
    page.child(cards)
}
