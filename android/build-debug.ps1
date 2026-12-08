<#
.SYNOPSIS
Builds the Android debug APK for one ABI.

.DESCRIPTION
Builds the shared interface, the Rust application library for the Android
target, and the Gradle project, then prints the APK path. The Tauri CLI's
Android build is not used: it sets TARGET_CC to a Windows path whose
backslashes MSYS2 make strips while building the vendored OpenSSL. This script
builds the library with plain cargo (MSYS2 Perl and Make on PATH, the NDK
linker as CARGO_TARGET_*_LINKER) and lets Gradle only assemble.

Requires PowerShell 7 (pwsh), the Android SDK with NDK 27.2, JDK 21, and
MSYS2 with make. See android/README.md for the environment variables.

.EXAMPLE
pwsh -File android/build-debug.ps1

.EXAMPLE
pwsh -File android/build-debug.ps1 -Abi arm64-v8a
#>
[CmdletBinding()]
param(
  [ValidateSet("x86_64", "arm64-v8a")]
  [string]$Abi = "x86_64",
  [switch]$SkipFrontend
)

$ErrorActionPreference = "Stop"

$root = Split-Path -Parent $PSScriptRoot
$gradleProject = Join-Path $root "desktop/src-tauri/gen/android"

$targets = @{
  "x86_64" = @{
    Rust = "x86_64-linux-android"
    Flavor = "x86_64"
    GradleFlavor = "X86_64"
    Clang = "x86_64-linux-android24-clang"
    JniLibs = "x86_64"
    EnvName = "X86_64_LINUX_ANDROID"
  }
  "arm64-v8a" = @{
    Rust = "aarch64-linux-android"
    Flavor = "arm64"
    GradleFlavor = "Arm64"
    Clang = "aarch64-linux-android24-clang"
    JniLibs = "arm64-v8a"
    EnvName = "AARCH64_LINUX_ANDROID"
  }
}
$target = $targets[$Abi]

function Get-RequiredDirectory([string]$Path, [string]$Setting) {
  if ([string]::IsNullOrWhiteSpace($Path)) {
    throw "$Setting is not set."
  }
  if (-not (Test-Path $Path -PathType Container)) {
    throw "$Setting is $Path, which is not a directory."
  }
  return (Resolve-Path $Path).Path
}

$javaHome = Get-RequiredDirectory $env:JAVA_HOME "JAVA_HOME"
$sdk = Get-RequiredDirectory $env:ANDROID_HOME "ANDROID_HOME"
$ndk = Get-RequiredDirectory $env:NDK_HOME "NDK_HOME"
$msys2 = if ($env:MSYS2_ROOT) { $env:MSYS2_ROOT } else { "C:\msys64" }
$msysBin = Get-RequiredDirectory (Join-Path $msys2 "usr/bin") "MSYS2_ROOT"
$ndkBin = Get-RequiredDirectory (Join-Path $ndk "toolchains/llvm/prebuilt/windows-x86_64/bin") "NDK_HOME"
$linker = Join-Path $ndkBin "$($target.Clang).cmd"
if (-not (Test-Path $linker)) {
  throw "The NDK linker $linker does not exist."
}
if (-not (Test-Path (Join-Path $msysBin "make.exe"))) {
  throw "GNU make was not found in $msysBin."
}
if (-not (Test-Path $gradleProject -PathType Container)) {
  throw "$gradleProject does not exist; run 'pnpm tauri android init --ci' first."
}

# The Tauri CLI sets these for its own builds with Windows separators, which
# MSYS2 make strips. Start from a clean environment.
Remove-Item Env:PERL5LIB -ErrorAction SilentlyContinue
foreach ($name in "TARGET_CC", "TARGET_CXX", "TARGET_AR", "TARGET_RANLIB") {
  Remove-Item "Env:$name" -ErrorAction SilentlyContinue
}

