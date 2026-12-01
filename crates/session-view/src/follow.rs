//! Tracks what stays in place when a session timeline changes.
//!
//! - `Following` keeps the newest content at the bottom with `stick_bottom`.
//! - `Detached` preserves the reader's position away from the end.
//! - `Anchored` holds a disclosure element on screen across a layout change with `Tx::keep_on_screen`.
//!
//! Away from the end, `far` enables Jump to latest when the reader is more than a viewport from
//! the bottom. Rune handles scrolling and momentum; the viewport reports [`Event::AtEnd`] and
//! [`Event::Far`]. For a disclosure, [`step`] returns the anchoring effect to apply.

/// Where a session's timeline holds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Follow {
    #[default]
    Following,
    Detached { far: bool },
    /// `key`: the element held where it shows.
    Anchored { key: String, far: bool },
}

#[derive(Clone, Copy, Debug)]
pub enum Event<'a> {
    /// The viewport shows its end, or stopped showing it.
    AtEnd(bool),
    /// The viewport stands more than a screen up from its end, or came back within one.
    Far(bool),
    /// A disclosure opens (`opening`) or shuts: `row`, the opened row, and `header`, the
    /// pressed header.
    Disclosure { opening: bool, row: &'a str, header: &'a str },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Hold this element where it shows across the commit (`Tx::keep_on_screen`).
    Keep(String),
}

impl Follow {
    pub fn following(&self) -> bool {
        matches!(self, Follow::Following)
    }

    /// Whether Jump to latest shows.
    pub fn far(&self) -> bool {
        matches!(self, Follow::Detached { far: true } | Follow::Anchored { far: true, .. })
    }
}

/// Returns the next follow state and any anchoring effect. Reaching the end resumes following;
/// leaving it detaches. A far-from-bottom report also detaches, even if it arrives before the
/// at-end report.
///
/// While following, the bottom stays fixed across disclosure changes. Away from the end,
/// opening holds the row's top in place; closing holds the pressed header, including a sticky
/// header.
pub fn step(state: Follow, event: Event) -> (Follow, Option<Effect>) {
    match (state, event) {
        (_, Event::AtEnd(true)) => (Follow::Following, None),
        (Follow::Following, Event::AtEnd(false)) => (Follow::Detached { far: false }, None),
        (state, Event::AtEnd(false)) => (state, None),
        (Follow::Following, Event::Far(false)) => (Follow::Following, None),
        (Follow::Following, Event::Far(true)) => (Follow::Detached { far: true }, None),
        (Follow::Detached { .. }, Event::Far(far)) => (Follow::Detached { far }, None),
        (Follow::Anchored { key, .. }, Event::Far(far)) => (Follow::Anchored { key, far }, None),
        (Follow::Following, Event::Disclosure { .. }) => (Follow::Following, None),
        (state, Event::Disclosure { opening, row, header }) => {
            let key = if opening { row } else { header }.to_owned();
            (Follow::Anchored { key: key.clone(), far: state.far() }, Some(Effect::Keep(key)))
        }
    }
}
