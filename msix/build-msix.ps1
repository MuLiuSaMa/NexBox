# ============================================================
# NexBox MSIX 打包脚本
# 用途：生成可侧载测试 / 提交商店的 MSIX
# 推荐入口：npm run msix:store
#   自动执行 Rune Store release（store-build）构建 -> 直接 staging -> Assets/PRI/Manifest -> makeappx -> 自签，
#   不再经过 payload.zip；默认（npm run msix 无参）也走 Rune release staging，
#   只有显式传 -FromPayload 才解旧 installer\pack-payload.ps1 产物。
#   已手动跑过 npm run rune:build:store 时可用 -FromRelease 跳过编译直接打包。
# ============================================================
param(
    # 安装目录名由 Identity Name 决定：NexBox -> WindowsApps\NexBox_版本_x64_hash
    # Identity Name / Publisher 必须与 Partner Center 保留名和账号 Publisher ID 完全一致
    [string]$IdentityName = "MuLiuSaMa.NexBox",
    [string]$Publisher = "CN=30F199CB-855A-42F4-96A9-F43088B508BF",
    [string]$PublisherDisplayName = "MuLiu_SaMa",
    [string]$CertPassword = "NexBoxTest",
    # 最小能力模式：去掉 unvirtualizedResources（用于排查商店预处理 5001）
    [switch]$MinimalCaps,
    # 直接使用已构建的 desktop/target/dist-store/（薄壳 NexBox.exe + NexBox.dll）及源码资源 staging（不重新编译、不读 payload.zip）
    [switch]$FromRelease,
    # 先执行 npm run rune:build:store 构建 Rune Store release，再直接 staging
    [switch]$BuildStore,
    # 旧流程兼容：解 installer\src-tauri\payload.zip 做 staging（默认不启用，正式 MSIX 走 Rune release）
    [switch]$FromPayload,
    # 最小诊断模式：只保留主程序 exe（零中文文件名/零托管 dll/零资源，用于二分定位 5001）
    [switch]$Diagnostic,
    # 诊断模式下额外保留的条目，逗号分隔字符串（如 "monitor,resources"），用于增量二分
    [string]$OnlyAdd = "",
    # 通用剔除：从 staging 移除的相对路径，逗号分隔。默认剔除 icc-tools（触发微软商店审核/预处理不过）
    [string]$RemoveFromStaging = "resources/binaries/icc-tools"
)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
$WorkDir = $PSScriptRoot
$Staging = Join-Path $WorkDir "staging"
$PayloadZip = Join-Path $Root "installer\src-tauri\payload.zip"
$IconsDir = Join-Path $Root "desktop\icons"

# --- SDK 工具定位 ---
$kitsBin = "C:\Program Files (x86)\Windows Kits\10\bin"
if (-not (Test-Path $kitsBin)) { throw "未找到 Windows SDK：$kitsBin" }
$sdkVer = Get-ChildItem $kitsBin -Directory | Sort-Object Name -Descending | Where-Object { Test-Path "$($_.FullName)\x64\makeappx.exe" } | Select-Object -First 1
if (-not $sdkVer) { throw "未找到 makeappx.exe" }
$MakeAppx = "$($sdkVer.FullName)\x64\makeappx.exe"
$Signtool = "$($sdkVer.FullName)\x64\signtool.exe"
Write-Host "[1/6] SDK 工具：$($sdkVer.Name)"

# --- 版本号：读 desktop/Cargo.toml ---
$mainCargo = Join-Path $Root "desktop\Cargo.toml"
$conf = Get-Content $mainCargo -Raw
if ($conf -match '(?m)^version\s*=\s*"([\d\.]+)"') { $Version = $Matches[1] } else { throw "无法从 desktop/Cargo.toml 读取版本号" }
# MSIX 版本号必须为四段式（如 9.5.3 -> 9.5.3.0）
$parts = $Version.Split('.')
while ($parts.Count -lt 4) { $parts += '0' }
$Version = $parts -join '.'
Write-Host "[2/6] 应用版本：$Version"

$shouldBuildRune = $BuildStore -or (-not $FromRelease -and -not $FromPayload)
if ($shouldBuildRune) {
    Write-Host "      正在构建 Rune Store release（npm run rune:build:store）..."
    Push-Location $Root
    try {
        & npm run rune:build:store
        if ($LASTEXITCODE -ne 0) { throw "Rune Store release 构建失败 (exit=$LASTEXITCODE)" }
    } finally {
        Pop-Location
    }
}

