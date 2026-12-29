//! A flow from a chat answer, put on a canvas of its own so its shapes can be moved. The button
//! on every drawing does it, and so do words such as "masukin ke canvas".

use super::assistant_make::{Diagram, Shape, columns, place};
use super::bot_do::{self, Kind};
use crate::i18n::t;
use crate::{App, Page};

/// Most shapes taken over from one drawing.
const MOST: usize = 40;
/// Most lines between them.
const LINES: usize = 200;
/// Drawings of one answer that words put on a canvas together.
const TOGETHER: usize = 3;

const VERBS: &[&str] = &[
    "masukin", "masukkan", "masukan", "taruh", "taro", "tarok", "pindahin", "pindahkan", "pindah", "kirim", "kirimin", "simpan",
    "simpen", "lempar", "put", "move", "send", "place",
];
/// These also stand in orders about the canvas itself: "buka canvas", "tambahin kotak di canvas".
const LOOSE: &[&str] = &["buka", "bukain", "tambahin", "tambahkan", "open", "add"];
const DRAWN: &[&str] = &[
    "flow", "flownya", "flowchart", "flowchartnya", "diagram", "diagramnya", "alur", "alurnya", "bagan", "bagannya", "mindmap",
    "gambar", "gambarnya", "chart",
];
const POINTS: &[&str] = &["ini", "itu", "tadi", "barusan", "this", "that", "it"];
const FILLER: &[&str] = &["ke", "di", "dalam", "ke dalam", "yang", "nya", "to", "into", "in", "on", "the", "dong", "aja", "semua", "all"];

/// Whether the message sends something that is already drawn to Canvas: "masukin flow ini ke canvas".
pub(super) fn sends(prompt: &str) -> bool {
    const OTHER: &[&str] = &["task", "tugas", "note", "notes", "catatan", "file", "board", "jangan", "gimana", "bagaimana", "how", "kenapa", "why"];
    let lower = prompt.to_lowercase();
    let words: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).collect();
    let bare = |word: &str| word.strip_suffix("nya").unwrap_or(word).to_owned();
    let verb = words.iter().position(|word| [VERBS, LOOSE].iter().any(|list| list.contains(&bare(word).as_str())));
    let place = words.iter().rposition(|word| matches!(bare(word).as_str(), "canvas" | "kanvas"));
    let (Some(verb), Some(place)) = (verb, place) else { return false };
    if verb > place || words.len() > 14 || words.iter().any(|word| OTHER.contains(word)) {
        return false;
    }
    let between = &words[verb + 1..place];
    let drawn = between.iter().any(|word| DRAWN.contains(word));
    let points = between.iter().any(|word| POINTS.contains(word));
    let plain = between.iter().all(|word| FILLER.contains(word) || POINTS.contains(word));
    drawn || plain && (points || !LOOSE.contains(&bare(words[verb]).as_str()))
}

/// The shapes and lines of a flowchart or a mind map. None for any other drawing, such as a
/// sequence, whose meaning is lost as loose shapes.
pub(super) fn read(source: &str) -> Option<Diagram> {
    let mut lines = source.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with("%%"));
    let head = lines.next()?.trim_end_matches(';').to_lowercase();
    let mut words = head.split_whitespace();
    let (nodes, edges, down) = match words.next()? {
        "flowchart" | "graph" => {
            let (nodes, edges) = flowchart(lines)?;
            (nodes, edges, matches!(words.next(), None | Some("td" | "tb" | "bt")))
        }
        "mindmap" => {
            let (nodes, edges) = mindmap(source)?;
            (nodes, edges, false)
        }
        _ => return None,
    };
    let links: Vec<(usize, usize)> = edges.iter().map(|(from, to, _)| (*from, *to)).collect();
    let spots = columns(nodes.len(), &links);
    let nodes = nodes.into_iter().zip(spots).map(|((id, label, shape), (x, y))| {
        // A flow that runs down keeps doing so: its columns become rows.
        let (x, y) = if down { (80.0 + (y - 80.0) * 1.9, 80.0 + (x - 80.0) * 0.5) } else { (x, y) };
        let color = if shape == "diamond" { "amber" } else { "zinc" };
        Shape { id, label, shape, color: color.into(), x: x.round(), y: y.round() }
    });
    Some(Diagram { title: String::new(), nodes: nodes.collect(), edges })
}

