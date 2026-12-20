#!/usr/bin/env bash
# Fetch the full upstream WebAssembly wasm/jsapi corpus + IDL assets via
# sparse blob:none clone (upgraded from the 32-file page-wasm M1 whitelist).
# wpt-data is gitignored; fetched on demand.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
WPT_DATA="${REPO_ROOT}/tests/wpt-runner/wpt-data"
WPT_REV="c154e12b61df783fb65da501f1b414c4a35db3bb"

SENTINEL_JSAPI="${WPT_DATA}/wasm/jsapi/exception/basic.tentative.any.js"
SENTINEL_IDL="${WPT_DATA}/wasm/jsapi/idlharness.any.js"
SENTINEL_RES="${WPT_DATA}/wasm/resources/load_wasm.js"
SENTINEL_PARSER="${WPT_DATA}/resources/WebIDLParser.js"
if [[ -s "${SENTINEL_JSAPI}" && -s "${SENTINEL_IDL}" && -s "${SENTINEL_RES}" && -s "${SENTINEL_PARSER}" && "${FORCE:-0}" != "1" ]]; then
  echo "WebAssembly wasm/jsapi full corpus already present (WPT ${WPT_REV}); FORCE=1 to refetch"
  exit 0
fi

if [[ -n "${WPT_SOURCE:-}" ]]; then
  mkdir -p "${WPT_DATA}/wasm" "${WPT_DATA}/resources" "${WPT_DATA}/interfaces"
  cp -R "${WPT_SOURCE}/wasm/jsapi" "${WPT_DATA}/wasm/"
  cp "${WPT_SOURCE}/resources/testharness.js" "${WPT_SOURCE}/resources/testharnessreport.js" \
    "${WPT_DATA}/resources/"
  echo "WebAssembly wasm/jsapi corpus ready from WPT_SOURCE"
  exit 0
fi

TMP="$(mktemp -d)"
trap 'rm -rf "${TMP}"' EXIT

git init -q "${TMP}/wpt"
git -C "${TMP}/wpt" remote add origin https://github.com/web-platform-tests/wpt.git
git -C "${TMP}/wpt" sparse-checkout set --no-cone \
  "wasm/jsapi/**" \
  "wasm/resources/**" \
  "wasm/incrementer.wasm" \
  "resources/testharness.js" \
  "resources/testharnessreport.js" \
  "resources/idlharness.js" \
  "resources/webidl2/lib/webidl2.js" \
  "interfaces/wasm-js-api.idl" \
  "interfaces/wasm-web-api.idl" \
  "interfaces/html.idl" \
  "interfaces/dom.idl" \
  "interfaces/webidl.idl" \
  "common/gc.js"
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

mkdir -p "${WPT_DATA}/wasm" "${WPT_DATA}/resources" "${WPT_DATA}/interfaces" "${WPT_DATA}/common"
rm -rf "${WPT_DATA}/wasm/jsapi" "${WPT_DATA}/wasm/resources"
cp -R "${TMP}/wpt/wasm/jsapi" "${WPT_DATA}/wasm/"
if [[ -d "${TMP}/wpt/wasm/resources" ]]; then
  cp -R "${TMP}/wpt/wasm/resources" "${WPT_DATA}/wasm/"
fi
if [[ -f "${TMP}/wpt/wasm/incrementer.wasm" ]]; then
  cp "${TMP}/wpt/wasm/incrementer.wasm" "${WPT_DATA}/wasm/incrementer.wasm"
fi
cp "${TMP}/wpt/resources/testharness.js" "${TMP}/wpt/resources/testharnessreport.js" \
  "${TMP}/wpt/resources/idlharness.js" "${WPT_DATA}/resources/"
mkdir -p "${WPT_DATA}/resources/webidl2/lib"
cp "${TMP}/wpt/resources/webidl2/lib/webidl2.js" "${WPT_DATA}/resources/webidl2/lib/webidl2.js"
cp "${TMP}/wpt/resources/webidl2/lib/webidl2.js" "${WPT_DATA}/resources/WebIDLParser.js"
for idl in wasm-js-api wasm-web-api html dom webidl; do
  if [[ -f "${TMP}/wpt/interfaces/${idl}.idl" ]]; then
    cp "${TMP}/wpt/interfaces/${idl}.idl" "${WPT_DATA}/interfaces/${idl}.idl"
  fi
done
if [[ -f "${TMP}/wpt/common/gc.js" ]]; then
  cp "${TMP}/wpt/common/gc.js" "${WPT_DATA}/common/gc.js"
fi

COUNT=$(find "${WPT_DATA}/wasm/jsapi" -name '*.any.js' -o -name '*.window.js' -o -name '*.html' | wc -l)
echo "WebAssembly wasm/jsapi full corpus ready (${COUNT} test files, WPT ${WPT_REV})"
