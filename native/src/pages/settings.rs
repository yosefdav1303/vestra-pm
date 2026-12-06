//! Settings: a section list on the left, the picked section's rows on the right.

use chrono::Local;
use rune::{Color, El, Icon, TextEdit, Tx, col, el, icon, row, spacer, text};
use rune_kit::{Kit, TextInput};

use super::parts::{Look, btn, face};
use crate::App;
use crate::i18n::{self, t};
use crate::ui;

const NAME: &str = "native.name";
const THEME: &str = "native.theme";
const PALETTE: &str = "native.palette";
const CITY: &str = "notch.weather_city";
const OK: &str = "#4ade80";

#[derive(Default)]
pub struct SettingsView {
    pub section: usize,
    pub name: TextEdit,
    pub city: TextEdit,
    pub loaded: bool,
    pub advanced: bool,
    pub said: Option<String>,
}

const NAV: [(&str, &[(&str, &Icon)]); 3] = [
    (
        "App",
        &[
            ("Appearance", &ui::PALETTE),
            ("Notch", &ui::MONITOR),
            ("Shortcuts", &ui::KEYBOARD),
        ],
    ),
    (
        "Data",
        &[
            ("Workspace", &ui::DATABASE),
            ("Backup & restore", &ui::DRIVE),
            ("AI provider", &ui::ASSISTANT),
        ],
    ),
    ("Other", &[("Updates", &ui::REFRESH), ("About", &ui::INFO)]),
];

/// (id, name, dark neutral, dark primary), as `src/renderer/lib/theme.ts` lists them.
const PALETTES: [(&str, &str, &str, &str); 11] = [
    ("vestra", "Vestra", "#0a0a0a", "#e8e8e8"),
    ("troupe", "Troupe", "#08090a", "#3b9eff"),
    ("cursor", "Cursor", "#181818", "#88c0d0"),
    ("catppuccin", "Catppuccin", "#1e1e2e", "#b4befe"),
    ("dracula", "Dracula", "#1d1e28", "#bd93f9"),
    ("nord", "Nord", "#2e3440", "#88c0d0"),
    ("gruvbox", "Gruvbox", "#282828", "#83a598"),
    ("tokyonight", "Tokyo Night", "#1a1b26", "#7aa2f7"),
    ("ayu", "Ayu", "#0b0e14", "#39bae6"),
    ("one-dark", "One Dark", "#282c34", "#61afef"),
    ("github", "GitHub", "#0d1117", "#58a6ff"),
];

const SHORTCUTS: [(&str, &[&str]); 5] = [
    ("Open search and commands", &["Ctrl", "K"]),
    ("Save the current page", &["Ctrl", "S"]),
    ("Block menu in the editor", &["/"]),
    ("Notes: previous / next line", &["↑", "↓"]),
    ("Quick add: save", &["Ctrl", "Enter"]),
];

const NOTCH_TABS: [(&str, &Icon); 8] = [
    ("Today", &ui::SUN),
    ("Capture", &ui::PLUS),
    ("Focus", &ui::TIMER),
    ("Media", &ui::MUSIC),
    ("Agenda", &ui::CALENDAR),
    ("Search", &ui::SEARCH),
    ("Reminders", &ui::BELL),
    ("System", &ui::GAUGE),
];

pub fn section_name(s: &App) -> &'static str {
    NAV.iter()
        .flat_map(|(_, items)| items.iter())
        .nth(s.set.section)
        .map_or("", |(name, _)| t(name))
}

fn saved(s: &App, key: &str, fallback: &str) -> String {
    s.store.setting(key).unwrap_or_else(|| fallback.to_owned())
}

fn on(s: &App, key: &str, fallback: bool) -> bool {
    match s.store.setting(key).as_deref() {
        Some("true") => true,
        Some("false") => false,
        _ => fallback,
    }
}

