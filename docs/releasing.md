# Building and packaging Highstate

For a local build, see [Trying Highstate](trying-highstate-rune.md). Highstate does not publish to Anomaly’s release service or use it for desktop updates.

The Linux packaging workflow can be dispatched in this repository when its configured runners are available:

```sh
gh workflow run highstate-rune-linux-build.yml -R highstate-io/highstate-rune -f ref=main
```

## What CI builds

The [PR workflow](../.github/workflows/highstate-rune-pr-build.yml) runs guardrails and packages macOS, Windows and Linux builds for matching same-repository PRs into `main`. The [web workflow](../.github/workflows/highstate-rune-web.yml) uploads the WebGPU build for matching same-repository PRs and pushes to `main`, or on manual dispatch. The workflows produce build artifacts; none signs with release credentials, deploys or publishes a release.

Keep release credentials out of build jobs. A signing job must verify the artifact against the digest from the build job before signing it.

Desktop updates have no Highstate release feed. The embedded CEF engine is distributed independently; see [browser-pane](../crates/browser-pane/README.md) for its source and verification rules.
