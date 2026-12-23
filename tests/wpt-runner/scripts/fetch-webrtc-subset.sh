#!/usr/bin/env bash
# Fetch pinned upstream W3C WebRTC & MediaCapture Streams WPT corpora + WebIDL files
# via sparse blob:none shallow clone.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
WPT_DATA="${REPO_ROOT}/tests/wpt-runner/wpt-data"
WPT_REV="378208ebc46feee452369329e2c06599f1d27ac8"

SENTINEL="${WPT_DATA}/webrtc/.full-fetched-webrtc-v1-${WPT_REV}"
if [[ -f "${SENTINEL}" && -s "${WPT_DATA}/interfaces/webrtc.idl" && "${FORCE:-0}" != "1" ]]; then
  echo "WebRTC corpus already present (WPT ${WPT_REV}); FORCE=1 to refetch"
  exit 0
fi

DIRS=(
  "webrtc"
  "webrtc-stats"
  "webrtc-encoded-transform"
  "webrtc-extensions"
  "webrtc-svc"
  "webrtc-ice"
  "webrtc-identity"
  "mediacapture-streams"
)

SUPPORT_FILES=(
  "resources/testharness.js"
  "resources/testharnessreport.js"
  "resources/idlharness.js"
  "resources/webidl2/lib/webidl2.js"
  "common/utils.js"
  "interfaces/webrtc.idl"
  "interfaces/webrtc-stats.idl"
  "interfaces/webrtc-encoded-transform.idl"
  "interfaces/webrtc-identity.idl"
  "interfaces/webrtc-ice.idl"
  "interfaces/webrtc-priority.idl"
  "interfaces/webrtc-svc.idl"
  "interfaces/mst-content-hint.idl"
  "interfaces/mediacapture-streams.idl"
  "interfaces/html.idl"
  "interfaces/dom.idl"
  "interfaces/webidl.idl"
  "interfaces/streams.idl"
  "interfaces/hr-time.idl"
  "interfaces/permissions.idl"
  "interfaces/uievents.idl"
  "interfaces/cssom.idl"
)

copy_support_files() {
  local src_root="$1"
  for rel in "${SUPPORT_FILES[@]}"; do
    if [[ -s "${src_root}/${rel}" ]]; then
      if [[ "${rel}" == interfaces/webrtc* || "${rel}" == interfaces/mediacapture* || ! -s "${WPT_DATA}/${rel}" ]]; then
        mkdir -p "$(dirname "${WPT_DATA}/${rel}")"
        cp "${src_root}/${rel}" "${WPT_DATA}/${rel}"
      fi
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
  echo "WebRTC corpus ready from WPT_SOURCE"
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
echo "WebRTC corpus ready (WPT ${WPT_REV})"
