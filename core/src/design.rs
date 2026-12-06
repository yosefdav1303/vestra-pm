//! UI mockups on Canvas and the design presets they are drawn with.
//!
//! A preset is a small DESIGN.md: the sections follow the format collected in
//! VoltAgent/awesome-design-md (overview, colors, typography, layout, shapes,
//! do's and don'ts). The presets are Vestra's own directions, not copies of a brand.

use serde::{Deserialize, Serialize};

/// One mockup element, as stored in the `text` of a `component` canvas item.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct UiElement {
    pub kind: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub items: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
    #[serde(default)]
    pub color: String,
}

#[derive(Deserialize)]
struct Versioned {
    v: u8,
    #[serde(flatten)]
    element: UiElement,
}

/// Reads the payload the React app writes with `encodeCanvasUi`.
pub fn parse_canvas_ui(text: &str) -> Option<UiElement> {
    let payload: Versioned = serde_json::from_str(text).ok()?;
    (payload.v == 1).then_some(payload.element)
}

/// True for the elements that hold a whole screen.
pub fn is_ui_shell(kind: &str) -> bool {
    matches!(kind, "frame" | "browser" | "phone")
}

/// Colors and shapes a mockup is drawn with. Colors are `#rrggbb`.
#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
pub struct DesignPreset {
    pub id: &'static str,
    pub name: &'static str,
    pub overview: &'static str,
    pub canvas: &'static str,
    pub surface: &'static str,
    pub hairline: &'static str,
    pub ink: &'static str,
    pub body: &'static str,
    pub mute: &'static str,
    pub accent: &'static str,
    pub on_accent: &'static str,
    pub typography: &'static str,
    pub layout: &'static str,
    pub radius: f32,
    pub control_radius: f32,
    pub avoid: &'static str,
}

pub const DESIGN_PRESETS: [DesignPreset; 6] = [
    DesignPreset {
        id: "quiet-dark",
        name: "Quiet dark",
        overview: "A calm, keyboard-first tool on a near-black canvas. Depth comes from hairlines and one-step surface changes, never from shadows or gradients.",
        canvas: "#08090b",
        surface: "#111317",
        hairline: "#23262d",
        ink: "#f4f5f7",
        body: "#b4b8c0",
        mute: "#7d828c",
        accent: "#f5a524",
        on_accent: "#1a1203",
        typography: "Geometric sans. Headings 600 weight with tight tracking, body 14px at 1.5 line height, labels 12px.",
        layout: "8px grid, 24px panel padding, dense rows of 36 to 40px, a fixed sidebar of about 220px.",
        radius: 10.0,
        control_radius: 8.0,
        avoid: "Glows, purple gradients, more than one accent, shadows on cards.",
    },
    DesignPreset {
        id: "paper",
        name: "Paper",
        overview: "A reading-first document surface on warm off-white. Content leads and chrome nearly disappears.",
        canvas: "#faf8f4",
        surface: "#ffffff",
        hairline: "#e7e2d8",
        ink: "#1f1d1a",
        body: "#4a463f",
        mute: "#8a8477",
        accent: "#1f1d1a",
        on_accent: "#ffffff",
        typography: "Serif headings at 600 weight, humanist sans body 16px at 1.6 line height, a narrow measure of about 68 characters.",
        layout: "One centered column, generous vertical rhythm of 32 to 48px between sections, almost no boxes.",
        radius: 6.0,
        control_radius: 6.0,
        avoid: "Card grids, colored backgrounds, icons used as decoration.",
    },
    DesignPreset {
        id: "ink",
        name: "Ink",
        overview: "Stark black on white for a developer product. Precision is the brand: exact alignment, hairlines and monospaced technical labels.",
        canvas: "#ffffff",
        surface: "#fafafa",
        hairline: "#ebebeb",
        ink: "#171717",
        body: "#4d4d4d",
        mute: "#888888",
        accent: "#171717",
        on_accent: "#ffffff",
        typography: "Geometric sans, headings 600 weight with negative tracking, monospaced captions and metrics.",
        layout: "12-column grid with 24px gutters, sections separated by hairlines instead of filled bands.",
        radius: 6.0,
        control_radius: 6.0,
        avoid: "Rounded pill shapes everywhere, drop shadows, tinted cards.",
    },
    DesignPreset {
        id: "soft",
        name: "Soft",
        overview: "A friendly consumer product on white. Large rounded surfaces, roomy touch targets and one warm accent for the primary action.",
        canvas: "#ffffff",
        surface: "#f7f7f5",
        hairline: "#e6e6e1",
        ink: "#20201d",
        body: "#55554f",
        mute: "#8c8c84",
        accent: "#0f9d6b",
        on_accent: "#ffffff",
        typography: "Rounded sans, headings 700 weight, body 16px, buttons 15px at 600 weight.",
        layout: "Cards in a 2 or 3 column grid with 20px gaps, 48px controls, image-led content.",
        radius: 20.0,
        control_radius: 999.0,
        avoid: "Dense tables, thin gray text on gray, more than one filled button per view.",
    },
    DesignPreset {
        id: "dense",
        name: "Dense",
        overview: "An operations console where data is the interface. Compact rows, tabular numbers and status color used only for state.",
        canvas: "#0e1013",
        surface: "#15181d",
        hairline: "#262a31",
        ink: "#e8eaed",
        body: "#aab0b9",
        mute: "#737a85",
        accent: "#34c38f",
        on_accent: "#04130d",
        typography: "Neutral sans 13px with tabular numbers, 11px labels at 600 weight, monospaced ids.",
        layout: "Full-width tables, 32px rows, sticky headers, filters in one toolbar row, metrics in a single strip.",
        radius: 6.0,
        control_radius: 4.0,
        avoid: "Hero sections, large empty margins, decorative charts without axes.",
    },
    DesignPreset {
        id: "editorial",
        name: "Editorial",
        overview: "A bold marketing page with magazine contrast: very large headlines, full-bleed bands and a single strong accent.",
        canvas: "#0b0b0b",
        surface: "#161616",
        hairline: "#2a2a2a",
        ink: "#ffffff",
        body: "#c8c8c8",
        mute: "#8f8f8f",
        accent: "#f5a524",
        on_accent: "#140d00",
        typography: "Condensed display headlines 64 to 96px at 700 weight, body 18px, labels in caps with wide tracking.",
        layout: "Alternating full-width bands, asymmetric two-column splits, one call to action per band.",
        radius: 2.0,
        control_radius: 2.0,
        avoid: "Small centered hero text, three equal feature cards, stock gradients.",
    },
];

