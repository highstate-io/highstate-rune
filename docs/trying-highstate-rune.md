# Trying Highstate

Build Highstate from this checkout:

```sh
cargo run --locked --profile dev-fast -p highstate-desktop -- --live
```

To use an existing OpenCode server without managing its process, append `--server <url>`. On macOS, `apps/desktop/scripts/dev.sh` builds and installs `~/Applications/Highstate.app`. The app uses its own profile.

## Browser and installed web app

Build and serve the browser client with `pwsh scripts/web.ps1`. The packaged files can also be hosted under a path on an existing origin.

The installed app's identity is its launch URL: for example, `/team-a/?pwa=highstate` and `/team-b/?pwa=highstate` are separate installations on the same origin. The manifest omits `id` so the browser uses the mount-relative `start_url`; a relative `id` would resolve from the origin root. The `pwa=highstate` marker distinguishes Highstate from Rune, and the app opens normally at the mount. Install from the desired mount to get the new identity; an existing shortcut with the former identity may remain alongside it.

Earlier Highstate web builds used the same preference keys as Rune. Highstate starts fresh for those ambiguous settings, including window layouts and plugin trust. It does not import Rune credentials or trust. Existing Highstate-owned settings, saved sign-ins, and IndexedDB data keep their storage names. Separate PWA installations do not partition a browser tab's same-origin storage; use separate origins if the mounts also need separate browser profiles.
