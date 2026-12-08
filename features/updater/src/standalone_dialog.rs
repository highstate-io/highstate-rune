//! Standalone's manual update check owns confirmation, installation, and the result dialog.

use std::cell::RefCell;
use std::sync::mpsc::{self, Receiver, Sender};

use super::dialog::{self, Kind};
use super::{StateView, UpdaterHost, check_with, install_with};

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

type Localize = fn(language: &str, key: &str, fallback: &str) -> String;

/// One manual-update dialog flow shared by an application's standalone windows.
/// Drive it on the app thread; native dialog replies arrive through the inbox.
pub struct StandaloneDialog {
    state: RefCell<State>,
    send: Sender<Event>,
    receive: Receiver<Event>,
    localize: Localize,
    wake: fn(),
}

impl StandaloneDialog {
    pub fn new(localize: Localize, wake: fn()) -> Self {
        let (send, receive) = mpsc::channel();
        Self { state: RefCell::new(State::Idle), send, receive, localize, wake }
    }

    pub fn check(&self, host: &mut dyn UpdaterHost) {
        self.advance(host, Event::Check);
    }

    pub fn poll(&self, host: &mut dyn UpdaterHost) {
        while let Ok(event) = self.receive.try_recv() {
            self.advance(host, event);
        }
    }

    fn advance(&self, host: &mut dyn UpdaterHost, event: Event) {
        let Some(effect) = step(&mut self.state.borrow_mut(), event) else { return };
        let wake = self.wake;
        let send = self.send.clone();
        match effect {
            Effect::Check => check_with(host, move |view| reply(&send, wake, Event::Checked(view))),
            Effect::Install => install_with(host, move |error| reply(&send, wake, Event::Installed(error))),
            Effect::Show(prompt) => {
                let lang = highstate_i18n::locale().id().to_owned();
                let localize = self.localize;
                if let Err(error) = std::thread::Builder::new().name("highstate-update-dialog".into()).spawn(move || {
                    reply(&send, wake, show(prompt, localize, &lang));
                }) {
                    eprintln!("updater: couldn't open its dialog: {error}");
                    reply(&self.send, wake, Event::Closed);
                }
            }
        }
    }
}

fn reply(send: &Sender<Event>, wake: fn(), event: Event) {
    if send.send(event).is_ok() {
        wake();
    }
}

fn sanitize_version(version: &str) -> String {
    version.trim().chars().filter(|c| !c.is_control()).take(64).collect()
}

fn show(prompt: Prompt, localize: Localize, lang: &str) -> Event {
    let message = |key: &str, fallback: &str| {
        localize(lang, key, fallback)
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
                .replace("{{version}}", &sanitize_version(&version)),
            message("dialog.restart", "Restart"),
        ),
        Prompt::Download(version) => (
            message("dialog.available.title", "Update Available"),
            message("dialog.available.message", "Highstate {{version}} is available to download.")
                .replace("{{version}}", &sanitize_version(&version)),
            message("action.download", "Download Highstate"),
        ),
    };
    if dialog::confirm(&title, &body, &primary, &message("dialog.later", "Later")) {
        Event::Confirmed
    } else {
        Event::Closed
    }
}
