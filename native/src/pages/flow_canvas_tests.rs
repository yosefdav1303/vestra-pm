//! Flows from the chat on a canvas: what counts as the order, how a drawing is read, and Undo.

use super::*;
use crate::pages::assistant_make::{NODE_H, NODE_W};
use crate::pages::assistant_flow;
use crate::pages::bot_do::State;
use crate::pages::migration_gate_tests::{ENV, fixture_workspace};
use crate::pages::test_model::{answer, last, next, nothing, open_with, receiver, submit};

const FLOW: &str = "Tiap push dites dulu.\n\n**Alur rilis Vestra**\n\n```mermaid\nflowchart LR\n  a[\"Push ke GitHub\"] --> b([\"Tes otomatis\"])\n  b --> c{\"Semua lulus?\"}\n  c -->|Ya| d[\"Buat installer\"]\n  c -- Tidak --> e[\"Perbaiki kode\"]\n  e --> b\n```";

fn names(drawn: &Diagram) -> Vec<&str> {
    drawn.nodes.iter().map(|node| node.label.as_str()).collect()
}

#[test]
fn an_order_about_a_drawing_is_told_from_other_words_about_canvas() {
    for yes in [
        "masukin flow ini ke canvas",
        "masukin flow-nya ke canvas dong",
        "taruh di canvas",
        "pindahin ke canvas",
        "pindahin flow rilis tadi ke kanvas",
        "bro masukin ke canvas aja",
        "buka flow ini di canvas",
        "put this flow on the canvas",
        "move it to canvas",
        "open the diagram in canvas",
    ] {
        assert!(sends(yes), "{yes}");
    }
    for no in [
        "buka canvas",
        "tambahin kotak login di canvas",
        "masukin ide ini ke task canvas",
        "canvas itu apa?",
        "gimana cara masukin flow ke canvas?",
        "jangan masukin ke canvas",
        "buatkan flow login di canvas",
        "kirim laporan ke bos",
    ] {
        assert!(!sends(no), "{no}");
    }
}

#[test]
fn shapes_lines_and_labels_of_a_flowchart_are_read() {
    let source = &assistant_flow::sources(FLOW)[0];
    let drawn = read(source).unwrap();
    assert_eq!(names(&drawn), ["Push ke GitHub", "Tes otomatis", "Semua lulus?", "Buat installer", "Perbaiki kode"]);
    assert_eq!(drawn.nodes.iter().map(|node| node.shape).collect::<Vec<_>>(), ["rect", "ellipse", "diamond", "rect", "rect"]);
    let edges: Vec<_> = drawn.edges.iter().map(|(from, to, label)| (*from, *to, label.as_str())).collect();
    assert_eq!(edges, [(0, 1, ""), (1, 2, ""), (2, 3, "Ya"), (2, 4, "Tidak"), (4, 1, "")]);
    // It runs to the right, and no two shapes stand on each other.
    assert!(drawn.nodes[1].x > drawn.nodes[0].x + NODE_W);
    let apart = |drawn: &Diagram| {
        drawn.nodes.iter().enumerate().all(|(at, a)| {
            drawn.nodes[at + 1..].iter().all(|b| (a.x - b.x).abs() >= NODE_W || (a.y - b.y).abs() >= NODE_H)
        })
    };
    assert!(apart(&drawn), "{:?}", drawn.nodes);

    let down = "graph TD;\n%% catatan\nsubgraph Bank [\"Bank\"]\n A & B ==> C(Cek limit<br/>harian):::hot; C -.->|\"> 5 M\"| D[(Arsip)]\nend\nclassDef hot fill:#f00\nC -. ulang .-> A\nD --- E((Selesai))\nstep-1[/Input/] --> C";
    let drawn = read(down).unwrap();
    assert_eq!(names(&drawn), ["A", "B", "Cek limit harian", "Arsip", "Selesai", "Input"]);
    let edges: Vec<_> = drawn.edges.iter().map(|(from, to, label)| (*from, *to, label.as_str())).collect();
    assert_eq!(edges, [(0, 2, ""), (1, 2, ""), (2, 3, "> 5 M"), (2, 0, "ulang"), (3, 4, ""), (5, 2, "")]);
    assert!(drawn.nodes[3].y > drawn.nodes[2].y && apart(&drawn), "{:?}", drawn.nodes);

    let map = read("mindmap\n  root((Belanja))\n    Sayur\n      Cabai\n    Buah").unwrap();
    assert_eq!(names(&map), ["Belanja", "Sayur", "Cabai", "Buah"]);
    assert_eq!(map.edges.iter().map(|(from, to, _)| (*from, *to)).collect::<Vec<_>>(), [(0, 1), (1, 2), (0, 3)]);

    let named = |asked: &str, answer: &str| title(asked, answer, 0, &drawn);
    assert_eq!(named("gambarin flow rilis Vestra dong!", FLOW), "Alur rilis Vestra");
    let bare = "### Rekap\n\nTiap push dites dulu.\n\n```mermaid\nflowchart LR\n a --> b\n```";
    assert_eq!(named("gambarin flow rilis Vestra!", bare), "Flow rilis Vestra");
    assert_eq!(named("jelasin rilisnya", bare), format!("{}: A", t("Flow")));

    let many = vec!["a & b"; 60].join(" & ");
    assert!(read(&format!("flowchart LR\n{many} --> {many}")).is_none(), "more lines than a canvas can show");

    for other in ["sequenceDiagram\n A->>B: Halo", "erDiagram\n A ||--o{ B : has", "", "flowchart LR\n a[\"Sendiri\"]", "flowchart LR\n a[\"Buka --> b"] {
        assert!(read(other).is_none(), "{other}");
    }
}

