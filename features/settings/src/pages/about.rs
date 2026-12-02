//! Highstate product information and third-party notices.

pub mod notices;

use highstate_i18n::t;
use rune::{Cursor, El, Link, LinkPaint, TextStyle, Tx, col, row, text};
use highstate_ui::focus::FocusExt;
use highstate_ui::palette::Pal;

pub use self::notices::{NoticesState, close as close_notices, dialog as notices_dialog};
use crate::host::SettingsHost;

const BODY: TextStyle = TextStyle::new(13.0, 440.0).lh(20.0);

fn copy_version(host: &mut dyn SettingsHost, value: &str, tx: &mut Tx) {
    tx.copy(value.to_owned());
    host.mark_copied("settings-about-version", tx);
}

pub fn view<H: SettingsHost + 'static>(s: &H, p: &Pal) -> El {
    let version = s.about_version();
    let label = t!("settings.about.version", version = version);
    let copied = s.is_copied("settings-about-version");
    let copy = label.clone();
    let version_button = row()
        .key("settings-about-version")
        .role("button")
        .label(if copied { t!("common.copied") } else { t!("ui.message.copy") })
        .help(if copied { t!("common.copied") } else { t!("ui.message.copy") })
        .help_above()
        .help_open(copied)
        .h(24.0)
        .my(-2.0)
        .px(6.0)
        .mx(-6.0)
        .radius(4.0)
        .center_y()
        .cursor(Cursor::Pointer)
        .hover_group_focus()
        .hover(p.layer2)
        // The ring follows the hover fill, which reaches past the label (`settings.css`, opencode#65215).
        .focus_default(p)
        .on_press_tx(move |s: &mut H, tx: &mut Tx| copy_version(s, &copy, tx))
        .child(text(label).font(BODY).color(p.muted).group_color(p.text));
    let link_hover = LinkPaint::new().color(p.text).underline(p.text);
    let site_words = "highstate.io";
    let site = text(site_words)
        .key("settings-about-site")
        .dir(rune::Direction::Ltr)
        .font(BODY)
        .color(p.faint)
        .link(Link::new(0..site_words.len(), "https://highstate.io").role("link").label(site_words).hover(link_hover))
        .on_link(|s: &mut H, url: &str, tx: &mut Tx| crate::open_external(s, url, tx));
    let notices_words = t!("settings.about.notices.title");
    let notices = text(notices_words)
        .key("settings-about-notices")
        .font(BODY)
        .color(p.muted)
        .link(Link::new(0..notices_words.len(), "notices").role("button").label(notices_words).hover(link_hover))
        .on_link(|s: &mut H, _: &str, tx: &mut Tx| notices::open(s, tx));
    let content = col()
        .key("settings-about-content")
        .w_full().max_w(560.0).pt(80.0).pb(80.0).gap(16.0).items_center()
        .child(text("Highstate").font(TextStyle::new(32.0, 600.0)).color(p.text))
        .child(version_button)
        .child(text(t!("rune.about.description")).font(BODY).color(p.muted).wrap().align(rune::Align::Center))
        .child(site)
        .child(text(t!("rune.about.upstream")).font(BODY).color(p.faint).wrap().align(rune::Align::Center))
        .child(text(t!("settings.about.license")).font(BODY).color(p.faint))
        .child(notices);
    col().key("settings-about").w_full().px(24.0).items_center().child(content)
}
