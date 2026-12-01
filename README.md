# Highstate

A native client for creating, editing, and exploring Pulumi infrastructure architecture in Highstate Designer, built on [Rune](https://github.com/anomalyco/rune).

- [Highstate documentation](https://highstate.io)
- [Upstream desktop client](https://github.com/anomalyco/opencode-rune)
- [License](LICENSE) and [third-party notices](THIRD_PARTY_NOTICES.md)

## Run locally

```sh
cargo run --locked --profile dev-fast -p highstate-desktop -- --live
```

To connect to an existing server without managing its process, pass `--server <url>`.
