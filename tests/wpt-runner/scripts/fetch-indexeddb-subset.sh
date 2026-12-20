#!/usr/bin/env bash
# Fetch the pinned full IndexedDB WPT corpus via sparse blob:none shallow clone.
# 2026-12-19：从 168 文件手工白名单升级为 IndexedDB/** 全目录拉取（weekly aligned
# rev c154e12b61），附带 idlharness/subset-tests 支撑资产，与 run_indexeddb_cases
# 全目录扫描 + worker 变体 + structured-clone 变体枚举配套。

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
WPT_DATA="${REPO_ROOT}/tests/wpt-runner/wpt-data"
WPT_REV="c154e12b61df783fb65da501f1b414c4a35db3bb"

SENTINEL="${WPT_DATA}/IndexedDB/.full-fetched-v2-${WPT_REV}"
if [[ -f "${SENTINEL}" && -s "${WPT_DATA}/resources/testharness.js" && -s "${WPT_DATA}/interfaces/IndexedDB.idl" && "${FORCE:-0}" != "1" ]]; then
  echo "IndexedDB full corpus already present (WPT ${WPT_REV}); FORCE=1 to refetch"
  exit 0
fi

SUPPORT_FILES=(
  "resources/testharness.js"
  "resources/testharnessreport.js"
  "resources/idlharness.js"
  "resources/webidl2/lib/webidl2.js"
  "common/subset-tests.js"
  "common/utils.js"
  "common/get-host-info.sub.js"
  "interfaces/IndexedDB.idl"
  "interfaces/html.idl"
  "interfaces/dom.idl"
)

copy_support_files() {
  local src_root="$1"
  for rel in "${SUPPORT_FILES[@]}"; do
    if [[ ! -s "${WPT_DATA}/${rel}" && -s "${src_root}/${rel}" ]]; then
      mkdir -p "$(dirname "${WPT_DATA}/${rel}")"
      cp "${src_root}/${rel}" "${WPT_DATA}/${rel}"
    fi
  done
  if [[ ! -s "${WPT_DATA}/resources/WebIDLParser.js" && -s "${WPT_DATA}/resources/webidl2/lib/webidl2.js" ]]; then
    cp "${WPT_DATA}/resources/webidl2/lib/webidl2.js" "${WPT_DATA}/resources/WebIDLParser.js"
  fi
}

if [[ -n "${WPT_SOURCE:-}" ]]; then
  checkout="${WPT_SOURCE}"
  rm -rf "${WPT_DATA:?}/IndexedDB"
  cp -R "${checkout}/IndexedDB" "${WPT_DATA}/IndexedDB"
  copy_support_files "${checkout}"
  touch "${SENTINEL}"
  echo "IndexedDB full corpus ready from WPT_SOURCE"
  exit 0
fi

TMP="$(mktemp -d)"
trap 'rm -rf "${TMP}"' EXIT

git init -q "${TMP}/wpt"
git -C "${TMP}/wpt" remote add origin https://github.com/web-platform-tests/wpt.git
git -C "${TMP}/wpt" sparse-checkout set --no-cone \
  "IndexedDB/**" \
  "${SUPPORT_FILES[@]}"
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

rm -rf "${WPT_DATA:?}/IndexedDB"
cp -R "${TMP}/wpt/IndexedDB" "${WPT_DATA}/IndexedDB"
copy_support_files "${TMP}/wpt"
touch "${SENTINEL}"
echo "IndexedDB full corpus ready (WPT ${WPT_REV})"
