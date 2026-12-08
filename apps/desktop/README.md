# Highstate (`apps/desktop`)

- `cargo run -p highstate-desktop` opens the standalone Highstate screen. To develop the session tools, use `cargo run -p highstate-desktop -- --live` for the local OpenCode service or `--server URL` for an existing server.
- For fast local iteration (`scripts/dev-fast.sh` / `pwsh scripts/dev-fast.ps1` with Luau `--plugin-hot`), see [`docs/fast-builds.md`](../../docs/fast-builds.md).
- `apps/desktop/scripts/dev.sh` builds (dev profile with optimized dependencies; `--release` for release), installs `~/Applications/Highstate.app`, and relaunches it in standalone mode when the binary changes.
- `cargo run -p highstate-desktop -- --fixture apps/desktop/assets/fixture.json --scene session` runs offline against the bundled fixture.

## Shared parts

Use these; don't draw your own. When one lacks what you need, extend it in its module (and its story), never a local copy beside your feature.

| Need | Use (`highstate_ui::popover`, re-exported as `crate::popover` via `src/shell/menus/popover/`) |
|---|---|
| A menu, picker or popover | `popover`: `surface`, `place`, `scrim`, `search_row`, `List` (group headers), `option` (`Opt`), `nav` for the keys. Looks: `MENU` (actions, short choices) and `LIST` (long lists with search). |
| A popover opening and closing | `popover::place` gives it the ⌘⇧K Popover knobs' entrance and exit; commits that open or close one call `popover::motion::opening` / `closing`. Story: Popover › Open and close. |
| A lit row (pointer or keys) | `popover::lit` (`p.row_active`) |
| A group's title | `popover::group_header` |
| A shortcut at a row's end | `popover::hint` (11 pt at 530, faint) |
