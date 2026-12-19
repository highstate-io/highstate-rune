//! Interactive, window-local examples. Everything here runs in the same Rune
//! tree as the application, including menus, focus management and text editing.

mod controls;
mod foundations;
mod navigation;
#[cfg(test)]
mod tests;

use rune::{Cx, El, Icon, PointerPress, ScrollSpec, TextEdit, Tx, col, el, icon, row, text};
use rune_kit::{Kit, MenuState, SelectState};

use crate::{
    Window,
    ui::{self, Appearance, BODY, HEADING, TITLE, feedback::Notice, icons as ic, space},
};

const SIDEBAR: f32 = 204.0;
const MAX_BODY: f32 = 960.0;
const TWO_COLUMNS: f32 = 696.0;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Page {
    #[default]
    Overview,
    Buttons,
    Fields,
    Selection,
    Overlays,
    Colors,
    Typography,
    Layout,
    Icons,
}

impl Page {
    const ALL: [Self; 9] = [
        Self::Overview,
        Self::Buttons,
        Self::Fields,
        Self::Selection,
        Self::Overlays,
        Self::Colors,
        Self::Typography,
        Self::Layout,
        Self::Icons,
    ];

    fn item(self) -> (&'static str, &'static Icon) {
        match self {
            Self::Overview => ("Overview", &ic::GRID),
            Self::Buttons => ("Buttons", &ic::BUTTON),
            Self::Fields => ("Fields", &ic::FIELD),
            Self::Selection => ("Selection", &ic::TOGGLE),
            Self::Overlays => ("Overlays", &ic::LAYERS),
            Self::Colors => ("Colors", &ic::COLORS),
            Self::Typography => ("Typography", &ic::TYPE),
            Self::Layout => ("Layout", &ic::RULER),
            Self::Icons => ("Icons", &ic::SHAPES),
        }
    }

    fn title(self) -> &'static str {
        if self == Self::Overview {
            "Component gallery"
        } else {
            self.item().0
        }
    }
}

struct Demo {
    name: TextEdit,
    slug: TextEdit,
    environment: String,
    items: u32,
    zoom: i32,
    grid: bool,
    snap: bool,
    inputs: bool,
    outputs: bool,
}

impl Default for Demo {
    fn default() -> Self {
        Self {
            name: TextEdit::new("web-api"),
            slug: TextEdit::new("Web API"),
            environment: "Development".to_owned(),
            items: 1,
            zoom: 100,
            grid: true,
            snap: false,
            inputs: true,
            outputs: false,
        }
    }
}

#[derive(Clone, Copy)]
enum Confirm {
    Reset,
    Delete,
}

#[derive(Default)]
pub(super) struct Gallery {
    page: Page,
    mode: Appearance,
    demo: Demo,
    navigation: MenuState,
    actions: MenuState,
    context: Option<PointerPress>,
    picker: SelectState,
    confirm: Option<(Confirm, &'static str)>,
    pub(super) notice: Notice,
}

impl Gallery {
    pub(super) fn dismiss(&mut self) {
        self.picker.close();
        self.actions.close();
        self.navigation.close();
        self.context = None;
        self.confirm = None;
        self.notice = Notice::default();
    }

    fn navigate(&mut self, page: Page, tx: &mut Tx) {
        self.dismiss();
        self.page = page;
        tx.scroll_to_y("content", 0.0);
        tx.announce(page.title(), rune::LiveRegion::Polite);
    }

