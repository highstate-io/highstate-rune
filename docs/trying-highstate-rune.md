# Trying Highstate

Build Highstate from this checkout:

```sh
cargo run --locked --profile dev-fast -p highstate-desktop -- --live
```

To use an existing OpenCode server without managing its process, append `--server <url>`. On macOS, `apps/desktop/scripts/dev.sh` builds and installs `~/Applications/Highstate.app`. The app uses its own profile. The embedded browser needs a separate engine; see [browser-pane](../crates/browser-pane/README.md) for its build-specific download and local development options.
