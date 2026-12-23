<#
.SYNOPSIS
    Flash a packaged NOR image through the controller's HID/SDP path.

.DESCRIPTION
    Steps:
      1. ask the running controller firmware to reboot into the NXP SDP ROM
         (vendor HID feature report 0x10, no cable replug needed);
      2. wait for the SDP USB device (1fc9:0135);
      3. hand the device to WSL and run stadiatool's flashloader/firmware write.

    Requires: Windows with usbipd-win, a WSL distribution, and python3 + libusb
    inside that distribution.  The stadiatool copy shipped in
    firmware\tools\stadiatool is used by default.

    Hardware recovery when the HID path is unavailable: hold OPTIONS while
    plugging USB (18d1:946b), then press OPTIONS + ASSISTANT + A + Y to enter
    SDP (1fc9:0135), then rerun this script.

.PARAMETER Fw
    NOR image to flash (required), e.g. firmware\out\stadia-plus-firmware-<version>-<commit>.bin.

.PARAMETER Distro
    WSL distribution name used for usbipd attach and stadiatool (required).

.PARAMETER ToolDir
    Path to stadiatool inside Windows.  Defaults to firmware\tools\stadiatool.
#>
param(
    [string]$Fw = '',
    [string]$Log = '',
    [int]$SdpWait = 60,
    [string]$Distro = '',
    [string]$ToolDir = ''
)

$ErrorActionPreference = 'Stop'
$tools = $PSScriptRoot
$package = Join-Path $tools '..\..'
$outDir = Join-Path $tools '..\out'
New-Item -ItemType Directory -Force -Path $outDir | Out-Null

if (-not $Fw) { throw 'pass -Fw <image.bin> (build one with tools\build.ps1)' }
if (-not $Distro) { throw 'pass -Distro <name> (see: wsl -l -q)' }
if (-not $Log) {
    $Log = Join-Path $outDir 'flash.log'
}
if (-not $ToolDir) {
    $ToolDir = Join-Path $tools 'stadiatool'
}

$exe = Join-Path $package 'builds\windows\stadia-hid-config.exe'
$cycle = Join-Path $tools 'auto_cycle.ps1'

if (-not (Test-Path $exe)) { throw "missing $exe" }
if (-not (Test-Path $Fw)) { throw "missing firmware $Fw" }
if (-not (Test-Path $cycle)) { throw "missing $cycle" }
if (-not (Test-Path $ToolDir)) { throw "missing stadiatool directory $ToolDir" }
if (-not (Get-Command usbipd -ErrorAction SilentlyContinue)) {
    throw 'usbipd-win is required: https://github.com/dorssel/usbipd-win'
}
if (-not (Get-Command wsl.exe -ErrorAction SilentlyContinue)) {
    throw 'WSL is required for the NXP SDP flashloader'
}

Write-Host "firmware: $Fw"
Write-Host "entering SDP over HID feature report 0x10 ..."
& $exe sdp
if ($LASTEXITCODE -ne 0) { throw "ENTER_SDP failed: $LASTEXITCODE" }

$sdp = $null
$end = (Get-Date).AddSeconds($SdpWait)
while ((Get-Date) -lt $end) {
    $sdp = usbipd list 2>&1 | Select-String -Pattern '1fc9:0135' | Select-Object -First 1
    if ($sdp) { break }
    Start-Sleep -Seconds 1
}
if (-not $sdp) {
    throw 'SDP 1fc9:0135 not seen. Use hardware recovery: hold OPTIONS while plugging USB (18d1:946b), then OPTIONS+ASSISTANT+A+Y.'
}
Write-Host "SDP: $($sdp.Line.Trim())"

& powershell -NoProfile -ExecutionPolicy Bypass -File $cycle `
    -NoS -FwWin $Fw -LogWin $Log -SdpWait $SdpWait -Distro $Distro -ToolDir $ToolDir
if ($LASTEXITCODE -ne 0) { throw "flash cycle failed: $LASTEXITCODE" }
Write-Host 'Flash cycle finished.'
