#!/usr/bin/env bash
# Fetch pinned upstream identity credentials WPT corpus + interfaces + helpers.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
WPT_DATA="${REPO_ROOT}/tests/wpt-runner/wpt-data"
WPT_REV="378208ebc46feee452369329e2c06599f1d27ac8"

SENTINEL="${WPT_DATA}/credential-management/.full-fetched-credentials-v1-${WPT_REV}"
if [[ -f "${SENTINEL}" && -s "${WPT_DATA}/interfaces/webauthn.idl" && "${FORCE:-0}" != "1" ]]; then
  echo "Credentials corpus already present (WPT ${WPT_REV}); FORCE=1 to refetch"
  exit 0
fi

DIRS=(
  "webauthn"
  "credential-management"
  "digital-credentials"
  "fedcm"
)

SUPPORT_FILES=(
  "resources/testharness.js"
  "resources/testharnessreport.js"
  "resources/WebIDLParser.js"
  "resources/idlharness.js"
  "resources/webidl2/lib/webidl2.js"
  "resources/test-only-api.js"
  "resources/testdriver.js"
  "resources/testdriver-vendor.js"
  "resources/test-only-api.js"
  "resources/test-only-api.m.js"
  "permissions-policy/resources/permissions-policy.js"
  "common/get-host-info.sub.js"
  "common/utils.js"
  "interfaces/webauthn.idl"
  "interfaces/credential-management.idl"
  "interfaces/digital-credentials.idl"
  "interfaces/fedcm.idl"
  "interfaces/credential-management.idl"
  "interfaces/html.idl"
  "interfaces/dom.idl"
  "interfaces/service-workers.idl"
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
  # A few WebAuthn window.js tests reference /resources/utils.js (the helper
  # functions live in helpers.js and webauthn/resources/utils.js).
  if [[ -s "${src_root}/webauthn/resources/utils.js" ]]; then
    mkdir -p "${WPT_DATA}/resources"
    cp "${src_root}/webauthn/resources/utils.js" "${WPT_DATA}/resources/utils.js"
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
  echo "Credentials corpus ready from WPT_SOURCE"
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
echo "Credentials corpus ready (WPT ${WPT_REV})"
