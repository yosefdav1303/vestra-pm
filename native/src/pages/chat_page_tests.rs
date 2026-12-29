//! The chat page as it is drawn, so what stands on it can be looked up by its key.

use rune::Runtime;

fn frames(rt: &mut Runtime<crate::App>) {
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
}

fn page(thread: &[(bool, &str)]) -> (tempfile::TempDir, Runtime<crate::App>) {
    let dir = tempfile::tempdir().unwrap();
    let mut app = crate::test_app(dir.path());
    crate::pages::bot_view::load(&mut app);
    crate::pages::load_chats(&mut app);
    app.store.write(|db| vestra_core::write_setting(db, "native.onboarded", "1")).unwrap();
    crate::pages::bot_view::enter(&mut app, true);
    app.chat.thread = thread.iter().map(|(mine, words)| (*mine, (*words).to_owned())).collect();
    let mut rt = Runtime::new(app, crate::view, (1280.0, 860.0), rune::Env::new(true, 1.0));
    frames(&mut rt);
    (dir, rt)
}

fn rect(rt: &Runtime<crate::App>, key: &str) -> Option<[f32; 4]> {
    rt.elements().iter().find(|el| el.key.as_deref() == Some(key) && !el.exiting).map(|el| el.rect)
}

fn press(rt: &mut Runtime<crate::App>, key: &str) {
    let [x, y, w, h] = rect(rt, key).unwrap_or_else(|| panic!("missing {key}"));
    let (x, y) = (x + w / 2.0, y + h / 2.0);
    rt.pointer_move(x, y);
    rt.frame(1.0 / 60.0);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    frames(rt);
}

#[test]
fn a_word_file_is_offered_for_a_report_and_not_for_a_greeting() {
    let long = "Harga semen naik sejak awal bulan karena ongkos kirim. ".repeat(9);
    let (_dir, rt) = page(&[
        (true, "halo"),
        (false, "Halo, ada yang bisa kubantu?"),
        (true, "harga semen gimana"),
        (false, &long),
        (true, "buatkan laporan singkat"),
        (false, "# Laporan\n\nHarga stabil."),
        (true, "cek lagi"),
        (false, crate::i18n::t("Stopped. No more results will be added.")),
    ]);
    for (turn, offered) in [(1, false), (3, true), (5, true), (7, false)] {
        assert_eq!(rect(&rt, &format!("chat-docx-{turn}")).is_some(), offered, "{turn}");
    }
}

#[test]
fn a_short_report_of_tasks_offers_no_word_file() {
    let (_dir, mut rt) = page(&[(true, "halo"), (false, "Halo.")]);
    two_reports(&mut rt);
    let run = rt.state.bot_ui.fleet.runs[0].id;
    crate::pages::bot_remind::open_report(&mut rt.state, run);
    rt.set_viewport((1281.0, 860.0), 1.0);
    frames(&mut rt);
    assert!(rect(&rt, "chat-copy-2").is_some() && rect(&rt, "chat-docx-2").is_none());
}

fn two_reports(rt: &mut Runtime<crate::App>) {
    let ui = &mut rt.state.bot_ui;
    rt.state
        .store
        .with_bots(|db| {
            for title in ["Satu", "Dua"] {
                db.execute(
                    "INSERT INTO bot_runs(bot,title,body,at,sources,status,extra) VALUES(0,?1,'Isi laporan',?2,'[]','pending',NULL)",
                    rusqlite::params![title, chrono::Local::now().timestamp_millis()],
                )
                .map_err(|error| error.to_string())?;
            }
            ui.fleet.seen(db, 0)?;
            ui.fleet.news(db, true)
        })
        .unwrap()
        .unwrap();
}

#[test]
fn new_reports_stay_in_sight_until_they_are_read() {
    let (_dir, mut rt) = page(&[(true, "halo"), (false, "Halo.")]);
    assert!(rect(&rt, "chat-news-list").is_none() && rect(&rt, "bot-reports-0").is_none());
    two_reports(&mut rt);
    rt.set_viewport((1281.0, 860.0), 1.0);
    frames(&mut rt);
    // The list of bots says so with a mark of its own, next to the last words of the chat.
    assert!(rect(&rt, "bot-reports-0").is_some() && rect(&rt, "chat-news-list").is_some());
    let first = rt.state.bot_ui.fleet.runs[0].id;
    press(&mut rt, &format!("chat-news-{first}"));
    assert_eq!(rt.state.bot_ui.fleet.unread(0), 1);
    press(&mut rt, "chat-news-read-all");
    assert_eq!(rt.state.bot_ui.fleet.unread(0), 0);
    assert!(rect(&rt, "chat-news-list").is_none() && rect(&rt, "bot-reports-0").is_none());
}

const FLOWS: &str = "Pesanan dicek dulu, baru dikirim.\n\n**Pesanan**\n\n```mermaid\nflowchart LR\n  a[\"Pesanan masuk\"] --> b{\"Stok ada?\"}\n  b -->|Ya| c[\"Kirim barang\"]\n  b -->|Tidak| d[\"Pesan ke pemasok (PO)\"]\n  d --> b\n```\n\n**Sistem**\n\n```mermaid\nflowchart TD\n  subgraph toko[\"Toko\"]\n    kasir[\"Kasir\"]\n    gudang[\"Gudang\"]\n  end\n  kasir --> pusat[\"Kantor pusat\"]\n  gudang --> pusat\n  pusat --> laporan[\"Laporan harian\"]\n```\n\nPemasok dihubungi lewat telepon.";

