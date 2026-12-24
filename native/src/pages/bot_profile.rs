//! The panel where a bot is named, dressed and instructed, and where its saved skills are
//! reviewed. Skill decisions apply at once; everything else waits for Save changes.

use super::bot_learn::{self, line};
use super::bot_view::{ask_archive, change, create, hint, label, show_chat};
use super::parts::{Look, btn, face};
use crate::bots::{Animal, Builtin, Motion, Skill};
use crate::i18n::t;
use crate::{App, ui};
use rune::{El, ScrollSpec, col, el, icon, row, spacer, text};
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

fn motion_name(motion: Motion) -> &'static str {
    match motion {
        Motion::Blink => "Blink",
        Motion::Ears => "Ears",
        Motion::Tilt => "Tilt",
        Motion::Still => "Still",
    }
}

/// The name and one line about each built-in.
pub(super) fn builtin(what: Builtin) -> (&'static str, &'static str) {
    match what {
        Builtin::Reports => (
            "Follow-ups and reports",
            "Turns notes into tasks and reports on projects.",
        ),
        Builtin::Schedules => (
            "Schedules and reminders",
            "Checks tasks and dates at the times you approve.",
        ),
        Builtin::Calendar => ("Calendar times", "Finds free time and plans tasks."),
        Builtin::Workspace => (
            "Workspace search",
            "Reads your notes, tasks and files to answer.",
        ),
        Builtin::Web => ("Public web", "Searches public pages with the words you approve."),
    }
}

fn builtins(s: &App, k: &Kit) -> El {
    let mut list = col()
        .w_full()
        .gap(9.0)
        .child(label(t("Built-in"), k))
        .child(hint(t("Turning one off keeps its data. It applies after you save."), k));
    for (what, id) in Builtin::ALL {
        let (name, about) = builtin(what);
        let on = !s.bot_ui.off.contains(&what);
        list = list.child(
            row()
                .w_full()
                .gap(10.0)
                .center_y()
                .child(
                    col()
                        .grow(1.0)
                        .w(0.0)
                        .gap(2.0)
                        .child(label(t(name), k))
                        .child(hint(t(about), k)),
                )
                .child(
                    super::settings::toggle(on, t(name), k)
                        .key(format!("bot-builtin-{id}"))
                        .on_press(move |s: &mut App| {
                            let off = &mut s.bot_ui.off;
                            match off.iter().position(|each| *each == what) {
                                Some(at) => drop(off.remove(at)),
                                None => off.push(what),
                            }
                        }),
                ),
        );
    }
    list
}

fn tile(key: String, words: &'static str, on: bool, picture: El, k: &Kit) -> El {
    col()
        .key(key)
        .grow(1.0)
        .w(0.0)
        .py(10.0)
        .gap(6.0)
        .items_center()
        .radius(10.0)
        .fill(k.c.layer_02)
        .border(1.5, if on { k.c.text_base } else { k.c.layer_02 })
        .hover_fill(k.c.hover)
        .role("radio")
        .label(t(words))
        .focusable(true)
        .press_on_return()
        .child(picture)
        .child(
            text(t(words))
                .font(face(11.5, if on { 650.0 } else { 500.0 }))
                .color(if on { k.c.text_base } else { k.c.text_muted }),
        )
}

