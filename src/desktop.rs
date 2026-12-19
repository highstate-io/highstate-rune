use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

use rune::{
    AppSpec, Chord, Chrome, KeyEvent, MenuItem, Tx, WindowGeometry, WindowSpec, prefs::Prefs,
};

use crate::{DEFAULT_SIZE, TITLE, Window};

const APP_ID: &str = "io.highstate.Designer";
const SIZES: &str = "windowSizes";
const MIN_SIZE: Size = (300.0, 180.0);
const MAX_RESTORED: usize = 32;
type Size = (f32, f32);

struct Desktop {
    prefs: Prefs,
    sizes: BTreeMap<usize, Size>,
}

pub(super) struct Native {
    id: usize,
    desktop: Rc<RefCell<Desktop>>,
}

pub fn run() {
    rune::set_app_id(APP_ID);
    if !rune::single_instance(APP_ID) {
        return;
    }
    if let Err(error) =
        rune::set_app_icon(include_bytes!("../assets/branding/icon-512.png").as_slice())
    {
        eprintln!("Could not set the Highstate icon: {error}");
    }
    rune::run_windows(|displays| {
        let display = displays.iter().find(|d| d.primary).or(displays.first());
        let available = display.map(|d| {
            let (_, (w, h)) = d.work_area();
            let scale = d.scale as f32;
            // Leave room for the native title and menu bars.
            let chrome = if cfg!(target_os = "macos") {
                28.0
            } else {
                64.0
            };
            (w as f32 / scale, h as f32 / scale - chrome)
        });
        let prefs = Prefs::open(APP_ID);
        let gallery = std::env::args_os().any(|arg| arg == "--gallery");
        let sizes = initial_sizes(&prefs, available);
        let desktop = Rc::new(RefCell::new(Desktop {
            prefs,
            sizes: BTreeMap::new(),
        }));
        sizes
            .into_iter()
            .map(|size| window(&desktop, size, gallery))
            .collect::<Vec<_>>()
    });
}

fn valid_size((w, h): Size) -> bool {
    w.is_finite() && h.is_finite() && w >= MIN_SIZE.0 && h >= MIN_SIZE.1
}

fn initial_sizes(prefs: &Prefs, available: Option<Size>) -> Vec<Size> {
    let mut sizes: Vec<Size> = prefs.get(SIZES).unwrap_or_default();
    sizes.retain(|&size| valid_size(size));
    sizes.truncate(MAX_RESTORED);
    if sizes.is_empty() {
        sizes.push(DEFAULT_SIZE);
    }
    if let Some((max_w, max_h)) = available.filter(|&s| valid_size(s)) {
        for (w, h) in &mut sizes {
            *w = w.min(max_w);
            *h = h.min(max_h);
        }
    }
    sizes
}

impl Desktop {
    fn add(&mut self, size: Size) -> usize {
        let id = self.sizes.last_key_value().map_or(1, |(id, _)| id + 1);
        self.sizes.insert(id, size);
        id
    }

    fn resize(&mut self, id: usize, geometry: WindowGeometry) {
        let (w, h) = geometry.physical_size;
        let scale = geometry.scale_factor as f32;
        if !geometry.has_output || geometry.maximized || geometry.full_screen || scale <= 0.0 {
            return;
        }
        let size = (w as f32 / scale, h as f32 / scale);
        if valid_size(size)
            && let Some(current) = self.sizes.get_mut(&id)
        {
            *current = size;
        }
    }

    fn close(&mut self, id: usize, quitting: bool) {
        // A quit can close several windows before Rune calls the last quit hook.
        if !quitting && self.sizes.len() > 1 {
            self.sizes.remove(&id);
        }
    }

    fn save(&mut self) {
        // Any window can receive the quit hook. The shared Prefs snapshot
        // makes repeated hooks for the same group a no-op.
        let sizes: Vec<_> = self.sizes.values().copied().collect();
        if self.prefs.get::<Vec<Size>>(SIZES).as_ref() != Some(&sizes)
            && let Err(error) = self.prefs.set(SIZES, &sizes)
        {
            eprintln!("Could not save window sizes: {error}");
        }
    }
}

