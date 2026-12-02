//! Track the active composer card and requests to reveal its lines. A request expires
//! after [`TIMEOUT`] so a viewer opened later does not jump to a stale comment.

use rune::machine::{Attempt, Effects, Seq};

/// Time in seconds for a viewer to acknowledge a reveal request.
pub const TIMEOUT: f64 = 5.0;

/// File and comment to reveal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub file: String,
    pub id: String,
}

/// Pending reveal request and active composer card for one session.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Focus {
    #[default]
    Idle,
    /// Idle, with the card the composer marks opened.
    Active(Target),
    /// The view that shows `target` reveals it, until `due`.
    Pending { attempt: Attempt, due: f64, target: Target, active: Option<Target> },
}

pub enum Event {
    /// Request a reveal, or acknowledge the current request with `None`.
    Set(Option<Target>, f64),
    /// The user opened a comment from its card: reveal it and mark it active.
    Opened(Target, f64),
    Removed(Target),
    Reset,
    TimedOut { attempt: Attempt, now: f64 },
}

pub enum Effect {
    WakeAt(f64),
}

impl Focus {
    /// Comment awaiting reveal by its viewer.
    pub fn target(&self) -> Option<&Target> {
        match self {
            Focus::Pending { target, .. } => Some(target),
            _ => None,
        }
    }

    /// Comment whose composer card is active.
    pub fn active(&self) -> Option<&Target> {
        match self {
            Focus::Idle => None,
            Focus::Active(t) => Some(t),
            Focus::Pending { active, .. } => active.as_ref(),
        }
    }

    fn due(&self) -> Option<(Attempt, f64)> {
        match self {
            Focus::Pending { attempt, due, .. } => Some((*attempt, *due)),
            _ => None,
        }
    }

    /// When a pending request lapses, for the poll.
    pub fn deadline(&self) -> Option<(Attempt, f64)> {
        self.due()
    }
}

pub fn step(seq: &mut Seq, f: &mut Focus, event: Event) -> Effects<Effect> {
    match event {
        Event::Set(None, _) => settle(f, f.active().cloned()),
        Event::Set(Some(target), now) => {
            if f.target() == Some(&target) {
                return Effects::none();
            }
            let active = f.active().cloned();
            request(seq, f, target, active, now)
        }
        Event::Opened(target, now) => {
            if f.target() == Some(&target) {
                if let Focus::Pending { active, .. } = f {
                    *active = Some(target);
                }
                return Effects::none();
            }
            request(seq, f, target.clone(), Some(target), now)
        }
        Event::Removed(target) => {
            if f.target() != Some(&target) {
                return Effects::none();
            }
            settle(f, f.active().cloned())
        }
        Event::Reset => settle(f, None),
        Event::TimedOut { attempt, now } => {
            if !f.due().is_some_and(|(a, due)| a == attempt && now + 1e-3 >= due) {
                return Effects::none();
            }
            settle(f, f.active().cloned())
        }
    }
}

fn request(seq: &mut Seq, f: &mut Focus, target: Target, active: Option<Target>, now: f64) -> Effects<Effect> {
    let due = now + TIMEOUT;
    *f = Focus::Pending { attempt: seq.next(), due, target, active };
    Effects::one(Effect::WakeAt(due))
}

fn settle(f: &mut Focus, active: Option<Target>) -> Effects<Effect> {
    *f = active.map_or(Focus::Idle, Focus::Active);
    Effects::none()
}
