//! New bot mascots + type & colour picker (#316, J01–J11).

use crate::bots::{Animal, Motion};
use crate::pages::bot_view;
use crate::pages::mascot::{self, Pose, Tint};
use crate::{App, Page};
use rune::{Color, Cx, ElementInfo, Env, Key, KeyEvent, Mods, Runtime, el};
use rune_kit::Kit;

struct Window {
    rt: Runtime<App>,
    root: tempfile::TempDir,
}

const SIZE: (f32, f32) = (1280.0, 860.0);

fn rgb(hex: &str) -> [u8; 3] {
    let hex = hex.trim_start_matches('#');
    let byte = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).unwrap();
    [byte(0), byte(2), byte(4)]
}

fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    [0, 1, 2].map(|i| (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * t).round().clamp(0.0, 255.0) as u8)
}

fn near(p: &[u8], want: [u8; 3], tol: u8) -> bool {
    p[3] > 200 && (0..3).all(|i| p[i].abs_diff(want[i]) <= tol)
}

fn count_rgb(data: &[u8], want: [u8; 3], tol: u8) -> usize {
    data.chunks(4).filter(|p| near(p, want, tol)).count()
}

/// Pixels of the orange eye slit, allowing for the blend with the face at 32 px.
fn orange_slit(data: &[u8]) -> usize {
    data.chunks(4)
        .filter(|p| {
            p[3] > 200 && p[0] > 170 && (110..215).contains(&p[1]) && p[2] < 170 && p[0] > p[2] + 40
        })
        .count()
}

fn count_tones(data: &[u8], base: [u8; 3]) -> usize {
    let light = mix(base, [255, 255, 255], 0.28);
    let shade = mix(base, [0, 0, 0], 0.22);
    data.chunks(4)
        .filter(|p| near(p, light, 14) || near(p, shade, 14))
        .count()
}

/// Expected (base, light, shade, inner) for an animal with no custom colour, from the #316 mockup.
fn default_tones(animal: Animal) -> ([u8; 3], [u8; 3], [u8; 3], [u8; 3]) {
    if animal == Animal::Fox {
        return (rgb("e3e5ee"), rgb("ffffff"), rgb("a9abb8"), rgb("7d808c"));
    }
    let base = match animal {
        Animal::Fox => unreachable!(),
        Animal::Bear => rgb("d79a7e"),
        Animal::Cat => rgb("86a9d6"),
        Animal::Rabbit => rgb("9cc79a"),
        Animal::Deer => rgb("c49bc4"),
        Animal::Dog => rgb("d8b27a"),
    };
    (
        base,
        mix(base, [255, 255, 255], 0.28),
        mix(base, [0, 0, 0], 0.22),
        mix(base, [0, 0, 0], 0.45),
    )
}

/// Render one mascot in isolation at `size` x `size` on `surface`.
fn render_face(
    animal: Animal,
    color: Option<[u8; 3]>,
    moving: Option<(Motion, bool, Pose)>,
    size: f32,
    surface: Color,
) -> (u32, u32, Vec<u8>) {
    let pad = 8.0;
    let total = size + pad * 2.0;
    struct State {
        animal: Animal,
        color: Option<[u8; 3]>,
        moving: Option<(Motion, bool, Pose)>,
        size: f32,
        surface: Color,
    }
    let state = State { animal, color, moving, size, surface };
    let mut rt = Runtime::new(
        state,
        |s: &State, _: &mut Cx<State>| {
            let k = Kit::neutral(true);
            el().size(s.size + 16.0, s.size + 16.0)
                .fill(s.surface)
                .center()
                .child(
                    el().key("mascot-probe").child(mascot::face_in(
                        s.animal,
                        s.moving,
                        s.size,
                        Some(Tint { color: s.color, surface: s.surface }),
                        &k,
                    )),
                )
        },
        (total, total),
        Env::new(true, 1.0),
    );
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    rt.capture_subtree_pixels("mascot-probe")
        .expect("mascot-probe pixels")
        .to_rgba()
        .unwrap()
}