pub(super) fn panel(s: &App, drawer: El, k: &Kit) -> El {
    let ui = &s.bot_ui;
    let (animal, motion) = ui.look;
    let vestra = ui.active == 0;
    let mut animals = row().w_full().gap(6.0);
    for (each, id) in Animal::ALL {
        animals = animals.child(
            tile(
                format!("bot-animal-{id}"),
                animal_name(each),
                each == animal,
                super::mascot::face(each, None, 32.0, k),
                k,
            )
            .on_press(move |s: &mut App| s.bot_ui.look.0 = each),
        );
    }
    let mut motions = row().w_full().gap(6.0);
    for (each, id) in Motion::ALL {
        motions = motions.child(
            tile(
                format!("bot-motion-{id}"),
                motion_name(each),
                each == motion,
                super::mascot::face(animal, Some((each, false, ui.pose)), 36.0, k),
                k,
            )
            .on_press(move |s: &mut App| s.bot_ui.look.1 = each),
        );
    }
    let mut name = col().w_full().gap(7.0).child(label(t("Name"), k));
    name = if vestra {
        name.child(hint(t("Vestra keeps its name and its place at the top."), k))
    } else {
        name.child(
            TextInput::new(&ui.name)
                .width(None)
                .placeholder(t("Name your bot"))
                .on_edit(|s: &mut App| &mut s.bot_ui.name)
                .build(k)
                .key("bot-name"),
        )
    };
    let project = super::bot_view::scope(s);
    let access = match project {
        Some(id) => s
            .store
            .project_name(Some(id))
            .unwrap_or(t("This project is unavailable.")),
        None => t("Entire workspace"),
    };
    let jobs = ui
        .fleet
        .jobs
        .iter()
        .filter(|j| j.bot == ui.active && j.enabled)
        .count();
    let mut body = col()
        .key("bot-profile-body")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(22.0)
        .pt(6.0)
        .pb(22.0)
        .gap(22.0)
        .scroll(ScrollSpec::default())
        .child(
            row()
                .w_full()
                .gap(16.0)
                .center_y()
                .child(super::mascot::face(
                    animal,
                    Some((motion, false, ui.pose)),
                    60.0,
                    k,
                ))
                .child(
                    col()
                        .grow(1.0)
                        .w(0.0)
                        .gap(4.0)
                        .child(
                            text(super::bot_view::name(s).to_owned())
                                .font(ui::display(18.0, 750.0))
                                .color(k.c.text_base)
                                .truncate(),
                        )
                        .child(hint(&super::assistant_view::model_name(s), k)),
                ),
        )
        .child(name)
        .child(
            col()
                .w_full()
                .gap(7.0)
                .child(label(t("Instructions"), k))
                .child(
                    TextArea::new(&ui.instructions)
                        .width(None)
                        .auto_grow(4, 170)
                        .placeholder(t("Optional. Describe the work in your own words."))
                        .on_edit(|s: &mut App| &mut s.bot_ui.instructions)
                        .build(k)
                        .key("bot-instructions"),
                )
                .children((jobs > 0).then(|| {
                    hint(
                        t("Saved routines keep their current instructions. You can edit each one in My work."),
                        k,
                    )
                })),
        )
        .child(col().w_full().gap(7.0).child(label(t("Animal"), k)).child(animals))
        .child(col().w_full().gap(7.0).child(label(t("Motion"), k)).child(motions))
        .child(builtins(s, k))
        .child(skills(s, k))
        .child(
            col()
                .w_full()
                .gap(9.0)
                .child(label(t("Remembered facts"), k))
                .child(super::assistant_side::facts(s, k)),
        )
        .child(
            col()
                .w_full()
                .gap(7.0)
                .child(label(t("Workspace access"), k))
                .child(hint(access, k)),
        );
    let mut more = row().w_full().gap(8.0).flex_wrap();
    if jobs > 0 {
        more = more.child(
            btn(
                None,
                &t("Pause all active jobs ({0})").replace("{0}", &jobs.to_string()),
                Look::Outline,
                false,
                k,
            )
            .key("bot-pause-all")
            .on_press(|s: &mut App| {
                let bot = s.bot_ui.active;
                change(s, |fleet, db| fleet.pause_all(db, bot));
            }),
        );
    }
    if !vestra {
        more = more.child(
            btn(None, t("Archive bot"), Look::Danger, false, k)
                .key("bot-archive")
                .on_press(ask_archive),
        );
    }
    if jobs > 0 || !vestra {
        body = body.child(more);
    }
    // The scroll area drops its own bottom padding, which put the last button on the footer.
    body = body.child(el().h(1.0));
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
                        btn(None, t("Save changes"), Look::Primary, false, k)
                            .key("bot-create")
                            .on_press(create),
                    ),
            ),
    )
}

fn skills(s: &App, k: &Kit) -> El {
    let bot = s.bot_ui.active;
    let mut list = col().w_full().gap(7.0).child(label(t("Learned skills"), k));
    list = list.child(bot_learn::writing(s, k).unwrap_or_else(|| {
        row().child(
            btn(Some(&ui::PLUS), t("Write a skill"), Look::Outline, true, k)
                .key("skill-new")
                .on_press(bot_learn::write_new),
        )
    }));
    let skills = match s.store.read(|db| s.bot_ui.fleet.skills(db, bot)) {
        Ok(skills) => skills,
        Err(error) => return list.child(hint(&error, k)),
    };
    if skills.is_empty() {
        return list.child(hint(
            t("Correct an answer in chat and explain how it should be done. The bot then drafts a skill for you to approve."),
            k,
        ));
    }
    if super::assistant::model(s).is_none() {
        list = list.child(hint(t(bot_learn::NO_MODEL), k));
    }
    // Drafts come first and apart, so nothing looks in force before it is approved.
    let (active, drafts): (Vec<_>, Vec<_>) = skills.iter().partition(|each| each.active.is_some());
    let both = !drafts.is_empty() && !active.is_empty();
    for (title, group) in [("Waiting for your approval", drafts), ("Approved", active)] {
        if both {
            list = list.child(hint(t(title), k));
        }
        for each in group {
            list = list.child(skill(s, each, k));
        }
    }
    list
}

