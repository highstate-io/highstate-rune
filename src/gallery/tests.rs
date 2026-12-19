use rune::{Env, Key, KeyEvent, Mods, Runtime};

use super::{Page, Window};
use crate::{DEFAULT_SIZE, init_rune, ui};

fn runtime(page: Option<Page>, size: (f32, f32), dark: bool) -> Runtime<Window> {
    init_rune();
    let mut window = Window::test(page.is_some());
    window.gallery.page = page.unwrap_or_default();
    let mut rt = Runtime::new(window, Window::view, size, Env::new(dark, 1.0));
    rt.poll = Some(Window::poll);
    rt.enable_key_warnings();
    rt.frame(0.0);
    rt
}

fn press(rt: &mut Runtime<Window>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    rt.frame(1.0 / 60.0);
}

#[test]
fn enter_from_launch_screen_and_return() {
    let mut rt = runtime(None, DEFAULT_SIZE, false);
    press(&mut rt, Key::Tab);
    press(&mut rt, Key::Enter);
    assert!(rt.state.show_gallery);
    rt.click("launch-screen");
    assert!(!rt.state.show_gallery);
    assert!(rt.presented("logo").is_some());
    rt.click("open-gallery");
    assert!(rt.state.show_gallery);
}

#[test]
fn editing_selection_and_confirmation_are_local_to_a_window() {
    let mut rt = runtime(Some(Page::Overview), DEFAULT_SIZE, false);
    rt.click("add");
    rt.click("zoom-in");
    rt.click("grid");
    rt.click("outputs");
    rt.click("name");
    press(&mut rt, Key::Text("!".into()));
    assert!(rt.state.gallery.demo.name.text.contains('!'));
    assert!(
        rt.accessibility_json()
            .to_string()
            .contains("Use lowercase letters")
    );
    rt.click("environment-trigger");
    assert!(rt.state.gallery.picker.is_open());
    // The first arrow after a pointer press reveals the current highlight.
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Enter);
    assert!(!rt.state.gallery.picker.is_open());
    assert_eq!(rt.presented_focus_key(), Some("environment-trigger"));
    rt.click("reset");
    assert!(rt.state.gallery.confirm.is_some());
    assert_eq!(rt.presented_focus_key(), Some("cancel"));
    press(&mut rt, Key::Escape);
    assert!(rt.state.gallery.confirm.is_none());
    assert_eq!(rt.presented_focus_key(), Some("reset"));
    let demo = &rt.state.gallery.demo;
    assert_eq!(demo.environment, "Staging");
    assert_eq!(demo.items, 2);
    assert_eq!(demo.zoom, 125);
    assert!(!demo.grid && demo.outputs);
    assert!(Window::test(true).gallery.demo.grid);
    rt.click("dialog");
    rt.click("confirm");
    let demo = &rt.state.gallery.demo;
    assert!(demo.grid && !demo.outputs);
    assert_eq!(demo.name.text, "web-api");
    assert_eq!(demo.environment, "Development");
    assert_eq!(demo.zoom, 100);
    assert_eq!(demo.items, 1);
}

#[test]
fn keyboard_menu_and_disabled_actions() {
    let mut rt = runtime(Some(Page::Overview), DEFAULT_SIZE, true);
    rt.click("actions-trigger");
    assert!(rt.state.gallery.actions.is_open());
    press(&mut rt, Key::Down);
    assert_eq!(rt.presented_focus_key(), Some("actions-item0"));
    press(&mut rt, Key::Enter);
    assert!(!rt.state.gallery.demo.grid);
    assert!(!rt.state.gallery.actions.is_open());
    assert_eq!(rt.presented_focus_key(), Some("actions-button"));
    rt.click("delete");
    rt.click("confirm");
    assert_eq!(rt.state.gallery.demo.items, 0);
    rt.click("duplicate");
    rt.click("delete");
    assert!(rt.state.gallery.confirm.is_none());
    assert_eq!(rt.state.gallery.demo.items, 0);
    rt.click("add");
    assert_eq!(rt.state.gallery.demo.items, 1);
}

