use super::*;

// Home session search. A focused field with search text shows a floating results panel, with the
// field inset 6 pt from the top.

/// The 36 pt search field has 6 pt corners, 4 pt vertical padding, 12 pt at the start, 8 pt at
/// the end and an 8 pt gap. Its layer-02 background goes from 60% to full opacity on hover or
/// focus.
pub(super) fn field(s: &App, p: &Pal, selected: Option<&model::Project>, width: f32, window_h: f32, narrow: bool, scoped: bool) -> El {
    let open = s.home_search_open();
    let placeholder = placeholder(s, selected);
    // Not `search`: that key is the titlebar's and the sidebar's Search sessions button.
    let mut field = row()
        .key("home-search")
        .w_full()
        .h(36.0)
        .pl(12.0)
        .pr(8.0)
        .gap(8.0)
        .center_y()
        .radius(6.0)
        .fill(if s.search.focused { p.layer2 } else { p.search_bg })
        .hover(p.layer2)
        .child(icon(&ic::MAGNIFYING_GLASS, 16.0).color(p.icon_muted))
        .child(
            // The input's 24 line (13/24, `home-sessions`, no negative tracking), which its selection fills.
            session_view::style::field(&s.search, HOME)
                .key("search-input")
                // Named by its placeholder, which goes once a letter is typed.
                .label(placeholder.to_owned())
                .spellcheck(s.settings.spellcheck)
                .single_line()
                .grow(1.0)
                .shrink()
                .h(24.0)
                .color(p.text)
                .placeholder(placeholder, p.faint)
                .caret(p.text, p.selection).selection_style(p.field_selection)
                .on_edit(|s: &mut App| &mut s.search)
                .on_input_change(|s: &mut App, _: &mut Tx| s.kernel.slots.get_mut(&crate::home_search::HOME_SEARCH).query_changed())
                // The window's command keys first, as from the composer: Alt+Home back to the tab.
                .on_input_key(|s: &mut App, ev, tx| {
                    crate::tab_hints::key_down(s, ev, tx);
                    crate::keys::global(s, ev, tx) || s.home_search_key(ev, tx)
                }),
        );
    if !s.search.text.is_empty() {
        let (size, glyph) = if s.settings.navigation_prototype() { (24.0, 16.0) } else { (20.0, 20.0) };
        field = field.child(
            row()
                .key("search-clear")
                .role("button")
                .label_static(highstate_i18n::t!("common.clear"))
                .size(size, size)
                .center()
                .radius(4.0)
                .focus_inset(p)
                .hover(p.hover)
                .press(p.pressed)
                .hover_motion(INSTANT, INSTANT)
                .on_press_tx(|s: &mut App, tx: &mut Tx| s.clear_home_search(true, tx))
                .child(icon(&ic::CLOSE, glyph).color(p.icon_muted)),
        );
    }
    // Embed the project picker in the search field for scoped layouts.
    if scoped {
        if !s.search.text.is_empty() {
            field = field.child(el().key("scope-divider").mx(2.0).w(1.0).h(16.0).fill(p.border_muted).a11y_hidden());
        }
        field = field.child(super::projects::scope_trigger(s, p, selected));
    }
    let root = col().key("home-search-root").w_full();
    if !open {
        return root.child(field);
    }
    root.child(panel(s, p, selected, width, window_h, narrow)).child(field)
}

/// "Search sessions in <project>" for a selected project; with several
/// servers, "Search sessions in <server>"; else "Search sessions".
fn placeholder(s: &App, selected: Option<&model::Project>) -> String {
    if let Some(proj) = selected {
        return highstate_i18n::t!("home.sessions.search.placeholder.scoped", scope = proj.name);
    }
    let key = crate::projects::home::server(s);
    let servers = &s.kernel.slots.get(&crate::projects::HOME_STATE).servers;
    match servers.iter().find(|v| v.key == key).filter(|_| servers.len() > 1) {
        Some(v) => highstate_i18n::t!("home.sessions.search.placeholder.scoped", scope = v.label),
        None => highstate_i18n::t!("home.sessions.search.placeholder").into(),
    }
}

