//! Installs the updater feature's shared manual dialog in the standalone kernel.

use std::rc::Rc;

use highstate_feature_updater::standalone_dialog::StandaloneDialog;
use highstate_kernel::{Feature, KernelBuilder, Slot};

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

pub(crate) fn check(s: &mut App) {
    if super::manual_check_available(s) {
        s.kernel.slots.get(&DIALOG).clone().check(s);
    }
}

pub(crate) struct UpdateDialog;

impl Feature<App> for UpdateDialog {
    fn id(&self) -> &'static str { "feature.standalone-update-dialog" }

    fn register(&self, builder: &mut KernelBuilder<App>) {
        builder.register_slot_with(&DIALOG, SHARED.with(Rc::clone));
        builder.schedule(crate::tick::stage::PERSIST_FLUSH, "updater.standalone-dialog", |s, _, _| {
            s.kernel.slots.get(&DIALOG).clone().poll(s);
            false
        }).after("updater.poll_owed");
    }
}
