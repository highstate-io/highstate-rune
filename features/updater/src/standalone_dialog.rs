//! Standalone update prompts stay with the window that requested them.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver, Sender};

use highstate_kernel::AppOverlays;
use highstate_i18n::t;
use highstate_ui::palette::{Pal, kit};
use highstate_ui::widgets::{self, BODY, BODY_MED, DialogSize, Fit, button, sized_modal};
use rune::{El, Tx, col, row, spacer, text};
use rune_kit::ButtonVariant;

use super::{InstallReply, UpdaterHost, check_native, install_confirmed_native, recheck_native};
use super::machine::{CheckResult, HandoffBlocked, Offer, View};

pub const OVERLAY_ID: &str = "dialog.standalone_update";
const DISMISS_KEY: &str = "update-dismiss";

pub trait StandaloneHost: UpdaterHost + AppOverlays {
    fn update_dialog_window(&self) -> &str;
    fn set_update_prompt(&mut self, presentation: Presentation);
}

struct Operation {
    window: String,
    token: Rc<()>,
    return_focus: Option<String>,
}

#[derive(Default)]
enum State {
    #[default]
    Idle,
    Checking(Operation),
    Confirming(Operation, Offer),
    Rechecking(Operation, Offer),
    Installing(Operation),
    InstallingDetached(Rc<()>),
    ShowingResult(Operation),
}

impl State {
    fn operation(&self) -> Option<&Operation> {
        match self {
            Self::Idle | Self::InstallingDetached(_) => None,
            Self::Checking(op) | Self::Confirming(op, _) | Self::Rechecking(op, _)
            | Self::Installing(op) | Self::ShowingResult(op) => Some(op),
        }
    }

    fn token(&self) -> Option<&Rc<()>> {
        match self {
            Self::InstallingDetached(token) => Some(token),
            state => state.operation().map(|op| &op.token),
        }
    }
}

enum Event {
    Check(Operation),
    Checked(CheckResult),
    Confirm,
    Rechecked(CheckResult),
    Dismiss,
    WindowClosed,
    HandoffBlocked(HandoffBlocked),
    Installed(Option<String>),
}

enum Prompt {
    Error(Option<String>),
    UpToDate,
    Installed(String),
    Confirm(Offer),
}

/// Presentation owned and tracked by the host window.
#[derive(Default)]
pub struct Presentation(Option<Prompt>);

enum Effect {
    Check(Rc<()>),
    Open { focus: Option<String>, prompt: Prompt },
    Close,
    Recheck { token: Rc<()>, offer: Offer },
    Install { token: Rc<()>, offer: Offer },
    NotifyFailure(String),
}

fn step(state: &mut State, event: Event) -> Option<Effect> {
    let (next, effect) = match (std::mem::take(state), event) {
        (State::Idle, Event::Check(op)) => {
            let effect = Effect::Check(Rc::clone(&op.token));
            (State::Checking(op), Some(effect))
        }
        (State::Checking(_), Event::Checked(CheckResult::Status(View::Installing(_)))) => (State::Idle, None),
        (State::Checking(op), Event::Checked(result))
        | (State::Installing(op), Event::HandoffBlocked(HandoffBlocked::OfferChanged(result))) => show(op, result),
        (State::Confirming(op, offer), Event::Confirm) => {
            let effect = Effect::Recheck { token: Rc::clone(&op.token), offer: offer.clone() };
            (State::Rechecking(op, offer), Some(effect))
        }
        (State::Rechecking(op, offer), Event::Rechecked(CheckResult::Offer(actual))) if offer == actual => {
            let effect = Effect::Install { token: Rc::clone(&op.token), offer };
            (State::Installing(op), Some(effect))
        }
        (State::Rechecking(op, _), Event::Rechecked(result)) => show(op, result),
        (State::Installing(op), Event::HandoffBlocked(HandoffBlocked::Refreshing)) => {
            let effect = Effect::Check(Rc::clone(&op.token));
            (State::Checking(op), Some(effect))
        }
        (State::Installing(op), Event::Installed(Some(error))) => {
            let effect = Effect::Open { focus: op.return_focus.clone(), prompt: Prompt::Error(Some(error)) };
            (State::ShowingResult(op), Some(effect))
        }
        (State::Confirming(..) | State::ShowingResult(..), Event::Dismiss | Event::WindowClosed) => {
            (State::Idle, Some(Effect::Close))
        }
        (State::Installing(op), Event::WindowClosed) => (State::InstallingDetached(op.token), None),
        (State::InstallingDetached(_), Event::Installed(Some(error))) => (State::Idle, Some(Effect::NotifyFailure(error))),
        (State::Installing(_) | State::InstallingDetached(_), Event::Installed(None))
        | (State::InstallingDetached(_), Event::HandoffBlocked(_))
        | (State::Checking(_) | State::Rechecking(..), Event::WindowClosed) => (State::Idle, None),
        (current, _) => (current, None),
    };
    *state = next;
    effect
}

