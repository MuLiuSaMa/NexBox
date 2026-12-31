$ErrorActionPreference = "Stop"

$Root = Split-Path -Parent $PSScriptRoot
$Project = Join-Path $Root "monitor\NexBoxMonitor.csproj"
$Output = Join-Path $Root "monitor\bin\Release\net48"

Write-Host "Building NexBoxMonitor..." -ForegroundColor Cyan
& dotnet build $Project -c Release
if ($LASTEXITCODE -ne 0) {
    throw "NexBoxMonitor build failed (exit=$LASTEXITCODE)"
}

$RequiredFiles = @(
    "NexBoxMonitor.exe",
    "NexBoxMonitor.exe.config",
    "LibreHardwareMonitorLib.dll"
)
foreach ($File in $RequiredFiles) {
    $Path = Join-Path $Output $File
    if (-not (Test-Path -LiteralPath $Path)) {
        throw "NexBoxMonitor build output is incomplete: $Path"
    }
}

Write-Host "NexBoxMonitor build completed: $Output" -ForegroundColor Green