type Node = (String, String, &'static str);
type Edge = (usize, usize, String);

fn flowchart<'a>(lines: impl Iterator<Item = &'a str>) -> Option<(Vec<Node>, Vec<Edge>)> {
    const SKIP: &[&str] = &[
        "subgraph", "end", "direction", "style", "classdef", "class", "linkstyle", "click", "acctitle", "accdescr",
    ];
    let mut nodes: Vec<Node> = Vec::new();
    let mut edges = Vec::new();
    for line in lines.flat_map(statements) {
        let first = line.split_whitespace().next().unwrap_or_default().trim_end_matches(':').to_lowercase();
        if SKIP.contains(&first.as_str()) {
            continue;
        }
        let mut rest = line;
        let mut before: Vec<usize> = Vec::new();
        let mut words = String::new();
        loop {
            let (group, after) = group(rest, &mut nodes)?;
            for from in &before {
                for to in group.iter().filter(|to| *to != from) {
                    // "a & b & …" on both sides multiplies, so the lines have a limit of their own.
                    if edges.len() == LINES {
                        return None;
                    }
                    edges.push((*from, *to, words.clone()));
                }
            }
            if after.is_empty() {
                break;
            }
            let (label, after) = link(after)?;
            (words, rest, before) = (label, after, group);
        }
    }
    (nodes.len() > 1 && nodes.len() <= MOST).then_some((nodes, edges))
}

/// A line cut at every ";" outside quotes.
fn statements(line: &str) -> Vec<&str> {
    let (mut quoted, mut from, mut out) = (false, 0, Vec::new());
    for (at, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            ';' if !quoted => {
                out.push(line[from..at].trim());
                from = at + 1;
            }
            _ => {}
        }
    }
    out.push(line[from..].trim());
    out.retain(|part| !part.is_empty());
    out
}

/// "a & b" at the start of the text, and what stands behind it.
fn group<'a>(mut rest: &'a str, nodes: &mut Vec<Node>) -> Option<(Vec<usize>, &'a str)> {
    let mut found = Vec::new();
    loop {
        let (at, after) = node(rest.trim_start(), nodes)?;
        found.push(at);
        rest = after.trim_start();
        match rest.strip_prefix('&') {
            Some(more) => rest = more,
            None => return Some((found, rest)),
        }
    }
}

fn node<'a>(text: &'a str, nodes: &mut Vec<Node>) -> Option<(usize, &'a str)> {
    // A hyphen may stand inside a name, but "a-->b" ends at the line.
    let mut end = 0;
    for (at, c) in text.char_indices() {
        let next = text[at + c.len_utf8()..].chars().next();
        let inside = c == '-' && end > 0 && next.is_some_and(char::is_alphanumeric);
        if !(c.is_alphanumeric() || c == '_' || inside) {
            break;
        }
        end = at + c.len_utf8();
    }
    let (id, mut rest) = text.split_at(end);
    if id.is_empty() {
        return None;
    }
    // The longest opening first, or "((" would be read as "(".
    const SHAPES: &[(&str, &[&str], &str)] = &[
        ("(((", &[")))"], "ellipse"),
        ("((", &["))"], "ellipse"),
        ("([", &["])"], "ellipse"),
        ("[(", &[")]"], "rect"),
        ("[[", &["]]"], "rect"),
        ("[/", &["/]", "\\]"], "rect"),
        ("[\\", &["\\]", "/]"], "rect"),
        ("{{", &["}}"], "rect"),
        ("[", &["]"], "rect"),
        ("(", &[")"], "rect"),
        ("{", &["}"], "diamond"),
        (">", &["]"], "rect"),
    ];
    let mut drawn = None;
    if let Some((open, closes, shape)) = SHAPES.iter().find(|(open, ..)| rest.starts_with(open)) {
        let inner = &rest[open.len()..];
        let (label, after) = match inner.trim_start().strip_prefix('"') {
            Some(quoted) => {
                let (label, after) = quoted.split_once('"')?;
                let after = after.trim_start();
                (label, closes.iter().find_map(|close| after.strip_prefix(close))?)
            }
            None => {
                let (at, close) = closes.iter().filter_map(|close| Some((inner.find(close)?, *close))).min()?;
                (&inner[..at], &inner[at + close.len()..])
            }
        };
        drawn = Some((plain(label), *shape));
        rest = after;
    }
    if let Some(class) = rest.strip_prefix(":::") {
        rest = class.trim_start_matches(|c: char| c.is_alphanumeric() || c == '_' || c == '-');
    }
    let at = nodes.iter().position(|(held, ..)| held == id).unwrap_or_else(|| {
        nodes.push((id.to_owned(), id.to_owned(), "rect"));
        nodes.len() - 1
    });
    if let Some((label, shape)) = drawn.filter(|(label, _)| !label.is_empty()) {
        (nodes[at].1, nodes[at].2) = (label, shape);
    }
    Some((at, rest))
}