fn rect_slice(w: u32, h: u32, data: &[u8], x0: u32, y0: u32, x1: u32, y1: u32) -> Vec<u8> {
    let mut out = Vec::new();
    for y in y0.min(h)..y1.min(h) {
        for x in x0.min(w)..x1.min(w) {
            let i = ((y * w + x) * 4) as usize;
            out.extend_from_slice(&data[i..i + 4]);
        }
    }
    out
}

impl Window {
    fn open() -> Self {
        let root = tempfile::tempdir().unwrap();
        let mut app = crate::test_app(root.path());
        bot_view::load(&mut app);
        app.store
            .write(|db| vestra_core::write_setting(db, "native.onboarded", "1"))
            .unwrap();
        app.page = Page::Assistant;
        Self::show(app, root)
    }

    fn show(app: App, root: tempfile::TempDir) -> Self {
        let mut window = Self { rt: Runtime::new(app, crate::view, SIZE, Env::new(true, 1.0)), root };
        window.settle();
        window
    }

    fn settle(&mut self) {
        for _ in 0..30 {
            self.rt.frame(1.0 / 60.0);
        }
    }

    fn has(&self, key: &str) -> bool {
        self.rt.find(key).is_some()
    }

    fn click(&mut self, key: &str) {
        assert!(self.has(key), "no {key}");
        self.rt.click(key);
        self.settle();
    }

    fn press(&mut self, key: Key, mods: Mods) {
        self.rt.key(KeyEvent { key, mods });
        self.settle();
    }

    fn type_in(&mut self, key: &str, words: &str) {
        self.click(key);
        for c in words.chars() {
            self.press(Key::Text(c.to_string()), Mods::default());
        }
    }

    fn element(&self, key: &str) -> Option<ElementInfo> {
        self.rt.elements().into_iter().find(|el| el.key.as_deref() == Some(key))
    }

    fn pixels(&mut self, key: &str) -> Vec<u8> {
        assert!(self.has(key), "no {key}");
        self.rt
            .capture_subtree_pixels(key)
            .unwrap_or_else(|e| panic!("{key}: {e}"))
            .to_rgba()
            .unwrap()
            .2
    }

    fn bot_id(&self, name: &str) -> i64 {
        self.rt
            .state
            .bot_ui
            .fleet
            .bots
            .iter()
            .find(|b| b.name == name)
            .unwrap_or_else(|| panic!("no bot {name}"))
            .id
    }

    fn stored_animal(&self, id: i64) -> Option<String> {
        let db = self.rt.state.store.reader().unwrap();
        db.query_row("SELECT animal FROM bots WHERE id=?", [id], |r| r.get(0)).unwrap()
    }

    fn stored_color(&self, id: i64) -> Option<String> {
        let db = self.rt.state.store.reader().unwrap();
        db.query_row("SELECT color FROM bots WHERE id=?", [id], |r| r.get(0)).unwrap()
    }

    fn animal(&self, id: i64) -> Animal {
        self.rt.state.bot_ui.fleet.bots.iter().find(|b| b.id == id).unwrap().animal
    }

    fn add_bot(&mut self, name: &str) -> i64 {
        self.click("bot-add");
        self.type_in("bot-name", name);
        self.click("bot-create");
        self.bot_id(name)
    }

    fn open_profile(&mut self, id: i64) {
        if self.rt.state.bot_ui.active != id {
            self.click(&format!("bot-{id}"));
        }
        if self.rt.find("panel-settings").is_none() {
            self.click("bot-panel-toggle");
        }
        self.click("panel-settings");
    }

    fn notch_face(&self, id: i64) -> Vec<u8> {
        let mut app = crate::test_app(self.root.path());
        bot_view::load(&mut app);
        app.notch = true;
        app.island.shell.prefs.bot = true;
        crate::pages::notch_bot::show_for_test(&mut app, id);
        let mut rt = Runtime::new(app, crate::view, (780.0, 330.0), Env::new(true, 1.0));
        for _ in 0..4 {
            rt.frame(1.0 / 60.0);
        }
        rt.capture_subtree_pixels(&format!("notch-bot-face-{id}"))
            .expect("notch face")
            .to_rgba()
            .unwrap()
            .2
    }
}