/// A flow stands between the words of the answer and opens over the whole window, where it can
/// be zoomed, fitted and closed again.
#[test]
fn flows_are_drawn_in_the_answer_and_open_full_screen() {
    use super::assistant_flow as flow;
    assert_eq!(flow::sources(FLOWS).len(), 2);
    assert!(flow::drawn(FLOWS));
    let (_dir, mut rt) = page(&[(true, "gambarkan flow pesanan"), (false, FLOWS)]);
    for size in [(1280.0, 860.0), (760.0, 700.0)] {
        rt.set_viewport(size, 1.0);
        frames(&mut rt);
        for n in 0..2 {
            let [x, _, w, h] = rect(&rt, &format!("chat-flow-picture-1-{n}")).unwrap();
            assert!(x >= 0.0 && x + w <= size.0 && h > 60.0, "{n} at {size:?}: {x} {w} {h}");
        }
        assert!(rect(&rt, "chat-flow-view").is_none());
        press(&mut rt, "chat-flow-open-1-1");
        let [x, y, w, h] = rect(&rt, "chat-flow-view").unwrap();
        assert!((x, y) == (0.0, 0.0) && w == size.0 && h == size.1, "{x} {y} {w} {h}");
        let start = rt.state.chat.flow.zoom.scale();
        press(&mut rt, "chat-flow-in");
        assert!(rt.state.chat.flow.zoom.scale() > start);
        press(&mut rt, "chat-flow-out");
        press(&mut rt, "chat-flow-out");
        assert!(rt.state.chat.flow.zoom.scale() < start);
        press(&mut rt, "chat-flow-fit");
        assert!((rt.state.chat.flow.zoom.scale() - start).abs() < 0.01);
        assert!(rect(&rt, "chat-flow-save").is_some());
        press(&mut rt, "chat-flow-close");
        assert!(rect(&rt, "chat-flow-view").is_none() && rt.state.chat.flow.open.is_none());
    }
    // The picture itself opens it too, and Escape closes it.
    press(&mut rt, "chat-flow-picture-1-0");
    assert!(rect(&rt, "chat-flow-view").is_some());
    rt.key(rune::KeyEvent { key: rune::Key::Escape, mods: rune::Mods::default() });
    frames(&mut rt);
    assert!(rect(&rt, "chat-flow-view").is_none());
}

/// The first and the last step of a long flow show in a small window and beside the open panel
/// of routines, where the chat is at its narrowest.
#[test]
fn a_long_flow_stands_whole_in_a_narrow_chat() {
    let flow = "```mermaid\nflowchart LR\n  a[\"Pesanan masuk\"] --> b{\"Stok ada?\"}\n  b -->|Ya| c[\"Siapkan barang\"]\n  b -->|Tidak| d[\"Pesan ke pemasok\"]\n  d --> b\n  c --> e[\"Kirim ke pembeli\"]\n```";
    let (_dir, mut rt) = page(&[(true, "gambarkan flow pesanan"), (false, flow)]);
    for (width, panel) in [(1280.0, false), (1000.0, false), (560.0, false), (1130.0, true)] {
        rt.set_viewport((width, 700.0), 1.0);
        frames(&mut rt);
        if panel {
            press(&mut rt, "bot-panel-toggle");
        }
        let [x, _, w, _] = rect(&rt, "chat-flow-picture-1-0").unwrap();
        let [left, _, wide, high] = rect(&rt, "fit").unwrap();
        assert!(left >= x && left + wide <= x + w && high > 20.0, "{width} {panel}: {left} {wide} in {x} {w}");
    }
}

/// What cannot be drawn stays readable, and the picture that is saved holds every word.
#[test]
fn a_flow_that_cannot_be_drawn_stays_as_it_was_written() {
    use super::assistant_flow as flow;
    let odd = "Ini kodenya.\n\n```mermaid\nzzz ini bukan diagram\n```";
    assert!(flow::sources(odd).is_empty() && !flow::drawn(odd) && !flow::drawn("a → b → c"));
    let (dir, rt) = page(&[(true, "flow"), (false, odd)]);
    assert!(rect(&rt, "chat-flow-1-0").is_none());
    for source in flow::sources(FLOWS) {
        let drawing = flow::svg(&source, &crate::kit_of(&rt.state)).unwrap();
        assert!(["Kirim barang", "Kantor pusat"].iter().any(|word| drawing.contains(word)));
        let name = format!("flow-{}.png", source.len());
        let saved = super::canvas_tools::save_export(dir.path().join(name), "png", drawing).unwrap();
        assert!(std::fs::metadata(&saved).unwrap().len() > 4_000);
        if let Ok(folder) = std::env::var("VESTRA_SHOTS") {
            std::fs::copy(&saved, std::path::Path::new(&folder).join(saved.file_name().unwrap())).unwrap();
        }
    }
}

/// The switcher looks and stands the same in Vestra and in Vestra Bot, says how many reports
/// wait, and is the way back in a wide and in a narrow window.
#[test]
fn the_switcher_stands_in_the_same_place_on_both_sides() {
    use crate::Page;
    let (_dir, mut rt) = page(&[(true, "halo"), (false, "Halo.")]);
    let bot = rect(&rt, "app-switch").unwrap();
    assert!(rect(&rt, "bot-back").is_none());
    press(&mut rt, "app-switch");
    press(&mut rt, "switch-vestra");
    assert!(rt.state.page != Page::Assistant);
    let main = rect(&rt, "app-switch").unwrap();
    assert_eq!((main[0], main[1], main[3]), (bot[0], bot[1], bot[3]));
    assert!(rect(&rt, "app-switch-news").is_none() && rect(&rt, "app-switch-tip").is_none());

    two_reports(&mut rt);
    rt.set_viewport((1282.0, 860.0), 1.0);
    frames(&mut rt);
    let [x, y, w, h] = rect(&rt, "app-switch-news").unwrap();
    rt.pointer_move(x + w / 2.0, y + h / 2.0);
    frames(&mut rt);
    assert!(rect(&rt, "app-switch-tip").is_some());
    press(&mut rt, "app-switch");
    assert!(rect(&rt, "app-switch-tip").is_none() && rect(&rt, "app-switch-menu").is_some());
    press(&mut rt, "switch-bot");
    assert!(rt.state.page == Page::Assistant && rect(&rt, "app-switch-news").is_none());
    // The number of new reports leaves room for the tick of the side that is open.
    press(&mut rt, "app-switch");
    let [left, _, wide, _] = rect(&rt, "app-switch-menu").unwrap();
    let [x, _, w, _] = rect(&rt, "switch-here").unwrap();
    assert!(x > left && x + w <= left + wide - 8.0, "{x} {w} in {left} {wide}");
    press(&mut rt, "switch-bot");

    rt.set_viewport((760.0, 700.0), 1.0);
    frames(&mut rt);
    press(&mut rt, "app-switch");
    press(&mut rt, "switch-vestra");
    assert!(rt.state.page != Page::Assistant);
}

