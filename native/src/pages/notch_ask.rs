//! The Notch's Ask and Translate tabs: quick answers and translations without opening Vestra.
//! Ask answers workspace facts and arithmetic locally, remembers a short follow-up chat, then
//! falls back to the provider the Assistant uses. Translate uses Google's free but unofficial
//! keyless endpoint first, then MyMemory or the configured provider as the fallback.

use std::sync::mpsc::TryRecvError;

use chrono::Local;
use rune::{Color, El, col, el, icon, row, text};
use rune_kit::{Kit, TextArea, TextInput};

use super::notch::{
    boxed, buckets, button, chip, face, hint, ink, next_task, segment, switch, text_link,
};
use super::notch_ask_chat::{answer_lines, answered, asked, chat_turn};
use crate::App;
use crate::desk::Sky;
use crate::i18n::{is_indonesian, t};
use crate::ui;

const ASK_PROMPT: &str = "You are a quick-answer bar inside a productivity notch. Answer in at most 4 short sentences, plain text, in the user language. No markdown. When web search results are supplied, use them as the current evidence and do not claim live access beyond them. If a current-events question has no supplied results, say current data is unavailable instead of inventing it.";
const TR_LIMIT: usize = 800;
const ASK_TURNS: usize = 8;
const GOOGLE_TRANSLATE: &str = "https://translate.googleapis.com/translate_a/single";

/// Target languages in the Translate picker; the source picker prefixes this list with Auto.
const LANGS: [(&str, &str); 18] = [
    ("id", "Indonesian"),
    ("en", "English"),
    ("ja", "Japanese"),
    ("ko", "Korean"),
    ("zh-CN", "Chinese"),
    ("ar", "Arabic"),
    ("fr", "French"),
    ("de", "German"),
    ("es", "Spanish"),
    ("ms", "Malay"),
    ("pt", "Portuguese"),
    ("it", "Italian"),
    ("nl", "Dutch"),
    ("ru", "Russian"),
    ("th", "Thai"),
    ("vi", "Vietnamese"),
    ("hi", "Hindi"),
    ("tr", "Turkish"),
];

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
        || !expr
            .bytes()
            .any(|b| matches!(b, b'+' | b'-' | b'*' | b'/' | b'%' | b'^'))
        || !expr.bytes().all(|b| {
            b.is_ascii_digit()
                || matches!(
                    b,
                    b'+' | b'-' | b'*' | b'/' | b'%' | b'^' | b'(' | b')' | b'.'
                )
        })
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

fn either<'a>(english: &'a str, indonesian: &'a str) -> &'a str {
    if is_indonesian() { indonesian } else { english }
}

fn task_summary(s: &App) -> String {
    let found = buckets(&s.store.tasks);
    let next = next_task(&s.store.tasks).map(|task| task.title.as_str());
    if is_indonesian() {
        let mut answer = format!(
            "{} task terlambat, {} task hari ini.",
            found.overdue.len(),
            found.today.len()
        );
        if let Some(next) = next {
            answer.push_str(&format!(" Berikutnya: {next}."));
        }
        answer
    } else {
        let mut answer = format!(
            "{} overdue, {} due today.",
            found.overdue.len(),
            found.today.len()
        );
        if let Some(next) = next {
            answer.push_str(&format!(" Next: {next}."));
        }
        answer
    }
}

