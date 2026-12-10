//! Read selected rows from a legacy profile without changing its database or its sidecars.

use std::path::{Path, PathBuf};

use rusqlite::Connection;

use super::seed::{image, snapshot};

/// Bound the transient in-memory image; quiescent profiles are queried in place
/// and need no copy, regardless of size. The WAL has its own limit in the reader.
const MAX_LEGACY_IMAGE_BYTES: u64 = 256 * 1024 * 1024;

fn beside(db: &Path, suffix: &str) -> PathBuf {
    let mut name = db.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

fn encode_path(db: &Path) -> String {
    #[cfg(unix)]
    return snapshot::encode_uri_bytes(db.as_os_str().as_encoded_bytes());
    #[cfg(windows)]
    {
        let path = snapshot::encode_uri_path(db);
        // SQLite rejects file://host. file:////host leaves the UNC prefix
        // in the path with an empty URI authority.
        if path.starts_with("//") { format!("//{path}") } else { path }
    }
    #[cfg(not(any(unix, windows)))]
    snapshot::encode_uri_path(db)
}

pub(super) fn read<T>(db: &Path, read: impl Fn(&Connection) -> rusqlite::Result<T>) -> Option<T> {
    let wal = beside(db, "-wal");
    let journal = beside(db, "-journal");
    // Even SQLITE_OPEN_READ_ONLY can create WAL sidecars. Only open the
    // source in place if SQLite can safely treat it as immutable.
    if let Some(snapshot) = snapshot::open_quiet_db(db, &wal, &journal, snapshot::QuietWal::MayBeEmpty, u64::MAX, encode_path)
        && let Ok(value) = read(snapshot.conn())
        && snapshot.held()
    {
        return Some(value);
    }
    // On Windows a path not representable in SQLite's URI form can still
    // be read by the bounded image reader, even without a WAL.
    #[cfg(not(windows))]
    if !wal.try_exists().ok()? {
        return None;
    }
    let conn = image::open_files(db, &wal, &journal, MAX_LEGACY_IMAGE_BYTES).ok()?;
    read(&conn).ok()
}
