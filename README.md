# Highstate

Highstate is a standalone Rust application for macOS, Windows, Linux and the web.
It uses [Rune](https://github.com/anomalyco/rune/tree/0762f0724dee1661040455f44d7d7178e71410d8)
and Rune Kit directly. The current build includes a launch screen, native window
management and an interactive component gallery. It runs without a project, account
or backend. The Designer canvas and project connection are planned for later builds.

The original [PNG](assets/branding/highstate-splash.png) is embedded in the binary.
The same view runs on desktop and in WebAssembly, follows the system appearance and
fits the artwork inside the window with 24 logical pixels of padding, up to 720 wide.

## Component gallery

Click the Highstate logo, or focus it with Tab and press Enter. To open the
gallery directly, run `cargo run --locked -- --gallery` or visit
[`/?gallery`](http://127.0.0.1:8080/?gallery) on the local web server below.
On desktop, **View → Toggle Component Gallery** and the shortcut below switch
the current window between views. On narrow screens the top-left menu contains
the section list and **Launch screen**.

- **Overview** has live examples. The card titles open the corresponding sections.
- **Buttons**, **Fields**, **Selection** and **Overlays** share sample values.
  Try editing a name, picking an environment, toggling the grid, or right-clicking
  **Menu**. Escape dismisses a menu or dialog. **Reset** asks for confirmation.
- **Colors**, **Typography**, **Layout** and **Icons** show the design tokens.
  Click a color to copy its hex value or an icon to copy its name.

The three appearance controls select System, Light or Dark for this gallery
window. The gallery respects the system's increased contrast setting. Each
window starts with independent sample data and follows the system by default.
Reset preserves the appearance choice. Closing the window discards both.

The shared [UI builders](src/ui.rs), [theme](src/ui/theme.rs),
[icons](src/ui/icons.rs) and [notifications](src/ui/feedback.rs) have no
dependency on the [gallery](src/gallery.rs). The gallery supplies the example
data, event handlers and layouts for both desktop and web.

## Desktop

Install Rust with [rustup](https://rustup.rs/). The repository pins the toolchain.
Use Xcode Command Line Tools on macOS, or the MSVC C++ build tools and Windows SDK on
Windows. On Debian/Ubuntu install `build-essential` and `git` to build. Rune loads
the display libraries at runtime. For X11 install `libxkbcommon-x11-0`; for Wayland
install `libwayland-client0` and `libxkbcommon0`. GPU rendering also needs
`libvulkan1` and a Vulkan driver such as `mesa-vulkan-drivers`.

```sh
cargo run --locked
cargo build --locked --release --bin highstate
```

The executable is `target/release/highstate` (`highstate.exe` on Windows).
On macOS, `python3 scripts/macos.py` wraps it in `dist/Highstate.app` with its icon
and an ad-hoc signature. The development bundle is not notarized. On Linux and
Windows, run `python3 scripts/dependencies.py` after the release build to put
`THIRD_PARTY_NOTICES.txt` next to the executable. If you specified a `--target`
triple for Cargo, pass the same option to the script. The macOS and web packaging
scripts include notices automatically. Packaging requires Python 3.11 or newer.

| Action | macOS | Windows / Linux |
| --- | --- | --- |
| New Window | ⌘N | Ctrl+N |
| Close Window | ⌘W | Ctrl+W |
| Toggle Component Gallery | ⇧⌘G | Ctrl+Shift+G |
| Restart | ⇧⌘R | Ctrl+Shift+R |

Use the File menu where supported, or the shortcuts on any desktop. Restart is in
the Highstate menu on macOS. A new window inherits the current window's normal size.
On the next launch, Highstate restores up to 32 open windows at their last normal
content sizes, adjusted to fit the display. Closing windows individually leaves
only the last size for the next launch.

Window sizes are stored in `io.highstate.Designer/prefs.json` under
`~/Library/Application Support` on macOS, `%APPDATA%` on Windows, or
`$XDG_CONFIG_HOME` (default `~/.config`) on Linux. `RUNE_PREFS_DIR` overrides the
parent directory for an isolated test run.

## Web and installed PWA

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.129 --locked
python3 scripts/web.py
python3 -m http.server 8080 --bind 127.0.0.1 --directory dist/web
```

Open [localhost](http://127.0.0.1:8080/) in Chrome. The HTML shows the same PNG
while WebAssembly loads. Rune replaces it with a live canvas and uses WebGPU when
available. To install, use Chrome's **Install Highstate** command. Allow the first
online load to finish caching before disconnecting. For a cold offline check,
close Chrome, stop the HTTP server and launch Highstate from the installed apps.

Deploy the contents of `dist/web/` together over HTTPS at the root or a subpath
ending in `/`. Serve `.wasm` as `application/wasm`, JavaScript modules as JavaScript,
and revalidate `index.html` and `sw.js`. The generated `pkg-*` directories have
content-based names and include the full Inter font files for offline text.
The service worker verifies each asset before adding the
complete build to a cache scoped to the installation URL. A new version activates
after the previous version's windows and tabs close. Clearing site data removes
the offline copy.

## Verification

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo clippy --locked --target wasm32-unknown-unknown --all-targets -- -D warnings
```

After building the web app, run the browser check with Google Chrome installed
and `playwright==1.66.1` and `Pillow==13.0.0` in a Python virtual environment:

```sh
python3 scripts/test_web.py
```

The check uses a disposable Chrome profile. It verifies both themes and exercises
the gallery with pointer and keyboard input. It then stops the server, reopens
Chrome, and checks offline launch, bookmarks, touch navigation, text input and
on-demand loading of the cached fonts.
Screenshots go to `dist/screenshots/`. The Rust tests cover control accessibility,
focus, layout, contrast, clipboard actions, notification timing and window sizes.

The [build workflow](.github/workflows/build.yml) publishes development artifacts
for Apple Silicon, Windows x64, Linux x64 and the web. For a desktop smoke test,
open two windows, resize each differently, restart, then close one and quit.
Verify both sizes after restart and just the remaining window after relaunch.
