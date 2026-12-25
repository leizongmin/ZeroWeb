#!/usr/bin/env bash
# Fetch pinned upstream Worklets WPT corpus + interfaces + helpers.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
WPT_DATA="${REPO_ROOT}/tests/wpt-runner/wpt-data"
WPT_REV="378208ebc46feee452369329e2c06599f1d27ac8"

SENTINEL="${WPT_DATA}/worklets/.full-fetched-worklets-v1-${WPT_REV}"
if [[ -f "${SENTINEL}" && -s "${WPT_DATA}/interfaces/worklets.idl" && "${FORCE:-0}" != "1" ]]; then
  echo "Worklets corpus already present (WPT ${WPT_REV}); FORCE=1 to refetch"
  exit 0
fi

DIRS=(
  "worklets"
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
  "common/get-host-info.sub.js"
  "service-workers/service-worker/resources/test-helpers.sub.js"
  "interfaces/html.idl"
  "interfaces/dom.idl"
)

write_worklets_idl() {
  # WPT idlharness.any.js fetches /interfaces/worklets.idl, but upstream no
  # longer ships a standalone worklets.idl (the Worklets interfaces moved into
  # HTML). Derive the exact definitions from the pinned html.idl.
  local html_idl="${WPT_DATA}/interfaces/html.idl"
  if [[ ! -s "${html_idl}" ]]; then
    return 0
  fi
  python3 - "${html_idl}" "${WPT_DATA}/interfaces/worklets.idl" <<'PY'
import sys
src, dst = sys.argv[1], sys.argv[2]
lines = open(src, encoding='utf-8').read().splitlines()
start = None
end = None
for i, line in enumerate(lines):
    if line.strip() == '[Exposed=Worklet, SecureContext]':
        start = i
    if start is not None and line.strip() == '};' and i > start + 2:
        # WorkletGlobalScope + Worklet + WorkletOptions end right after WorkletOptions
        if any('dictionary WorkletOptions' in l for l in lines[start:i + 1]):
            end = i
            break
if start is None or end is None:
    sys.exit(0)
out = lines[start:end + 1]
open(dst, 'w', encoding='utf-8').write('\n'.join(out) + '\n')
PY
}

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
  write_worklets_idl
  touch "${SENTINEL}"
  echo "Worklets corpus ready from WPT_SOURCE"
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
write_worklets_idl
touch "${SENTINEL}"
echo "Worklets corpus ready (WPT ${WPT_REV})"