fn confirmation(op: Operation, offer: Offer) -> (State, Prompt) {
    (State::Confirming(op, offer.clone()), Prompt::Confirm(offer))
}

fn show(op: Operation, result: CheckResult) -> (State, Option<Effect>) {
    let focus = op.return_focus.clone();
    let (state, prompt) = match result {
        CheckResult::Offer(offer) => confirmation(op, offer),
        CheckResult::Status(View::Installed(version)) => (State::ShowingResult(op), Prompt::Installed(version)),
        CheckResult::Status(View::UpToDate) => (State::ShowingResult(op), Prompt::UpToDate),
        CheckResult::Status(View::Error(error)) => (State::ShowingResult(op), Prompt::Error(Some(error))),
        _ => (State::ShowingResult(op), Prompt::Error(None)),
    };
    (state, Some(Effect::Open { focus, prompt }))
}

/// One manual-update flow per application; only its initiating window presents prompts.
pub struct StandaloneDialog {
    state: RefCell<State>,
    send: Sender<(Rc<()>, Event)>,
    receive: Receiver<(Rc<()>, Event)>,
    wake: fn(),
}

impl StandaloneDialog {
    pub fn new(wake: fn()) -> Self {
        let (send, receive) = mpsc::channel();
        Self { state: RefCell::new(State::Idle), send, receive, wake }
    }

    pub fn can_check(&self) -> bool {
        matches!(*self.state.borrow(), State::Idle)
    }

    pub fn check(&self, host: &mut dyn StandaloneHost, return_focus: Option<String>) {
        let window = host.update_dialog_window().to_owned();
        self.advance(host, Event::Check(Operation { window, token: Rc::new(()), return_focus }), None);
    }

    fn is_owner(&self, host: &dyn StandaloneHost) -> bool {
        self.state.borrow().operation().is_some_and(|op| op.window == host.update_dialog_window())
    }

    pub fn poll(&self, host: &mut dyn StandaloneHost, tx: &mut Tx) -> bool {
        if self.state.borrow().operation().is_some() && !self.is_owner(host) {
            return false;
        }
        let mut changed = false;
        while let Ok((token, event)) = self.receive.try_recv() {
            if self.state.borrow().token().is_some_and(|current| Rc::ptr_eq(current, &token)) {
                changed |= self.advance(host, event, Some(tx));
            }
        }
        changed
    }

    pub fn confirm(&self, host: &mut dyn StandaloneHost, tx: &mut Tx) {
        if self.is_owner(host) {
            self.advance(host, Event::Confirm, Some(tx));
        }
    }

    pub fn dismiss(&self, host: &mut dyn StandaloneHost, tx: &mut Tx) {
        if self.is_owner(host) {
            self.advance(host, Event::Dismiss, Some(tx));
        }
    }

    pub fn window_closed(&self, host: &mut dyn StandaloneHost) {
        if self.is_owner(host) {
            self.advance(host, Event::WindowClosed, None);
        }
    }