# --- 构建最新监控器，确保 staging 不包含旧二进制 ---
$buildMonitor = Join-Path $Root "scripts\build-monitor.ps1"
if (-not (Test-Path -LiteralPath $buildMonitor)) { throw "未找到监控器构建脚本：$buildMonitor" }
& $buildMonitor
if (-not $?) { throw "NexBoxMonitor 构建失败" }

# --- 准备 staging：默认直接从 Rune release 复制，仅 -FromPayload 走旧 payload.zip ---
if (Test-Path $Staging) { Remove-Item $Staging -Recurse -Force }
New-Item -ItemType Directory -Path $Staging -Force | Out-Null
$useReleaseStaging = -not $FromPayload
if ($useReleaseStaging) {
    $mainExe = Join-Path $Root "desktop\target\dist-store\NexBox.exe"
    $mainDll = Join-Path $Root "desktop\target\dist-store\NexBox.dll"
    if (-not (Test-Path -LiteralPath $mainExe) -or -not (Test-Path -LiteralPath $mainDll)) {
        throw "未找到 Rune Store 薄壳产物（NexBox.exe + NexBox.dll）：desktop\target\dist-store\，请先运行 npm run rune:build:store（或使用 -BuildStore 自动构建）"
    }
    # 目标显式写为小写 nexbox.exe / nexbox.dll 文件路径（与 AppxManifest Executable 及 exe.with_extension("dll") 一致）
    Copy-Item -LiteralPath $mainExe -Destination (Join-Path $Staging "nexbox.exe") -Force
    Copy-Item -LiteralPath $mainDll -Destination (Join-Path $Staging "nexbox.dll") -Force

    $resourceDirs = @(
        @{ Source = "desktop\resources"; Target = "resources" },
        @{ Source = "power-plans"; Target = "power-plans" },
        @{ Source = "monitor\bin\Release\net48"; Target = "monitor" },
        @{ Source = "aq_registry"; Target = "aq_registry" },
        @{ Source = "aq_registry_restore"; Target = "aq_registry_restore" },
        @{ Source = "public\streamer-data"; Target = "streamer-data" },
        @{ Source = "desktop\target\dist-store\i18n"; Target = "i18n" }
    )
    foreach ($item in $resourceDirs) {
        $src = Join-Path $Root $item.Source
        $dst = Join-Path $Staging $item.Target
        if (-not (Test-Path $src)) {
            Write-Warning "资源目录不存在，已跳过: $($item.Source)"
            continue
        }
        New-Item -ItemType Directory -Path $dst -Force | Out-Null
        Copy-Item (Join-Path $src "*") $dst -Recurse -Force
    }

    # Rune 打包字体外置在 exe 旁 fonts/*.woff2（只读 .woff2，.ttf/.otf 不进包避免白增约 33MB）
    $fontsSrc = Join-Path $Root "public\fonts"
    if (Test-Path $fontsSrc) {
        $fontsDst = Join-Path $Staging "fonts"
        New-Item -ItemType Directory -Path $fontsDst -Force | Out-Null
        Get-ChildItem -LiteralPath $fontsSrc -Filter "*.woff2" -File | ForEach-Object {
            Copy-Item -LiteralPath $_.FullName -Destination (Join-Path $fontsDst $_.Name) -Force
        }
    } else {
        Write-Warning "Rune 字体目录不存在（MiSans 将回退系统字体）: $fontsSrc"
    }

    foreach ($file in @("nvidiaProfileInspector.exe", "nvidiaProfileInspector.exe.config", "Reference.xml", "PawnIO_setup.exe")) {
        $src = Join-Path $Root $file
        if (Test-Path $src) { Copy-Item $src (Join-Path $Staging $file) -Force }
        else { Write-Warning "根目录资源不存在，已跳过: $file" }
    }

    $nvapiSrc = Join-Path $Root "R560-developer\amd64\nvapi64.lib"
    if (Test-Path $nvapiSrc) {
        $nvapiDir = Join-Path $Staging "R560-developer\amd64"
        New-Item -ItemType Directory -Path $nvapiDir -Force | Out-Null
        Copy-Item $nvapiSrc (Join-Path $nvapiDir "nvapi64.lib") -Force
    } else {
        Write-Warning "资源文件不存在，已跳过: R560-developer\amd64\nvapi64.lib"
    }
    $stagingSourceLabel = "Rune release 直接 staging 完成"
} else {
    if (-not (Test-Path $PayloadZip)) {
        throw "未找到 payload.zip，请先运行 installer\pack-payload.ps1；或移除 -FromPayload 改用 Rune release staging"
    }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    [System.IO.Compression.ZipFile]::ExtractToDirectory($PayloadZip, $Staging)
    # MSIX 由系统接管卸载，卸载器不进包
    Remove-Item (Join-Path $Staging "Uninstnexbox.exe") -Force -ErrorAction SilentlyContinue
    $stagingSourceLabel = "payload 解包完成"
}
# 诊断模式：剥离一切除主程序外的内容（定位服务端 5001 是否由包内文件触发）
if ($Diagnostic) {
    $tmpAll = "$WorkDir\staging_full"
    if (Test-Path $tmpAll) { Remove-Item $tmpAll -Recurse -Force }
    Copy-Item $Staging $tmpAll -Recurse -Force
    Get-ChildItem $Staging -Exclude "nexbox.exe", "nexbox.dll" | Remove-Item -Recurse -Force
    foreach ($keep in ($OnlyAdd -split ',' | ForEach-Object { $_.Trim() } | Where-Object { $_ })) {
        if (Test-Path "$tmpAll\$keep") { Copy-Item "$tmpAll\$keep" "$Staging\$keep" -Recurse -Force }
        else { Write-Host "  [WARN] 附加项不存在: $keep" }
    }
    Remove-Item $tmpAll -Recurse -Force
    Write-Host "  [DIAG] 基线=nexbox.exe+nexbox.dll, 额外保留: $($OnlyAdd -join ', ')"
}
# 通用剔除：从 staging 移除指定相对路径（正常/诊断模式均生效），如 icc-tools 等触发商店预处理 5001 的文件
foreach ($rm in ($RemoveFromStaging -split ',' | ForEach-Object { $_.Trim() } | Where-Object { $_ })) {
    $rp = Join-Path $Staging $rm
    if (Test-Path $rp) { Remove-Item $rp -Recurse -Force; Write-Host "  [EXCLUDE] 已剔除: $rm" }
    else { Write-Host "  [WARN] 剔除目标不存在: $rm" }
}
Write-Host "[3/6] ${stagingSourceLabel}：$((Get-ChildItem $Staging -Recurse -File | Measure-Object).Count) 个文件"

