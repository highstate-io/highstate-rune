# Highstate Changelog

Changes to Highstate are listed here. Rune imports have their own section.

## Unreleased

### Highstate

- Desktop and web now open directly to a static Highstate splash image. Desktop saves its window
  preferences separately from session tools, so their saved sessions, drafts, and pending profile
  imports stay intact. The web app still works offline after its first installation.
- The desktop and web clients use Highstate branding. On Windows, Highstate
  registers its own URL scheme, leaves `opencode://` to OpenCode, and offers
  **New Window** in its taskbar menu.
- Removed the embedded Chromium browser. External links and OAuth still open in
  the system browser. When restoring a workspace, Highstate drops retired
  browser tabs and keeps the remaining panels.
- The plugin host requires contract 2.x. Plugins using 1.x must follow the
  [migration guidance](crates/highstate-plugin-spec/docs/writing-a-plugin.md#1-lay-out-the-folder).
- Highstate no longer treats internal server artifact URLs as file paths or
  offers to open them in the browser. The reply menu can still copy them.
  Verified file links and the Details panel's configuration and skill actions
  still open files whose paths match an artifact URL.
- Saved Highstate tool previews keep their format across upgrades and rollback.
  Server metadata cannot override the client-recorded result in new previews.
- Highstate’s web preferences and legacy sign-in records are separate from Rune’s.
  Each deployment path has its own installed PWA identity. Offline updates
  verify the new bundle before switching versions, including when a static
  host serves WebAssembly with a missing or incorrect MIME type. The first tab
  offers to reload into the verified offline copy, or reports that offline
  setup failed. Tabs using that copy can still load their language catalogs
  and other packaged assets after a deployment. While
  a tab stays open, a newer verified update replaces the previous waiting
  build's cached files without removing the active build. See the
  [web upgrade instructions](docs/trying-highstate-rune.md#browser-and-installed-web-app).
- `/feature` plans end with a ready-to-copy `/goal` that states the outcome
  and how to verify it. Ordinary PR builds
  wait for the Rune freshness check and independent correctness and architecture
  reviews. An overdue Rune import is handled in its own PR.
- Each required PR review pass has 25 minutes to finish. When the CLI times out
  or exits with an error, the job log reports the pass's progress without
  printing review contents.
- PR reviews use ExetRouter's Responses WebSocket transport and keep their
  evidence in context, avoiding the separate summarization request that
  interrupted long review passes.
- PR reviews wait briefly for GitHub to publish the completed status job's
  setup steps, reducing retries when GitHub reports job completion first.
- Reviewed PR builds can run on Windows and report the worker's result even
  when GitHub omits its completion event.
- Every PR lands as one squash commit. Rune imports record the upstream SHA
  and get a compatibility review before builds, even when Git merges cleanly.
  Required changes to Highstate callers land with the import.

### Upstream

- OpenCode Rune fork point: [`f9f9b93ac`](https://github.com/anomalyco/opencode-rune/commit/f9f9b93ac9d2f3d7fb8ff90cbac1558bb08c64c7).
- Updated OpenCode Rune to [`30a750688`](https://github.com/anomalyco/opencode-rune/commit/30a7506883f13e16b414cb65f26569a0911a8fad).