#[test]
fn context_menu_selection_restores_the_regular_trigger() {
    let mut rt = runtime(Some(Page::Overview), DEFAULT_SIZE, false);
    let [x, y, w, h] = rt.presented("actions-button").unwrap().0;
    let (px, py) = (x + 0.75 * w, y + h * 0.5);
    rt.secondary_down(px, py);
    rt.secondary_up(px, py);
    rt.frame(0.0);
    let [left, top, ..] = rt.presented("actions-menu").unwrap().0;
    assert!((left - px).abs() < 5.0 && (top - py).abs() < 5.0);
    rt.click("actions-item0");
    assert!(!rt.state.gallery.actions.is_open());
    assert!(!rt.state.gallery.demo.grid);
    rt.click("actions-button");
    assert!(rt.state.gallery.actions.is_open());
    assert!(rt.state.gallery.context.is_none());
    let [left, top, ..] = rt.presented("actions-menu").unwrap().0;
    assert!((left - x).abs() < 5.0 && top >= y + h);
    press(&mut rt, Key::Escape);
    assert_eq!(rt.presented_focus_key(), Some("actions-button"));
    press(&mut rt, Key::Enter);
    assert!(rt.state.gallery.actions.is_open());
    rt.click("actions-item4");
    assert!(rt.state.gallery.confirm.is_some());
    assert_eq!(rt.presented_focus_key(), Some("cancel"));
    press(&mut rt, Key::Escape);
    assert_eq!(rt.presented_focus_key(), Some("actions-button"));
    assert_eq!(rt.state.gallery.demo.items, 1);
}

#[test]
fn keyboard_visits_actions_and_inputs_in_order() {
    let mut rt = runtime(Some(Page::Overview), DEFAULT_SIZE, false);
    rt.update(|_, tx| tx.focus("explore-Buttons", true));
    rt.frame(0.0);
    for key in [
        "add",
        "duplicate",
        "delete",
        "zoom-out",
        "zoom-in",
        "explore-Fields",
        "input",
        "environment-trigger",
        "explore-Selection",
        "grid",
        "snap",
        "inputs",
        "outputs",
    ] {
        press(&mut rt, Key::Tab);
        assert_eq!(rt.presented_focus_key(), Some(key));
    }
}

#[test]
fn compact_navigation_opens_sections_and_keeps_dialog_actions_visible() {
    let mut rt = runtime(Some(Page::Overview), (390.0, 710.0), false);
    rt.click("sections-trigger");
    assert!(rt.state.gallery.navigation.is_open());
    rt.click("sections-item2");
    assert!(rt.state.gallery.page == Page::Fields);
    assert!(!rt.state.gallery.navigation.is_open());
    rt.click("sections-trigger");
    press(&mut rt, Key::Escape);
    assert_eq!(rt.presented_focus_key(), Some("sections-button"));
    assert!(rt.key_warnings().unwrap().is_empty());
    let mut rt = runtime(Some(Page::Overview), (300.0, 180.0), true);
    rt.click("reset");
    for key in ["cancel", "confirm"] {
        let e = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap();
        let [x, y, w, h] = e.rect;
        assert!(
            x > 0.0 && y > 0.0 && x + w < 300.0 && y + h < 180.0,
            "{key}: {:?}",
            e.rect
        );
        assert!((e.visible[3] - h).abs() < 1.0, "{key}: {:?}", e.visible);
    }
    rt.click("cancel");
    assert!(rt.state.gallery.confirm.is_none());
}

#[test]
fn touch_targets_stay_inside_the_safe_area_and_above_the_keyboard() {
    let settle = |rt: &mut Runtime<Window>| {
        rt.frame(0.0);
        rt.settle_all();
        rt.frame(1.0 / 60.0);
    };
    let mut rt = runtime(Some(Page::Overview), (390.0, 844.0), false);
    rt.set_safe_area([55.0, 0.0, 21.0, 0.0]);
    rt.set_touch_controls(true);
    settle(&mut rt);
    for key in [
        "sections-button",
        "reset",
        "light",
        "explore-Buttons",
        "add",
        "zoom-in",
        "name",
        "environment-trigger",
        "grid",
        "outputs",
    ] {
        let [x, y, w, h] = rt.presented(key).unwrap().0;
        assert!(x >= 0.0 && x + w <= 390.0 && y >= 55.0, "{key}: {x} {y}");
        assert!(w >= 44.0 && h >= 44.0, "{key}: {w} × {h}");
    }
    rt.set_keyboard_inset(320.0);
    settle(&mut rt);
    let [x, y, w, h] = rt.presented("viewport").unwrap().0;
    assert_eq!([x, y, w, h], [0.0, 55.0, 390.0, 469.0]);
    rt.set_keyboard_inset(0.0);
    rt.set_safe_area([0.0, 0.0, 22.0, 62.0]);
    settle(&mut rt);
    assert_eq!(
        rt.presented("viewport").unwrap().0,
        [62.0, 0.0, 328.0, 822.0]
    );
    assert!(rt.key_warnings().unwrap().is_empty());
}