/// Quick facts the Notch already knows, answered without network, tokens, or a provider key.
fn local_answer(s: &App, question: &str) -> Option<String> {
    if let Some(answer) = math_answer(question) {
        return Some(answer);
    }
    let q = question.to_lowercase();
    let asks_time = q.contains("what time") || q.contains("time now") || q.contains("jam berapa");
    if asks_time {
        let now = Local::now();
        return Some(if is_indonesian() {
            format!("Sekarang jam {}.", now.format("%H:%M"))
        } else {
            format!("It's {}.", now.format("%H:%M"))
        });
    }
    let asks_date =
        q.contains("what date") || q.contains("date today") || q.contains("tanggal berapa");
    if asks_date {
        let now = Local::now();
        return Some(if is_indonesian() {
            format!("Hari ini {}.", now.format("%-d %B %Y"))
        } else {
            format!("Today is {}.", now.format("%B %-d, %Y"))
        });
    }
    if q.contains("cuaca") || q.contains("weather") {
        return Some(match &s.island.desk.sky {
            Sky::Known(weather) => {
                let degrees = |value: f64| format!("{}°", value.round() as i64);
                if is_indonesian() {
                    format!(
                        "{} di {}: {} dan terasa seperti {}.",
                        degrees(weather.temperature),
                        weather.city,
                        crate::desk::sky_name(weather.code),
                        degrees(weather.feels_like)
                    )
                } else {
                    format!(
                        "{} in {}: {}, feels like {}.",
                        degrees(weather.temperature),
                        weather.city,
                        crate::desk::sky_name(weather.code),
                        degrees(weather.feels_like)
                    )
                }
            }
            Sky::Loading => either("Weather is still loading.", "Cuaca masih dimuat.").to_owned(),
            Sky::Missing => either(
                "The weather city was not found. Change it in the Media tab.",
                "Kota cuaca tidak ditemukan. Ganti di tab Media.",
            )
            .to_owned(),
            Sky::Failed => either(
                "Weather failed to load. Try again in a moment.",
                "Cuaca gagal dimuat. Coba lagi sebentar lagi.",
            )
            .to_owned(),
            Sky::Unset => either(
                "No weather city is set yet. Set it in Settings → Notch.",
                "Kota cuaca belum diatur. Atur di Settings → Notch.",
            )
            .to_owned(),
        });
    }
    let asks_due = (q.contains("today") || q.contains("hari ini"))
        && (q.contains("task") || q.contains("tugas") || q.contains("due"));
    if q.contains("overdue") || q.contains("terlambat") || asks_due {
        return Some(task_summary(s));
    }
    if q.contains("what should") && (q.contains("first") || q.contains("dulu"))
        || q.contains("next task")
        || q.contains("task berikutnya")
        || q.contains("berikutnya")
    {
        return Some(match next_task(&s.store.tasks) {
            Some(task) if is_indonesian() => format!("Mulai dari “{}” dulu.", task.title),
            Some(task) => format!("Start with “{}”.", task.title),
            None => either(
                "No open task is waiting.",
                "Tidak ada task terbuka yang menunggu.",
            )
            .to_owned(),
        });
    }
    if q.contains("focus") || q.contains("fokus") {
        let shown = super::focus::clock(s.timer.shown);
        return Some(if s.timer.running.is_some() {
            if is_indonesian() {
                format!("Sesi fokus berjalan, sisa {shown}.")
            } else {
                format!("Focus is running, {shown} left.")
            }
        } else if s.timer.paused.is_some() {
            if is_indonesian() {
                format!("Fokus sedang pause di {shown}.")
            } else {
                format!("Focus is paused at {shown}.")
            }
        } else {
            either(
                "No focus session is running.",
                "Tidak ada sesi fokus yang berjalan.",
            )
            .to_owned()
        });
    }
    None
}

fn keep_focused_empty(edit: &mut rune::TextEdit) {
    let focused = edit.focused;
    *edit = rune::TextEdit::new("");
    edit.focused = focused;
}

fn finish_answer(s: &mut App, question: String, answer: String) {
    s.island.ask_turns.push((question, answer.clone()));
    let extra = s.island.ask_turns.len().saturating_sub(ASK_TURNS);
    if extra > 0 {
        s.island.ask_turns.drain(0..extra);
    }
    s.island.ask_answer = answer;
    s.island.ask_pending = None;
    s.island.ask_error = None;
    keep_focused_empty(&mut s.island.ask_input);
}

fn ask_prompt(turns: &[(String, String)], question: &str) -> String {
    let mut prompt = String::new();
    for (asked, answered) in turns.iter().rev().take(4).rev() {
        prompt.push_str("User: ");
        prompt.push_str(asked);
        prompt.push_str("\nAssistant: ");
        prompt.push_str(answered);
        prompt.push('\n');
    }
    prompt.push_str("User: ");
    prompt.push_str(question);
    prompt.push_str("\nAssistant:");
    prompt
}

fn encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            b' ' => out.push('+'),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