#[test]
fn j01_six_animals_render_two_tone_dark_inner_ears_and_almond_orange_slit_eyes() {
    let dark_bg = rune::color::hex("#0c0c0e").unwrap();
    let ink = rgb("0c0b0c");
    let orange = rgb("ffac68");

    for (animal, id) in Animal::ALL {
        let (w, h, px) = render_face(animal, None, None, 128.0, dark_bg);
        let (_, light, shade, inner) = default_tones(animal);

        // Two-tone split face: left half has light, right half has shade.
        let left = rect_slice(w, h, &px, 0, 0, w / 2, h);
        let right = rect_slice(w, h, &px, w / 2, 0, w, h);
        let left_light = count_rgb(&left, light, 14);
        let right_shade = count_rgb(&right, shade, 14);
        assert!(left_light > 400, "{id}: left half should be light, got {left_light} px");
        assert!(right_shade > 400, "{id}: right half should be shaded, got {right_shade} px");
        assert!(
            left_light > count_rgb(&left, shade, 14) * 3,
            "{id}: left half should be predominantly light"
        );
        assert!(
            right_shade > count_rgb(&right, light, 14) * 3,
            "{id}: right half should be predominantly shaded"
        );

        // Dark inner ears.
        let inner_px = count_rgb(&px, inner, 16);
        assert!(inner_px > 40, "{id}: dark inner ears missing, got {inner_px} px");

        // Almond dark eyes + orange slit (#ffac68) in the eye band.
        let eye_band = rect_slice(w, h, &px, w / 6, h * 35 / 100, w * 5 / 6, h * 72 / 100);
        let dark_eye_px = count_rgb(&eye_band, ink, 16);
        let slit_px = count_rgb(&eye_band, orange, 18);
        assert!(dark_eye_px > 60, "{id}: almond dark eyes missing, got {dark_eye_px} px");
        assert!(slit_px > 15, "{id}: #ffac68 eye slit missing, got {slit_px} px");
    }
}

#[test]
fn j02_add_bot_form_picks_animal_and_colour_and_shows_everywhere() {
    let mut w = Window::open();
    w.click("bot-add");
    for (_, id) in Animal::ALL {
        assert!(w.has(&format!("bot-animal-{id}")), "Add bot form missing bot-animal-{id}");
    }
    assert!(w.has("bot-color-default"), "Add bot form missing colour picker");
    assert!(w.has("bot-color-3fc777"), "Add bot form missing green preset");

    w.type_in("bot-name", "Rani");
    w.click("bot-animal-cat");
    w.click("bot-color-3fc777");
    w.click("bot-create");

    let id = w.bot_id("Rani");
    assert_eq!(w.animal(id), Animal::Cat, "created bot should be Cat");
    assert_eq!(w.stored_animal(id).as_deref(), Some("cat"));
    assert_eq!(w.stored_color(id).as_deref(), Some("#3fc777"));

    // Add a bot turn so the chat message face is visible too.
    w.rt.state.chat.thread.push((true, "Halo".into()));
    w.rt.state.chat.thread.push((false, "Halo, ini jawaban bot.".into()));
    w.rt.state.chat.current = None;
    crate::pages::assistant::save_chats(&mut w.rt.state);
    w.rt.invalidate();
    w.settle();

    let green = rgb("3fc777");
    assert!(count_tones(&w.pixels(&format!("bot-face-{id}")), green) > 20, "list face");
    assert!(count_tones(&w.pixels("bot-face-header"), green) > 10, "chat header face");
    assert!(count_tones(&w.pixels("bot-face-turn-1"), green) > 10, "chat message face");
    assert!(count_tones(&w.notch_face(id), green) > 10, "notch face");
}

