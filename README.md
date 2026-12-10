# Highstate

Highstate Designer is being brought to a native client built on [Rune](https://github.com/anomalyco/rune). The goal is to open a Highstate project, edit its Pulumi architecture on a canvas, and inspect component state and operation history. This checkout still includes the inherited desktop shell and agent-session UI.

- [Highstate documentation](https://highstate.io)
- [Highstate changelog](CHANGELOG.md)
- [Upstream (anomalyco/opencode-rune)](https://github.com/anomalyco/opencode-rune)
- [Where to contribute](AGENTS.md#upstream-behaviour): OpenCode Rune is the foundation of the Highstate client. Adapt it for Highstate here. Fixes for bugs in Rune itself belong upstream; maintainers decide whether to open an upstream PR.
- [License](LICENSE) and [third-party notices](THIRD_PARTY_NOTICES.md)

## Run locally

```sh
cargo run --locked --profile dev-fast -p highstate-desktop
```

Highstate opens to a standalone placeholder. See [Trying Highstate](docs/trying-highstate-rune.md)
for the browser build and opt-in desktop development tools.

## Contributing

Use [`/feature`](.opencode/commands/feature.md) to plan Highstate changes. The
finished plan ends with a `/goal` command you can copy to start the work. Ordinary
PR builds start only after the [Rune freshness check](docs/upstream-sync/README.md#pr-check-order)
and both independent reviews (correctness and architecture) pass. If the Rune
import is overdue, update Rune in a separate PR first. Every import gets a
dedicated compatibility review, even if it merges cleanly. Fix affected
Highstate consumers in that PR before landing it.

### Commits and pull requests

- Keep each PR to one coherent change. Include the documentation and changelog
  for that change; split unrelated changes into separate PRs. Use any
  intermediate commits that help reviewers follow the work.
- Write the PR title and final commit subject in English as
  `type(scope): describe the change`, following Rune's usual style. Use
  `feat`, `fix`, `docs`, `perf`, `refactor`, or `chore` as appropriate.
  Add a scope when it helps: `fix(web): isolate installed workspace profiles`.
- Use **Squash and merge** for every PR. Use the PR title as the subject of
  the resulting commit on `main`.
  [Rune imports](docs/upstream-sync/README.md#rune-imports-and-pr-review)
  also land as one commit, with the exact upstream revision recorded in `rune.rev`.
