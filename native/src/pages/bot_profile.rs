//! The settings of one bot: its face, its name, its job in the user's own words, and what it
//! remembers and may read. What it forgets or may no longer read applies at once; the name,
//! the job and the face wait for Save.

use super::assistant_side as memory;
use super::bot_view::{ask_delete, change, create, hint, label, show_chat, show_work};
use super::parts::{Look, btn, face};
use crate::bots::{Animal, Builtin};
use crate::i18n::t;
use crate::look::{Need, shown};
use crate::{App, ui};
use rune::{El, ScrollSpec, col, el, row, spacer, text};
use rune_kit::{Kit, TextArea, TextInput};

fn animal_name(animal: Animal) -> &'static str {
    match animal {
        Animal::Fox => "Fox",
        Animal::Bear => "Bear",
        Animal::Cat => "Cat",
        Animal::Rabbit => "Rabbit",
        Animal::Deer => "Deer",
        Animal::Dog => "Dog",
    }
}

/// What an ability is called when it is off.
pub(super) fn builtin(what: Builtin) -> &'static str {
    match what {
        Builtin::Reports => "Follow-ups and reports",
        Builtin::Schedules => "Schedules and reminders",
        Builtin::Calendar => "Calendar times",
        Builtin::Workspace => "Workspace search",
        Builtin::Web => "Public web",
    }
}

fn section(title: &str, k: &Kit) -> El {
    col().w_full().gap(7.0).child(label(title, k))
}

/// The 6 bot types to choose from (2x3 grid, #316). Used in both Add bot and Bot profile.
pub(super) fn faces(s: &App, k: &Kit) -> El {
    let animal = s.bot_ui.look.0;
    let chosen_color = super::bot_color::chosen(s.bot_ui.color);
    let card = |(each, id): (Animal, &'static str)| {
        let on = each == animal;
        let preview = if on { chosen_color } else { None };
        let tint = super::mascot::Tint { color: preview, surface: k.c.layer_02 };
        let mut box_el = col()
            .key(format!("bot-animal-{id}"))
            .grow(1.0)
            .w(0.0)
            .py(10.0)
            .gap(6.0)
            .items_center()
            .radius(10.0)
            .fill(k.c.layer_02)
            .border(1.5, if on { ui::rgb("#ff9f5a") } else { k.c.layer_02 })
            .hover_fill(k.c.hover)
            .role("radio")
            .label(t(animal_name(each)))
            .focusable(true)
            .press_on_return()
            .child(super::mascot::face_in(each, None, 36.0, Some(tint), k))
            .child(
                text(t(animal_name(each)))
                    .font(face(11.5, if on { 650.0 } else { 500.0 }))
                    .color(if on { k.c.text_base } else { k.c.text_muted })
                    .truncate(),
            )
            .on_press(move |s: &mut App| s.bot_ui.look.0 = each);
        if on {
            box_el = box_el.child(
                el().key(format!("bot-animal-check-{id}"))
                    .pin(Some(6.0), None, Some(6.0), None)
                    .size(16.0, 16.0)
                    .radius(8.0)
                    .fill(ui::rgb("#ff9f5a"))
                    .center()
                    .child(rune::icon(&ui::CHECK, 10.0).color(rune::Color::BLACK)),
            );
        }
        box_el
    };
    col()
        .w_full()
        .gap(8.0)
        .child(row().w_full().gap(8.0).children(Animal::ALL[..3].iter().copied().map(card)))
        .child(row().w_full().gap(8.0).children(Animal::ALL[3..].iter().copied().map(card)))
}

/// Everything the bot keeps about the user, one line each.
fn remembered(s: &App, k: &Kit) -> El {
    let rows = memory::known(s, k);
    let list = section(t("What it remembers"), k);
    if rows.is_empty() {
        return list.child(
            hint(t("Nothing yet. It remembers what matters as you chat, or when you say “remember …”."), k)
                .key("bot-fact-empty"),
        );
    }
    let error = s.chat.memory.error.as_ref().map(|error| hint(error, k).color(k.c.danger.fg));
    list.child(col().w_full().children(rows)).children(error)
}

/// The folders, pages and computer details the user allowed, each with a button to take it back.
fn readable(s: &App, k: &Kit) -> El {
    let bot = s.bot_ui.active;
    let reach = super::bot_turn::reach(s, bot);
    let named = |need: &Need| match need {
        Need::Folders(folders) => folders.iter().map(|folder| shown(folder)).collect::<Vec<_>>().join(", "),
        Need::Computer => t("The state of this computer").to_owned(),
        Need::Site(host) => host.clone(),
        Need::Window(url) => url.to_string(),
    };
    let rows: Vec<El> = reach
        .granted()
        .into_iter()
        .enumerate()
        .map(|(at, need)| {
            let words = named(&need);
            memory::kept_row(&words, None, k).key(format!("bot-reach-{at}")).child(
                memory::drop_button(&words, k).key(format!("bot-reach-remove-{at}")).on_press(move |s: &mut App| {
                    let mut reach = super::bot_turn::reach(s, bot);
                    reach.revoke(&need);
                    super::bot_turn::allow(s, bot, &reach);
                }),
            )
        })
        .collect();
    let list = section(t("What it may read on this computer"), k);
    if rows.is_empty() {
        return list.child(hint(
            t("Nothing yet. It asks first when you want it to read a folder, a file or a page such as your router."),
            k,
        ));
    }
    list.child(col().w_full().children(rows))
}

