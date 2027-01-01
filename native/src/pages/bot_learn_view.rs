//! How a bot learns and the ways of working it has, in its profile.

use super::bot_learn::{self as learning, Mode};
use super::bot_view::{hint, label};
use super::parts::{Look, btn, face, segment, segments, tool};
use crate::bots::Skill;
use crate::i18n::t;
use crate::{App, ui};
use chrono::{Local, TimeZone};
use rune::{El, TextEdit, col, icon, row, spacer, text};
use rune_kit::{Kit, TextArea, TextInput};

fn section(title: &str, k: &Kit) -> El {
    col().w_full().gap(7.0).child(label(title, k))
}

/// Whether the bot asks before it keeps a way of working, keeps it by itself or learns none.
pub(super) fn mode(s: &App, k: &Kit) -> El {
    let now = learning::mode(s);
    let words = |mode: Mode| match mode {
        Mode::Ask => "Ask first",
        Mode::Auto => "Automatic",
        Mode::Off => "Off",
    };
    let choices = Mode::ALL.map(|(mode, id)| {
        segment(t(words(mode)), mode == now, k)
            .key(format!("bot-learns-{id}"))
            .on_press(move |s: &mut App| learning::set_mode(s, mode))
    });
    let about = match now {
        Mode::Ask => "It notes what you correct in chat, and asks once before a repeated way of working becomes a skill.",
        Mode::Auto => "Automatic review requires independent evidence and explicit reviewer consent.",
        Mode::Off => "It only keeps what you tell it to remember.",
    };
    section(t("How it learns"), k)
        .child(row().w_full().child(segments(k).children(choices)))
        .child(hint(t(about), k))
        .children((now!=Mode::Off).then(||super::skill_review::routine_focus_panel(s,k)).flatten())
        .children((now == Mode::Auto).then(|| {
            let message = match learning::pending(s) {
                Some(n) => t("Pending skill reviews: {0}").replace("{0}", &n.to_string()),
                None => t("Skill review candidate could not be saved.").to_owned(),
            };
            hint(&message, k).key("bot-skill-review-pending")
        }))
        .children((now == Mode::Auto).then(|| super::skill_review::reviewer_panel(s,k)))
}

/// Every way of working, each a press away from its steps.
pub(super) fn list(s: &App, k: &Kit) -> El {
    let rows: Vec<El> = learning::kept(s)
        .iter()
        .map(|skill| {
            let id = skill.id;
            let name = learning::name(skill).to_owned();
            let version = t("Version {0}").replace("{0}", &skill.active.unwrap_or_default().to_string());
            let under = if skill.paused { format!("{} · {version}", t("Paused")) } else { version };
            super::assistant_side::kept_row(&name, Some(&under), k)
                .key(format!("bot-skill-{id}"))
                .px(8.0)
                .ml(-8.0)
                .radius(8.0)
                .hover_fill(k.c.hover)
                .role("button")
                .label(format!("{}: {name}", t("Skill")))
                .focusable(true)
                .press_on_return()
                .child(icon(&ui::CHEVRON_RIGHT, 14.0).color(k.c.text_faint))
                .on_press(move |s: &mut App| {
                    s.bot_ui.learn = learning::Panel { open: Some(id), ..Default::default() };
                })
        })
        .collect();
    let list = section(t("Skills"), k)
        .child(btn(None,"Explore / Jelajahi",Look::Outline,true,k).key("bot-marketplace-open").on_press(learning::market_open))
        .children(learning::template_market_available(s).then(||btn(None,"Explore workflow templates / Jelajahi template",Look::Outline,true,k)
        .key("bot-template-marketplace-open").on_press(learning::template_market_open)));
    let rejected: Vec<El> = s
        .store
        .root
        .as_deref()
        .map(|root| crate::bots::skill_files::load(root, s.bot_ui.active).rejected)
        .unwrap_or_default()
        .into_iter()
        .map(|skill| {
            hint(&format!("/{}: {}", skill.folder, t(&skill.reason)), k)
                .color(k.c.danger.fg)
                .key(format!("bot-skill-rejected-{}", skill.folder))
        })
        .collect();
    if rows.is_empty() {
        let empty = rejected.is_empty().then(|| hint(t("Nothing yet. A way of working you correct a few times can become a skill."), k));
        return list.children(empty).children(rejected);
    }
    list.child(col().w_full().children(rows).children(rejected))
}

