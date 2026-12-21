#!/usr/bin/env bash
# Fetch pinned upstream Service Worker top-level idlharness.https.any.js and its IDL/helper dependencies
# into the Service Worker corpus root (.service-workers-tier-a-root).
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
WPT_REV="315976933870b34d6ea30e3f6643403edae678ba"
DATA_ROOT="${WPT_SERVICE_WORKER_DATA:-${REPO_ROOT}/tests/wpt-runner/wpt-data/.service-workers-tier-a-root}"
RAW_ROOT="https://raw.githubusercontent.com/web-platform-tests/wpt/${WPT_REV}"
CDN_ROOT="https://cdn.jsdelivr.net/gh/web-platform-tests/wpt@${WPT_REV}"

fetch_asset() {
  local relative="$1"
  local target="${DATA_ROOT}/${relative}"
  if [[ -s "${target}" && "${FORCE:-0}" != "1" ]]; then
    return 0
  fi
  mkdir -p "$(dirname "${target}")"
  local tmp="${target}.tmp"
  if ! { curl --fail --location --silent --show-error \
    --retry 2 --retry-all-errors --retry-delay 2 \
    --connect-timeout 10 --max-time 60 \
    "${CDN_ROOT}/${relative}" -o "${tmp}" \
    || curl --fail --location --silent --show-error \
    --retry 4 --retry-all-errors --retry-delay 2 \
    --connect-timeout 10 --max-time 60 \
    "${RAW_ROOT}/${relative}" -o "${tmp}"; }; then
    rm -f "${tmp}"
    echo "Service Worker IDL fetch failed: ${relative}" >&2
    return 1
  fi
  test -e "${tmp}"
  mv "${tmp}" "${target}"
}

ASSETS=(
  "service-workers/idlharness.https.any.js"
  "resources/testharness.js"
  "resources/testharnessreport.js"
  "resources/idlharness.js"
  "resources/webidl2/lib/webidl2.js"
  "interfaces/service-workers.idl"
  "interfaces/dom.idl"
  "interfaces/html.idl"
  "common/get-host-info.sub.js"
  "service-workers/cache-storage/resources/test-helpers.js"
  "service-workers/service-worker/resources/test-helpers.sub.js"
  "service-workers/service-worker/resources/empty-worker.js"
)

for asset in "${ASSETS[@]}"; do
  fetch_asset "${asset}"
done

if [[ -s "${DATA_ROOT}/resources/webidl2/lib/webidl2.js" && ( ! -s "${DATA_ROOT}/resources/WebIDLParser.js" || "${FORCE:-0}" == "1" ) ]]; then
  cp "${DATA_ROOT}/resources/webidl2/lib/webidl2.js" "${DATA_ROOT}/resources/WebIDLParser.js"
fi

echo "Service Worker IDL corpus ready (${#ASSETS[@]} assets, WPT ${WPT_REV:0:10})"