#[test]
fn j03_profile_shows_new_mascot_picker_save_persists_cancel_discards() {
    let mut w = Window::open();
    let id = w.add_bot("Budi");
    let orig_animal = w.animal(id);

    w.open_profile(id);
    for (_, key) in Animal::ALL {
        assert!(w.has(&format!("bot-animal-{key}")), "profile missing bot-animal-{key}");
    }
    assert!(w.has("bot-color-ff9f5a"), "profile missing colour picker");
    // Picker card itself renders the new mascot (has #ffac68 eye slit).
    assert!(
        count_rgb(&w.pixels("bot-animal-fox"), rgb("ffac68"), 24) >= 2,
        "profile animal card should render the new mascot with orange eye slit"
    );

    // Pick Rabbit + Orange, then Cancel -> both discarded.
    w.click("bot-animal-rabbit");
    w.click("bot-color-ff9f5a");
    w.click("bot-cancel");
    assert_eq!(w.animal(id), orig_animal, "Cancel must discard animal change");
    assert_eq!(w.stored_color(id), None, "Cancel must discard colour change");

    // Pick Rabbit + Orange, then Save -> both persisted.
    w.open_profile(id);
    w.click("bot-animal-rabbit");
    w.click("bot-color-ff9f5a");
    w.click("bot-create");
    assert_eq!(w.animal(id), Animal::Rabbit, "Save must persist animal");
    assert_eq!(w.stored_animal(id).as_deref(), Some("rabbit"));
    assert_eq!(w.stored_color(id).as_deref(), Some("#ff9f5a"));
    assert!(count_tones(&w.pixels(&format!("bot-face-{id}")), rgb("ff9f5a")) > 20);
}

#[test]
fn j04_changing_bot_colour_recolours_light_shade_and_inner_ear_tones() {
    let dark_bg = rune::color::hex("#0c0c0e").unwrap();
    let green = rgb("3fc777");
    let purple = rgb("8b7cf6");

    let (_, _, px_g) = render_face(Animal::Cat, Some(green), None, 128.0, dark_bg);
    let (_, _, px_p) = render_face(Animal::Cat, Some(purple), None, 128.0, dark_bg);

    for (name, c, px, other) in [("green", green, &px_g, purple), ("purple", purple, &px_p, green)] {
        let light = mix(c, [255, 255, 255], 0.28);
        let shade = mix(c, [0, 0, 0], 0.22);
        let inner = mix(c, [0, 0, 0], 0.45);
        assert!(count_rgb(px, light, 14) > 400, "{name}: light tone missing");
        assert!(count_rgb(px, shade, 14) > 400, "{name}: shade tone missing");
        assert!(count_rgb(px, inner, 16) > 40, "{name}: inner ear tone missing");
        assert_eq!(count_tones(px, other), 0, "{name}: should not contain old colour");
    }
}

#[test]
fn j05_dark_bot_colour_switches_eye_slit_to_light_for_readability() {
    let bg = rune::color::hex("#2a2a30").unwrap();
    let dark_color = rgb("111111");
    let bright_color = rgb("86a9d6");
    let light_slit = rgb("f4f4f5");
    let orange_slit = rgb("ffac68");

    for animal in [Animal::Fox, Animal::Bear, Animal::Cat] {
        let (w, h, px_dark) = render_face(animal, Some(dark_color), None, 128.0, bg);
        let eyes_dark = rect_slice(w, h, &px_dark, w / 5, h * 38 / 100, w * 4 / 5, h * 70 / 100);
        let light_px = count_rgb(&eyes_dark, light_slit, 20);
        let orange_px = count_rgb(&eyes_dark, orange_slit, 20);
        assert!(light_px > 12, "{animal:?} on dark colour: light eye slit missing, got {light_px}");
        assert_eq!(orange_px, 0, "{animal:?} on dark colour: eye slit should not stay orange");

        let (w, h, px_bright) = render_face(animal, Some(bright_color), None, 128.0, bg);
        let eyes_bright = rect_slice(w, h, &px_bright, w / 5, h * 38 / 100, w * 4 / 5, h * 70 / 100);
        assert!(count_rgb(&eyes_bright, orange_slit, 20) > 12, "{animal:?} on bright colour: orange slit missing");
    }
}

