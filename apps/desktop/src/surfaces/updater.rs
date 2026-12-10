//! Desktop host adapter for `highstate-feature-updater` (`features/updater`).
//!
//! Keeps `build_channel`, `build_version`, and `build_commit` (including the `.rdata`
//! `OPENCODE_RUNE_BUILD_STAMP` provenance record) inside `apps/desktop` so release
//! verification reads the desktop crate's own build environment. On `wasm32`, the native
//! self-updater crate is omitted and the Luau `Updater` service reports no updater.

#[cfg(not(target_arch = "wasm32"))]
pub use highstate_feature_updater::{
    BuildInfo, Updater, UpdaterConfig, UpdaterHost, finish_quit, handoff_quit,
    installs_on_quit, poll, poll_owed,
};

#[cfg(not(target_arch = "wasm32"))]
use highstate_kernel::{Feature, KernelBuilder};
use rune_luau::{Completer, Data};

use crate::App;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod standalone;

#[cfg(not(target_arch = "wasm32"))]
const STANDALONE_ONLY: &str = "standalone-only";

#[cfg(target_arch = "wasm32")]
const NO_UPDATER: &str = "No updater runs in this build";

pub(crate) fn session_tools_phase() -> Option<&'static str> {
    (!cfg!(target_arch = "wasm32")).then_some("disabled")
}

/// SessionTools hosts plugins but gives update ownership to the standalone process.
pub fn state_data(_s: &App) -> Data {
    #[cfg(not(target_arch = "wasm32"))]
    return session_tools_phase().map_or(Data::Nil, |phase| Data::Map([
        ("phase".to_owned(), Data::String(phase.into())),
        ("error".to_owned(), Data::String(STANDALONE_ONLY.into())),
    ].into_iter().collect()));
    #[cfg(target_arch = "wasm32")]
    Data::Nil
}

pub fn check_async(s: &App, done: Completer) {
    #[cfg(not(target_arch = "wasm32"))]
    done.complete(state_data(s));
    #[cfg(target_arch = "wasm32")]
    {
        let _ = s;
        done.complete(Data::Map([
            ("phase".to_owned(), Data::String("error".into())),
            ("error".to_owned(), Data::String(NO_UPDATER.into())),
        ].into_iter().collect()));
    }
}

pub fn install_async(_s: &App, done: Completer) {
    #[cfg(not(target_arch = "wasm32"))]
    done.complete(Data::String(highstate_i18n::t!("rune.updater.standaloneOnly").into()));
    #[cfg(target_arch = "wasm32")]
    done.complete(Data::String(NO_UPDATER.into()));
}

/// Only standalone owns the installation's updater, including its rollout preference.
pub fn start_if_packaged(s: &mut App) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        if s.window.mode == crate::launch::Mode::Standalone && highstate_feature_updater::debug_feed_configured() {
            highstate_feature_updater::start_if_packaged(s);
        }
    }
    #[cfg(target_arch = "wasm32")]
    let _ = s;
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn manual_check_available(s: &App) -> bool {
    standalone::can_check() && highstate_feature_updater::manual_check_available(s)
}

/// Reactive revision of the updater service (`0` on `wasm32`, where no updater runs).
pub(crate) fn revision(s: &App) -> u64 {
    #[cfg(not(target_arch = "wasm32"))]
    {
        s.kernel.slots.try_get(&UPDATER).map_or(0, Updater::revision)
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = s;
        0
    }
}

/// Untracked revision of the updater service for stamp hashing (`0` on `wasm32`).
pub(crate) fn revision_untracked(s: &App) -> u64 {
    #[cfg(not(target_arch = "wasm32"))]
    {
        s.kernel.slots.try_untracked(&UPDATER).map_or(0, Updater::revision)
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = s;
        0
    }
}

/// Running version shown in Settings › About (bundle version once reported, else build version).
pub(crate) fn display_version(s: &App) -> String {
    #[cfg(not(target_arch = "wasm32"))]
    {
        s.kernel.slots.try_get(&UPDATER)
            .map(|updater| &updater.version)
            .filter(|version| !version.is_empty())
            .map_or_else(|| build_version().to_owned(), String::clone)
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = s;
        build_version().to_owned()
    }
}

#[cfg(windows)]
pub mod apply {
    pub fn run_if_asked() {
        // The helper is the new version's own executable (a hard link to it): what it reads of
        // itself while it waits for the old version to exit is in memory when it starts the new one.
        if std::env::args().nth(1).as_deref() == Some("--apply-update") {
            crate::launch::image_pages::warm();
        }
        highstate_feature_updater::apply::run_if_asked(crate::launch::product);
    }
}

pub fn build_channel() -> &'static str {
    match option_env!("OPENCODE_RUNE_BUILD_CHANNEL") {
        Some(ch) if !ch.is_empty() => ch,
        _ => "local",
    }
}

/// This build's version: `OPENCODE_RUNE_VERSION` when the build set it, else the crate's.
pub fn build_version() -> &'static str {
    match option_env!("OPENCODE_RUNE_VERSION") {
        Some(v) if !v.is_empty() => v,
        _ => env!("CARGO_PKG_VERSION"),
    }
}

/// The commit this build was made from (`build.rs`), when known. Kept in `.rdata` as
/// `{"sha":"<commit>"}` for binary provenance checks.
pub fn build_commit() -> Option<&'static str> {
    std::hint::black_box(option_env!("OPENCODE_RUNE_BUILD_STAMP"));
    option_env!("OPENCODE_RUNE_COMMIT").filter(|c| !c.is_empty())
}

/// Configure the updater with desktop build information and the path used for updates.
pub fn init() {
    #[cfg(not(target_arch = "wasm32"))]
    highstate_feature_updater::configure(UpdaterConfig {
        build: BuildInfo {
            channel: build_channel(),
            version: build_version(),
            commit: build_commit(),
            product_name: crate::launch::window_title(),
        },
        updates_dir: crate::dirs::updates,
        plain_error: crate::status_toast::plain,
        rooted: crate::dirs::rooted,
        harness_writes: crate::harness_writes,
    });
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) static UPDATER: highstate_kernel::Slot<Updater> = highstate_kernel::Slot::new();

#[cfg(not(target_arch = "wasm32"))]
impl UpdaterHost for App {
    fn updater(&self) -> &Updater {
        self.kernel.slots.get(&UPDATER)
    }

    fn updater_mut(&mut self) -> &mut Updater {
        self.kernel.slots.get_mut(&UPDATER)
    }

    fn standalone_updates(&self) -> bool {
        self.window.mode == crate::launch::Mode::Standalone
    }

    #[cfg(windows)]
    fn previous_windows_update_profile(&self) -> Option<std::path::PathBuf> {
        crate::dirs::data().map(|data| highstate_storage::StorageConfig::app_path(&data))
    }
}

/// Kernel feature registration for the self-updater.
#[cfg(not(target_arch = "wasm32"))]
pub struct UpdaterFeature;

#[cfg(not(target_arch = "wasm32"))]
impl Feature<App> for UpdaterFeature {
    fn id(&self) -> &'static str {
        "feature.updater"
    }

    fn register(&self, builder: &mut KernelBuilder<App>) {
        builder.register_slot(&UPDATER);
        builder.schedule(crate::tick::stage::INGEST_LOCAL, "updater.poll", |s, _, tx| poll(s, tx));
        builder.schedule(crate::tick::stage::PERSIST_FLUSH, "updater.poll_owed", |s, _, _| {
            poll_owed(s);
            false
        });
        builder.add_close("updater.closing", |s| {
            s.kernel.slots.get_mut(&UPDATER).closing();
        });
    }
}