fn parse_google_translate(data: &serde_json::Value) -> Result<(String, String), String> {
    let chunks = data
        .get(0)
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| "Google Translate returned an unexpected response.".to_owned())?;
    let translated: String = chunks
        .iter()
        .filter_map(|chunk| chunk.get(0).and_then(serde_json::Value::as_str))
        .collect();
    if translated.trim().is_empty() {
        return Err("Google Translate returned no text.".to_owned());
    }
    let detected = data
        .get(2)
        .and_then(serde_json::Value::as_str)
        .unwrap_or("auto")
        .to_owned();
    Ok((translated, detected))
}

fn translate_free(
    source: &str,
    source_lang: Option<&str>,
    target: &str,
) -> Result<(String, String), String> {
    let url = format!(
        "{GOOGLE_TRANSLATE}?client=gtx&sl={}&tl={}&dt=t&q={}",
        encode(source_lang.unwrap_or("auto")),
        encode(target),
        encode(source)
    );
    let body = ureq::get(&url)
        .set("User-Agent", "Vestra PM")
        .timeout(std::time::Duration::from_secs(20))
        .call()
        .map_err(|error| match error {
            ureq::Error::Status(code, _) => format!("Google Translate returned HTTP {code}"),
            ureq::Error::Transport(error) => format!("Google Translate failed: {error}"),
        })?
        .into_string()
        .map_err(|error| format!("Google Translate failed: {error}"))?;
    let data: serde_json::Value = serde_json::from_str(&body)
        .map_err(|error| format!("Google Translate returned invalid JSON: {error}"))?;
    parse_google_translate(&data)
}

fn decode_entities(text: &str) -> String {
    text.replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// MyMemory's keyless API is rate-limited and needs an explicit source, so it runs only
/// when Google's keyless endpoint cannot answer.
fn translate_mymemory(
    source: &str,
    source_lang: Option<&str>,
    target: &str,
) -> Result<String, String> {
    let Some(source_lang) = source_lang else {
        return Err("MyMemory needs an explicit source language.".to_owned());
    };
    if source.len() > 450 {
        return Err("MyMemory's free request limit is 500 bytes.".to_owned());
    }
    let url = format!(
        "https://api.mymemory.translated.net/get?q={}&langpair={}|{}",
        encode(source),
        encode(source_lang),
        encode(target)
    );
    let body = ureq::get(&url)
        .set("User-Agent", "Vestra PM")
        .timeout(std::time::Duration::from_secs(20))
        .call()
        .map_err(|error| match error {
            ureq::Error::Status(code, _) => format!("MyMemory returned HTTP {code}"),
            ureq::Error::Transport(error) => format!("MyMemory failed: {error}"),
        })?
        .into_string()
        .map_err(|error| format!("MyMemory failed: {error}"))?;
    let data: serde_json::Value = serde_json::from_str(&body)
        .map_err(|error| format!("MyMemory returned invalid JSON: {error}"))?;
    let translated = data["responseData"]["translatedText"]
        .as_str()
        .map(decode_entities)
        .unwrap_or_default();
    if translated.trim().is_empty() {
        Err("MyMemory returned no text.".to_owned())
    } else {
        Ok(translated)
    }
}

fn language_name(code: &str) -> &'static str {
    if code == "ms" {
        return "Malay";
    }
    LANGS
        .iter()
        .find(|(id, _)| *id == code)
        .map_or("Auto", |(_, name)| *name)
}

fn source_choice(index: usize) -> Option<&'static str> {
    (index > 0)
        .then(|| LANGS.get(index - 1).map(|(code, _)| *code))
        .flatten()
}

fn target_choice(index: usize) -> (&'static str, &'static str) {
    LANGS.get(index).copied().unwrap_or(LANGS[1])
}

