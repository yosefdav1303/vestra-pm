//! Settings → AI provider: how one provider's card looks. One state, one sentence, one next step.

use rune::{El, Tx, col, el, icon, row, text};
use rune_kit::Kit;

use super::ai::{self, MAKERS};
use super::parts::{Look, btn, face};
use super::settings::{chip, tint};
use super::settings_models::ModelInfo;
use super::settings_sub::{self as sub, Account, Sign, account};
use crate::i18n::t;
use crate::{App, ui};

/// Each connector's own name, and how much its first download is.
const AGENTS: [(&str, &str); 3] = [
    ("Codex", "170 MB"),
    ("Claude Code", "170 MB"),
    (
        "Google Antigravity",
        if cfg!(windows) { "105 MB" } else { "275 MB" },
    ),
];

/// Models shown before "Show all".
const SHOWN: usize = 8;

fn faint(words: impl Into<String>, k: &Kit) -> El {
    text(words.into())
        .font(face(12.0, 400.0).lh(16.0))
        .color(k.c.text_faint)
        .wrap()
}

fn strong(words: &str, k: &Kit) -> El {
    text(words.to_owned())
        .font(face(13.0, 500.0))
        .color(k.c.text_base)
}

/// A row of buttons or labels that breaks onto the next line in a narrow window.
fn wrapping() -> El {
    row().w_full().gap(6.0).center_y().flex_wrap()
}

fn link(words: &str, k: &Kit) -> El {
    row()
        .gap(3.0)
        .center_y()
        .role("button")
        .label(words.to_owned())
        .focusable(true)
        .press_on_return()
        .child(
            text(words.to_owned())
                .font(face(12.0, 500.0))
                .color(k.c.text_base),
        )
}

fn web(words: &str, url: &'static str, index: usize, k: &Kit) -> El {
    link(words, k)
        .child(icon(&ui::EXTERNAL, 11.0).color(k.c.text_weak))
        .on_press(move |s: &mut App| {
            if let Err(error) = crate::acp::open_page(url) {
                account(s, index).trouble = Some((t(&error).to_owned(), None));
            }
        })
}

fn is_default(s: &App, index: usize, by_account: bool) -> bool {
    if by_account {
        sub::chosen(&s.set.ai.choice) == Some(index)
    } else {
        s.set.ai.choice == MAKERS[index].id
    }
}

/// Where the account stands, in one sentence that names the next step.
fn sentence(s: &App, index: usize) -> String {
    let Account { seen, sign, .. } = s.set.ai.subs.account(index);
    let (app, size) = AGENTS[index];
    let maker = MAKERS[index].name;
    let words = if !seen.supported {
        if MAKERS[index].id == "antigravity" {
            "Not available for this computer."
        } else {
            "Not available for this computer. Use an API key."
        }
    } else if seen.signing_in {
        "Finish signing in in your browser, then come back here."
    } else if seen.connecting && seen.downloading {
        match seen.percent {
            Some(percent) => {
                return t("Downloading… {0}% of {1}")
                    .replace("{0}", &percent.to_string())
                    .replace("{1}", size);
            }
            None => {
                return t("Downloading about {0}. This can take a few minutes, and you can keep working.")
                    .replace("{0}", size);
            }
        }
    } else if seen.connecting {
        "Connecting…"
    } else if seen.half {
        "The last download did not finish. Press Connect to repair it."
    } else if !seen.installed && seen.needs_node {
        "This needs Node.js. Install it, then press Connect."
    } else if !seen.installed && seen.detected {
        return t("{0} is already on this computer. Press Connect to use it here.")
            .replace("{0}", app);
    } else if !seen.installed {
        return t("Use the {0} account you already have. The first time downloads about {1}.")
            .replace("{0}", maker)
            .replace("{1}", size);
    } else {
        match sign {
            Sign::Unknown | Sign::Checking => "Checking sign-in…",
            Sign::In => return t("Connected with your {0} account.").replace("{0}", maker),
            Sign::Out => "Signed out. Press Connect to sign in.",
            Sign::Failed => "The connection could not be checked. Press Connect to try again.",
        }
    };
    t(words).to_owned()
}