/// The results panel has 12 pt corners, a base background and floating elevation. It extends 6
/// pt past the field on every side but the bottom. It reserves 36 pt for the field, then leaves
/// 16 pt before the results.
fn panel(s: &App, p: &Pal, selected: Option<&model::Project>, width: f32, window_h: f32, narrow: bool) -> El {
    let results = s.home_search_results(selected);
    let ids: Vec<String> = results.iter().map(|r| r.id.clone()).collect();
    let active = s.home_search_active(&ids);
    let show_project = selected.is_none();
    // The panel is 12 pt wider than the field. Result labels use the space left after 18 pt of left
    // padding, 24 pt of right padding, a 16 pt avatar and its gap (8 pt on wasm32, 6 pt otherwise).
    let labels_w = (width + 12.0 - 18.0 - 24.0 - 16.0 - if cfg!(target_arch = "wasm32") { 8.0 } else { 6.0 }).max(0.0);
    let partial = s.indexing_history(crate::fulltext::Surface::Home);
    let body = if partial && results.is_empty() {
        el()
    } else if s.home_search_loading() && results.is_empty() {
        // The loading row centres a 16 pt activity ring with 16 pt horizontal and 12 pt vertical padding.
        row().key("home-search-loading").w_full().px(16.0).py(12.0).center().child(activity_ring_sized(p, 16.0))
    } else if results.is_empty() {
        // The empty row uses muted 13 pt text with a 16 pt line height, 6 pt vertical
        // margins, 16 pt horizontal padding and 8 pt bottom padding.
        row()
            .key("home-search-empty")
            .w_full()
            .px(16.0)
            .pb(8.0)
            .my(6.0)
            .child(text(highstate_i18n::t!("home.sessions.search.noResults", query = s.search.text.trim())).font(UI).color(p.muted).truncate())
    } else {
        let q = s.search.text.trim();
        let fold = highstate_search::SearchFold::for_query(q);
        let rows = col()
            .key("home-search-rows")
            .w_full()
            .gap(1.0)
            .pb(8.0)
            .children(results.iter().map(|ses| {
                // A session only its messages matched shows the line of context under its row.
                let found = s.fulltext_row(crate::fulltext::Surface::Home, &ses.id).filter(|_| !fold.fold(&ses.title).contains(&fold.fold(q)));
                let r = result_row(s, p, ses, active.as_deref() == Some(ses.id.as_str()), show_project, labels_w, narrow);
                let Some((rows, at)) = found else { return r };
                let hit = &rows[at];
                // A reader hears what matched with the row; the line itself is a picture of it.
                let r = r.description(hit.snippet.text.clone());
                let id = ses.id.clone();
                let line = row()
                    .key("srf-line")
                    .w_full()
                    .pl(18.0 + 22.0)
                    .pr(24.0)
                    .pb(6.0)
                    .a11y_hidden()
                    .on_press_tx(move |s: &mut App, tx: &mut Tx| s.open_home_result(&id, tx))
                    .child(crate::switcher::snippet_line_parts(p, hit.kind, &hit.snippet, hit.more));
                col().key(format!("srf-{}", ses.id)).w_full().child(r).child(line)
            }));
        col()
            .key("home-search-results")
            .w_full()
            .child(row().key("home-search-label").w_full().pl(18.0).pr(24.0).my(6.0).child(text(highstate_i18n::t!("home.sessions.search.sessions")).font(UI).color(p.muted)))
            // The list height is capped at the smaller of 320 pt and 40% of the window height.
            // Its scrollbar thumb shows while the list scrolls.
            .child(
                session_view::scroller::scroller("home-search-list").bar(session_view::scroller::Bar::MenuScroll).build::<App>(
                    p,
                    col().w_full().max_h(320.0f32.min(window_h * 0.4)).clip_soft(0.0),
                    rows,
                ),
            )
    };
    col()
        .key("home-search-panel")
        .role("listbox")
        .pin(Some(-6.0), Some(-6.0), Some(-6.0), None)
        .pt(36.0 + 16.0)
        .radius(12.0)
        .fill(p.bg_base)
        .elevate(p.floating)
        .transition(rune::Transition::none())
        .motion(rune::Spring::NONE)
        // Presses in the panel keep the field focused, so it stays open until a result opens.
        .keeps_text_selection()
        .child(body)
        .children(partial.then(|| row().key("home-search-indexing").role("status").px(18.0).pb(8.0)
            .child(text(highstate_i18n::t!("rune.search.partial")).font(session_view::style::UI_SMALL).color(p.muted))))
}

/// Each search result row is 40 pt tall, with 18 pt left padding and 24 pt right
/// padding. Hovering highlights the row; hovered or highlighted rows show the overlay.
fn result_row(s: &App, p: &Pal, ses: &SessionInfo, selected: bool, show_project: bool, labels_w: f32, stacked: bool) -> El {
    let parts = Parts::of(s, p, ses, labels_w, show_project, stacked, 6.0);
    let (id, hover_id) = (ses.id.clone(), ses.id.clone());
    let mut r = row()
        .key(format!("sr-{}", ses.id))
        .role("option")
        .label(ses.title.clone())
        .w_full()
        .h(if stacked && show_project { 48.0 } else { 40.0 })
        .pl(18.0)
        .pr(24.0)
        .gap(if cfg!(target_arch = "wasm32") { 8.0 } else { 6.0 })
        .center_y()
        .hover_group()
        .hover(if selected { rune::Color::TRANSPARENT } else { p.hover })
        .on_hover_change(move |s: &mut App, inside, tx: &mut Tx| {
            if inside {
                s.kernel.slots.get_mut(&crate::home_search::HOME_SEARCH).activate(hover_id.clone());
            }
            super::hover_session(s, &hover_id, inside, tx);
            if inside {
                tx.instant();
            }
        })
        .pointer_buttons([rune::PointerButton::Middle])
        .on_press_tx(move |s: &mut App, tx: &mut Tx| {
            if s.session(&id).is_none()
                && let Some(ses) = s.kernel.slots.get(&crate::home_search::HOME_SEARCH).search.exact().filter(|x| x.id == id).cloned()
            {
                s.sessions.push(ses);
            }
            // In the background the search stays open.
            if super::opens_in_background(tx) {
                return s.open_in_background(&id);
            }
            s.open_home_result(&id, tx);
        })
        .child(parts.avatar)
        .child(parts.labels)
        .children(parts.ring);
    if selected {
        r = r.fill(p.hover);
    }
    r
}
