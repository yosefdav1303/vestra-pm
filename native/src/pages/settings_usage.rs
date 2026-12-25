//! AI usage in Settings: a subscription's limits as its agent reports them, and the answers
//! and tokens that went through Vestra this month.

use std::sync::Mutex;

use chrono::{DateTime, Datelike, Local, TimeZone};
use rune::{El, col, el, row, text};
use rune_kit::Kit;
use serde_json::{Value, json};

use super::ai::MAKERS;
use super::parts::{Look, btn, face};
use crate::acp::usage::AiUsage;
use crate::i18n::t;
use crate::{App, ui};

const TALLY: &str = "ai.tally";

#[derive(Default)]
pub enum Meter {
    #[default]
    Unread,
    Reading(Option<AiUsage>),
    Read(AiUsage),
}

impl Meter {
    fn last(&self) -> Option<&AiUsage> {
        match self {
            Meter::Unread => None,
            Meter::Reading(last) => last.as_ref(),
            Meter::Read(usage) => Some(usage),
        }
    }
}

static READ: Mutex<Vec<(usize, AiUsage)>> = Mutex::new(Vec::new());

fn read(s: &mut App, index: usize) {
    let Some(root) = super::settings_sub::root() else {
        return;
    };
    let meter = std::mem::take(&mut s.set.ai.meters[index]);
    let last = match meter {
        Meter::Reading(_) => return s.set.ai.meters[index] = meter,
        Meter::Read(usage) => Some(usage),
        Meter::Unread => None,
    };
    s.set.ai.meters[index] = Meter::Reading(last);
    let work = move || {
        let usage = crate::acp::usage::read(&root, MAKERS[index].id);
        if let Ok(mut read) = READ.lock() {
            read.push((index, usage));
        }
        super::focus::wake_windows();
    };
    if std::thread::Builder::new()
        .name("ai-usage".into())
        .spawn(work)
        .is_err()
    {
        s.set.ai.meters[index] = Meter::Unread;
    }
}

/// Lands finished readings, and reads a signed-in provider the first time its card shows.
pub fn tick_usage(s: &mut App) -> bool {
    let read_now = READ
        .lock()
        .map(|mut read| std::mem::take(&mut *read))
        .unwrap_or_default();
    let mut changed = !read_now.is_empty();
    for (index, usage) in read_now {
        s.set.ai.meters[index] = Meter::Read(usage);
    }
    if s.page == crate::Page::Settings && s.set.section == super::settings::AI {
        for index in 0..MAKERS.len() {
            if matches!(s.set.ai.meters[index], Meter::Unread)
                && super::settings_sub::signed(s, index)
            {
                read(s, index);
                changed = true;
            }
        }
    }
    changed
}

/// "Resets 14:30" today, "Resets Tue 9 Dec" on another day; the provider gives epoch seconds or ISO time.
pub fn resets(at: &str, now: DateTime<Local>) -> String {
    let moment = at
        .parse::<i64>()
        .ok()
        .and_then(|seconds| Local.timestamp_opt(seconds, 0).single())
        .or_else(|| {
            DateTime::parse_from_rfc3339(at)
                .ok()
                .map(|moment| moment.with_timezone(&Local))
        });
    let Some(moment) = moment else {
        return String::new();
    };
    let day = moment.date_naive();
    let when = if day == now.date_naive() {
        moment.format("%H:%M").to_string()
    } else {
        let short = super::date_picker::short_day(day);
        format!("{} {short}", super::calendar::short_weekday(day))
    };
    t("Resets {0}").replace("{0}", &when)
}

/// The limit's name is translated; a model name after " · " stays as it is.
fn label(source: &str) -> String {
    let mut parts = source.split(" · ");
    let kind = t(parts.next().unwrap_or_default()).to_owned();
    parts.fold(kind, |name, part| format!("{name} · {part}"))
}

fn meters(usage: &AiUsage, k: &Kit) -> El {
    let now = Local::now();
    let mut list = col().w_full().gap(6.0).pt(2.0);
    for (index, window) in usage.windows.iter().enumerate() {
        let percent = window.percent.clamp(0.0, 100.0) as f32;
        let tone = if percent >= 90.0 {
            k.c.danger.fg
        } else if percent >= 60.0 {
            k.c.info.fg
        } else {
            k.c.success.fg
        };
        let bar = row()
            .grow(1.0)
            .w(0.0)
            .h(6.0)
            .radius(3.0)
            .clip_rounded(3.0)
            .fill(k.c.border_muted)
            .child(el().grow(percent.max(0.01)).w(0.0).h(6.0).fill(tone))
            .child(el().grow((100.0 - percent).max(0.01)).w(0.0).h(6.0));
        let note = window
            .resets_at
            .as_deref()
            .map(|at| resets(at, now))
            .unwrap_or_default();
        list = list.child(
            row()
                .w_full()
                .gap(10.0)
                .center_y()
                .child(
                    text(label(&window.label))
                        .font(face(12.0, 500.0))
                        .color(k.c.text_muted)
                        .w(150.0),
                )
                .child(bar)
                .child(
                    text(format!("{}%", percent.round()))
                        .font(face(12.0, 500.0))
                        .color(k.c.text_base)
                        .w(36.0),
                )
                .child(
                    text(note)
                        .font(face(12.0, 400.0))
                        .color(k.c.text_faint)
                        .w(110.0),
                )
                .key(format!("ai-meter-{index}")),
        );
    }
    list
}