#[test]
fn j06_default_colours_match_mockup_and_old_092_bots_keep_their_animal() {
    // Part A: default colours match the #316 mockup.
    let dark_bg = rune::color::hex("#0c0c0e").unwrap();
    for (animal, id) in Animal::ALL {
        let (_, _, px) = render_face(animal, None, None, 128.0, dark_bg);
        let (_, light, shade, inner) = default_tones(animal);
        assert!(count_rgb(&px, light, 14) > 400, "{id}: default light tone mismatch");
        assert!(count_rgb(&px, shade, 14) > 400, "{id}: default shade tone mismatch");
        assert!(count_rgb(&px, inner, 16) > 40, "{id}: default inner ear tone mismatch");
    }

    // Part B: 0.9.2 workspace (no colour column) upgrades with zero data loss and same animals.
    let root = tempfile::tempdir().unwrap();
    crate::test_app(root.path());
    let path = vestra_core::database_path(root.path());
    {
        let db = vestra_core::open_database(&path).unwrap();
        crate::bots::Fleet::load(&db).unwrap();
        db.execute_batch(
            "INSERT INTO bots(id,name,instructions,animal) VALUES(1,'Rusa','x','deer'),(2,'Anjing','y','dog'),(3,'Auto','z',NULL);",
        )
        .unwrap();
        let has: bool = db
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM pragma_table_info('bots') WHERE name='color')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        if has {
            db.execute_batch("ALTER TABLE bots DROP COLUMN color;").unwrap();
        }
    }
    let db = vestra_core::open_database(&path).unwrap();
    let fleet = crate::bots::Fleet::load(&db).expect("0.9.2 workspace loads");
    assert_eq!(fleet.bots.len(), 4);
    assert_eq!(fleet.bots[0].animal, Animal::Fox);
    assert_eq!(fleet.bots[1].animal, Animal::Deer);
    assert_eq!(fleet.bots[2].animal, Animal::Dog);
    assert_eq!(fleet.bots[3].animal, Animal::Rabbit);
    assert!(fleet.bots.iter().all(|b| b.color.is_none()));
}

#[test]
fn j07_all_six_animals_are_readable_and_distinguishable_at_24_32_and_128px() {
    let dark_bg = rune::color::hex("#0c0c0e").unwrap();
    let same = Some(rgb("86a9d6"));

    for size in [24.0_f32, 32.0, 128.0] {
        let rendered: Vec<(&str, Vec<u8>)> = Animal::ALL
            .iter()
            .map(|(a, id)| {
                let (_, _, px) = render_face(*a, same, None, size, dark_bg);
                let drawn = count_tones(&px, rgb("86a9d6"));
                let min_drawn = ((size * size) * 0.12) as usize;
                assert!(drawn >= min_drawn, "{id} at {size}px: too few drawn pixels ({drawn} < {min_drawn})");
                if size >= 32.0 {
                    assert!(
                        orange_slit(&px) >= 2,
                        "{id} at {size}px: orange eye slit not visible"
                    );
                }
                (*id, px)
            })
            .collect();

        for i in 0..rendered.len() {
            for j in (i + 1)..rendered.len() {
                let (id_a, px_a) = &rendered[i];
                let (id_b, px_b) = &rendered[j];
                let total = (px_a.len() / 4).max(1);
                let diff = px_a
                    .chunks(4)
                    .zip(px_b.chunks(4))
                    .filter(|(a, b)| {
                        a[0].abs_diff(b[0]) > 28
                            || a[1].abs_diff(b[1]) > 28
                            || a[2].abs_diff(b[2]) > 28
                    })
                    .count();
                let pct = (diff * 100) / total;
                assert!(
                    pct >= 4,
                    "at {size}px {id_a} vs {id_b} too similar ({diff}/{total} = {pct}%)"
                );
            }
        }
    }
}

