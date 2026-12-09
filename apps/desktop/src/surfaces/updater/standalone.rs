//! Installs the updater feature's window-owned manual dialog in the standalone kernel.

use highstate_feature_updater::standalone_dialog::{OVERLAY_ID, Presentation, StandaloneDialog, StandaloneHost};
use highstate_kernel::{Feature, KernelBuilder, OverlayEffect, OverlayEvent, OverlayRegistration, Slot};
use rune::Tx;

use crate::App;

static PRESENTATION: Slot<Presentation> = Slot::new();

thread_local! {
    static SHARED: StandaloneDialog = StandaloneDialog::new(
        |language, key, fallback| crate::plugin_host::sources::builtin_message("updater", language, key)
            .unwrap_or(fallback)
            .to_owned(),
        crate::storage::wake_all,
    );
}

impl StandaloneHost for App {
    fn update_dialog_window(&self) -> &str {
        &self.window.id
    }

    fn set_update_prompt(&mut self, presentation: Presentation) {
        *self.kernel.slots.get_mut(&PRESENTATION) = presentation;
    }

    fn close_update_overlay(&mut self, tx: Option<&mut Tx>) {
        let effects = self.kernel.step_overlay(OverlayEvent::Close(OVERLAY_ID));
        if let Some(tx) = tx {
            // Escape already popped the entry and applied its effects before it
            // invoked dismiss. A button closes the entry here and restores focus.
            for effect in effects {
                if let OverlayEffect::Dismissed { restore_focus: Some(focus), .. } = effect {
                    tx.focus(focus, tx.focus_visible());
                }
            }
        }
    }
}

pub(super) fn can_check() -> bool {
    SHARED.with(StandaloneDialog::can_check)
}

pub(crate) fn check(s: &mut App, tx: &mut Tx) {
    if super::manual_check_available(s) {
        SHARED.with(|dialog| dialog.check(s, tx.focused().map(str::to_owned)));
    }
}

fn dismiss(s: &mut App, tx: &mut Tx) {
    SHARED.with(|dialog| dialog.dismiss(s, tx));
}

fn confirm(s: &mut App, tx: &mut Tx) {
    SHARED.with(|dialog| dialog.confirm(s, tx));
}

pub(crate) fn window_closed(s: &mut App) {
    SHARED.with(|dialog| dialog.window_closed(s));
}

pub(crate) struct UpdateDialog;

impl Feature<App> for UpdateDialog {
    fn id(&self) -> &'static str { "feature.standalone-update-dialog" }

    fn register(&self, builder: &mut KernelBuilder<App>) {
        builder.register_slot(&PRESENTATION);
        builder.register_overlay(
            OverlayRegistration::<App>::new(OVERLAY_ID)
                .with_render(crate::overlays::layer::DIALOG, |s, cx| {
                    let p = crate::palette::pal(s.dark(cx));
                    let win = crate::widgets::dialog_window(cx, *s.zoom);
                    SHARED.with(|dialog| dialog.view(s.kernel.slots.get(&PRESENTATION), p, win, dismiss, confirm))
                })
                .with_dismiss(dismiss),
        );
        builder.schedule(crate::tick::stage::PERSIST_FLUSH, "updater.standalone-dialog", |s, _, tx| {
            SHARED.with(|dialog| dialog.poll(s, tx))
        }).after("updater.poll_owed");
        builder.add_close("updater.standalone-dialog", window_closed);
    }
}
