//! Standalone update prompts stay with the window that requested them.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver, Sender};

use highstate_kernel::AppOverlays;
use highstate_ui::palette::{Pal, kit};
use highstate_ui::widgets::{self, BODY, BODY_MED, DialogSize, Fit, button, sized_modal};
use rune::{El, Tx, col, row, spacer, text};
use rune_kit::ButtonVariant;

use super::{InstallOutcome, UpdaterHost, check_native, install_native, machine::View};

pub const OVERLAY_ID: &str = "dialog.standalone_update";
const DISMISS_KEY: &str = "update-dismiss";

pub trait StandaloneHost: UpdaterHost + AppOverlays {
    fn update_dialog_window(&self) -> &str;
    fn set_update_prompt(&mut self, presentation: Presentation);
    fn close_update_overlay(&mut self, tx: Option<&mut Tx>);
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
    Installing(Operation),
    InstallingDetached(Rc<()>),
    ShowingResult(Operation),
}

impl State {
    fn operation(&self) -> Option<&Operation> {
        match self {
            Self::Idle | Self::InstallingDetached(_) => None,
            Self::Checking(op) | Self::Confirming(op, _) | Self::Installing(op) | Self::ShowingResult(op) => Some(op),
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
    Checked(View),
    Confirm,
    Dismiss,
    WindowClosed,
    Installed(Result<InstallOutcome, String>),
}

enum Prompt {
    Error(Option<String>),
    UpToDate,
    Installed(String),
    Confirm(Offer),
}

#[derive(Clone)]
pub(super) enum Offer {
    Restart(String),
    Download(String),
}

impl Offer {
    pub(super) fn matches(&self, view: &View) -> bool {
        match (self, view) {
            (Self::Restart(shown), View::Ready(current))
            | (Self::Download(shown), View::DownloadRequired(current)) => shown == current,
            _ => false,
        }
    }
}

/// Presentation owned and tracked by the host window.
#[derive(Default)]
pub struct Presentation(Option<Prompt>);

enum Effect {
    Check(Rc<()>),
    Open { focus: Option<String>, prompt: Prompt },
    Close,
    Install { token: Rc<()>, offer: Offer },
    NotifyFailure(String),
}

fn step(state: &mut State, event: Event) -> Option<Effect> {
    let (next, effect) = match (std::mem::take(state), event) {
        (State::Idle, Event::Check(op)) => {
            let effect = Effect::Check(Rc::clone(&op.token));
            (State::Checking(op), Some(effect))
        }
        (State::Checking(_), Event::Checked(View::Installing(_))) => (State::Idle, None),
        (State::Checking(op), Event::Checked(view))
        | (State::Installing(op), Event::Installed(Ok(InstallOutcome::OfferChanged(view)))) => {
            let focus = op.return_focus.clone();
            let (next, prompt) = match view {
                View::Ready(version) => confirmation(op, Offer::Restart(version)),
                View::Installed(version) => (State::ShowingResult(op), Prompt::Installed(version)),
                View::DownloadRequired(version) => confirmation(op, Offer::Download(version)),
                View::UpToDate => (State::ShowingResult(op), Prompt::UpToDate),
                View::Error(error) => (State::ShowingResult(op), Prompt::Error(Some(error))),
                View::Starting => (State::ShowingResult(op), Prompt::Error(Some(super::NO_UPDATER.into()))),
                View::Disabled | View::Idle | View::Checking | View::Downloading(_) | View::Installing(_) =>
                    (State::ShowingResult(op), Prompt::Error(None)),
            };
            (next, Some(Effect::Open { focus, prompt }))
        }
        (State::Confirming(op, offer), Event::Confirm) => {
            let effect = Effect::Install { token: Rc::clone(&op.token), offer };
            (State::Installing(op), Some(effect))
        }
        (State::Installing(op), Event::Installed(Err(error))) => {
            let effect = Effect::Open { focus: op.return_focus.clone(), prompt: Prompt::Error(Some(error)) };
            (State::ShowingResult(op), Some(effect))
        }
        (State::Confirming(..) | State::ShowingResult(..), Event::Dismiss | Event::WindowClosed) => {
            (State::Idle, Some(Effect::Close))
        }
        (State::Installing(op), Event::WindowClosed) => (State::InstallingDetached(op.token), None),
        (State::InstallingDetached(_), Event::Installed(Err(error))) => (State::Idle, Some(Effect::NotifyFailure(error))),
        (State::InstallingDetached(_), Event::Installed(Ok(_)))
        | (State::Installing(_), Event::Installed(Ok(InstallOutcome::HandedOff)))
        | (State::Checking(_), Event::WindowClosed) => (State::Idle, None),
        (current, _) => (current, None),
    };
    *state = next;
    effect
}

fn confirmation(op: Operation, offer: Offer) -> (State, Prompt) {
    (State::Confirming(op, offer.clone()), Prompt::Confirm(offer))
}

type Localize = fn(language: &str, key: &str, fallback: &str) -> String;

/// One manual-update flow per application; only its initiating window presents prompts.
pub struct StandaloneDialog {
    state: RefCell<State>,
    send: Sender<(Rc<()>, Event)>,
    receive: Receiver<(Rc<()>, Event)>,
    localize: Localize,
    wake: fn(),
}

impl StandaloneDialog {
    pub fn new(localize: Localize, wake: fn()) -> Self {
        let (send, receive) = mpsc::channel();
        Self { state: RefCell::new(State::Idle), send, receive, localize, wake }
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
                check_native(host, move |view| reply(&send, wake, token, Event::Checked(view.unwrap_or(View::Idle))));
                false
            }
            Effect::Install { token, offer } => {
                host.set_update_prompt(Presentation::default());
                host.close_update_overlay(tx);
                let (send, wake) = (self.send.clone(), self.wake);
                install_native(host, Some(&offer), move |result| reply(&send, wake, token, Event::Installed(result)));
                true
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
                host.set_update_prompt(Presentation::default());
                host.close_update_overlay(tx);
                true
            }
            Effect::NotifyFailure(error) => {
                let title = (self.localize)(highstate_i18n::locale().id(), "dialog.checkFailed.title", "Update Error");
                host.toast_fail(title, error);
                true
            }
        }
    }

