//! Window actions on the taskbar and Dock. Windows retains the list after exit,
//! so its shared app identity advertises only actions the standalone shell accepts.
//!
//! Windows publishes its fixed list after the first standalone or persistent SessionTools frame. The live Dock list
//! is refreshed by existing polls, at most every two seconds. Rune commits each list off
//! the UI thread and skips unchanged lists.

#[cfg(not(target_arch = "wasm32"))]
use rune::{JumpItem, JumpList};

#[cfg(not(windows))]
use crate::App;

#[cfg(target_arch = "wasm32")]
pub fn poll(_: &mut App) {}

#[cfg(windows)]
pub fn publish_windows() {
    static PUBLISHED: std::sync::Once = std::sync::Once::new();
    PUBLISHED.call_once(|| {
        let scheme = crate::launch::product().scheme().to_owned();
        let list = JumpList::new().task(JumpItem::new(highstate_i18n::t!("desktop.menu.newWindow"), format!("{scheme}://new-window")));
        if !crate::dirs::rooted() {
            rune::set_jump_list(list);
        } else if let Some(lead) = scratch_lead() {
            rune::set_jump_list(list.lead(lead));
        }
    });
}

/// What brings a scratch run's picks back to it, when they can come back: it has an identity of
/// its own and is a debug build.
#[cfg(not(target_arch = "wasm32"))]
fn scratch_lead() -> Option<String> {
    let own_identity = rune::extra_args().iter().any(|a| a.starts_with("--app-id="));
    // Debug-only harness jump-list helper reads RUNE_DIRS_ROOT (set at startup via --dirs-root) to forward it to jump-list tasks.
    #[allow(clippy::disallowed_methods)]
    let root = std::env::var("RUNE_DIRS_ROOT").ok()?;
    (own_identity && cfg!(debug_assertions)).then(|| format!("--dirs-root={root}"))
}

#[cfg(not(any(windows, target_arch = "wasm32")))]
mod native {
    use super::*;

    /// How many of each the list shows: Windows shows ten recent entries by default, all categories
    /// together.
    const RECENT: usize = 5;
    /// Seconds between two looks at what the list would show.
    const EVERY: f64 = 2.0;

    /// When the jump list was last looked at (stored in `App::kernel.slots`).
    #[derive(Default)]
    struct JumpListClock(f64);

    static JUMP_LIST_CLOCK: highstate_kernel::Slot<JumpListClock> = highstate_kernel::Slot::new();

    pub(super) fn poll(s: &mut App) {
        let last = s.kernel.slots.try_untracked(&JUMP_LIST_CLOCK).map_or(0.0, |c| c.0);
        if !s.live() || !s.persists() || !matches!(s.checkout.boot, crate::servers::runtime::Boot::Ready) || *s.clock - last < EVERY {
            return;
        }
        s.kernel.slots.get_or_default(&JUMP_LIST_CLOCK).0 = *s.clock;
        // A run under a scratch root (`RUNE_DIRS_ROOT`) shares the installed app's identity unless it
        // took its own (`--app-id`), and leaves that list alone. Under its own, a pick carries the
        // root back (`--dirs-root`, which only debug builds read) so it reaches this run, not the
        // usual profile; a release build's scratch run has no list.
        if !crate::dirs::rooted() {
            return rune::set_jump_list(list(s));
        }
        if let Some(lead) = scratch_lead() {
            rune::set_jump_list(list(s).lead(lead));
        }
    }

    fn list(s: &App) -> JumpList {
        let scheme = crate::launch::product().scheme().to_owned();
        let link = |path: &str| format!("{scheme}://{path}");
        let list = JumpList::new()
            .task(JumpItem::new(highstate_i18n::t!("desktop.menu.newSession"), link("new-session")))
            .task(JumpItem::new(highstate_i18n::t!("desktop.menu.newWindow"), link("new-window")));
        // Only the app's own server's: a link opens there.
        if !crate::servers::runtime::active(s).is_sidecar() {
            return list;
        }
        let projects = s
            .used_projects()
            .into_iter()
            .take(RECENT)
            .map(|p| JumpItem::new(if p.name.is_empty() { crate::projects::folder_name(&p.directory) } else { p.name.clone() }, link(&format!("open?project={}", percent(&p.directory)))).description(p.directory.clone()))
            .collect();
        let mut sessions: Vec<_> = s.sessions.iter().filter(|i| i.parent.is_none() && i.archived.is_none() && !i.title.is_empty()).collect();
        sessions.sort_by_key(|i| std::cmp::Reverse(s.recent_page.active_ms(i)));
        let sessions = sessions.into_iter().take(RECENT).map(|i| JumpItem::new(i.title.clone(), link(&format!("session?id={}", percent(&i.id)))).description(i.directory.clone())).collect();
        list.category(highstate_i18n::t!("home.projects"), projects).category(highstate_i18n::t!("sidebar.project.recentSessions"), sessions)
    }

    fn percent(s: &str) -> String {
        s.bytes().map(|b| if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~' | b'/') { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
    }
}

/// `poll`, in a live window: sends the list when it changed.
#[cfg(not(any(windows, target_arch = "wasm32")))]
pub fn poll(s: &mut App) {
    native::poll(s);
}
