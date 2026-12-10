//! Tracks each window's restore frame, show state, and display across placement polls, close,
//! and quit. While restored, save the current frame; while maximized, use the system's restore
//! frame; while full screen, keep the frame from before entry. At launch, `fit` adapts the saved
//! frame to the available displays.

use rune::{Display, WindowPlacement};

use super::store::Frame;

/// Default window size in points when no saved size is available.
const DEFAULT_SIZE: (f32, f32) = (1280.0, 800.0);

/// The window's restored top-left position and content size, both in desktop pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Normal {
    pub position: Option<(i32, i32)>,
    pub size: (u32, u32),
}

/// How a window is shown, beside the frame it restores to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Restored,
    Maximized,
    /// Full screen; leaving it returns to maximized or restored.
    FullScreen { maximized: bool },
}

/// Where a window is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    /// Opened as `mode` at `normal` (what it was saved with; none for a new window), not read yet.
    Opening { mode: Mode, normal: Option<Normal>, display: Option<[i32; 4]> },
    /// Read: shown as `mode` on `display`, restoring to `normal`.
    Placed { mode: Mode, normal: Normal, display: Option<[i32; 4]> },
}

impl Default for Placement {
    fn default() -> Self {
        Placement::Opening { mode: Mode::Restored, normal: None, display: None }
    }
}

pub(super) enum Observation {
    Full(WindowPlacement),
    #[cfg(not(target_arch = "wasm32"))]
    Geometry(rune::WindowGeometry),
    IgnoreMinimized,
    Unavailable,
}

impl From<Option<WindowPlacement>> for Observation {
    fn from(placement: Option<WindowPlacement>) -> Self {
        match placement {
            Some(p) if p.minimized => Self::IgnoreMinimized,
            Some(p) => Self::Full(p),
            None => Self::Unavailable,
        }
    }
}

impl Placement {
    /// A window opening at `frame` (`fit`'s), or where the system puts a new one.
    pub(super) fn opening(frame: Option<&Frame>, mode: crate::launch::Mode) -> Placement {
        let Some(f) = frame else { return Placement::default() };
        let position = f.x.zip(f.y);
        let keep_size = mode == crate::launch::Mode::Standalone && f.width > 0 && f.height > 0;
        let normal = (position.is_some() || keep_size).then_some(Normal { position, size: (f.width, f.height) });
        let mode = match (f.full_screen, f.maximized) {
            (true, maximized) => Mode::FullScreen { maximized },
            (false, true) => Mode::Maximized,
            (false, false) => Mode::Restored,
        };
        Placement::Opening { mode, normal, display: f.display }
    }

    /// The window was read at `p`. A minimized window changes nothing: it opens again as it
    /// was shown before. Returns the frame to save, unless it's minimized.
    pub(super) fn step(self, sample: Observation) -> (Placement, Option<Frame>) {
        let (was, before, _previous_display) = match self {
            Placement::Opening { mode, normal, display } => (mode, normal, display),
            Placement::Placed { mode, normal, display } => (mode, Some(normal), display),
        };
        let (current, restore, display, maximized, full_screen) = match sample {
            Observation::Full(p) => (
                Normal { position: Some(p.position), size: p.content_size },
                p.restore.map(|(position, size)| Normal { position: Some(position), size }),
                p.display.map(|((x, y), (w, h))| [x, y, w as i32, h as i32]),
                p.maximized,
                p.full_screen,
            ),
            #[cfg(not(target_arch = "wasm32"))]
            Observation::Geometry(p) if p.physical_size.0 > 0 && p.physical_size.1 > 0 => (
                Normal { position: before.and_then(|normal| normal.position), size: p.physical_size },
                None,
                _previous_display,
                p.maximized,
                p.full_screen,
            ),
            _ => return (self, None),
        };
        let (mode, normal) = match (full_screen, maximized) {
            // Full screen hides the frame it came from: keep the one from before it.
            (true, _) => (Mode::FullScreen { maximized: was_maximized(was) }, before.or(restore).unwrap_or(current)),
            // The system's record follows the window across displays; ours only as a fallback.
            (false, true) => (Mode::Maximized, restore.or(before).unwrap_or(current)),
            // For restored and snapped windows, save the current bounds.
            (false, false) => (Mode::Restored, current),
        };
        let next = Placement::Placed { mode, normal, display };
        (next, Some(next.frame()))
    }

