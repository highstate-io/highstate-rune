//! Selection and dismissal state for the timeline Quote toolbar.
//!
//! A changed selection waits [`SETTLE`] without changing again before the toolbar reads it; the
//! wait keeps its attempt, so a timer for an earlier selection does nothing. An open toolbar
//! stays while a changed selection settles. Escape closes it for that selection, which stays
//! dismissed until the selection changes or clears. A selection being made with the pointer is
//! read once the pointer lets go.

use std::ops::Range;

use rune::machine::{Attempt, Effects, Seq};

/// Delay in seconds before reading a changed selection.
pub const SETTLE: f64 = 0.15;

/// Text keys and ranges identifying a selection.
pub type Ident = Vec<(String, Range<usize>)>;

/// Selection offered by the toolbar.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub session: String,
    pub text: String,
    pub truncated: bool,
    pub backward: bool,
}

/// Visibility of the toolbar for the current selection.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Phase {
    #[default]
    Idle,
    Shown(Offer),
    /// Escape closed the toolbar over `Ident`.
    Dismissed(Ident),
}

/// Pending read of a changed selection.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settle {
    pub attempt: Attempt,
    pub due: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Toolbar {
    pub phase: Phase,
    /// Defer reading a pointer selection until release.
    pub pressing: bool,
    pub settle: Option<Settle>,
}

pub enum Event<'a> {
    /// The selection changed, was cleared, or is still being dragged.
    Changed { cleared: bool, dragging: bool, now: f64 },
    /// Check whether the selection has settled.
    Due { now: f64 },
    /// The settled selection and its identity, used to keep a dismissed selection hidden.
    Read { offer: Option<Offer>, ident: &'a Ident },
    /// Dismiss the toolbar for this selection.
    Escape { ident: Option<Ident> },
    /// Clear the toolbar and pending selection read.
    Reset,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Effect {
    WakeAt(f64),
    /// Read the current selection.
    Read,
}

pub fn step(seq: &mut Seq, t: &mut Toolbar, event: Event<'_>) -> Effects<Effect> {
    match event {
        Event::Changed { cleared: true, .. } | Event::Reset => {
            // A cleared selection closes at once, even mid-press.
            let pressing = t.pressing && !matches!(event, Event::Reset);
            *t = Toolbar { phase: Phase::Idle, pressing, settle: None };
            Effects::none()
        }
        Event::Changed { dragging: true, .. } => {
            // A press that makes a new selection collapses the old one first, which ends a
            // dismissal too; the drag is read once released.
            *t = Toolbar { phase: Phase::Idle, pressing: true, settle: None };
            Effects::none()
        }
        Event::Changed { now, .. } => {
            let settle = Settle { attempt: seq.next(), due: now + SETTLE };
            t.pressing = false;
            t.settle = Some(settle);
            Effects::one(Effect::WakeAt(settle.due))
        }
        Event::Due { now } => match t.settle {
            Some(s) if !t.pressing && now + 1e-3 >= s.due => {
                t.settle = None;
                Effects::one(Effect::Read)
            }
            _ => Effects::none(),
        },
        Event::Read { offer, ident } => {
            if matches!(&t.phase, Phase::Dismissed(d) if d == ident) {
                return Effects::none();
            }
            t.phase = offer.map_or(Phase::Idle, Phase::Shown);
            Effects::none()
        }
        Event::Escape { ident } => {
            if !matches!(t.phase, Phase::Shown(_)) {
                return Effects::none();
            }
            t.settle = None;
            t.phase = ident.map_or(Phase::Idle, Phase::Dismissed);
            Effects::none()
        }
    }
}

pub use super::comment::Comment;