#[test]
fn clipboard_and_notification_deadlines_follow_the_latest_action() {
    let mut rt = runtime(Some(Page::Colors), DEFAULT_SIZE, false);
    let clipboard = rune::clipboard::memory();
    rt.use_clipboard(&clipboard);
    rt.click("color-Accent");
    rt.frame(0.0);
    assert_eq!(
        clipboard.text().as_deref().map(String::as_str),
        Some("#000000")
    );
    assert!(rt.presented("notice").is_some());
    rt.frame(3.0);
    rt.click("color-Ink");
    rt.frame(2.0);
    assert_eq!(
        clipboard.text().as_deref().map(String::as_str),
        Some("#20201F")
    );
    let [x, y, w, h] = rt.presented("notice").unwrap().0;
    rt.pointer_move(x + w * 0.5, y + h * 0.5);
    rt.frame(0.0);
    rt.frame(5.0);
    assert!(rt.presented("notice").is_some());
    rt.pointer_move(0.0, 0.0);
    rt.frame(0.0);
    rt.frame(4.1);
    assert!(rt.presented("notice").is_none());
}

#[test]
fn pages_fit_the_viewport_and_have_accessible_controls() {
    for (width, height) in [(300.0, 180.0), (390.0, 820.0), (964.0, 700.0), DEFAULT_SIZE] {
        for page in Page::ALL {
            let rt = runtime(Some(page), (width, height), width < 800.0);
            let title = page.title();
            let warnings = rt.key_warnings().unwrap();
            assert!(warnings.is_empty(), "{title} at {width}: {warnings:?}");
            let issues = rt.a11y_audit();
            assert!(issues.is_empty(), "{title} at {width}: {issues:?}");
            for e in rt.elements() {
                if e.focusable || e.text.is_some() {
                    let [x, _, w, _] = e.rect;
                    assert!(
                        x >= -1.0 && x + w <= width + 1.0,
                        "{title} at {width}: {} {:?}",
                        e.path,
                        e.rect
                    );
                }
            }
        }
    }
}

#[test]
fn theme_previews_follow_the_system_until_overridden() {
    use ui::Appearance;
    for dark in [false, true] {
        let mut rt = runtime(Some(Page::Overview), DEFAULT_SIZE, dark);
        assert_eq!(rt.state.gallery.mode.resolve(dark), dark);
        rt.click("dark");
        assert!(rt.state.gallery.mode == Appearance::Dark);
        assert!(rt.state.gallery.mode.resolve(dark));
        rt.click("light");
        assert!(rt.state.gallery.mode == Appearance::Light);
        assert!(!rt.state.gallery.mode.resolve(dark));
        rt.click("system");
        assert!(rt.state.gallery.mode == Appearance::System);
    }
}

fn ratio(a: rune::Color, b: rune::Color) -> f32 {
    let (a, b) = (a.luminance(), b.luminance());
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[test]
fn accent_stays_black_with_visible_controls_in_both_themes() {
    use rune::Color;
    use rune_kit::{ButtonSkin, ButtonVariant, KitEnv, over};

    for dark in [false, true] {
        for contrast in [false, true] {
            let k = ui::theme(&KitEnv::new(dark).increased_contrast(contrast));
            let c = &k.c;
            let button = ButtonSkin::for_variant(&k, ButtonVariant::Submit);
            let checkbox = k.metrics.checkbox.unwrap();
            let switch = k.metrics.switch_look.unwrap();
            assert_eq!(c.bg_accent, Color::BLACK);
            assert_eq!(button.fill, c.bg_accent);
            assert_eq!(checkbox.fill, c.bg_accent);
            assert_eq!(c.submit_highlight.a, 0.0);
            let hover = over(button.hover, button.fill);
            let pressed = over(button.pressed, button.fill);
            assert!(button.fill.luminance() < hover.luminance());
            assert!(hover.luminance() < pressed.luminance());
            for fill in [button.fill, hover, pressed] {
                assert!(ratio(button.ink, fill) >= 4.5);
            }
            assert!(ratio(checkbox.mark, checkbox.fill) >= 4.5);
            assert!(ratio(c.knob_on, c.bg_accent) >= 4.5);
            for edge in [c.border_active, checkbox.border, switch.track_border_on] {
                assert!(ratio(edge, c.bg_base) >= 3.0);
            }
            let focus = if dark { Color::WHITE } else { Color::BLACK };
            assert_eq!(c.border_focus, focus);
        }
    }
}

#[test]
fn text_and_status_tokens_meet_contrast_thresholds() {
    for dark in [false, true] {
        for contrast in [false, true] {
            let k = ui::theme(&rune_kit::KitEnv::new(dark).increased_contrast(contrast));
            let c = &k.c;
            for bg in [c.page, c.bg_base, c.bg_deep] {
                for fg in [c.text_base, c.text_muted, c.text_accent, c.danger.fg] {
                    assert!(ratio(fg, bg) >= 4.5, "{} on {}", fg.hex(), bg.hex());
                }
                assert!(ratio(c.border_focus, bg) >= 3.0);
            }
            for tone in [c.info, c.success, c.warning, c.danger] {
                assert!(ratio(tone.fg, tone.bg) >= 4.5);
            }
        }
    }
}
