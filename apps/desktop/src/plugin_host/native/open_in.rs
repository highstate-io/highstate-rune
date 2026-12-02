//! `ui.openInButton` opens the path in the remembered app. Its chevron lists installed apps and
//! Copy path. The button is hidden when opening the path is unavailable.

use rune::El;
use rune_luau::NodeArgs;

use super::p;
use crate::plugin_host::icons::intern;

pub fn view(a: &mut NodeArgs) -> Result<El, String> {
    let key = intern(a.string("key").unwrap_or("open-in"));
    let path = a.string("path").unwrap_or_default().to_owned();
    crate::plugin_host::cx::with_app(|app| crate::open_in::button(app, &p(a), key, &path).unwrap_or_else(rune::el))
        .ok_or_else(|| "ui.openInButton draws only in a render".into())
}
