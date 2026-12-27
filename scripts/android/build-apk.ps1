# Local Android APK build entry (dev helper; CI uses workflow steps instead).
# Usage: powershell -File scripts/android/build-apk.ps1 -Flavor Emulator|Arm64
#
# Environment (all overridable via same-name env vars, Windows defaults probed):
#   JAVA_HOME / ANDROID_HOME / ANDROID_NDK_HOME / LIBCLANG_PATH
# When ANDROID_NDK_HOME is unset, the highest version under $ANDROID_HOME/ndk
# is picked. It MUST match the NDK that built the V8 static library
# (android_ndk_version=30, see .github/workflows/build-v8-android.yml),
# otherwise the runtime lacks libc++ symbols (see app/build.gradle.kts).
param(
    [Parameter(Mandatory = $true)]
    [ValidateSet("Emulator", "Arm64")]
    [string]$Flavor
)
$ErrorActionPreference = 'Continue'

$env:JAVA_HOME = if ($env:JAVA_HOME) { $env:JAVA_HOME }
    elseif (Test-Path "$env:USERPROFILE\AppData\Local\Programs\Java\jdk-21") { "$env:USERPROFILE\AppData\Local\Programs\Java\jdk-21" }
    else { throw "JAVA_HOME not set and jdk-21 not found under $env:USERPROFILE\AppData\Local\Programs\Java" }
$env:Path = "$env:JAVA_HOME\bin;$env:USERPROFILE\.cargo\bin;" + $env:Path

$env:ANDROID_HOME = if ($env:ANDROID_HOME) { $env:ANDROID_HOME }
    elseif (Test-Path "$env:LOCALAPPDATA\Android\Sdk") { "$env:LOCALAPPDATA\Android\Sdk" }
    else { throw "ANDROID_HOME not set and Sdk not found under $env:LOCALAPPDATA" }

$env:LIBCLANG_PATH = if ($env:LIBCLANG_PATH) { $env:LIBCLANG_PATH } else { "C:\Program Files\LLVM\bin" }

if (-not $env:ANDROID_NDK_HOME) {
    # Version-key sort: sdkmanager names ("27.0.12077973") and extracted zips
    # ("android-ndk-r30") must both parse; a naive [int] split silently fails
    # on the latter and picks the wrong NDK (r27 libc++ breaks dlopen).
    # Explicit foreach: Sort-Object scriptblock param() does not bind ($_ does),
    # which silently degraded every key to 0.0 and picked by enumeration order.
    $best = $null
    $bestV = [version]"0.0"
    foreach ($dir in (Get-ChildItem "$($env:ANDROID_HOME)\ndk" -Directory -ErrorAction SilentlyContinue)) {
        $name = $dir.Name
        $v = if ($name -match 'r(\d+)$') { [version]"$($matches[1]).0" }
            elseif ($name -as [version]) { $name -as [version] }
            else { [version]"0.0" }
        if ($v -gt $bestV) { $bestV = $v; $best = $dir }
    }
    if ($best) { $env:ANDROID_NDK_HOME = $best.FullName }
}
Write-Output "ANDROID_NDK_HOME = $env:ANDROID_NDK_HOME"
if (-not $env:ANDROID_NDK_HOME) { throw "ANDROID_NDK_HOME not set and no NDK found under $($env:ANDROID_HOME)\ndk" }

# android package builds need nightly (build-std, native ELF TLS) - see
# app/build.gradle.kts. Ensure rust-src is present on the pinned nightly.
$nightly = "nightly-2026-11-09"
$hasNightlyRustSrc = & rustup component list --toolchain $nightly 2>$null |
    Select-String "^rust-src \(installed\)"
if (-not $hasNightlyRustSrc) { & rustup component add rust-src --toolchain $nightly }

$target = if ($Flavor -eq "Arm64") { "aarch64-linux-android" } else { "x86_64-linux-android" }
$v8base = "https://github.com/leizongmin/ZeroWeb/releases/download/v8-android-150.2.0"
# RUSTY_V8_ARCHIVE points to a local file: rusty_v8 build.rs downloads via
# python/curl which are not reliably available in the gradle-spawned env.
# Cache lives in a stable dir (TEMP gets wiped by OS cleanup); prefers an
# unpacked .a (copied from a previous target/ build) over the .a.gz download
# (GitHub may be unreachable without proxy). Downloads only when both absent.
$v8Cache = Join-Path $env:LOCALAPPDATA "zeroweb\v8-android-150.2.0"
New-Item -ItemType Directory -Force -Path $v8Cache | Out-Null
$arch = Join-Path $v8Cache "librusty_v8_release_$target.a"
if (-not (Test-Path $arch)) { $arch = Join-Path $v8Cache "librusty_v8_release_$target.a.gz" }
if (-not (Test-Path $arch)) { & curl.exe -sSL --retry 3 -o $arch "$v8base/librusty_v8_release_$target.a.gz" }
$env:RUSTY_V8_ARCHIVE = $arch
$bind = Join-Path $v8Cache "src_binding_release_$target.rs"
if (-not (Test-Path $bind)) { & curl.exe -sSL --retry 3 -o $bind "$v8base/src_binding_release_$target.rs" }
$env:RUSTY_V8_SRC_BINDING_PATH = $bind

$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
$androidDir = Join-Path $repoRoot "apps\android-browser"
Set-Location $androidDir

$buildStart = Get-Date
$out = & .\gradlew.bat "-PbuildCommit=$(& git -C $repoRoot rev-parse --short HEAD)" "-PbuildTime=$(Get-Date -Format 'yyyy-MM-dd HH:mm')" ":app:assemble$($Flavor)Debug" --console=plain 2>&1 | Out-String
$log = Join-Path $env:TEMP "build-$Flavor-r30.log"
$out | Set-Content $log
Write-Output "$Flavor build exit: $LASTEXITCODE"
if ($LASTEXITCODE -ne 0) {
    Write-Output "=== last 40 lines of $log ==="
    ($out -split "`n" | Select-Object -Last 40) -join "`n"
    exit 1
}

# Verify APK native libs (must include libc++_shared.so: C++ runtime required
# by the statically linked V8).
$apkDir = if ($Flavor -eq "Arm64") { "arm64" } else { "emulator" }
$apkPath = Join-Path $androidDir "app\build\outputs\apk\$apkDir\debug\app-$apkDir-debug.apk"
if (-not (Test-Path $apkPath)) { Write-Output "APK missing: $apkPath"; exit 1 }
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [System.IO.Compression.ZipFile]::OpenRead($apkPath)
try {
    $libs = $zip.Entries | Where-Object { $_.FullName -like "lib/*" } | ForEach-Object { $_.FullName }
} finally { $zip.Dispose() }
Write-Output "APK native libs:"
$libs | ForEach-Object { Write-Output "  $_" }
$abi = if ($Flavor -eq "Arm64") { "arm64-v8a" } else { "x86_64" }
if ($libs -notcontains "lib/$abi/libc++_shared.so") { Write-Output "MISSING libc++_shared.so"; exit 1 }
# 刀㊼：产物新鲜度断言——gradle 会把旧输入原样重新打包成「成功」（stale APK
# 假验证事故：编译失败后旧包被反复安装验证）。mtime 未过构建起点 = 旧包，FAIL。
$apkTime = (Get-Item $apkPath).LastWriteTime
if ($apkTime -lt $buildStart) {
    Write-Output "APK STALE: mtime $apkTime 早于构建起点 $buildStart（内容未重新打包）"
    exit 1
}
Write-Output "APK: $apkPath"
Write-Output "OK"
