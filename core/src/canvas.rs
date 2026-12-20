//! Canvases and the items placed on them.

use rusqlite::{Connection, params};
use serde::Serialize;

use crate::now_unix;

#[derive(Debug, Serialize)]
pub struct CanvasItem {
    pub id: i64,
    pub kind: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub text: String,
    pub color: String,
    pub from_id: Option<i64>,
    pub to_id: Option<i64>,
    pub updated_at: i64,
}

#[derive(Debug, Serialize)]
pub struct Canvas {
    pub id: i64,
    pub name: String,
    pub items: i64,
}

/// Position, size and content of an item, as written by create and update.
pub struct CanvasPlacement {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub text: String,
    pub color: String,
}

const CANVAS_COLS: &str = "id, kind, x, y, w, h, text, color, from_id, to_id, updated_at";

fn map_canvas_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<CanvasItem> {
    Ok(CanvasItem {
        id: row.get(0)?,
        kind: row.get(1)?,
        x: row.get(2)?,
        y: row.get(3)?,
        w: row.get(4)?,
        h: row.get(5)?,
        text: row.get(6)?,
        color: row.get(7)?,
        from_id: row.get(8)?,
        to_id: row.get(9)?,
        updated_at: row.get(10)?,
    })
}

fn valid_canvas_kind(kind: &str) -> bool {
    matches!(
        kind,
        "sticky" | "frame" | "task" | "connector" | "stroke" | "shape" | "text" | "component"
    )
}

fn canvas_item(connection: &Connection, item_id: i64) -> Result<CanvasItem, String> {
    connection
        .query_row(
            &format!("SELECT {CANVAS_COLS} FROM canvas_items WHERE id = ?1"),
            params![item_id],
            map_canvas_row,
        )
        .map_err(|error| error.to_string())
}

pub fn list_canvas_items(
    connection: &Connection,
    canvas_id: i64,
) -> Result<Vec<CanvasItem>, String> {
    let mut statement = connection
        .prepare(&format!(
            "SELECT {CANVAS_COLS} FROM canvas_items WHERE canvas_id = ?1 ORDER BY id ASC"
        ))
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(params![canvas_id], map_canvas_row)
        .map_err(|error| error.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())
}

pub fn create_canvas_item(
    connection: &Connection,
    canvas_id: i64,
    kind: String,
    placement: CanvasPlacement,
    from_id: Option<i64>,
    to_id: Option<i64>,
) -> Result<CanvasItem, String> {
    if !valid_canvas_kind(&kind) {
        return Err("Unknown canvas item kind".to_string());
    }
    if kind == "connector" && (from_id.is_none() || to_id.is_none() || from_id == to_id) {
        return Err("A connector needs two different endpoints".to_string());
    }
    let CanvasPlacement {
        x,
        y,
        w,
        h,
        text,
        color,
    } = placement;
    connection
        .execute(
            "INSERT INTO canvas_items(kind, x, y, w, h, text, color, from_id, to_id, updated_at, canvas_id) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![kind, x, y, w, h, text, color, from_id, to_id, now_unix(), canvas_id],
        )
        .map_err(|error| error.to_string())?;
    canvas_item(connection, connection.last_insert_rowid())
}

pub fn update_canvas_item(
    connection: &Connection,
    item_id: i64,
    placement: CanvasPlacement,
) -> Result<CanvasItem, String> {
    let CanvasPlacement {
        x,
        y,
        w,
        h,
        text,
        color,
    } = placement;
    let changed = connection
        .execute(
            "UPDATE canvas_items SET x = ?1, y = ?2, w = ?3, h = ?4, text = ?5, color = ?6, updated_at = ?7 WHERE id = ?8",
            params![x, y, w, h, text, color, now_unix(), item_id],
        )
        .map_err(|error| error.to_string())?;
    if changed == 0 {
        return Err("Canvas item not found".to_string());
    }
    canvas_item(connection, item_id)
}

