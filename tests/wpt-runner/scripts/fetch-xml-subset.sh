#!/usr/bin/env bash
# Fetch the pinned upstream corpus subset for the wptfyi-dom goal xml 面
# （docs/goal/wptfyi-dom/master.md DC-2「xml 顶层 suite 注册」簇）.
#
# 与 fetch-webidl-subset.sh 同一 WPT_REV pin + sparse blob:none 浅克隆先例。
# wpt-data 整体 gitignored，用例按需 fetch、不入库。
#
# 覆盖：xml/ 顶层 11 文件（`.html` 10 + `.xhtml` 1）——XML 解析 BOM/prolog
# 版本/EOL 规范化/xmlns 保留/DOMParser crash 回归面。`xslt/` 子树需
# XSLTProcessor 引擎特性（缺位，语料边界单列），本脚本不取、suite 不扫。
#
# FORCE=1 重拉。

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
WPT_DATA="${REPO_ROOT}/tests/wpt-runner/wpt-data"
WPT_REV="92cf24df3e2ae47139c3c9b94fc05fb6ba369225"

# 幂等：xml 顶层语料与独立运行所需的 testharness.js 均就位即跳过。
W_SENTINEL="${WPT_DATA}/xml/xml-bom.html"
if [[ -f "${W_SENTINEL}" && -s "${WPT_DATA}/resources/testharness.js" && "${FORCE:-0}" != "1" ]]; then
  echo "xml corpus subset already present (WPT ${WPT_REV}); FORCE=1 to refetch"
  exit 0
fi

TMP="$(mktemp -d)"
trap 'rm -rf "${TMP}"' EXIT

# sparse blob:none 浅克隆：非 cone 模式 `xml/*` 只匹配顶层文件（`*` 不跨
# `/`），xslt/ 子树天然排除。
git init -q "${TMP}/wpt"
git -C "${TMP}/wpt" remote add origin https://github.com/web-platform-tests/wpt.git
git -C "${TMP}/wpt" sparse-checkout set --no-cone \
  "xml/*" \
  "resources/testharness.js" \
  "resources/testharnessreport.js"
git -C "${TMP}/wpt" fetch --filter=blob:none --depth 1 --no-tags origin "${WPT_REV}" 2>&1 | tail -1
checkout_ok=0
for attempt in 1 2 3 4 5; do
  if git -C "${TMP}/wpt" checkout --detach FETCH_HEAD 2>&1 | tail -1; then
    checkout_ok=1
    break
  fi
  echo "checkout attempt ${attempt} failed; retrying" >&2
  sleep 5
done
if [[ "${checkout_ok}" != "1" ]]; then
  echo "checkout failed after retries" >&2
  exit 1
fi

rm -rf "${WPT_DATA:?}/xml"
mkdir -p "${WPT_DATA}/resources"
cp -R "${TMP}/wpt/xml" "${WPT_DATA}/xml"
for rel in resources/testharness.js resources/testharnessreport.js; do
  if [[ ! -s "${WPT_DATA}/${rel}" && -s "${TMP}/wpt/${rel}" ]]; then
    cp "${TMP}/wpt/${rel}" "${WPT_DATA}/${rel}"
  fi
done
echo "copied xml (top-level $(find "${WPT_DATA}/xml" -maxdepth 1 -type f | wc -l) files)"
echo "xml corpus subset fetched (WPT ${WPT_REV})"