/// A task reminder is about tasks: it leads to Today and leaves the bots and their chats alone.
#[test]
fn a_task_reminder_opens_today_and_never_becomes_a_chat() {
    let (_dir, mut rt) = page(&[(true, "halo"), (false, "Halo.")]);
    let task = rt
        .state
        .store
        .with_bots(|db| {
            db.execute("INSERT INTO tasks(title,status,created_at,updated_at) VALUES('Susun proposal','in_progress',1,1)", []).unwrap();
            let task = db.last_insert_rowid();
            db.execute(
                "INSERT INTO bot_runs(bot,title,body,at,sources,status,extra) VALUES(0,'Task reminder · Mon','1 task needs your attention.',?1,?2,'pending','{\"Reminder\":{\"reasons\":[{\"Untouched\":4}],\"more\":0}}')",
                rusqlite::params![chrono::Local::now().timestamp_millis(), format!("[{task}]")],
            )
            .unwrap();
            task
        })
        .unwrap();
    crate::pages::bot_view::load(&mut rt.state);
    rt.state.store.reload();
    rt.set_viewport((1281.0, 860.0), 1.0);
    frames(&mut rt);
    assert!(rect(&rt, "bot-reports-0").is_none() && rect(&rt, "chat-news-list").is_none());
    let (run, chats, thread) = (rt.state.bot_ui.fleet.runs[0].id, rt.state.chat.chats.len(), rt.state.chat.thread.len());
    crate::pages::bot_remind::open_report(&mut rt.state, run);
    rt.set_viewport((1280.0, 860.0), 1.0);
    frames(&mut rt);
    assert!(rt.state.page == crate::Page::Today);
    assert_eq!((rt.state.chat.chats.len(), rt.state.chat.thread.len()), (chats, thread));
    assert!(rect(&rt, &format!("remind-later-{task}")).is_some(), "a task without a date shows in Today");
    press(&mut rt, &format!("remind-done-{task}"));
    assert_eq!(rt.state.store.task(task).unwrap().status, "done");
}

/// A sequence diagram wider than a narrow chat shrinks below 60% until it stands whole, rather
/// than stopping at a floor and running past the chat.
#[test]
fn a_wide_flow_shrinks_below_sixty_percent_to_fit_a_narrow_chat() {
    let mut words = String::from("Obrolan antar pihak.\n\n```mermaid\nsequenceDiagram\n");
    for i in 0..8 {
        words.push_str(&format!("  participant P{i} as Pihak nomor {i}\n"));
    }
    for i in 1..8 {
        words.push_str(&format!("  P{}->>P{i}: Pesan {i}\n", i - 1));
    }
    words.push_str("```");
    let (_dir, mut rt) = page(&[(true, "gambarkan urutannya"), (false, &words)]);
    rt.set_viewport((1600.0, 700.0), 1.0);
    frames(&mut rt);
    let full = rect(&rt, "fit").unwrap()[2];
    for width in [420.0, 380.0] {
        rt.set_viewport((width, 700.0), 1.0);
        frames(&mut rt);
        let [x, _, w, _] = rect(&rt, "chat-flow-picture-1-0").unwrap();
        let [left, _, wide, _] = rect(&rt, "fit").unwrap();
        let scale = wide / full;
        assert!(scale < 0.6, "{width}: drawn at {scale} of {full}");
        assert!(left >= x && left + wide <= x + w + 0.5, "{width}: {left} {wide} in {x} {w}");
    }
}

/// The switcher menu opened on Vestra Bot while two reports are new, so the bot's row shows
/// the count badge and the tick side by side: menu, row, subtitle, badge, tick.
fn switcher_with_count_and_tick() -> (tempfile::TempDir, [[f32; 4]; 5]) {
    let (dir, mut rt) = page(&[(true, "halo"), (false, "Halo.")]);
    two_reports(&mut rt);
    rt.set_viewport((1282.0, 860.0), 1.0);
    frames(&mut rt);
    press(&mut rt, "app-switch");
    for _ in 0..30 {
        rt.frame(1.0 / 60.0);
    }
    let menu = rect(&rt, "app-switch-menu").unwrap();
    let row = rect(&rt, "switch-bot").unwrap();
    let tick = rect(&rt, "switch-here").unwrap();
    let all = rt.elements();
    let inside = |r: [f32; 4]| r[1] >= row[1] && r[1] + r[3] <= row[1] + row[3];
    let text = |words: &str| {
        all.iter().find(|el| el.text.as_deref() == Some(words) && !el.exiting && inside(el.rect)).unwrap_or_else(|| panic!("missing {words}")).rect
    };
    let count = text("2");
    let badge = all
        .iter()
        .map(|el| el.rect)
        .find(|r| inside(*r) && r[0] <= count[0] && r[0] + r[2] >= count[0] + count[2] && (r[3] - 18.0).abs() < 0.5)
        .expect("the badge around the count");
    let subtitle = text(crate::i18n::t("Ask, search and automate"));
    (dir, [menu, row, subtitle, badge, tick])
}

/// The menu is wide enough that the count and the tick stand side by side, apart, and both
/// inside the menu.
#[test]
fn the_switcher_menu_fits_the_count_and_the_tick_side_by_side() {
    let (_dir, [menu, _, _, badge, tick]) = switcher_with_count_and_tick();
    let [left, top, wide, high] = menu;
    assert!(wide >= 284.0, "menu {wide} wide");
    assert!(badge[0] + badge[2] <= tick[0], "badge {badge:?} tick {tick:?}");
    assert!(badge[0] > left && tick[0] + tick[2] <= left + wide - 8.0, "badge {badge:?} tick {tick:?} in {left} {wide}");
    assert!(tick[1] >= top && tick[1] + tick[3] <= top + high, "tick {tick:?} in {menu:?}");
}

/// The subtitle stays in its column before the badge, so the badge and the tick keep their
/// place at the right edge of the row.
#[test]
fn the_switcher_subtitle_gives_way_to_the_count_and_the_tick() {
    let (_dir, [menu, row, subtitle, badge, tick]) = switcher_with_count_and_tick();
    let right = menu[0] + menu[2];
    assert!(subtitle[0] >= row[0] && subtitle[0] + subtitle[2] <= badge[0], "subtitle {subtitle:?} badge {badge:?}");
    assert!(badge[0] + badge[2] <= tick[0], "badge {badge:?} tick {tick:?}");
    assert!(tick[0] + tick[2] >= right - 16.0 && tick[0] + tick[2] <= right - 8.0, "tick {tick:?} not at the right of {menu:?}");
}

