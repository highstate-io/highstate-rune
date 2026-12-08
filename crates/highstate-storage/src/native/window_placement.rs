use std::{path::Path, time::Duration};

use rusqlite::{Connection, OpenFlags, OptionalExtension};

use crate::WindowFrame;

/// One read-only SQLite snapshot of the saved window list and frames. No windows
/// is a valid result; `None` means the profile could not be read and can be retried.
pub fn saved_window_placement(db: &Path) -> Option<Vec<Option<WindowFrame>>> {
    if !db.try_exists().ok()? {
        return Some(Vec::new());
    }
    read_snapshot(db).ok()
}

fn read_snapshot(db: &Path) -> rusqlite::Result<Vec<Option<WindowFrame>>> {
    let mut conn = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    conn.busy_timeout(Duration::ZERO)?;
    let tx = conn.transaction()?;
    let raw: Option<String> = tx.query_row(
        "SELECT value FROM state WHERE name = 'opencode.settings' AND key = 'windowIds'",
        [], |row| row.get(0),
    ).optional()?;
    let ids = raw.and_then(|value| serde_json::from_str::<Vec<String>>(&value).ok()).unwrap_or_default();
    let mut frame = tx.prepare(
        "SELECT x, y, width, height, maximized, full_screen, display_x, display_y, display_w, display_h FROM window_state WHERE id = ?1",
    )?;
    ids.iter().filter(|id| !id.is_empty()).map(|id| {
        frame.query_row([id], |r| {
            let display = match (r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?) {
                (Some(x), Some(y), Some(w), Some(h)) => Some([x, y, w, h]),
                _ => None,
            };
            Ok(WindowFrame { x: r.get(0)?, y: r.get(1)?, width: r.get(2)?, height: r.get(3)?, maximized: r.get(4)?, full_screen: r.get(5)?, display })
        }).optional()
    }).collect()
}