    fn advance(&self, host: &mut dyn StandaloneHost, event: Event, tx: Option<&mut Tx>) -> bool {
        let was_available = self.can_check();
        let effect = step(&mut self.state.borrow_mut(), event);
        if self.can_check() != was_available {
            (self.wake)();
        }
        let Some(effect) = effect else { return false };
        match effect {
            Effect::Check(token) => {
                let (send, wake) = (self.send.clone(), self.wake);
                check_native(host, move |result| reply(&send, wake, token, Event::Checked(result)));
                false
            }
            Effect::Recheck { token, offer } => {
                close_prompt(host, tx);
                let (send, wake) = (self.send.clone(), self.wake);
                recheck_native(host, &offer, move |result| reply(&send, wake, token, Event::Rechecked(result)));
                true
            }
            Effect::Install { token, offer } => {
                let (send, wake) = (self.send.clone(), self.wake);
                install_confirmed_native(host, offer, move |outcome| {
                    let event = match outcome {
                        InstallReply::Finished(error) => Event::Installed(error),
                        InstallReply::Blocked(why) => Event::HandoffBlocked(why),
                    };
                    reply(&send, wake, token, event);
                });
                false
            }
            Effect::Open { focus, prompt } => {
                host.set_update_prompt(Presentation(Some(prompt)));
                host.on_overlay_opened(OVERLAY_ID, focus);
                // A stale confirmation may be replaced before the old buttons
                // leave the view. Move focus off the action that just changed.
                if let Some(tx) = tx {
                    tx.focus(DISMISS_KEY, tx.focus_visible());
                }
                true
            }
            Effect::Close => {
                close_prompt(host, tx);
                true
            }
            Effect::NotifyFailure(error) => {
                host.toast_fail(t!("rune.updater.dialog.error.title").to_owned(), error);
                true
            }
        }
    }

    pub fn view<S: StandaloneHost + 'static>(
        &self, presentation: &Presentation, p: &Pal, win: [f32; 2],
        dismiss: fn(&mut S, &mut Tx), confirm: fn(&mut S, &mut Tx),
    ) -> Vec<El> {
        let Some(prompt) = &presentation.0 else { return Vec::new() };
        let (title, body, primary) = match prompt {
            Prompt::Error(error) => (
                t!("rune.updater.dialog.error.title"),
                error.clone().unwrap_or_else(|| t!("rune.updater.dialog.error.message").to_owned()),
                None,
            ),
            Prompt::UpToDate => (
                t!("rune.updater.dialog.upToDate.title"),
                t!("rune.updater.dialog.upToDate.message").to_owned(),
                None,
            ),
            Prompt::Installed(version) => (
                t!("rune.updater.dialog.installed.title"),
                t!("rune.updater.dialog.installed.message", version = sanitize_version(version)),
                None,
            ),
            Prompt::Confirm(Offer::Restart(artifact)) => (
                t!("rune.updater.dialog.ready.title"),
                t!("rune.updater.dialog.ready.message", version = sanitize_version(&artifact.version)),
                Some(t!("rune.updater.dialog.restart")),
            ),
            Prompt::Confirm(Offer::Download { artifact, .. }) => (
                t!("rune.updater.dialog.available.title"),
                t!("rune.updater.dialog.available.message", version = sanitize_version(&artifact.version)),
                Some(t!("rune.updater.dialog.download")),
            ),
        };
        let cancel = if primary.is_some() {
            t!("rune.updater.dialog.later")
        } else {
            t!("common.close")
        };
        let footer = row().gap(8.0).child(spacer()).child(
            button(cancel, if primary.is_some() { ButtonVariant::Ghost } else { ButtonVariant::Contrast })
                .on_press_tx(dismiss).build(kit(p)).key(DISMISS_KEY),
        ).children(primary.map(|label| button(label, ButtonVariant::Contrast)
            .on_press_tx(confirm).build(kit(p)).key("update-confirm")));
        let card = widgets::overlay(p, col()).key(OVERLAY_ID).role("alertdialog").label(title)
            .fill(p.layer1).radius(12.0).padding(16.0).gap(16.0)
            .modal_tx(false, dismiss)
            .child(text(title).font(BODY_MED).color(p.text).wrap())
            .child(text(body).font(BODY).color(p.muted).wrap())
            .child(footer);
        sized_modal(OVERLAY_ID, p, DialogSize::Normal, Fit::Content, win, card)
    }
}

fn close_prompt(host: &mut dyn StandaloneHost, tx: Option<&mut Tx>) {
    host.set_update_prompt(Presentation::default());
    if let Some(tx) = tx {
        host.on_overlay_closed_with_tx(OVERLAY_ID, tx);
    } else {
        host.on_overlay_closed(OVERLAY_ID);
    }
}

fn reply(send: &Sender<(Rc<()>, Event)>, wake: fn(), token: Rc<()>, event: Event) {
    if send.send((token, event)).is_ok() {
        wake();
    }
}

fn sanitize_version(version: &str) -> String {
    version.trim().chars().filter(|c| !c.is_control()).take(64).collect()
}
