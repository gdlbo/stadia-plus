<#
.SYNOPSIS
    Build the Stadia+ firmware payload and package a bootable NOR image.

.DESCRIPTION
    Compiles source\main.c with arm-none-eabi-gcc, converts the ELF to the
    expected 1 MiB raw payload, then optionally merges the Bruce IVT/CSF tail
    and validates the result.

    The production image is built with the defaults:
      * production descriptor without CDC (no COM port),
      * BLE settings service, SC/RPA fix, Assistant brightness,
      * STADIA_START_RECONNECT compiled out, so Start is never consumed by the
        wireless reconnect gesture.

.PARAMETER Out
    Base name for the output files, without extension.  Defaults to
    stadia-plus-firmware-<version>-<commit>, plus -diag for a diagnostic
    image and -start-reconnect when that gesture is enabled.  The packaged
    image is <name>.bin, with <name>.bin.sha256 and <name>.json beside it.

.PARAMETER StartReconnect
    Re-enable the wireless Start-to-reconnect gesture.  Do not use this on the
    production image: it can swallow Start while USB input is active.

.PARAMETER DiagnosticCdc
    Keep the CDC-ACM console interfaces (diagnostic image, exposes a COM port).

.PARAMETER NoPackage
    Stop after the raw 1 MiB payload; do not assemble/validate a NOR image.

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File firmware\tools\build.ps1

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File firmware\tools\build.ps1 -DiagnosticCdc
#>
param(
    [string]$Out = '',
    [switch]$StartReconnect,
    [switch]$DiagnosticCdc,
    [switch]$NoPackage
)

$ErrorActionPreference = 'Stop'
$tools = $PSScriptRoot
$source = Join-Path (Split-Path $tools -Parent) 'source'
$buildDir = Join-Path $source 'build'
$outDir = Join-Path (Split-Path $tools -Parent) 'out'
$base = Join-Path (Join-Path (Split-Path $tools -Parent) 'base') 'bruce_pvt_a_prod_signed.bin'

foreach ($tool in @('arm-none-eabi-gcc', 'arm-none-eabi-objcopy')) {
    if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) {
        throw "missing '$tool' in PATH"
    }
}
# Windows usually has 'python', Linux/macOS usually only 'python3'.
$python = if (Get-Command python3 -ErrorAction SilentlyContinue) { 'python3' }
          elseif (Get-Command python -ErrorAction SilentlyContinue) { 'python' }
          else { throw "missing 'python3'/'python' in PATH" }

New-Item -ItemType Directory -Force -Path $buildDir | Out-Null
New-Item -ItemType Directory -Force -Path $outDir | Out-Null