    pub(super) fn view(&self, cx: &mut Cx<Window>) -> El {
        let k = &self.mode.kit(cx);
        ui::configure(cx, k);
        let [top, right, bottom, left] = cx.safe_area();
        let bottom = bottom.max(cx.keyboard_inset());
        let width = cx.window_size().0 - left - right;
        let compact = width < 820.0;
        let main_width = if compact { width } else { width - SIDEBAR };
        let gutter = if main_width < 480.0 {
            space::MD
        } else if main_width < 780.0 {
            space::XL
        } else {
            space::XXL
        };
        let body_width = (main_width - 2.0 * gutter).clamp(0.0, MAX_BODY);
        let mut layers = Vec::new();
        let mut viewport = row().key("viewport").w_full().h_full();
        if !compact {
            viewport = viewport.child(self.sidebar(k));
        }
        let header = self.header(k, compact, main_width, &mut layers);
        let content = col()
            .key("content")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .items_center()
            .scroll(ScrollSpec::default())
            .child(
                col()
                    .key("page")
                    .w(body_width)
                    .py(gutter)
                    .gap(space::LG)
                    .child(
                        text(self.page.title())
                            .key("title")
                            .role("heading")
                            .level(1)
                            .font(TITLE)
                            .color(k.c.text_base),
                    )
                    .child(
                        self.examples(k, body_width, &mut layers)
                            .key(self.page.item().0),
                    ),
            );
        viewport = viewport.child(
            col()
                .key("main")
                .role("main")
                .label("Component gallery")
                .w(0.0)
                .grow(1.0)
                .min_w(0.0)
                .h_full()
                .child(header)
                .child(el().h(1.0).w_full().fill(k.c.border_weak).a11y_hidden())
                .child(k.scroll_bar(content)),
        );
        let frame = col()
            .w_full()
            .h_full()
            .fill(k.c.page)
            .pt(top)
            .pr(right)
            .pb(bottom)
            .pl(left)
            .child(viewport);
        if let Some(toast) = self
            .notice
            .layer(k, width, right, bottom, |s: &mut Window| {
                &mut s.gallery.notice
            })
        {
            layers.insert(0, toast);
        }
        if let Some((kind, trigger)) = self.confirm {
            controls::confirmation(k, kind, trigger, width, &mut layers);
        }
        rune_kit::root(frame, layers)
    }

    fn examples(&self, k: &Kit, width: f32, layers: &mut Vec<El>) -> El {
        match self.page {
            Page::Overview => {
                let columns = width >= TWO_COLUMNS;
                let cell_width = if columns {
                    (width - space::LG) * 0.5
                } else {
                    width
                };
                let group = |a, b, layers: &mut Vec<El>| {
                    let pair = if columns { row() } else { col() };
                    pair.w_full()
                        .gap(space::LG)
                        .child(self.preview(k, a, cell_width, layers))
                        .child(self.preview(k, b, cell_width, layers))
                };
                stack()
                    .child(group(Page::Buttons, Page::Fields, layers))
                    .child(group(Page::Selection, Page::Overlays, layers))
                    .child(self.preview(k, Page::Colors, width, layers))
            }
            Page::Colors | Page::Typography | Page::Layout | Page::Icons => {
                foundations::page(k, self.page, width)
            }
            page => stack()
                .child(self.preview(k, page, width, layers))
                .child(self.states(k, page, width)),
        }
    }

    fn preview(&self, k: &Kit, page: Page, width: f32, layers: &mut Vec<El>) -> El {
        let overview = self.page == Page::Overview;
        let pad = pad(width);
        let inner = width - 2.0 * (pad + 1.0);
        let mut card = ui::panel(k)
            .key(format!("panel-{}", page.item().0))
            .w(width)
            .padding(pad);
        if overview {
            let name = page.item().0;
            let heading = row()
                .w_full()
                .min_h(ui::target_size(k, 24.0))
                .center_y()
                .justify_between()
                .child(text(name).font(HEADING).color(k.c.text_base))
                .child(
                    icon(&ic::ARROW_UP_RIGHT, 14.0)
                        .color(k.c.icon_muted)
                        .a11y_hidden(),
                );
            card = card.child(
                ui::interactive(
                    k,
                    heading.radius(k.radius.sm).px(space::XS).mx(-space::XS),
                    format!("{name} examples"),
                )
                .key(format!("explore-{name}"))
                .on_press(move |s: &mut Window, tx: &mut Tx| s.gallery.navigate(page, tx)),
            );
        }
        let body = match page {
            Page::Buttons => self.buttons(k),
            Page::Fields => self.fields(k, layers),
            Page::Selection => self.selection(k),
            Page::Overlays => self.overlays(k, layers),
            Page::Colors => foundations::swatches(k, inner),
            _ => unreachable!("only components and colors have an overview preview"),
        };
        card.child(body)
    }
}

fn pad(width: f32) -> f32 {
    if width < 340.0 { space::MD } else { 20.0 }
}

fn stack() -> El {
    col().w_full().gap(space::LG)
}

fn section(k: &Kit, title: &str, width: f32) -> El {
    ui::panel(k).w_full().padding(pad(width)).child(
        text(title)
            .role("heading")
            .font(HEADING)
            .color(k.c.text_base),
    )
}

fn note(k: &Kit, value: &str) -> El {
    text(value).w_full().wrap().font(BODY).color(k.c.text_muted)
}