fn translate_prompt(source_lang: Option<&str>, target: &str) -> String {
    let source = source_lang.map_or("the detected source language", language_name);
    format!(
        "You are a translator inside a productivity notch. Translate from {source} to {}. Output only the translation — no notes, no quotes, no alternatives.",
        language_name(target)
    )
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

fn search_hits(
    result: Option<Result<Vec<super::assistant_web::Hit>, String>>,
    explicit: bool,
) -> Result<Vec<super::assistant_web::Hit>, String> {
    match result {
        Some(Ok(hits)) => Ok(hits),
        Some(Err(error)) if explicit => Err(error),
        _ => Ok(Vec::new()),
    }
}

pub fn ask_submit(s: &mut App, tx: &mut rune::Tx) {
    send_question(s);
    // The panel grows with the question, not a moment after it.
    super::island::fit(s, tx);
}

fn send_question(s: &mut App) {
    let question = s.island.ask_input.text.trim().to_owned();
    if question.is_empty() || s.island.ask_busy {
        return;
    }
    if let Some(answer) = local_answer(s, &question) {
        finish_answer(s, question, answer);
        return;
    }
    s.island.ask_error = None;
    let route = match route_for(s) {
        Ok(route) => route,
        Err(error) => {
            s.island.ask_error = Some(error);
            return;
        }
    };
    let prompt = ask_prompt(&s.island.ask_turns, &question);
    // The main window owns installation progress; reread the saved pack here because the
    // Notch is a separate App state and may have started before the download landed.
    super::skills::load_skills(s);
    let system =
        super::assistant::with_style_skills(ASK_PROMPT.to_owned(), &s.set.pack.skills, None);
    let explicit_web = super::assistant_web::wants(&question);
    let web_query =
        (explicit_web || super::assistant_web::wants_current(&question)).then(|| question.clone());
    s.island.ask_pending = Some(question);
    keep_focused_empty(&mut s.island.ask_input);
    let (reply, inbox) = std::sync::mpsc::channel();
    let work = move || {
        let result = (|| {
            let mut prompt = prompt;
            let hits = search_hits(
                web_query.as_deref().map(super::assistant_web::search),
                explicit_web,
            )?;
            prompt = super::assistant_web::context(&hits, &prompt);
            super::ai::send(&route, &system, &prompt, &[])
                .map(|(answer, _)| super::assistant_web::cited_plain(answer, &hits))
        })();
        reply.send(result).ok();
        super::focus::wake_windows();
    };
    if let Err(error) = std::thread::Builder::new()
        .name("notch-ask".into())
        .spawn(work)
    {
        s.island.ask_error = Some(error.to_string());
        s.island.ask_pending = None;
        return;
    }
    s.island.ask_inbox = Some(inbox);
    s.island.ask_busy = true;
}

pub fn translate_submit(s: &mut App, _tx: &mut rune::Tx) {
    let source: String = s
        .island
        .tr_input
        .text
        .trim()
        .chars()
        .take(TR_LIMIT)
        .collect();
    if source.is_empty() || s.island.tr_busy {
        return;
    }
    s.island.tr_output = String::new();
    s.island.tr_saved = false;
    s.island.tr_from.clone_from(&source);
    s.island.tr_meta = String::new();
    s.island.tr_error = None;
    let source_lang = source_choice(s.island.tr_source);
    let (target, _) = target_choice(s.island.tr_target);
    // The free route needs no provider at all; only touch keys/settings when one was configured.
    let configured = !s.chat.provider.is_empty() || s.store.setting(super::ai::CHOICE).is_some();
    let route = configured.then(|| route_for(s).ok()).flatten();
    let (reply, inbox) = std::sync::mpsc::channel();
    let work = move || {
        let result = translate_free(&source, source_lang, target)
            .map(|(translated, detected)| (translated, format!("detected:{detected}")))
            .or_else(|google_error| {
                translate_mymemory(&source, source_lang, target)
                    .map(|translated| (translated, "mymemory".to_owned()))
                    .map_err(|memory_error| format!("{google_error}; {memory_error}"))
            })
            .or_else(|free_error| {
                let Some(route) = route.as_ref() else {
                    return Err(free_error);
                };
                let prompt = translate_prompt(source_lang, target);
                super::ai::send(route, &prompt, &source, &[])
                    .map(|(answer, _)| (answer, format!("provider:{}", route.name)))
                    .map_err(|provider_error| format!("{free_error}; {provider_error}"))
            });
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
            Ok(answer) => {
                let question = s
                    .island
                    .ask_pending
                    .take()
                    .unwrap_or_else(|| t("Question").to_owned());
                finish_answer(s, question, answer);
            }
            Err(error) => {
                if let Some(question) = s.island.ask_pending.take() {
                    s.island.ask_input = rune::TextEdit::new(question);
                }
                s.island.ask_error = Some(error);
            }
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
            Ok((answer, meta)) => {
                s.island.tr_output = answer;
                s.island.tr_meta = meta;
            }
            Err(error) => s.island.tr_error = Some(error),
        }
        changed = true;
    }
    changed
}

