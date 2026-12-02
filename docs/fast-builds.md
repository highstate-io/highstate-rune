# Fast Builds

Keep local and multi-machine compile times, RAM usage, and `target/` churn low without changing production release quality.

## 1. Plugin edits without recompiling Rust

Most UI features belong in `plugins/*` (Luau).

- **Debug builds (non-headless):** automatically load the repository's `plugins/` folders from disk and watch them for live reload on save.
- **Release builds (or external plugin folders):** built-ins run from embedded bytecode unless loaded from disk via `--plugin-dir <path>` (or `<config>/plugins-override` / `<data>/plugins`). Pass `--plugin-hot` to watch disk-backed plugin folders and reload edits live in a running app:

```sh
# Debug build (or use scripts/dev-fast.{sh,ps1}, which pass --live --plugin-hot)
highstate-desktop --live --plugin-hot

# Prebuilt release binary watching a local plugins/ folder
highstate-desktop --live --plugin-dir ./plugins --plugin-hot
```

**Across multiple machines:** build once (or pull a dev build), sync only `plugins/` across machines, and launch with `--live --plugin-dir <path> --plugin-hot`. Zero Rust compiles on remote machines.

## 2. Fast Rust dev loop

Skip Vello, BetterOffice, Office font packs (`office`), and the standalone storybook modules under `apps/desktop/src/stories/{composer,shell,timeline}/` (`stories`) via `--no-default-features --features knobs`, skip DWARF/PDB emission (`--profile dev-fast`), and keep Luau hot reload on (default builds keep `default = ["knobs", "office", "stories"]`):

```sh
# macOS / Linux
scripts/dev-fast.sh
scripts/dev-fast.sh --server http://127.0.0.1:4096
OPENCODE_DEV_OFFICE=1 scripts/dev-fast.sh          # opt back into Word/Excel/PPT previews
```

```powershell
# Windows (pwsh)
pwsh scripts/dev-fast.ps1
pwsh scripts/dev-fast.ps1 --server http://127.0.0.1:4096
pwsh scripts/dev-fast.ps1 -Office                  # opt back into Word/Excel/PPT previews
```

The dev profile builds external dependencies at `opt-level = 1` with `debug = false`, with package overrides for rendering, decoding and search in the root [Cargo.toml](../Cargo.toml).

## 3. Profile matrix

All profiles defined in the root `Cargo.toml`:

| Profile | Key settings | Use case / scripts |
| --- | --- | --- |
| `dev` | `opt-level=0` workspace, `debug=2`, `opt-level=1` / `debug=false` deps (`opt-level=3` on hot crates) | Debugger (`lldb`/WinDbg), full stack traces, `apps/desktop/scripts/dev.sh` |
| `dev-fast` | `inherits = "dev"`, `debug=0`, `codegen-units=64` | Default local Rust iteration (`scripts/dev-fast.sh`, `scripts/dev-fast.ps1`) |
| `release-quick` | `inherits = "release"`, `lto=false`, `codegen-units=16` (`opt-level=3`, `incremental=false`) | Fast optimized iteration, quick perf checks, Linux release packaging (`.github/workflows/highstate-rune-linux-build.yml` + `apps/desktop/scripts/package-linux.sh`) |
| `release-thin` | `inherits = "release"`, `lto="thin"`, `codegen-units=16` (`opt-level=3`, `incremental=false`) | Near-release speed for perf checks and daily dogfooding |
| `perf` | `inherits = "release-quick"`, `incremental=false`, `debug=1` | Native profiler symbols without fat-LTO cost |
| `release` | `opt-level=3`, `lto="fat"`, `codegen-units=1`, `incremental=false` | Shipped binaries & PGO builds (`apps/desktop/scripts/release.ps1` on Windows x64, `apps/desktop/scripts/build-app.sh` on macOS, `apps/desktop/scripts/dev.sh --release`) |

## 4. Shared build caching, fast linkers, and disk cleanup

Configure these in your **user** `~/.cargo/config.toml` or environment — do **not** edit the repo's `.cargo/config.toml` (it pins `git-fetch-with-cli`, Windows `+crt-static`, WASM `getrandom_backend="wasm_js"` + `+simd128`, and `LIBSQLITE3_FLAGS`).

### Shared `sccache` (Windows / macOS / Linux)

Install once per machine (`cargo install sccache --locked`, `brew install sccache`, or `winget install Mozilla.sccache`), then enable in `~/.cargo/config.toml`:

```toml
[build]
rustc-wrapper = "sccache"
```

Point each machine at one shared cache backend:

| Backend | Required env vars |
| --- | --- |
| **Cloudflare R2 / S3** | `SCCACHE_BUCKET`, `SCCACHE_ENDPOINT`, `SCCACHE_REGION=auto`, `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY` |
| **LAN WebDAV** | `SCCACHE_WEBDAV_ENDPOINT` (optional `SCCACHE_WEBDAV_USERNAME`, `SCCACHE_WEBDAV_PASSWORD`) |
| **LAN Redis** | `SCCACHE_REDIS=redis://<lan-host>:6379` |

```sh
sccache --show-stats
```

External crates never build incrementally, so `sccache` shares the full dependency graph even during incremental dev builds. For cold CI or shared-cache pre-warm runs, set `CARGO_INCREMENTAL=0` so workspace crates populate the cache too.

### Fast linkers

Add the matching target block to **`~/.cargo/config.toml`**:

| OS | Linker | Install | `~/.cargo/config.toml` |
| --- | --- | --- | --- |
| **Windows** | `lld-link` | `winget install LLVM.LLVM` (or VS LLVM component) | `[target.x86_64-pc-windows-msvc]`<br>`linker = "lld-link"` |
| **Linux** | `lld` or `wild` | `sudo apt install lld clang` or `cargo install --locked wild-linker` | `[target.x86_64-unknown-linux-gnu]`<br>`linker = "clang"`<br>`rustflags = ["-C", "link-arg=-fuse-ld=lld"]` |
| **macOS** | `ld_prime` (default) / `lld` | Built into Xcode 15+ (`brew install lld` optional) | Default is fast; optional `rustflags = ["-C", "link-arg=-fuse-ld=lld"]` |

For `wild` on Linux, swap the flag to `rustflags = ["-C", "link-arg=--ld-path=wild"]`. On Windows, **never** set a global `RUSTFLAGS` env var — it overrides `.cargo/config.toml`'s `+crt-static` flags; `linker = "lld-link"` preserves them.

### Reclaim `target/` disk space

```sh
cargo install cargo-sweep --locked
cargo sweep --time 14          # prune build artifacts untouched for 14+ days
cargo sweep --installed        # prune artifacts from old rustc toolchains
```

## 5. Non-generic (`dyn`) crate boundaries

Keep `features/*` entrypoints non-generic (`&dyn Host` / `&mut dyn Host` or concrete data) rather than generic over the host type (`<H: Host>`), leaving thin `H: Host + 'static` wrappers strictly at `rune::El` / `Tx` callback edges:

| Boundary style | Where LLVM compiles feature code | Rebuild cost on `apps/desktop` edit |
| --- | --- | --- |
| Generic (`fn view<H: Host>(h: &mut H)`) | Deferred into `apps/desktop` (re-monomorphized per host) | Re-optimizes feature codegen inside the final crate; breaks parallel leaf caching |
| Dynamic (`fn view(h: &mut dyn Host)`) | Once inside `features/<name>` (`.rlib`) | Leaf crate stays cached (`sccache` + Cargo); `apps/desktop` compiles only the thin adapter |

Use generics inside a hot loop when profiling shows a benefit, rather than making the entire feature entrypoint generic.