/// The "Usage" row of a provider card, shown once the subscription is signed in.
pub(super) fn way(s: &App, index: usize, k: &Kit) -> El {
    let meter = &s.set.ai.meters[index];
    let reading = matches!(meter, Meter::Reading(_));
    let usage = meter.last();
    let mut head = row().gap(8.0).center_y().child(
        text(t("Usage"))
            .font(face(13.0, 500.0))
            .color(k.c.text_base),
    );
    if let Some(plan) = usage.and_then(|usage| usage.plan.as_deref()) {
        head = head.child(
            el().px(6.0)
                .py(1.0)
                .radius(4.0)
                .fill(k.c.surface_raised)
                .child(
                    text(plan.to_owned())
                        .font(face(12.0, 500.0))
                        .color(k.c.text_muted),
                ),
        );
    }
    let body = match usage {
        Some(usage) if usage.status == "ok" => meters(usage, k),
        _ => {
            // The provider's own message is English and technical, so the status decides.
            let words = t(match usage.map(|usage| usage.status.as_str()) {
                None => "Reading usage…",
                Some("signed_out") => "Sign in to see usage.",
                Some("unavailable") => "This provider did not report usage.",
                Some(_) => "Could not read the usage. Try Refresh in a moment.",
            });
            text(words)
                .font(face(12.0, 400.0).lh(16.0))
                .color(k.c.text_faint)
                .wrap()
        }
    };
    let id = MAKERS[index].id;
    row()
        .w_full()
        .gap(12.0)
        .child(col().grow(1.0).w(0.0).gap(4.0).child(head).child(body))
        .child(
            btn(Some(&ui::REFRESH), t("Refresh"), Look::Outline, true, k)
                .opacity(if reading { 0.5 } else { 1.0 })
                .key(format!("ai-usage-refresh-{id}"))
                .on_press(move |s: &mut App| read(s, index)),
        )
        .key(format!("ai-usage-{id}"))
}

fn month() -> String {
    let now = Local::now();
    format!("{}-{:02}", now.year(), now.month())
}

/// This month's answers and tokens per provider; another month's record starts from nothing.
pub fn tally(stored: &str, month: &str) -> Vec<(String, u64, u64)> {
    let Ok(saved) = serde_json::from_str::<Value>(stored) else {
        return Vec::new();
    };
    if saved["month"].as_str() != Some(month) {
        return Vec::new();
    }
    let Some(providers) = saved["providers"].as_object() else {
        return Vec::new();
    };
    providers
        .iter()
        .map(|(id, row)| {
            (
                id.clone(),
                row["chats"].as_u64().unwrap_or(0),
                row["tokens"].as_u64().unwrap_or(0),
            )
        })
        .collect()
}

pub fn tallied(stored: &str, month: &str, id: &str, tokens: Option<u64>) -> String {
    let mut rows = tally(stored, month);
    match rows.iter_mut().find(|row| row.0 == id) {
        Some(row) => {
            row.1 += 1;
            row.2 += tokens.unwrap_or(0);
        }
        None => rows.push((id.to_owned(), 1, tokens.unwrap_or(0))),
    }
    let providers: serde_json::Map<String, Value> = rows
        .into_iter()
        .map(|(id, chats, tokens)| (id, json!({ "chats": chats, "tokens": tokens })))
        .collect();
    json!({ "month": month, "providers": providers }).to_string()
}

/// Counts one answer received from a provider.
pub fn count(s: &mut App, id: &str, tokens: Option<u64>) {
    let value = tallied(
        &s.store.setting(TALLY).unwrap_or_default(),
        &month(),
        id,
        tokens,
    );
    s.store
        .write(move |connection| vestra_core::write_setting(connection, TALLY, &value));
}

pub fn grouped(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// The "Used in Vestra" card under the provider cards.
pub(super) fn card(s: &App, k: &Kit) -> El {
    let rows = tally(&s.store.setting(TALLY).unwrap_or_default(), &month());
    let mut body = ui::card(k).w_full().px(14.0).py(12.0).gap(8.0).child(
        row()
            .w_full()
            .center_y()
            .child(
                text(t("Used in Vestra"))
                    .font(face(13.0, 500.0))
                    .color(k.c.text_base)
                    .grow(1.0),
            )
            .child(
                text(t("This month"))
                    .font(face(12.0, 400.0))
                    .color(k.c.text_faint),
            ),
    );
    let faint = |words: String| {
        text(words)
            .font(face(12.0, 400.0).lh(16.0))
            .color(k.c.text_faint)
            .wrap()
    };
    let mut any = false;
    for maker in MAKERS.iter() {
        let Some((_, chats, tokens)) = rows.iter().find(|row| row.0 == maker.id) else {
            continue;
        };
        any = true;
        body = body.child(
            row()
                .w_full()
                .gap(10.0)
                .center_y()
                .child(
                    text(maker.name)
                        .font(face(12.0, 500.0))
                        .color(k.c.text_base)
                        .grow(1.0),
                )
                .child(faint(t("{0} answers").replace("{0}", &chats.to_string())))
                .child(
                    text(if *tokens > 0 {
                        t("{0} tokens").replace("{0}", &grouped(*tokens))
                    } else {
                        t("Tokens not reported").to_owned()
                    })
                    .font(face(12.0, 500.0))
                    .color(k.c.text_muted)
                    .w(150.0),
                )
                .key(format!("ai-tally-{}", maker.id)),
        );
    }
    if !any {
        body = body.child(faint(
            t("No answers from an AI provider yet this month.").to_owned(),
        ));
    }
    body.child(faint(
        t("Counted from the answers Vestra received. Kept on this computer only.").to_owned(),
    ))
    .key("ai-tally")
}

#[cfg(test)]
#[path = "settings_usage_tests.rs"]
mod tests;