fn numbered(version: i64) -> String {
    t("Version {0}").replace("{0}", &version.to_string())
}

fn skill(s: &App, skill: &Skill, k: &Kit) -> El {
    let (bot, id) = (s.bot_ui.active, skill.id);
    let open = s.bot_ui.skill == Some(id);
    let scope = match skill.project {
        Some(project) => s
            .store
            .project_name(Some(project))
            .unwrap_or(t("This project is unavailable.")),
        None => t("All of this bot's work"),
    };
    let held = skill.active.and_then(|number| skill.version(number));
    let waiting = skill.waiting().next();
    let Some(shown) = held.or(waiting) else {
        return el();
    };
    let state = match held {
        None => t("Waiting for your approval").to_owned(),
        Some(_) if waiting.is_some() => t("New version waiting for your approval").to_owned(),
        Some(version) if skill.paused => {
            format!("{} · {} {}", t("Paused"), t("version"), version.number)
        }
        Some(version) => numbered(version.number),
    };
    let mut head = row().w_full().gap(10.0).center_y().child(
        row()
            .key(format!("skill-open-{id}"))
            .grow(1.0)
            .w(0.0)
            .gap(8.0)
            .py(5.0)
            .center_y()
            .role("button")
            .label(shown.body.name.clone())
            .focusable(true)
            .press_on_return()
            .on_press(move |s: &mut App| {
                s.bot_ui.skill = (!open).then_some(id);
                s.bot_ui.dropping = None;
            })
            .child(
                icon(
                    if open {
                        &ui::CHEVRON_DOWN
                    } else {
                        &ui::CHEVRON_RIGHT
                    },
                    13.0,
                )
                .color(k.c.text_muted),
            )
            .child(
                col()
                    .grow(1.0)
                    .w(0.0)
                    .gap(2.0)
                    .child(label(&shown.body.name, k))
                    .child(hint(&format!("{state} · {scope}"), k)),
            ),
    );
    if held.is_some() {
        let paused = skill.paused;
        head = head.child(
            super::settings::toggle(!paused, &shown.body.name, k)
                .key(format!("skill-toggle-{id}"))
                .on_press(move |s: &mut App| {
                    change(s, |fleet, db| fleet.pause_skill(db, bot, id, !paused));
                }),
        );
    }
    let mut item = col().w_full().gap(10.0).child(head);
    if !open {
        return item;
    }
    for version in skill.waiting() {
        item = item.children(bot_learn::proposal(s, skill, version.number, false, k));
    }
    let Some(version) = held else {
        return item;
    };
    if let Some(form) = bot_learn::editing(s, id, version.number, k) {
        return item.child(form);
    }
    if !version.body.purpose.is_empty() {
        item = item.child(line(&version.body.purpose, false, k));
    }
    item = item.children(bot_learn::steps(&version.body, k));
    for old in skill
        .versions
        .iter()
        .rev()
        .filter(|v| v.approved && v.number != version.number)
    {
        let number = old.number;
        let day = chrono::DateTime::from_timestamp(old.at, 0)
            .map(|at| super::date_picker::stamp(at.with_timezone(&chrono::Local)))
            .unwrap_or_default();
        item = item.child(
            row()
                .w_full()
                .center_y()
                .child(hint(&format!("{} · {day}", numbered(number)), k))
                .child(spacer())
                .child(
                    btn(None, t("Restore"), Look::Outline, true, k)
                        .key(format!("skill-restore-{id}-{number}"))
                        .on_press(move |s: &mut App| {
                            change(s, |fleet, db| fleet.restore_skill(db, bot, id, number));
                        }),
                ),
        );
    }
    let (body, number) = (version.body.clone(), version.number);
    let mut actions = row().w_full().gap(8.0).child(
        btn(None, t("Edit"), Look::Outline, true, k)
            .key(format!("skill-change-{id}"))
            .on_press(move |s: &mut App| bot_learn::start_edit(s, id, number, &body)),
    );
    if s.bot_ui.dropping == Some(id) {
        actions = actions
            .child(
                btn(None, t("Delete this skill"), Look::Danger, true, k)
                    .key("skill-delete-confirm")
                    .on_press(move |s: &mut App| {
                        change(s, |fleet, db| fleet.delete_skill(db, bot, id));
                        s.bot_ui.dropping = None;
                    }),
            )
            .child(
                btn(None, t("Cancel"), Look::Ghost, true, k)
                    .on_press(|s: &mut App| s.bot_ui.dropping = None),
            );
    } else {
        actions = actions.child(
            btn(None, t("Delete"), Look::Ghost, true, k)
                .key(format!("skill-delete-{id}"))
                .on_press(move |s: &mut App| s.bot_ui.dropping = Some(id)),
        );
    }
    item.child(actions)
}
