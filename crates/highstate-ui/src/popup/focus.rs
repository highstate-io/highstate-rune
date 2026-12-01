//! Focus targets for drawn menus. A keyboard-opened menu focuses its active row when
//! possible; a pointer-opened menu starts on the surface. Trigger menus normally
//! return focus to their trigger. A context menu remembers the previously focused
//! element and leaves focus alone when an outside press dismisses it.

/// Input that opened the menu.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Modality {
    #[default]
    Pointer,
    Keyboard,
}

/// Opening modality and origin used to restore focus.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opened {
    pub modality: Modality,
    pub origin: Origin,
}

/// What the menu opened from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    /// A control's key: a dropdown.
    Trigger(String),
    /// A point (a context menu), and the element focused as it opened.
    Point { focused: Option<String> },
}

/// Why it closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// Escape or Tab.
    Keys,
    /// A press outside, or another menu taking its place.
    Outside,
    Picked,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Effect {
    /// Focus `key`, its ring showing when `ring`.
    Focus { key: String, ring: bool },
    /// Drop focus: the keys closed a context menu opened where nothing had focus.
    Blur,
}

/// What opening focuses, and whether its ring shows: the keyboard focuses the lit row, the
/// pointer the surface.
pub fn opening(opened: &Opened, surface: &str, lit: Option<String>) -> (String, bool) {
    match (opened.modality, lit) {
        (Modality::Keyboard, Some(key)) => (key, true),
        _ => (surface.to_owned(), false),
    }
}

/// Decide where focus returns after dismissal. On a context-menu pick, use a
/// focus ring if the user chose the item with the keyboard.
pub fn closing(opened: Opened, reason: Reason, keys: bool) -> Option<Effect> {
    let keyboard = opened.modality == Modality::Keyboard;
    match (opened.origin, reason) {
        (Origin::Trigger(key), Reason::Picked) => Some(Effect::Focus { key, ring: keyboard }),
        (Origin::Point { focused: Some(key) }, Reason::Picked) => Some(Effect::Focus { key, ring: keys }),
        (Origin::Point { focused: None }, Reason::Picked) => None,
        (Origin::Trigger(key), Reason::Keys) => Some(Effect::Focus { key, ring: keyboard }),
        (Origin::Trigger(key), Reason::Outside) => Some(Effect::Focus { key, ring: false }),
        (Origin::Point { focused: Some(key) }, Reason::Keys) => Some(Effect::Focus { key, ring: true }),
        // The press focused the scroll region it landed on, or nothing (`press_focuses_below`).
        (Origin::Point { .. }, Reason::Outside) => None,
        (Origin::Point { focused: None }, Reason::Keys) => Some(Effect::Blur),
    }
}
