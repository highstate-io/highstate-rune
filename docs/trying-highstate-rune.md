# Trying Highstate

Build Highstate from this checkout:

```sh
cargo run --locked --profile dev-fast -p highstate-desktop
```

On macOS, `apps/desktop/scripts/dev.sh` builds and installs `~/Applications/Highstate.app`.
Highstate opens to a static placeholder. Use **File → New Window** (⇧⌘N) on macOS or Ctrl+Shift+N on Windows and Linux to open another one. Windows reopen where you left them. On the first standalone launch, Highstate can copy positions and sizes from its older SQLite profile. It saves standalone window preferences in a separate database. Session data and any pending profile import stay with the developer session tools.

If the older profile cannot be read within the startup budget, Highstate uses provisional placement. A read that finishes in the background saves the recovered placement for the next launch, without changing the open windows. If the read fails, Highstate retries on the next launch. Both paths preserve later window list changes and moves or resizes reported by the window manager, including moving a maximized or full-screen window to another display. The first drawn size provides a resize baseline even when the window manager has yet to report a position. Filling in a missing coordinate or display alone does not count as a move.

Highstate reads a closed legacy profile in place, including databases that retain an empty WAL. If the WAL has frames, it reads a bounded snapshot in memory (up to 256 MiB for the database and 64 MiB for the WAL). Larger WAL-backed profiles remain eligible for a retry once the old app has checkpointed and closed its database. Highstate does not make a disk copy of the session profile.

The registered Highstate URL scheme can open a new window. On Windows, the standalone shell publishes **New Window** to the taskbar menu. Project and session links display a notice in the standalone app. Windows notification bodies and buttons use COM to reach the session tools. A legacy notification URL can reach a running session-tools instance, but cannot start one.

Highstate does not publish a desktop update feed. A supported desktop package built in debug mode with an explicit test feed checks after the first frame. To check manually in that configuration, use **Check for Updates…** from the macOS app menu or Ctrl+Shift+U on Windows and Linux. On macOS and Windows, the standalone shell owns updates. If the final restart check requires an external download instead, Highstate asks for confirmation in the same window. On Windows, close the session tools before installing an update.

For desktop development on the inherited session tools, use `--live` for the local OpenCode service or `--server <url>` to attach to an existing server. `--fixture <path>` and `--scene <name>` are available for development and captures. The modes use separate databases (`standalone/window.sqlite` and `opencode.sqlite`). On Windows and Linux, launches reach the requested mode even when the other mode is open. On macOS, quit the running app bundle before reopening it in another mode.

Use `--session <id>` to open a specific session in the developer tools. Add `--server <url>` to select an existing server explicitly.

## Browser and installed web app

Build and serve the web app with `pwsh scripts/web.ps1`. The packaged files can also be hosted under a path on an existing origin. The web app opens directly to Highstate; old OpenCode server and session links are ignored.

An upgraded standalone page expires the old `highstate-rune-signin` cookie at its browser-visible mount before loading its assets. Standalone hosts can also send `Set-Cookie: highstate-rune-signin=; Path=/your-mount/; Max-Age=0; SameSite=Strict` on the index response (add `Secure` on HTTPS). Use the public mount path even if a proxy strips it, and omit this header for legacy bridge deployments. A browser can still send the cookie on its first navigation.

The installed app's identity is its launch URL: for example, `/team-a/?pwa=highstate` and `/team-b/?pwa=highstate` are separate installations on the same origin. The manifest omits `id` so the browser uses the mount-relative `start_url`; a relative `id` would resolve from the origin root. The `pwa=highstate` marker distinguishes Highstate from Rune, and the app opens normally at the mount. Install from the desired mount to get the new identity; an existing shortcut with the former identity may remain alongside it.

Highstate keeps its own browser preferences and IndexedDB, separate from Rune. Standalone leaves legacy local-storage sign-in records unused and expires the mount's password cookie as described above.

Each mount manages its own Highstate service-worker cache; browser preferences are still shared across Highstate mounts on the same origin. Use separate origins for separate browser profiles.

Highstate installs the replacement service worker only after it verifies and caches the shell and its packaged assets, including every language catalog, font, dictionary and sound. A tab using the verified bundle can switch languages after a deployment without fetching a catalog from the new build. If files are missing or belong to a different build, the existing worker keeps serving its cached version and the browser can retry online. A verified update waits for the previous worker’s tabs and app windows to close. Close them all and reopen Highstate to use the update. The first visit loads directly from the server. Once the worker for that mount activates, Highstate offers to reload into the offline shell, even if a parent mount still controls the current tab. You can dismiss that prompt and keep working; the next normal navigation picks up the verified shell. After activation, Highstate reclaims an old WebAssembly file only when the cached page and build hash identify it as Highstate at that exact mount. Other legacy cache entries are left for the browser to evict.

If the page starts online but its offline files could not be installed, Highstate shows **Offline copy unavailable**. Reopen Highstate while online to try again. A failed update leaves the previous verified copy available.

While a worker controls the page, the page, JavaScript, and WebAssembly all come from its cached shell, even online. Chrome may compile more WebAssembly on startup this way, but the installed app can launch while an update is incomplete.

If the browser clears the offline cache, reopen Highstate online. The active worker restores each requested shell file only if it matches the installed build. An online launch restores the files it uses for subsequent offline launches; unrequested files still need an online visit. If the server only has newer files, the old worker rejects them and checks for an update. Close the other Highstate tabs and windows, then reopen once the update is installed.

For the first upgrade from a legacy Highstate worker that fetched WebAssembly online, keep the exact deployed `app_bg.wasm` (including any Brotli copy) and its matching JavaScript at their existing URLs. Copy the complete previous compatible Highstate bundle, replace its `manifest.webmanifest` with `apps/web/pwa/manifest.webmanifest` from this checkout, then run `node scripts/web-page.mjs <bundle> --bridge` on the copy. Bridge mode preserves the legacy `index.html` so its sign-in page and the retained Wasm use the same preferences. It verifies their build ID and requires the catalogs advertised by that page. The packager resolves local icon URLs from the copied manifest and requires those files to be present in the bundle. The packager removes stale Brotli and gzip copies of the page, worker and manifest; it preserves the compressed Wasm and JavaScript. Deploy that bridge without replacing the compiled assets. Packaging checks the relative static imports and re-exports reachable from `app.js`, including the snippet imports emitted by `wasm-bindgen --target web`. It does not execute modules or validate dynamic imports. Close and reopen the app, then verify the bridge worker controls the reopened page before deploying a different module at the same URL. The new bundle cannot identify or restore the module an older browser expects. If you cannot verify that all legacy clients have switched, keep serving the legacy bundle and deploy the new version on a separate origin or at a mount outside the legacy worker’s scope.
