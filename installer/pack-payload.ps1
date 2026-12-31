param(
    [string]$DistDir = ''
)

$ErrorActionPreference = "Stop"
$MainProject = "D:\NexBox"
$InstallerProject = "D:\NexBox\installer"
$UninstallerProject = "D:\NexBox\uninstaller"
$PayloadZip = "$InstallerProject\src-tauri\payload.zip"
$TempDir = "$env:TEMP\nexbox-payload"

Write-Host "=== Creating payload archive ===" -ForegroundColor Cyan

# Clean temp directory
if (Test-Path $TempDir) {
    Remove-Item "$TempDir\*" -Recurse -Force -ErrorAction SilentlyContinue
}
New-Item -ItemType Directory -Path $TempDir -Force | Out-Null

# 1. Main exe (thin launcher) + companion app DLL
if (-not $DistDir) {
    $DistDir = "$MainProject\desktop\target\dist-release"
}
$srcExe = Join-Path $DistDir "NexBox.exe"
$srcDll = Join-Path $DistDir "NexBox.dll"
if (-not (Test-Path -LiteralPath $srcExe) -or -not (Test-Path -LiteralPath $srcDll)) {
    throw "未找到薄壳 release 对（NexBox.exe + NexBox.dll）：$DistDir。请先运行 npm run rune:build，或用 -DistDir 指定签名产物目录"
}
Copy-Item -LiteralPath $srcExe -Destination (Join-Path $TempDir "nexbox.exe") -Force
Copy-Item -LiteralPath $srcDll -Destination (Join-Path $TempDir "nexbox.dll") -Force
Write-Host "  [OK] nexbox.exe (thin) + nexbox.dll"

# Non-zh i18n & bundled fonts beside exe (fallback to local dist-release when -DistDir only has signed PEs)
$i18nSrc = Join-Path $DistDir "i18n"
if (-not (Test-Path -LiteralPath $i18nSrc)) {
    $i18nSrc = "$MainProject\desktop\target\dist-release\i18n"
}
if (Test-Path -LiteralPath $i18nSrc) {
    New-Item -ItemType Directory -Path "$TempDir\i18n" -Force | Out-Null
    Copy-Item -Path (Join-Path $i18nSrc '*') -Destination "$TempDir\i18n" -Recurse -Force
    Write-Host "  [OK] i18n/*"
} else {
    Write-Warning "  [WARN] i18n not found (non-zh locales will fall back to zh)"
}

$fontsSrc = Join-Path $DistDir "fonts"
if (-not (Test-Path -LiteralPath $fontsSrc)) {
    $fontsSrc = "$MainProject\desktop\target\dist-release\fonts"
}
if (Test-Path -LiteralPath $fontsSrc) {
    New-Item -ItemType Directory -Path "$TempDir\fonts" -Force | Out-Null
    Get-ChildItem -LiteralPath $fontsSrc -Filter '*.woff2' -File | ForEach-Object {
        Copy-Item -LiteralPath $_.FullName -Destination (Join-Path "$TempDir\fonts" $_.Name) -Force
    }
    Write-Host "  [OK] fonts/*.woff2"
} else {
    Write-Warning "  [WARN] fonts not found (MiSans will fall back to system font)"
}

# 2. Tauri runtime resources
$appResources = "$MainProject\desktop\resources"
if (Test-Path $appResources) {
    New-Item -ItemType Directory -Path "$TempDir\resources" -Force | Out-Null
    Copy-Item "$appResources\*" "$TempDir\resources\" -Recurse -Force
    Write-Host "  [OK] resources/*"
}

# 3. Power plans
$powerPlans = "$MainProject\power-plans"
if (Test-Path $powerPlans) {
    New-Item -ItemType Directory -Path "$TempDir\power-plans" -Force | Out-Null
    Copy-Item "$powerPlans\*" "$TempDir\power-plans\" -Recurse -Force
    Write-Host "  [OK] power-plans/*"
}

