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
    $i18nDst = Join-Path $TempDir "i18n"
    New-Item -ItemType Directory -Path $i18nDst -Force | Out-Null
    foreach ($name in @('en.txt', 'zh-TW.txt')) {
        $src = Join-Path $i18nSrc $name
        if (Test-Path -LiteralPath $src) {
            Copy-Item -LiteralPath $src -Destination $i18nDst -Force
        }
    }
    Write-Host "  [OK] i18n (en, zh-TW)"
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

# 2. Runtime resources
$appResources = "$MainProject\desktop\resources"
if (Test-Path $appResources) {
    New-Item -ItemType Directory -Path "$TempDir\resources" -Force | Out-Null
    Copy-Item "$appResources\*" "$TempDir\resources\" -Recurse -Force
    # winapp2.ini 已压缩内嵌进 DLL，运行时只读内嵌版本或 %AppData% 覆盖文件，磁盘这份无人读取，剔除避免重复分发。
    Remove-Item (Join-Path $TempDir "resources\winapp2.ini") -Force -ErrorAction SilentlyContinue
    Write-Host "  [OK] resources/* (已剔除重复 winapp2.ini)"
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
# PawnIO_setup.exe 仅保留 resources\binaries\PawnIO_setup.exe 一份（pawnio_driver.rs 候选路径 2 可直接命中），不再根目录重复一份。
$rootFiles = @(
    "nvidiaProfileInspector.exe",
    "nvidiaProfileInspector.exe.config",
    "Reference.xml"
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

# 8. nvapi64.lib 仅 desktop/build.rs 链接期使用，运行时从系统目录加载 nvapi64.dll，不再随包分发。

# 9. Uninstaller
$uninstExe = "$UninstallerProject\src-tauri\target\release\uninstnexbox.exe"
if (Test-Path $uninstExe) {
    Copy-Item $uninstExe $TempDir\
    Write-Host "  [OK] Uninstnexbox.exe"
} else {
    Write-Warning "  [WARN] Uninstnexbox.exe not found (build uninstaller first)"
}

# 10. Create Zstd-compressed ZIP (method 93) via Windows built-in bsdtar (System32\tar.exe)
# 相比 .NET Deflate，对机器码压缩率提升约 18%（实测 nexbox.dll 67.3MB -> 54.8MB），且安装端 Rust `zip` 开启 `zstd` 特性可直接解压。
Write-Host "`nCompressing payload (Zstd method 93)..." -ForegroundColor Cyan
if (Test-Path $PayloadZip) {
    Remove-Item $PayloadZip -Force
}

$tarExe = Join-Path $env:WINDIR "System32\tar.exe"
if (-not (Test-Path -LiteralPath $tarExe)) {
    throw "未找到 Windows 系统 bsdtar（$tarExe），无法生成 Zstd 压缩包"
}
$topEntries = @(Get-ChildItem -LiteralPath $TempDir -Force | ForEach-Object { $_.Name })
if ($topEntries.Count -eq 0) {
    throw "payload 暂存目录为空，拒绝打包"
}
& $tarExe -cf $PayloadZip --format=zip --options zip:compression=zstd -C $TempDir @topEntries
if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath $PayloadZip)) {
    throw "bsdtar 生成 Zstd payload.zip 失败（exit $LASTEXITCODE）"
}

$zipSize = (Get-ChildItem $PayloadZip).Length
$fileCount = (Get-ChildItem $TempDir -Recurse -File | Measure-Object).Count
Write-Host "  [DONE] $fileCount files -> payload.zip, $('{0:N1}' -f ($zipSize / 1MB)) MB" -ForegroundColor Green

# Cleanup temp
Remove-Item $TempDir -Recurse -Force -ErrorAction SilentlyContinue
