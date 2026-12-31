<#
.SYNOPSIS
  Starts NexBox Rune live dev with the opencode-aligned `dev-fast` profile.

.DESCRIPTION
  Modeled on opencode's `packages/desktop/scripts/dev-fast.ps1`:
  - Uses Cargo's `dev-fast` profile (workspace opt-level=0, debug=0, codegen-units=64,
    incremental=true, lto=false; external dependencies cached at opt-level=2 / codegen-units=32;
    build scripts and proc-macros at opt-level=0).
  - Watches rune-ui/src AND rune-ui-base/src; closing the window keeps the watcher alive so the
    next saved edit rebuilds and relaunches on the same route.
  - Compiles at BELOW_NORMAL priority class on Windows so the desktop stays responsive.

.EXAMPLE
  pwsh scripts/dev-fast.ps1
  pwsh scripts/dev-fast.ps1 -Jobs 4 -Offline
  pwsh scripts/dev-fast.ps1 -Profile rune-dev
#>
param(
  [string]$Profile = 'dev-fast',
  [int]$Jobs = 4,
  [switch]$Offline,
  [switch]$BuildOnly
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Split-Path $PSScriptRoot -Parent)).Path
$script = Join-Path $root 'scripts\rune-hot.py'

$argsList = @($script, '--profile', $Profile)
if ($Jobs -gt 0) { $argsList += @('--jobs', "$Jobs") }
if ($Offline) { $argsList += '--offline' }
if ($BuildOnly) { $argsList += '--build-only' }

Push-Location $root
try {
  & python @argsList
  exit $LASTEXITCODE
} finally {
  Pop-Location
}
