<#
.SYNOPSIS
Builds the signed Android App Bundle for release.

.DESCRIPTION
Builds the shared interface, the release Rust library for arm64-v8a and
x86_64, generates the Gradle support files the Tauri CLI normally writes (with
release keep rules), and runs `bundleUniversalRelease`. The upload key lives
outside the repository: the signing properties are read from
BLUEWHALE_UPLOAD_PROPERTIES or ~/.bluewhale/upload.properties. Pass
-InitializeKey once to create that key and the properties file.

Requires PowerShell 7 (pwsh), the Android SDK with NDK 27.2, JDK 21, and MSYS2
with make. See android/README.md for the environment variables.

.EXAMPLE
pwsh -File android/build-release.ps1 -InitializeKey

.EXAMPLE
pwsh -File android/build-release.ps1
#>
[CmdletBinding()]
param(
  [switch]$SkipFrontend,
  [switch]$InitializeKey
)

$ErrorActionPreference = "Stop"

$root = Split-Path -Parent $PSScriptRoot
$gradleProject = Join-Path $root "desktop/src-tauri/gen/android"
$keyDirectory = Join-Path $env:USERPROFILE ".bluewhale"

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

$propertiesPath = if ($env:BLUEWHALE_UPLOAD_PROPERTIES) {
  $env:BLUEWHALE_UPLOAD_PROPERTIES
} else {
  Join-Path $keyDirectory "upload.properties"
}

