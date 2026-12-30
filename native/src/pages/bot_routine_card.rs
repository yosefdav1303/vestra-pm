//! A routine that waits for the user's yes: what it will do, when it starts, what it sends away
//! and where its results go. A change of a saved routine shows what is different instead.

use super::bot_model::{self, Shut};
use super::parts::face;
use crate::bots::{Impact, Job};
use crate::i18n::t;
use crate::{App, ui};
use rune::{El, col, icon, row, spacer, text};
use rune_kit::Kit;

fn line(name: &str, value: &str, last: bool, k: &Kit) -> El {
    let line = row()
        .w_full()
        .py(9.)
        .gap(20.)
        .items_start()
        .child(text(name.to_owned()).font(face(13., 400.).lh(18.)).color(k.c.text_muted))
        .child(spacer())
        .child(text(value.to_owned()).font(face(13., 500.).lh(18.)).color(k.c.text_base).wrap().shrink());
    if last { line } else { line.border_sides([0., 0., 1., 0.], k.c.border_muted) }
}

fn frame(title: &str, k: &Kit) -> El {
    col().w_full().max_w(720.).px(18.).py(14.).gap(4.).radius(14.).fill(k.c.layer_02.alpha(0.55)).border(1., k.c.border_base).child(
        row()
            .w_full()
            .gap(10.)
            .pb(4.)
            .child(row().h(20.).center_y().child(icon(&ui::CLOCK, 16.).color(k.c.text_base)))
            .child(text(title.to_owned()).font(face(14., 650.).lh(20.)).color(k.c.text_base).wrap().grow(1.).w(0.)),
    )
}

fn model(s: &App, job: &Job) -> String {
    if job.id!=0{
        match super::routine_model::policy(s,job.id){
            Ok(policy)=>{if let Some(to)=policy.primary{
                let primary=super::assistant_view::maker_and_model(s,&to);
                return match policy.fallback{
                    Some(fallback)=>format!("{primary} · {}: {}",t("Fallback model"),super::assistant_view::maker_and_model(s,&fallback)),
                    None=>primary,
                }
            }},
            Err(_)=>return t("Routine model settings could not be read. Reset to follow chat before running.").into(),
        }
    }
    match bot_model::line(s, job.bot) {
        Ok(line) => line.to.model,
        Err(_) if job.hunt().is_some() => t("None connected. It works without one, only without the bot’s advice.").into(),
        Err(Shut::NoModel) => t("None yet. Choose one in the bot profile before the first run.").into(),
        Err(_) => t("Not connected. Check it in Settings before the first run.").into(),
    }
}

/// The parts of a routine the user agrees to.
fn facts(s: &App, job: &Job) -> Vec<(&'static str, String)> {
    let now = chrono::Local::now();
    let ask = job.ask().cloned().unwrap_or_default();
    let terms: Vec<&str> = ask.terms().collect();
    let mut facts = vec![("Runs", job.plan(now))];
    if job.id == 0 {
        facts.extend(job.upcoming(now).map(|first| ("Starts", first)));
    } else {
        facts.extend(job.upcoming(now).map(|next| ("Next run", next)));
    }
    if !terms.is_empty() {
        facts.push(("Search words", terms.join(", ")));
    }
    if let Some(hunt) = job.hunt() {
        if !hunt.first.is_empty() {
            facts.push(("Comes first", hunt.first.join(", ")));
        }
        if !hunt.without.is_empty() {
            facts.push(("Left out", hunt.without.join(", ")));
        }
        let mut reads = t("Public job pages from the search and career sites").to_owned();
        if !hunt.links.is_empty() {
            reads.push_str(&format!(", {}", t("{0} links you gave").replace("{0}", &hunt.links.len().to_string())));
        }
        facts.push(("Reads", reads));
        facts.push(("Sends to", t("This conversation").to_owned()));
        facts.push(("Notification", t("Only when a job is new, changed or closed").to_owned()));
    } else {
        facts.push(("Reads", job.reading()));
        facts.push(("Sends to", t("Vestra Bot, with a notification").to_owned()));
    }
    facts.push(("Model", model(s, job)));
    if let Some(db) = s.store.reader() {
        facts.push(("Token estimate", crate::bots::events::estimate_words(db, job)));
    }
    facts
}