/// The open way of working. It takes the place of the profile until the user goes back.
pub(super) fn open(s: &App, k: &Kit) -> Option<El> {
    if let Some(catalog)=marketplace(s,k){return Some(catalog)}
    if let Some(templates)=template_market(s,k){return Some(templates)}
    let id = s.bot_ui.learn.open?;
    let kept = learning::kept(s);
    let skill = kept.iter().find(|skill| skill.id == id)?;
    let held = skill.active.and_then(|number| skill.version(number))?;
    let back = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            tool(&ui::ARROW_LEFT, t("Back to Bot profile"), false, k)
                .key("bot-skill-back")
                .on_press(|s: &mut App| s.bot_ui.learn = Default::default()),
        )
        .child(text(held.body.name.clone()).font(ui::display(18.0, 750.0)).color(k.c.text_base).wrap().grow(1.0).w(0.0));
    let mut parts = vec![back];
    if skill.paused {
        parts.push(hint(t("Paused. It does not go along with your messages until you resume it."), k));
    }
    if !held.body.purpose.is_empty() {
        parts.push(section(t("When it is used"), k).child(hint(&held.body.purpose, k)));
    }
    let managed=learning::markdown(s,id);
    if let Some(warning)=learning::managed_warning(s,id) {parts.push(hint(&warning,k));}
    if let Some(raw)=managed.as_deref() {
        parts.push(section(t("Markdown"),k).child(markdown_editor(s,raw,k)));
    } else {
        parts.push(section(t("Steps"), k).child(steps(s, &held.body.steps, k)));
    }
    if let (Some(old),Some(c))=(managed.as_deref(),learning::permission_proposal(s,id)){
        parts.push(section(t("Sensitive skill permission"),k).key("bot-skill-permission-diff")
            .child(hint(&format!("{} · {} · v{}",super::bot_view::name(s),t(c.permission.label()),c.base),k))
            .child(hint(&format!("SHA-256: {}",c.digest),k))
            .child(hint(&learning::line_diff(old,&c.raw),k))
            .child(hint(t("Sensitive declaration only; each action still needs approval."),k)));
    }
    let more = held.body.limits.iter().chain(&held.body.stops);
    let more: Vec<El> = more.map(|line| hint(line, k)).collect();
    if !more.is_empty() {
        parts.push(section(t("It asks you when"), k).children(more));
    }
    if managed.is_some(){
        if let Some(current)=learning::performance(s,id,held.number){
            let words=match (current.comparable_success,held.base.and_then(|base|learning::performance(s,id,base))){
                (Some(now),Some(prior)) if prior.route==current.route&&prior.comparable_success.is_some() =>
                    t("Current {0}/10, previous {1}/10 verified comparable uses.").replace("{0}",&now.to_string()).replace("{1}",&prior.comparable_success.unwrap().to_string()),
                (Some(now),None)=>t("{0}/10 verified uses; no comparable previous version.").replace("{0}",&now.to_string()),
                _=>t("Insufficient comparable evidence: {0}/10 ordinary uses, {1} verified.").replace("{0}",&current.observations.to_string()).replace("{1}",&current.verified.to_string()),
            };
            parts.push(section(t("Skill performance"),k).child(hint(&words,k).key("bot-skill-performance")));
        }
        let changes=learning::changelog(s,id);
        if !changes.is_empty(){
            let rows=changes.into_iter().map(|(version,base,operation,_)|{
                let label=t(match operation.as_str(){
                    "reviewed-publish"=>"Reviewed and activated",
                    "reviewed-publish-routine"=>"Verified routine skill activated",
                    "disk-edit"=>"Edited on disk",
                    "markdown-edit"=>"Edited in Markdown",
                    "permission-accepted"=>"Sensitive declaration accepted in Notch",
                    "switch"=>"Selected version",
                    "legacy-mirror"=>"Existing approved version mirrored",
                    "rollback-performance"=>"Automatic rollback after measured decline",
                    "rollback-retest"=>"Automatic rollback after independent retest failure",
                    "rollback-inactive"=>"Disabled after failed retest",
                    _=>"Saved skill version",
                });
                let line=if let Some(base)=base{format!("{}: v{base} → v{version}",label)}else{format!("{}: v{version}",label)};
                hint(&line,k)
            }).collect::<Vec<_>>();
            parts.push(section(t("Skill changelog"),k).children(rows));
        }
    }
    if let Some(retest)=super::skill_active_retest::panel(s,k,id,held.number){parts.push(retest);}
    parts.push(section(t("Versions"), k).child(versions(s,skill,k)));
    if let Some(other)=s.bot_ui.learn.compare.and_then(|n|skill.version(n)) {
        let old=learning::version_markdown(s,id,other.number).unwrap_or_else(||other.body.steps.join("\n"));
        let now=managed.clone().unwrap_or_else(||held.body.steps.join("\n"));
        let diff=learning::line_diff(&old,&now);
        let shown=if diff.is_empty(){t("No line changes.")}else{diff.as_str()};
        parts.push(section(t("Version changes"),k).key("bot-skill-diff").child(hint(shown,k)));
    }
    parts.push(buttons(s, skill, &held.body.steps, k));
    Some(col().key("bot-skill-open").w_full().gap(22.0).children(parts))
}