/// A conversation needs the taller panel to be read in.
pub(super) fn tall(s: &App) -> bool {
    !s.island.ask_translate
        && (!s.island.ask_turns.is_empty() || s.island.ask_busy || s.island.ask_error.is_some())
}

fn copy_button(label: String, content: String, key: &str) -> El {
    button(Some(&ui::COPY), t("Copy"), false)
        .label(label)
        .on_press_tx(move |_s: &mut App, tx: &mut rune::Tx| tx.copy(content.clone()))
        .key(key.to_owned())
}

fn new_chat_button() -> El {
    text_link(t("New chat"))
        .on_press_tx(|s: &mut App, tx: &mut rune::Tx| {
            s.island.ask_turns.clear();
            s.island.ask_answer.clear();
            s.island.ask_error = None;
            s.island.ask_pending = None;
            super::island::fit(s, tx);
        })
        .key("notch-ask-new")
}

/// A line without the bullet or number a list gives it.
fn without_marker(line: &str) -> &str {
    let line = line.trim().trim_start_matches(['-', '*', '•', '#', ' ']);
    let words = line.trim_start_matches(|c: char| c.is_ascii_digit());
    match words
        .strip_prefix(". ")
        .or_else(|| words.strip_prefix(") "))
    {
        Some(rest) if words.len() < line.len() => rest.trim_start(),
        _ => line,
    }
}

/// An answer's first sentence, short enough to be a task's title.
fn task_words(answer: &str) -> String {
    let line = answer
        .lines()
        .map(without_marker)
        .find(|line| !line.is_empty())
        .unwrap_or_default();
    let end = line
        .char_indices()
        .find(|&(at, mark)| {
            matches!(mark, '.' | '!' | '?')
                && line[at + mark.len_utf8()..]
                    .chars()
                    .next()
                    .is_none_or(char::is_whitespace)
        })
        .map_or(line.len(), |(at, _)| at);
    line[..end].chars().take(120).collect()
}

/// What an answer leads to: words to keep, a task to check in Capture, the full assistant.
fn answer_actions(s: &App) -> El {
    let answer = s.island.ask_answer.clone();
    row()
        .w_full()
        .gap(6.0)
        .center_y()
        .child(copy_button(
            t("Copy answer").to_owned(),
            answer.clone(),
            "notch-ask-copy",
        ))
        .child(
            button(Some(&ui::PLUS), t("Make task"), false)
                .on_press_tx(move |s: &mut App, tx: &mut rune::Tx| {
                    super::notch::draft_task(s, task_words(&answer), tx);
                })
                .key("notch-ask-task"),
        )
        .child(
            button(Some(&ui::ARROW_UP_RIGHT), t("Open AI Assistant"), false)
                .on_press_tx(|_: &mut App, tx: &mut rune::Tx| {
                    crate::open_in_main(crate::NotchJump::Page(crate::Page::Assistant), tx);
                })
                .key("notch-ask-open"),
        )
}

