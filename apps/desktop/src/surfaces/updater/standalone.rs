//! The standalone update dialog owns a check until its final dialog or install completes.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver, Sender};

use highstate_feature_updater::dialog::{self, Kind};
use highstate_kernel::{Feature, KernelBuilder, Slot};

use super::StateView;
use crate::App;

enum State {
    Idle,
    Checking,
    Confirming,
    Installing,
    ShowingResult,
}

enum Event {
    Check,
    Checked(Option<StateView>),
    Confirmed,
    Closed,
    Installed(Option<String>),
}

enum Prompt {
    Error(Option<String>),
    UpToDate,
    Ready(String),
    Download(String),
}

enum Effect {
    Check,
    Show(Prompt),
    Install,
}

fn step(state: &mut State, event: Event) -> Option<Effect> {
    let (next, effect) = match (&*state, event) {
        (State::Idle, Event::Check) => (State::Checking, Some(Effect::Check)),
        (State::Checking, Event::Checked(view)) => {
            let (next, prompt) = match view {
                Some(view) if matches!(view.phase, "ready" | "installed") => {
                    (State::Confirming, Prompt::Ready(view.version.unwrap_or_default()))
                }
                Some(view) if view.phase == "download-required" => {
                    (State::Confirming, Prompt::Download(view.version.unwrap_or_default()))
                }
                Some(view) if view.phase == "up-to-date" => (State::ShowingResult, Prompt::UpToDate),
                view => (State::ShowingResult, Prompt::Error(view.and_then(|view| view.error))),
            };
            (next, Some(Effect::Show(prompt)))
        }
        (State::Confirming, Event::Confirmed) => (State::Installing, Some(Effect::Install)),
        (State::Installing, Event::Installed(Some(error))) => {
            (State::ShowingResult, Some(Effect::Show(Prompt::Error(Some(error)))))
        }
        (State::Confirming | State::ShowingResult, Event::Closed)
        | (State::Installing, Event::Installed(None)) => (State::Idle, None),
        _ => return None,
    };
    *state = next;
    effect
}

struct Dialog {
    state: State,
    send: Sender<Event>,
    receive: Receiver<Event>,
}

type SharedDialog = Rc<RefCell<Dialog>>;
static DIALOG: Slot<SharedDialog> = Slot::new();

thread_local! {
    // The native dialog and updater service are shared by all standalone windows.
    static SHARED: SharedDialog = {
        let (send, receive) = mpsc::channel();
        Rc::new(RefCell::new(Dialog { state: State::Idle, send, receive }))
    };
}

fn reply(send: &Sender<Event>, event: Event) {
    if send.send(event).is_ok() {
        crate::storage::wake_all();
    }
}

pub(crate) fn check(s: &mut App) {
    if super::manual_check_available() {
        advance(s, Event::Check);
    }
}

fn advance(s: &mut App, event: Event) {
    let (effect, send) = {
        let mut dialog = s.kernel.slots.get(&DIALOG).borrow_mut();
        let Some(effect) = step(&mut dialog.state, event) else { return };
        (effect, dialog.send.clone())
    };
    match effect {
        Effect::Check => highstate_feature_updater::check_with(s, move |view| reply(&send, Event::Checked(view))),
        Effect::Install => highstate_feature_updater::install_with(s, move |error| reply(&send, Event::Installed(error))),
        Effect::Show(prompt) => {
            let lang = highstate_i18n::locale().id().to_owned();
            let dialog_reply = send.clone();
            if let Err(error) = std::thread::Builder::new().name("highstate-update-dialog".into()).spawn(move || {
                reply(&dialog_reply, show(prompt, &lang));
            }) {
                eprintln!("updater: couldn't open its dialog: {error}");
                reply(&send, Event::Closed);
            }
        }
    }
}

fn show(prompt: Prompt, lang: &str) -> Event {
    let message = |key: &str, fallback: &str| {
        crate::plugin_host::sources::builtin_message("updater", lang, key).unwrap_or(fallback).to_owned()
    };
    let (title, body, primary) = match prompt {
        Prompt::Error(error) => {
            let title = message("dialog.checkFailed.title", "Update Error");
            let body = error.unwrap_or_else(|| message("dialog.checkFailed.message", "Update check failed."));
            dialog::alert(Kind::Error, &title, &body);
            return Event::Closed;
        }
        Prompt::UpToDate => {
            let title = message("dialog.upToDate.title", "No Updates");
            let body = message("dialog.upToDate.message", "You're up to date.");
            dialog::alert(Kind::Info, &title, &body);
            return Event::Closed;
        }
        Prompt::Ready(version) => (
            message("dialog.ready.title", "Update Ready"),
            message("dialog.ready.message", "Update {{version}} downloaded. Restart now?")
                .replace("{{version}}", &super::sanitize_version(&version)),
            message("dialog.restart", "Restart"),
        ),
        Prompt::Download(version) => (
            message("dialog.available.title", "Update Available"),
            message("dialog.available.message", "Highstate {{version}} is available to download.")
                .replace("{{version}}", &super::sanitize_version(&version)),
            message("action.download", "Download Highstate"),
        ),
    };
    if dialog::confirm(&title, &body, &primary, &message("dialog.later", "Later")) {
        Event::Confirmed
    } else {
        Event::Closed
    }
}

pub(crate) struct UpdateDialog;

impl Feature<App> for UpdateDialog {
    fn id(&self) -> &'static str { "feature.standalone-update-dialog" }

    fn register(&self, builder: &mut KernelBuilder<App>) {
        builder.register_slot_with(&DIALOG, SHARED.with(Rc::clone));
        builder.schedule(crate::tick::stage::PERSIST_FLUSH, "updater.standalone-dialog", |s, _, _| {
            let dialog = s.kernel.slots.get(&DIALOG).clone();
            loop {
                let event = dialog.borrow().receive.try_recv();
                let Ok(event) = event else { break };
                advance(s, event);
            }
            false
        }).after("updater.poll_owed");
    }
}