fn markdown_editor(s:&App,raw:&str,k:&Kit)->El {
    if let Some(edit)=&s.bot_ui.learn.markdown {
        return col().w_full().gap(8.0).child(
            TextArea::new(edit).width(None).auto_grow(8,360)
                .max_height(240.0).scroll_bar(true).reveal_caret_on_focus(true).label(t("Markdown"))
                .on_edit(|s:&mut App|s.bot_ui.learn.markdown.get_or_insert_with(||TextEdit::new("")))
                .build(k).key("bot-skill-markdown")
        ).child(row().gap(8.0)
            .child(btn(None,t("Save"),Look::Primary,true,k).key("bot-skill-markdown-save").on_press(learning::save_markdown))
            .child(btn(None,t("Cancel"),Look::Ghost,true,k).key("bot-skill-markdown-cancel").on_press(|s:&mut App|s.bot_ui.learn.markdown=None)));
    }
    text(raw.to_owned()).font(face(13.0,400.0)).color(k.c.text_base).wrap()
}

fn steps(s: &App, steps: &[String], k: &Kit) -> El {
    if let Some(edit) = &s.bot_ui.learn.steps {
        return col()
            .w_full()
            .gap(8.0)
            .child(
                TextArea::new(edit)
                    .width(None)
                    .auto_grow(4, 260)
                    .placeholder(t("One step on each line"))
                    .on_edit(|s: &mut App| s.bot_ui.learn.steps.get_or_insert_with(|| TextEdit::new("")))
                    .build(k)
                    .key("bot-skill-steps"),
            )
            .child(
                row()
                    .gap(8.0)
                    .child(btn(None, t("Save"), Look::Primary, true, k).key("bot-skill-save").on_press(learning::save_steps))
                    .child(btn(None, t("Cancel"), Look::Ghost, true, k).key("bot-skill-cancel").on_press(|s: &mut App| {
                        (s.bot_ui.learn.steps, s.bot_ui.error) = (None, None);
                    })),
            );
    }
    let line = |(at, step): (usize, &String)| {
        let words = |words: String| text(words).font(face(13.0, 400.0).lh(19.0)).color(k.c.text_base);
        row()
            .w_full()
            .gap(8.0)
            .child(words(format!("{}.", at + 1)).color(k.c.text_muted))
            .child(words(step.clone()).wrap().grow(1.0).w(0.0))
    };
    col().w_full().gap(6.0).children(steps.iter().enumerate().map(line).collect::<Vec<_>>())
}

/// Where a version came from, in the user's words for it.
fn why(origin: &crate::bots::Origin, base: Option<i64>) -> &'static str {
    match (origin.manual, base) {
        (true, _) => "You edited it",
        (false, None) => "From your corrections",
        (false, Some(_)) => "From a later correction",
    }
}

fn versions(_s:&App,skill: &Skill, k: &Kit) -> El {
    let id = skill.id;
    let rows = skill.versions.iter().rev().filter(|version| version.approved).map(|version| {
        let number = version.number;
        let day = Local.timestamp_opt(version.at, 0).single().filter(|_| version.at > 0);
        let day = day.map(|at| crate::bots::day_words(at.date_naive(), Local::now().date_naive()));
        let name = t("Version {0}").replace("{0}", &number.to_string());
        let title = day.map_or(name.clone(), |day| format!("{name} · {day}"));
        let end = if skill.active == Some(number) {
            hint(t("In use"), k)
        } else {
            btn(None, t("Use this"), Look::Outline, true, k)
                .key(format!("bot-skill-use-{number}"))
                .on_press(move |s: &mut App| {
                    s.bot_ui.learn.steps = None;
                    s.bot_ui.learn.markdown = None;
                    s.bot_ui.learn.compare = None;
                    learning::switch(s, id, number);
                })
        };
        let compare=(skill.active!=Some(number)).then(||btn(None,t("Compare"),Look::Ghost,true,k)
            .key(format!("bot-skill-compare-{number}")).on_press(move |s:&mut App|{s.bot_ui.learn.compare=if s.bot_ui.learn.compare==Some(number){None}else{Some(number)}}));
        super::assistant_side::kept_row(&title, Some(t(why(&version.origin, version.base))), k).children(compare).child(end)
    });
    col().w_full().children(rows.collect::<Vec<_>>())
}

