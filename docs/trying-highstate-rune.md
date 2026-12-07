# Trying Highstate

Build Highstate from this checkout:

```sh
cargo run --locked --profile dev-fast -p highstate-desktop -- --live
```

To use an existing OpenCode server without managing its process, append `--server <url>`. On macOS, `apps/desktop/scripts/dev.sh` builds and installs `~/Applications/Highstate.app`. The app uses its own profile.

## Browser and installed web app

Build and serve the browser client with `pwsh scripts/web.ps1`. The packaged files can also be hosted under a path on an existing origin.

The installed app's identity is its launch URL: for example, `/team-a/?pwa=highstate` and `/team-b/?pwa=highstate` are separate installations on the same origin. The manifest omits `id` so the browser uses the mount-relative `start_url`; a relative `id` would resolve from the origin root. The `pwa=highstate` marker distinguishes Highstate from Rune, and the app opens normally at the mount. Install from the desired mount to get the new identity; an existing shortcut with the former identity may remain alongside it.

Earlier Highstate web builds used the same preference keys as Rune. Highstate starts fresh for those shared settings, including window layouts and plugin trust. Highstate's saved server and sign-ins in its own local storage and cookies, and its IndexedDB data, keep their storage names. Credentials stored through the browser's shared credential API are no longer used. Each mount manages its own Highstate service-worker cache; browser preferences are still shared across Highstate mounts on the same origin. Use separate origins for separate browser profiles.

Highstate installs the replacement service worker only after it caches the complete offline shell. If installation fails, an existing worker continues serving its cached version and the browser can retry the update online. A first installation has no offline copy until caching succeeds. After the replacement takes control, Highstate reclaims an old WebAssembly file only when the cached page and build hash identify it as Highstate at that exact mount. Other legacy cache entries are left for the browser to evict.

While a worker controls the page, the page, JavaScript, and WebAssembly all come from its cached shell, even online. Chrome may compile more WebAssembly on startup this way, but the installed app can launch while an update is incomplete.