# Build identifier: <version>+<commit>[-dirty].<UTC time>, written to a header so
# no shell quoting is involved.  SOURCE_DATE_EPOCH makes the time reproducible.
$version = (Get-Content (Join-Path (Split-Path $tools -Parent) 'VERSION') -ErrorAction Stop | Select-Object -First 1).Trim()
$commit = 'nogit'
if (Get-Command git -ErrorAction SilentlyContinue) {
    $head = (& git -C $tools rev-parse --short=7 HEAD 2>$null)
    if ($LASTEXITCODE -eq 0 -and $head) {
        $commit = $head.Trim()
        $dirty = & git -C $tools status --porcelain --untracked-files=no -- ../source ../tools ../base 2>$null
        if ($dirty) { $commit += '-dirty' }
    }
}
$stamp = if ($env:SOURCE_DATE_EPOCH) {
    [DateTimeOffset]::FromUnixTimeSeconds([int64]$env:SOURCE_DATE_EPOCH).UtcDateTime
} else { (Get-Date).ToUniversalTime() }
$buildId = '{0}+{1}.{2}' -f $version, $commit, $stamp.ToString('yyyyMMdd\THHmm\Z')
if ($buildId -notmatch '^[\x21-\x7e]{8,56}$') { throw "invalid build id '$buildId'" }
[System.IO.File]::WriteAllText((Join-Path $buildDir 'build_id.h'), "#define STADIA_BUILD_ID `"$buildId`"`n")
Write-Host "build id: $buildId"

if (-not $Out) {
    $Out = "stadia-plus-firmware-$version-$commit"
    if ($DiagnosticCdc) { $Out += '-diag' }
    if ($StartReconnect) { $Out += '-start-reconnect' }
}

$startReconnectFlag = if ($StartReconnect) { '1' } else { '0' }
$sbc = @(Get-ChildItem (Join-Path (Join-Path (Join-Path (Join-Path $source 'vendor') 'sbc_decoder') 'srce') '*.c') | ForEach-Object { $_.FullName })

$gccArgs = @(
    '-mcpu=cortex-m7', '-mthumb', '-Os', '-ffreestanding', '-nostdlib', '-Wall', '-Wextra',
    '-DSTADIA_XBOX_BLE=1', '-DSTADIA_DS_PC=1', '-DSTADIA_MODE_DIAG=1',
    '-DSTADIA_A15=1', '-DSTADIA_A16=1', '-DSTADIA_A17=1', '-DSTADIA_A20=1', '-DSTADIA_NOR=1',
    '-ffunction-sections', '-fdata-sections', '-fwrapv',
    '-Ivendor/sbc_decoder/include', '-Ivendor/tiny_aes', '-Ibuild',
    '-DCBC=0', '-DCTR=0', '-DECB=1', '-DSTADIA_TRIMODE=1', '-DSTADIA_PC_GENERIC=0',
    '-DSTADIA_NVM_ENABLE=1',
    '-DSTADIA_XBOX_AUDIO_PROBE=1', '-DSTADIA_XBOX_A2DP=1',
    '-DSTADIA_JACK_AUDIO=1', '-DSTADIA_JACK_ROUTE=1',
    "-DSTADIA_START_RECONNECT=$startReconnectFlag",
    '-DSTADIA_BLE_PROFILE=1', '-DSTADIA_BLE_STOCK_REPORT=1',
    '-DSTADIA_BLE_SC=1', '-DSTADIA_BLE_RECONNECT_FIX=1', '-DSTADIA_ASSISTANT_BRIGHTNESS=1',
    '-T', 'link_nor.ld', '-Wl,--gc-sections', "-Wl,-Map,build/$Out.map",
    'main.c'
) + $sbc + @('vendor/tiny_aes/aes.c', '-lgcc', '-o', "build/$Out.elf")

if (-not $DiagnosticCdc) {
    # Production image: no CDC-ACM interfaces, no COM port.  The vendor HID
    # configuration interface stays in every profile.
    $gccArgs = @('-DSTADIA_PRODUCTION_NO_CDC=1') + $gccArgs
}

Push-Location $source
try {
    Write-Host "compiling $Out ..."
    & arm-none-eabi-gcc @gccArgs
    if ($LASTEXITCODE -ne 0) { throw "arm-none-eabi-gcc failed ($LASTEXITCODE)" }

    & arm-none-eabi-objcopy -O binary "build/$Out.elf" "build/$Out.bin"
    if ($LASTEXITCODE -ne 0) { throw "arm-none-eabi-objcopy failed ($LASTEXITCODE)" }

    $bin = Join-Path $buildDir "$Out.bin"
    $size = (Get-Item $bin).Length
    if ($size -ne 0x100000) { throw "expected 0x100000-byte payload, got $size" }
    $rawHash = (Get-FileHash $bin -Algorithm SHA256).Hash.ToLower()
    Write-Host "raw payload: $bin ($size bytes, sha256=$rawHash)"
} finally {
    Pop-Location
}

if ($NoPackage) { return }

$image = Join-Path $outDir "$Out.bin"
Write-Host "assembling NOR image ..."
& $python (Join-Path $tools 'assemble_image.py') $bin $base $image --bruce-vectors
if ($LASTEXITCODE -ne 0) { throw "assemble_image.py failed ($LASTEXITCODE)" }

& $python (Join-Path $tools 'validate_image.py') $image
if ($LASTEXITCODE -ne 0) { throw "validate_image.py failed ($LASTEXITCODE)" }

$sha = (Get-FileHash $image -Algorithm SHA256).Hash.ToLower()
$imageName = Split-Path $image -Leaf
[System.IO.File]::WriteAllText("$image.sha256", "$sha  $imageName`n")
$meta = [ordered]@{
    image   = $imageName
    version = $version
    commit  = $commit
    built   = $stamp.ToString('yyyy-MM-ddTHH:mm:ssZ')
    buildId = $buildId
    size    = (Get-Item $image).Length
    sha256  = $sha
} | ConvertTo-Json
[System.IO.File]::WriteAllText((Join-Path $outDir "$Out.json"), "$meta`n")
Write-Host ("firmware image: {0} ({1} bytes, build {2}, sha256={3})" -f $image, (Get-Item $image).Length, $buildId, $sha)