fn buttons(s: &App, skill: &Skill, steps: &[String], k: &Kit) -> El {
    let (id, paused) = (skill.id, skill.paused);
    let line = row().w_full().gap(8.0).center_y().flex_wrap();
    let markdown=learning::markdown(s,id);
    if s.bot_ui.learn.deleting {
        return line
            .child(hint(t(if markdown.is_some(){"Delete this skill and its versions from the bot? Its local file is retained as a backup."}else{"Delete this skill with all its versions?"}), k))
            .child(spacer())
            .child(btn(None, t("Cancel"), Look::Ghost, true, k).key("bot-skill-keep").on_press(|s: &mut App| {
                s.bot_ui.learn.deleting = false;
            }))
            .child(
                btn(None, t("Delete"), Look::Danger, true, k)
                    .key("bot-skill-delete-now")
                    .on_press(move |s: &mut App| learning::forget(s, id)),
            );
    }
    let words = steps.join("\n");
    let edit = if let Some(raw)=markdown.clone(){
        s.bot_ui.learn.markdown.is_none().then(||btn(Some(&ui::PENCIL),t("Edit Markdown"),Look::Outline,true,k)
            .key("bot-skill-edit").on_press(move |s:&mut App|{
                let mut edit=TextEdit::new(&raw);edit.focused=true;s.bot_ui.learn.markdown=Some(edit);
            }))
    }else{
        s.bot_ui.learn.steps.is_none().then(|| {
            btn(Some(&ui::PENCIL), t("Edit steps"), Look::Outline, true, k).key("bot-skill-edit").on_press(move |s: &mut App| {
                let mut edit = TextEdit::new(&words);
                edit.focused = true;
                s.bot_ui.learn.steps = Some(edit);
            })
        })
    };
    let (glyph, name) = if paused { (&ui::PLAY, "Resume") } else { (&ui::PAUSE, "Pause") };
    line.children(edit)
        .children(markdown.is_some().then(||btn(None,t("Open in Explorer"),Look::Outline,true,k).key("bot-skill-explorer")
            .on_press(move |s:&mut App|learning::open_managed_folder(s,id))))
        .child(
            btn(Some(glyph), t(name), Look::Outline, true, k)
                .key("bot-skill-pause")
                .on_press(move |s: &mut App| learning::pause(s, id, !paused)),
        )
        .child(
            btn(Some(&ui::TRASH), t("Delete skill"), Look::Danger, true, k)
                .key("bot-skill-delete")
                .on_press(|s: &mut App| s.bot_ui.learn.deleting = true),
        )
}

fn template_market(s:&App,k:&Kit)->Option<El>{
    if !learning::template_market_available(s){return None}
    let shelf=s.bot_ui.learn.templates.as_ref()?;
    let back=tool(&ui::ARROW_LEFT,t("Back to Bot profile"),false,k)
        .key("bot-template-back").on_press(|s:&mut App|s.bot_ui.learn=Default::default());
    let mut pane=col().key("bot-template-market").w_full().gap(12.)
        .child(row().gap(8.).center_y().child(back).child(text("Explore workflow templates / Jelajahi template").font(ui::display(18.,750.)).color(k.c.text_base).wrap()));
    if let Some(review)=&shelf.review{
        pane=pane.child(hint(&format!("Destination: new workspace-global Canvas · {}. Visible to the local workspace owner; not a per-bot private file.",review.title),k))
            .child(hint("Editable draft only. No configured trigger, Bot Step, model, script or network; installing does not run or enable anything. Add an approved Bot Step and separately review live execution to use it beyond a local dry run.",k))
            .child(hint(&format!("Exact graph SHA-256: {}",review.digest),k))
            .child(col().key("bot-template-full-preview").w_full().gap(2.).children(review.raw.lines().map(|line|
                text(if line.is_empty(){" ".to_owned()}else{line.to_owned()}).font(face(12.,400.)).color(k.c.text_base).w_full().wrap())))
            .child(row().gap(8.).flex_wrap()
                .child(btn(None,t("Cancel"),Look::Ghost,true,k).key("bot-template-cancel").on_press(learning::template_market_cancel))
                .child(btn(None,"Create local Canvas copy / Buat salinan",Look::Primary,true,k)
                    .key("bot-template-confirm").on_press(learning::template_market_confirm)));
        return Some(pane)
    }
    pane=pane.child(hint("Curated native workflow drafts, for the unrestricted Vestra owner only. Preview every node, parameter, edge and limit before creating a new local copy.",k))
        .children(shelf.notice.as_ref().map(|notice|hint(notice,k).key("bot-template-notice")))
        .child(TextInput::new(&shelf.query).width(None).placeholder("Search workflow templates / Cari template")
            .on_edit(|s:&mut App|&mut s.bot_ui.learn.templates.as_mut().expect("open template catalog").query)
            .build(k).key("bot-template-search"));
    pane=pane.child(row().gap(6.).flex_wrap().children([None,Some("Notes"),Some("Exports")].into_iter().map(|category|
        segment(category.unwrap_or("All"),shelf.category==category,k)
            .key(format!("bot-template-tag-{}",category.unwrap_or("All").to_lowercase()))
            .on_press(move|s:&mut App|{if let Some(shelf)=s.bot_ui.learn.templates.as_mut(){shelf.category=category;}}))));
    let entries=learning::template_market_entries(&shelf.query.text,shelf.category);
    if entries.is_empty(){pane=pane.child(hint("No matching workflow templates.",k));}
    for entry in entries{
        let id=entry.id;
        pane=pane.child(col().w_full().gap(5.)
            .child(label(entry.title,k)).child(hint(&format!("{} · {}",entry.category,entry.about),k))
            .child(btn(None,"Preview complete graph",Look::Outline,true,k)
                .key(format!("bot-template-preview-{id}"))
                .on_press(move|s:&mut App|learning::template_market_preview(s,id))));
    }
    Some(pane)
}