/// What of it leaves this device.
fn sharing(job: &Job) -> String {
    let ask = job.ask().cloned().unwrap_or_default();
    let mut words = Vec::new();
    if ask.hunt.is_some() {
        words.push(t("Vestra searches and opens public pages on this schedule without asking again. Only the search words above are sent, sites that forbid automatic reading are skipped and named, and it never signs in."));
        words.push(t("Facts about new jobs go to the bot’s model for its advice."));
    } else if ask.terms().next().is_some() {
        words.push(t("Vestra searches the public web on this schedule. Only the search words above are sent there."));
    }
    if ask.reads {
        words.push(t("What it reads goes to the bot’s model."));
    }
    words.push(t("Vestra must be running on this device."));
    words.join(" ")
}

fn small(words: &str, k: &Kit) -> El {
    text(words.to_owned()).font(face(12., 400.).lh(17.)).color(k.c.text_muted).wrap().w_full()
}

/// A new routine, before and after it was approved.
pub(super) fn offer(s: &App, job: &Job, k: &Kit) -> El {
    let ask = job.ask().cloned().unwrap_or_default();
    let title = job.short();
    let mut body = frame(&title, k);
    // The name is only the start of a longer instruction, so the rest stands under it.
    if ask.what.trim() != title {
        let rest = ask.what.trim().strip_prefix(title.as_str()).unwrap_or(&ask.what).trim();
        body = body.child(text(rest.to_owned()).font(face(13., 400.).lh(20.)).color(k.c.text_base).wrap().w_full().pb(4.));
    }
    let facts = facts(s, job);
    let last = facts.len() - 1;
    body = body.children(facts.iter().enumerate().map(|(at, (name, value))| line(t(name), value, at == last, k)));
    if let Some(hunt) = job.hunt().filter(|_| job.id == 0) {
        let greet = hunt.greet;
        let words = t("The first look is only kept to compare with. Send its summary too");
        body = body.child(
            row()
                .w_full()
                .py(8.)
                .gap(12.)
                .center_y()
                .child(text(words).font(face(13., 400.).lh(18.)).color(k.c.text_base).wrap().grow(1.).w(0.))
                .child(
                    super::settings::toggle(greet, words, k)
                        .key("hunt-greet")
                        .on_press(move |s: &mut App| super::bot_requests::greet(s, !greet)),
                ),
        );
    }
    body.child(small(&sharing(job), k).pt(4.))
}

/// What a change does, with anything newly shared on its own.
pub(super) fn change(job: &Job, impact: &Impact, k: &Kit) -> El {
    let mut body = frame(&job.short(), k);
    let faint = |words: &str| text(words.to_owned()).font(face(13., 400.).lh(19.)).color(k.c.text_muted).wrap().w_full();
    if !impact.shared.is_empty() {
        let shared = impact.shared.iter().map(|words| {
            text(words.clone()).font(face(13., 400.).lh(19.)).color(k.c.text_base).wrap().w_full()
        });
        body = body.child(
            col()
                .key("routine-shares-more")
                .w_full()
                .pb(10.)
                .border_sides([0., 0., 1., 0.], k.c.border_muted)
                .gap(3.)
                .child(
                    row()
                        .gap(8.)
                        .center_y()
                        .child(icon(&ui::INFO, 14.).color(ui::rgb("#e0a458")))
                        .child(text(t("This shares more than you approved")).font(face(13., 600.).lh(18.)).color(k.c.text_base)),
                )
                .children(shared),
        );
    }
    for (at, each) in impact.changes.iter().enumerate() {
        let none = |words: &str| if words.is_empty() { t("Not used").to_owned() } else { words.to_owned() };
        // Of an instruction only the differing sentences come, so one side can have none.
        let side = |words: &str, value: &String| {
            (each.name != "Instructions" || !value.is_empty()).then(|| faint(&t(words).replace("{0}", &none(value))))
        };
        let mut part = col()
            .w_full()
            .py(9.)
            .gap(3.)
            .child(text(t(each.name)).font(face(13., 600.).lh(18.)).color(k.c.text_base))
            .children(side("Before: {0}", &each.before))
            .children(side("After: {0}", &each.after).map(|line| line.color(k.c.text_base)));
        if at + 1 < impact.changes.len() {
            part = part.border_sides([0., 0., 1., 0.], k.c.border_muted);
        }
        body = body.child(part);
    }
    body
}

/// What the button that saves a change says.
pub(super) fn consent(impact: &Impact) -> &'static str {
    if impact.shared.is_empty() { "Save changes" } else { "Allow and save" }
}

#[cfg(test)]
#[path = "bot_routine_card_tests.rs"]
mod tests;