/// The line at the start of the text with its label: `-->`, `-->|Ya|`, `-- Ya -->`, `-.->`, `==>`.
fn link(text: &str) -> Option<(String, &str)> {
    let stroke = |c: char| matches!(c, '-' | '=' | '.' | '~');
    let open = text.trim_start().trim_start_matches('<');
    let body = open.trim_start_matches(stroke);
    let drawn = &open[..open.len() - body.len()];
    if drawn.len() < 2 {
        return None;
    }
    let ended = |rest: &str| rest.starts_with('>') || rest.starts_with(['x', 'o']) && rest[1..].starts_with([' ', '|']);
    if ended(body) || drawn.len() > 2 {
        let after = if ended(body) { &body[1..] } else { body };
        let after = after.trim_start();
        return match after.strip_prefix('|') {
            Some(label) => label.split_once('|').map(|(label, rest)| (plain(label), rest)),
            None => Some((String::new(), after)),
        };
    }
    // The words stand inside the line itself.
    let tails: &[&str] = match drawn {
        "==" => &["==>", "==="],
        "-." => &[".->", ".-"],
        _ => &["-->", "---"],
    };
    let (at, tail) = tails.iter().filter_map(|tail| Some((body.find(tail)?, *tail))).min()?;
    let after = body[at + tail.len()..].trim_start_matches(|c: char| stroke(c) || c == '>');
    Some((plain(&body[..at]), after))
}

/// A mind map says by its indents what belongs to what.
fn mindmap(source: &str) -> Option<(Vec<Node>, Vec<Edge>)> {
    let mut nodes: Vec<Node> = Vec::new();
    let mut edges = Vec::new();
    let mut above: Vec<(usize, usize)> = Vec::new();
    for line in source.lines().skip_while(|line| !line.trim().to_lowercase().starts_with("mindmap")).skip(1) {
        let words = line.trim();
        if words.is_empty() || words.starts_with("%%") || words.starts_with(":::") || words.starts_with("::icon") {
            continue;
        }
        let deep = line.chars().take_while(|c| c.is_whitespace()).count();
        above.retain(|(held, _)| *held < deep);
        let label = match words.find(['[', '(', '{', ')']) {
            Some(at) => plain(words[at..].trim_matches(['[', ']', '(', ')', '{', '}', '"'])),
            None => plain(words),
        };
        let at = nodes.len();
        nodes.push((format!("m{at}"), label, if at == 0 { "ellipse" } else { "rect" }));
        edges.extend(above.last().map(|(_, parent)| (*parent, at, String::new())));
        above.push((deep, at));
    }
    (nodes.len() > 1 && nodes.len() <= MOST).then_some((nodes, edges))
}

/// A label without quotes, line breaks and marks.
fn plain(label: &str) -> String {
    let mut words = label.trim().trim_matches(['"', '`']).to_owned();
    for (mark, is) in [("<br/>", " "), ("<br />", " "), ("<br>", " "), ("\\n", " "), ("#quot;", "\""), ("#amp;", "&"), ("**", "")] {
        words = words.replace(mark, is);
    }
    words.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(120).collect()
}

