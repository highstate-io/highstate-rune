//! Installs the updater feature's window-owned manual dialog in the standalone kernel.

use std::rc::Rc;

use highstate_feature_updater::standalone_dialog::{OVERLAY_ID, StandaloneDialog, StandaloneHost};
use highstate_kernel::{Feature, KernelBuilder, OverlayRegistration, Slot};
use rune::Tx;

use crate::App;

static DIALOG: Slot<Rc<StandaloneDialog>> = Slot::new();

thread_local! {
    static SHARED: Rc<StandaloneDialog> = Rc::new(StandaloneDialog::new(
        |language, key, fallback| crate::plugin_host::sources::builtin_message("updater", language, key)
            .unwrap_or(fallback)
            .to_owned(),
        crate::storage::wake_all,
    ));
}

impl StandaloneHost for App {
    fn update_dialog_window(&self) -> &str {
        &self.window.id
    }
}

pub(crate) fn check(s: &mut App, tx: &mut Tx) {
    if super::manual_check_available(s) {
        s.kernel.slots.get(&DIALOG).clone().check(s, tx.focused().map(str::to_owned));
    }
}

fn dismiss(s: &mut App, _: &mut Tx) {
    s.kernel.slots.get(&DIALOG).clone().dismiss(s);
}

fn confirm(s: &mut App, _: &mut Tx) {
    s.kernel.slots.get(&DIALOG).clone().confirm(s);
}

pub(crate) fn window_closed(s: &mut App) {
    s.kernel.slots.get(&DIALOG).clone().window_closed(s);
}

pub(crate) struct UpdateDialog;

impl Feature<App> for UpdateDialog {
    fn id(&self) -> &'static str { "feature.standalone-update-dialog" }

    fn register(&self, builder: &mut KernelBuilder<App>) {
        builder.register_slot_with(&DIALOG, SHARED.with(Rc::clone));
        builder.register_overlay(
            OverlayRegistration::<App>::new(OVERLAY_ID)
                .with_render(crate::overlays::layer::DIALOG, |s, cx| {
                    let p = crate::palette::pal(s.dark(cx));
                    let win = crate::widgets::dialog_window(cx, *s.zoom);
                    s.kernel.slots.get(&DIALOG).view(s, p, win, dismiss, confirm)
                })
                .with_dismiss(dismiss),
        );
        builder.schedule(crate::tick::stage::PERSIST_FLUSH, "updater.standalone-dialog", |s, _, _| {
            s.kernel.slots.get(&DIALOG).clone().poll(s)
        }).after("updater.poll_owed");
        builder.add_close("updater.standalone-dialog", window_closed);
    }
}
