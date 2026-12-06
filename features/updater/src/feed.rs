//! Feed protocol settings and debug overrides. Release builds do not activate the desktop updater.
//!
//! | Variable | Builds | What it does |
//! | --- | --- | --- |
//! | `OPENCODE_RUNE_UPDATE_FEED` | debug | The feed's base URL. On Windows only loopback HTTP feeds are allowed, and unsigned updates require a matching setup receipt. |
//! | `OPENCODE_RUNE_RELEASE_URL` | debug (macOS, Linux) | Legacy alias for `OPENCODE_RUNE_UPDATE_FEED`; ignored in release builds. |
//! | `OPENCODE_RUNE_UPDATE_INITIAL_DELAY_MS` | all | How long after launch the first check waits (10 s). |
//! | `OPENCODE_RUNE_AUTO_INSTALL_ON_READY` | all (macOS) | `1`: install as soon as an update is ready. |
//! | `OPENCODE_RUNE_ALLOW_HARNESS_UPDATES` | all | `1`: opt in to running the updater in an isolated `RUNE_DIRS_ROOT` / `--harness-writes` window with an enabled updater. Has no effect on normal or headless runs, and never weakens feed URL or signature checks. |
//! | `OPENCODE_RUNE_SKIP_GATEKEEPER` | debug (macOS) | `1`, with a loopback feed and an unsigned running bundle: skip the signing team and Gatekeeper checks. Ignored in release builds. |

use std::time::Duration;

#[cfg(target_os = "macos")]
pub use super::protocol::DEFAULT_SERVICE_URL;

/// The first check waits this long after launch, so it never competes with the first frames.
pub const INITIAL_DELAY: Duration = Duration::from_secs(10);
/// Time between automatic update checks after the initial check.
pub const INTERVAL: Duration = Duration::from_secs(600);

/// The release target this build installs.
pub fn target_name() -> &'static str {
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        super::protocol::TARGET_MACOS_ARM64
    } else if cfg!(target_os = "macos") {
        "macos-x64"
    } else if cfg!(all(windows, target_arch = "aarch64")) {
        "windows-arm64"
    } else if cfg!(windows) {
        "windows-x64"
    } else if cfg!(target_arch = "aarch64") {
        "linux-arm64"
    } else {
        "linux-x64"
    }
}

/// Channel requested from the configured debug feed.
#[cfg(not(windows))]
pub const CHANNEL: &str = "dev";

/// The channel used in feed requests.
#[cfg(not(windows))]
pub fn feed_channel() -> String {
    CHANNEL.to_owned()
}

#[cfg(windows)]
pub fn feed_channel() -> String {
    super::build_channel().to_owned()
}

pub fn initial_delay() -> Duration {
    env("OPENCODE_RUNE_UPDATE_INITIAL_DELAY_MS").and_then(|v| v.parse::<u64>().ok()).map_or(INITIAL_DELAY, Duration::from_millis)
}

/// The local test feed (`OPENCODE_RUNE_UPDATE_FEED`), honoured only by debug builds.
pub fn debug_feed() -> Option<String> {
    if cfg!(debug_assertions) { env("OPENCODE_RUNE_UPDATE_FEED") } else { None }
}

/// Debug feed override, with the legacy release URL accepted only on macOS and Linux.
pub fn debug_release_url() -> Option<String> {
    let url = debug_feed();
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    let url = url.or_else(|| if cfg!(debug_assertions) { env("OPENCODE_RUNE_RELEASE_URL") } else { None });
    url
}

/// Skips macOS signing-team and Gatekeeper checks for an unsigned loopback test build; debug only.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn debug_skip_gatekeeper() -> bool {
    cfg!(debug_assertions) && env("OPENCODE_RUNE_SKIP_GATEKEEPER").as_deref() == Some("1")
}

/// Whether an isolated scratch-root / harness window explicitly opted in to running the updater.
pub fn harness_opt_in() -> bool {
    let update_feed = env("OPENCODE_RUNE_UPDATE_FEED");
    let release_url = env("OPENCODE_RUNE_RELEASE_URL");
    let allow = env("OPENCODE_RUNE_ALLOW_HARNESS_UPDATES");
    super::policy::opt_in_active(
        cfg!(debug_assertions),
        cfg!(any(target_os = "macos", target_os = "linux")),
        update_feed.as_deref(),
        release_url.as_deref(),
        allow.as_deref(),
    )
}

/// A variable's trimmed value, when set and not empty.
#[allow(clippy::disallowed_methods)]
pub fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().map(|v| v.trim().to_owned()).filter(|v| !v.is_empty())
}

/// True for an `http://` URL whose authority targets loopback (`127.0.0.1`, `localhost`, `[::1]`)
/// with no userinfo.
pub fn loopback(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("http://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.contains('@') {
        return false;
    }
    let host = if let Some(after) = authority.strip_prefix('[') {
        let Some((h, tail)) = after.split_once(']') else {
            return false;
        };
        if !tail.is_empty() && !tail.starts_with(':') {
            return false;
        }
        h
    } else {
        authority.split(':').next().unwrap_or_default()
    };
    matches!(host, "127.0.0.1" | "localhost" | "::1")
}

/// Windows allows only debug loopback HTTP. Other platforms also allow HTTPS.
pub fn allowed_update_url(url: &str) -> bool {
    let debug_loopback = cfg!(debug_assertions) && loopback(url);
    if cfg!(windows) {
        debug_loopback && browser_policy::is_safe_os_external_url(url)
    } else {
        debug_loopback || url.starts_with("https://")
    }
}

/// Whether the HTTP transport must enforce HTTPS-only (including across redirects).
pub fn requires_https(url: &str) -> bool {
    !(cfg!(debug_assertions) && loopback(url))
}