/// The name of the canvas: the bold line or heading right above the drawing, or else what the
/// user asked to have drawn, or else its first shape.
fn title(asked: &str, answer: &str, n: usize, drawn: &Diagram) -> String {
    let mut above = "";
    let mut seen = 0;
    for line in answer.lines().map(str::trim).filter(|line| !line.is_empty()) {
        if line.to_lowercase().starts_with("```mermaid") {
            if seen == n {
                break;
            }
            seen += 1;
        }
        above = line;
    }
    let above = above.trim_end_matches(':');
    let bold = above.strip_prefix("**").and_then(|rest| rest.trim_end_matches(':').strip_suffix("**"));
    let head = above.strip_prefix('#').map(|rest| rest.trim_start_matches('#').trim());
    let named = bold.or(head).filter(|words| !words.is_empty() && !words.contains("**")).map(plain);
    let wanted = || {
        let words: Vec<&str> = asked.lines().next()?.split_whitespace().collect();
        let bare = |word: &str| word.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
        let at = words.iter().position(|word| DRAWN.contains(&bare(word).as_str()))?;
        let rest = words[at..].join(" ");
        let rest = rest.trim_end_matches(|c: char| !c.is_alphanumeric() && c != ')');
        let mut letters = rest.chars();
        let first = letters.next()?.to_uppercase();
        (words.len() - at > 1 && super::assistant_flow::asked(asked)).then(|| format!("{first}{}", letters.as_str()))
    };
    let first = || format!("{}: {}", t("Flow"), drawn.nodes[0].label);
    named.or_else(wanted).unwrap_or_else(first).chars().take(60).collect::<String>().trim_end().to_owned()
}

/// Puts the drawing with this number of one answer on a canvas of its own, or finds the canvas
/// it already has. The list under the answer gets a line with Undo.
fn bring(s: &mut App, turn: usize, n: usize, under: usize) -> Result<i64, String> {
    let answer = s.chat.thread.get(turn).map(|(_, words)| words.clone()).unwrap_or_default();
    let source = super::assistant_flow::sources(&answer).into_iter().nth(n).unwrap_or_default();
    let mut drawn = read(&source).ok_or_else(|| t("This drawing cannot be taken apart into shapes, so it stays in the chat.").to_owned())?;
    let asked = s.chat.thread[..turn].iter().rev().find(|(mine, _)| *mine).map(|(_, words)| words.as_str()).unwrap_or_default();
    drawn.title = title(asked, &answer, n, &drawn);
    let id = place(s, &drawn)?;
    bot_do::record(s, under, drawn.title, Kind::Canvas(id, turn, n));
    Ok(id)
}

/// The canvas this drawing was put on before, while it is still there.
fn placed(s: &App, turn: usize, n: usize) -> Option<i64> {
    let held = s.chat.deeds.iter().rev().filter(|deed| deed.state == bot_do::State::Done);
    held.filter_map(|deed| match deed.kind {
        Kind::Canvas(id, from, at) if (from, at) == (turn, n) => Some(id),
        _ => None,
    })
    .find(|id| s.store.canvases.iter().any(|canvas| canvas.id == *id))
}

/// The button on a drawing: its canvas opens, and is made first when there is none yet.
pub(super) fn press(s: &mut App, turn: usize, n: usize) {
    let made = placed(s, turn, n).map_or_else(|| bring(s, turn, n, turn), Ok);
    match made {
        Ok(id) => open(s, id),
        Err(why) => s.chat.said = Some(why),
    }
}

pub(super) fn open(s: &mut App, id: i64) {
    s.chat.flow = Default::default();
    super::canvas::show_canvas(s, id);
    s.page = Page::Canvas;
}

/// "Masukin ke canvas" about a drawing of this chat. False when nothing is drawn yet, so the
/// model draws it first.
pub(super) fn told(s: &mut App, prompt: &str) -> bool {
    if !sends(prompt) {
        return false;
    }
    let drawn = |(turn, (mine, words)): (usize, &(bool, String))| {
        let count = if *mine { 0 } else { super::assistant_flow::sources(words).len() };
        (count > 0).then_some((turn, count))
    };
    let Some((turn, count)) = s.chat.thread.iter().enumerate().rev().find_map(drawn) else {
        return false;
    };
    s.chat.thread.push((true, prompt.to_owned()));
    let answer = s.chat.thread.len();
    s.chat.thread.push((false, String::new()));
    s.chat.prompt = super::assistant::cleared_prompt();
    let mut said = Vec::new();
    let mut names = Vec::new();
    for n in 0..count.min(TOGETHER) {
        match bring(s, turn, n, answer) {
            Ok(_) => names.extend(s.chat.deeds.last().map(|deed| format!("**{}**", deed.title))),
            Err(why) => said.push(why),
        }
    }
    if !names.is_empty() {
        said.insert(0, t("It is on a new canvas now, {0}. You can move every shape there.").replace("{0}", &names.join(", ")));
    }
    said.dedup();
    s.chat.thread[answer].1 = said.join(" ");
    super::assistant::save_chats(s);
    true
}

#[cfg(test)]
#[path = "flow_canvas_tests.rs"]
mod tests;
