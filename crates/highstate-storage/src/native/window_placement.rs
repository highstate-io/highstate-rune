use std::path::Path;

use rusqlite::{Connection, OptionalExtension, Transaction};

use crate::WindowFrame;

use super::seed::{image, snapshot};

/// One read-only SQLite snapshot of the saved window list and frames. No windows
/// is a valid result; `None` means the profile could not be read and can be retried.
pub fn saved_window_placement(db: &Path) -> Option<Vec<Option<WindowFrame>>> {
    if !db.try_exists().ok()? {
        return Some(Vec::new());
    }
    // Even SQLITE_OPEN_READ_ONLY can create WAL sidecars. Only open the
    // source in place if SQLite can safely treat it as immutable.
    if let Some(snapshot) = snapshot::open_quiet_db(db, u64::MAX)
        && let Ok(windows) = read_snapshot(snapshot.conn())
        && snapshot.held()
    {
        return Some(windows);
    }
    let mut sidecar = db.as_os_str().to_owned();
    sidecar.push("-wal");
    let wal = Path::new(&sidecar);
    if !wal.try_exists().ok()? {
        return None;
    }
    if let Ok(conn) = image::open_files(db, wal)
        && let Ok(windows) = read_snapshot(&conn)
    {
        return Some(windows);
    }
    snapshot::with_placement_copy(db, wal, read_snapshot)
}

fn read_snapshot(conn: &Connection) -> rusqlite::Result<Vec<Option<WindowFrame>>> {
    let tx = conn.unchecked_transaction()?;
    let raw: Option<String> = tx.query_row(
        "SELECT value FROM state WHERE name = 'opencode.settings' AND key = 'windowIds'",
        [], |row| row.get(0),
    ).optional()?;
    let Some(mut ids) = raw.and_then(|value| serde_json::from_str::<Vec<String>>(&value).ok()) else {
        return Ok(Vec::new());
    };
    ids.retain(|id| !id.is_empty());
    if ids.is_empty() && let Some(id) = saved_orphan(&tx)? {
        ids.push(id);
    }
    let mut frame = tx.prepare(
        "SELECT x, y, width, height, maximized, full_screen, display_x, display_y, display_w, display_h FROM window_state WHERE id = ?1",
    )?;
    ids.iter().map(|id| {
        frame.query_row([id], |r| {
            let display = match (r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?) {
                (Some(x), Some(y), Some(w), Some(h)) => Some([x, y, w, h]),
                _ => None,
            };
            Ok(WindowFrame { x: r.get(0)?, y: r.get(1)?, width: r.get(2)?, height: r.get(3)?, maximized: r.get(4)?, full_screen: r.get(5)?, display })
        }).optional()
    }).collect()
}

/// An explicitly empty list can be left by older builds. Like the session launcher,
/// take the first orphan with tabs, preferring app-generated IDs over imported ones.
fn saved_orphan(tx: &Transaction<'_>) -> rusqlite::Result<Option<String>> {
    let mut tabs = tx.prepare(
        "SELECT name, value FROM state WHERE key = 'tabs' AND name GLOB 'opencode.window.*.dat' ORDER BY name",
    )?;
    let rows = tabs.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    let mut windows = Vec::new();
    for row in rows {
        let (name, value) = row?;
        let Some(id) = name.strip_prefix("opencode.window.").and_then(|name| name.strip_suffix(".dat")) else { continue };
        if serde_json::from_str::<Vec<serde_json::Value>>(&value).is_ok_and(|tabs| !tabs.is_empty()) {
            windows.push(id.to_owned());
        }
    }
    let mut existing = tx.prepare_cached("SELECT 1 FROM window_state WHERE id = ?1")?;
    windows.sort_by_key(|id| !crate::is_generated_window_id(id));
    for id in windows {
        if existing.exists([&id])? {
            return Ok(Some(id));
        }
    }
    // A Home-only window can have saved placement but no tab rows.
    tx.query_row("SELECT id FROM window_state ORDER BY updated_at DESC, id LIMIT 1", [], |r| r.get(0)).optional()
}