/// The same in every bot, because no bot has an order for it.
#[test]
fn words_put_the_flow_of_this_chat_on_a_canvas_and_undo_takes_it_away() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, inbox) = receiver();
    let mut app = open_with(&dir, &base, "one");
    let made = crate::pages::bot_view::change(&mut app, |fleet, db| fleet.add(db, "Treasury".into(), String::new())).unwrap();
    for bot in [app.bot_ui.active, made] {
        crate::pages::assistant::switch_bot(&mut app, bot);
        let before = app.store.canvases.len();
        submit(&mut app, "gambarin flow rilis Vestra");
        let call = next(&inbox);
        answer(&mut app, &call, FLOW);
        submit(&mut app, "masukin flow-nya ke canvas dong");
        // Vestra does this by itself, without asking the model.
        nothing(&inbox);
        assert!(last(&app).contains("**Alur rilis Vestra**"), "{}", last(&app));
        assert_eq!(app.store.canvases.len(), before + 1);
        let turn = app.chat.thread.len() - 1;
        let deed = app.chat.deeds.last().unwrap();
        assert_eq!((deed.turn, deed.title.as_str(), &deed.state), (turn, "Alur rilis Vestra", &State::Done));
        let Kind::Canvas(id, from, 0) = deed.kind else { panic!("{deed:?}") };
        assert_eq!(from, turn - 2);

        // The button on the drawing opens the same canvas and makes no second one.
        press(&mut app, from, 0);
        assert!(app.page == Page::Canvas && app.store.canvas == id && app.store.canvases.len() == before + 1);
        let shapes = app.store.canvas_items.iter().filter(|item| item.kind == "shape").count();
        let lines = app.store.canvas_items.iter().filter(|item| item.kind == "connector").count();
        assert_eq!((shapes, lines), (5, 5));

        crate::pages::bot_do::undo(&mut app, turn);
        assert_eq!(app.store.canvases.len(), before);
        assert!(app.store.canvas != id && app.chat.deeds.last().unwrap().state == State::Undone);
        // Once it is gone, the button makes a new one.
        press(&mut app, from, 0);
        assert_eq!(app.store.canvases.len(), before + 1);
        app.page = Page::Assistant;
    }
}

#[test]
fn without_a_flow_in_the_chat_the_bot_draws_one_first() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, inbox) = receiver();
    let mut app = open_with(&dir, &base, "one");
    submit(&mut app, "masukin flow login ke canvas");
    let call = next(&inbox);
    assert!(call.system().contains("WHEN THE USER ASKS FOR A FLOW") && call.system().contains("button that puts a flowchart"));
    answer(&mut app, &call, FLOW);
    assert!(app.chat.deeds.is_empty() && app.chat.error.is_none());

    // A sequence stays a picture, and the bot says so.
    submit(&mut app, "gambarin flow pesan antar sistem");
    let call = next(&inbox);
    answer(&mut app, &call, "Dua sistem saling kirim.\n\n```mermaid\nsequenceDiagram\n  A->>B: Halo\n```");
    let before = app.store.canvases.len();
    submit(&mut app, "masukin ke canvas");
    assert_eq!(app.store.canvases.len(), before);
    let words = "This drawing cannot be taken apart into shapes, so it stays in the chat.";
    assert!([words, "Gambar ini tidak bisa dipecah jadi kotak-kotak, jadi tetap di chat."].contains(&last(&app)), "{}", last(&app));
}
