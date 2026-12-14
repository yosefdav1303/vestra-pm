use vestra_core::{CanvasBounds as Node, CanvasItem};

use super::canvas_layout::{Caption, arrange, sized_node};
use super::canvas_tools::{Saved, Step, remap, save_export, stroke_box, svg};

#[test]
fn downloads_use_the_selected_name_and_leave_existing_files_alone() {
    let dir = tempfile::tempdir().unwrap();
    let name = dir.path().join("Rencana 1.2");
    let drawing = svg(&[], |_| None);
    let output = save_export(name.clone(), "svg", drawing.clone()).unwrap();
    assert_eq!(output, dir.path().join("Rencana 1.2.svg"));
    let error = save_export(name, "svg", "different".into()).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!(std::fs::read_to_string(output).unwrap(), drawing);
    let png = dir.path().join("Preview.PNG");
    assert_eq!(save_export(png.clone(), "png", drawing).unwrap(), png);
    assert!(image::open(png).is_ok());
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
}

fn saved(id: i64, from: Option<i64>, to: Option<i64>) -> Saved {
    Saved {
        id,
        kind: if from.is_some() {
            "connector"
        } else {
            "sticky"
        }
        .into(),
        x: 0.0,
        y: 0.0,
        w: 10.0,
        h: 10.0,
        text: String::new(),
        color: String::new(),
        from_id: from,
        to_id: to,
    }
}

#[test]
fn remap_follows_a_restored_item_through_every_step() {
    let mut steps = vec![
        Step::Create(4),
        Step::Set(vec![saved(4, None, None), saved(5, None, None)]),
        Step::Delete(vec![saved(9, Some(4), Some(5))]),
    ];
    remap(&mut steps, 4, 12);
    assert_eq!(steps[0], Step::Create(12));
    assert_eq!(
        steps[1],
        Step::Set(vec![saved(12, None, None), saved(5, None, None)])
    );
    assert_eq!(steps[2], Step::Delete(vec![saved(9, Some(12), Some(5))]));
}

#[test]
fn stroke_box_pads_and_makes_points_relative() {
    let (x, y, w, h, text) = stroke_box(&[(10.0, 20.0), (30.0, 50.0)]).unwrap();
    assert_eq!((x, y, w, h), (6.0, 16.0, 28.0, 38.0));
    assert_eq!(text, "[[4.0,4.0],[24.0,34.0]]");
    assert!(stroke_box(&[(1.0, 1.0)]).is_none());
}

#[test]
fn layout_puts_connected_nodes_in_later_columns() {
    let node = |id, x, y| Node {
        id,
        x,
        y,
        w: 100.0,
        h: 50.0,
    };
    let nodes = [
        node(1, 300.0, 200.0),
        node(2, 10.0, 10.0),
        node(3, 50.0, 400.0),
    ];
    let layout = |edges: &[(i64, i64)]| {
        let mut placed = nodes.clone();
        arrange(&mut placed, edges, (80.0, 64.0), (900.0, 400.0));
        placed
    };
    let cycle = layout(&[(1, 2), (2, 1)]);
    assert_ne!(cycle[0].x, cycle[1].x);
    let placed = layout(&[(2, 1)]);
    assert_eq!((placed[1].x, placed[1].y), (10.0, 10.0));
    assert_eq!((placed[2].x, placed[2].y), (10.0, 100.0));
    assert_eq!(placed[0].x, 190.0);
}

#[test]
fn long_diamond_captions_fit_without_changing_the_saved_label() {
    let item = CanvasItem {
        id: 1,
        x: 5.0,
        y: 5.0,
        w: 170.0,
        h: 64.0,
        kind: "shape".into(),
        text: "diamond\nSettlement sukses?\nX-Request-ID\n構成の確認".into(),
        color: "amber".into(),
        from_id: None,
        to_id: None,
        updated_at: 0,
    };
    let bounds = sized_node(&item, None);
    let caption = Caption::shape(&item);
    assert!(bounds.h > item.h);
    assert!(caption.width as f64 / bounds.w + caption.height() as f64 / bounds.h < 0.95);
    assert_eq!(
        caption.lines.join("").replace(' ', ""),
        "Settlementsukses?X-Request-ID構成の確認"
    );
}

#[test]
fn svg_draws_strokes_and_escapes_text() {
    let item = |id, kind: &str, text: &str| CanvasItem {
        id,
        kind: kind.into(),
        x: 0.0,
        y: 0.0,
        w: 100.0,
        h: 50.0,
        text: text.into(),
        color: "blue".into(),
        from_id: None,
        to_id: None,
        updated_at: 0,
    };
    let out = svg(
        &[
            item(1, "sticky", "a < b"),
            item(2, "stroke", "[[4.0,4.0],[24.0,34.0]]"),
        ],
        |_| None,
    );
    assert!(out.contains("a &lt; b"));
    assert!(out.contains("<polyline points=\"4,4 24,34\""));
    assert!(out.starts_with("<svg") && out.trim_end().ends_with("</svg>"));
}