    pub fn view<S: StandaloneHost + 'static>(
        &self, presentation: &Presentation, p: &Pal, win: [f32; 2],
        dismiss: fn(&mut S, &mut Tx), confirm: fn(&mut S, &mut Tx),
    ) -> Vec<El> {
        let Some(prompt) = &presentation.0 else { return Vec::new() };
        let lang = highstate_i18n::locale().id();
        let msg = |key, fallback| (self.localize)(lang, key, fallback);
        let (title, body, primary) = match prompt {
            Prompt::Error(error) => (
                msg("dialog.checkFailed.title", "Update Error"),
                error.clone().unwrap_or_else(|| msg("dialog.checkFailed.message", "Update check failed.")),
                None,
            ),
            Prompt::UpToDate => (
                msg("dialog.upToDate.title", "No Updates"),
                msg("dialog.upToDate.message", "You're up to date."),
                None,
            ),
            Prompt::Installed(version) => (
                msg("section.title", "Updates"),
                msg("dialog.installed.message", "Version {{version}} is already installed. It will run the next time you open Highstate.")
                    .replace("{{version}}", &sanitize_version(version)),
                None,
            ),
            Prompt::Confirm(Offer::Restart(version)) => (
                msg("dialog.ready.title", "Update Ready"),
                msg("dialog.ready.message", "Update {{version}} downloaded. Restart now?")
                    .replace("{{version}}", &sanitize_version(version)),
                Some(msg("dialog.restart", "Restart")),
            ),
            Prompt::Confirm(Offer::Download(version)) => (
                msg("dialog.available.title", "Update Available"),
                msg("dialog.available.message", "Highstate {{version}} is available to download.")
                    .replace("{{version}}", &sanitize_version(version)),
                Some(msg("action.download", "Download Highstate")),
            ),
        };
        let cancel = if primary.is_some() {
            msg("dialog.later", "Later")
        } else {
            highstate_i18n::t!("common.close").to_owned()
        };
        let footer = row().gap(8.0).child(spacer()).child(
            button(cancel, if primary.is_some() { ButtonVariant::Ghost } else { ButtonVariant::Contrast })
                .on_press_tx(dismiss).build(kit(p)).key(DISMISS_KEY),
        ).children(primary.map(|label| button(label, ButtonVariant::Contrast)
            .on_press_tx(confirm).build(kit(p)).key("update-confirm")));
        let card = widgets::overlay(p, col()).key(OVERLAY_ID).role("alertdialog").label(title.clone())
            .fill(p.layer1).radius(12.0).padding(16.0).gap(16.0)
            .modal_tx(false, dismiss)
            .child(text(title).font(BODY_MED).color(p.text).wrap())
            .child(text(body).font(BODY).color(p.muted).wrap())
            .child(footer);
        sized_modal(OVERLAY_ID, p, DialogSize::Normal, Fit::Content, win, card)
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