/// Puts the long bot subtitle back to the usual one when the test ends.
struct LongBotSubtitle;

impl Drop for LongBotSubtitle {
    fn drop(&mut self) {
        crate::pages::switcher::TEST_BOT_SUBTITLE.with(|slot| slot.set(None));
    }
}

/// A long subtitle is cut with an ellipsis inside its column, so it never runs over the
/// count badge and the tick. The subtitle is found by its place: the lower text of the
/// bot row's text column, whatever it says.
#[test]
fn a_long_switcher_subtitle_is_cut_before_the_count_and_the_tick() {
    let long = "Ask anything, search the web, and automate your recurring work";
    crate::pages::switcher::TEST_BOT_SUBTITLE.with(|slot| slot.set(Some(long)));
    let _reset = LongBotSubtitle;
    // The same setup as switcher_with_count_and_tick().
    let (_dir, mut rt) = page(&[(true, "halo"), (false, "Halo.")]);
    two_reports(&mut rt);
    rt.set_viewport((1282.0, 860.0), 1.0);
    frames(&mut rt);
    press(&mut rt, "app-switch");
    for _ in 0..30 {
        rt.frame(1.0 / 60.0);
    }
    let row = rect(&rt, "switch-bot").unwrap();
    let tick = rect(&rt, "switch-here").unwrap();
    let all = rt.elements();
    let inside = |r: [f32; 4]| r[1] >= row[1] && r[1] + r[3] <= row[1] + row[3];
    let count = all.iter().find(|el| el.text.as_deref() == Some("2") && !el.exiting && inside(el.rect)).expect("the count").rect;
    let badge = all
        .iter()
        .map(|el| el.rect)
        .find(|r| inside(*r) && r[0] <= count[0] && r[0] + r[2] >= count[0] + count[2] && (r[3] - 18.0).abs() < 0.5)
        .expect("the badge around the count");
    // Only texts drawn inside the bot row itself, not what lies under the menu.
    let bot = all.iter().position(|el| el.key.as_deref() == Some("switch-bot") && !el.exiting).unwrap();
    let in_row = |mut i: usize| {
        while let Some(parent) = all[i].parent {
            if parent == bot {
                return true;
            }
            i = parent;
        }
        false
    };
    let mut column: Vec<_> = all
        .iter()
        .enumerate()
        .filter(|(i, el)| in_row(*i) && el.role == "text" && !el.exiting && inside(el.rect) && el.rect[0] >= row[0] && el.rect[0] + el.rect[2] <= badge[0])
        .map(|(_, el)| el)
        .collect();
    column.sort_by(|a, b| a.rect[1].total_cmp(&b.rect[1]));
    assert_eq!(column.len(), 2, "title and subtitle in the bot row: {:?}", column.iter().map(|el| &el.text).collect::<Vec<_>>());
    let subtitle = column[1];
    assert_eq!(subtitle.text.as_deref(), Some(long), "the long subtitle is drawn");
    let drawn = subtitle.text_size.map(|size| size[0]).unwrap_or(0.0);
    assert!(subtitle.truncate, "subtitle {:?} is not set to truncate", subtitle.text);
    assert!(subtitle.text_cut, "subtitle {:?} is not cut: drawn {drawn} in {:?}", subtitle.text, subtitle.rect);
    assert!(drawn <= subtitle.rect[2] + 0.5, "subtitle drawn {drawn} wide in {:?}", subtitle.rect);
    assert!(subtitle.rect[0] + drawn <= badge[0], "subtitle drawn to {} over badge {badge:?}", subtitle.rect[0] + drawn);
    assert!(badge[0] + badge[2] <= tick[0], "badge {badge:?} tick {tick:?}");
}

/// The user's bubble has the colour of the bot they talk to, with words that can be read on it.
#[test]
fn the_users_bubble_has_the_colour_of_the_bot() {
    use crate::bots::{Animal, Motion};
    let (_dir, mut rt) = page(&[(true, "halo"), (false, "Halo.")]);
    let mut seen = Vec::new();
    for (step, animal) in [Animal::Fox, Animal::Bear, Animal::Cat, Animal::Rabbit, Animal::Deer, Animal::Dog].into_iter().enumerate() {
        crate::pages::bot_view::change(&mut rt.state, |f, db| f.set_look(db, 0, animal, Motion::Blink)).unwrap();
        rt.set_viewport((1281.0 + step as f32, 860.0), 1.0);
        frames(&mut rt);
        let all = rt.elements();
        let bubble = all.iter().find(|el| el.key.as_deref() == Some("chat-mine-0")).unwrap();
        let words = all
            .iter()
            .find(|el| el.text.as_deref() == Some("halo") && el.rect[0] >= bubble.rect[0] && el.rect[1] >= bubble.rect[1])
            .unwrap();
        let contrast = crate::ui::contrast(words.text_color.unwrap(), bubble.fill);
        assert!(contrast >= 4.5, "{animal:?}: {contrast}");
        assert!(!seen.contains(&bubble.fill), "{animal:?} looks like another bot");
        seen.push(bubble.fill);
    }
}

