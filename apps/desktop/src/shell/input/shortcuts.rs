//! Window-wide shortcut dispatch, tab navigation, and zoom helpers.
//!
//! [`TABLE`] defines each static built-in shortcut's dispatch [`Phase`], and
//! [`Target`]. Duplicate bindings fail at compile time. At startup, [`validate`] checks that each
//! `Target::Command` binding names a registered kernel command.

#[allow(unused_imports)]
pub use highstate_runtime::ZOOM_LEVELS;
pub use highstate_runtime::{ZOOM_MAX, ZOOM_MIN, step_zoom};

use rune::{KeyEvent, Tx};

use crate::App;
use crate::keymap::Bind;

/// Dispatch phase determining where in the key chain a shortcut entry is checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// Native menu accelerators (`Ctrl+Shift+N` / `Ctrl+Shift+W` off macOS): dispatched in
    /// `keys::on_key` right before `App::shortcut`.
    WindowAccelerator,
    /// Built-in commands dispatched inside `App::shortcut` ahead of plugin shortcuts and default
    /// `.keybind(...)` commands (formerly `commands::KEY_BINDS`). First matching bind decides
    /// whether this phase consumes the key.
    BeforePlugins,
    /// Built-in window-wide shortcuts dispatched inside `App::shortcut` after plugin shortcuts,
    /// plain-text paste, and bracket history navigation (formerly `shortcuts::TABLE`). First
    /// matching bind decides whether this phase consumes the key.
    AfterPlugins,
    /// Window commands that focused inputs (`composer`, Home `search-input`) check ahead of field
    /// editing, and that `keys::on_key` checks after `picker_key` (formerly `keys::global`).
    Global,
}

#[derive(Clone, Copy)]
enum Target {
    /// Dispatches through the registered kernel command carrying the same `Bind`.
    Command,
    /// Direct handler returning `true` when it handled the key (used for key-only shortcuts or
    /// shortcuts whose global behaviour differs from palette command visibility/semantics).
    Direct(fn(&mut App, &mut Tx) -> bool),
}

#[derive(Clone, Copy)]
struct Entry {
    bind: Bind,
    phase: Phase,
    target: Target,
}

const fn cmd(bind: Bind, phase: Phase) -> Entry {
    Entry { bind, phase, target: Target::Command }
}

const fn direct(
    bind: Bind,
    phase: Phase,
    f: fn(&mut App, &mut Tx) -> bool,
) -> Entry {
    Entry { bind, phase, target: Target::Direct(f) }
}

/// Every static built-in shortcut in one table, ordered by match priority within each [`Phase`].
const TABLE: &[Entry] = &[
    // ── Window accelerators (non-macOS menu accelerators without a palette command) ──────────────
    direct(Bind::WindowNew, Phase::WindowAccelerator, |s, _| {
        crate::windows::new_window(s);
        true
    }),
    direct(Bind::WindowClose, Phase::WindowAccelerator, |s, tx| {
        s.close_window(tx);
        true
    }),
    direct(Bind::WindowFullScreen, Phase::WindowAccelerator, |_, tx| {
        tx.toggle_full_screen();
        true
    }),
    #[cfg(not(any(target_arch = "wasm32", target_os = "macos")))]
    direct(Bind::WindowCheckUpdates, Phase::WindowAccelerator, |s, tx| {
        if s.window.mode != crate::launch::Mode::Standalone || !crate::updater::manual_check_available(s) {
            return false;
        }
        crate::updater::standalone::check(s, tx);
        true
    }),
    // ── BeforePlugins (dispatched inside `App::shortcut` before plugin shortcuts) ────────────────
    cmd(Bind::FocusInput, Phase::BeforePlugins),
    cmd(Bind::AddSelection, Phase::BeforePlugins),
    cmd(Bind::PromptModeToggle, Phase::BeforePlugins),
    cmd(Bind::JumpToMessage, Phase::BeforePlugins),
    cmd(Bind::MessagePrev, Phase::BeforePlugins),
    cmd(Bind::MessageNext, Phase::BeforePlugins),
    // ── AfterPlugins (window-wide shortcuts at the tail of `App::shortcut`) ──────────────────────
    cmd(Bind::SessionPrev, Phase::AfterPlugins),
    cmd(Bind::SessionNext, Phase::AfterPlugins),
    cmd(Bind::UnseenPrev, Phase::AfterPlugins),
    cmd(Bind::UnseenNext, Phase::AfterPlugins),
    direct(Bind::TabPrev, Phase::AfterPlugins, |s, tx| {
        s.select_adjacent(-1, tx);
        true
    }),
    direct(Bind::TabNext, Phase::AfterPlugins, |s, tx| {
        s.select_adjacent(1, tx);
        true
    }),
    cmd(Bind::ZoomIn, Phase::AfterPlugins),
    cmd(Bind::ZoomOut, Phase::AfterPlugins),
    cmd(Bind::ZoomReset, Phase::AfterPlugins),
    direct(Bind::AutoAccept, Phase::AfterPlugins, |s, tx| {
        s.toggle_auto_accept(tx);
        true
    }),
    cmd(Bind::Settings, Phase::AfterPlugins),
    cmd(Bind::TabReopen, Phase::AfterPlugins),
    direct(Bind::TabNew, Phase::AfterPlugins, |s, tx| {
        s.new_session(tx);
        true
    }),
    cmd(Bind::QuickOpen, Phase::AfterPlugins),
    cmd(Bind::SelectProject, Phase::AfterPlugins),
    direct(Bind::TabClose, Phase::AfterPlugins, |s, tx| {
        s.close_tab_key(tx);
        true
    }),
    direct(Bind::TabCloseSession, Phase::AfterPlugins, |s, tx| {
        s.close_tab_key(tx);
        true
    }),
    // Archive Session toggles the session's archived state.
    cmd(Bind::ArchiveSession, Phase::AfterPlugins),
    // Numbered shortcuts select the first nine visible tabs.
    direct(Bind::Tab1, Phase::AfterPlugins, |s, tx| {
        s.select_nth(0, tx);
        true
    }),
    direct(Bind::Tab2, Phase::AfterPlugins, |s, tx| {
        s.select_nth(1, tx);
        true
    }),
    direct(Bind::Tab3, Phase::AfterPlugins, |s, tx| {
        s.select_nth(2, tx);
        true
    }),
    direct(Bind::Tab4, Phase::AfterPlugins, |s, tx| {
        s.select_nth(3, tx);
        true
    }),
    direct(Bind::Tab5, Phase::AfterPlugins, |s, tx| {
        s.select_nth(4, tx);
        true
    }),
    direct(Bind::Tab6, Phase::AfterPlugins, |s, tx| {
        s.select_nth(5, tx);
        true
    }),
    direct(Bind::Tab7, Phase::AfterPlugins, |s, tx| {
        s.select_nth(6, tx);
        true
    }),
    direct(Bind::Tab8, Phase::AfterPlugins, |s, tx| {
        s.select_nth(7, tx);
        true
    }),
    direct(Bind::Tab9, Phase::AfterPlugins, |s, tx| {
        s.select_nth(8, tx);
        true
    }),
    // Global shortcuts run after `picker_key` and before the composer or Home search edits text.
    // The sidebar shortcut passes through on top tabs, which have no sidebar.
    direct(Bind::Sidebar, Phase::Global, |s, tx| s.shows_sidebar() && s.toggle_sidebar(tx)),
    // `home.toggle` opens the project browser during project navigation, returns to the previous tab
    // from Home, and focuses search when entering Home. The hidden `home` command calls `go_home` and
    // lacks this toggle behavior.
    direct(Bind::Home, Phase::Global, |s, tx| {
        if s.toggle_home(tx) {
            s.focus_home_search(tx);
        }
        true
    }),
];