    fn frame(self) -> Frame {
        let Placement::Placed { mode, normal, display } = self else { return Frame::default() };
        Frame {
            x: normal.position.map(|p| p.0),
            y: normal.position.map(|p| p.1),
            width: normal.size.0,
            height: normal.size.1,
            maximized: was_maximized(mode),
            full_screen: matches!(mode, Mode::FullScreen { .. }),
            display,
        }
    }
}

fn was_maximized(mode: Mode) -> bool {
    matches!(mode, Mode::Maximized | Mode::FullScreen { maximized: true })
}

/// When the compositor provided only size and display, place the standalone
/// window on that display without replacing its remembered normal size.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn fit_standalone(f: Frame, displays: &[Display]) -> Option<Frame> {
    if (f.maximized || f.full_screen) && f.x.zip(f.y).is_none()
        && let Some([x, y, w, h]) = f.display
        && let Some(display) = displays.iter().find(|display| {
            display.position == (x, y) && display.size == (w as u32, h as u32)
        })
    {
        let center = |origin: i32, display: u32, window: u32| {
            let start = i64::from(origin) + (i64::from(display) - i64::from(window)) / 2;
            start.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
        };
        return Some(Frame {
            x: Some(center(x, display.size.0, f.width)),
            y: Some(center(y, display.size.1, f.height)),
            ..f
        });
    }
    fit(f, displays)
}

/// Fits a saved window frame to the current displays.
/// A frame with no position keeps its size and lets the system choose its position.
/// A maximized or full-screen window reopens on its saved display if that display is present;
/// if its restored frame was left on another display, that frame is sized to fit and centered.
/// Otherwise, a frame that still fits stays in place. If it no longer fits, the window uses the
/// default size centered on the primary display, preserving maximized or full-screen mode.
pub fn fit(f: Frame, displays: &[Display]) -> Option<Frame> {
    let (Some(fx), Some(fy)) = (f.x, f.y) else { return Some(f) };
    let bounds = |d: &Display| [d.position.0, d.position.1, d.size.0 as i32, d.size.1 as i32];
    let within = |b: [i32; 4], slack: i32| {
        fx >= b[0] - slack && fy >= b[1] - slack && fx + f.width as i32 <= b[0] + b[2] + slack && fy + f.height as i32 <= b[1] + b[3] + slack
    };
    let target = (f.maximized || f.full_screen).then(|| f.display.and_then(|saved| displays.iter().find(|d| bounds(d) == saved))).flatten();
    if let Some(target) = target.filter(|d| !within(bounds(d), 0)) {
        let [x, y, w, h] = bounds(target);
        let (width, height) = (f.width.min(w as u32), f.height.min(h as u32));
        return Some(Frame { x: Some(x + (w - width as i32) / 2), y: Some(y + (h - height as i32) / 2), width, height, ..f });
    }
    // A frame may hang a little off its display (the shadow's width, a window dragged to an edge).
    if displays.iter().any(|d| within(bounds(d), 16)) {
        return Some(f);
    }
    let primary = displays.iter().find(|d| d.primary).or(displays.first())?;
    let (w, h) = default_size(primary);
    let x = primary.position.0 + (primary.size.0 as i32 - w as i32).max(0) / 2;
    let y = primary.position.1 + (primary.size.1 as i32 - h as i32).max(0) / 2;
    Some(Frame { x: Some(x), y: Some(y), width: w, height: h, display: Some(bounds(primary)), ..f })
}

/// Places a window with no saved frame using the default size (1280 × 800 points).
/// The window is centered horizontally on the primary display. On macOS it starts at the top,
/// where AppKit keeps it below the menu bar; elsewhere it is also centered vertically.
pub fn first(displays: &[Display]) -> Option<Frame> {
    let primary = displays.iter().find(|d| d.primary).or(displays.first())?;
    let (w, h) = default_size(primary);
    let x = primary.position.0 + (primary.size.0 as i32 - w as i32).max(0) / 2;
    let y = if cfg!(target_os = "macos") { primary.position.1 } else { primary.position.1 + (primary.size.1 as i32 - h as i32).max(0) / 2 };
    let display = [primary.position.0, primary.position.1, primary.size.0 as i32, primary.size.1 as i32];
    Some(Frame { x: Some(x), y: Some(y), width: w, height: h, display: Some(display), ..Frame::default() })
}

/// [`DEFAULT_SIZE`] in `d`'s pixels, no larger than `d`.
fn default_size(d: &Display) -> (u32, u32) {
    let px = |v: f32| (f64::from(v) * d.scale) as u32;
    (px(DEFAULT_SIZE.0).min(d.size.0), px(DEFAULT_SIZE.1).min(d.size.1))
}
