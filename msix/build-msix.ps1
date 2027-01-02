# ============================================================
# NexBox MSIX 一键打包脚本（Microsoft Store 最小能力版）
# 入口：npm run msix:store
#   固定执行 Rune Store release 构建（npm run rune:build:store）-> staging -> Assets/PRI/Manifest
#   -> makeappx -> 自签测试证书签名，输出 msix/NexBox_<版本>_x64_mincaps.msix。
# ============================================================
param(
    # Identity Name / Publisher 必须与 Partner Center 保留名和账号 Publisher ID 完全一致
    [string]$IdentityName = "MuLiuSaMa.NexBox",
    [string]$Publisher = "CN=30F199CB-855A-42F4-96A9-F43088B508BF",
    [string]$PublisherDisplayName = "MuLiu_SaMa",
    [string]$CertPassword = "NexBoxTest"
)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
$WorkDir = $PSScriptRoot
$Staging = Join-Path $WorkDir "staging"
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
# MSIX 版本号必须为四段式（如 27.2.0 -> 27.2.0.0）
$parts = $Version.Split('.')
while ($parts.Count -lt 4) { $parts += '0' }
$Version = $parts -join '.'
Write-Host "[2/6] 应用版本：$Version"

Write-Host "      正在构建 Rune Store release（npm run rune:build:store）..."
Push-Location $Root
try {
    & npm run rune:build:store
    if ($LASTEXITCODE -ne 0) { throw "Rune Store release 构建失败 (exit=$LASTEXITCODE)" }
} finally {
    Pop-Location
}

# --- 构建最新监控器，确保 staging 不包含旧二进制 ---
$buildMonitor = Join-Path $Root "scripts\build-monitor.ps1"
if (-not (Test-Path -LiteralPath $buildMonitor)) { throw "未找到监控器构建脚本：$buildMonitor" }
& $buildMonitor
if (-not $?) { throw "NexBoxMonitor 构建失败" }

# --- 准备 staging：直接从 Rune Store release 复制 ---
if (Test-Path $Staging) { Remove-Item $Staging -Recurse -Force }
New-Item -ItemType Directory -Path $Staging -Force | Out-Null

$mainExe = Join-Path $Root "desktop\target\dist-store\NexBox.exe"
$mainDll = Join-Path $Root "desktop\target\dist-store\NexBox.dll"
if (-not (Test-Path -LiteralPath $mainExe) -or -not (Test-Path -LiteralPath $mainDll)) {
    throw "未找到 Rune Store 薄壳产物（NexBox.exe + NexBox.dll）：desktop\target\dist-store\"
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

# PawnIO_setup.exe 只保留 resources\binaries\ 下一份；nvapi64.lib 为链接期文件不随包分发。
foreach ($file in @("nvidiaProfileInspector.exe", "nvidiaProfileInspector.exe.config", "Reference.xml")) {
    $src = Join-Path $Root $file
    if (Test-Path $src) { Copy-Item $src (Join-Path $Staging $file) -Force }
    else { Write-Warning "根目录资源不存在，已跳过: $file" }
}

# winapp2.ini 已压缩内嵌进 DLL，不再随包分发；icc-tools 会触发商店审核/预处理不过，固定剔除。
foreach ($rm in @("resources\winapp2.ini", "resources\binaries\icc-tools")) {
    $rp = Join-Path $Staging $rm
    if (Test-Path $rp) { Remove-Item $rp -Recurse -Force; Write-Host "  [EXCLUDE] 已剔除: $rm" }
}
Write-Host "[3/6] Rune Store release staging 完成：$((Get-ChildItem $Staging -Recurse -File | Measure-Object).Count) 个文件"

# --- Assets 图标 ---
# Assets 完全由本脚本重建，unplated 变体必须每次随包重新生成，否则任务栏/开始菜单会回退主题色底板。
$Assets = "$Staging\Assets"
New-Item -ItemType Directory -Path $Assets -Force | Out-Null
foreach ($icon in @("Square44x44Logo.png", "Square150x150Logo.png", "StoreLogo.png")) {
    Copy-Item "$IconsDir\$icon" "$Assets\$icon" -Force
}
& "$WorkDir\gen-assets.ps1" -SourcePng "$IconsDir\icon.png" -OutDir $Assets -BaseName "Square44x44Logo" -PaddingPercent 100

# PRI 必须用 makepri 生成 resources.pri，否则 Shell 无法解析 targetsize-N / _altform-unplated 变体。
$MakePri = "$($sdkVer.FullName)\x64\makepri.exe"
& $MakePri createconfig /cf "$WorkDir\priconfig.xml" /dq zh-cn /pv 10.0.0 /o | Out-Null
if ($LASTEXITCODE -ne 0) { throw "makepri createconfig 失败 (exit=$LASTEXITCODE)" }
# 去掉 packaging 节（autoResourcePackage 拆分）：全部并入单个 resources.pri
$cfg = Get-Content "$WorkDir\priconfig.xml" -Raw
$cfg = $cfg -replace '(?s)\s*<packaging>.*?</packaging>', ''
[System.IO.File]::WriteAllText("$WorkDir\priconfig.xml", $cfg, (New-Object System.Text.UTF8Encoding($false)))
& $MakePri new /pr $Staging /cf "$WorkDir\priconfig.xml" /of "$Staging\resources.pri" /o
if ($LASTEXITCODE -ne 0) { throw "makepri new 失败 (exit=$LASTEXITCODE)" }
Write-Host "  [PRI] resources.pri 已生成：$((Get-Item "$Staging\resources.pri").Length) 字节"

# --- AppxManifest.xml（最小能力：仅 runFullTrust，不带 unvirtualizedResources） ---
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
    <Resource Language="zh-tw" />
    <Resource Language="en-us" />
  </Resources>
  <Applications>
    <Application Id="NexBox" Executable="nexbox.exe" EntryPoint="Windows.FullTrustApplication">
      <uap:VisualElements DisplayName="新境盒" Description="NexBox 全能系统工具箱" BackgroundColor="transparent" Square150x150Logo="Assets\Square150x150Logo.png" Square44x44Logo="Assets\Square44x44Logo.png" />
    </Application>
  </Applications>
  <Capabilities>
    <rescap:Capability Name="runFullTrust" />
  </Capabilities>
</Package>
"@
[System.IO.File]::WriteAllText("$Staging\AppxManifest.xml", $manifest, (New-Object System.Text.UTF8Encoding($false)))
Write-Host "[4/6] AppxManifest.xml 已生成"

# --- makeappx 打包 ---
$MsixOut = "$WorkDir\NexBox_${Version}_x64_mincaps.msix"
if (Test-Path $MsixOut) { Remove-Item $MsixOut -Force }
& $MakeAppx pack /d $Staging /p $MsixOut /o 2>&1 | Out-Null
if (-not (Test-Path $MsixOut)) { throw "makeappx 打包失败" }
Write-Host ("[5/6] MSIX 已生成：{0}  ({1:N1} MB)" -f $MsixOut, ((Get-Item $MsixOut).Length / 1MB))

# --- 自签测试证书 + 签名（本地侧载验证用；提交商店后由微软重新签名） ---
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
