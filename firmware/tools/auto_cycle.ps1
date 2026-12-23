<#
.SYNOPSIS
    Low-level usbipd/WSL flash cycle for an NXP SDP device.

.DESCRIPTION
    The controller must already be in SDP mode (1fc9:0135).  This script
    detaches it from Windows, attaches it to the chosen WSL distribution, runs
    stadiatool's flashloader, re-attaches the second-stage device and writes the
    NOR image.  flash_prod.ps1 calls this automatically with -NoS.

    Normally you should run flash_prod.ps1; this file exists so the recovery
    path (already in SDP) can be driven directly.

.PARAMETER FwWin
    Windows path to the NOR image to write.

.PARAMETER Distro
    WSL distribution name (required; see `wsl -l -q`).

.PARAMETER ToolDir
    Windows path to the stadiatool directory (contains stadiatool.py).
#>
param(
    [string]$FwWin = '',
    [string]$LogWin = '',
    [int]$SdpWait = 120,
    [switch]$NoS,
    [string]$Distro = '',
    [string]$ToolDir = ''
)

if (-not $Distro) { throw 'pass -Distro <name> (see: wsl -l -q)' }
$ErrorActionPreference = 'Continue'
$tools = $PSScriptRoot
if (-not $LogWin) {
    $outDir = Join-Path $tools '..\out'
    New-Item -ItemType Directory -Force -Path $outDir | Out-Null
    $LogWin = Join-Path $outDir 'flash-cycle.log'
}
if (-not $ToolDir) { $ToolDir = Join-Path $tools 'stadiatool' }

function To-WslPath([string]$p) {
    $full = [System.IO.Path]::GetFullPath($p)
    $drive = $full.Substring(0, 1).ToLowerInvariant()
    $rest = $full.Substring(2) -replace '\\', '/'
    return "/mnt/$drive$rest"
}

$toolDirWsl = To-WslPath $ToolDir
function Log($m) {
    $l = '[{0:HH:mm:ss}] {1}' -f (Get-Date), $m
    Write-Host $l
    Add-Content $LogWin $l -Encoding UTF8
}
function Get-Devs {
    $out = @()
    foreach ($l in (& usbipd list 2>&1)) {
        $m = [regex]::Match($l, '^\s*(\d+-\d+(?:\.\d+)*)\s+([0-9a-fA-F]{4}:[0-9a-fA-F]{4})\s+(.*)$')
        if ($m.Success) {
            $out += [pscustomobject]@{ BusId = $m.Groups[1].Value; VidPid = $m.Groups[2].Value.ToLower() }
        }
    }
    return $out
}
function Wait-Dev([string]$vp, [int]$sec) {
    $end = (Get-Date).AddSeconds($sec)
    while ((Get-Date) -lt $end) {
        $d = Get-Devs | Where-Object { $_.VidPid -eq $vp } | Select-Object -First 1
        if ($d) { return $d }
        Start-Sleep -Milliseconds 500
    }
    return $null
}
function Wsl($cmd) {
    $o = & wsl.exe -d $Distro -u root -- bash -lc $cmd 2>&1
    $o | ForEach-Object { Log ('  ' + $_) }
    return $LASTEXITCODE
}
function KillStale {
    [void](& wsl.exe -d $Distro -u root -- bash -lc "pkill -9 -f 'stadiatool|fast_dump' 2>/dev/null; sleep 1; exit 0" 2>&1)
}

Set-Content $LogWin "=== auto cycle $(Get-Date -Format s) fw=$FwWin ===" -Encoding UTF8
Log "distro=$Distro stadiatool=$toolDirWsl"

$sdp = Get-Devs | Where-Object { $_.VidPid -eq '1fc9:0135' } | Select-Object -First 1
if (-not $sdp -and -not $NoS) {
    # Optional COM path: ask a diagnostic-console build to enter SDP.
    $port = [System.IO.Ports.SerialPort]::GetPortNames() | Select-Object -First 1
    if ($port) {
        try {
            $sp = New-Object System.IO.Ports.SerialPort $port, 115200, 'None', 8, 'One'
            $sp.DtrEnable = $true; $sp.RtsEnable = $true
            $sp.Open(); Start-Sleep -Milliseconds 300
            $sp.Write("S`r`n")
            Start-Sleep -Milliseconds 400
            try { $sp.Close() } catch {}
            Log "sent 'S' on $port"
        } catch { Log "COM send failed: $($_.Exception.Message)" }
    } else { Log 'no COM port for S' }
    Log "waiting for SDP (up to $SdpWait s)..."
    $sdp = Wait-Dev '1fc9:0135' $SdpWait
}
if (-not $sdp) { Log 'ERROR: SDP not seen'; exit 1 }
Log "SDP at $($sdp.BusId)"

KillStale
& usbipd detach --busid $sdp.BusId 2>&1 | Out-Null
Start-Sleep -Seconds 1
& usbipd attach --wsl -w $Distro --busid $sdp.BusId 2>&1 | ForEach-Object { Log "  attach: $_" }
Start-Sleep -Seconds 2

Log 'flashloader...'
[void](Wsl "cd '$toolDirWsl' && python3 -u stadiatool.py flashloader")
$fl = Wait-Dev '15a2:0073' 60
if (-not $fl) { Log 'ERROR: 15a2 not seen'; exit 1 }
Log "flashloader at $($fl.BusId)"
KillStale
& usbipd detach --busid $fl.BusId 2>&1 | Out-Null
Start-Sleep -Seconds 1
& usbipd attach --wsl -w $Distro --busid $fl.BusId 2>&1 | ForEach-Object { Log "  attach2: $_" }
Start-Sleep -Seconds 6

if ($FwWin -and (Test-Path $FwWin)) {
    $fw = To-WslPath $FwWin
    Log "flashing $FwWin"
    [void](Wsl "cd '$toolDirWsl' && python3 -u stadiatool.py flash_firmware '$fw'")
    $rt = Wait-Dev '18d1:9400' 120
    if ($rt) { Log "OK runtime at $($rt.BusId)" } else { Log 'WARN runtime not seen' }
}
$ports = [System.IO.Ports.SerialPort]::GetPortNames()
Log ('ports: ' + ($ports -join ', '))
Log '=== done ==='