/// The user's bubble takes the bot's own colour when the bot has one, with words that can be
/// read on it, and the animal's colour again once the bot has none.
#[test]
fn the_users_bubble_takes_the_bots_own_colour() {
    use crate::bots::color;
    use crate::bots::{Animal, Motion};
    let (_dir, mut rt) = page(&[(true, "halo"), (false, "Halo.")]);
    let bubble = |rt: &Runtime<crate::App>| {
        let all = rt.elements();
        let bubble = all.iter().find(|el| el.key.as_deref() == Some("chat-mine-0")).unwrap();
        let words = all
            .iter()
            .find(|el| el.text.as_deref() == Some("halo") && el.rect[0] >= bubble.rect[0] && el.rect[1] >= bubble.rect[1])
            .unwrap();
        (bubble.fill, words.text_color.unwrap())
    };
    // A new viewport draws the chat again, and the bubble fades from one colour to the
    // next, so it is read once the fade is over.
    let mut step = 0.0;
    let mut settle = |rt: &mut Runtime<crate::App>| {
        step += 1.0;
        rt.set_viewport((1281.0 + step, 860.0), 1.0);
        for _ in 0..90 {
            rt.frame(1.0 / 60.0);
        }
    };
    crate::pages::bot_view::change(&mut rt.state, |f, db| f.set_look(db, 0, Animal::Bear, Motion::Blink)).unwrap();
    settle(&mut rt);
    let (bear, _) = bubble(&rt);

    // A green and a near-black of its own, neither of them an animal's colour.
    for hex in ["#3fc777", "#101014"] {
        let own = color::parse(hex).unwrap();
        crate::pages::bot_view::change(&mut rt.state, |f, db| f.set_color(db, 0, Some(own))).unwrap();
        settle(&mut rt);
        let (fill, words) = bubble(&rt);
        assert_eq!(fill, color::paint(own), "bubble of a bot with colour {hex}");
        let contrast = crate::ui::contrast(words, fill);
        assert!(contrast >= 4.5, "words on {hex}: {contrast}");
    }

    crate::pages::bot_view::change(&mut rt.state, |f, db| f.set_color(db, 0, None)).unwrap();
    settle(&mut rt);
    let (fill, words) = bubble(&rt);
    assert_eq!(fill, bear, "bubble of a bear without a colour of its own");
    assert_ne!(fill, color::paint(color::parse("#101014").unwrap()), "the bear colour is not the custom one");
    let contrast = crate::ui::contrast(words, fill);
    assert!(contrast >= 4.5, "words on the bear colour: {contrast}");
}

/// A task of the user, and gives back its id.
fn task(rt: &mut Runtime<crate::App>, title: &str, status: &str, due: Option<i64>) -> i64 {
    rt.state
        .store
        .with_bots(|db| {
            db.execute(
                "INSERT INTO tasks(title,status,due_date,created_at,updated_at) VALUES(?1,?2,?3,1,1)",
                rusqlite::params![title, status, due],
            )
            .unwrap();
            db.last_insert_rowid()
        })
        .unwrap()
}