fn ask_tab(s: &App, k: &Kit, modes: El) -> El {
    let mut controls = row().w_full().h(28.0).center_y().gap(8.0).child(modes);
    controls = controls.child(el().grow(1.0));
    controls = if !s.island.ask_turns.is_empty() && !s.island.ask_busy {
        controls.child(new_chat_button())
    } else {
        controls.child(hint(t("Tasks, time and math are answered on this device")))
    };

    let mut body = col().w_full().gap(10.0).py(4.0);
    if !tall(s) {
        let mut starters = row().w_full().h_full().gap(6.0).center_y();
        for (index, (glyph, question)) in [
            (&ui::SQUARE_CHECK, "What tasks are due today?"),
            (&ui::TIMER, "What time is it?"),
            (&ui::CLOUD, "How is the weather?"),
        ]
        .into_iter()
        .enumerate()
        {
            starters = starters.child(
                button(Some(glyph), t(question), false)
                    .key(format!("notch-question-{index}"))
                    .on_press_tx(move |s: &mut App, tx| {
                        s.island.ask_input = rune::TextEdit::new(t(question));
                        ask_submit(s, tx);
                    }),
            );
        }
        body = body.h_full().child(starters);
    }
    for (question, answer) in &s.island.ask_turns {
        body = body.child(chat_turn(question, answer));
    }
    if !s.island.ask_turns.is_empty() && !s.island.ask_busy {
        body = body.child(el().pl(34.0).child(answer_actions(s)));
    }
    if s.island.ask_busy {
        if let Some(question) = &s.island.ask_pending {
            body = body.child(asked(question));
        }
        body = body.child(answered(vec![
            text(t("Thinking…"))
                .font(face(12.5, 500.0).lh(18.0))
                .color(ink(0.6)),
        ]));
    }
    if let Some(error) = &s.island.ask_error {
        body = body.child(
            text(error.clone())
                .font(face(12.0, 500.0))
                .color(ui::rgb(super::notch::RED))
                .wrap(),
        );
    }
    let composer = boxed(
        &ui::MESSAGE,
        TextInput::new(&s.island.ask_input)
            .placeholder(t("Ask anything… tasks, time, math"))
            .on_edit(|s: &mut App| &mut s.island.ask_input)
            .on_submit(ask_submit),
        k,
        36.0,
        "notch-ask-input",
    )
    .pr(4.0)
    .child(
        super::notch::tool(&ui::ARROW_UP, t("Ask").to_owned())
            .fill(ink(0.13))
            .on_press_tx(ask_submit)
            .key("notch-ask-send"),
    )
    .key("notch-ask-box");
    col()
        .w_full()
        .h_full()
        .gap(8.0)
        .child(controls)
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(rune::ScrollSpec::stick_bottom())
                .child(body)
                .key("notch-ask-scroll-body"),
        )
        .child(composer)
}

fn language_trigger(s: &App, source: bool) -> El {
    let key = if source {
        "notch-tr-source"
    } else {
        "notch-tr-target"
    };
    let open = s.open.as_deref() == Some(key);
    let (small, current) = if source {
        (
            t("From"),
            if s.island.tr_source == 0 {
                t("Auto").to_owned()
            } else {
                source_choice(s.island.tr_source)
                    .map(language_name)
                    .unwrap_or("Auto")
                    .to_owned()
            },
        )
    } else {
        (t("To"), target_choice(s.island.tr_target).1.to_owned())
    };
    row()
        .h(26.0)
        .px(9.0)
        .gap(6.0)
        .center_y()
        .radius(8.0)
        .fill(ink(if open { 0.18 } else { 0.07 }))
        .hover_fill(ink(0.14))
        .child(text(small).font(face(12.0, 500.0)).color(ink(0.6)))
        .child(
            text(current.clone())
                .font(face(12.0, 600.0))
                .color(ui::rgb(super::notch::INK)),
        )
        .child(icon(&ui::CHEVRON_DOWN, 12.0).color(ink(0.6)))
        .role("button")
        .label(format!("{small}: {current}"))
        .focusable(true)
        .press_on_return()
        .on_press_tx(move |s: &mut App, tx: &mut rune::Tx| {
            if s.open.as_deref() == Some(key) {
                s.open = None;
                s.island.tr_language.focused = false;
            } else {
                s.island.tr_language = rune::TextEdit::default();
                s.island.tr_language.focused = true;
                s.open = Some(key.to_owned());
                tx.focus("notch-language-search", false);
            }
        })
        .key(key)
}

fn language_option(name: &'static str, index: usize, current: usize, source: bool) -> El {
    chip(None, name, index == current)
        .hover_fill(ink(0.14))
        .role("button")
        .label(name)
        .focusable(true)
        .press_on_return()
        .on_press(move |s: &mut App| {
            if source {
                s.island.tr_source = index;
            } else {
                s.island.tr_target = index;
            }
            s.island.tr_language = rune::TextEdit::default();
            s.open = None;
        })
        .key(format!(
            "{}-{}",
            if source { "source" } else { "target" },
            name
        ))
}

