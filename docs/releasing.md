# Building and packaging Highstate

For a local build, see [Trying Highstate](trying-highstate-rune.md). Highstate does not publish to Anomaly’s release service or use it for desktop updates.

The Linux packaging workflow can be dispatched in this repository when its configured runners are available:

```sh
gh workflow run highstate-rune-linux-build.yml -R highstate-io/highstate-rune -f ref=main
```

## What CI builds

For matching same-repository PRs into `main`, the [PR workflow](../.github/workflows/highstate-rune-pr-build.yml) starts a worker after review passes. Open **Details** on the **Highstate PR Build / PR #…** status to find the selected desktop packages or WebGPU build in the worker's artifacts.

The standalone [web workflow](../.github/workflows/highstate-rune-web.yml) uploads the WebGPU build on pushes to `main` and on manual dispatch. These workflows produce build artifacts; none signs with release credentials, deploys or publishes a release.

Keep release credentials out of build jobs. A signing job must verify the artifact against the digest from the build job before signing it.

Desktop updates have no Highstate release feed.

## Changelog

[`CHANGELOG.md`](../CHANGELOG.md) is the Highstate changelog. Keep current
changes under `Unreleased`. When a Highstate release is published, move those
entries under its version and date.

- Under `Highstate`, add a short entry in the PR that changes behaviour or
  compatibility. Describe the effect on users, plugin authors, or contributors.
  Call out breaking changes and link to migration steps when applicable. Omit
  internal refactors and routine maintenance that change none of these things.
- Under `Upstream`, record each merged Rune import in a changelog-only
  follow-up PR. Use one line, `Updated OpenCode Rune to <short SHA>.`, with the
  short SHA linked to the full commit from
  [`rune.rev`](upstream-sync/rune.rev) as landed by that import. Leave upstream
  release notes and individual changes in Rune’s history.