/// A pending task reminder of bot 0 made `days_ago` days ago, with its tasks and their reasons.
fn reminder_run(rt: &mut Runtime<crate::App>, days_ago: i64, tasks: &[(i64, &str)]) {
    let ids: Vec<i64> = tasks.iter().map(|(id, _)| *id).collect();
    let reasons: Vec<&str> = tasks.iter().map(|(_, reason)| *reason).collect();
    let extra = format!(r#"{{"Reminder":{{"reasons":[{}],"more":0}}}}"#, reasons.join(","));
    let at = (chrono::Local::now() - chrono::Duration::days(days_ago)).timestamp_millis();
    rt.state
        .store
        .with_bots(|db| {
            db.execute(
                "INSERT INTO bot_runs(bot,title,body,at,sources,status,extra) VALUES(0,'Task reminder · Mon','1 task needs your attention.',?1,?2,'pending',?3)",
                rusqlite::params![at, serde_json::to_string(&ids).unwrap(), extra],
            )
        })
        .unwrap();
}

fn today_page(rt: &mut Runtime<crate::App>) {
    crate::pages::bot_view::load(&mut rt.state);
    rt.state.store.reload();
    rt.state.page = crate::Page::Today;
    rt.set_viewport((1281.0, 860.0), 1.0);
    frames(rt);
}

/// The Not moving group of Today holds only the tasks nobody touched, and only from today's reminder.
#[test]
fn not_moving_holds_only_untouched_tasks_of_todays_reminder() {
    let (_dir, mut rt) = page(&[(true, "halo"), (false, "Halo.")]);
    let still = task(&mut rt, "Susun proposal", "in_progress", None);
    let late = task(&mut rt, "Check invoice", "todo", None);
    let older = task(&mut rt, "Rapikan catatan", "in_progress", None);
    reminder_run(&mut rt, 0, &[(still, r#"{"Untouched":4}"#), (late, r#"{"Late":2}"#)]);
    reminder_run(&mut rt, 1, &[(older, r#"{"Untouched":6}"#)]);
    today_page(&mut rt);
    assert!(rect(&rt, &format!("remind-task-{still}")).is_some(), "today's untouched task is in Not moving");
    assert!(rect(&rt, &format!("remind-task-{late}")).is_none(), "an overdue task is not in Not moving");
    assert!(rect(&rt, &format!("remind-task-{older}")).is_none(), "yesterday's reminder is not in Not moving");
}

/// A reminder stays in My work, but without "Open in chat": it is about tasks, not a chat.
#[test]
fn a_reminder_in_my_work_has_no_open_in_chat() {
    let (_dir, mut rt) = page(&[(true, "halo"), (false, "Halo.")]);
    let still = task(&mut rt, "Susun proposal", "in_progress", None);
    reminder_run(&mut rt, 0, &[(still, r#"{"Untouched":4}"#)]);
    let report = rt
        .state
        .store
        .with_bots(|db| {
            db.execute(
                "INSERT INTO bot_runs(bot,title,body,at,sources,status) VALUES(0,'Weekly report · Mon','All good.',?1,'[]','pending')",
                [chrono::Local::now().timestamp_millis()],
            )
            .unwrap();
            db.last_insert_rowid()
        })
        .unwrap();
    crate::pages::bot_view::load(&mut rt.state);
    let reminder = rt.state.bot_ui.fleet.runs.iter().find(|run| run.id != report).unwrap().id;
    crate::pages::bot_view::enter(&mut rt.state, true);
    crate::pages::bot_view::show_work(&mut rt.state, Some(reminder));
    rt.set_viewport((1281.0, 860.0), 1.0);
    frames(&mut rt);
    assert!(rect(&rt, &format!("remind-task-{still}")).is_some(), "the reminder is unfolded in My work");
    assert!(rect(&rt, "bot-open-chat").is_none(), "a reminder offers Open in chat");
    crate::pages::bot_view::show_work(&mut rt.state, Some(report));
    rt.set_viewport((1280.0, 860.0), 1.0);
    frames(&mut rt);
    assert!(rect(&rt, "bot-open-chat").is_some(), "a report still offers Open in chat");
}

/// Runs the page like the app does: what a press left for the next poll happens too.
fn settle(rt: &mut Runtime<crate::App>) {
    rt.update(|s, tx| {
        crate::pages::poll_chat(s, tx);
    });
    for _ in 0..40 {
        rt.frame(1.0 / 60.0);
    }
}

/// A finished run of a routine of `bot`, not opened yet.
fn finished(rt: &mut Runtime<crate::App>, bot: i64, title: &str, body: &str) -> i64 {
    let id = rt
        .state
        .store
        .with_bots(|db| {
            db.execute(
                "INSERT INTO bot_runs(bot,title,body,at,sources,status,extra) VALUES(?1,?2,?3,?4,'[]','pending','\"Answer\"')",
                rusqlite::params![bot, title, body, chrono::Local::now().timestamp_millis()],
            )
            .unwrap();
            db.last_insert_rowid()
        })
        .unwrap();
    crate::pages::bot_view::load(&mut rt.state);
    id
}

const JOBS: &str = "## Lowongan Treasury Terbaru\n\nBank BTN sudah tutup.";

/// Opening the result of a routine used to put a chat of the report alone on the page, so the
/// conversation the user was in seemed to be gone.
#[test]
fn a_report_joins_the_conversation_and_never_takes_its_place() {
    let talk = [(true, "berapa kisaran gaji treasury"), (false, "Sekitar Rp15 juta."), (true, "ingatkan lowongan tiap pagi"), (false, "Siap, tiap jam 9.")];
    let (dir, mut rt) = page(&talk);
    crate::pages::assistant::save_chats(&mut rt.state);
    let run = finished(&mut rt, 0, "Lowongan", JOBS);
    rt.set_viewport((1281.0, 860.0), 1.0);
    frames(&mut rt);
    press(&mut rt, &format!("chat-news-{run}"));
    settle(&mut rt);
    let words = |app: &crate::App| app.chat.thread.iter().map(|(_, words)| words.clone()).collect::<Vec<_>>();
    let all = [talk[0].1, talk[1].1, talk[2].1, talk[3].1, JOBS];
    assert_eq!(words(&rt.state), all);
    assert!(rect(&rt, "chat-turn-1").is_some() && rect(&rt, "chat-turn-4").is_some());
    // Opened again it is shown where it stands, also after more was said.
    rt.state.chat.thread.extend([(true, "yang lain?".to_owned()), (false, "Belum ada.".to_owned())]);
    crate::pages::assistant::save_chats(&mut rt.state);
    crate::pages::bot_remind::open_report(&mut rt.state, run);
    settle(&mut rt);
    assert_eq!((rt.state.chat.thread.len(), rt.state.chat.chats.len()), (7, 1));
    // A second report has its title above it when it brings none.
    let rates = finished(&mut rt, 0, "Kurs pagi", "Rp16.250");
    crate::pages::bot_remind::open_report(&mut rt.state, rates);
    assert_eq!(rt.state.chat.thread[7].1, "**Kurs pagi**\n\nRp16.250");
    drop(rt);
    let mut app = crate::test_app(dir.path());
    crate::pages::load_chats(&mut app);
    assert_eq!((app.chat.thread.len(), app.chat.chats.len()), (8, 1), "all of it is there after a restart");
}

/// Vestra 0.9.0 to 0.10.0 left chats that hold a report alone. The conversation comes back in
/// front of them, and nothing of either is lost.
#[test]
fn a_conversation_that_a_report_covered_comes_back() {
    let (dir, mut rt) = page(&[(true, "halo"), (false, "Halo.")]);
    crate::pages::assistant::save_chats(&mut rt.state);
    let run = finished(&mut rt, 0, "Lowongan", JOBS);
    // Legacy fixture: a report was opened as its own conversation before upgrading.
    crate::pages::assistant_view::new_chat(&mut rt.state);
    crate::pages::bot_requests::answer(&mut rt.state, "", JOBS, crate::pages::bot_requests::Outcome::report(run, true));
    assert_eq!(rt.state.chat.chats.len(), 2);
    drop(rt);
    let mut app = crate::test_app(dir.path());
    crate::pages::bot_view::load(&mut app);
    crate::pages::load_chats(&mut app);
    assert_eq!(app.chat.thread, [(true, "halo".to_owned()), (false, "Halo.".to_owned()), (false, JOBS.to_owned())]);
    assert_eq!(app.chat.chats.len(), 1);
    let chat = app.chat.current;
    crate::pages::bot_remind::open_report(&mut app, run);
    assert_eq!(app.chat.current, chat);
    assert_eq!(app.chat.thread.len(), 3, "opening an already imported report must not duplicate it");
}

/// Two reports arriving during a live answer do not replace or duplicate that timeline.
#[test]
fn two_reports_wait_while_busy_and_join_the_same_timeline_after_restart() {
    use crate::pages::assistant_make::Want;
    let (dir, mut rt) = page(&[(true, "first question"), (false, "first answer"), (true, "working question")]);
    crate::pages::assistant::save_chats(&mut rt.state);
    let original = rt.state.chat.current;
    let before = rt.state.chat.thread.clone();
    let (sender, receiver) = std::sync::mpsc::channel();
    rt.state.chat.waiting = Some((receiver, Want::Chat));
    let first = finished(&mut rt, 0, "First report", "Report one body");
    let second = finished(&mut rt, 0, "Second report", "Report two body");
    for run in [first, second] {
        crate::pages::bot_remind::open_report(&mut rt.state, run);
        assert_eq!(rt.state.chat.current, original);
        assert_eq!(rt.state.chat.thread, before);
        assert!(rt.state.chat.busy());
    }
    sender.send(Ok(crate::pages::assistant::Answer::plain("working answer".into()))).unwrap();
    crate::pages::assistant::poll_chat(&mut rt.state, &mut rune::Tx::default());
    assert_eq!(rt.state.chat.thread.last().unwrap().1, "working answer");
    drop(rt);
    let mut app = crate::test_app(dir.path());
    crate::pages::bot_view::load(&mut app);
    crate::pages::load_chats(&mut app);
    assert_eq!(app.chat.current, original);
    for run in [first, second, first, second] {
        crate::pages::bot_remind::open_report(&mut app, run);
        assert_eq!(app.chat.current, original);
    }
    assert_eq!(app.chat.chats.len(), 1);
    assert_eq!(app.chat.thread.len(), 6);
    for run in [first, second] {
        assert_eq!(app.chat.outcomes.iter().filter(|out| out.run == Some(run)).count(), 1);
    }
    crate::pages::load_chats(&mut app);
    assert_eq!(app.chat.thread.len(), 6);
    assert_eq!(app.chat.current, original);
}


/// A report does not overwrite an unsent draft, even in a new empty timeline.
#[test]
fn a_report_beside_an_unsent_draft_does_not_take_its_place() {
    let (_dir, mut rt) = page(&[]);
    rt.state.chat.prompt = rune::TextEdit::new("belum terkirim");
    let rates = finished(&mut rt, 0, "Kurs pagi", "Rp16.250");
    crate::pages::bot_remind::open_report(&mut rt.state, rates);
    rt.set_viewport((1281.0, 860.0), 1.0);
    frames(&mut rt);
    assert!(rect(&rt, "report-panel").is_some() && rt.state.chat.prompt.text == "belum terkirim");
    let (_dir, mut rt) = page(&[]);
    let run = finished(&mut rt, 0, "Lowongan", JOBS);
    crate::pages::bot_remind::open_report(&mut rt.state, run);
    assert_eq!((rt.state.chat.thread.len(), rt.state.chat.chats[0].title.as_str()), (1, "Lowongan"));
}

#[test]
fn an_old_report_in_a_combined_timeline_does_not_repeat() {
    use crate::pages::bot_requests::{Outcome, answer};
    let (dir, mut rt) = page(&[(true, "Lama"), (false, "Siap.")]);
    crate::pages::assistant::save_chats(&mut rt.state);
    let run = finished(&mut rt, 0, "Lowongan", JOBS);
    crate::pages::bot_remind::open_report(&mut rt.state, run);
    crate::pages::assistant_view::new_chat(&mut rt.state);
    answer(&mut rt.state, "Baru", "Siap.", Outcome::default());
    drop(rt);
    let mut app = crate::test_app(dir.path());
    crate::pages::bot_view::load(&mut app);
    crate::pages::load_chats(&mut app);
    let id = app.chat.current;
    crate::pages::bot_remind::open_report(&mut app, run);
    let words: Vec<_> = app.chat.thread.iter().map(|(_, words)| words.as_str()).collect();
    assert_eq!(words, ["Lama", "Siap.", JOBS, "Baru", "Siap."]);
    assert_eq!(app.chat.chats.len(), 1);
    assert_eq!(app.chat.current,id);
}

/// Every way a notification leads into Vestra Bot, with the app open and right after it was
/// started, keeps the older messages on the page above what is new.
#[test]
fn every_notification_keeps_the_older_messages_in_sight() {
    use crate::NotchJump;
    let (dir, mut rt) = page(&[(true, "halo"), (false, "Halo.")]);
    crate::pages::assistant::save_chats(&mut rt.state);
    let kept = |rt: &Runtime<crate::App>| {
        rt.state.page == crate::Page::Assistant
            && rt.state.chat.thread[0].1 == "halo"
            && rect(rt, "chat-mine-0").is_some_and(|[_, y, _, h]| y >= 44.0 && y + h <= 860.0)
    };
    // The notification of a report that was closed in the Notch meanwhile, and one of none.
    crate::refresh_main(&mut rt.state, Some(NotchJump::Reports));
    settle(&mut rt);
    assert!(kept(&rt) && rt.state.chat.thread.len() == 2);
    let run = finished(&mut rt, 0, "Kurs pagi", "Rp16.250");
    rt.set_viewport((1281.0, 860.0), 1.0);
    frames(&mut rt);
    assert!(kept(&rt), "a report that only came in changes nothing");
    let ways = [NotchJump::Report(run), NotchJump::Reports, NotchJump::Chat(0), NotchJump::Page(crate::Page::Assistant)];
    for (n, way) in ways.into_iter().enumerate() {
        rt.state.page = if n % 2 == 0 { crate::Page::Today } else { crate::Page::Assistant };
        crate::refresh_main(&mut rt.state, Some(way));
        settle(&mut rt);
        assert!(kept(&rt) && rt.state.chat.thread.len() == 3, "way {n}");
    }
    drop(rt);
    // The app was closed: it starts with the jump already waiting.
    let mut app = crate::test_app(dir.path());
    crate::pages::bot_view::load(&mut app);
    crate::pages::load_chats(&mut app);
    let mut rt = Runtime::new(app, crate::view, (1280.0, 860.0), rune::Env::new(true, 1.0));
    let next = finished(&mut rt, 0, "Lowongan", JOBS);
    crate::refresh_main(&mut rt.state, Some(NotchJump::Report(next)));
    settle(&mut rt);
    assert!(kept(&rt) && rt.state.chat.thread.len() == 4);
}

/// Another bot's report opens in that bot's conversation, and the one it was opened from stays.
#[test]
fn a_report_of_another_bot_keeps_both_conversations() {
    let (_dir, mut rt) = page(&[(true, "halo"), (false, "Halo.")]);
    crate::pages::assistant::save_chats(&mut rt.state);
    let app = &mut rt.state;
    let ui = &mut app.bot_ui;
    let bot = app.store.with_bots(|db| ui.fleet.add_scoped(db, "Research Bot".into(), String::new(), None)).unwrap().unwrap();
    crate::pages::assistant::switch_bot(app, bot);
    app.chat.thread = vec![(true, "cari lowongan".into()), (false, "Ada satu.".into())];
    crate::pages::assistant::save_chats(app);
    crate::pages::assistant::switch_bot(app, 0);
    let run = finished(&mut rt, bot, "Lowongan", JOBS);
    crate::pages::bot_remind::open_report(&mut rt.state, run);
    assert_eq!((rt.state.bot_ui.active, rt.state.chat.thread.len()), (bot, 3));
    crate::pages::assistant::switch_bot(&mut rt.state, 0);
    assert_eq!(rt.state.chat.thread.len(), 2);
}

/// A question of the bot can only be answered while it is the last thing said, so the report
/// stands beside the chat until then and the chat stays on the page.
#[test]
fn a_report_stands_beside_the_chat_while_the_bot_asks_something() {
    let (_dir, mut rt) = page(&[(true, "halo")]);
    crate::pages::bot_requests::answer(&mut rt.state, "", "Kota mana?", crate::pages::bot_requests::Outcome::asking("cuaca {}".into()));
    let run = finished(&mut rt, 0, "Lowongan", JOBS);
    for size in [(1281.0, 860.0), (700.0, 760.0)] {
        crate::pages::bot_remind::open_report(&mut rt.state, run);
        rt.set_viewport(size, 1.0);
        frames(&mut rt);
        assert_eq!(rt.state.chat.thread.len(), 2);
        assert!(rect(&rt, "chat-mine-0").is_some() && rect(&rt, "chat-turn-1").is_some(), "the chat is still there");
        let [x, _, w, _] = rect(&rt, "report-panel").unwrap();
        assert!(x > 0.0 && x + w <= size.0);
        press(&mut rt, "report-panel-close");
        assert!(rect(&rt, "report-panel").is_none() && rect(&rt, "chat-mine-0").is_some());
    }
    // Escape closes it as well.
    crate::pages::bot_remind::open_report(&mut rt.state, run);
    assert!(crate::pages::bot_view::escape(&mut rt.state));
    rt.set_viewport((1281.0, 860.0), 1.0);
    frames(&mut rt);
    assert!(rect(&rt, "report-panel").is_none() && rect(&rt, "chat-turn-1").is_some());
}

/// A long report is shown from its first line, below the last words that were said before it:
/// under a short chat and a long one, and also when the window was minimized as it was opened.
#[test]
fn a_long_report_starts_at_its_top_under_the_chat() {
    for (said, minimized) in [(1, false), (1, true), (60, false), (60, true)] {
        let (_dir, mut rt) = page(&[(true, "halo"), (false, &"Baris jawaban.\n\n".repeat(said))]);
        crate::pages::assistant::save_chats(&mut rt.state);
        let run = finished(&mut rt, 0, "Lowongan", &format!("## Lowongan\n\n{}", "- Satu lowongan lagi\n".repeat(80)));
        if minimized {
            rt.set_viewport((1281.0, 1.0), 1.0);
            frames(&mut rt);
        }
        crate::pages::bot_remind::open_report(&mut rt.state, run);
        settle(&mut rt);
        rt.set_viewport((1281.0, 860.0), 1.0);
        settle(&mut rt);
        let (chat, report) = (rect(&rt, "chat-thread-scroll").unwrap()[1], rect(&rt, "chat-turn-2").unwrap()[1]);
        assert!((60.0..300.0).contains(&(report - chat)), "{said} {minimized}: the report starts at {report}, the chat at {chat}");
        let [_, y, _, h] = rect(&rt, "chat-turn-1").unwrap();
        assert!(y + h > chat + 20.0, "{said} {minimized}: the words before it are still in sight");
    }
}

/// Old conversations join one timeline at restart without repeating messages.
#[test]
fn old_chat_history_becomes_one_timeline() {
    use crate::pages::bot_requests::{Outcome, answer};
    let (dir, mut rt) = page(&[(true, "Obrolan 0"), (false, "Siap.")]);
    crate::pages::assistant::save_chats(&mut rt.state);
    // Construct legacy separate chats using the old internal helper; no UI creates them now.
    for n in 1..6 {
        crate::pages::assistant_view::new_chat(&mut rt.state);
        answer(&mut rt.state, &format!("Obrolan {n}"), "Siap.", Outcome::default());
    }
    drop(rt);
    let mut app = crate::test_app(dir.path());
    crate::pages::load_chats(&mut app);
    assert_eq!(app.chat.chats.len(), 1);
    assert_eq!(app.chat.thread.len(), 12);
    for (n, (mine, words)) in app.chat.thread.iter().filter(|(mine,_)| *mine).enumerate() {
        assert!(*mine);
        assert_eq!(words, &format!("Obrolan {n}"));
    }
    crate::pages::load_chats(&mut app);
    assert_eq!(app.chat.thread.len(), 12);
}


/// Chats that could not be read at the start come back with the next save instead of being
/// written over by it.
#[test]
fn a_save_never_drops_a_conversation_that_is_stored() {
    use crate::pages::bot_requests::{Outcome, answer};
    let (dir, mut rt) = page(&[(true, "Lama"), (false, "Siap.")]);
    crate::pages::assistant::save_chats(&mut rt.state);
    drop(rt);
    let mut app = crate::test_app(dir.path());
    assert!(app.chat.chats.is_empty(), "nothing was read");
    answer(&mut app, "Baru", "Siap.", Outcome::default());
    let titles: Vec<_> = app.chat.chats.iter().map(|chat| (chat.id, chat.title.as_str())).collect();
    assert_eq!(titles, [(2, "Baru"), (1, "Lama")]);
    app.store.write(|db| vestra_core::write_setting(db, "native.chats", "{rusak")).unwrap();
    answer(&mut app, "Lagi", "Siap.", Outcome::default());
    assert_eq!(app.store.setting("native.chats.unreadable").as_deref(), Some("{rusak"));
    assert_eq!(app.chat.chats.len(), 2);
}

#[test]
fn busy_composer_queues_click_and_enter_without_losing_stop() {
    let (_dir, mut rt) = page(&[(true, "First work")]);
    let (_tx, rx) = std::sync::mpsc::channel();
    rt.state.chat.waiting = Some((rx, super::assistant_make::Want::Chat));
    rt.state.chat.prompt = rune::TextEdit::new("Queued via click");
    rt.set_viewport((760., 700.), 1.0);
    frames(&mut rt);
    for key in ["ask", "bot-stop"] {
        let [x, _, w, _] = rect(&rt, key).expect(key);
        assert!(x >= 0. && x + w <= 760.);
    }
    press(&mut rt, "ask");
    let chat = rt.state.chat.current.expect("saved original chat");
    assert_eq!(rt.state.chat.queue.count(chat), 1);
    assert!(rt.state.chat.prompt.text.is_empty());
    rt.state.chat.prompt = rune::TextEdit::new("Queued via enter");
    rt.state.chat.prompt.focused = true;
    frames(&mut rt);
    press(&mut rt, "chat-input");
    rt.key(rune::KeyEvent { key: rune::Key::Enter, mods: rune::Mods::default() });
    frames(&mut rt);
    assert_eq!(rt.state.chat.queue.count(chat), 2);
    assert_eq!(rt.state.chat.thread.len(), 1);
    press(&mut rt, "chat-queue-remove-1");
    assert_eq!(rt.state.chat.queue.count(chat), 1);
    assert!(rect(&rt, "bot-stop").is_some());
}