# Host build scripts (OpenSSL, jni-sys) need MSVC and Perl. Import the
# environment from a command script named by BLUEWHALE_BUILD_ENV (or the
# repository's target/build-env.bat) so the build does not depend on the shell
# that started it.
$buildEnv = if ($env:BLUEWHALE_BUILD_ENV) {
  $env:BLUEWHALE_BUILD_ENV
} else {
  Join-Path $root "target/build-env.bat"
}
if (Test-Path $buildEnv) {
  Write-Host "Importing the build environment from $buildEnv"
  & cmd /c "call `"$buildEnv`" >nul 2>&1 && set" | ForEach-Object {
    if ($_ -match "^([^=]+)=(.*)$") {
      Set-Item -Path "Env:$($matches[1])" -Value $matches[2]
    }
  }
} elseif (-not (Get-Command cl.exe -ErrorAction SilentlyContinue)) {
  Write-Warning "No build environment: set BLUEWHALE_BUILD_ENV to a script that calls vcvars64.bat."
}
if (-not $env:ProgramData) { $env:ProgramData = "C:\ProgramData" }
$env:JAVA_HOME = $javaHome
$env:ANDROID_HOME = $sdk
$env:NDK_HOME = $ndk
$env:Path = @(
  (Join-Path $javaHome "bin")
  $ndkBin
  (Join-Path $sdk "platform-tools")
  $env:Path
  $msysBin
) -join ";"
Set-Item -Path "Env:CARGO_TARGET_$($target.EnvName)_LINKER" -Value $linker

# The vendored OpenSSL is configured by a Perl script that must emit Unix paths
# for an Android target. The Windows Perl used for host build scripts rejects
# that, so the cross-compiled library uses the MSYS2 Perl instead.
$env:OPENSSL_SRC_PERL = Join-Path $msysBin "perl.exe"

$started = Get-Date

if (-not $SkipFrontend) {
  Write-Host "Building the shared interface..."
  Push-Location $root
  try {
    & pnpm --filter @bluewhale/ui build
    if ($LASTEXITCODE -ne 0) { throw "The interface build failed." }
  } finally {
    Pop-Location
  }
}

Write-Host "Building the Rust library for $($target.Rust)..."
Push-Location $root
try {
  & cargo build -p bluewhale-desktop --target $target.Rust --lib --features tauri/custom-protocol
  if ($LASTEXITCODE -ne 0) { throw "The Rust build failed." }
} finally {
  Pop-Location
}

$library = Join-Path $root "target/$($target.Rust)/debug/libbluewhale_desktop_lib.so"
if (-not (Test-Path $library)) {
  throw "The Android library was not produced at $library."
}
$jniLibs = Join-Path $gradleProject "app/src/main/jniLibs/$($target.JniLibs)"
New-Item -ItemType Directory -Force -Path $jniLibs | Out-Null
Copy-Item $library (Join-Path $jniLibs "libbluewhale_desktop_lib.so") -Force

# The Tauri CLI generates these support files before Gradle runs. They are
# gitignored, so the build regenerates them.
$tauriManifest = (& cargo metadata --format-version 1 | ConvertFrom-Json).packages |
  Where-Object { $_.name -eq "tauri" } |
  Select-Object -First 1
if (-not $tauriManifest) {
  throw "Cargo metadata did not list the tauri package."
}
$tauriAndroid = Join-Path (Split-Path -Parent $tauriManifest.manifest_path) "mobile/android"
if (-not (Test-Path $tauriAndroid -PathType Container)) {
  throw "The Tauri Android library was not found at $tauriAndroid."
}
# Java strings accept forward slashes; they need no escaping.
$tauriAndroidGradle = $tauriAndroid.Replace("\", "/")

@"
include ':tauri-android'
project(':tauri-android').projectDir = new File("$tauriAndroidGradle")
"@ | Set-Content (Join-Path $gradleProject "tauri.settings.gradle") -Encoding utf8

@"
// THIS IS AN AUTOGENERATED FILE. DO NOT EDIT THIS FILE DIRECTLY.
val implementation = configurations.getByName("implementation")
dependencies {
  implementation("androidx.lifecycle:lifecycle-process:2.10.0")
  implementation(project(":tauri-android"))
}
"@ | Set-Content (Join-Path $gradleProject "app/tauri.build.gradle.kts") -Encoding utf8

$config = Get-Content (Join-Path $root "desktop/src-tauri/tauri.conf.json") -Raw | ConvertFrom-Json
$version = [version]$config.version
$versionCode = $version.Major * 1000000 + $version.Minor * 1000 + $version.Build
@(
  "# THIS IS AN AUTOGENERATED FILE. DO NOT EDIT THIS FILE DIRECTLY."
  "tauri.android.versionName=$($config.version)"
  "tauri.android.versionCode=$versionCode"
) | Set-Content (Join-Path $gradleProject "app/tauri.properties") -Encoding utf8

"# Keep rules generated by the Tauri CLI are not needed for the debug build." |
  Set-Content (Join-Path $gradleProject "app/proguard-tauri.pro") -Encoding utf8

$assets = Join-Path $gradleProject "app/src/main/assets"
New-Item -ItemType Directory -Force -Path $assets | Out-Null
Copy-Item (Join-Path $root "desktop/src-tauri/tauri.conf.json") (Join-Path $assets "tauri.conf.json") -Force

# A stale APK can make Gradle reuse the previous output and leave padding
# behind when the native library changes (observed as an APK twice the
# expected size); remove it before assembling.
$apkOutput = Join-Path $gradleProject "app/build/outputs/apk/$($target.Flavor)/debug"
if (Test-Path $apkOutput) {
  Remove-Item $apkOutput -Recurse -Force
}

Write-Host "Assembling the $($target.Flavor) debug APK..."
Push-Location $gradleProject
try {
  & (Join-Path $gradleProject "gradlew.bat") "assemble$($target.GradleFlavor)Debug" `
    "-x" "rustBuild$($target.GradleFlavor)Debug" `
    "-x" "rustBuildUniversalDebug" "--console=plain"
  if ($LASTEXITCODE -ne 0) { throw "The Gradle build failed." }
} finally {
  Pop-Location
}

$apk = Get-ChildItem (Join-Path $gradleProject "app/build/outputs/apk/$($target.Flavor)/debug") -Filter "*.apk" -ErrorAction SilentlyContinue |
  Select-Object -First 1
if (-not $apk) {
  $apk = Get-ChildItem (Join-Path $gradleProject "app/build/outputs/apk") -Filter "*.apk" -Recurse |
    Select-Object -First 1
}
if (-not $apk) {
  throw "Gradle did not produce an APK."
}

$elapsed = (Get-Date) - $started
Write-Host ""
Write-Host "APK:    $($apk.FullName)"
Write-Host "Size:   $('{0:N0}' -f $apk.Length) bytes"
Write-Host "Built:  $('{0:hh\:mm\:ss}' -f $elapsed)"
