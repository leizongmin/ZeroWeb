#!/usr/bin/env bash
# 下载指定 Android 目标的预编译 V8（静态库 + bindgen 绑定 + 校验和），
# 校验 SHA256 并输出 RUSTY_V8_ARCHIVE / RUSTY_V8_SRC_BINDING_PATH
# （GitHub Actions 下写入 $GITHUB_ENV；本地使用时打印 export 行）。
#
# 资产由 .github/workflows/build-v8-android.yml 发布到 GitHub Release
# tag v8-android-<v8 crate version>。用法：
#   scripts/android/prepare-prebuilt-v8.sh aarch64-linux-android
#   scripts/android/prepare-prebuilt-v8.sh x86_64-linux-android
set -euo pipefail

target="${1:?usage: prepare-prebuilt-v8.sh <aarch64-linux-android|x86_64-linux-android>}"
repo_root="${REPO_ROOT:-$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)}"
version="$(sed -n '/name = "v8"/{n;s/^version = "//;s/"$//;p;q;}' "$repo_root/Cargo.lock")"
[ -n "$version" ] || { echo "prepare-prebuilt-v8: cannot resolve v8 version from Cargo.lock" >&2; exit 1; }
base="${V8_RELEASE_BASE:-https://github.com/leizongmin/ZeroWeb/releases/download/v8-android-${version}}"
out="${V8_PREBUILT_DIR:-${RUNNER_TEMP:-/tmp}/v8-prebuilt}"
mkdir -p "$out"

archive_name="librusty_v8_release_${target}.a.gz"
binding_name="src_binding_release_${target}.rs"
sums_name="SHA256SUMS_${target}"
for name in "$archive_name" "$binding_name" "$sums_name"; do
  if ! curl -fsSL "$base/$name" -o "$out/$name"; then
    echo "prepare-prebuilt-v8: failed to download $base/$name" >&2
    echo "  (需要先运行 .github/workflows/build-v8-android.yml 发布 v8-android-${version})" >&2
    exit 1
  fi
done

(cd "$out" && grep -F -e "$archive_name" -e "$binding_name" "$sums_name" | sha256sum -c -)
archive="$out/$archive_name"
binding="$out/$binding_name"
if [ -n "${GITHUB_ENV:-}" ]; then
  {
    echo "RUSTY_V8_ARCHIVE=$archive"
    echo "RUSTY_V8_SRC_BINDING_PATH=$binding"
  } >> "$GITHUB_ENV"
else
  echo "export RUSTY_V8_ARCHIVE=$archive"
  echo "export RUSTY_V8_SRC_BINDING_PATH=$binding"
fi