# 4. Monitor files
$buildMonitor = "$MainProject\scripts\build-monitor.ps1"
if (-not (Test-Path -LiteralPath $buildMonitor)) {
    throw "Monitor build script not found: $buildMonitor"
}
& $buildMonitor
if (-not $?) {
    throw "NexBoxMonitor build failed"
}
$monitorDir = "$MainProject\monitor\bin\Release\net48"
if (Test-Path $monitorDir) {
    New-Item -ItemType Directory -Path "$TempDir\monitor" -Force | Out-Null
    Copy-Item "$monitorDir\*" "$TempDir\monitor\" -Recurse -Force
    Write-Host "  [OK] monitor/*"
} else {
    throw "Monitor output directory not found: $monitorDir"
}

# 5. AQ registry tweak files (apply)
$aqRegistry = "$MainProject\aq_registry"
if (Test-Path $aqRegistry) {
    New-Item -ItemType Directory -Path "$TempDir\aq_registry" -Force | Out-Null
    Copy-Item "$aqRegistry\*" "$TempDir\aq_registry\" -Recurse -Force
    Write-Host "  [OK] aq_registry/*"
}

# 6. AQ registry tweak files (restore)
$aqRegistryRestore = "$MainProject\aq_registry_restore"
if (Test-Path $aqRegistryRestore) {
    New-Item -ItemType Directory -Path "$TempDir\aq_registry_restore" -Force | Out-Null
    Copy-Item "$aqRegistryRestore\*" "$TempDir\aq_registry_restore\" -Recurse -Force
    Write-Host "  [OK] aq_registry_restore/*"
}

# 7. Flat root files
$rootFiles = @(
    "nvidiaProfileInspector.exe",
    "nvidiaProfileInspector.exe.config",
    "Reference.xml",
    "PawnIO_setup.exe"
)
foreach ($file in $rootFiles) {
    $src = "$MainProject\$file"
    if (Test-Path $src) {
        Copy-Item $src $TempDir\
        Write-Host "  [OK] $file"
    } else {
        Write-Warning "  [WARN] $file not found (skipping)"
    }
}

# 8. NVAPI lib
$nvapiDir = "$TempDir\R560-developer\amd64"
New-Item -ItemType Directory -Path $nvapiDir -Force | Out-Null
$nvapiLib = "$MainProject\R560-developer\amd64\nvapi64.lib"
if (Test-Path $nvapiLib) {
    Copy-Item $nvapiLib $nvapiDir\
    Write-Host "  [OK] R560-developer/amd64/nvapi64.lib"
} else {
    Write-Warning "  [WARN] nvapi64.lib not found (skipping)"
}

# 9. Uninstaller
$uninstExe = "$UninstallerProject\src-tauri\target\release\uninstnexbox.exe"
if (Test-Path $uninstExe) {
    Copy-Item $uninstExe $TempDir\
    Write-Host "  [OK] Uninstnexbox.exe"
} else {
    Write-Warning "  [WARN] Uninstnexbox.exe not found (build uninstaller first)"
}

# 10. Create ZIP
Write-Host "`nCompressing payload..." -ForegroundColor Cyan
if (Test-Path $PayloadZip) {
    Remove-Item $PayloadZip -Force
}

Add-Type -AssemblyName System.IO.Compression.FileSystem
[System.IO.Compression.ZipFile]::CreateFromDirectory($TempDir, $PayloadZip, [System.IO.Compression.CompressionLevel]::Optimal, $false)

$zipSize = (Get-ChildItem $PayloadZip).Length
$fileCount = (Get-ChildItem $TempDir -Recurse -File | Measure-Object).Count
Write-Host "  [DONE] $fileCount files -> payload.zip, $('{0:N1}' -f ($zipSize / 1MB)) MB" -ForegroundColor Green

# Cleanup temp
Remove-Item $TempDir -Recurse -Force -ErrorAction SilentlyContinue
