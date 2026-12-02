# Profile-guided optimisation

The `<target>.profdata` files contain LLVM execution counts. The matching `<target>.txt` records the training commit, Rune revision, toolchain and workload. The bundled profiles were trained on shell and agent-session workloads; they are not measurements of the Designer canvas. Profile usefulness depends on symbol names and control flow, both of which can change after a crate rename or Rune update.

- **Windows x64:** [release.ps1](../scripts/release.ps1) applies the target profile. Refresh it with `pwsh apps/desktop/scripts/pgo.ps1 -Train "<training command>"`. The command receives an instrumented executable and a directory for raw profiles. Keep its stamp with the resulting profile.
- **Apple silicon:** [build-app.sh](../scripts/build-app.sh) supports `OPENCODE_RUNE_PGO_TRAIN=1` for instrumentation and `OPENCODE_RUNE_PGO_USE=0` for an unprofiled comparison. From the matching checkout, run `apps/desktop/scripts/pgo-train-macos.sh <training.app> [<server URL>]` to refresh counts, stamp and startup order. Do not distribute the instrumented build.
- **After a dependency update:** `scripts/pgo-rekey.mjs` can match profile counts to names in a newly instrumented executable. Retrain if too few functions match.

## Train locally on Apple silicon

From the repository root, build into a fresh output directory and train the resulting bundle using the same checkout. The default training workload uses fixtures and needs no bundled CLI:

```sh
rustup component add llvm-tools
out=$(mktemp -d)
OPENCODE_RUNE_VERSION=0.0.1 OPENCODE_RUNE_BUILD_CHANNEL=local OPENCODE_RUNE_BUNDLE_CLI=0 \
  OPENCODE_RUNE_PGO_TRAIN=1 apps/desktop/scripts/build-app.sh "$out"
apps/desktop/scripts/pgo-train-macos.sh "$out/Highstate.app"
```

The [PR workflow](../../../.github/workflows/highstate-rune-pr-build.yml) considers same-repository PRs targeting `dev` that match its path filters. On a matching macOS job, a head branch containing `order-train` selects instrumentation. Opening a draft or naming the branch this way does not produce an artifact for a PR into `main`.

## Startup order

The macOS linker wrapper [link-order.sh](../scripts/link-order.sh) groups startup functions using `startup-order.txt`. On Linux x86_64, [link-order-linux.sh](../scripts/link-order-linux.sh) prefers `startup-order-linux.txt`. Check the link log for how many listed functions still match. To refresh an order from temporal profiles, use [startup-order.sh](../scripts/startup-order.sh) and the building Rust toolchain’s LLVM tools. Set `OPENCODE_RUNE_LINK_ORDER=0` for a comparison without ordering.

To refresh the Linux list from the repository root, specify its output path; the script defaults to the macOS list:

```sh
OPENCODE_RUNE_ORDER_OUT=apps/desktop/pgo/startup-order-linux.txt \
  apps/desktop/scripts/startup-order.sh /path/to/linux/launch-*.profraw
```
