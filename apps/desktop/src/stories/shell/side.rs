//! Storybook stages (`⌘⇧D`) for the Side Region (`Side panel/Side region`) .

use rune::{El, Play};

use crate::App;
use crate::palette::Pal;
use crate::panels::tabs::{ClosedSideTab, push_closed_tab};
use crate::panels::SessionPane;
use crate::stories::{Story, Trigger, replay, stage};

pub const REGION_VARIANTS: &[(&str, usize)] = &[
    ("Multiple tabs", 0),
    ("New tab and recently closed", 1),
    ("Split panes", 2),
];

pub const REGION_KEYS: &[Trigger] = &[
    replay(setup_region),
    Trigger {
        key: 'b',
        label: "Toggle side panel",
        run: |s, play| {
            play.animated();
            let mut tx = rune::Tx::default();
            s.toggle_side_region(&mut tx);
        },
    },
    Trigger {
        key: 't',
        label: "Next tab",
        run: |s, _| {
            let mut tx = rune::Tx::default();
            let _ = s.select_adjacent_side_tab(1, &mut tx);
        },
    },
    Trigger {
        key: 'n',
        label: "Open New tab",
        run: |s, _| {
            s.open_side_new_tab(SessionPane::Side);
        },
    },
    Trigger {
        key: 'w',
        label: "Toggle wide split",
        run: |s, play| {
            play.animated();
            // The side region takes what the chat panel leaves: widen the chat to narrow it.
            if let Some(sid) = s.active_session_id().map(str::to_owned) {
                let st = s.session_side_mut(&sid);
                st.session_width = if st.session_width.is_some() { None } else { Some(856.0) };
            }
        },
    },
];

pub fn init_region(s: &mut App) {
    crate::stories::scenes::open_scene(s);
    s.finish_stream();
    *s.kernel.slots.get_mut(&crate::panels::SIDE) = Default::default();
    let Some(sid) = s.active_session_id().map(str::to_owned) else { return };

    match *s.fixture_run.variant {
        0 => {
            s.show_review(&sid, &mut rune::Tx::default());
            s.open_workspace_file_source(&sid, "README.md", false, None, true, &mut rune::Tx::default());
        }
        1 => {
            s.show_review(&sid, &mut rune::Tx::default());
            let now = *s.now_ms;
            push_closed_tab(
                &mut s.session_side_mut(&sid).closed,
                ClosedSideTab {
                    key: "file:README.md".into(),
                    title: "README.md".into(),
                    icon_name: None,
                    file: Some("README.md".into()),
                    detail: None,
                    data: None,
                    closed_ms: now,
                },
            );
            s.open_side_new_tab(SessionPane::Side);
        }
        _ => {
            s.show_review(&sid, &mut rune::Tx::default());
            s.open_workspace_file_source(&sid, "README.md", false, None, true, &mut rune::Tx::default());
            let mut tx = rune::Tx::default();
            s.move_side_tab(crate::review::REVIEW_KEY, SessionPane::Split, None, &mut tx);
            s.select_side_tab(crate::review::REVIEW_KEY, &mut tx);
        }
    }
}

pub fn setup_region(s: &mut App, _play: &mut Play<'_, App>) {
    init_region(s);
}

pub const CLOSE_LAST_KEYS: &[Trigger] = &[
    replay(setup_close_last),
    Trigger { key: 'c', label: "Close the last tab", run: close_last },
];

/// Changes alone in the side panel, which closes 0.8 s on.
pub fn init_close_last(s: &mut App) {
    crate::stories::scenes::open_scene(s);
    s.finish_stream();
    *s.kernel.slots.get_mut(&crate::panels::SIDE) = Default::default();
    let Some(sid) = s.active_session_id().map(str::to_owned) else { return };
    let mut tx = rune::Tx::default();
    s.show_review(&sid, &mut tx);
}

pub fn setup_close_last(s: &mut App, play: &mut Play<'_, App>) {
    init_close_last(s);
    play.after(0.8, close_last);
}

fn close_last(s: &mut App, play: &mut Play<'_, App>) {
    play.animated();
    let mut tx = rune::Tx::default();
    s.close_side_tab(crate::review::REVIEW_KEY, &mut tx);
}

pub fn view_card(s: &App, p: &Pal) -> El {
    crate::panels::view::story_card(s, p, s.side_width(s.kernel.slots.get(&crate::panels::SIDE).laid_w.get()).min(640.0), 540.0)
}

rune_register::register!(crate::stories::STORY_LIST: Story = [
    Story {
        path: "Side panel/Side region",
        scene: |s| {
            init_region(s);
            stage(s, view_card);
        },
        knobs: &[],
        keys: REGION_KEYS,
        variants: REGION_VARIANTS,
    },
    Story {
        path: "Side panel/Close last tab",
        // The whole window, so the panel slides shut beside the chat.
        scene: init_close_last,
        knobs: &[],
        keys: CLOSE_LAST_KEYS,
        variants: &[],
    },
]);

/// Side panel New tab with browser address bar, recent pages, launchers, and recently closed.
fn scene_side_new_tab(s: &mut App) {
    crate::stories::scenes::open_scene(s);
    s.finish_stream();
    *s.kernel.slots.get_mut(&crate::panels::SIDE) = Default::default();
    if let Some(sid) = s.active_session_id().map(str::to_owned) {
        let now = *s.now_ms;
        push_closed_tab(
            &mut s.session_side_mut(&sid).closed,
            ClosedSideTab {
                key: "file:README.md".into(),
                title: "README.md".into(),
                icon_name: None,
                file: Some("README.md".into()),
                detail: None,
                data: None,
                closed_ms: now,
            },
        );
    }
    s.open_side_new_tab(SessionPane::Side);
}

rune_register::register!(crate::scenes::SCENE_LIST: crate::scenes::Scene = [
    ("side-new-tab", scene_side_new_tab),
]);