fn save(s: &mut App, key: &'static str, value: &str) {
    let value = value.to_owned();
    s.store
        .write(move |connection| vestra_core::write_setting(connection, key, &value));
    if key.starts_with("notch.") {
        super::island::prefs_saved();
    }
}

/// The React `.set-row`: a title with a note, then the control.
fn line(title: &str, note: &str, control: Option<El>, k: &Kit) -> El {
    let mut words = col().grow(1.0).w(0.0).child(
        text(title.to_owned())
            .font(face(12.5, 600.0).lh(18.0))
            .color(k.c.text_base),
    );
    if !note.is_empty() {
        words = words.child(
            text(note.to_owned())
                .font(face(11.5, 400.0).lh(16.0))
                .color(k.c.text_faint)
                .wrap(),
        );
    }
    let mut item = row()
        .w_full()
        .min_h(46.0)
        .py(5.0)
        .gap(10.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_muted)
        .child(words);
    if let Some(control) = control {
        item = item.child(control);
    }
    item
}

fn head(title: &str, about: &str, k: &Kit) -> El {
    col()
        .w_full()
        .child(
            text(title.to_owned())
                .font(ui::display(22.0, 800.0).lh(26.0))
                .color(k.c.text_base),
        )
        .child(
            el().pt(4.0).pb(14.0).child(
                text(about.to_owned())
                    .font(face(12.5, 400.0).lh(18.0))
                    .color(k.c.text_muted)
                    .wrap(),
            ),
        )
}

fn chip(words: &str, picked: bool, k: &Kit) -> El {
    let mut item = el()
        .h(19.0)
        .px(7.0)
        .center()
        .radius(5.0)
        .fill(k.c.layer_02)
        .role("button")
        .label(words.to_owned())
        .focusable(true)
        .press_on_return()
        .child(
            text(words.to_owned())
                .font(face(10.5, 650.0))
                .color(if picked {
                    k.c.text_base
                } else {
                    k.c.text_muted
                }),
        );
    if picked {
        item = item.border(1.0, k.c.text_base.alpha(0.34));
    }
    item
}

fn tint(words: String, ink: Color) -> El {
    el().h(19.0)
        .px(7.0)
        .center()
        .radius(10.0)
        .fill(ink.alpha(0.14))
        .child(text(words).font(face(10.5, 650.0)).color(ink))
}

fn muted(words: String, k: &Kit) -> El {
    text(words).font(face(12.5, 400.0)).color(k.c.text_muted)
}

/// The React `.sw` switch.
fn switch(s: &App, key: &'static str, fallback: bool, label: &str, k: &Kit) -> El {
    let lit = on(s, key, fallback);
    row()
        .size(30.0, 17.0)
        .radius(9.0)
        .px(2.0)
        .center_y()
        .fill(if lit { ui::rgb(OK) } else { k.c.layer_02 })
        .role("switch")
        .label(label.to_owned())
        .focusable(true)
        .press_on_return()
        .child(el().w(if lit { 13.0 } else { 0.0 }))
        .child(el().size(13.0, 13.0).radius(7.0).fill(Color::WHITE))
        .key(format!("set-switch-{key}"))
        .on_press(move |s: &mut App| save(s, key, if lit { "false" } else { "true" }))
}

