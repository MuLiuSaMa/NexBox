<#
.SYNOPSIS
  Builds the opencode-style Thin EXE + App DLL release package for NexBox Rune (Windows).

.DESCRIPTION
  - Thin EXE (`NexBox.exe`) is byte-identical across builds (`/Brepro`, fixed resource version):
    Windows Defender scans new large EXEs inside CreateProcess (~30-36 ms/MiB); a .dll loaded via
    LoadLibraryW from a known small exe avoids that pre-launch scan.
  - Companion DLL (`NexBox.dll`) holds the full Rune UI + backend (`nexbox_lib`).
  - Runs cargo with CWD = `desktop/` so Cargo actually loads `desktop/.cargo/config.toml`
    (`rust-lld`, `+crt-static`, `/OPT:ICF`, hybrid CRT). Running `cargo build --manifest-path desktop/...`
    from the repo root would silently skip that config.
  - Regular release and Store (`-Store`) builds use separate target dirs and staging dirs so they
    never overwrite each other's exe/DLL or ping-pong Cargo feature rebuilds.

.PARAMETER Profile
  Cargo profile: `release` (default), `release-thin`, or `release-quick`.

.PARAMETER Store
  Builds with `store-build` feature into `target/store-release` and stages into `target/dist-store`.

.PARAMETER OutDir
  Optional staging directory override.

.EXAMPLE
  npm run rune:build
  npm run rune:build:store
#>
param(
  [ValidateSet('release', 'release-thin', 'release-quick')]
  [string]$Profile = 'release',
  [switch]$Store,
  [string]$OutDir = ''
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Split-Path $PSScriptRoot -Parent)).Path
$desktop = Join-Path $root 'desktop'

$targetDir = if ($Store) { Join-Path $desktop 'target\store-release' } else { Join-Path $desktop 'target' }
$profileDir = Join-Path $targetDir $Profile
if (-not $OutDir) {
  $OutDir = if ($Store) { Join-Path $desktop 'target\dist-store' } else { Join-Path $desktop 'target\dist-release' }
}

$cargoArgs = @('build', '-p', 'nexbox-rune-app-lib', '-p', 'nexbox-rune-thin', '--target-dir', $targetDir)
if ($Profile -eq 'release') {
  $cargoArgs += '--release'
} else {
  $cargoArgs += @('--profile', $Profile)
}
if ($Store) {
  $cargoArgs += @('--features', 'nexbox-rune-app-lib/store-build')
}

Write-Host "[thin] profile=$Profile store=$Store target-dir=$targetDir"
Write-Host "[thin] cargo $($cargoArgs -join ' ') (cwd=$desktop)"
Push-Location $desktop
try {
  & cargo @cargoArgs
  if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
} finally {
  Pop-Location
}

$thinExe = Join-Path $profileDir 'nexbox-rune-thin.exe'
$appDll = Join-Path $profileDir 'NexBox.dll'

if (-not (Test-Path -LiteralPath $thinExe)) { throw "Missing built launcher: $thinExe" }
if (-not (Test-Path -LiteralPath $appDll)) { throw "Missing built app library: $appDll" }
if ((Get-Item -LiteralPath $thinExe).Length -ge 5MB) { throw "Launcher is unexpectedly large (>=5MB), expected thin exe: $thinExe" }
if ((Get-Item -LiteralPath $appDll).Length -lt 1MB) { throw "App DLL is unexpectedly small: $appDll" }

if (Test-Path -LiteralPath $OutDir) { Remove-Item -LiteralPath $OutDir -Recurse -Force }
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

$destExe = Join-Path $OutDir 'NexBox.exe'
$destDll = Join-Path $OutDir 'NexBox.dll'
Copy-Item -LiteralPath $thinExe -Destination $destExe -Force
Copy-Item -LiteralPath $appDll -Destination $destDll -Force

# Also place the thin exe beside Cargo's raw DLL in the profile dir so a stale 112MB monolithic
# `target/<profile>/NexBox.exe` from an earlier build is never double-clicked by mistake.
$rawDirExe = Join-Path $profileDir 'NexBox.exe'
try {
  Copy-Item -LiteralPath $thinExe -Destination $rawDirExe -Force -ErrorAction Stop
} catch {
  Write-Warning "无法覆盖 $rawDirExe（可能有旧进程正在运行）。请关闭旧 NexBox.exe 后重跑脚本，或直接双击 $destExe"
}

# Non-zh external locales produced by nexbox-rune-base/build.rs (zh stays embedded).
$i18nSrc = Join-Path $profileDir 'i18n'
if (-not (Test-Path -LiteralPath $i18nSrc)) { throw "Missing external i18n directory: $i18nSrc" }
$i18nDst = Join-Path $OutDir 'i18n'
New-Item -ItemType Directory -Force -Path $i18nDst | Out-Null
Get-ChildItem -LiteralPath $i18nDst -Filter '*.txt' -File -ErrorAction SilentlyContinue | Remove-Item -Force
Copy-Item -Path (Join-Path $i18nSrc '*') -Destination $i18nDst -Recurse -Force

# Externalized fonts (.woff2) beside exe (`fonts/<name>`).
$fontsSrc = Join-Path $root 'public\fonts'
if (-not (Test-Path -LiteralPath $fontsSrc)) { throw "Missing public/fonts directory: $fontsSrc" }
$fontsDst = Join-Path $OutDir 'fonts'
New-Item -ItemType Directory -Force -Path $fontsDst | Out-Null
Get-ChildItem -LiteralPath $fontsSrc -Filter '*.woff2' -File | ForEach-Object {
  Copy-Item -LiteralPath $_.FullName -Destination (Join-Path $fontsDst $_.Name) -Force
}

# Power plans (build.rs copies to profile dir; fall back to repo source folder).
$powSrc = Join-Path $profileDir 'power-plans'
if (-not (Test-Path -LiteralPath $powSrc)) { $powSrc = Join-Path $root 'power-plans' }
if (Test-Path -LiteralPath $powSrc) {
  Copy-Item -Recurse -Force $powSrc (Join-Path $OutDir 'power-plans')
}

# Streamer data (avatars / peripherals / settings images) beside exe for standalone staging runs.
$streamerSrc = Join-Path $root 'public\streamer-data'
if (Test-Path -LiteralPath $streamerSrc) {
  Copy-Item -Recurse -Force $streamerSrc (Join-Path $OutDir 'streamer-data')
}

# ICC presets and icc-tools (xcalib etc.) under <exe>/resources/ for native `get_builtin_icc_path` / `get_tool_path`.
$resRoot = Join-Path $root 'desktop\resources'
foreach ($sub in @('icc-presets', 'binaries\icc-tools')) {
  $src = Join-Path $resRoot $sub
  if (Test-Path -LiteralPath $src) {
    $dst = Join-Path (Join-Path $OutDir 'resources') $sub
    New-Item -ItemType Directory -Force -Path $dst | Out-Null
    Copy-Item -Path (Join-Path $src '*') -Destination $dst -Recurse -Force
  }
}

$exeKB = [math]::Round((Get-Item -LiteralPath $destExe).Length / 1KB, 1)
$dllMB = [math]::Round((Get-Item -LiteralPath $destDll).Length / 1MB, 1)
Write-Host ""
Write-Host "[thin] Done! Staged in $OutDir"
Write-Host ("  NexBox.exe  ({0} KB)  -> fixed thin launcher" -f $exeKB)
Write-Host ("  NexBox.dll  ({0} MB) -> full app, loaded beside exe" -f $dllMB)
