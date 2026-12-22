#!/usr/bin/env bash
# Fetch the pinned full AccName WPT corpus via sparse blob:none shallow clone.
# 覆盖 accname/**（含 name/ 全部无障碍命名用例），附带 wai-aria/scripts/aria-utils.js 等支撑资产。FORCE=1 重拉。

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
WPT_DATA="${REPO_ROOT}/tests/wpt-runner/wpt-data"
WPT_REV="c154e12b61df783fb65da501f1b414c4a35db3bb"

SENTINEL="${WPT_DATA}/accname/.full-fetched-v1-${WPT_REV}"
if [[ -f "${SENTINEL}" && -s "${WPT_DATA}/resources/testharness.js" && -s "${WPT_DATA}/wai-aria/scripts/aria-utils.js" && "${FORCE:-0}" != "1" ]]; then
  echo "AccName corpus already present (WPT ${WPT_REV}); FORCE=1 to refetch"
  exit 0
fi

SUPPORT_FILES=(
  "resources/testharness.js"
  "resources/testharnessreport.js"
  "resources/testdriver.js"
  "resources/testdriver-vendor.js"
  "wai-aria/scripts/aria-utils.js"
)

copy_support_files() {
  local src_root="$1"
  for rel in "${SUPPORT_FILES[@]}"; do
    if [[ ! -s "${WPT_DATA}/${rel}" && -s "${src_root}/${rel}" ]]; then
      mkdir -p "$(dirname "${WPT_DATA}/${rel}")"
      cp "${src_root}/${rel}" "${WPT_DATA}/${rel}"
    fi
  done
}

if [[ -n "${WPT_SOURCE:-}" ]]; then
  checkout="${WPT_SOURCE}"
  rm -rf "${WPT_DATA:?}/accname"
  cp -R "${checkout}/accname" "${WPT_DATA}/accname"
  copy_support_files "${checkout}"
  touch "${SENTINEL}"
  echo "AccName corpus ready from WPT_SOURCE"
  exit 0
fi

TMP="$(mktemp -d)"
trap 'rm -rf "${TMP}"' EXIT

git init -q "${TMP}/wpt"
git -C "${TMP}/wpt" remote add origin https://github.com/web-platform-tests/wpt.git
git -C "${TMP}/wpt" sparse-checkout set --no-cone \
  "accname/**" \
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

rm -rf "${WPT_DATA:?}/accname"
mkdir -p "${WPT_DATA}"
cp -R "${TMP}/wpt/accname" "${WPT_DATA}/accname"
copy_support_files "${TMP}/wpt"
touch "${SENTINEL}"
echo "AccName corpus ready (WPT ${WPT_REV})"
