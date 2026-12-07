# Highstate

Highstate Designer is being brought to a native client built on [Rune](https://github.com/anomalyco/rune). The goal is to open a Highstate project, edit its Pulumi architecture on a canvas, and inspect component state and operation history. This checkout still includes the inherited desktop shell and agent-session UI.

- [Highstate documentation](https://highstate.io)
- [Highstate changelog](CHANGELOG.md)
- [Upstream desktop client](https://github.com/anomalyco/opencode-rune)
- [Contribution boundary](AGENTS.md#upstream-behaviour): we maintain only Highstate's changes. OpenCode Rune is a trusted dependency maintained by its own team; its code stays read-only even in this fork.
- [License](LICENSE) and [third-party notices](THIRD_PARTY_NOTICES.md)

## Run locally

```sh
cargo run --locked --profile dev-fast -p highstate-desktop -- --live
```

To use an existing OpenCode server for the agent integration, pass `--server <url>`.

## Contributing

Use [`/feature`](.opencode/commands/feature.md) to plan Highstate changes. The
finished plan ends with a `/goal` command you can copy to start the work. Ordinary
PR builds start only after the [Rune freshness check](docs/upstream-sync/README.md#pr-check-order)
and both independent reviews (correctness and architecture) pass. If the Rune
import is overdue, update Rune in a separate PR first.