fn language_matches(filter: &str, code: &str, name: &str) -> bool {
    let needle = filter.trim().to_lowercase();
    needle.is_empty()
        || name.to_lowercase().contains(&needle)
        || code.to_lowercase().contains(&needle)
}

/// Every language at once, narrowed by the search box beside the switch.
fn language_menu(s: &App, source: bool) -> El {
    let current = if source {
        s.island.tr_source
    } else {
        s.island.tr_target
    };
    let filter = &s.island.tr_language.text;
    let mut list = row().w_full().gap(6.0).flex_wrap();
    let mut shown = 0;
    if source && language_matches(filter, "", t("Auto")) {
        list = list.child(language_option(t("Auto"), 0, current, true));
        shown += 1;
    }
    for (index, &(code, name)) in LANGS.iter().enumerate() {
        if !language_matches(filter, code, name) {
            continue;
        }
        let choice = if source { index + 1 } else { index };
        list = list.child(language_option(name, choice, current, source));
        shown += 1;
    }
    if shown == 0 {
        list = list.child(hint(t("No languages found")));
    }
    super::notch::scroll(list).key("notch-language-menu")
}

fn language_search(s: &App, k: &Kit) -> El {
    row()
        .grow(1.0)
        .min_w(0.0)
        .gap(4.0)
        .center_y()
        .child(
            boxed(
                &ui::SEARCH,
                TextInput::new(&s.island.tr_language)
                    .placeholder(t("Search language"))
                    .on_edit(|s: &mut App| &mut s.island.tr_language),
                k,
                28.0,
                "notch-language-search",
            )
            .grow(1.0),
        )
        .child(
            super::notch::tool(&ui::CLOSE, t("Close language picker").to_owned())
                .on_press(|s: &mut App| {
                    s.island.tr_language = rune::TextEdit::default();
                    s.open = None;
                })
                .key("notch-lang-close"),
        )
}

fn swap_button() -> El {
    super::notch::tool(&ui::SWAP, t("Swap languages").to_owned())
        .on_press(|s: &mut App| {
            let target = s.island.tr_target.min(LANGS.len() - 1);
            if s.island.tr_source == 0 {
                s.island.tr_source = target + 1;
                s.island.tr_target = 0;
            } else {
                let source = (s.island.tr_source - 1).min(LANGS.len() - 1);
                s.island.tr_source = target + 1;
                s.island.tr_target = source;
            }
            s.open = None;
        })
        .key("notch-tr-swap")
}

fn output_lines(s: &App) -> Vec<El> {
    let quiet = |words: &str| {
        text(words.to_owned())
            .font(face(13.0, 480.0))
            .color(ink(0.6))
    };
    if s.island.tr_busy {
        return vec![quiet(t("Translating…"))];
    }
    if let Some(error) = &s.island.tr_error {
        return vec![quiet(error).color(ui::rgb(super::notch::RED)).wrap()];
    }
    if s.island.tr_output.is_empty() {
        return vec![quiet(t("The translation appears here."))];
    }
    answer_lines(&s.island.tr_output, Color::WHITE)
}

/// Keeps a translation as a note, the source under it.
fn save_translation(s: &mut App) {
    let output = s.island.tr_output.trim().to_owned();
    if output.is_empty() || s.store.location_changed() {
        return;
    }
    let title: String = output
        .lines()
        .next()
        .unwrap_or_default()
        .chars()
        .take(80)
        .collect();
    let body = format!("{output}\n\n{}", s.island.tr_from);
    let saved = s.store.write(|db| {
        vestra_core::create_note(db, title, String::new(), String::new(), body, None, None)
    });
    if saved.is_some() {
        s.island.tr_saved = true;
        super::focus::wake_windows();
    }
}

fn translate_meta(s: &App) -> String {
    if let Some(code) = s.island.tr_meta.strip_prefix("detected:") {
        let detected = language_name(code);
        return format!("Google · {detected}");
    }
    if s.island.tr_meta == "mymemory" {
        return t("MyMemory free").to_owned();
    }
    if let Some(provider) = s.island.tr_meta.strip_prefix("provider:") {
        return format!("{provider} · {}", t("AI fallback"));
    }
    t("Google free").to_owned()
}

