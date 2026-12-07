//! Shown once on first open: name, language and theme.

use rune::{El, Tx, col, el, icon, row, text};
use rune_kit::{Kit, TextInput};

use super::parts::face;
use super::settings::{chip, save, saved};
use crate::App;
use crate::i18n::{self, t};
use crate::ui;

const DONE: &str = "native.onboarded";
const NAME: &str = "native.name";
const LANGUAGE: &str = "native.language";
const THEME: &str = "native.theme";
const LONGEST: usize = 40;

/// The welcome still has to be answered: it never was, and no name is saved.
pub fn due(s: &App) -> bool {
    // A workspace the Tauri app filled is not a first launch, though it saved no name here.
    let used =
        !(s.store.tasks.is_empty() && s.store.notes.is_empty() && s.store.projects.is_empty());
    s.store.error.is_none() && !used && pending(s.store.setting(DONE), s.store.setting(NAME))
}

pub fn pending(done: Option<String>, name: Option<String>) -> bool {
    done.as_deref() != Some("1") && name.is_none_or(|name| name.trim().is_empty())
}

/// The typed name as it is saved: trimmed, at most 40 characters.
pub fn name_of(typed: &str) -> String {
    typed.trim().chars().take(LONGEST).collect()
}

fn finish(s: &mut App, _: &mut Tx) {
    let name = name_of(&s.welcome.text);
    if name.is_empty() {
        return;
    }
    save(s, NAME, &name);
    save(s, DONE, "1");
    s.set.loaded = false;
}

fn choices(
    s: &App,
    k: &Kit,
    key: &'static str,
    fallback: &str,
    options: [(&'static str, &str); 2],
) -> El {
    let now = saved(s, key, fallback);
    options
        .into_iter()
        .fold(row().gap(6.0), |line, (id, name)| {
            line.child(
                chip(name, now == id, k)
                    .h(26.0)
                    .px(10.0)
                    .radius(7.0)
                    .key(format!("welcome-{key}-{id}"))
                    .on_press(move |s: &mut App| {
                        save(s, key, id);
                        if key == LANGUAGE {
                            i18n::set_indonesian(id == "id");
                        }
                    }),
            )
        })
}

/// The welcome card in the middle of the window; `controls` sits at the top right.
pub fn onboarding(s: &App, k: &Kit, controls: Option<El>) -> El {
    let c = &k.c;
    let label = |words: &str| {
        text(words.to_owned())
            .font(face(12.0, 650.0))
            .color(c.text_base)
            .mt(10.0)
    };
    let ready = !name_of(&s.welcome.text).is_empty();
    let go = row()
        .key("welcome-go")
        .w_full()
        .h(38.0)
        .mt(16.0)
        .center()
        .radius(9.0)
        .fill(if ready {
            c.text_base
        } else {
            c.text_base.alpha(0.4)
        })
        .role("button")
        .label(t("Start using Vestra"))
        .focusable(ready)
        .press_on_return()
        .on_press_tx(finish)
        .child(
            text(t("Start using Vestra"))
                .font(face(13.0, 600.0))
                .color(c.page),
        );
    let card = col()
        .key("welcome")
        .w(400.0)
        .padding(28.0)
        .gap(8.0)
        .radius(18.0)
        .fill(c.layer_01)
        .border(1.0, c.border_base)
        .role("dialog")
        .label(t("Welcome to Vestra"))
        .child(
            row()
                .size(36.0, 36.0)
                .mb(6.0)
                .center()
                .radius(9.0)
                .fill(ui::rgb("#e5e5e5"))
                .child(icon(&ui::MARK, 24.0).color(ui::rgb("#171717"))),
        )
        .child(
            text(t("Welcome to Vestra"))
                .font(face(24.0, 700.0))
                .color(c.text_base),
        )
        .child(
            text(t(
                "Three quick choices. You can change them later in Settings.",
            ))
            .font(face(12.5, 400.0))
            .color(c.text_muted)
            .w_full()
            .wrap(),
        )
        .child(label(t("What should we call you?")))
        .child(
            TextInput::new(&s.welcome)
                .placeholder(t("Your name"))
                .width(Some(344.0))
                .on_edit(|s: &mut App| &mut s.welcome)
                .on_submit(finish)
                .build(k)
                .key("welcome-name"),
        )
        .child(label(t("Language")))
        .child(choices(
            s,
            k,
            LANGUAGE,
            "en",
            [("en", "English"), ("id", "Indonesia")],
        ))
        .child(label(t("Theme")))
        .child(choices(
            s,
            k,
            THEME,
            "dark",
            [("dark", t("Dark")), ("light", t("Light"))],
        ))
        .child(go)
        .child(
            text(t("Everything stays on this computer. No account needed."))
                .font(face(11.5, 400.0))
                .color(c.text_faint)
                .w_full()
                .wrap(),
        );
    col()
        .key("page")
        .w_full()
        .h_full()
        .fill(c.page)
        .child(
            row()
                .w_full()
                .h(44.0)
                .px(16.0)
                .center_y()
                .child(el().grow(1.0))
                .children(controls),
        )
        .child(el().w_full().grow(1.0).center().pb(44.0).child(card))
}

#[cfg(test)]
#[path = "onboarding_tests.rs"]
mod tests;
