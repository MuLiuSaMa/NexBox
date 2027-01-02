param(
    [string]$DistDir = ''
)

$ErrorActionPreference = "Stop"
$MainProject = Split-Path -Parent $PSScriptRoot
$InstallerProject = $PSScriptRoot

# Read version from main project's Cargo.toml
$mainCargo = "$MainProject\desktop\Cargo.toml"
$version = (Select-String -Path $mainCargo -Pattern '^version\s*=\s*"(.+)"').Matches[0].Groups[1].Value
Write-Host "Main app version: $version" -ForegroundColor Cyan

# Build Rune release unless -DistDir supplies prebuilt/signed binaries
if (-not $DistDir) {
    Push-Location $MainProject
    try {
        & npm run rune:build
        if ($LASTEXITCODE -ne 0) { throw "Main app release build failed (exit=$LASTEXITCODE)" }
    } finally {
        Pop-Location
    }
}

# Refresh the embedded payload from the current application and monitor build
if ($DistDir) {
    & "$PSScriptRoot\pack-payload.ps1" -DistDir $DistDir
} else {
    & "$PSScriptRoot\pack-payload.ps1"
}
if (-not $?) { throw "Payload build failed" }

# Build installer
Set-Location $InstallerProject
npm run tauri:build
if ($LASTEXITCODE -ne 0) { throw "Installer build failed" }

# Rename output
$builtExe = "$InstallerProject\src-tauri\target\release\nexbox-installer.exe"
$outputName = "NexBox_${version}_Windows_x86_64.exe"
$outputPath = "$InstallerProject\$outputName"

if (Test-Path $builtExe) {
    Copy-Item $builtExe $outputPath -Force
    $size = (Get-ChildItem $outputPath).Length
    Write-Host "`n=== SUCCESS ===" -ForegroundColor Green
    Write-Host "Output: $outputPath" -ForegroundColor Green
    Write-Host "Size: $('{0:N1}' -f ($size / 1MB)) MB" -ForegroundColor Green
} else {
    Write-Host "`n=== BUILD FAILED ===" -ForegroundColor Red
}
