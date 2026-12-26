# 本地出 Android APK 的入口脚本（开发辅助；CI 不走此脚本，走 workflow 内步骤）。
# 用法：powershell -File scripts/android/build-apk.ps1 -Flavor Emulator|Arm64
#
# 环境（均可被同名环境变量覆盖，缺省按 Windows 标准位置探测）：
#   JAVA_HOME / ANDROID_HOME / ANDROID_NDK_HOME / LIBCLANG_PATH
# NDK 未显式指定时取 $ANDROID_HOME/ndk 下最高版本——须与 V8 静态库的编译
# NDK（android_ndk_version=30，见 .github/workflows/build-v8-android.yml）一致，
# 否则运行时缺 libc++ 符号（详见 apps/android-browser/app/build.gradle.kts 注释）。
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
    $ndk = Get-ChildItem "$($env:ANDROID_HOME)\ndk" -Directory -ErrorAction SilentlyContinue |
        Sort-Object { ($_.Name -split "\." | ForEach-Object { [int]$_ }) -join "," } -ErrorAction SilentlyContinue |
        Select-Object -Last 1
    if ($ndk) { $env:ANDROID_NDK_HOME = $ndk.FullName }
}
if (-not $env:ANDROID_NDK_HOME) { throw "ANDROID_NDK_HOME not set and no NDK found under $($env:ANDROID_HOME)\ndk" }

# 本地 cargo 出包入口：rustup 默认工具链由仓库 rust-toolchain.toml 管理，
# android 出包需 nightly（build-std，native ELF TLS），见 app/build.gradle.kts。
$nightly = "nightly-2026-11-09"
$hasNightlyRustSrc = & rustup component list --toolchain $nightly 2>$null |
    Select-String "^rust-src \(installed\)"
if (-not $hasNightlyRustSrc) { & rustup component add rust-src --toolchain $nightly }

$target = if ($Flavor -eq "Arm64") { "aarch64-linux-android" } else { "x86_64-linux-android" }
$v8base = "https://github.com/leizongmin/ZeroWeb/releases/download/v8-android-150.2.0"
# RUSTY_V8_ARCHIVE 指本地文件：rusty_v8 build.rs 自带的 python/curl 下载在
# gradle 派生进程环境里不可靠。归档缓存用固定目录（TEMP 会被系统清理，
# 用户要求长期保留供本地开发复用）；缺档时从 Release 补下。
$v8Cache = Join-Path $env:LOCALAPPDATA "zeroweb\v8-android-150.2.0"
New-Item -ItemType Directory -Force -Path $v8Cache | Out-Null
$arch = Join-Path $v8Cache "librusty_v8_release_$target.a.gz"
if (-not (Test-Path $arch)) { & curl.exe -sSL --retry 3 -o $arch "$v8base/librusty_v8_release_$target.a.gz" }
$env:RUSTY_V8_ARCHIVE = $arch
$bind = Join-Path $v8Cache "src_binding_release_$target.rs"
if (-not (Test-Path $bind)) { & curl.exe -sSL --retry 3 -o $bind "$v8base/src_binding_release_$target.rs" }
$env:RUSTY_V8_SRC_BINDING_PATH = $bind

$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
$androidDir = Join-Path $repoRoot "apps\android-browser"
Set-Location $androidDir

$out = & .\gradlew.bat ":app:assemble$($Flavor)Debug" --console=plain 2>&1 | Out-String
$log = Join-Path $env:TEMP "build-$Flavor-r30.log"
$out | Set-Content $log
Write-Output "$Flavor build exit: $LASTEXITCODE"
if ($LASTEXITCODE -ne 0) {
    Write-Output "=== last 40 lines of $log ==="
    ($out -split "`n" | Select-Object -Last 40) -join "`n"
    exit 1
}

# 产物校验：必须含 libc++_shared.so（V8 静态链接的 C++ 运行时）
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
Write-Output "APK: $apkPath"
Write-Output "OK"