# --- Assets 图标 ---
# Assets 完全由本脚本重建（Store release 直接 staging / payload.zip 都不含 Assets）。每次打包重建 staging，
# 因此 unplated 变体必须在此处随包重新生成，不能只手工放进 staging。
$Assets = "$Staging\Assets"
New-Item -ItemType Directory -Path $Assets -Force | Out-Null
foreach ($icon in @("Square44x44Logo.png", "Square150x150Logo.png", "StoreLogo.png")) {
    Copy-Item "$IconsDir\$icon" "$Assets\$icon" -Force
}
# 生成 altform-unplated / altform-lightunplated 变体（修复开始菜单/任务栏图标
# 因缺少 unplated 资产被系统回退渲染为主题色底板（红底）的问题）。
# 源图用 icon.png（512x512，带 Alpha 通道）；基名与 Square44x44Logo 引用一致。
# PaddingPercent=100：本应用图标为实心圆角方块（full-bleed）设计，铺满画布，
# 任务栏原样显示（同 Chrome/Spotify），不留微软 glyph 图标约定的 20% 透明边距。
& "$WorkDir\gen-assets.ps1" -SourcePng "$IconsDir\icon.png" -OutDir $Assets -BaseName "Square44x44Logo" -PaddingPercent 100

# PRI 说明：必须用 makepri 生成 resources.pri，否则 Shell（任务栏）无法通过 MRT
# 限定符解析 targetsize-N / _altform-unplated 等变体（无 PRI 时平铺的限定符文件
# 不会被 Shell 枚举），任务栏会回退到不透明的 Square44x44Logo.png 并绘制主题色底板。
# PRI 只存文件路径索引，体积小；全量索引 staging 是 MSIX Packaging Tool 的标准做法。
$MakePri = "$($sdkVer.FullName)\x64\makepri.exe"
& $MakePri createconfig /cf "$WorkDir\priconfig.xml" /dq zh-cn /pv 10.0.0 /o | Out-Null
if ($LASTEXITCODE -ne 0) { throw "makepri createconfig 失败 (exit=$LASTEXITCODE)" }
# 去掉 packaging 节（autoResourcePackage 拆分 Scale/Language/DXFL）：单包侧载不打包 bundle，
# 拆分出的 resources.scale-N.pri 卫星文件可能不被加载，全部并入单个 resources.pri 最稳妥
$cfg = Get-Content "$WorkDir\priconfig.xml" -Raw
$cfg = $cfg -replace '(?s)\s*<packaging>.*?</packaging>', ''
[System.IO.File]::WriteAllText("$WorkDir\priconfig.xml", $cfg, (New-Object System.Text.UTF8Encoding($false)))
& $MakePri new /pr $Staging /cf "$WorkDir\priconfig.xml" /of "$Staging\resources.pri" /o
if ($LASTEXITCODE -ne 0) { throw "makepri new 失败 (exit=$LASTEXITCODE)" }
Write-Host "  [PRI] resources.pri 已生成：$((Get-Item "$Staging\resources.pri").Length) 字节"

