# Builds the selected package with Cargo's release profile. If the target has a
# matching apps/desktop/pgo/<target>.profdata file, the build uses its LLVM counts.
#
#   pwsh apps/desktop/scripts/release.ps1 [-Target <triple>] [-Cargo <command>] [-Package <name>] [-Features <list>] [-StaleProfileOk]
#
# A profile is stale if its training commit is unknown, if at least 20 commits have
# touched apps, features, crates, Cargo.toml or Cargo.lock since training (excluding
# apps/desktop/pgo), or if its recorded Rune revision does not match the pin in Cargo.lock.
# A stale profile stops the build unless -StaleProfileOk or OPENCODE_RUNE_STALE_PROFILE_OK=1
# is supplied. In GitHub Actions with OPENCODE_RUNE_BUILD_CHANNEL set it only warns.
#
# -Cargo runs cargo another way, such as a build throttle ("pwsh tools/cargo.ps1"). The profile
# rides on CARGO_TARGET_<TRIPLE>_RUSTFLAGS, which cargo joins with .cargo/config.toml's flags for
# that target. The target is always named (`--target`), as pgo.ps1 names it for the training
# build: cargo gives a crate built for a named target other symbol hashes than one built for the
# host, and a profile only applies to the functions it names. So the exe is in
# target/<triple>/release/.
#
# OPENCODE_RUNE_PGO_GENERATE=1 instruments the executable when the target has a profile;
# OPENCODE_RUNE_SYMBOLS=1 adds line tables and a PDB. Use these flags locally on any branch.
# Only matching same-repository PRs into dev get the PR build, not PRs into main. In that
# workflow GITHUB_HEAD_REF starting with pgo-train/ or containing symbols selects the
# respective option. Do not install the instrumented build; see apps/desktop/pgo/README.md.
param(
    [string] $Target = '',
    [string] $Cargo = 'cargo',
    [string] $Package = 'highstate-desktop',
    [string] $Features = '',
    [switch] $StaleProfileOk
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '../../..')).Path
$hostTriple = ((rustc -vV | Select-String '^host: ').Line -replace '^host: ', '').Trim()
$triple = if ($Target) { $Target } else { $hostTriple }
$profdata = Join-Path $root "apps/desktop/pgo/$triple.profdata"
$name = 'CARGO_TARGET_' + ($triple.ToUpperInvariant() -replace '[-.]', '_') + '_RUSTFLAGS'
$before = [Environment]::GetEnvironmentVariable($name)
# Only a target that has a profile is instrumented (Windows ARM64 has none and stays as it is).
$instrument = ($env:OPENCODE_RUNE_PGO_GENERATE -eq '1' -or $env:GITHUB_HEAD_REF -match '^pgo-train/') -and (Test-Path $profdata)
$symbols = $env:OPENCODE_RUNE_SYMBOLS -eq '1' -or $env:GITHUB_HEAD_REF -match 'symbols'
if ($instrument) {
    Write-Host "profile-guided: an instrumented build of $triple for a training run (not for use)"
} elseif (Test-Path $profdata) {
    # Functions changed since the training run keep no counts and build as without a profile; LLVM
    # would warn once per such function.
    $stamp = Join-Path $root "apps/desktop/pgo/$triple.txt"
    $trained = if (Test-Path $stamp) { (Get-Content $stamp | Select-String '^commit ').Line -replace '^commit ', '' }
    # Commits to the app since the training commit; none when the stamp or that commit is missing
    # (a shallow clone, as CI's checkout is, has no history to count).
    $known = $false
    if ($trained) { git -C $root cat-file -e "$trained^{commit}" 2>$null; $known = $LASTEXITCODE -eq 0 }
    $since = if ($known) { [int](git -C $root rev-list --count "$trained..HEAD" -- apps features crates Cargo.toml Cargo.lock ':(exclude)apps/desktop/pgo/**') } else { $null }
    $age = if ($null -ne $since) { "$since commits to the app since" } else { 'its age unknown (the training commit is not in this clone)' }
    # Changing the Rune pin can change mangled function names used by LLVM profile counts.
    $runeTrained = if (Test-Path $stamp) { ((Get-Content $stamp | Select-String '^rune ').Line -replace '^rune ', '').Trim() }
    $runeNow = @([regex]::Matches((Get-Content (Join-Path $root 'Cargo.lock') -Raw), 'anomalyco/rune\?rev=([0-9a-f]{40})') | ForEach-Object { $_.Groups[1].Value } | Sort-Object -Unique)
    $orphaned = $runeTrained -and ($runeNow.Count -ne 1 -or $runeNow[0] -ne $runeTrained)
    if ($orphaned) { $age = "trained at Rune $($runeTrained.Substring(0, 8)), but this build pins Rune $(($runeNow | ForEach-Object { $_.Substring(0, 8) }) -join ', '); $age" }
    Write-Host "profile-guided: $triple.profdata, trained at $(if ($trained) { $trained.Substring(0, 12) } else { '?' }), $age"
    if ($null -eq $since -or $since -ge 20 -or $orphaned) {
        $why = "the profile-guided optimisation profile is stale ($age). Retrain it (apps/desktop/scripts/pgo.ps1, apps/desktop/pgo/README.md)"
        $ok = $StaleProfileOk -or $env:OPENCODE_RUNE_STALE_PROFILE_OK -eq '1'
        if ($env:GITHUB_ACTIONS -eq 'true' -and $env:OPENCODE_RUNE_BUILD_CHANNEL) {
            # The release workflow's call (docs/releasing.md); refusing there is its owner's decision.
            if ($env:GITHUB_ACTIONS) { Write-Host "::warning::$why" } else { Write-Warning $why }
        } elseif ($ok) {
            Write-Warning "$why (building anyway: -StaleProfileOk)"
        } else {
            throw "$why; or pass -StaleProfileOk (OPENCODE_RUNE_STALE_PROFILE_OK=1) to use the stale profile"
        }
    }
} else {
    Write-Host "no profile for ${triple}: building without profile-guided optimisation"
}
try {
    $flags = @(
        if ($instrument) { '-Cprofile-generate=target/pgo-raw' } elseif (Test-Path $profdata) { "-Cprofile-use=$profdata"; '-Cllvm-args=-no-pgo-warn-mismatch' }
        # After cargo's own flags, so these win over the release profile's "no debug info".
        if ($symbols) { '-Cdebuginfo=line-tables-only'; '-Cstrip=none' }
    )
    if ($flags) { [Environment]::SetEnvironmentVariable($name, (@($before) + $flags | Where-Object { $_ }) -join ' ') }
    $parts = $Cargo -split ' '
    $targetArgs = @('--target', $triple)
    $featureArgs = if ($Features) { @('--features', $Features) } else { @() }
    & $parts[0] @($parts | Select-Object -Skip 1) build --release -p $Package @targetArgs @featureArgs
    if ($LASTEXITCODE -ne 0) { throw "cargo build --release failed" }
} finally {
    [Environment]::SetEnvironmentVariable($name, $before)
}