/// Moves items to new positions and touches nothing else about them, so a text or
/// size change made elsewhere since they were read is kept. All or none move.
pub fn move_canvas_items(connection: &Connection, moves: &[(i64, f64, f64)]) -> Result<(), String> {
    let transaction = connection
        .unchecked_transaction()
        .map_err(|error| error.to_string())?;
    for (id, x, y) in moves {
        transaction
            .execute(
                "UPDATE canvas_items SET x = ?1, y = ?2, updated_at = ?3 WHERE id = ?4",
                params![x, y, now_unix(), id],
            )
            .map_err(|error| error.to_string())?;
    }
    transaction.commit().map_err(|error| error.to_string())
}

#[derive(Clone, Debug, PartialEq)]
pub struct CanvasBounds {
    pub id: i64,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl From<&CanvasItem> for CanvasBounds {
    fn from(item: &CanvasItem) -> Self {
        Self {
            id: item.id,
            x: item.x,
            y: item.y,
            w: item.w,
            h: item.h,
        }
    }
}

/// Layout and its undo change geometry together without rewriting item content.
pub fn set_canvas_bounds(
    connection: &mut Connection,
    items: &[CanvasBounds],
) -> Result<(), String> {
    let transaction = connection
        .transaction()
        .map_err(|error| error.to_string())?;
    let now = now_unix();
    for item in items {
        let changed = transaction.execute(
            "UPDATE canvas_items SET x = ?1, y = ?2, w = ?3, h = ?4, updated_at = ?5 WHERE id = ?6",
            params![item.x, item.y, item.w, item.h, now, item.id],
        ).map_err(|error| error.to_string())?;
        if changed == 0 {
            return Err("Canvas item not found".to_owned());
        }
    }
    transaction.commit().map_err(|error| error.to_string())
}

pub fn delete_canvas_item(connection: &Connection, item_id: i64) -> Result<(), String> {
    let changed = connection
        .execute("DELETE FROM canvas_items WHERE id = ?1", params![item_id])
        .map_err(|error| error.to_string())?;
    if changed == 0 {
        return Err("Canvas item not found".to_string());
    }
    Ok(())
}

fn clean_canvas_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Canvas name cannot be empty".to_string());
    }
    Ok(name.chars().take(80).collect())
}

pub fn list_canvases(connection: &Connection) -> Result<Vec<Canvas>, String> {
    let mut statement = connection
        .prepare(
            "SELECT c.id, c.name, (SELECT COUNT(*) FROM canvas_items i WHERE i.canvas_id = c.id AND i.kind != 'connector')
             FROM canvases c ORDER BY c.id ASC",
        )
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], |row| {
            Ok(Canvas {
                id: row.get(0)?,
                name: row.get(1)?,
                items: row.get(2)?,
            })
        })
        .map_err(|error| error.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())
}

pub fn create_canvas(connection: &Connection, name: &str) -> Result<Canvas, String> {
    let name = clean_canvas_name(name)?;
    connection
        .execute(
            "INSERT INTO canvases(name, created_at) VALUES (?1, ?2)",
            params![name, now_unix()],
        )
        .map_err(|error| error.to_string())?;
    Ok(Canvas {
        id: connection.last_insert_rowid(),
        name,
        items: 0,
    })
}

pub fn rename_canvas(connection: &Connection, canvas_id: i64, name: &str) -> Result<(), String> {
    let name = clean_canvas_name(name)?;
    let changed = connection
        .execute(
            "UPDATE canvases SET name = ?1 WHERE id = ?2",
            params![name, canvas_id],
        )
        .map_err(|error| error.to_string())?;
    if changed == 0 {
        return Err("Canvas not found".to_string());
    }
    Ok(())
}

/// Deletes a canvas and its items. The first canvas stays so there is always one.
pub fn delete_canvas(connection: &mut Connection, canvas_id: i64) -> Result<(), String> {
    if canvas_id == 1 {
        return Err("The main canvas cannot be deleted".to_string());
    }
    let transaction = connection
        .transaction()
        .map_err(|error| error.to_string())?;
    transaction
        .execute(
            "DELETE FROM canvas_items WHERE canvas_id = ?1",
            params![canvas_id],
        )
        .map_err(|error| error.to_string())?;
    let changed = transaction
        .execute("DELETE FROM canvases WHERE id = ?1", params![canvas_id])
        .map_err(|error| error.to_string())?;
    if changed == 0 {
        return Err("Canvas not found".to_string());
    }
    transaction.commit().map_err(|error| error.to_string())
}
