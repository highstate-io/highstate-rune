//! Server health marks: a green, red, or faint dot for healthy, unreachable, or unknown; a lock
//! when authentication is required; a spinner while connecting; and a warning for an
//! incompatible server.

use highstate_servers::health::Indicator;
use rune::{El, el, icon, row};

use crate::palette::Pal;

/// Maps a UI popup [`highstate_ui::popup::Indicator`] to [`mark`].
pub fn mark_ui(p: &Pal, indicator: highstate_ui::popup::Indicator) -> El {
    let ind = match indicator {
        highstate_ui::popup::Indicator::Healthy => Indicator::Healthy,
        highstate_ui::popup::Indicator::Unreachable => Indicator::Unreachable,
        highstate_ui::popup::Indicator::Unknown => Indicator::Unknown,
        highstate_ui::popup::Indicator::Auth => Indicator::Auth,
        highstate_ui::popup::Indicator::Connecting => Indicator::Connecting,
        highstate_ui::popup::Indicator::Incompatible => Indicator::Incompatible,
    };
    mark(p, ind)
}

/// The mark itself, 6 wide and 14 tall but for the warning's 16.
pub fn mark(p: &Pal, indicator: Indicator) -> El {
    // Healthy and unreachable dots use the success and critical icon colors, respectively.
    let dot = |color| el().size(6.0, 6.0).my(3.5).radius(3.0).fill(color);
    let slot = || row().w(6.0).h(14.0).center().role("status");
    match indicator {
        Indicator::Healthy => dot(crate::widgets::status_ink(p, "connected")),
        Indicator::Unreachable => dot(crate::widgets::status_ink(p, "failed")),
        Indicator::Unknown => dot(p.icon_faint),
        Indicator::Auth => slot().label_static(highstate_i18n::t!("server.status.authentication")).child(icon(crate::plugin_host::icons::resolve("", "lock"), 12.0).color(p.icon_muted)),
        Indicator::Connecting => slot().label_static(highstate_i18n::t!("server.status.connecting")).child(rune_kit::Loader::new().size(12.0).build(crate::palette::kit(p))),
        Indicator::Incompatible => icon(crate::plugin_host::icons::resolve("", "warning"), 16.0).color(p.v1_icon_warning),
    }
}