#[test]
fn j08_changing_animal_keeps_colour_and_changing_colour_keeps_animal() {
    let mut w = Window::open();
    // In Add bot form:
    w.click("bot-add");
    w.type_in("bot-name", "Sari");
    w.click("bot-color-3fc777");
    w.click("bot-animal-deer");
    assert!(w.has("bot-color-check-3fc777"), "Add bot: picking animal must keep colour");
    assert!(w.has("bot-animal-check-deer"), "Add bot: Deer should be active");
    w.click("bot-color-ff9f5a");
    assert!(w.has("bot-animal-check-deer"), "Add bot: picking colour must keep animal");
    w.click("bot-create");
    let id = w.bot_id("Sari");
    assert_eq!(w.animal(id), Animal::Deer);
    assert_eq!(w.stored_color(id).as_deref(), Some("#ff9f5a"));

    // In Bot profile:
    w.open_profile(id);
    w.click("bot-animal-dog");
    assert!(w.has("bot-color-check-ff9f5a"), "Profile: changing animal must keep colour");
    w.click("bot-create");
    assert_eq!(w.animal(id), Animal::Dog);
    assert_eq!(w.stored_color(id).as_deref(), Some("#ff9f5a"));

    w.open_profile(id);
    w.click("bot-color-7f9ab6");
    assert!(w.has("bot-animal-check-dog"), "Profile: changing colour must keep animal");
    w.click("bot-create");
    assert_eq!(w.animal(id), Animal::Dog);
    assert_eq!(w.stored_color(id).as_deref(), Some("#7f9ab6"));
}

#[test]
fn j09_animal_and_colour_pickers_work_by_keyboard_with_a11y_labels_and_non_colour_active_mark() {
    let mut w = Window::open();
    w.click("bot-add");

    for (_, id) in Animal::ALL {
        let key = format!("bot-animal-{id}");
        let el = w.element(&key).unwrap_or_else(|| panic!("no {key}"));
        assert!(el.focusable, "{key} must be focusable");
        assert_eq!(el.role, "radio", "{key} must have role radio");
        assert!(el.label.as_deref().is_some_and(|l| !l.is_empty()), "{key} must have a11y label");
    }
    let active_marks = Animal::ALL
        .iter()
        .filter(|(_, id)| w.has(&format!("bot-animal-check-{id}")))
        .count();
    assert_eq!(active_marks, 1, "exactly one animal must have a non-colour active indicator");

    // Tab to Cat and press Enter.
    let mut reached_cat = false;
    for _ in 0..40 {
        w.press(Key::Tab, Mods::default());
        if w.element("bot-animal-cat").is_some_and(|el| el.focused) {
            reached_cat = true;
            break;
        }
    }
    assert!(reached_cat, "Tab must reach bot-animal-cat");
    w.press(Key::Enter, Mods::default());
    assert!(w.has("bot-animal-check-cat"), "Enter must select focused animal with non-colour mark");

    // Tab to green colour swatch and press Enter.
    let mut reached_color = false;
    for _ in 0..40 {
        w.press(Key::Tab, Mods::default());
        if w.element("bot-color-3fc777").is_some_and(|el| el.focused) {
            reached_color = true;
            break;
        }
    }
    assert!(reached_color, "Tab must reach bot-color-3fc777");
    w.press(Key::Enter, Mods::default());
    assert!(w.has("bot-color-check-3fc777"), "Enter must select focused colour with non-colour mark");

    // Profile also exposes non-colour active mark + a11y metadata.
    w.type_in("bot-name", "KeyboardBot");
    w.click("bot-create");
    let id = w.bot_id("KeyboardBot");
    w.open_profile(id);
    assert!(w.has("bot-animal-check-cat"), "Profile must show active animal mark");
    assert!(w.has("bot-color-check-3fc777"), "Profile must show active colour mark");
}

