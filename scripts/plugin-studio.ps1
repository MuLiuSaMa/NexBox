<#
.SYNOPSIS
  Launches NexBox's Lane A JS plugin hot-reload studio (0 ms Rust compile on JS edits).

.DESCRIPTION
  Modeled on opencode's `--plugin-dir <path> --plugin-hot` workflow and Rune's official
  `examples/psychoscript-panel`.
  - Isolated Cargo workspace under `plugin-studio/` (does NOT touch main Cargo.lock).
  - Uses the EXACT same `rune` rev as the app (`fe9b5cfd...`).
  - First run downloads `oxc_*` JS compiler crates (from your Cargo mirror) and compiles the
    host once. Subsequent runs reuse the compiled host and start quickly.
  - Saving any `.js` file under `plugins/<name>/` reloads the plugin in place in milliseconds
    with `saveHotState` / `loadHotState` state preservation — ZERO Rust compile.

.PARAMETER Jobs
  Max parallel rustc jobs for the FIRST host build (default 4 to protect 16 GB RAM).

.PARAMETER Plugin
  Optional plugin folder id (under `plugins/`) to select on launch.

.PARAMETER Offline
  Pass --offline to Cargo (use after the first dependency download has completed).

.EXAMPLE
  pwsh scripts/plugin-studio.ps1
  pwsh scripts/plugin-studio.ps1 -Plugin focus-timer
  pwsh scripts/plugin-studio.ps1 -Jobs 2
#>
param(
  [int]$Jobs = 4,
  [string]$Plugin = '',
  [switch]$Offline
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Split-Path $PSScriptRoot -Parent)).Path
$manifest = Join-Path $root 'plugin-studio\Cargo.toml'

$cargoArgs = @('run', '--manifest-path', $manifest, '--')
if ($Offline) { $cargoArgs = @('run', '--offline', '--manifest-path', $manifest, '--') }
if ($Plugin) { $cargoArgs += @('--plugin', $Plugin) }
$cargoArgs += '--plugin-hot'

$env:CARGO_BUILD_JOBS = "$Jobs"
# Note: -Jobs limits parallel rustc count to protect memory (default 4) during first host build.
Push-Location $root
try {
  & cargo @cargoArgs
  exit $LASTEXITCODE
} finally {
  Pop-Location
}
