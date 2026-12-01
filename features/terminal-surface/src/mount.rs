//! A terminal mounts when first shown and keeps its attachment across tab switches to preserve
//! its screen. If the socket closes, the terminal shows the reason until hidden. Showing it again
//! creates a fresh attachment. A newer server connection can also remount an ended terminal when
//! the server lists it again. Socket closure alone does not trigger a reconnect.
//!
//! This module also tracks the last requested grid size and pointer presses that select text.

use rune::machine::Effects;

/// A terminal's attachment. `connection` counts the server's connections when it mounted
/// (`sessionConnection`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mount {
    Live { connection: u32 },
    /// The socket ended while the terminal showed; its last screen stays under the reason.
    Failed { connection: u32 },
    /// Not attached: showing it mounts a new attachment.
    Unmounted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MountEvent {
    /// Where the terminal is now: whether its pane shows it, and the server's connection.
    Sync { shown: bool, connection: u32 },
    /// The attachment's socket ended (`surface.failed`).
    Failed { shown: bool, connection: u32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MountEffect {
    /// Attach again: a new snapshot and socket.
    Mount,
}

impl Mount {
    pub fn step(&mut self, event: MountEvent) -> Effects<MountEffect> {
        let (next, effects) = match (*self, event) {
            (Mount::Live { connection: was }, MountEvent::Failed { shown: true, connection }) if connection > was => {
                (Mount::Live { connection }, Effects::one(MountEffect::Mount))
            }
            (Mount::Live { connection }, MountEvent::Failed { shown: true, .. }) => (Mount::Failed { connection }, Effects::none()),
            (Mount::Live { .. }, MountEvent::Failed { shown: false, .. }) => (Mount::Unmounted, Effects::none()),
            (Mount::Failed { .. }, MountEvent::Sync { shown: false, .. }) => (Mount::Unmounted, Effects::none()),
            (Mount::Failed { connection: was }, MountEvent::Sync { shown: true, connection }) if connection > was => {
                (Mount::Live { connection }, Effects::one(MountEffect::Mount))
            }
            (Mount::Unmounted, MountEvent::Sync { shown: true, connection }) => (Mount::Live { connection }, Effects::one(MountEffect::Mount)),
            (same, _) => (same, Effects::none()),
        };
        *self = next;
        effects
    }
}

/// The grid size most recently requested by the pane. It stays `Unmeasured` until the first layout measurement.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fit {
    #[default]
    Unmeasured,
    Fitted { cols: u16, rows: u16, cell_px: (u32, u32) },
}

/// A press on the screen selecting text: idle, or held from the cell it started on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TextDrag {
    #[default]
    Idle,
    /// `anchor` is (column, row from the top of the scrollback), so it stays on its text while
    /// the view scrolls under the drag.
    Selecting { anchor: (u16, u32) },
    /// A Shift+press moving the selection's end.
    Extending,
}

/// A held drag at or past the text's top or bottom edge scrolling the terminal: `dir` -1 up, 1
/// down; the next step is due at `due` on the window's clock; `block` keeps an Alt drag a block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EdgeScroll {
    pub dir: i8,
    pub due: f64,
    pub block: bool,
}