# --- AppxManifest.xml ---
if ($MinimalCaps) {
    $capsBlock = @"
  <Capabilities>
    <rescap:Capability Name="runFullTrust" />
  </Capabilities>
"@
} else {
    $capsBlock = @"
  <Capabilities>
    <rescap:Capability Name="runFullTrust" />
    <rescap:Capability Name="unvirtualizedResources" />
  </Capabilities>
"@
}

$manifest = @"
<?xml version="1.0" encoding="utf-8"?>
<Package
  xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10"
  xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10"
  xmlns:rescap="http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities">
  <Identity Name="$IdentityName" Publisher="$Publisher" Version="$Version" ProcessorArchitecture="x64" />
  <Properties>
    <DisplayName>新境盒</DisplayName>
    <PublisherDisplayName>$PublisherDisplayName</PublisherDisplayName>
    <Logo>Assets\StoreLogo.png</Logo>
  </Properties>
  <Dependencies>
    <TargetDeviceFamily Name="Windows.Desktop" MinVersion="10.0.19041.0" MaxVersionTested="10.0.26100.0" />
  </Dependencies>
  <Resources>
    <Resource Language="zh-cn" />
    <Resource Language="en-us" />
  </Resources>
  <Applications>
    <Application Id="NexBox" Executable="nexbox.exe" EntryPoint="Windows.FullTrustApplication">
      <uap:VisualElements DisplayName="新境盒" Description="NexBox 全能系统工具箱" BackgroundColor="transparent" Square150x150Logo="Assets\Square150x150Logo.png" Square44x44Logo="Assets\Square44x44Logo.png" />
    </Application>
  </Applications>
$capsBlock
</Package>
"@
[System.IO.File]::WriteAllText("$Staging\AppxManifest.xml", $manifest, (New-Object System.Text.UTF8Encoding($false)))
Write-Host "[4/6] AppxManifest.xml 已生成"

# --- makeappx 打包 ---
$suffix = ""; if ($MinimalCaps) { $suffix = "_mincaps" }; if ($Diagnostic) { $suffix = "_diag" + ($(if ($OnlyAdd.Count) { "-" + ($OnlyAdd -join "-") } else { "" })) }
$MsixOut = "$WorkDir\NexBox_${Version}_x64$suffix.msix"
if (Test-Path $MsixOut) { Remove-Item $MsixOut -Force }
& $MakeAppx pack /d $Staging /p $MsixOut /o 2>&1 | Out-Null
if (-not (Test-Path $MsixOut)) { throw "makeappx 打包失败" }
Write-Host ("[5/6] MSIX 已生成：{0}  ({1:N1} MB)" -f $MsixOut, ((Get-Item $MsixOut).Length / 1MB))

# --- 自签测试证书 + 签名（仅供本地侧载；商店提交不需要签名包） ---
$PfxPath = Join-Path $WorkDir "NexBoxTest.pfx"
$signingCert = $null
$needExportPfx = $false
$X509Store = [System.Security.Cryptography.X509Certificates.X509Store]
$X509StoreName = [System.Security.Cryptography.X509Certificates.StoreName]
$X509StoreLocation = [System.Security.Cryptography.X509Certificates.StoreLocation]
$OpenFlags = [System.Security.Cryptography.X509Certificates.OpenFlags]
$X509ContentType = [System.Security.Cryptography.X509Certificates.X509ContentType]

