# transgo Windows x64 发布打包：构建两个字体变体，产出便携 zip 与 NSIS 安装包。
# 用法：pwsh -File scripts/package-windows.ps1 [-Version 0.1.2] [-OutDir dist\release] [-NsisPath C:\...\makensis.exe]
param(
    [string]$Version = "",
    [string]$OutDir = "",
    [string]$NsisPath = ""
)

$ErrorActionPreference = "Stop"
Set-StrictMode -Version Latest

$Root = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
Set-Location $Root

if ([string]::IsNullOrWhiteSpace($Version)) {
    $line = Select-String -Path (Join-Path $Root "Cargo.toml") -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1
    if ($null -eq $line) { throw "Cannot read version from Cargo.toml" }
    $Version = $line.Matches[0].Groups[1].Value
}
if ([string]::IsNullOrWhiteSpace($OutDir)) {
    $OutDir = Join-Path $Root "dist\release"
}
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$OutDir = (Resolve-Path $OutDir).Path

if ([string]::IsNullOrWhiteSpace($NsisPath)) {
    $cmd = Get-Command "makensis" -ErrorAction SilentlyContinue
    if ($null -ne $cmd) {
        $NsisPath = $cmd.Source
    } else {
        foreach ($candidate in @(
            "${env:ProgramFiles(x86)}\NSIS\makensis.exe",
            "$env:ProgramFiles\NSIS\makensis.exe"
        )) {
            if (Test-Path $candidate) { $NsisPath = $candidate; break }
        }
    }
}
if ([string]::IsNullOrWhiteSpace($NsisPath) -or -not (Test-Path $NsisPath)) {
    throw "makensis not found. Install NSIS (e.g. choco install nsis -y) or pass -NsisPath."
}

Write-Host "Building transgo v$Version for Windows x64 ..."
cargo build --release -p transgo-cli
if ($LASTEXITCODE -ne 0) { throw "cargo build transgo-cli failed" }
$CliBin = Join-Path $Root "target\release\transgo.exe"
if (-not (Test-Path $CliBin)) { throw "Missing $CliBin" }

$StageRoot = Join-Path $OutDir ".stage-windows"
if (Test-Path $StageRoot) { Remove-Item -Recurse -Force $StageRoot }
New-Item -ItemType Directory -Force -Path $StageRoot | Out-Null

function Pack-Variant {
    param([string]$Variant, [string]$VariantLabel)
    if ($Variant -eq "embedded-font") {
        cargo build --release -p transgo-gui --features embedded-font
    } else {
        cargo build --release -p transgo-gui
    }
    if ($LASTEXITCODE -ne 0) { throw "cargo build transgo-gui ($Variant) failed" }
    $GuiBin = Join-Path $Root "target\release\transgo-gui.exe"
    if (-not (Test-Path $GuiBin)) { throw "Missing $GuiBin" }

    $stage = Join-Path $StageRoot $Variant
    New-Item -ItemType Directory -Force -Path $stage | Out-Null
    Copy-Item $CliBin (Join-Path $stage "transgo.exe") -Force
    Copy-Item $GuiBin (Join-Path $stage "transgo-gui.exe") -Force
    Copy-Item (Join-Path $Root "packaging\windows\README.txt") (Join-Path $stage "README.txt") -Force
    if ($Variant -eq "embedded-font") {
        Copy-Item (Join-Path $Root "crates\transgo-gui\assets\OFL.txt") (Join-Path $stage "OFL.txt") -Force
    }

    $zipName = "transgo-v$Version-windows-x64-$Variant-portable.zip"
    $zipPath = Join-Path $OutDir $zipName
    if (Test-Path $zipPath) { Remove-Item -Force $zipPath }
    Compress-Archive -Path (Join-Path $stage "*") -DestinationPath $zipPath -CompressionLevel Optimal
    Write-Host "packaged $zipName ($VariantLabel)"

    $setupName = "transgo-v$Version-windows-x64-$Variant-setup.exe"
    $setupPath = Join-Path $OutDir $setupName
    if (Test-Path $setupPath) { Remove-Item -Force $setupPath }
    $nsi = Join-Path $Root "packaging\windows\installer.nsi"
    $icon = Join-Path $Root "crates\transgo-gui\assets\transgo.ico"
    & $NsisPath "/DAPP_VERSION=$Version" "/DAPP_VARIANT=$Variant" "/DVARIANT_LABEL=$VariantLabel" "/DSOURCE_DIR=$stage" "/DOUTFILE=$setupPath" "/DICON_FILE=$icon" $nsi
    if ($LASTEXITCODE -ne 0) { throw "makensis failed for $Variant" }
    if (-not (Test-Path $setupPath)) { throw "Missing $setupPath after makensis" }
    Write-Host "packaged $setupName ($VariantLabel)"
}

Pack-Variant "standard" "Standard"
Pack-Variant "embedded-font" "Embedded Font"

Remove-Item -Recurse -Force $StageRoot
Get-ChildItem $OutDir -Filter "transgo-v$Version-windows-x64-*" | ForEach-Object {
    Write-Host ("{0}  ({1:N1} MB)" -f $_.Name, ($_.Length / 1MB))
}