fn states(s: &App, index: usize, k: &Kit) -> Vec<El> {
    let held = s.set.ai.subs.account(index);
    let by_account = is_default(s, index, true);
    let key = s.set.ai.holds_key(index);
    let signed = sub::signed(s, index);
    let mut shown = Vec::new();
    if signed || key && !s.set.ai.refused[index] {
        shown.push(tint(t("Connected").to_owned(), k.c.success.fg));
    }
    let lost = by_account && !signed && s.set.ai.subs.known(index) && !held.seen.connecting;
    if held.trouble.is_some() || held.seen.half || lost || key && s.set.ai.refused[index] {
        shown.push(tint(t("Needs attention").to_owned(), k.c.warning.fg));
    }
    if by_account || is_default(s, index, false) {
        shown.push(tint(t("Default").to_owned(), k.c.text_muted));
    }
    shown
}

fn signing(s: &App, index: usize, k: &Kit) -> El {
    let id = MAKERS[index].id;
    let held = s.set.ai.subs.account(index);
    let mut line = wrapping();
    if held.seen.url.is_none() {
        return line.child(cancel(index, k));
    }
    line = line
        .child(
            btn(None, t("Open sign-in page"), Look::Primary, true, k)
                .key(format!("ai-open-{id}"))
                .on_press(move |s: &mut App| sub::open_page(s, index)),
        )
        .child(
            btn(None, t("Copy sign-in link"), Look::Outline, true, k)
                .key(format!("ai-copy-{id}"))
                .on_press_tx(move |s: &mut App, tx: &mut Tx| sub::copy_page(s, tx, index)),
        )
        .child(cancel(index, k));
    let paste = wrapping()
        .child(
            super::settings_ai::input(&held.redirect, t("Paste the address here"), 240.0)
                .on_edit(move |s: &mut App| &mut account(s, index).redirect)
                .on_submit(move |s: &mut App, _: &mut Tx| sub::send_redirect(s, index))
                .build(k)
                .shrink()
                .key(format!("ai-redirect-{id}")),
        )
        .child(
            btn(None, t("Finish"), Look::Outline, true, k)
                .key(format!("ai-finish-{id}"))
                .on_press(move |s: &mut App| sub::send_redirect(s, index)),
        );
    col()
        .w_full()
        .gap(8.0)
        .child(line)
        .child(faint(
            t("If the browser ends on a page that does not load, copy its address and paste it here."),
            k,
        ))
        .child(paste)
}

fn cancel(index: usize, k: &Kit) -> El {
    btn(None, t("Cancel"), Look::Outline, true, k)
        .key(format!("ai-cancel-{}", MAKERS[index].id))
        .on_press(move |s: &mut App| sub::cancel(s, index))
}

fn open_chat(key: String, k: &Kit) -> El {
    btn(Some(&ui::ASSISTANT), t("Open chat"), Look::Primary, true, k)
        .key(key)
        .on_press(|s: &mut App| super::bot_view::enter(s, true))
}

fn make_default(key: String, choice: String, k: &Kit) -> El {
    btn(None, t("Make default"), Look::Outline, true, k)
        .key(key)
        .on_press(move |s: &mut App| super::settings_ai::make_default(s, &choice))
}

/// What to press next for the account.
fn actions(s: &App, index: usize, k: &Kit) -> Option<El> {
    let id = MAKERS[index].id;
    let held = s.set.ai.subs.account(index);
    let seen = &held.seen;
    if !seen.supported {
        return None;
    }
    if seen.signing_in {
        return Some(signing(s, index, k));
    }
    let mut line = wrapping();
    if seen.connecting {
        return Some(line.child(cancel(index, k)));
    }
    if sub::signed(s, index) {
        line = line.child(open_chat(format!("ai-chat-{id}"), k));
        if !is_default(s, index, true) {
            let choice = format!("{id}{}", sub::VIA);
            line = line.child(make_default(format!("ai-account-{id}"), choice, k));
        }
        if seen.renewing {
            line = line.child(cancel(index, k));
        }
        return Some(line);
    }
    if held.sign == Sign::Checking {
        return None;
    }
    let first = ai::default_model(s).is_none() || is_default(s, index, true);
    let look = if first { Look::Primary } else { Look::Outline };
    let button = btn(None, t("Connect"), look, true, k).key(format!("ai-connect-{id}"));
    if !seen.installed && seen.needs_node {
        return Some(
            line.child(button.opacity(0.5))
                .child(web(t("Get Node.js"), "https://nodejs.org/", index, k)),
        );
    }
    Some(line.child(button.on_press(move |s: &mut App| sub::connect(s, index))))
}

