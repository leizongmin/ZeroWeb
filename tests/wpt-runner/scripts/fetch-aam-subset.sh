#!/usr/bin/env bash
# Fetch pinned upstream HTML-AAM, DPUB-AAM, and SVG-AAM WPT corpora via sparse blob:none shallow clone.
# 覆盖 html-aam/**、dpub-aam/**、svg-aam/**，附带 wai-aria/scripts/aria-utils.js 等支撑资产。FORCE=1 重拉。

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
WPT_DATA="${REPO_ROOT}/tests/wpt-runner/wpt-data"
WPT_REV="c154e12b61df783fb65da501f1b414c4a35db3bb"

SENTINEL="${WPT_DATA}/html-aam/.full-fetched-v1-${WPT_REV}"
if [[ -f "${SENTINEL}" && -d "${WPT_DATA}/dpub-aam/role" && -d "${WPT_DATA}/svg-aam/name" && -s "${WPT_DATA}/wai-aria/scripts/aria-utils.js" && "${FORCE:-0}" != "1" ]]; then
  echo "AAM corpora already present (WPT ${WPT_REV}); FORCE=1 to refetch"
  exit 0
fi

SUPPORT_FILES=(
  "resources/testharness.js"
  "resources/testharnessreport.js"
  "resources/testdriver.js"
  "resources/testdriver-vendor.js"
  "resources/testdriver-actions.js"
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

copy_dirs() {
  local src_root="$1"
  for d in html-aam dpub-aam svg-aam; do
    rm -rf "${WPT_DATA:?}/${d}"
    mkdir -p "${WPT_DATA}"
    cp -R "${src_root}/${d}" "${WPT_DATA}/${d}"
  done
}

if [[ -n "${WPT_SOURCE:-}" ]]; then
  copy_dirs "${WPT_SOURCE}"
  copy_support_files "${WPT_SOURCE}"
  touch "${SENTINEL}"
  echo "AAM corpora ready from WPT_SOURCE"
  exit 0
fi

TMP="$(mktemp -d)"
trap 'rm -rf "${TMP}"' EXIT

git init -q "${TMP}/wpt"
git -C "${TMP}/wpt" remote add origin https://github.com/web-platform-tests/wpt.git
git -C "${TMP}/wpt" sparse-checkout set --no-cone \
  "html-aam/**" \
  "dpub-aam/**" \
  "svg-aam/**" \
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

copy_dirs "${TMP}/wpt"
copy_support_files "${TMP}/wpt"
touch "${SENTINEL}"
echo "AAM corpora ready (WPT ${WPT_REV})"