fn window(desktop: &Rc<RefCell<Desktop>>, size: Size, show_gallery: bool) -> WindowSpec<Window> {
    let id = desktop.borrow_mut().add(size);
    let state = Window {
        native: Native {
            id,
            desktop: Rc::clone(desktop),
        },
        show_gallery,
        gallery: Default::default(),
    };
    let spec = AppSpec {
        min_size: Some(MIN_SIZE),
        on_key: Some(on_key),
        poll: Some(Window::poll),
        ..AppSpec::without_init(TITLE, size, Window::view)
    };
    let mut app = spec
        .with_state(state)
        .chrome(Chrome {
            full_size_content: false,
            ..Chrome::default()
        })
        .on_window_geometry(|s, geometry, _| {
            s.native.desktop.borrow_mut().resize(s.native.id, geometry);
            false
        })
        .on_close(|s, _| {
            s.native
                .desktop
                .borrow_mut()
                .close(s.native.id, rune::quitting())
        })
        .on_quit(|s, _| s.native.desktop.borrow_mut().save());

    for &(label, shortcut, action) in COMMANDS {
        let mut item = MenuItem::new(label, action)
            .key_equivalent(shortcut.parse().expect("valid menu shortcut"));
        if label == "Toggle Component Gallery" {
            item = item.menu("View");
        } else if !cfg!(target_os = "macos") || label != "Restart" {
            item = item.menu("File");
        }
        app = app.menu_item(item);
    }
    WindowSpec::from_app(format!("window-{id}"), app)
}

type Command = (&'static str, &'static str, fn(&mut Window, &mut Tx));
const COMMANDS: &[Command] = &[
    ("New Window", "mod+n", Window::new_window),
    ("Close Window", "mod+w", |_, tx| tx.close_window()),
    (
        "Toggle Component Gallery",
        "mod+shift+g",
        Window::toggle_gallery,
    ),
    ("Restart", "mod+shift+r", |_, tx| tx.relaunch()),
];

// Also handle desktops without a native menu host.
fn on_key(state: &mut Window, event: &KeyEvent, tx: &mut Tx) -> bool {
    for &(_, shortcut, action) in COMMANDS {
        if shortcut
            .parse::<Chord>()
            .expect("valid chord")
            .matches_tx(event, tx)
        {
            action(state, tx);
            return true;
        }
    }
    false
}

impl Window {
    fn new_window(&mut self, _: &mut Tx) {
        let size = self.native.desktop.borrow().sizes[&self.native.id];
        rune::open_window(window(&self.native.desktop, size, self.show_gallery));
    }
}

#[cfg(test)]
impl Native {
    pub(super) fn test() -> Self {
        Self {
            id: 1,
            desktop: Rc::new(RefCell::new(Desktop {
                prefs: Prefs::memory(),
                sizes: BTreeMap::from([(1, DEFAULT_SIZE)]),
            })),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn desktop() -> Desktop {
        Desktop {
            prefs: Prefs::memory(),
            sizes: BTreeMap::new(),
        }
    }

    #[test]
    fn restores_normal_logical_sizes_even_if_windows_close_before_quit() {
        let mut d = desktop();
        let first = d.add(DEFAULT_SIZE);
        let second = d.add((768.0, 462.0));
        let mut g = WindowGeometry::from_parts((1800, 1184), 2.0, true, false, false);
        d.resize(first, g);
        g.physical_size = (2560, 1600);
        for (output, maximized, full_screen) in [
            (false, false, false),
            (true, true, false),
            (true, false, true),
        ] {
            g.has_output = output;
            g.maximized = maximized;
            g.full_screen = full_screen;
            d.resize(first, g);
        }
        d.resize(
            first,
            WindowGeometry::from_parts((0, 0), 2.0, true, false, false),
        );
        d.close(first, true);
        d.close(second, true);
        d.save();
        d.save();
        assert_eq!(
            initial_sizes(&d.prefs, None),
            [(900.0, 592.0), (768.0, 462.0)]
        );
    }

    #[test]
    fn manual_close_forgets_only_the_dismissed_windows() {
        let mut d = desktop();
        let first = d.add(DEFAULT_SIZE);
        let second = d.add((600.0, 350.0));
        d.close(first, false);
        d.close(second, false);
        d.save();
        assert_eq!(initial_sizes(&d.prefs, None), [(600.0, 350.0)]);
    }

    #[test]
    fn startup_respects_the_work_area_and_bounds_damaged_preferences() {
        let mut prefs = Prefs::memory();
        assert_eq!(initial_sizes(&prefs, None), [DEFAULT_SIZE]);
        prefs.set(SIZES, &vec![(0.0_f32, -1.0_f32)]).unwrap();
        assert_eq!(
            initial_sizes(&prefs, Some((800.0, 540.0))),
            [(800.0, 540.0)]
        );
        prefs
            .set(SIZES, &vec![DEFAULT_SIZE; MAX_RESTORED + 1])
            .unwrap();
        assert_eq!(initial_sizes(&prefs, None).len(), MAX_RESTORED);
    }

    #[test]
    fn menu_and_keyboard_accelerators_are_valid() {
        for &(_, shortcut, _) in COMMANDS {
            shortcut.parse::<rune::Shortcut>().unwrap();
            shortcut.parse::<Chord>().unwrap();
        }
    }
}
