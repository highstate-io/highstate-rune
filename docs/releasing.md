# Building and packaging Highstate

For a local build, see [Trying Highstate](trying-highstate-rune.md). Highstate does not publish to Anomaly’s release service or use it for desktop updates. The signing identities, OIDC roles, registry IDs and download URLs in the inherited release workflow belong to upstream.

The Linux packaging workflow can be dispatched in this repository when its configured runners are available:

```sh
gh workflow run highstate-rune-linux-build.yml -R highstate-io/highstate-rune -f ref=main
```

## What CI builds

The Linux workflow produces unsigned artifacts, not a release. The inherited PR build targets PRs into `dev`; the web workflow also checks for `dev`. Neither is a general build check for `main`. See the [PR workflow](../.github/workflows/highstate-rune-pr-build.yml) and [web workflow](../.github/workflows/highstate-rune-web.yml) for the actual triggers.

The [signed release workflow](../.github/workflows/release.yml) still targets the upstream publishing service and credentials. It is not a way to publish Highstate. The independently distributed CEF sidecar retains its own artifact names and verification rules; see [browser-pane](../crates/browser-pane/README.md).

Keep the signing boundary intact when changing that workflow: build jobs run repository code without signing credentials. Signing jobs check out only `.github/release/` at the workflow commit and verify downloaded artifacts against the digests passed by the producing jobs.