fn translate_tab(s: &App, k: &Kit, modes: El) -> El {
    let used = s.island.tr_input.text.chars().count();
    let picking = matches!(
        s.open.as_deref(),
        Some("notch-tr-source" | "notch-tr-target")
    );
    let middle = if picking {
        language_search(s, k)
    } else {
        el().grow(1.0)
    };
    let top = row()
        .w_full()
        .h(28.0)
        .center_y()
        .gap(6.0)
        .child(modes)
        .child(middle)
        .child(language_trigger(s, true))
        .child(swap_button())
        .child(language_trigger(s, false));
    let page = col().w_full().h_full().gap(9.0).child(top);
    if picking {
        return page.child(language_menu(
            s,
            s.open.as_deref() == Some("notch-tr-source"),
        ));
    }
    let card = || {
        col()
            .grow(1.0)
            .w(0.0)
            .h_full()
            .px(8.0)
            .pt(9.0)
            .pb(7.0)
            .gap(4.0)
            .radius(11.0)
            .fill(ink(0.05))
            .border(1.0, ink(0.13))
    };
    let foot = |words: String| {
        row().w_full().h(28.0).pl(5.0).gap(6.0).center_y().child(
            text(words)
                .font(face(11.0, 500.0))
                .color(ink(0.55))
                .truncate(),
        )
    };
    let source = card()
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(rune::ScrollSpec::default())
                .child(
                    TextArea::new(&s.island.tr_input)
                        .placeholder(t("Type or paste text, Enter translates"))
                        .plain()
                        .width(None)
                        .rows(2)
                        .on_edit(|s: &mut App| &mut s.island.tr_input)
                        .on_submit(translate_submit)
                        .build(k)
                        .key("notch-tr-input"),
                ),
        )
        .child(
            foot(format!("{used} / {TR_LIMIT}"))
                .child(el().grow(1.0))
                .child(
                    button(None, t("Translate"), true)
                        .on_press_tx(translate_submit)
                        .key("notch-tr-send"),
                ),
        )
        .key("notch-tr-source-card");
    let mut below = foot(translate_meta(s)).child(el().grow(1.0));
    if !s.island.tr_output.is_empty() {
        below = below.child(copy_button(
            t("Copy translation").to_owned(),
            s.island.tr_output.clone(),
            "notch-tr-copy",
        ));
        below = if s.island.tr_saved {
            below.child(hint(t("Saved to Notes")))
        } else {
            below.child(
                button(Some(&ui::NOTES), t("Save to Notes"), false)
                    .on_press(save_translation)
                    .key("notch-tr-save"),
            )
        };
    }
    let result = card()
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(rune::ScrollSpec::default())
                .child(col().w_full().px(5.0).gap(2.0).children(output_lines(s)))
                .key("notch-tr-scroll"),
        )
        .child(below);
    page.child(
        row()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .gap(12.0)
            .child(source)
            .child(result),
    )
}

/// The Ask tab holds two tools behind one switch: the multi-turn chat and the free
/// translator. One rail entry, both fast answers.
pub fn ask_home(s: &App, k: &Kit) -> El {
    let mode = |glyph, name: &'static str, translate: bool| {
        segment(Some(glyph), t(name), s.island.ask_translate == translate)
            .on_press_tx(move |s: &mut App, tx: &mut rune::Tx| {
                s.island.ask_translate = translate;
                s.open = None;
                super::island::fit(s, tx);
            })
            .key(format!("notch-ask-mode-{name}"))
    };
    let modes = switch().child(mode(&ui::MESSAGE, "Ask", false)).child(mode(
        &ui::LANGUAGES,
        "Translate",
        true,
    ));
    let tool = if s.island.ask_translate {
        translate_tab(s, k, modes).key("notch-translate-tool")
    } else {
        ask_tab(s, k, modes).key("notch-ask-tool")
    };
    col().w_full().h_full().child(tool).key("notch-ask-home")
}

#[cfg(test)]
#[path = "notch_ask_tests.rs"]
mod tests;
