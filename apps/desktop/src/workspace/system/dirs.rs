//! Resolves application directories once from the environment through `rune::dirs`.
//!
//! | Contents | macOS | Windows |
//! | --- | --- | --- |
//! | Settings, windows, tabs, drafts, and prompt history (`opencode.sqlite`) | `~/Library/Application Support/highstate-rune` | `%APPDATA%\highstate-rune` |
//! | Cached fonts and updates | `~/Library/Caches/highstate-rune` | `%LOCALAPPDATA%\highstate-rune\Cache` |
//! | Motion logs and frame diagnostics (`perf/`) | `~/Library/Logs/highstate-rune` | `%LOCALAPPDATA%\highstate-rune\Logs` |
//! | Update downloads and records | `~/Library/Caches/<team bundle id>/Updates` | `%LOCALAPPDATA%\highstate-rune\Cache\Updates` |
//! | Shared browser engine versions and profiles | `~/Library/Application Support/co.anomaly.opencode` | `%LOCALAPPDATA%\co.anomaly.opencode` |
//!
//! Linux uses XDG directories. Highstate keeps its profile separate from OpenCode Desktop's `ai.opencode.desktop*`
//! profiles. Dev uses `highstate-rune`; stable, beta, debug, and pull-request builds use `.stable`, `.beta`,
//! `.debug`, and `.pr-<N>` suffixes respectively. The browser engine directory is shared across apps with a browser
//! pane.
//!
//! `RUNE_DIRS_ROOT=<root>` places all writable directories, including the browser engine's, under `<root>` and uses
//! the unsuffixed `highstate-rune` profile there.

use std::path::PathBuf;
use std::sync::OnceLock;

use rune::dirs::AppDirs;

use crate::App;

const APP_ID: &str = "highstate-rune";
const DEBUG_APP_ID: &str = "highstate-rune.debug";

/// The app's folders, for code that removes them (`install`).
pub(crate) fn app() -> Option<&'static AppDirs> {
    static DIRS: OnceLock<Option<AppDirs>> = OnceLock::new();
    DIRS.get_or_init(|| {
        let dirs = AppDirs::new(APP_ID)?;
        // A `RUNE_DIRS_ROOT` run is apart already, and the harness seeds `highstate-rune` there.
        if dirs.is_rooted() {
            return Some(dirs);
        }
        AppDirs::new(if cfg!(debug_assertions) { DEBUG_APP_ID } else { release_id() })
    })
    .as_ref()
}

/// A release build's folders' name: `highstate-rune`, or a pull request's build's own
/// `highstate-rune.pr-<N>` (its bundle id, `io.highstate.rune.pr.<N>`, is set at build time).
fn release_id() -> &'static str {
    static ID: OnceLock<String> = OnceLock::new();
    ID.get_or_init(pr_id)
}

fn pr_id() -> String {
    match option_env!("OPENCODE_RUNE_BUNDLE_ID").and_then(|id| id.strip_prefix("io.highstate.rune.pr.")) {
        Some(n) if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) => format!("{APP_ID}.pr-{n}"),
        // Stable and beta use separate profiles so they can be installed alongside dev, which keeps the unsuffixed name.
        _ => match option_env!("OPENCODE_RUNE_BUILD_CHANNEL") {
            Some(c @ ("stable" | "beta")) => format!("{APP_ID}.{c}"),
            _ => APP_ID.to_owned(),
        },
    }
}

/// Whether `RUNE_DIRS_ROOT` put every folder this app writes under one scratch root.
pub fn rooted() -> bool {
    app().is_some_and(AppDirs::is_rooted)
}

/// The app's database (`opencode.sqlite`) and the files it imported from, retired beside it.
pub fn data() -> Option<PathBuf> {
    Some(app()?.data().to_owned())
}

/// User configuration: `plugins-override/` (the same folder as `data` on macOS and Windows).
pub fn config() -> Option<PathBuf> {
    Some(app()?.config().to_owned())
}

/// Rebuildable caches; safe to delete.
pub fn cache() -> Option<PathBuf> {
    Some(app()?.cache().to_owned())
}

/// The log folder: the motion log and frame diagnostics (`perf/`), what Export logs packs.
/// macOS keeps the folder it always had.
pub fn logs() -> Option<PathBuf> {
    let app = app()?;
    Some(if cfg!(target_os = "macos") { app.sibling("highstate-rune").logs().to_owned() } else { app.logs().to_owned() })
}

/// The motion log (`motion.jsonl`).
pub fn motion_log() -> Option<PathBuf> {
    Some(logs()?.join("motion.jsonl"))
}

/// Where the updater downloads a release and keeps its records: the team bundle's caches on
/// macOS (the folder it always had; stable's and beta's bundles their own), the app's cache folder
/// elsewhere.
pub fn updates() -> Option<PathBuf> {
    let app = app()?;
    let bundle = match option_env!("OPENCODE_RUNE_BUILD_CHANNEL") {
        Some(c @ ("stable" | "beta")) => format!("io.highstate.rune.{c}"),
        _ => "io.highstate.rune".to_owned(),
    };
    let cache = if cfg!(target_os = "macos") { app.sibling(&bundle).cache().to_owned() } else { app.cache().to_owned() };
    Some(cache.join("Updates"))
}

/// Returns OpenCode Desktop's production, beta, and dev profile paths. After the first frame, a
/// fresh Rune profile can import drafts from their `drafts.sqlite` files without modifying them.
pub fn official() -> Vec<PathBuf> {
    let Some(app) = app() else { return Vec::new() };
    ["ai.opencode.desktop", "ai.opencode.desktop.beta", "ai.opencode.desktop.dev"].iter().map(|n| app.sibling(n).config().to_owned()).collect()
}

/// The browser engine's folders (its installed versions, browser profiles and sockets), shared
/// with every app that shows a browser pane: beside this app's, so `RUNE_DIRS_ROOT` moves them too.
#[cfg(any(target_os = "macos", windows))]
pub fn engine() -> Option<AppDirs> {
    Some(app()?.sibling("co.anomaly.opencode"))
}

/// The folder the Hex dictation app writes its endpoint file to.
#[cfg(not(target_arch = "wasm32"))]
pub fn hex_support() -> Option<PathBuf> {
    Some(app()?.sibling("hex").data().to_owned())
}

/// Where Export saves a session.
pub fn downloads() -> Option<PathBuf> {
    Some(app()?.downloads()?.to_owned())
}

/// The user's home folder as text (`USERPROFILE` on Windows), or empty when there is none.
pub fn home() -> String {
    app().and_then(AppDirs::home).map(|h| h.to_string_lossy().into_owned()).unwrap_or_default()
}

impl App {
    /// Displays the server's home directory as `~`. The sidecar uses the local home (the fixture
    /// home in tests); other servers use their reported home, if known. Otherwise `dir` is
    /// returned unchanged.
    pub(crate) fn tilde(&self, server: &highstate_kit::servers::ServerKey, dir: &str) -> String {
        if server.is_sidecar() {
            return highstate_kit::path::tilde(dir, &self.home);
        }
        crate::servers::health::home(server).map_or_else(|| dir.to_owned(), |home| highstate_kit::path::tilde(dir, &home))
    }
}
