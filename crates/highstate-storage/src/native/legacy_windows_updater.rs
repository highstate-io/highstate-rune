use std::path::Path;

use super::legacy_snapshot;

/// The two legacy receipts that can establish the already-installed archive.
/// The caller must validate them against the running installation.
#[derive(Default)]
pub struct WindowsUpdaterReceipts {
    pub staged: Option<String>,
    pub installed: Option<String>,
}

/// No other legacy profile data is read, and the original stays untouched.
pub fn saved_windows_updater_receipts(db: &Path) -> Option<WindowsUpdaterReceipts> {
    if !db.try_exists().ok()? {
        return None;
    }
    legacy_snapshot::read(db, |conn| {
        let mut query = conn.prepare(
            "SELECT key, value FROM state WHERE name = 'plugin.updater'
             AND key IN ('rune.stagedBundle', 'rune.installedBundle') AND length(value) <= 16384",
        )?;
        let mut rows = query.query([])?;
        let mut receipts = WindowsUpdaterReceipts::default();
        while let Some(row) = rows.next()? {
            match row.get::<_, String>(0)?.as_str() {
                "rune.stagedBundle" => receipts.staged = Some(row.get(1)?),
                "rune.installedBundle" => receipts.installed = Some(row.get(1)?),
                _ => {}
            }
        }
        Ok(receipts)
    })
}