#[test]
fn j10_light_and_dark_themes_keep_new_mascot_readable_in_list_and_chat() {
    for theme in ["light", "dark"] {
        let mut w = Window::open();
        w.rt.state
            .store
            .write(|db| vestra_core::write_setting(db, "native.theme", theme))
            .unwrap();
        w.rt.invalidate();
        w.settle();

        // Vestra (silver Fox) stays readable in both list and chat header on light & dark themes.
        for key in ["bot-face-0", "bot-face-header"] {
            let px = w.pixels(key);
            let contrasting = px
                .chunks(4)
                .filter(|p| {
                    p[3] > 200
                        && if theme == "light" {
                            // Darker edge/eyes/shade visible on white/light background
                            p[0] < 130 && p[1] < 130 && p[2] < 130
                        } else {
                            // Bright silver visible on dark background
                            p[0] > 180 && p[1] > 180 && p[2] > 180
                        }
                })
                .count();
            assert!(contrasting > 15, "{theme} {key}: Vestra silver fox not readable ({contrasting} px)");
        }

        // A Bear bot renders its new two-tone mockup default in list and chat header.
        let id = w.add_bot("Beruang");
        w.open_profile(id);
        w.click("bot-animal-bear");
        w.click("bot-create");
        let bear_base = rgb("d79a7e");
        assert!(count_tones(&w.pixels(&format!("bot-face-{id}")), bear_base) > 15, "{theme}: list bear");
        assert!(count_tones(&w.pixels("bot-face-header"), bear_base) > 10, "{theme}: chat header bear");
    }
}

#[test]
fn j11_thinking_animation_works_with_new_mascot_and_idle_has_zero_wakes() {
    let dark_bg = rune::color::hex("#0c0c0e").unwrap();
    let (_, _, rest_px) = render_face(Animal::Fox, None, None, 64.0, dark_bg);
    let (shut_pose, _) = mascot::at(1600);
    let (_, _, shut_px) = render_face(Animal::Fox, None, Some((Motion::Blink, true, shut_pose)), 64.0, dark_bg);
    let (ear_pose, _) = mascot::at(2900);
    let (_, _, ear_px) = render_face(Animal::Fox, None, Some((Motion::Blink, true, ear_pose)), 64.0, dark_bg);

    // Rest face is the new mascot (has orange slit).
    assert!(count_rgb(&rest_px, rgb("ffac68"), 24) >= 4, "rest face must be the new mascot");
    // Thinking poses visibly change the rendered mascot (shut eyes & perked/leaned pose).
    assert_ne!(rest_px, shut_px, "thinking blink pose must change mascot pixels");
    assert_ne!(rest_px, ear_px, "thinking ear/lean pose must change mascot pixels");

    // Idle open conversation has no mascot motion and schedules zero wakes.
    let root = tempfile::tempdir().unwrap();
    let mut app = crate::test_app(root.path());
    bot_view::load(&mut app);
    app.page = Page::Assistant;
    app.island.reduced_motion.set(false);
    app.chat.thread.push((true, "Halo".into()));
    app.chat.thread.push((false, "Selesai".into()));
    assert!(mascot::moving(&app).is_none(), "idle open chat must not animate mascot");
    let mut tx = rune::Tx::default();
    assert!(!mascot::tick(&mut app, &mut tx), "idle tick must not change state");
    assert!(app.bot_ui.beat.is_none(), "idle must have no thinking beat");

    // Under reduced motion, even while busy, mascot stays still.
    app.island.reduced_motion.set(true);
    let (_send, recv) = std::sync::mpsc::channel();
    app.chat.waiting = Some((recv, crate::pages::assistant_make::Want::Chat));
    assert!(mascot::moving(&app).is_none(), "reduced motion must disable mascot motion");
    assert!(!mascot::tick(&mut app, &mut tx), "reduced motion tick must stay still");
    assert!(app.bot_ui.beat.is_none(), "reduced motion must disable thinking beat");
}
