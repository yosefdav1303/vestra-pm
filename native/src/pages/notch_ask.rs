//! The Notch's Ask and Translate tabs: quick answers and translations without opening Vestra.
//! Ask tries a local math evaluation first — no tokens, no network — and falls back to the
//! provider the Assistant uses. Translate renders the other direction of Indonesian/English.

use std::sync::mpsc::TryRecvError;

use rune::{Color, El, col, el, row, text};
use rune_kit::{Kit, TextInput};

use super::notch::{INK, face, ink};
use crate::App;
use crate::i18n::t;
use crate::ui;

const ASK_PROMPT: &str = "You are a quick-answer bar inside a productivity notch. Answer in at most 4 short sentences, plain text, in the user language. No markdown.";
const TRANSLATE_PROMPT: &str = "You are a translator inside a productivity notch. If the text is Indonesian, translate it to English; otherwise translate it to Indonesian. Output only the translation — no notes, no quotes, no alternatives.";
const TR_LIMIT: usize = 800;

/// The whole question as a number, when it is pure arithmetic: `25*4`, `(3+2)^2 / 5`.
/// Anything with letters falls through to the provider.
pub(super) fn math_answer(question: &str) -> Option<String> {
    let expr: String = question
        .replace(',', ".")
        .replace(['x', 'X'], "*")
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    let expr = expr.strip_suffix('=').unwrap_or(&expr);
    if expr.is_empty()
        || !expr.bytes().any(|b| b.is_ascii_digit())
        || !expr.bytes().any(|b| matches!(b, b'+' | b'-' | b'*' | b'/' | b'%' | b'^'))
        || !expr
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'+' | b'-' | b'*' | b'/' | b'%' | b'^' | b'(' | b')' | b'.'))
    {
        return None;
    }
    let mut parser = Parser::new(expr);
    let value = parser.expr().ok()?;
    parser.done().then_some(value)?;
    if !value.is_finite() {
        return None;
    }
    let rounded = (value * 1e10).round() / 1e10;
    if rounded == rounded.trunc() && rounded.abs() < 1e15 {
        return Some(format!("{}", rounded as i64));
    }
    Some(format!("{rounded}"))
}

struct Parser<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Parser<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            bytes: text.as_bytes(),
            at: 0,
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    fn take(&mut self, byte: u8) -> bool {
        if self.peek() == Some(byte) {
            self.at += 1;
            true
        } else {
            false
        }
    }

    fn done(&self) -> bool {
        self.at == self.bytes.len()
    }

    fn expr(&mut self) -> Result<f64, ()> {
        let mut value = self.term()?;
        loop {
            if self.take(b'+') {
                value += self.term()?;
            } else if self.take(b'-') {
                value -= self.term()?;
            } else {
                return Ok(value);
            }
        }
    }

    fn term(&mut self) -> Result<f64, ()> {
        let mut value = self.power()?;
        loop {
            if self.take(b'*') {
                value *= self.power()?;
            } else if self.take(b'/') {
                let divisor = self.power()?;
                if divisor == 0.0 {
                    return Err(());
                }
                value /= divisor;
            } else if self.take(b'%') {
                let divisor = self.power()?;
                if divisor == 0.0 {
                    return Err(());
                }
                value %= divisor;
            } else {
                return Ok(value);
            }
        }
    }

    fn power(&mut self) -> Result<f64, ()> {
        let base = self.unary()?;
        if self.take(b'^') {
            let exponent = self.power()?;
            return Ok(base.powf(exponent));
        }
        Ok(base)
    }

    fn unary(&mut self) -> Result<f64, ()> {
        if self.take(b'-') {
            return Ok(-self.unary()?);
        }
        if self.take(b'+') {
            return self.unary();
        }
        self.atom()
    }

    fn atom(&mut self) -> Result<f64, ()> {
        if self.take(b'(') {
            let value = self.expr()?;
            return if self.take(b')') { Ok(value) } else { Err(()) };
        }
        let start = self.at;
        while let Some(b) = self.peek() {
            if b.is_ascii_digit() || b == b'.' {
                self.at += 1;
            } else {
                break;
            }
        }
        if start == self.at {
            return Err(());
        }
        std::str::from_utf8(&self.bytes[start..self.at])
            .ok()
            .and_then(|text| text.parse::<f64>().ok())
            .filter(|value| value.is_finite())
            .ok_or(())
    }
}

/// A notch window never visits Settings, so its copy of the provider choice can be empty;
/// read the saved choice — or any maker holding a key — before routing.
fn ensure_provider(s: &mut App) {
    if !s.chat.provider.is_empty() {
        return;
    }
    if let Some(choice) = s.store.setting(super::ai::CHOICE) {
        s.chat.provider = choice;
        return;
    }
    for maker in super::ai::MAKERS.iter() {
        if matches!(super::ai::key(maker.id), Ok(Some(_))) {
            s.chat.provider = maker.id.to_owned();
            return;
        }
    }
}