/// The offered models as buttons; the lit one answers for bots without a model of their own.
fn models(
    s: &App,
    index: usize,
    offered: Vec<(&str, String)>,
    now: &str,
    gone: bool,
    setting: String,
    k: &Kit,
) -> El {
    let id = MAKERS[index].id;
    let all = s.set.ai.all[index];
    let mut chips = row().w_full().gap(5.0).flex_wrap();
    let place = offered.iter().position(|(model, _)| *model == now);
    for (at, (model, name)) in offered.iter().enumerate() {
        if at >= SHOWN && !all && place != Some(at) {
            continue;
        }
        let (value, setting) = ((*model).to_owned(), setting.clone());
        chips = chips.child(
            chip(name, *model == now, k)
                .key(format!("ai-pick-{setting}-{model}"))
                .on_press(move |s: &mut App| super::settings_ai::write(s, &setting, &value)),
        );
    }
    if offered.len() > SHOWN {
        let words = t(if all { "Show less" } else { "Show all" });
        chips = chips.child(
            btn(None, words, Look::Ghost, true, k)
                .key(format!("ai-all-{id}"))
                .on_press(move |s: &mut App| s.set.ai.all[index] = !all),
        );
    }
    let words = if gone {
        text(t("The model you chose is no longer offered. Choose another one."))
            .font(face(12.0, 500.0).lh(16.0))
            .color(k.c.warning.fg)
            .wrap()
    } else {
        faint(t("Bots use this one until you give them their own."), k)
    };
    col()
        .w_full()
        .gap(5.0)
        .child(strong("Model", k))
        .child(chips)
        .child(words)
}

fn account_models(s: &App, index: usize, k: &Kit) -> Option<El> {
    let subs = &s.set.ai.subs;
    let list = subs.models(index);
    if !sub::signed(s, index) || list.is_empty() {
        return None;
    }
    let now = sub::picked(s, index);
    let gone = !now.is_empty() && !list.iter().any(|model| model.id == now);
    let offered = list
        .iter()
        .map(|model| {
            let new = subs.is_new(index, &model.id);
            let name = if new {
                format!("{} · {}", model.name, t("New"))
            } else {
                model.name.clone()
            };
            (model.id.as_str(), name)
        })
        .collect();
    let setting = ai::subscription_model_setting(MAKERS[index].id);
    Some(models(s, index, offered, &now, gone, setting, k))
}

/// What went wrong, with the program's own words behind a press.
fn trouble(s: &App, index: usize, k: &Kit) -> Option<El> {
    let held = s.set.ai.subs.account(index);
    let (words, detail) = held.trouble.as_ref()?;
    let id = MAKERS[index].id;
    let mut lines = col().w_full().gap(4.0).child(
        text(words.clone())
            .font(face(12.0, 500.0).lh(16.0))
            .color(k.c.danger.fg)
            .wrap()
            .key(format!("ai-trouble-{id}")),
    );
    let Some(detail) = detail else {
        return Some(lines);
    };
    let open = held.details;
    lines = lines.child(
        row().child(
            link(t(if open { "Hide details" } else { "Show details" }), k)
                .key(format!("ai-details-{id}"))
                .on_press(move |s: &mut App| account(s, index).details = !open),
        ),
    );
    if open {
        lines = lines.child(faint(detail.clone(), k));
    }
    Some(lines)
}