fn choice(
    s: &App,
    key: &'static str,
    fallback: &str,
    options: &[(&'static str, &str)],
    k: &Kit,
) -> El {
    let now = saved(s, key, fallback);
    options
        .iter()
        .fold(row().gap(5.0).center_y(), |line, (id, name)| {
            let id = *id;
            line.child(
                chip(name, now == id, k)
                    .key(format!("set-{key}-{id}"))
                    .on_press(move |s: &mut App| {
                        save(s, key, id);
                        if key == "native.language" {
                            i18n::set_indonesian(id == "id");
                        }
                    }),
            )
        })
}

fn field(edit: &TextEdit, hint: &str, width: f32, k: &Kit) -> TextInput {
    let _ = k;
    TextInput::new(edit).placeholder(hint).width(Some(width))
}

fn save_name(s: &mut App, _: &mut Tx) {
    let name = s.set.name.text.trim().to_owned();
    save(s, NAME, &name);
}

fn save_city(s: &mut App, _: &mut Tx) {
    let city = s.set.city.text.trim().to_owned();
    save(s, CITY, &city);
}

fn appearance(s: &App, k: &Kit) -> El {
    let palette = saved(s, PALETTE, "vestra");
    let mut grid = col().w_full().gap(8.0).pt(10.0).pb(4.0);
    for group in PALETTES.chunks(5) {
        let mut cells = row().w_full().gap(8.0);
        for (id, name, neutral, primary) in group {
            let id = *id;
            cells = cells.child(
                row()
                    .grow(1.0)
                    .w(0.0)
                    .min_h(40.0)
                    .px(10.0)
                    .py(8.0)
                    .gap(8.0)
                    .center_y()
                    .radius(9.0)
                    .border(
                        1.0,
                        if palette == id {
                            k.c.text_base
                        } else {
                            k.c.border_muted
                        },
                    )
                    .hover_fill(k.c.hover)
                    .role("button")
                    .label((*name).to_owned())
                    .focusable(true)
                    .press_on_return()
                    .child(
                        el().size(30.0, 20.0)
                            .radius(5.0)
                            .center()
                            .fill(ui::rgb(neutral))
                            .border(1.0, ui::rgb("#808080").alpha(0.3))
                            .child(el().size(9.0, 9.0).radius(5.0).fill(ui::rgb(primary))),
                    )
                    .child(
                        text((*name).to_owned())
                            .font(face(12.5, 600.0).lh(16.0))
                            .color(k.c.text_base)
                            .wrap()
                            .grow(1.0)
                            .w(0.0),
                    )
                    .key(format!("set-palette-{id}"))
                    .on_press(move |s: &mut App| save(s, PALETTE, id)),
            );
        }
        for _ in group.len()..5 {
            cells = cells.child(el().grow(1.0).w(0.0));
        }
        grid = grid.child(cells);
    }
    col()
        .w_full()
        .child(head(
            t("Appearance"),
            t("Language and theme of the main window."),
            k,
        ))
        .child(line(
            t("Your name"),
            t("Shown in the greeting on Home."),
            Some(
                field(&s.set.name, "", 200.0, k)
                    .on_edit(|s: &mut App| &mut s.set.name)
                    .on_submit(save_name)
                    .build(k)
                    .key("set-name"),
            ),
            k,
        ))
        .child(line(
            t("Language"),
            t("Menu names stay in English. The app reloads to apply."),
            Some(choice(
                s,
                "native.language",
                "en",
                &[("en", "English"), ("id", "Indonesia")],
                k,
            )),
            k,
        ))
        .child(line(
            t("Theme"),
            t("Applies to this window only. The Notch always stays dark."),
            Some(choice(
                s,
                THEME,
                "dark",
                &[("dark", t("Dark")), ("light", t("Light"))],
                k,
            )),
            k,
        ))
        .child(line(
            t("Color theme"),
            t("Each theme has a dark and a light version."),
            None,
            k,
        ))
        .child(grid)
}

fn notch(s: &App, k: &Kit) -> El {
    let first = saved(s, "notch.default_tab", "0").parse().unwrap_or(0usize);
    let mut tabs = col().w_full().gap(6.0);
    for (index, (name, glyph)) in NOTCH_TABS.iter().enumerate() {
        let picked = index == first;
        let mut item = row()
            .w_full()
            .h(34.0)
            .px(10.0)
            .gap(8.0)
            .center_y()
            .radius(8.0)
            .border(
                1.0,
                if picked {
                    k.c.text_base.alpha(0.34)
                } else {
                    k.c.border_muted
                },
            )
            .hover_fill(k.c.hover)
            .role("button")
            .label((*name).to_owned())
            .focusable(true)
            .press_on_return()
            .child(icon(glyph, 15.0).color(k.c.text_muted))
            .child(
                text((*name).to_owned())
                    .font(face(12.5, 600.0))
                    .color(k.c.text_base),
            )
            .child(spacer());
        if picked {
            item = item.child(tint(t("opens first").to_owned(), ui::rgb(OK)));
        }
        tabs = tabs.child(
            item.key(format!("set-notch-tab-{index}"))
                .on_press(move |s: &mut App| save(s, "notch.default_tab", &index.to_string())),
        );
    }
    col()
        .w_full()
        .child(head(
            "Notch",
            t("What the pill at the top of the screen shows."),
            k,
        ))
        .child(line(
            t("Overdue tasks in the pill"),
            t("Highest priority when collapsed"),
            Some(switch(
                s,
                "notch.pill_overdue",
                true,
                t("Show overdue task count in the pill"),
                k,
            )),
            k,
        ))
        .child(line(
            t("Focus timer in the pill"),
            t("Time left in the running session"),
            Some(switch(
                s,
                "notch.pill_focus",
                true,
                t("Show focus timer in the pill"),
                k,
            )),
            k,
        ))
        .child(line(
            t("Today's agenda in the pill"),
            t("Number of tasks due today"),
            Some(switch(
                s,
                "notch.pill_agenda",
                true,
                t("Show today's task count in the pill"),
                k,
            )),
            k,
        ))
        .child(line(
            t("Lyrics while music plays"),
            t("LRCLIB, only title and artist are sent"),
            Some(switch(
                s,
                "notch.pill_lyrics",
                true,
                t("Show running lyrics in the pill"),
                k,
            )),
            k,
        ))
        .child(line(
            t("Weather city"),
            t("Shown on the Today tab. Leave empty to turn weather off."),
            Some(
                field(&s.set.city, t("e.g. Jakarta"), 200.0, k)
                    .on_edit(|s: &mut App| &mut s.set.city)
                    .on_submit(save_city)
                    .build(k)
                    .key("set-city"),
            ),
            k,
        ))
        .child(line(
            t("Notch style"),
            t("Attached to the top edge, floating, or glass."),
            Some(choice(
                s,
                "notch.style",
                "bar",
                &[
                    ("bar", t("Attached")),
                    ("island", t("Island")),
                    ("glass", t("Glass")),
                ],
                k,
            )),
            k,
        ))
        .child(line(
            t("Notch size"),
            t("Scales the pill and the panel."),
            Some(choice(
                s,
                "notch.size",
                "1",
                &[("0.85", "S"), ("1", "M"), ("1.2", "L"), ("1.4", "XL")],
                k,
            )),
            k,
        ))
        .child(line(
            t("When the cursor comes near"),
            t("How the Notch behaves over other apps."),
            Some(choice(
                s,
                "notch.behavior",
                "dodge",
                &[
                    ("dodge", t("Step aside")),
                    ("hide", t("Hide when idle")),
                    ("always", t("Open on hover")),
                ],
                k,
            )),
            k,
        ))
        .child(el().pt(18.0).pb(8.0).child(ui::eyebrow(
            t("Panel tabs: pick the one that opens first"),
            k,
        )))
        .child(tabs)
}

fn shortcuts(k: &Kit) -> El {
    let mut page = col().w_full().child(head(
        t("Shortcuts"),
        t("Keyboard shortcuts active in the main window."),
        k,
    ));
    for (name, keys) in SHORTCUTS {
        let caps = keys.iter().fold(row().gap(4.0), |line, key| {
            line.child(
                el().px(5.0)
                    .py(3.0)
                    .radius(5.0)
                    .fill(k.c.text_base.alpha(0.04))
                    .border(1.0, k.c.text_base.alpha(0.16))
                    .child(
                        text((*key).to_owned())
                            .font(face(10.0, 600.0).lh(10.0))
                            .color(k.c.text_muted),
                    ),
            )
        });
        page = page.child(line(t(name), "", Some(caps), k));
    }
    page
}

fn root(s: &App) -> String {
    s.store
        .root
        .as_ref()
        .map(|root| vestra_core::display_path(root))
        .unwrap_or_else(|| "—".to_owned())
}

fn open_folder(s: &mut App, inside: &str) {
    if let Some(root) = s.store.root.clone() {
        let target = if inside.is_empty() {
            root
        } else {
            root.join(inside)
        };
        if let Err(error) = vestra_core::open_in_os(&target) {
            s.store.error = Some(error);
        }
    }
}

fn schema(s: &App) -> String {
    s.store
        .setting("schema_version")
        .map_or_else(|| "—".to_owned(), |version| format!("v{version}"))
}

fn workspace(s: &App, k: &Kit) -> El {
    let database = s.store.root.as_ref().map_or_else(
        || "—".to_owned(),
        |root| vestra_core::display_path(&vestra_core::database_path(root)),
    );
    let folders = ["Notes", "Projects", "Files", "Exports"]
        .iter()
        .fold(row().gap(6.0).pt(14.0), |line, name| {
            line.child(chip(name, false, k))
        });
    col()
        .w_full()
        .child(head(
            "Workspace",
            t("All data is stored locally in this folder."),
            k,
        ))
        .child(line("Root", "", Some(muted(root(s), k)), k))
        .child(line("Database", "", Some(muted(database, k)), k))
        .child(line(
            t("SQLite schema"),
            "",
            Some(chip(&schema(s), false, k)),
            k,
        ))
        .child(
            row()
                .gap(8.0)
                .pt(14.0)
                .child(
                    btn(None, t("Open folder"), Look::Outline, false, k)
                        .key("set-open-root")
                        .on_press(|s: &mut App| open_folder(s, "")),
                )
                .child(
                    btn(None, t("Open Exports"), Look::Outline, false, k)
                        .key("set-open-exports")
                        .on_press(|s: &mut App| open_folder(s, "Exports")),
                ),
        )
        .child(folders)
}

/// Writes a consistent copy of the database into `Exports/`.
fn back_up(s: &mut App) {
    let Some(root) = s.store.root.clone() else {
        return;
    };
    let name = format!("vestra-backup-{}.db", Local::now().format("%Y%m%d-%H%M%S"));
    let target = root.join("Exports").join(&name);
    let path = target.display().to_string();
    let done = s.store.write(move |connection| {
        connection
            .execute("VACUUM INTO ?1", [&path])
            .map_err(|error| error.to_string())
    });
    if done.is_some() {
        save(
            s,
            "native.last_backup",
            &Local::now().timestamp().to_string(),
        );
        s.set.said = Some(format!("{} {name}", t("Backup saved in Exports:")));
    }
}

fn stat(label: &str, value: String, note: String, k: &Kit) -> El {
    ui::card(k)
        .grow(1.0)
        .w(0.0)
        .px(16.0)
        .py(14.0)
        .gap(6.0)
        .child(ui::eyebrow(label, k))
        .child(
            text(value)
                .font(ui::display(18.0, 800.0))
                .color(k.c.text_base),
        )
        .child(text(note).font(face(11.5, 400.0)).color(k.c.text_faint))
}

fn backup(s: &App, k: &Kit) -> El {
    let last = s
        .store
        .setting("native.last_backup")
        .and_then(|at| at.parse::<i64>().ok());
    let mut page = col()
        .w_full()
        .gap(12.0)
        .child(
            row()
                .w_full()
                .gap(12.0)
                .child(
                    col()
                        .grow(1.0)
                        .w(0.0)
                        .gap(4.0)
                        .child(
                            text(t("Data safety center"))
                                .font(ui::display(22.0, 800.0).lh(26.0))
                                .color(k.c.text_base),
                        )
                        .child(
                            text(t("Back up, export, and restore this workspace."))
                                .font(face(12.5, 400.0))
                                .color(k.c.text_muted),
                        ),
                )
                .child(
                    btn(None, t("Back up & export"), Look::Primary, true, k)
                        .key("set-backup-now")
                        .on_press(back_up),
                ),
        )
        .child(
            row()
                .w_full()
                .gap(10.0)
                .child(stat(
                    t("Last backup"),
                    last.map_or_else(|| t("not yet").to_owned(), super::parts::ago),
                    if s.store.error.is_none() {
                        t("Healthy").to_owned()
                    } else {
                        t("Check needed").to_owned()
                    },
                    k,
                ))
                .child(stat(
                    t("Restore points kept"),
                    format!("30 {}", t("days")),
                    t("Copies are written to Exports").to_owned(),
                    k,
                ))
                .child(
                    ui::card(k)
                        .grow(1.0)
                        .w(0.0)
                        .px(16.0)
                        .py(14.0)
                        .gap(8.0)
                        .child(ui::eyebrow(t("Portable export coverage"), k))
                        .child(["Notes", "Tasks", "Files"].iter().fold(
                            row().gap(4.0),
                            |line, name| {
                                line.child(
                                    el().h(19.0)
                                        .px(7.0)
                                        .center()
                                        .radius(5.0)
                                        .fill(ui::rgb(OK).alpha(0.14))
                                        .child(
                                            text((*name).to_owned())
                                                .font(face(10.5, 650.0))
                                                .color(ui::rgb(OK)),
                                        ),
                                )
                            },
                        )),
                ),
        );
    if let Some(said) = &s.set.said {
        page = page.child(
            text(said.clone())
                .font(face(12.0, 500.0))
                .color(ui::rgb(OK))
                .wrap(),
        );
    }
    let mut advanced = ui::card(k).w_full().px(16.0).py(14.0).gap(10.0).child(
        row()
            .w_full()
            .gap(8.0)
            .center_y()
            .role("button")
            .label(t("Advanced restore, import, and recovery").to_owned())
            .focusable(true)
            .press_on_return()
            .child(
                icon(
                    if s.set.advanced {
                        &ui::CHEVRON_DOWN
                    } else {
                        &ui::CHEVRON_RIGHT
                    },
                    13.0,
                )
                .color(k.c.text_muted),
            )
            .child(
                text(t("Advanced restore, import, and recovery"))
                    .font(face(12.5, 700.0))
                    .color(k.c.text_base),
            )
            .key("set-backup-advanced")
            .on_press(|s: &mut App| s.set.advanced = !s.set.advanced),
    );
    if s.set.advanced {
        advanced = advanced
            .child(line(
                t("SQLite backup"),
                t("A full copy of the workspace database in Exports."),
                Some(
                    btn(None, t("Export"), Look::Outline, true, k)
                        .key("set-backup-sqlite")
                        .on_press(back_up),
                ),
                k,
            ))
            .child(line(
                t("Open backup folder"),
                t("Copies and exports are kept in the workspace."),
                Some(
                    btn(None, t("Open Exports"), Look::Outline, true, k)
                        .key("set-backup-open")
                        .on_press(|s: &mut App| open_folder(s, "Exports")),
                ),
                k,
            ));
    }
    page.child(advanced)
}

fn provider(s: &App, k: &Kit) -> El {
    let picker = super::assistant::PROVIDERS.iter().fold(
        row().gap(5.0).center_y(),
        |line, (id, name, _)| {
            let id = *id;
            line.child(
                chip(name, s.chat.provider == id, k)
                    .key(format!("set-provider-{id}"))
                    .on_press(move |s: &mut App| s.chat.provider = id.to_owned()),
            )
        },
    );
    let model = super::assistant::PROVIDERS
        .iter()
        .find(|(id, _, _)| *id == s.chat.provider)
        .map_or("", |(_, _, model)| *model);
    let mut page = col()
        .w_full()
        .child(head(
            t("AI provider"),
            t("The Assistant answers through the provider you pick here."),
            k,
        ))
        .child(line("Provider", "", Some(picker), k))
        .child(line("Model", "", Some(chip(model, false, k)), k))
        .child(line(
            "API key",
            t("Saved in this computer's credential store."),
            Some(
                field(&s.chat.key, t("Saved securely"), 260.0, k)
                    .secure()
                    .on_edit(|s: &mut App| &mut s.chat.key)
                    .on_submit(super::assistant::save_key)
                    .build(k)
                    .key("set-provider-key"),
            ),
            k,
        ))
        .child(
            row().pt(14.0).child(
                btn(None, t("Save provider"), Look::Primary, false, k)
                    .key("set-provider-save")
                    .on_press_tx(super::assistant::save_key),
            ),
        );
    if let Some(error) = &s.chat.error {
        page = page.child(
            el().pt(10.0).child(
                text(error.clone())
                    .font(face(12.0, 500.0))
                    .color(k.c.danger.fg)
                    .wrap(),
            ),
        );
    }
    page
}

fn updates(s: &App, k: &Kit) -> El {
    col()
        .w_full()
        .child(head(
            t("Updates"),
            t("Vestra downloads new versions from GitHub Releases."),
            k,
        ))
        .child(line(
            t("Installed version"),
            "",
            Some(chip(&format!("v{}", env!("CARGO_PKG_VERSION")), false, k)),
            k,
        ))
        .child(line(
            t("Latest version"),
            t("Opens the download page in your browser"),
            Some(
                btn(None, t("Open download page"), Look::Outline, false, k)
                    .key("set-update-open")
                    .on_press(|s: &mut App| {
                        if let Err(error) = vestra_core::open_in_os(std::path::Path::new(
                            "https://github.com/yosefdav1303/vestra-pm/releases/latest",
                        )) {
                            s.store.error = Some(error);
                        }
                    }),
            ),
            k,
        ))
        .child(line(
            t("Check automatically"),
            t("Looks for a new version when Vestra starts"),
            Some(switch(
                s,
                "updates.auto",
                true,
                t("Check for updates automatically"),
                k,
            )),
            k,
        ))
}

fn about(k: &Kit) -> El {
    col()
        .w_full()
        .child(head(
            t("About"),
            t("Vestra PM, a local workspace for notes and work."),
            k,
        ))
        .child(line(
            t("Interface"),
            "",
            Some(muted("Rune · Rust".to_owned(), k)),
            k,
        ))
        .child(line(
            t("Creator"),
            "",
            Some(muted("Yosef David".to_owned(), k)),
            k,
        ))
        .child(line(
            "Backend",
            "",
            Some(muted("Rust · SQLite".to_owned(), k)),
            k,
        ))
        .child(line(
            t("Storage"),
            "",
            Some(muted(t("Local on this device").to_owned(), k)),
            k,
        ))
}

/// The Notch pill over its stage, as the settings preview draws it.
fn preview(s: &App, k: &Kit) -> El {
    let overdue = on(s, "notch.pill_overdue", true);
    let agenda = on(s, "notch.pill_agenda", true);
    let ink = ui::rgb("#fafafa");
    let mut pill = row()
        .w(250.0)
        .h(36.0)
        .px(12.0)
        .gap(8.0)
        .center_y()
        .fill(Color::BLACK)
        .corners([0.0, 0.0, 16.0, 16.0])
        .child(
            el().size(7.0, 7.0)
                .radius(4.0)
                .fill(ui::rgb(if overdue { "#f87171" } else { OK })),
        )
        .child(
            text(if overdue {
                t("1 overdue").to_owned()
            } else if agenda {
                t("3 today").to_owned()
            } else {
                Local::now().format("%H:%M").to_string()
            })
            .font(face(11.5, 650.0))
            .color(ink),
        );
    if overdue && agenda {
        pill = pill.child(
            text(t("· 3 today"))
                .font(face(10.5, 500.0))
                .color(ui::rgb("#a1a1a1")),
        );
    }
    if on(s, "notch.pill_focus", true) {
        pill = pill
            .child(spacer())
            .child(icon(&ui::TIMER, 12.0).color(ui::rgb("#fbbf24")))
            .child(text("18:12").font(face(11.5, 650.0)).color(ink));
    }
    col()
        .w_full()
        .gap(10.0)
        .child(ui::eyebrow(t("Preview"), k))
        .child(
            col()
                .w_full()
                .h(300.0)
                .radius(12.0)
                .clip_rounded(12.0)
                .items_center()
                .border(1.0, k.c.border_muted)
                .linear_gradient(
                    std::f32::consts::PI,
                    [
                        (0.0, ui::rgb("#171a24")),
                        (0.6, ui::rgb("#0b0b0e")),
                        (1.0, ui::rgb("#0b0b0e")),
                    ],
                )
                .child(pill),
        )
        .child(
            ui::card(k)
                .w_full()
                .px(16.0)
                .py(14.0)
                .gap(4.0)
                .child(
                    row()
                        .w_full()
                        .child(
                            text("Workspace")
                                .font(face(12.5, 700.0))
                                .color(k.c.text_base),
                        )
                        .child(spacer())
                        .child(
                            text(format!(
                                "{}{}",
                                t("SQLite schema v"),
                                schema(s).trim_start_matches('v')
                            ))
                            .font(face(12.5, 400.0))
                            .color(ui::rgb(OK)),
                        ),
                )
                .child(
                    text(root(s))
                        .font(face(11.5, 400.0))
                        .color(k.c.text_faint)
                        .wrap(),
                ),
        )
}

/// Fills the name and city fields from the saved settings the first time the page shows.
pub fn load_settings(s: &mut App) {
    if !s.set.loaded {
        s.set.name = TextEdit::new(&saved(s, NAME, ""));
        s.set.city = TextEdit::new(&saved(s, CITY, ""));
        s.set.loaded = true;
    }
}

pub fn settings(s: &App, k: &Kit) -> El {
    let mut nav = col()
        .w(210.0)
        .h_full()
        .px(10.0)
        .py(14.0)
        .border_sides([0.0, 1.0, 0.0, 0.0], k.c.border_muted);
    let mut index = 0;
    for (place, (group, items)) in NAV.iter().enumerate() {
        nav = nav.child(
            el().px(8.0)
                .pt(if place == 0 { 0.0 } else { 14.0 })
                .pb(6.0)
                .child(ui::eyebrow(t(group), k)),
        );
        for (name, glyph) in *items {
            let here = index;
            let picked = s.set.section == here;
            let ink = if picked {
                k.c.text_base
            } else {
                k.c.text_muted
            };
            let mut item = row()
                .w_full()
                .h(27.0)
                .px(8.0)
                .gap(8.0)
                .center_y()
                .radius(7.0)
                .hover_fill(k.c.hover)
                .role("button")
                .label(t(name).to_owned())
                .focusable(true)
                .press_on_return()
                .child(icon(glyph, 15.0).color(ink))
                .child(text(t(name)).font(face(13.0, 500.0)).color(ink));
            if picked {
                item = item.fill(k.c.layer_02);
            }
            nav = nav.child(
                item.key(format!("set-nav-{here}"))
                    .on_press(move |s: &mut App| {
                        s.set.section = here;
                        s.set.said = None;
                    }),
            );
            index += 1;
        }
    }
    let section = match s.set.section {
        0 => appearance(s, k),
        1 => notch(s, k),
        2 => shortcuts(k),
        3 => workspace(s, k),
        4 => backup(s, k),
        5 => provider(s, k),
        6 => updates(s, k),
        _ => about(k),
    };
    let main = col()
        .grow(1.0)
        .w(0.0)
        .h_full()
        .min_h(0.0)
        .px(32.0)
        .py(24.0)
        .gap(28.0)
        .scroll(rune::ScrollSpec::default())
        .child(section)
        .child(preview(s, k));
    row().w_full().h_full().child(nav).child(main)
}