fn route_for(s: &mut App) -> Result<super::ai::Route, String> {
    ensure_provider(s);
    match super::ai::route(s) {
        Ok(Some(route)) => Ok(route),
        Ok(None) => Err(t("Set a model in Assistant first.").to_owned()),
        Err(error) => Err(error),
    }
}

pub fn ask_submit(s: &mut App, _tx: &mut rune::Tx) {
    let question = s.island.ask_input.text.trim().to_owned();
    if question.is_empty() || s.island.ask_busy {
        return;
    }
    if let Some(answer) = math_answer(&question) {
        s.island.ask_answer = answer;
        return;
    }
    s.island.ask_answer = String::new();
    s.island.ask_error = None;
    let route = match route_for(s) {
        Ok(route) => route,
        Err(error) => {
            s.island.ask_error = Some(error);
            return;
        }
    };
    let (reply, inbox) = std::sync::mpsc::channel();
    let work = move || {
        let result = super::ai::send(&route, ASK_PROMPT, &question, &[]).map(|(answer, _)| answer);
        reply.send(result).ok();
        super::focus::wake_windows();
    };
    if let Err(error) = std::thread::Builder::new()
        .name("notch-ask".into())
        .spawn(work)
    {
        s.island.ask_error = Some(error.to_string());
        return;
    }
    s.island.ask_inbox = Some(inbox);
    s.island.ask_busy = true;
}

pub fn translate_submit(s: &mut App, _tx: &mut rune::Tx) {
    let source: String = s.island.tr_input.text.trim().chars().take(TR_LIMIT).collect();
    if source.is_empty() || s.island.tr_busy {
        return;
    }
    s.island.tr_output = String::new();
    s.island.tr_error = None;
    let route = match route_for(s) {
        Ok(route) => route,
        Err(error) => {
            s.island.tr_error = Some(error);
            return;
        }
    };
    let (reply, inbox) = std::sync::mpsc::channel();
    let work = move || {
        let result = super::ai::send(&route, TRANSLATE_PROMPT, &source, &[]).map(|(answer, _)| answer);
        reply.send(result).ok();
        super::focus::wake_windows();
    };
    if let Err(error) = std::thread::Builder::new()
        .name("notch-translate".into())
        .spawn(work)
    {
        s.island.tr_error = Some(error.to_string());
        return;
    }
    s.island.tr_inbox = Some(inbox);
    s.island.tr_busy = true;
}

/// Drains pending answers; the island's tick calls it every frame.
pub fn poll(s: &mut App) -> bool {
    let mut changed = false;
    let mut ask_result = None;
    if let Some(inbox) = &s.island.ask_inbox {
        match inbox.try_recv() {
            Ok(result) => ask_result = Some(result),
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                ask_result = Some(Err(t("The answer never arrived").to_owned()));
            }
        }
    }
    if let Some(result) = ask_result {
        s.island.ask_inbox = None;
        s.island.ask_busy = false;
        match result {
            Ok(answer) => s.island.ask_answer = answer,
            Err(error) => s.island.ask_error = Some(error),
        }
        changed = true;
    }
    let mut tr_result = None;
    if let Some(inbox) = &s.island.tr_inbox {
        match inbox.try_recv() {
            Ok(result) => tr_result = Some(result),
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                tr_result = Some(Err(t("The answer never arrived").to_owned()));
            }
        }
    }
    if let Some(result) = tr_result {
        s.island.tr_inbox = None;
        s.island.tr_busy = false;
        match result {
            Ok(answer) => s.island.tr_output = answer,
            Err(error) => s.island.tr_error = Some(error),
        }
        changed = true;
    }
    changed
}

fn answer_lines(content: &str, color: Color) -> Vec<El> {
    content
        .lines()
        .map(|line| {
            text(if line.is_empty() { " " } else { line })
                .font(face(11.0, 500.0))
                .color(color)
                .wrap()
        })
        .collect()
}

fn copy_button(label: String, content: String, key: &str) -> El {
    row()
        .h(26.0)
        .px(10.0)
        .center()
        .radius(8.0)
        .fill(ink(0.08))
        .border(1.0, ink(0.12))
        .child(
            text(t("Copy"))
                .font(face(10.5, 600.0))
                .color(ui::rgb(INK)),
        )
        .role("button")
        .label(label)
        .on_press_tx(move |_s: &mut App, tx: &mut rune::Tx| tx.copy(content.clone()))
        .key(key.to_owned())
}

