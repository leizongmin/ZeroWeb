#!/usr/bin/env bash
# Fetch the pinned full File System (OPFS) WPT corpus via sparse blob:none shallow clone.
# 2026-12-20：从 13 文件白名单升级为 fs/** 全目录拉取（weekly aligned rev c154e12b61），
# 附带 idlharness / streams / gc 支撑资产，与 run_fs_cases 全目录扫描 + DedicatedWorker 配套。

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
WPT_DATA="${REPO_ROOT}/tests/wpt-runner/wpt-data"
WPT_REV="c154e12b61df783fb65da501f1b414c4a35db3bb"

SENTINEL="${WPT_DATA}/fs/.full-fetched-v2-${WPT_REV}"
if [[ -f "${SENTINEL}" && -s "${WPT_DATA}/resources/testharness.js" && -s "${WPT_DATA}/interfaces/fs.idl" && "${FORCE:-0}" != "1" ]]; then
  echo "File System (OPFS) full corpus already present (WPT ${WPT_REV}); FORCE=1 to refetch"
  exit 0
fi

SUPPORT_FILES=(
  "resources/testharness.js"
  "resources/testharnessreport.js"
  "resources/idlharness.js"
  "resources/webidl2/lib/webidl2.js"
  "common/gc.js"
  "common/utils.js"
  "streams/resources/recording-streams.js"
  "interfaces/fs.idl"
  "interfaces/storage.idl"
  "interfaces/streams.idl"
  "interfaces/FileAPI.idl"
  "interfaces/html.idl"
  "interfaces/dom.idl"
  "interfaces/webidl.idl"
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
  rm -rf "${WPT_DATA:?}/fs"
  cp -R "${checkout}/fs" "${WPT_DATA}/fs"
  copy_support_files "${checkout}"
  touch "${SENTINEL}"
  echo "File System (OPFS) full corpus ready from WPT_SOURCE"
  exit 0
fi

TMP="$(mktemp -d)"
trap 'rm -rf "${TMP}"' EXIT

git init -q "${TMP}/wpt"
git -C "${TMP}/wpt" remote add origin https://github.com/web-platform-tests/wpt.git
git -C "${TMP}/wpt" sparse-checkout set --no-cone \
  "fs/**" \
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

rm -rf "${WPT_DATA:?}/fs"
cp -R "${TMP}/wpt/fs" "${WPT_DATA}/fs"
copy_support_files "${TMP}/wpt"
touch "${SENTINEL}"
echo "File System (OPFS) full corpus ready (WPT ${WPT_REV})"