/// An ability that was turned off in an earlier version stays off until the user wants it back.
fn turned_off(s: &App, k: &Kit) -> Vec<El> {
    let off = super::bot_view::active(s).map(|bot| bot.off.clone()).unwrap_or_default();
    let rows = off.iter().map(|&what| {
        let id = Builtin::ALL.iter().find(|(each, _)| *each == what).map_or("", |(_, id)| id);
        row()
            .w_full()
            .gap(10.0)
            .center_y()
            .child(hint(&t("{0} is turned off.").replace("{0}", t(builtin(what))), k).grow(1.0).w(0.0))
            .child(btn(None, t("Turn on"), Look::Outline, true, k).key(format!("bot-turn-on-{id}")).on_press(
                move |s: &mut App| {
                    let bot = s.bot_ui.active;
                    let mut off = super::bot_view::active(s).map(|bot| bot.off.clone()).unwrap_or_default();
                    off.retain(|each| *each != what);
                    change(s, |fleet, db| fleet.set_builtins(db, bot, &off));
                },
            ))
    });
    rows.collect()
}

/// The part of the panel that scrolls.
fn body() -> El {
    col()
        .key("bot-profile-body")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(22.0)
        .pt(6.0)
        .gap(22.0)
        .scroll(ScrollSpec::default())
}

pub(super) fn panel(s: &App, drawer: El, k: &Kit) -> El {
    let ui = &s.bot_ui;
    if let Some(skill) = super::bot_learn_view::open(s, k) {
        let error = ui.error.as_ref().map(|error| hint(error, k).color(k.c.danger.fg));
        return drawer.child(body().child(skill).children(error).child(el().h(12.0)))
            .children(super::control_ui::profile_stop(s,k).map(|stop| col().w_full().px(22.).py(12.)
                .border_sides([1.,0.,0.,0.],k.c.border_base).child(row().w_full().child(stop))));
    }
    let id = ui.active;
    let vestra = id == 0;
    let name = (!vestra).then(|| {
        section(t("Name"), k).child(
            TextInput::new(&ui.name)
                .width(None)
                .placeholder(t("Name your bot"))
                .on_edit(|s: &mut App| &mut s.bot_ui.name)
                .build(k)
                .key("bot-name"),
        )
    });
    let project = super::bot_view::scope(s).map(|id| s.store.project_name(Some(id)).unwrap_or(t("This project is unavailable.")));
    let job = section(t(if vestra { "How should Vestra work for you?" } else { "What should this bot help with?" }), k)
        .child(
            TextArea::new(&ui.instructions)
                .width(None)
                .auto_grow(3, 170)
                .placeholder(t("Optional. Write it in your own words."))
                .on_edit(|s: &mut App| &mut s.bot_ui.instructions)
                .build(k)
                .key("bot-instructions"),
        )
        .children(project.map(|name| hint(&t("It only sees the project {0}.").replace("{0}", name), k)));
    let routines = ui.fleet.jobs.iter().filter(|job| job.bot == id).count();
    let routines = (routines > 0).then(|| {
        row().w_full().child(
            btn(Some(&ui::CLOCK), &t("Routines: {0}").replace("{0}", &routines.to_string()), Look::Outline, true, k)
                .key("bot-routines")
                .on_press(|s: &mut App| show_work(s, None)),
        )
    });
    let remove = (!vestra).then(|| {
        row().w_full().child(
            btn(Some(&ui::TRASH), t("Delete bot"), Look::Danger, false, k)
                .key("bot-remove")
                .on_press(move |s: &mut App| ask_delete(s, id)),
        )
    });
    let body = body()
        .child(
            row()
                .w_full()
                .gap(14.0)
                .center_y()
                .child(super::mascot::face_in(
                    ui.look.0,
                    Some((ui.look.1, false, ui.pose)),
                    52.0,
                    Some(super::bot_view::tint(super::bot_color::chosen(ui.color), k)),
                    k,
                ))
                .child(
                    col()
                        .grow(1.0)
                        .w(0.0)
                        .gap(2.0)
                        .child(
                            text(super::bot_view::name(s).to_owned())
                                .font(ui::display(18.0, 750.0))
                                .color(k.c.text_base)
                                .truncate(),
                        )
                        .child(hint(&super::assistant_view::model_name(s), k)),
                ),
        )
        .children(name)
        .child(job)
        .child(section(t("Bot type"), k).child(faces(s, k)))
        .child(super::bot_color::section(s, k))
        .child(btn(None, "Advanced / Lanjutan", Look::Ghost, true, k)
            .key("bot-profile-advanced").expanded(ui.profile_advanced)
            .on_press(|s:&mut App|s.bot_ui.profile_advanced=!s.bot_ui.profile_advanced))
        .child(super::bot_learn_view::mode(s, k))
        .child(remembered(s, k))
        .child(super::bot_learn_view::list(s, k))
        .child(readable(s, k))
        .children(super::control_ui::profile(s,k))
        .children(turned_off(s, k))
        .children(routines)
        .children(remove)
        // The scroll area drops its own bottom padding, which put the last button on the footer.
        .child(el().h(1.0));
    drawer.child(body).child(
        col()
            .w_full()
            .px(22.0)
            .py(12.0)
            .gap(8.0)
            .border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_base)
            .children(ui.error.as_ref().map(|error| {
                text(error.clone())
                    .font(face(12.0, 400.0))
                    .color(k.c.danger.fg)
                    .wrap()
                    .w_full()
            }))
            .children(super::control_ui::profile_stop(s,k).map(|stop| row().w_full().child(stop)))
            .child(
                row()
                    .w_full()
                    .gap(8.0)
                    .child(spacer())
                    .child(
                        btn(None, t("Cancel"), Look::Ghost, false, k)
                            .key("bot-cancel")
                            .on_press(show_chat),
                    )
                    .child(
                        btn(None, t("Save"), Look::Primary, false, k)
                            .key("bot-create")
                            .on_press(create),
                    ),
            ),
    )
}
