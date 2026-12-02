# Trying Highstate

Build Highstate from this checkout:

```sh
cargo run --locked --profile dev-fast -p highstate-desktop -- --live
```

To use an existing OpenCode server without managing its process, append `--server <url>`. On macOS, `apps/desktop/scripts/dev.sh` builds and installs `~/Applications/Highstate.app`. The app uses its own profile. Browser Engine is a separate upstream download.

## Send feedback with Scrawl (macOS)

Scrawl records your screen, voice, cursor clicks, and drawn marks into a bundle an agent or teammate can act on right away.

1. Install Scrawl once from [scrawl.kitlangton.com](https://scrawl.kitlangton.com) or with Homebrew:
   ```sh
   brew install --cask kitlangton/tap/scrawl
   ```
2. Focus the **Highstate** window you are testing and press `⌥⇧S` to start recording (or hold `⌥⇧S` to pick a single window).
3. Show the issue, draw on the part that looks wrong, explain what you expected out loud, and press `⌥⇧S` again to finish.
4. From Scrawl's review window, copy the capture or export an `.mp4`, then paste it on the PR thread or attach it to a GitHub issue with the PR number (shown on the Dock icon badge).
