#!/usr/bin/env bash
# Fetch pinned upstream W3C WebXR WPT corpus (`webxr/`) + IDL/support files via sparse blob:none clone.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
WPT_DATA="${REPO_ROOT}/tests/wpt-runner/wpt-data"
WPT_REV="378208ebc46feee452369329e2c06599f1d27ac8"

SENTINEL="${WPT_DATA}/webxr/.full-fetched-webxr-v1-${WPT_REV}"
if [[ -f "${SENTINEL}" && -s "${WPT_DATA}/interfaces/webxr.idl" && "${FORCE:-0}" != "1" ]]; then
  echo "WebXR corpus already present (WPT ${WPT_REV}); FORCE=1 to refetch"
  exit 0
fi

DIRS=(
  "webxr"
)

SUPPORT_FILES=(
  "resources/testharness.js"
  "resources/testharnessreport.js"
  "resources/idlharness.js"
  "resources/webidl2/lib/webidl2.js"
  "resources/test-only-api.js"
  "resources/testdriver.js"
  "resources/testdriver-vendor.js"
  "common/gc.js"
  "interfaces/webxr.idl"
  "interfaces/gamepad.idl"
  "interfaces/anchors.idl"
  "interfaces/webxr-hit-test.idl"
  "interfaces/webxr-ar-module.idl"
  "interfaces/webxr-depth-sensing.idl"
  "interfaces/webxr-dom-overlays.idl"
  "interfaces/webxr-gamepads-module.idl"
  "interfaces/webxr-hand-input.idl"
  "interfaces/webxrlayers.idl"
  "interfaces/webxr-lighting-estimation.idl"
  "interfaces/webxr-plane-detection.idl"
  "interfaces/html.idl"
  "interfaces/dom.idl"
  "interfaces/webidl.idl"
  # 2026-12-30：webxr/{,depth-sensing,layers,light-estimation}/idlharness 的依赖 IDL
  # （run 52695979128 产物 6 页 Error fetching /interfaces/*.idl，各只注册 1 子测；
  # 对照 anchors 34/34、hand-input 35/35）。SVG 为 html.idl 的传递依赖。
  "interfaces/webgl1.idl"
  "interfaces/webgl2.idl"
  "interfaces/SVG.idl"
  "interfaces/geometry.idl"
  "interfaces/permissions.idl"
  "page-visibility/resources/window_state_context.js"
)

copy_support_files() {
  local src_root="$1"
  for rel in "${SUPPORT_FILES[@]}"; do
    if [[ -s "${src_root}/${rel}" && ! -s "${WPT_DATA}/${rel}" ]]; then
      mkdir -p "$(dirname "${WPT_DATA}/${rel}")"
      cp "${src_root}/${rel}" "${WPT_DATA}/${rel}"
    fi
  done
  for rel in "interfaces/webxr.idl" "interfaces/gamepad.idl" "interfaces/anchors.idl" "interfaces/webxr-hit-test.idl" "interfaces/webxr-ar-module.idl" "interfaces/webxr-depth-sensing.idl" "interfaces/webxr-dom-overlays.idl" "interfaces/webxr-gamepads-module.idl" "interfaces/webxr-hand-input.idl" "interfaces/webxrlayers.idl" "interfaces/webxr-lighting-estimation.idl" "interfaces/webxr-plane-detection.idl"; do
    if [[ -s "${src_root}/${rel}" ]]; then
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
    rm -rf "${WPT_DATA:?}/${d}"
    cp -R "${src_root}/${d}" "${WPT_DATA}/${d}"
  done
}

if [[ -n "${WPT_SOURCE:-}" ]]; then
  copy_dirs "${WPT_SOURCE}"
  copy_support_files "${WPT_SOURCE}"
  touch "${SENTINEL}"
  echo "WebXR corpus ready from WPT_SOURCE"
  exit 0
fi

TMP="$(mktemp -d)"
trap 'rm -rf "${TMP}"' EXIT

SPARSE_ARGS=()
for d in "${DIRS[@]}"; do
  SPARSE_ARGS+=("${d}/**")
done
SPARSE_ARGS+=("${SUPPORT_FILES[@]}")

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
echo "WebXR corpus ready (WPT ${WPT_REV})"
