#!/usr/bin/env bash
# Fetch pinned upstream W3C Scroll-driven Animations WPT corpus (`scroll-animations/`)
# plus its helper/IDL assets used by the imported testharness channel.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
WPT_DATA="${REPO_ROOT}/tests/wpt-runner/wpt-data"
WPT_REV="378208ebc46feee452369329e2c06599f1d27ac8"

SENTINEL="${WPT_DATA}/scroll-animations/.full-fetched-scroll-animations-v1-${WPT_REV}"
if [[ -f "${SENTINEL}" && -s "${WPT_DATA}/interfaces/scroll-animations.idl" && "${FORCE:-0}" != "1" ]]; then
  echo "Scroll Animations corpus already present (WPT ${WPT_REV}); FORCE=1 to refetch"
  exit 0
fi

DIRS=(
  "scroll-animations"
)

SUPPORT_FILES=(
  "resources/testharness.js"
  "resources/testharnessreport.js"
  "resources/idlharness.js"
  "resources/WebIDLParser.js"
  "resources/webidl2/lib/webidl2.js"
  "resources/testdriver.js"
  "resources/testdriver-vendor.js"
  "resources/testdriver-actions.js"
  "common/reftest-wait.js"
  "web-animations/testcommon.js"
  "web-animations/resources/easing-tests.js"
  "web-animations/resources/keyframe-utils.js"
  "web-animations/resources/timing-tests.js"
  "css/support/computed-testcommon.js"
  "css/support/parsing-testcommon.js"
  "css/support/shorthand-testcommon.js"
  "css/css-animations/support/testcommon.js"
  "css/css-scroll-snap/support/common.js"
  "css/css-typed-om/resources/testhelper.js"
  "dom/events/scrolling/scroll_support.js"
  "interfaces/scroll-animations.idl"
  "interfaces/css-pseudo.idl"
  "interfaces/css-typed-om.idl"
  "interfaces/web-animations.idl"
  "interfaces/cssom.idl"
  "interfaces/cssom-view.idl"
  "interfaces/dom.idl"
  "interfaces/html.idl"
  "interfaces/webidl.idl"
  "interfaces/hr-time.idl"
  "interfaces/geometry.idl"
  "interfaces/uievents.idl"
)

copy_support_files() {
  local src_root="$1"
  for rel in "${SUPPORT_FILES[@]}"; do
    if [[ -s "${src_root}/${rel}" && ! -s "${WPT_DATA}/${rel}" ]]; then
      mkdir -p "$(dirname "${WPT_DATA}/${rel}")"
      cp "${src_root}/${rel}" "${WPT_DATA}/${rel}"
    fi
  done
  if [[ ! -s "${WPT_DATA}/resources/WebIDLParser.js" && -s "${WPT_DATA}/resources/webidl2/lib/webidl2.js" ]]; then
    cp "${WPT_DATA}/resources/webidl2/lib/webidl2.js" "${WPT_DATA}/resources/WebIDLParser.js"
  fi
}

copy_dirs() {
  local src_root="$1"
  mkdir -p "${WPT_DATA}"
  for d in "${DIRS[@]}"; do
    if [[ -d "${src_root}/${d}" ]]; then
      rm -rf "${WPT_DATA:?}/${d}"
      cp -R "${src_root}/${d}" "${WPT_DATA}/${d}"
    fi
  done
}

if [[ -n "${WPT_SOURCE:-}" ]]; then
  copy_dirs "${WPT_SOURCE}"
  copy_support_files "${WPT_SOURCE}"
  touch "${SENTINEL}"
  echo "Scroll Animations corpus ready from WPT_SOURCE"
  exit 0
fi

TMP="$(mktemp -d)"
trap 'rm -rf "${TMP}"' EXIT

SPARSE_ARGS=("scroll-animations/**")
for rel in "${SUPPORT_FILES[@]}"; do SPARSE_ARGS+=("${rel}"); done

git init -q "${TMP}/wpt"
git -C "${TMP}/wpt" remote add origin https://github.com/web-platform-tests/wpt.git
git -C "${TMP}/wpt" sparse-checkout set --no-cone "${SPARSE_ARGS[@]}"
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
echo "Scroll Animations corpus ready (WPT ${WPT_REV})"