// Compile-time check: a `Bind` can appear at most once in `TABLE`.
const _: () = {
    let mut i = 0;
    while i < TABLE.len() {
        let mut j = i + 1;
        while j < TABLE.len() {
            assert!(TABLE[i].bind as usize != TABLE[j].bind as usize, "shortcuts::TABLE contains a duplicate Bind");
            j += 1;
        }
        i += 1;
    }
};

fn dispatch(s: &mut App, entry: Entry, tx: &mut Tx) -> bool {
    match entry.target {
        Target::Command => crate::commands::run_bind(s, entry.bind, tx),
        Target::Direct(handler) => handler(s, tx),
    }
}

/// Validates at start-up that every `Target::Command` row in [`TABLE`] matches a registered kernel
/// command carrying the same `Bind::id()`.
pub(crate) fn validate(commands: &highstate_kernel::CommandRegistry<App>) {
    for &entry in TABLE {
        if matches!(entry.target, Target::Command) {
            let bind_id = entry.bind.id();
            assert!(
                commands.iter().any(|c| c.bind_id == Some(bind_id)),
                "shortcuts::TABLE: Target::Command for {:?} ('{bind_id}') has no registered command with matching bind_id",
                entry.bind
            );
        }
    }
}

/// Dispatches non-macOS window menu accelerators (`Phase::WindowAccelerator`).
pub(crate) fn run_window_accelerators(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let Some(&entry) = TABLE.iter().find(|e| e.phase == Phase::WindowAccelerator && e.bind.matches_tx(ev, tx)) else {
        return false;
    };
    dispatch(s, entry, tx)
}

/// Checks `Phase::BeforePlugins` entries. Returns `Some(handled)` when a `BeforePlugins` bind
/// matched (so `commands::key` skips fallback default `.keybind(...)` commands even if the matched
/// command is disabled), or `None` when no `BeforePlugins` bind matched.
pub(crate) fn match_before_plugins(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> Option<bool> {
    let &entry = TABLE.iter().find(|e| e.phase == Phase::BeforePlugins && e.bind.matches_tx(ev, tx))?;
    Some(dispatch(s, entry, tx))
}

/// Runs the first matching window-wide shortcut in `Phase::AfterPlugins`, following the keyboard layout.
pub fn run(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let Some(&entry) = TABLE.iter().find(|e| e.phase == Phase::AfterPlugins && e.bind.matches_tx(ev, tx)) else {
        return false;
    };
    dispatch(s, entry, tx)
}

/// Runs `Phase::Global` window commands (`Bind::Sidebar`, `Bind::Home`), trying each matching entry
/// in order so a disabled `Bind::Sidebar` on top tabs still lets `Bind::Home` match if overridden.
pub(crate) fn run_global(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    for &entry in TABLE {
        if entry.phase == Phase::Global && entry.bind.matches_tx(ev, tx) && dispatch(s, entry, tx) {
            return true;
        }
    }
    false
}

/// The nearest other tab in `offset`'s direction, wrapping, that `include` accepts
/// (`adjacentTabKey`). Without a current tab, the first (forward) or last (backward) one.
pub fn adjacent(order: &[&str], current: Option<&str>, offset: i32, include: impl Fn(&str) -> bool) -> Option<String> {
    let n = order.len() as i32;
    let Some(index) = current.and_then(|c| order.iter().position(|k| *k == c)) else {
        let mut all: Vec<&str> = order.to_vec();
        if offset < 0 {
            all.reverse();
        }
        return all.into_iter().find(|k| include(k)).map(str::to_owned);
    };
    (1..n).map(|step| order[(index as i32 + offset * step).rem_euclid(n) as usize]).find(|k| include(k)).map(str::to_owned)
}
