# Building and packaging Highstate

For a local build, see [Trying Highstate](trying-highstate-rune.md). Highstate does not publish to Anomaly’s release service or use it for desktop updates.

The Linux packaging workflow can be dispatched in this repository when its configured runners are available:

```sh
gh workflow run highstate-rune-linux-build.yml -R highstate-io/highstate-rune -f ref=main
```

## What CI builds

The [PR workflow](../.github/workflows/highstate-rune-pr-build.yml) runs guardrails and packages macOS, Windows and Linux builds for matching same-repository PRs into `main`. The [web workflow](../.github/workflows/highstate-rune-web.yml) uploads the WebGPU build for matching same-repository PRs and pushes to `main`, or on manual dispatch. The workflows produce build artifacts; none signs with release credentials, deploys or publishes a release.

Keep release credentials out of build jobs. A signing job must verify the artifact against the digest from the build job before signing it.

Desktop updates have no Highstate release feed.

## Windows setup ownership

The Windows setup writes `install.json` into the bundle it installs. The receipt identifies
`highstate/desktop-rune`, the build channel (including `pr-<number>` for PR builds and `local`
when unset), the `direct` install method, and the final install path. A standalone ZIP is
portable and does not include that receipt.

Setup can upgrade an older Highstate install with the inherited `opencode/desktop-rune/dev`
direct receipt. The receipt must name the install path, and the same product's existing
Apps & features entry must list Highstate as the publisher, name that path, and point to its existing
`highstate-desktop.exe`. Setup writes the new receipt as part of replacing the bundle. Other
nonmatching receipts block replacement. The updater does not migrate legacy receipts or use
registry entries to authorize in-place updates.

When using `package.ps1 -Payload`, supply a ZIP built with the same version, channel, and product
identity as the setup wrapping it.

On Windows an explicit `OPENCODE_RUNE_UPDATE_FEED` works only in debug builds, with loopback HTTP
(`127.0.0.1`, `localhost`, or `[::1]`). Manifest and payload requests do not follow redirects or use
proxies. The manifest uses `<base>/highstate/desktop-rune/<build-channel>.json`. In-place updates
require a matching setup receipt. The helper validates the installed receipt against the incoming
build's channel and writes the staged receipt atomically with a fresh temporary file per attempt.
If an interrupted swap leaves the install root missing, recovery checks candidate receipts against
the intended root and channel before restoring a bundle, and leaves unrelated folders alone.