if (Test-Path $PfxPath) {
    try {
        $existingPfx = [System.Security.Cryptography.X509Certificates.X509Certificate2]::new(
            $PfxPath,
            $CertPassword
        )
        if ($existingPfx.HasPrivateKey -and $existingPfx.Subject -eq $Publisher -and $existingPfx.NotAfter -gt (Get-Date)) {
            $signingCert = $existingPfx
            Write-Host "  复用已有测试证书：$($signingCert.Thumbprint)"
        }
    } catch {
        Write-Warning "已有 PFX 无法读取，将重新生成：$($_.Exception.Message)"
    }
}

if (-not $signingCert) {
    $store = $X509Store::new($X509StoreName::My, $X509StoreLocation::CurrentUser)
    try {
        $store.Open($OpenFlags::ReadOnly)
        $signingCert = $store.Certificates |
            Where-Object { $_.Subject -eq $Publisher -and $_.HasPrivateKey -and $_.NotAfter -gt (Get-Date) } |
            Sort-Object NotAfter -Descending |
            Select-Object -First 1
    } finally {
        $store.Close()
    }
    if ($signingCert) {
        $needExportPfx = $true
        Write-Host "  从证书库读取测试证书：$($signingCert.Thumbprint)"
    }
}

if (-not $signingCert -and (Get-Command New-SelfSignedCertificate -ErrorAction SilentlyContinue) -and (Get-PSDrive Cert -ErrorAction SilentlyContinue)) {
    try {
        $signingCert = New-SelfSignedCertificate -Type Custom -Subject $Publisher -KeyUsage DigitalSignature `
            -FriendlyName "NexBox MSIX Test" -CertStoreLocation "Cert:\CurrentUser\My" `
            -TextExtension @("2.5.29.37={text}1.3.6.1.5.5.7.3.3", "2.5.29.19={text}")
        $needExportPfx = $true
        Write-Host "  已创建测试证书：$($signingCert.Thumbprint)"
    } catch {
        Write-Warning "New-SelfSignedCertificate 不可用，改用 .NET 生成：$($_.Exception.Message)"
    }
}

if (-not $signingCert -and ('System.Security.Cryptography.X509Certificates.CertificateRequest' -as [type])) {
    $rsa = [System.Security.Cryptography.RSA]::Create(2048)
    $request = [System.Security.Cryptography.X509Certificates.CertificateRequest]::new(
        $Publisher,
        $rsa,
        [System.Security.Cryptography.HashAlgorithmName]::SHA256,
        [System.Security.Cryptography.RSASignaturePadding]::Pkcs1
    )
    $request.CertificateExtensions.Add(
        [System.Security.Cryptography.X509Certificates.X509BasicConstraintsExtension]::new($false, $false, 0, $false)
    )
    $request.CertificateExtensions.Add(
        [System.Security.Cryptography.X509Certificates.X509KeyUsageExtension]::new(
            [System.Security.Cryptography.X509Certificates.X509KeyUsageFlags]::DigitalSignature,
            $false
        )
    )
    $oids = [System.Security.Cryptography.OidCollection]::new()
    $oids.Add([System.Security.Cryptography.Oid]::new("1.3.6.1.5.5.7.3.3"))
    $request.CertificateExtensions.Add(
        [System.Security.Cryptography.X509Certificates.X509EnhancedKeyUsageExtension]::new($oids, $false)
    )
    $signingCert = $request.CreateSelfSigned(
        [DateTimeOffset]::Now.AddDays(-1),
        [DateTimeOffset]::Now.AddYears(5)
    )
    $needExportPfx = $true
    Write-Host "  已通过 .NET 创建测试证书：$($signingCert.Thumbprint)"
}

if (-not $signingCert) {
    throw "无法创建 MSIX 测试证书：当前 PowerShell 缺少证书模块且 .NET CertificateRequest 不可用"
}

if ($needExportPfx) {
    [System.IO.File]::WriteAllBytes(
        $PfxPath,
        $signingCert.Export($X509ContentType::Pfx, $CertPassword)
    )
}
& $Signtool sign /fd SHA256 /f $PfxPath /p $CertPassword $MsixOut 2>&1 | Out-Null
if ($LASTEXITCODE -ne 0) { throw "signtool 签名失败 (exit=$LASTEXITCODE)" }
$verify = & $Signtool verify /pa $MsixOut 2>&1
Write-Host "[6/6] 签名完成（signtool verify /pa: $($verify | Select-Object -Last 1)）"

Write-Host "`n=== 完成 ===" -ForegroundColor Green
Write-Host "MSIX : $MsixOut"
Write-Host "证书 : $PfxPath (密码 $CertPassword)"
Write-Host "侧载 : 以管理员运行 install-msix.ps1"
