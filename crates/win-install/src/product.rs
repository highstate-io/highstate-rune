//! The identity a build installs under: what people see, and the ids Windows keys it by.

/// The app's executable in the install root.
pub const EXE: &str = "highstate-desktop.exe";
/// Publisher displayed in Apps & features and in the executable's `CompanyName` field. The
/// updater checks the signing certificate against `updater::windows::EXPECTED_PUBLISHER`.
pub const PUBLISHER: &str = "Highstate";
pub const HOMEPAGE: &str = "https://highstate.io";
/// OpenCode Desktop's reserved project-link scheme. Highstate must not claim it.
pub const OPENCODE_SCHEME: &str = "opencode";
/// The id every build's own id starts with (`io.highstate.rune.dev`, `….pr.12`).
pub(crate) const FAMILY: &str = "io.highstate.rune";

/// Returns `stable` or `beta` when `channel` names a release installed alongside dev. Each has
/// its own name, AppUserModelID, scheme, install folder and data folder. Dev keeps the
/// family's own identity, so every dev install updates in place.
pub fn side_by_side(channel: Option<&str>) -> Option<&'static str> {
    match channel {
        Some("stable") => Some("stable"),
        Some("beta") => Some("beta"),
        _ => None,
    }
}

/// The name a build of `channel` shows when its title isn't set: `Highstate` for dev and
/// local builds, with the channel after it for stable and beta, so their Start menu entries,
/// install folders and Apps & features entries differ from dev's.
pub fn default_name(channel: Option<&str>) -> &'static str {
    match side_by_side(channel) {
        Some("stable") => "Highstate Stable",
        Some(_) => "Highstate Beta",
        None => "Highstate",
    }
}

/// One build's identity: its name, its AppUserModelID and its own URL scheme, from the same
/// environment variables the release workflows set for every artifact of a build.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Product {
    name: String,
    id: String,
    scheme: String,
    version: String,
    channel: String,
}

impl Product {
    /// The build's identity from its compile-time environment (`OPENCODE_RUNE_WINDOW_TITLE`,
    /// `OPENCODE_RUNE_BUNDLE_ID`, `OPENCODE_RUNE_BUILD_CHANNEL`, `OPENCODE_RUNE_URL_SCHEME`). A
    /// local build (no channel, or `local`) has its own id and scheme, so it never takes a
    /// release's notifications, links or taskbar button. Stable and beta have their own
    /// ([`side_by_side`]); dev keeps the family's.
    pub fn from_build(title: Option<&str>, bundle_id: Option<&str>, channel: Option<&str>, scheme: Option<&str>, version: &str) -> Product {
        fn set(v: Option<&str>) -> Option<&str> {
            v.filter(|v| !v.is_empty())
        }
        let channel = set(channel).unwrap_or("local");
        let own = |dev: &str, sep: char| match (channel == "local", side_by_side(Some(channel))) {
            (true, _) => format!("{dev}{sep}dev"),
            (false, Some(c)) => format!("{dev}{sep}{c}"),
            (false, None) => dev.to_owned(),
        };
        Product {
            name: set(title).unwrap_or(default_name(Some(channel))).to_owned(),
            id: set(bundle_id).map_or_else(|| own(FAMILY, '.'), str::to_owned),
            scheme: set(scheme)
                .filter(|s| !cfg!(windows) || !s.eq_ignore_ascii_case(OPENCODE_SCHEME))
                .map_or_else(|| own("highstate-rune", '-'), str::to_owned)
                .to_ascii_lowercase(),
            version: version.to_owned(),
            channel: channel.to_owned(),
        }
    }

    /// What people see: the Start menu entry, Apps & features, the toasts' sender.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The AppUserModelID: the taskbar button, the toasts, and the uninstall entry's key.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The app's own URL scheme: toast clicks (`<scheme>://notification/…`) and the app's links.
    pub fn scheme(&self) -> &str {
        &self.scheme
    }

    /// What every build of the app shares in its id (`io.highstate.rune`), as they share
    /// the app's data folders.
    pub fn family(&self) -> &str {
        FAMILY
    }

    pub fn version(&self) -> &str {
        &self.version
    }

    /// The build channel written by setup and required by the update helper.
    pub fn channel(&self) -> &str {
        &self.channel
    }

    /// The same build under another AppUserModelID: a harness run's scratch identity, so its
    /// taskbar button, jump list and toasts (and any registration a proof writes for them) are
    /// its own, never an install's or another run's.
    pub fn with_id(mut self, id: impl Into<String>) -> Product {
        self.id = id.into();
        self
    }

    /// The COM class of the app's toast activator (`{xxxxxxxx-xxxx-4xxx-8xxx-xxxxxxxxxxxx}`): one
    /// per AppUserModelID, the same in every build of it, from the id's FNV-1a hash. The install
    /// registers it (`CustomActivator`, `LocalServer32`); the app serves it while it runs.
    pub fn toast_activator(&self) -> String {
        let hash = self.id.bytes().fold(0x6c62_272e_07bb_0142_62b8_2175_6295_c58d_u128, |h, b| (h ^ u128::from(b)).wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013b));
        let h = (hash & !(0xf << 76) | (0x4 << 76)) & !(0x3 << 62) | (0x2 << 62);
        format!("{{{:08x}-{:04x}-{:04x}-{:04x}-{:012x}}}", h >> 96, (h >> 80) & 0xffff, (h >> 64) & 0xffff, (h >> 48) & 0xffff, h & 0xffff_ffff_ffff)
    }
    /// The install folder's name: the name without parentheses (`Highstate`).
    pub fn folder(&self) -> String {
        self.name.replace(['(', ')'], "").split_whitespace().collect::<Vec<_>>().join(" ")
    }

}
