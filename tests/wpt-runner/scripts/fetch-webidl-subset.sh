#!/usr/bin/env bash
# Fetch the pinned upstream corpus subset for the wptfyi-dom goal webidl 面
# （docs/goal/wptfyi-dom/master.md 池地图「webidl 语料导入」簇）.
#
# 与 fetch-sanitizer-tt-subset.sh 同一 WPT_REV pin + sparse blob:none 浅克隆
# 先例。wpt-data 整体 gitignored，用例按需 fetch、不入库。
#
# 覆盖：
# - webidl — 全树（顶层 idlharness.any.js / current-realm.html +
#   ecmascript-binding/ 子树含 support/）。
# - interfaces/webidl.idl — idl_test(['webidl']) 的 IDL 清单（interfaces
#   域已有 dom.idl，本脚本补 webidl.idl）。
#
# resources/WebIDLParser.js、resources/idlharness.js、resources/webidl2/ 由
# dom 子集脚本先批落盘，本脚本幂等哨兵不依赖它们；FORCE=1 重拉。

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
WPT_DATA="${REPO_ROOT}/tests/wpt-runner/wpt-data"
WPT_REV="92cf24df3e2ae47139c3c9b94fc05fb6ba369225"

# 幂等：webidl corpus 与独立运行所需的 resources 支撑资产均就位即跳过。
W_SENTINEL="${WPT_DATA}/webidl/ecmascript-binding/constructors.html"
if [[ -f "${W_SENTINEL}" && -s "${WPT_DATA}/resources/testharness.js" && -s "${WPT_DATA}/resources/idlharness.js" && -s "${WPT_DATA}/resources/WebIDLParser.js" && "${FORCE:-0}" != "1" ]]; then
  echo "webidl corpus subset already present (WPT ${WPT_REV}); FORCE=1 to refetch"
  exit 0
fi

TMP="$(mktemp -d)"
trap 'rm -rf "${TMP}"' EXIT

# sparse blob:none 浅克隆：单网络往返取 corpus + IDL 清单。
git init -q "${TMP}/wpt"
git -C "${TMP}/wpt" remote add origin https://github.com/web-platform-tests/wpt.git
git -C "${TMP}/wpt" sparse-checkout set --no-cone \
  "webidl/**" \
  "interfaces/webidl.idl" \
  "resources/testharness.js" \
  "resources/testharnessreport.js" \
  "resources/idlharness.js" \
  "resources/webidl2/lib/webidl2.js"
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

mkdir -p "${WPT_DATA}/interfaces" "${WPT_DATA}/resources/webidl2/lib"
for path in webidl interfaces/webidl.idl; do
  if [[ -e "${TMP}/wpt/${path}" ]]; then
    rm -rf "${WPT_DATA:?}/${path}"
    cp -R "${TMP}/wpt/${path}" "${WPT_DATA}/${path}"
    echo "copied ${path}"
  else
    echo "MISSING corpus ${path} at ${WPT_REV}" >&2
    exit 1
  fi
done
for rel in resources/testharness.js resources/testharnessreport.js resources/idlharness.js resources/webidl2/lib/webidl2.js; do
  if [[ ! -s "${WPT_DATA}/${rel}" && -s "${TMP}/wpt/${rel}" ]]; then
    mkdir -p "$(dirname "${WPT_DATA}/${rel}")"
    cp "${TMP}/wpt/${rel}" "${WPT_DATA}/${rel}"
  fi
done
if [[ ! -s "${WPT_DATA}/resources/WebIDLParser.js" && -s "${WPT_DATA}/resources/webidl2/lib/webidl2.js" ]]; then
  cp "${WPT_DATA}/resources/webidl2/lib/webidl2.js" "${WPT_DATA}/resources/WebIDLParser.js"
fi

echo "webidl corpus subset fetched (WPT ${WPT_REV})"