pub fn ask_tab(s: &App, k: &Kit, accent: Color) -> El {
    let mut page = col().w_full().grow(1.0).gap(8.0);
    let input = el()
        .w_full()
        .h(40.0)
        .px(8.0)
        .center_y()
        .radius(10.0)
        .fill(ink(0.04))
        .border(1.0, ink(0.12))
        .child(
            TextInput::new(&s.island.ask_input)
                .placeholder(t("Ask anything… 25*18 works offline"))
                .plain()
                .width(None)
                .on_edit(|s: &mut App| &mut s.island.ask_input)
                .on_submit(ask_submit)
                .build(k)
                .key("notch-ask-input"),
        )
        .key("notch-ask-box");
    page = page.child(input);
    let mut body = col().w_full().grow(1.0).min_h(0.0).gap(6.0).py(4.0);
    if s.island.ask_busy {
        body = body.child(
            text(t("Thinking…"))
                .font(face(11.0, 500.0))
                .color(ink(0.55)),
        );
    } else if let Some(error) = &s.island.ask_error {
        body = body.child(
            text(error.clone())
                .font(face(11.0, 500.0))
                .color(ui::rgb(super::notch::RED))
                .wrap(),
        );
    } else if s.island.ask_answer.is_empty() {
        body = body.child(
            text(t("Answers flow in here. Math is answered locally; anything else uses your Assistant model."))
                .font(face(10.5, 500.0))
                .color(ink(0.45))
                .wrap(),
        );
    } else {
        for line in answer_lines(&s.island.ask_answer, ui::rgb(INK)) {
            body = body.child(line);
        }
    }
    page = page.child(el().w_full().grow(1.0).min_h(0.0).scroll(rune::ScrollSpec::default()).child(body).key("notch-ask-scroll"));
    if !s.island.ask_answer.is_empty() && !s.island.ask_busy {
        page = page.child(
            row().w_full().child(el().grow(1.0)).child(copy_button(
                t("Copy answer").to_owned(),
                s.island.ask_answer.clone(),
                "notch-ask-copy",
            )),
        );
    }
    let _ = accent;
    page
}

pub fn translate_tab(s: &App, k: &Kit, accent: Color) -> El {
    let mut page = col().w_full().grow(1.0).gap(8.0);
    let used = s.island.tr_input.text.chars().count();
    let input = el()
        .w_full()
        .h(72.0)
        .px(8.0)
        .py(6.0)
        .radius(10.0)
        .fill(ink(0.04))
        .border(1.0, ink(0.12))
        .child(
            TextInput::new(&s.island.tr_input)
                .placeholder(t("Type or paste text, Enter translates"))
                .plain()
                .width(None)
                // The box is 72 tall; without a matching height the editor only hears
                // clicks on its first line and the rest of the box feels dead.
                .height(60.0)
                .on_edit(|s: &mut App| &mut s.island.tr_input)
                .on_submit(translate_submit)
                .build(k),
        )
        .key("notch-tr-input");
    page = page.child(input);
    page = page.child(
        row()
            .w_full()
            .center_y()
            .child(
                text(t("Indonesian ↔ English, detected for you"))
                    .font(face(9.5, 500.0))
                    .color(ink(0.45)),
            )
            .child(el().grow(1.0))
            .child(
                text(format!("{used} / {TR_LIMIT}"))
                    .font(face(9.5, 500.0))
                    .color(ink(if used > TR_LIMIT { 0.9 } else { 0.45 })),
            ),
    );
    let mut body = col().w_full().grow(1.0).min_h(0.0).gap(6.0).py(4.0);
    if s.island.tr_busy {
        body = body.child(
            text(t("Translating…"))
                .font(face(11.0, 500.0))
                .color(ink(0.55)),
        );
    } else if let Some(error) = &s.island.tr_error {
        body = body.child(
            text(error.clone())
                .font(face(11.0, 500.0))
                .color(ui::rgb(super::notch::RED))
                .wrap(),
        );
    } else if s.island.tr_output.is_empty() {
        body = body.child(
            text(t("The translation appears here."))
                .font(face(10.5, 500.0))
                .color(ink(0.45)),
        );
    } else {
        for line in answer_lines(&s.island.tr_output, ui::rgb(INK)) {
            body = body.child(line);
        }
    }
    page = page.child(el().w_full().grow(1.0).min_h(0.0).scroll(rune::ScrollSpec::default()).child(body).key("notch-tr-scroll"));
    page = page.child(
        row()
            .w_full()
            .center_y()
            .child(
                row()
                    .h(28.0)
                    .px(12.0)
                    .center()
                    .radius(8.0)
                    .fill(accent.alpha(if s.island.tr_input.text.trim().is_empty() {
                        0.25
                    } else {
                        0.9
                    }))
                    .child(
                        text(t("Translate"))
                            .font(face(11.0, 650.0))
                            .color(ui::rgb("#000000")),
                    )
                    .role("button")
                    .label(t("Translate"))
                    .on_press_tx(translate_submit)
                    .key("notch-tr-go"),
            )
            .child(el().grow(1.0))
            .child(if s.island.tr_output.is_empty() {
                el().size(1.0, 1.0)
            } else {
                copy_button(
                    t("Copy translation").to_owned(),
                    s.island.tr_output.clone(),
                    "notch-tr-copy",
                )
            }),
    );
    page
}

#[cfg(test)]
#[path = "notch_ask_tests.rs"]
mod tests;
