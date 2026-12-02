<#
.SYNOPSIS
Starts the emulator, installs the debug APK, and launches the application.

.DESCRIPTION
Boots the configured AVD when no emulator is attached, installs the APK built
by android/build-debug.ps1, starts the application, and forwards the WebView
DevTools socket to a loopback port. The WebView serves the DevTools endpoint on
an abstract Unix socket inside the device, so `adb forward` is the only way to
reach it from the host.

Requires PowerShell 7 (pwsh), the Android SDK, and an API 36 x86_64 AVD.

.EXAMPLE
pwsh -File android/run-emulator.ps1

.EXAMPLE
pwsh -File android/run-emulator.ps1 -Clean -Port 9222
#>
[CmdletBinding()]
param(
  [string]$Avd = "bluewhale-api36",
  [string]$Apk,
  [int]$Port = 9222,
  [switch]$Clean,
  [switch]$NoForward
)

$ErrorActionPreference = "Stop"

$packageName = "com.berryui.bluewhale"
$activityName = "$packageName/.MainActivity"
$root = Split-Path -Parent $PSScriptRoot

function Get-RequiredDirectory([string]$Path, [string]$Setting) {
  if ([string]::IsNullOrWhiteSpace($Path)) {
    throw "$Setting is not set."
  }
  if (-not (Test-Path $Path -PathType Container)) {
    throw "$Setting is $Path, which is not a directory."
  }
  return (Resolve-Path $Path).Path
}

$sdk = Get-RequiredDirectory $env:ANDROID_HOME "ANDROID_HOME"
$adb = Join-Path $sdk "platform-tools/adb.exe"
$emulator = Join-Path $sdk "emulator/emulator.exe"
if (-not (Test-Path $adb)) { throw "adb was not found at $adb." }
if (-not (Test-Path $emulator)) { throw "The emulator was not found at $emulator." }

function Get-AttachedEmulator {
  $lines = & $adb devices 2>$null
  foreach ($line in $lines) {
    $parts = ($line -split "\s+") | Where-Object { $_ }
    if ($parts.Count -ge 2 -and $parts[0] -like "emulator-*" -and $parts[1] -eq "device") {
      return $parts[0]
    }
  }
  return $null
}

$serial = Get-AttachedEmulator
if (-not $serial) {
  Write-Host "Starting the $Avd emulator..."
  Start-Process -FilePath $emulator -ArgumentList @("-avd", $Avd) -WindowStyle Minimized | Out-Null
  $deadline = (Get-Date).AddMinutes(5)
  while (-not $serial -and (Get-Date) -lt $deadline) {
    Start-Sleep -Seconds 2
    $serial = Get-AttachedEmulator
  }
  if (-not $serial) { throw "The emulator did not attach within five minutes." }
}

$deadline = (Get-Date).AddMinutes(5)
while ((Get-Date) -lt $deadline) {
  $booted = (& $adb -s $serial shell getprop sys.boot_completed 2>$null) -join ""
  if ($booted.Trim() -eq "1") { break }
  Start-Sleep -Seconds 2
}
$booted = (& $adb -s $serial shell getprop sys.boot_completed 2>$null) -join ""
if ($booted.Trim() -ne "1") { throw "The emulator did not finish booting." }
$model = (& $adb -s $serial shell getprop ro.product.model) -join ""
$release = (& $adb -s $serial shell getprop ro.build.version.release) -join ""
$sdkLevel = (& $adb -s $serial shell getprop ro.build.version.sdk) -join ""
Write-Host "Device: $serial · $($model.Trim()) · Android $($release.Trim()) (API $($sdkLevel.Trim()))"

if (-not $Apk) {
  $apkDirectory = Join-Path $root "desktop/src-tauri/gen/android/app/build/outputs/apk/x86_64/debug"
  $Apk = Get-ChildItem $apkDirectory -Filter "*.apk" -ErrorAction SilentlyContinue |
    Sort-Object LastWriteTime -Descending |
    Select-Object -First 1 -ExpandProperty FullName
  if (-not $Apk) {
    throw "No APK was found under $apkDirectory; run android/build-debug.ps1 first."
  }
}
if (-not (Test-Path $Apk)) { throw "The APK $Apk does not exist." }

Write-Host "Installing $Apk..."
& $adb -s $serial install -r $Apk
if ($LASTEXITCODE -ne 0) { throw "The APK could not be installed." }

if ($Clean) {
  & $adb -s $serial shell pm clear $packageName | Out-Null
  Write-Host "Application data cleared."
}

$started = Get-Date
& $adb -s $serial shell am start -W -n $activityName
if ($LASTEXITCODE -ne 0) { throw "The application could not be started." }
$elapsed = ((Get-Date) - $started).TotalMilliseconds
Write-Host ("Start:  {0:N0} ms" -f $elapsed)

if ($NoForward) { return }

$deadline = (Get-Date).AddMinutes(2)
$appProcessId = $null
while (-not $appProcessId -and (Get-Date) -lt $deadline) {
  $values = (& $adb -s $serial shell pidof $packageName 2>$null) -join ""
  $appProcessId = $values.Trim().Split(" ")[0]
  if (-not $appProcessId) { Start-Sleep -Seconds 1 }
}
if (-not $appProcessId) { throw "The application process did not start." }

& $adb -s $serial forward "tcp:$Port" "localabstract:webview_devtools_remote_$appProcessId" | Out-Null
Write-Host "DevTools: http://127.0.0.1:$Port/json/version"
Write-Host "End-to-end: node e2e/android/run.mjs --adb `"$adb`" --serial $serial"
Write-Host "Data:   adb -s $serial shell run-as $packageName ls -lR ledgers"
