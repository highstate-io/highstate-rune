# Trying Highstate

Build Highstate from this checkout:

```sh
cargo run --locked --profile dev-fast -p highstate-desktop -- --live
```

To use an existing OpenCode server without managing its process, append `--server <url>`. On macOS, `apps/desktop/scripts/dev.sh` builds and installs `~/Applications/Highstate.app`. The app uses its own profile.

## Browser and installed web app

Build and serve the browser client with `pwsh scripts/web.ps1`. The packaged files can also be hosted under a path on an existing origin.

The installed app's identity is its launch URL: for example, `/team-a/?pwa=highstate` and `/team-b/?pwa=highstate` are separate installations on the same origin. The manifest omits `id` so the browser uses the mount-relative `start_url`; a relative `id` would resolve from the origin root. The `pwa=highstate` marker distinguishes Highstate from Rune, and the app opens normally at the mount. Install from the desired mount to get the new identity; an existing shortcut with the former identity may remain alongside it.

Earlier Highstate web builds used the same preference keys as Rune. Highstate starts fresh for those shared settings, including window layouts and plugin trust. The address and sign-ins saved by Highstate's web sign-in page, and its IndexedDB data, keep their storage names. Credentials stored through the browser's shared credential API are no longer used.

**Before upgrading:** Open **Settings → Servers** in the old web build and note the addresses and display names of any servers you added there. Make sure you have their passwords or fresh pairing links. Those entries and their credentials were stored in the shared settings and aren't imported. After upgrading, open the same Settings page (labeled **Server** if only one server is listed), choose **Add server**, and add the entries you want to keep.

Each mount manages its own Highstate service-worker cache; browser preferences are still shared across Highstate mounts on the same origin. Use separate origins for separate browser profiles.

Highstate installs the replacement service worker only after it verifies and caches the shell and its packaged assets, including every language catalog, font, dictionary and sound. A tab using the verified bundle can switch languages after a deployment without fetching a catalog from the new build. If files are missing or belong to a different build, the existing worker keeps serving its cached version and the browser can retry online. A verified update waits for the previous worker’s tabs and app windows to close. Close them all and reopen Highstate to use the update. The first visit loads directly from the server. Once the worker for that mount activates and any sign-in choice is resolved, Highstate offers to reload into the offline shell, even if a parent mount still controls the current tab. If you did not save your password, reloading will ask you to sign in again. You can dismiss that prompt and keep working; the next normal navigation picks up the verified shell. After activation, Highstate reclaims an old WebAssembly file only when the cached page and build hash identify it as Highstate at that exact mount. Other legacy cache entries are left for the browser to evict.

If the page starts online but its offline files could not be installed, Highstate shows **Offline copy unavailable**. Reopen Highstate while online to try again. A failed update leaves the previous verified copy available.

While a worker controls the page, the page, JavaScript, and WebAssembly all come from its cached shell, even online. Chrome may compile more WebAssembly on startup this way, but the installed app can launch while an update is incomplete.

If the browser clears the offline cache, reopen Highstate online. The active worker restores each requested shell file only if it matches the installed build. An online launch restores the files it uses for subsequent offline launches; unrequested files still need an online visit. If the server only has newer files, the old worker rejects them and checks for an update. Close the other Highstate tabs and windows, then reopen once the update is installed.

For the first upgrade from a legacy Highstate worker that fetched WebAssembly online, keep the exact deployed `app_bg.wasm` (including any Brotli copy) and its matching JavaScript at their existing URLs. Copy the complete previous compatible Highstate bundle, replace its `manifest.webmanifest` with `apps/web/pwa/manifest.webmanifest` from this checkout, then run `node scripts/web-page.mjs <bundle> --bridge` on the copy. Bridge mode preserves the legacy `index.html` so its sign-in page and the retained Wasm use the same preferences. It verifies their build ID and requires the catalogs advertised by that page. The packager resolves local icon URLs from the copied manifest and requires those files to be present in the bundle. The packager removes stale Brotli and gzip copies of the page, worker and manifest; it preserves the compressed Wasm and JavaScript. Deploy that bridge without replacing the compiled assets. Packaging checks the relative static imports and re-exports reachable from `app.js`, including the snippet imports emitted by `wasm-bindgen --target web`. It does not execute modules or validate dynamic imports. Close and reopen the app, then verify the bridge worker controls the reopened page before deploying a different module at the same URL. The new bundle cannot identify or restore the module an older browser expects. If you cannot verify that all legacy clients have switched, keep serving the legacy bundle and deploy the new version on a separate origin or at a mount outside the legacy worker’s scope.