/// Another way in for people who pay per use.
fn key_part(s: &App, index: usize, k: &Kit) -> Option<El> {
    let maker = &MAKERS[index];
    let form = &s.set.ai;
    let held = form.holds_key(index);
    // Antigravity answers through a Google account, so only a key from an old version shows.
    if maker.id == "antigravity" && !held {
        return None;
    }
    if !held && !form.key_open[index] {
        return Some(
            row().child(
                link(t("Use an API key instead"), k)
                    .key(format!("ai-key-open-{}", maker.id))
                    .on_press(move |s: &mut App| s.set.ai.key_open[index] = true),
            ),
        );
    }
    let about = faint(
        t(if held {
            "Saved in this computer's credential store."
        } else {
            "Pay per use. Stored in this computer's credential store."
        }),
        k,
    );
    let about = wrapping()
        .child(about.shrink())
        .child(web(t("Get a key"), maker.key_url, index, k).key(format!("ai-get-{}", maker.id)));
    let hint = if held {
        "********"
    } else {
        t("Paste the key here")
    };
    let empty = form.keys[index].text.trim().is_empty();
    let field = wrapping()
        .child(
            super::settings_ai::input(&form.keys[index], hint, 240.0)
                .secure()
                .on_edit(move |s: &mut App| &mut s.set.ai.keys[index])
                .on_submit(move |s: &mut App, _: &mut Tx| {
                    super::settings_ai::save_card_key(s, index);
                })
                .build(k)
                .shrink()
                .key(format!("ai-key-{}", maker.id)),
        )
        .child(
            btn(None, t("Save"), Look::Outline, true, k)
                .opacity(if empty { 0.5 } else { 1.0 })
                .key(format!("ai-save-{}", maker.id))
                .on_press(move |s: &mut App| super::settings_ai::save_card_key(s, index)),
        );
    let mut part = col()
        .w_full()
        .gap(6.0)
        .child(strong(maker.key_label, k))
        .child(about)
        .child(field);
    if let Some((fine, words)) = &form.key_said[index] {
        let ink = if *fine {
            k.c.success.fg
        } else {
            k.c.danger.fg
        };
        part = part.child(
            text(words.clone())
                .font(face(12.0, 500.0).lh(16.0))
                .color(ink)
                .wrap()
                .key(format!("ai-key-said-{}", maker.id)),
        );
    }
    if !held {
        return Some(part);
    }
    let now = super::settings_ai::key_model(s, index);
    let list = &form.offers[index].list;
    let offered: Vec<&ModelInfo> = super::settings_models::for_chat(maker.kind, list);
    if !offered.is_empty() {
        let gone = !list.iter().any(|model| model.id == now);
        let offered = offered
            .into_iter()
            .map(|model| (model.id.as_str(), model.name.clone()))
            .collect();
        let setting = ai::model_setting(maker.id);
        part = part.child(models(s, index, offered, &now, gone, setting, k));
    }
    let mut line = wrapping().child(open_chat(format!("ai-key-chat-{}", maker.id), k));
    if !is_default(s, index, false) {
        let choice = maker.id.to_owned();
        line = line.child(make_default(format!("ai-use-{}", maker.id), choice, k));
    }
    Some(part.child(line))
}

pub(super) fn card(s: &App, index: usize, k: &Kit) -> El {
    let maker = &MAKERS[index];
    let held = s.set.ai.subs.account(index);
    let title = wrapping().gap(8.0).children(
        std::iter::once(
            text(maker.name)
                .font(face(14.0, 500.0))
                .color(k.c.text_base),
        )
        .chain(states(s, index, k)),
    );
    let news = held.news.as_ref().map(|words| {
        text(words.clone())
            .font(face(12.0, 500.0).lh(16.0))
            .color(k.c.success.fg)
            .wrap()
            .key(format!("ai-news-{}", maker.id))
    });
    let update = held.waiting && !held.seen.renewing;
    let update = update.then(|| {
        wrapping()
            .child(faint(t("A newer version is ready. It can bring new models."), k).shrink())
            .child(
                btn(None, t("Update now"), Look::Outline, true, k)
                    .key(format!("ai-update-{}", maker.id))
                    .on_press(move |s: &mut App| sub::look_for_newer(s, index, true)),
            )
    });
    let renewing = held.seen.renewing.then(|| {
        faint(
            t("Downloading a newer version. The current one keeps answering."),
            k,
        )
    });
    let usage = sub::signed(s, index).then(|| super::settings_usage::way(s, index, k));
    let line = || el().w_full().h(1.0).fill(k.c.border_muted);
    let key = key_part(s, index, k);
    ui::card(k)
        .w_full()
        .px(14.0)
        .py(12.0)
        .gap(10.0)
        .child(title)
        .child(trouble(s, index, k).unwrap_or_else(|| {
            faint(sentence(s, index), k).key(format!("ai-state-{}", maker.id))
        }))
        .children(renewing)
        .children(news)
        .children(update)
        .children(account_models(s, index, k))
        .children(actions(s, index, k))
        .children(usage.is_some().then(line))
        .children(usage)
        .children(key.is_some().then(line))
        .children(key)
        .key(format!("ai-card-{}", maker.id))
}
