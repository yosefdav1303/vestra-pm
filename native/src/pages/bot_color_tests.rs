//! Custom bot colours (#315, W01–W13): the colour section in "Add bot" and "Bot profile",
//! what gets stored per bot, and the colour the faces are drawn in.

use crate::bots::Animal;
use crate::pages::bot_view;
use crate::{App, Page};
use rune::{ElementInfo, Env, Key, KeyEvent, Mods, Runtime};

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

fn near(p: &[u8], want: [u8; 3]) -> bool {
    p[3] > 230 && (0..3).all(|i| p[i].abs_diff(want[i]) <= 10)
}

fn mix_rgb(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    [0, 1, 2].map(|i| (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * t).round().clamp(0.0, 255.0) as u8)
}

fn count_in(data: &[u8], hex: &str) -> usize {
    let base = rgb(hex);
    let light = mix_rgb(base, [255, 255, 255], 0.28);
    let shade = mix_rgb(base, [0, 0, 0], 0.22);
    data.chunks(4)
        .filter(|p| near(p, base) || near(p, light) || near(p, shade))
        .count()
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

    /// The same workspace after Vestra was closed and opened again.
    fn again(self) -> Self {
        let Self { rt, root } = self;
        drop(rt);
        let mut app = crate::test_app(root.path());
        bot_view::load(&mut app);
        app.page = Page::Assistant;
        Self::show(app, root)
    }

    fn settle(&mut self) {
        for _ in 0..30 {
            self.rt.frame(1.0 / 60.0);
        }
    }

    fn click(&mut self, key: &str) {
        assert!(self.has(key), "no {key}");
        self.rt.click(key);
        self.settle();
    }

    fn has(&self, key: &str) -> bool {
        self.rt.find(key).is_some()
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

    fn clear(&mut self, key: &str) {
        self.click(key);
        self.press(Key::End, Mods::default());
        for _ in 0..16 {
            self.press(Key::Backspace, Mods::default());
        }
    }

    fn element(&self, key: &str) -> Option<ElementInfo> {
        self.rt.elements().into_iter().find(|el| el.key.as_deref() == Some(key))
    }

    fn texts(&self) -> Vec<String> {
        self.rt.elements().into_iter().filter_map(|el| el.text).collect()
    }

    fn pixels(&mut self, key: &str) -> Vec<u8> {
        assert!(self.has(key), "no {key}");
        let px = self.rt.capture_subtree_pixels(key).unwrap_or_else(|e| panic!("{key}: {e}"));
        px.to_rgba().unwrap().2
    }

    /// How many pixels of `key` are close to `hex`.
    fn count(&mut self, key: &str, hex: &str) -> usize {
        count_in(&self.pixels(key), hex)
    }

    fn stored(&self, id: i64) -> Option<String> {
        let db = self.rt.state.store.reader().unwrap();
        db.query_row("SELECT color FROM bots WHERE id=?", [id], |r| r.get::<_, Option<String>>(0))
            .unwrap()
    }

    fn bot_id(&self, name: &str) -> i64 {
        self.rt.state.bot_ui.fleet.bots.iter().find(|b| b.name == name).unwrap().id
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
        self.click("bot-profile");
    }

    /// The Notch pill drawn for one bot of this workspace.
    fn notch_face(&self, id: i64) -> Vec<u8> {
        let mut notch = crate::test_app(self.root.path());
        bot_view::load(&mut notch);
        notch.notch = true;
        notch.island.shell.prefs.bot = true;
        let bot = notch.bot_ui.fleet.bots.iter().find(|b| b.id == id).unwrap();
        crate::pages::notch_bot::show_for_test(&mut notch, id);
        let mut rt = Runtime::new(notch, crate::view, (780.0, 330.0), Env::new(true, 1.0));
        for _ in 0..4 {
            rt.frame(1.0 / 60.0);
        }
        rt.capture_subtree_pixels(&format!("notch-bot-face-{id}")).expect("notch face").to_rgba().unwrap().2
    }
}

/// The preset palette from #315, by swatch key.
const PRESETS: [&str; 8] = ["c08a74", "7f9ab6", "8ea68a", "a68aa5", "a19e97", "ff9f5a", "3fc777", "dddfea"];

#[test]
fn w01_add_bot_offers_colours_and_a_preset_shows_everywhere() {
    let mut w = Window::open();
    w.click("bot-add");
    assert!(w.has("bot-color-default"), "Default choice");
    for hex in PRESETS {
        assert!(w.has(&format!("bot-color-{hex}")), "preset {hex}");
    }
    assert!(w.has("bot-color-custom"), "custom choice");
    assert!(w.has("bot-color-hex"), "hex field");
    w.type_in("bot-name", "Biru");
    w.click("bot-color-3fc777");
    w.click("bot-create");
    let id = w.bot_id("Biru");
    assert_eq!(w.stored(id).as_deref(), Some("#3fc777"));
    assert!(w.count(&format!("bot-face-{id}"), "3fc777") > 20, "list face");
    assert!(w.count("bot-face-header", "3fc777") > 10, "chat header face");
    w.rt.state.chat.thread.push((true, "Halo".into()));
    w.rt.state.chat.thread.push((false, "Halo, ini jawaban bot.".into()));
    w.rt.state.chat.current = None;
    crate::pages::assistant::save_chats(&mut w.rt.state);
    w.rt.invalidate();
    w.settle();
    assert!(w.count("bot-face-turn-1", "3fc777") > 10, "bot message face");
    assert!(count_in(&w.notch_face(id), "3fc777") > 10, "notch face");
}

#[test]
fn w02_profile_changes_only_that_bots_colour_on_save() {
    let mut w = Window::open();
    let one = w.add_bot("One");
    let two = w.add_bot("Two");
    w.open_profile(one);
    for key in ["bot-color-default", "bot-color-custom", "bot-color-hex"] {
        assert!(w.has(key), "{key}");
    }
    for hex in PRESETS {
        assert!(w.has(&format!("bot-color-{hex}")), "preset {hex}");
    }
    w.click("bot-color-ff9f5a");
    assert_eq!(w.stored(one), None, "nothing saved before Save");
    w.click("bot-create");
    assert_eq!(w.stored(one).as_deref(), Some("#ff9f5a"));
    assert_eq!(w.stored(two), None);
    assert!(w.count(&format!("bot-face-{one}"), "ff9f5a") > 20);
    assert!(w.count("bot-face-header", "ff9f5a") > 10);
}

#[test]
fn w03_custom_hex_with_or_without_hash_is_used() {
    let mut w = Window::open();
    let one = w.add_bot("One");
    w.open_profile(one);
    w.click("bot-color-custom");
    w.type_in("bot-color-hex", "#4f8cff");
    w.click("bot-create");
    assert_eq!(w.stored(one).as_deref(), Some("#4f8cff"));
    assert!(w.count(&format!("bot-face-{one}"), "4f8cff") > 20);

    w.click("bot-add");
    w.type_in("bot-name", "Three");
    w.click("bot-color-custom");
    w.type_in("bot-color-hex", "4F8C22");
    w.click("bot-create");
    let three = w.bot_id("Three");
    assert_eq!(w.stored(three).as_deref(), Some("#4f8c22"));
    assert!(w.count(&format!("bot-face-{three}"), "4f8c22") > 20);
}

#[test]
fn w04_colours_survive_closing_and_reopening() {
    let mut w = Window::open();
    let one = w.add_bot("One");
    w.open_profile(one);
    w.click("bot-color-a68aa5");
    w.click("bot-create");
    let mut w = w.again();
    if w.rt.state.bot_ui.active != one {
        w.click(&format!("bot-{one}"));
    }
    assert_eq!(w.stored(one).as_deref(), Some("#a68aa5"));
    assert!(w.count(&format!("bot-face-{one}"), "a68aa5") > 20);
    assert!(w.count("bot-face-header", "a68aa5") > 10);
    assert!(count_in(&w.notch_face(one), "a68aa5") > 10);
}

#[test]
fn w05_one_bots_colour_leaves_the_others_including_vestra() {
    let mut w = Window::open();
    let one = w.add_bot("One");
    let two = w.add_bot("Two");
    let vestra_before = w.pixels("bot-face-0");
    let two_before = w.pixels(&format!("bot-face-{two}"));
    w.open_profile(one);
    w.click("bot-color-ff9f5a");
    w.click("bot-create");
    assert_eq!(w.stored(0), None);
    assert_eq!(w.stored(two), None);
    assert_eq!(w.pixels("bot-face-0"), vestra_before, "Vestra unchanged");
    assert_eq!(w.pixels(&format!("bot-face-{two}")), two_before, "other bot unchanged");

    w.open_profile(0);
    w.click("bot-color-7f9ab6");
    w.click("bot-create");
    assert_eq!(w.stored(0).as_deref(), Some("#7f9ab6"));
    assert_eq!(w.stored(two), None);
    assert_eq!(w.pixels(&format!("bot-face-{two}")), two_before);
    assert!(w.count("bot-face-0", "7f9ab6") > 20, "Vestra takes its own colour");
}

#[test]
fn w06_bots_without_a_colour_look_as_before() {
    let mut w = Window::open();
    let one = w.add_bot("One");
    let own = match w.animal(one) {
        Animal::Bear => "c08a74",
        Animal::Cat => "7f9ab6",
        Animal::Rabbit => "8ea68a",
        Animal::Deer => "a68aa5",
        Animal::Dog => "a19e97",
        Animal::Fox => panic!("first bot is not a fox"),
    };
    assert!(w.count(&format!("bot-face-{one}"), own) > 20, "animal colour");
    w.open_profile(one);
    w.click("bot-color-ff9f5a");
    w.click("bot-color-default");
    w.click("bot-create");
    assert_eq!(w.stored(one), None);
    assert!(w.count(&format!("bot-face-{one}"), own) > 20);
    assert_eq!(w.count(&format!("bot-face-{one}"), "ff9f5a"), 0);

    // The fox takes the theme's text colour, and Default keeps it.
    assert_eq!(w.animal(0), Animal::Fox);
    let before = w.pixels("bot-face-0");
    w.open_profile(0);
    w.click("bot-color-default");
    w.click("bot-create");
    assert_eq!(w.pixels("bot-face-0"), before);
    assert_eq!(w.stored(0), None);
}

#[test]
fn w07_animal_and_colour_are_chosen_apart() {
    let mut w = Window::open();
    let one = w.add_bot("One");
    w.open_profile(one);
    w.click("bot-color-3fc777");
    w.click("bot-animal-deer");
    w.click("bot-create");
    assert_eq!(w.stored(one).as_deref(), Some("#3fc777"), "changing the animal keeps the colour");
    assert_eq!(w.animal(one), Animal::Deer);
    assert!(w.count(&format!("bot-face-{one}"), "3fc777") > 20);

    w.open_profile(one);
    w.click("bot-color-7f9ab6");
    w.click("bot-create");
    assert_eq!(w.animal(one), Animal::Deer, "changing the colour keeps the animal");
    assert_eq!(w.stored(one).as_deref(), Some("#7f9ab6"));
}

#[test]
fn w08_cancel_drops_unsaved_colour_changes() {
    let mut w = Window::open();
    let one = w.add_bot("One");
    w.open_profile(one);
    w.click("bot-color-ff9f5a");
    w.click("bot-create");
    w.open_profile(one);
    assert!(w.has("bot-color-check-ff9f5a"), "saved colour is the active choice");
    w.click("bot-color-3fc777");
    w.click("bot-cancel");
    assert_eq!(w.stored(one).as_deref(), Some("#ff9f5a"));
    assert!(w.count(&format!("bot-face-{one}"), "ff9f5a") > 20);
    w.open_profile(one);
    assert!(w.has("bot-color-check-ff9f5a"), "saved colour is the active choice");
    assert!(!w.has("bot-color-check-3fc777"));
}

#[test]
fn w09_invalid_hex_is_refused_with_a_message() {
    let mut w = Window::open();
    let one = w.add_bot("One");
    w.open_profile(one);
    w.click("bot-color-ff9f5a");
    w.click("bot-create");
    for bad in ["#12", "biru", "#GGHHII", "", "#4f8cff00", "4f 8cf"] {
        w.open_profile(one);
        w.click("bot-color-custom");
        w.clear("bot-color-hex");
        if !bad.is_empty() {
            w.type_in("bot-color-hex", bad);
        }
        w.click("bot-create");
        assert_eq!(w.stored(one).as_deref(), Some("#ff9f5a"), "{bad:?} must not change the colour");
        assert!(w.has("bot-profile-body"), "{bad:?}: profile stays open");
        assert!(w.texts().iter().any(|t| t.contains("#RRGGBB")), "{bad:?}: a clear message naming the format");
        w.click("bot-cancel");
    }
    w.click("bot-add");
    w.type_in("bot-name", "Broken");
    w.click("bot-color-custom");
    w.type_in("bot-color-hex", "#12");
    w.click("bot-create");
    assert!(!w.rt.state.bot_ui.fleet.bots.iter().any(|b| b.name == "Broken"));
    assert!(w.texts().iter().any(|t| t.contains("#RRGGBB")));
}

fn lum(c: [u8; 3]) -> f32 {
    let p = |v: u8| {
        let v = f32::from(v) / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * p(c[0]) + 0.7152 * p(c[1]) + 0.0722 * p(c[2])
}

#[test]
fn w10_presets_contrast_on_black_and_dark_custom_colours_stay_visible() {
    for hex in PRESETS {
        let ratio = (lum(rgb(hex)) + 0.05) / 0.05;
        assert!(ratio >= 3.0, "{hex} on black: {ratio}");
    }
    let mut w = Window::open();
    let one = w.add_bot("One");
    w.open_profile(one);
    w.click("bot-color-custom");
    w.type_in("bot-color-hex", "#111111");
    w.settle();
    assert!(w.has("bot-color-warning"), "warning for a colour under 3:1 on black");
    w.click("bot-create");
    assert_eq!(w.stored(one).as_deref(), Some("#111111"));
    let data = w.notch_face(one);
    let light = data.chunks(4).filter(|p| p[3] > 200 && p[0] > 170 && p[1] > 170 && p[2] > 170).count();
    assert!(light > 10, "light edge and light eyes on a dark face, got {light}");
    // A preset shows no warning.
    w.open_profile(one);
    w.click("bot-color-ff9f5a");
    assert!(!w.has("bot-color-warning"));
}

#[test]
fn w11_old_workspaces_load_with_every_bot_in_its_old_colour() {
    let root = tempfile::tempdir().unwrap();
    crate::test_app(root.path());
    let path = vestra_core::database_path(root.path());
    {
        // A workspace as 0.9.2 left it: bots without any colour column.
        let db = vestra_core::open_database(&path).unwrap();
        crate::bots::Fleet::load(&db).unwrap();
        db.execute_batch(
            "INSERT INTO bots(id,name,instructions,animal) VALUES(1,'Lama','x','cat'),(2,'Lama2','y',NULL);",
        )
        .unwrap();
        let has: bool = db
            .query_row("SELECT EXISTS (SELECT 1 FROM pragma_table_info('bots') WHERE name='color')", [], |r| r.get(0))
            .unwrap();
        if has {
            db.execute_batch("ALTER TABLE bots DROP COLUMN color;").unwrap();
        }
    }
    let db = vestra_core::open_database(&path).unwrap();
    let fleet = crate::bots::Fleet::load(&db).expect("old workspace opens");
    assert_eq!(fleet.bots.len(), 3);
    assert!(fleet.bots.iter().all(|b| b.color.is_none()));
    assert_eq!(fleet.bots[1].animal, Animal::Cat);
    let rows: Vec<(i64, String, String)> = db
        .prepare("SELECT id,name,instructions FROM bots ORDER BY id")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(
        rows,
        [(0, "Vestra".into(), "".into()), (1, "Lama".into(), "x".into()), (2, "Lama2".into(), "y".into())]
    );
    let again = crate::bots::Fleet::load(&db).unwrap();
    assert!(again.bots.iter().all(|b| b.color.is_none()));
}

#[test]
fn w12_colour_choices_work_from_the_keyboard_and_show_the_active_one() {
    let mut w = Window::open();
    w.click("bot-add");
    for key in ["bot-color-default", "bot-color-c08a74", "bot-color-custom"] {
        let el = w.element(key).unwrap_or_else(|| panic!("no {key}"));
        assert!(el.focusable, "{key} reachable by keyboard");
        assert_eq!(el.role, "radio", "{key} role");
        assert!(el.label.as_deref().is_some_and(|l| !l.is_empty()), "{key} label");
    }
    let hex = w.element("bot-color-hex").expect("hex field");
    assert!(hex.label.as_deref().is_some_and(|l| !l.is_empty()), "hex field label");
    assert!(w.has("bot-color-check-default"), "Default is active at first, marked by more than colour");
    let mut reached = false;
    for _ in 0..40 {
        w.press(Key::Tab, Mods::default());
        if w.element("bot-color-7f9ab6").is_some_and(|el| el.focused) {
            reached = true;
            break;
        }
    }
    assert!(reached, "Tab reaches a preset");
    w.press(Key::Enter, Mods::default());
    assert!(w.has("bot-color-check-7f9ab6"), "Return picks the focused preset");
    assert!(!w.has("bot-color-check-default"));
}

#[test]
fn w13_light_and_dark_themes_keep_bot_colours_readable() {
    for theme in ["light", "dark"] {
        let mut w = Window::open();
        w.rt
            .state
            .store
            .write(|db| vestra_core::write_setting(db, "native.theme", theme))
            .unwrap();
        w.settle();
        let one = w.add_bot("One");
        let faint = if theme == "light" { "#f2f2f2" } else { "#1a1a1a" };
        w.open_profile(one);
        w.click("bot-color-custom");
        w.type_in("bot-color-hex", faint);
        w.click("bot-create");
        let data = w.pixels(&format!("bot-face-{one}"));
        let n = data
            .chunks(4)
            .filter(|p| {
                p[3] > 200
                    && if theme == "light" {
                        p[0] < 90 && p[1] < 90 && p[2] < 90
                    } else {
                        p[0] > 170 && p[1] > 170 && p[2] > 170
                    }
            })
            .count();
        assert!(n > 8, "{theme}: edge that separates the face from the background, got {n}");
        let two = w.add_bot("Two");
        w.open_profile(two);
        w.click("bot-color-ff9f5a");
        w.click("bot-create");
        assert!(w.count(&format!("bot-face-{two}"), "ff9f5a") > 20, "{theme}: preset colour drawn");
    }
}

/// Pixels of `key` inside `rect` ([x, y, width, height] in window points).
fn crop(w: &mut Window, key: &str, rect: [f32; 4]) -> Vec<u8> {
    let px = w.rt.capture_subtree_pixels(key).unwrap_or_else(|e| panic!("{key}: {e}"));
    let (width, height, data) = px.to_rgba().unwrap();
    let origin = w.element(key).unwrap().rect;
    let x0 = (rect[0] - origin[0]).round().max(0.0) as usize;
    let y0 = (rect[1] - origin[1]).round().max(0.0) as usize;
    let x1 = ((rect[0] - origin[0] + rect[2]).round() as usize).min(width as usize);
    let y1 = ((rect[1] - origin[1] + rect[3]).round() as usize).min(height as usize);
    assert!(x0 < x1 && y0 < y1, "crop {rect:?} is inside {key}");
    let mut out = Vec::new();
    for y in y0..y1 {
        let row = (y * width as usize + x0) * 4..(y * width as usize + x1) * 4;
        out.extend_from_slice(&data[row]);
    }
    out
}

/// The big face at the top of the profile, which has no key of its own: the 52x52 box
/// at the top left of the profile body.
fn profile_preview(w: &mut Window) -> Vec<u8> {
    let body = w.element("bot-profile-body").expect("profile body").rect;
    let face = w
        .rt
        .elements()
        .into_iter()
        .find(|el| {
            let [x, y, width, height] = el.rect;
            (x - body[0] - 22.0).abs() < 1.0 && (y - body[1] - 6.0).abs() < 1.0 && width == 52.0 && height == 52.0
        })
        .expect("profile preview face");
    crop(w, "bot-profile-body", face.rect)
}

fn animal_colour(animal: Animal) -> &'static str {
    match animal {
        Animal::Bear => "d79a7e",
        Animal::Cat => "86a9d6",
        Animal::Rabbit => "9cc79a",
        Animal::Deer => "c49bc4",
        Animal::Dog => "d8b27a",
        Animal::Fox => panic!("not a fox"),
    }
}

#[test]
fn q5_profile_preview_uses_the_saved_colour() {
    let mut w = Window::open();
    w.click("bot-add");
    w.type_in("bot-name", "Hijau");
    w.click("bot-color-3fc777");
    w.click("bot-create");
    let id = w.bot_id("Hijau");
    assert_eq!(w.stored(id).as_deref(), Some("#3fc777"));
    w.open_profile(id);
    let green = count_in(&profile_preview(&mut w), "3fc777");
    assert!(green > 100, "profile preview face uses the saved colour, got {green} px");
}

#[test]
fn q6_default_then_save_clears_a_saved_colour() {
    let mut w = Window::open();
    w.click("bot-add");
    w.type_in("bot-name", "Hijau");
    w.click("bot-color-3fc777");
    w.click("bot-create");
    let id = w.bot_id("Hijau");
    assert_eq!(w.stored(id).as_deref(), Some("#3fc777"));
    let own = animal_colour(w.animal(id));
    w.open_profile(id);
    assert!(w.has("bot-color-check-3fc777"), "profile opens on the saved colour");
    w.click("bot-color-default");
    w.click("bot-create");
    assert_eq!(w.stored(id), None, "Default + Save stores no colour");
    let face = format!("bot-face-{id}");
    let animal = w.count(&face, own);
    assert!(animal > 20, "face back to the animal colour, got {animal} px");
    assert_eq!(w.count(&face, "3fc777"), 0, "old colour gone from the face");
}
