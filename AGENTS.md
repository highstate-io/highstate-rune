# Highstate (`highstate-rune`)

## What we are building

We forked [OpenCode (Rune)](https://github.com/anomalyco/opencode-rune) to build the **Highstate client**. Its primary purpose is to let people create, edit, and inspect infrastructure architecture built on Pulumi. This is not an OpenCode client or an agent chat.

The central workflow is the Highstate Designer: open a project, explore its architecture on the canvas, add or connect components, edit their configuration, and inspect their state and operation history. We are bringing the existing Highstate Designer work into this Rune application. Treat that workflow as the product direction, not as a claim that every editing feature is already implemented.

Reuse upstream capabilities where they serve the Designer. For example, an agent can help explain a selected component or propose a change in the context of the open project. Opening a chat or connecting an OpenCode server must not be a prerequisite for working with the architecture. When choosing a default screen, navigation path, or interaction, start from the project and its architecture.

`highstate-io/highstate-rune` houses **Highstate** (`apps/desktop`, `apps/web`, `apps/installer`) and the shared Rust crates (`crates/*`) that any Rune app can embed by git dependency.

## Layout (Progressive Disclosure)

Start at the top and go deeper only when a feature needs lower-level control. See [`ARCHITECTURE.md`](ARCHITECTURE.md) for the complete crate inventory, dependency graph, and "Which file do I touch?" wiring guide.

- **`plugins/`** (Tier 1 — default): `--!strict` Luau plugins targeting `highstate-plugin-spec`, hot-reloaded in place with zero Rust edits.
- **`features/`** (Tier 2): decoupled Rust feature crates (`highstate-feature-*`) with zero cross-feature dependencies and non-generic `&mut dyn *Host` boundaries. Scaffold new plugins or features with `scripts/new-feature.sh` (or `pwsh scripts/new-feature.ps1`).
- **`crates/`** (Tier 3): shell kernel (`highstate-kernel`), bottom-layer UI design-system foundation (`highstate-ui`, zero `session-view` dependency), headless runtime (`highstate-runtime`), platform/storage/search/i18n/plugin-runtime libraries, and embeddable crates (`session-view` built on `highstate-ui`, `highstate-code-view`, `highstate-kit`, `rune-parts`, `terminal`, `office-preview`, `project-icon`, `hex-client`, `otlp-lite`). Keep `session-view` free of `highstate-desktop`-only window/tab/sidebar assumptions and `highstate-kit` free of app-specific concepts so other Rune apps can embed them directly.
- **`apps/`** (Tier 4):
  - `apps/desktop` (`highstate-desktop`): shared desktop library (`highstate_desktop`) plus thin native binary (`main.rs`), organized into root entry/wiring files and domain folders (`shell/`, `session/`, `workspace/`, `surfaces/`, `dialogs/`, `plugin_host/`, `stories/`). Legacy `App` fields are clustered in `shell/app_state.rs`; new feature state goes in `highstate_kernel::StateSlots` and modal dialogs, Escape layers, commands, and per-frame polls register in `Feature::register`.
  - `apps/web` (`highstate-web`): thin `wasm32`/WebGPU browser entrypoint depending directly on `highstate-desktop` with zero duplicated `features/*` dependencies.
  - `apps/installer` (`highstate-rune-setup`): Windows per-user setup bootstrapper.
  - `apps/desktop-thin` + `apps/desktop-library`: a packaged Windows build is a thin `highstate-desktop.exe` that loads the app from `highstate-desktop.dll` beside it (`apps/installer/scripts/package.ps1`); `cargo run` and the other platforms build the one-file exe of `apps/desktop`.

Rune comes from `anomalyco/rune` as a git dependency pinned in the root `Cargo.toml`. Keep every `anomalyco/rune` dependency and patch on the same rev (enforced by `scripts/arch-check.sh`).

## Verification

Build and run the affected workflow in the app. Use a story or `--fixture` for repeatable sample data. The current architecture check rejects Rust test modules and test files; stories and fixtures are application features.

## Working here

- Follow the [commit and PR rules](README.md#commits-and-pull-requests).
  Every PR lands with **Squash and merge**, including Rune imports.
- In PRs that change Highstate behaviour or compatibility, add an `Unreleased`
  entry to [`CHANGELOG.md`](CHANGELOG.md). Follow the
  [changelog rules](docs/releasing.md#changelog) for wording and Rune imports.
- **Before pushing (cheap guardrails):** run `scripts/guardrails.sh` (macOS/Linux/Git Bash) or `pwsh scripts/guardrails.ps1` (Windows PowerShell). Requires Bun or Node.js 18+ (no Python) and exits non-zero on any failure. Full rule list and conventions live in [`ARCHITECTURE.md`](ARCHITECTURE.md):
  - `scripts/arch-check.sh`: enforces resolved transitive downward crate layers and zero cycles (`cargo metadata`), zero cross-feature deps, core-crate isolation (temporary exceptions in `scripts/arch-check-exceptions.txt`), core/feature `#![forbid(unsafe_code)]` (including `highstate-platform`), `<= 10` root `.rs` files in `apps/desktop/src/`, `struct App` `<= 94` effective fields (counting through `shell/app_state.rs` and any `Tracked` wrappers), `apps/web` depending directly on `highstate-desktop` with zero duplicated `features/*` deps, zero automated tests (`#[test]`, `#[cfg(...test...)]`, `tests.rs`, `*_tests.rs`, `*_test.rs`, `tests/`), hard `<= 800`-line cap in `apps/desktop/`, `features/`, and hand-written workspace `crates/`, zero `use crate::*;` wildcards in `apps/desktop/src/`, `highstate-feature-*` naming, workspace manifest completeness, a single `anomalyco/rune` rev pin, and `--!strict` built-in Luau plugins.
  - `scripts/file-size.sh`: repo-wide line-count monitor and 1,500-line ratchet across every tracked `.rs` file under `apps/`, `crates/`, and `features/` (including `apps/web/`, `apps/installer/`, and generated files outside `arch-check.sh` Rule 8); warns `> 800`, errors `> 1500` unless ratcheted in `scripts/file-size-exceptions.txt`.
  - `scripts/folder-shape.sh`: enforces prefix-family subfolders and folder breadth (`> 40` warn, `> 60` error).
  - `scripts/dialog-size.sh`: every dialog takes an `highstate_ui::dialog::DialogSize` preset (re-exported as `session_view::dialog::DialogSize`; `Normal` 480 × 368, `Tall` 480 × 600, `Large` 680 × 600, `XLarge` 880 × 680; `highstate_ui::widgets::{sized, sized_modal}`, re-exported as `crate::widgets` in `apps/desktop`), never its own width or height.
  - `scripts/tables-check.sh`: checks `apps/desktop/src/stories/order.rs` against `STORY_LIST`, `apps/desktop/src/shell/commands/order.rs` against registered built-in commands, `crates/opencode-i18n/locales/rune/*.json` coverage and unknown keys against `en.json`, and `cargo run -q -p highstate-plugin-spec -- --check` against `contract.json`.
  - `scripts/guardrails/cursor-allow.mjs`: record cursor overrides, links and selectable text in `scripts/cursor-allow.txt` with their interaction rationale. The check validates paths, kinds and counts.
- **Slow / compile checks (run separately):**
  - `scripts/clippy.sh`: zero clippy diagnostics (`-D warnings`) across the workspace and each feature set that compiles different code.
  - `cargo check -p session-view --examples`: keep `session-view`'s standalone examples building.
  - `pwsh scripts/web.ps1 -Check`: checks the `wasm32` browser build (`highstate-web`) and runs `scripts/web-clock.ts` to keep `std::time::Instant` and `SystemTime::now` out of the browser build.
- Fast local loop & profiles: `scripts/dev-fast.sh` / `pwsh scripts/dev-fast.ps1` with Luau `--plugin-hot` (see [`docs/fast-builds.md`](docs/fast-builds.md)); macOS `.app` install via `apps/desktop/scripts/dev.sh` (`apps/desktop/scripts/bundle.sh` / `scripts/mac-app`).
- Convention: keep personal paths (`/Users/<real-name>`), tailnet hostnames (`*.ts.net`, except `*.example.ts.net`), real session IDs, and credentials out of code, scripts, and commits.

## Upstream behaviour

Use OpenCode source as a reference when maintaining an inherited integration or diagnosing a compatibility issue. Design Highstate screens and interactions around the Designer workflow described above. An upstream UI, shortcut or state machine is not a product requirement.

**OpenCode Rune is the foundation of the Highstate client.** Adapt inherited
code in this fork when a Highstate requirement calls for different behaviour.
If a bug already exists at the pinned Rune revision and the PR introduces no
Highstate-specific regression, cite the upstream path, lines and SHA. Ask to
withdraw a fork-local fix if the PR contains one. Maintainers decide separately
whether to open a PR in [OpenCode Rune](https://github.com/anomalyco/opencode-rune);
agents and CI do not open one automatically. A merged fix comes into Highstate
through a Rune import.

- Establish ownership at the level of the changed behaviour: compare with the
  imported revision in [`rune.rev`](docs/upstream-sync/rune.rev), following
  renames if necessary. A renamed crate, edited comment, neighbouring hunk or
  Highstate call site does not make the inherited implementation ours.
- For example, if the Highstate installer writes the wrong receipt, fix it
  here. If Rune's directory replacement fails in OpenCode Rune itself,
  fix that algorithm upstream.
- Apply this boundary to humans, agents, subagents and CI. A review finding
  must identify the Highstate change that causes the problem. Request changes
  if a PR contains even one unrelated improvement, refactor or fix to
  inherited Rune behaviour, including in an otherwise valid Highstate PR.
  Cite the changed path and lines, the matching implementation at the exact
  imported Rune SHA (following renames), and why the edit serves no specific
  Highstate requirement. Say exactly which edit to withdraw. Do not repair it.
  Any reviewer finding such an edit blocks the PR. Every Rune import also
  requires a compatibility review of Highstate consumers, even if Git reports
  no conflicts. Include necessary Highstate adaptations in the import.
  If Highstate is waiting on a Rune fix, link the upstream PR when available.

See [Rune imports and PR review](docs/upstream-sync/README.md#rune-imports-and-pr-review)
for how the review diff is calculated.

Use the project OpenCode command `/feature <desired behaviour>` for a plan.
When replacing a Highstate path, trace its consumers, remove obsolete wiring
and identify any compatibility behaviour that must survive. Update the
document that owns a changed fact in the same change.

## Explicit state machines

No implicit state machines. Any behaviour with modes or phases is an explicit state machine. Examples: lifecycle, connection and reconnect, streaming, send/queue/steer, drag, popovers and menus, focus, dialogs, quit, update, animation, and request/retry.

- **No encoded state:** don't encode state in combinations of `bool`s, `Option`s, timestamps, counters, `dismissed`/`pending`/`loading` flags or high-water marks.
- **Shape:**
  - One `enum State` whose variants carry only the data valid in that state, so illegal states can't be represented.
  - One transition function, `step(&mut State, Event) -> Effects`. Effects (I/O, timers, redraws, focus moves) are returned for the caller to run, not performed inside the transition.
  - Timers and async completions arrive as events.
- **Changed Highstate behaviour:** if the Highstate behaviour you change uses an implicit state machine, convert it in the same change. An adjacent inherited implementation is not part of that refactor.
