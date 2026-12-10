//! Do not let Rune cache a missing COM activator before install repair finishes.

use std::collections::VecDeque;
use std::sync::Mutex;

use rune_notify::Notification;

struct Toast {
    id: String,
    notification: Notification,
}

enum Delivery {
    WaitingForRegistration(VecDeque<Toast>),
    Ready,
}

enum Event<'a> {
    Post(Toast),
    Remove(&'a str),
    RegistrationSettled,
}

enum Effect<'a> {
    None,
    Post(Toast),
    Remove(&'a str),
    Flush(VecDeque<Toast>),
}

static DELIVERY: Mutex<Delivery> = Mutex::new(Delivery::WaitingForRegistration(VecDeque::new()));

fn step<'a>(state: &mut Delivery, event: Event<'a>) -> Effect<'a> {
    match (state, event) {
        (Delivery::WaitingForRegistration(queue), Event::Post(toast)) => {
            queue.retain(|pending| pending.id != toast.id);
            if queue.len() == super::CAP {
                queue.pop_front();
            }
            queue.push_back(toast);
            Effect::None
        }
        (Delivery::WaitingForRegistration(queue), Event::Remove(id)) => {
            queue.retain(|pending| pending.id != id);
            // Removing a toast from a previous run does not read the activator.
            Effect::Remove(id)
        }
        (state @ Delivery::WaitingForRegistration(_), Event::RegistrationSettled) => {
            let Delivery::WaitingForRegistration(queue) = std::mem::replace(state, Delivery::Ready) else {
                return Effect::None;
            };
            Effect::Flush(queue)
        }
        (Delivery::Ready, Event::Post(toast)) => Effect::Post(toast),
        (Delivery::Ready, Event::Remove(id)) => Effect::Remove(id),
        (Delivery::Ready, Event::RegistrationSettled) => Effect::None,
    }
}

fn dispatch(event: Event<'_>) {
    // Keep effects ordered across the registration worker and the window thread.
    let mut state = DELIVERY.lock().unwrap_or_else(|error| error.into_inner());
    match step(&mut state, event) {
        Effect::None => {}
        Effect::Post(toast) => { rune_notify::post(&toast.notification); }
        Effect::Remove(id) => rune_notify::remove(&[id]),
        Effect::Flush(queue) => {
            for toast in queue {
                rune_notify::post(&toast.notification);
            }
        }
    }
}

pub(super) fn post(id: &str, notification: Notification) {
    dispatch(Event::Post(Toast { id: id.to_owned(), notification }));
}

pub(super) fn remove(id: &str) {
    dispatch(Event::Remove(id));
}

pub(super) fn settled() {
    dispatch(Event::RegistrationSettled);
}
