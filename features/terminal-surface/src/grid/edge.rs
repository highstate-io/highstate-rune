//! Scroll direction and speed when a terminal text selection is dragged near an edge.

/// Distance from the text's top or bottom edge, in points, at which a drag starts scrolling.
pub const EDGE: f32 = 30.0;
/// Lines scrolled per step.
pub const LINES: isize = 3;
/// Seconds between scroll steps.
pub const STEP_SECS: f64 = 0.05;

/// -1 to scroll up into the scrollback, 1 down to newer lines, 0 not at all, for a pointer `y`
/// points below the text's top (negative above it) over text `height` tall: within [`EDGE`] of
/// an edge or past it, the top first.
pub fn edge_dir(y: f32, height: f32) -> i8 {
    if y < EDGE {
        return -1;
    }
    if y > height - EDGE {
        return 1;
    }
    0
}