if ($InitializeKey) {
  if (Test-Path $propertiesPath) {
    throw "$propertiesPath already exists; move it away before creating a new upload key."
  }
  New-Item -ItemType Directory -Force -Path $keyDirectory | Out-Null
  $keystore = Join-Path $keyDirectory "upload.jks"
  $password = -join ((48..57) + (65..90) + (97..122) | Get-Random -Count 24 | ForEach-Object { [char]$_ })
  & (Join-Path $javaHome "bin/keytool.exe") -genkeypair `
    -keystore $keystore -alias upload -keyalg RSA -keysize 2048 -validity 10000 `
    -dname "CN=Bluewhale Upload, OU=Android, O=Bluewhale, C=CN" `
    -storepass $password -keypass $password 2>&1
  if ($LASTEXITCODE -ne 0) { throw "keytool failed to create the upload key." }
  @(
    "# Upload key for local internal releases. Never commit this file."
    # A java.util.Properties value reads a backslash as an escape, so a Windows
    # path written verbatim fails to load; forward slashes work everywhere.
    "storeFile=$((Resolve-Path $keystore).Path.Replace('\', '/'))"
    "storePassword=$password"
    "keyAlias=upload"
    "keyPassword=$password"
  ) | Set-Content $propertiesPath -Encoding utf8
  Write-Host "Created $keystore"
  Write-Host "Created $propertiesPath"
  Write-Host "Back the key up: an update signed with another key cannot replace this one."
}

if (-not (Test-Path $propertiesPath)) {
  throw "No upload key at $propertiesPath; run 'pwsh -File android/build-release.ps1 -InitializeKey' first."
}
$env:BLUEWHALE_UPLOAD_PROPERTIES = (Resolve-Path $propertiesPath).Path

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

$targets = @(
  @{ Rust = "aarch64-linux-android"; Clang = "aarch64-linux-android24-clang"; JniLibs = "arm64-v8a"; EnvName = "AARCH64_LINUX_ANDROID"; Gradle = "Arm64" }
  @{ Rust = "x86_64-linux-android"; Clang = "x86_64-linux-android24-clang"; JniLibs = "x86_64"; EnvName = "X86_64_LINUX_ANDROID"; Gradle = "X86_64" }
)
foreach ($target in $targets) {
  $linker = Join-Path $ndkBin "$($target.Clang).cmd"
  if (-not (Test-Path $linker)) {
    throw "The NDK linker $linker does not exist."
  }
  Set-Item -Path "Env:CARGO_TARGET_$($target.EnvName)_LINKER" -Value $linker
}

# The vendored OpenSSL is configured by a Perl script that must emit Unix paths
# for an Android target. The Windows Perl used for host build scripts rejects
# that, so the cross-compiled library uses the MSYS2 Perl instead.
$env:OPENSSL_SRC_PERL = Join-Path $msysBin "perl.exe"

$started = Get-Date

if (-not $SkipFrontend) {
  Write-Host "Building the shared interface..."
  Push-Location $root
  try {
    # The release bundle must not read the development server address.
    $env:TAURI_ENV_DEBUG = "false"
    & pnpm --filter @bluewhale/ui build
    if ($LASTEXITCODE -ne 0) { throw "The interface build failed." }
  } finally {
    Pop-Location
  }
}

foreach ($target in $targets) {
  Write-Host "Building the release library for $($target.Rust)..."
  Push-Location $root
  try {
    & cargo build -p bluewhale-desktop --target $target.Rust --release --lib --features tauri/custom-protocol
    if ($LASTEXITCODE -ne 0) { throw "The Rust release build for $($target.Rust) failed." }
  } finally {
    Pop-Location
  }
  $library = Join-Path $root "target/$($target.Rust)/release/libbluewhale_desktop_lib.so"
  if (-not (Test-Path $library)) {
    throw "The release library was not produced at $library."
  }
  $jniLibs = Join-Path $gradleProject "app/src/main/jniLibs/$($target.JniLibs)"
  New-Item -ItemType Directory -Force -Path $jniLibs | Out-Null
  Copy-Item $library (Join-Path $jniLibs "libbluewhale_desktop_lib.so") -Force
}

# The Tauri CLI generates these support files before Gradle runs. They are
# gitignored, so the build regenerates them.
$tauriManifest = (& cargo metadata --format-version 1 | ConvertFrom-Json).packages |
  Where-Object { $_.name -eq "tauri" } |
  Select-Object -First 1
if (-not $tauriManifest) {
  throw "Cargo metadata did not list the tauri package."
}
$tauriAndroid = Join-Path (Split-Path -Parent $tauriManifest.manifest_path) "mobile/android"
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

# Keep rules for R8: native code reaches these classes by name (the Tauri
# activity, plugins loaded by the Rust plugin host, the WorkManager worker),
# and JavaScript bridges are reached through reflection.
@'
# THIS IS AN AUTOGENERATED FILE. DO NOT EDIT THIS FILE DIRECTLY.
# Classes the native side reaches by name; removing or renaming them breaks
# startup, plugins, background sync, and the app lock.
-keep class com.berryui.bluewhale.MainActivity { *; }
-keep class com.berryui.bluewhale.PlatformPlugin { *; }
-keep class com.berryui.bluewhale.LockBridge { *; }
-keep class com.berryui.bluewhale.Notifications { *; }
-keep class com.berryui.bluewhale.BackgroundSync { *; }
-keep class com.berryui.bluewhale.SyncWorker { *; }
-keep class app.tauri.** { *; }
# Room and WorkManager look their generated database and worker classes up by
# name, so R8 must keep both the class and the constructor it reflects on.
-keep class * extends androidx.room.RoomDatabase { <init>(); }
-keep class androidx.work.impl.WorkDatabase_Impl { <init>(); }
-keep class * extends androidx.work.ListenableWorker {
  <init>(android.content.Context, androidx.work.WorkerParameters);
}
-keepclassmembers class * {
  @android.webkit.JavascriptInterface <methods>;
}
-keepattributes *Annotation*
'@ | Set-Content (Join-Path $gradleProject "app/proguard-tauri.pro") -Encoding utf8

$assets = Join-Path $gradleProject "app/src/main/assets"
New-Item -ItemType Directory -Force -Path $assets | Out-Null
Copy-Item (Join-Path $root "desktop/src-tauri/tauri.conf.json") (Join-Path $assets "tauri.conf.json") -Force

$bundleOutput = Join-Path $gradleProject "app/build/outputs/bundle/universalRelease"
if (Test-Path $bundleOutput) {
  Remove-Item $bundleOutput -Recurse -Force
}

$skip = @("rustBuildArm64Release", "rustBuildX86_64Release", "rustBuildUniversalRelease") |
  ForEach-Object { @("-x", $_) }
Write-Host "Bundling the universal release AAB..."
Push-Location $gradleProject
try {
  & (Join-Path $gradleProject "gradlew.bat") "bundleUniversalRelease" @skip "--console=plain"
  if ($LASTEXITCODE -ne 0) { throw "The Gradle bundle failed." }
} finally {
  Pop-Location
}

$aab = Get-ChildItem $bundleOutput -Filter "*.aab" -Recurse | Select-Object -First 1
if (-not $aab) {
  throw "Gradle did not produce an AAB under $bundleOutput."
}

$signature = & (Join-Path $javaHome "bin/jarsigner.exe") -verify $aab.FullName 2>&1
if ($LASTEXITCODE -ne 0 -or ($signature -join "`n") -match "jar is unsigned") {
  throw "The AAB is not signed: $($signature -join ' ')"
}

$hash = (Get-FileHash $aab.FullName -Algorithm SHA256).Hash.ToLower()
$elapsed = (Get-Date) - $started
Write-Host ""
Write-Host "AAB:   $($aab.FullName)"
Write-Host "Size:  $('{0:N0}' -f $aab.Length) bytes"
Write-Host "SHA256: $hash"
Write-Host "Built: $('{0:hh\:mm\:ss}' -f $elapsed)"