fn marketplace(s:&App,k:&Kit)->Option<El>{
    let m=s.bot_ui.learn.market.as_ref()?;
    let back=tool(&ui::ARROW_LEFT,t("Back to Bot profile"),false,k)
        .key("bot-marketplace-back").on_press(|s:&mut App|s.bot_ui.learn=Default::default());
    let mut pane=col().w_full().gap(12.).child(row().gap(8.).center_y().child(back)
        .child(text("Explore / Jelajahi").font(ui::display(18.,750.)).color(k.c.text_base)));
    if let Some(p)=&m.preview{
        let scope=p.project.map_or_else(||"All work for this bot".to_owned(),|id|
            format!("Project: {}",s.store.project_name(Some(id)).unwrap_or("Unavailable")));
        let lines=p.raw.lines().map(|line|text(if line.is_empty(){" ".to_owned()}else{line.to_owned()})
            .font(face(12.,400.)).color(k.c.text_base).w_full().wrap());
        pane=pane.child(hint(&format!("Install to: {} · {}",p.bot_name,scope),k))
            .child(hint("Local editable SKILL.md. No permissions, scripts, download or model request. Installing activates this instruction for this bot only.",k))
            .child(hint(&format!("SHA-256: {}",crate::bots::skill_files::digest(&p.raw)),k))
            .child(col().w_full().gap(2.).key("bot-marketplace-full-preview").children(lines))
            .child(row().gap(8.).flex_wrap()
                .child(btn(None,t("Cancel"),Look::Ghost,true,k).key("bot-marketplace-cancel").on_press(learning::market_cancel))
                .child(btn(None,"Install to Bot / Pasang ke Bot",Look::Primary,true,k)
                    .key("bot-marketplace-confirm").on_press(learning::market_install)));
        return Some(pane)
    }
    pane=pane.child(hint("Curated built-in skills. Search, preview the complete local file, then confirm installation.",k))
        .child(TextInput::new(&m.query).width(None).placeholder("Search skills / Cari skill")
            .on_edit(|s:&mut App|&mut s.bot_ui.learn.market.as_mut().expect("open catalog").query)
            .build(k).key("bot-marketplace-search"));
    let filters=[None,Some("Writing"),Some("Review"),Some("Analysis")];
    pane=pane.child(row().gap(6.).flex_wrap().children(filters.into_iter().map(|tag|
        segment(tag.unwrap_or("All"),m.tag==tag,k)
            .key(format!("bot-marketplace-tag-{}",tag.unwrap_or("All").to_lowercase()))
            .on_press(move|s:&mut App|{if let Some(m)=s.bot_ui.learn.market.as_mut(){m.tag=tag;}}))));
    let entries=learning::marketplace_entries(&m.query.text,m.tag);
    if entries.is_empty(){pane=pane.child(hint("No matching skills.",k));}
    for (id,tag,body) in entries{
        pane=pane.child(col().w_full().gap(5.)
            .child(label(&body.name,k)).child(hint(&format!("{tag} · {}",body.purpose),k))
            .child(btn(None,"Preview SKILL.md",Look::Outline,true,k)
                .key(format!("bot-marketplace-preview-{id}"))
                .on_press(move|s:&mut App|learning::market_preview(s,id))));
    }
    Some(pane)
}