/// The preset with this id, or the first one.
pub fn design_preset(id: &str) -> &'static DesignPreset {
    DESIGN_PRESETS.iter().find(|preset| preset.id == id).unwrap_or(&DESIGN_PRESETS[0])
}

impl DesignPreset {
    /// The preset as a DESIGN.md, for the Assistant's design prompt.
    pub fn guidance(&self) -> String {
        format!(
            "# {name}\n\n## Overview\n{overview}\n\n## Colors\n- canvas: {canvas}\n- surface: {surface}\n- hairline: {hairline}\n- ink: {ink}\n- body: {body}\n- mute: {mute}\n- accent: {accent}\n- on-accent: {on_accent}\n\n## Typography\n{typography}\n\n## Layout\n{layout}\n\n## Shapes\nCards {radius}px radius, controls {control}px radius.\n\n## Don'ts\n{avoid}\n",
            name = self.name,
            overview = self.overview,
            canvas = self.canvas,
            surface = self.surface,
            hairline = self.hairline,
            ink = self.ink,
            body = self.body,
            mute = self.mute,
            accent = self.accent,
            on_accent = self.on_accent,
            typography = self.typography,
            layout = self.layout,
            radius = self.radius,
            control = self.control_radius,
            avoid = self.avoid,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_payload_the_react_app_writes() {
        let text = r#"{"v":1,"kind":"button","x":10,"y":20,"w":120,"h":40,"label":"Save","color":"blue","items":["a"]}"#;
        let element = parse_canvas_ui(text).unwrap();
        assert_eq!((element.kind.as_str(), element.label.as_str(), element.w), ("button", "Save", 120.0));
        assert_eq!(element.items.as_deref(), Some(&["a".to_string()][..]));
        assert!(parse_canvas_ui(r#"{"v":2,"kind":"button","x":0,"y":0,"w":1,"h":1,"label":""}"#).is_none());
        assert!(parse_canvas_ui("plain sticky text").is_none());
    }

    #[test]
    fn presets_have_unique_ids_and_hex_colors() {
        for (index, preset) in DESIGN_PRESETS.iter().enumerate() {
            assert!(DESIGN_PRESETS[..index].iter().all(|other| other.id != preset.id));
            for color in [preset.canvas, preset.surface, preset.hairline, preset.ink, preset.body, preset.mute, preset.accent, preset.on_accent] {
                assert!(color.len() == 7 && color.starts_with('#') && color[1..].chars().all(|c| c.is_ascii_hexdigit()));
            }
            assert!(preset.guidance().contains(preset.accent));
        }
        assert_eq!(design_preset("missing").id, "quiet-dark");
    }
}
