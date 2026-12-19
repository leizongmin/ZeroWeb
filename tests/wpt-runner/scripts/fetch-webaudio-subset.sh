#!/usr/bin/env bash
# Fetch the pinned upstream WPT webaudio/the-audio-api full directory corpus +
# webaudio/resources + webaudio/js + idlharness assets via sparse blob:none clone.
# wpt-data is gitignored; fetched on demand.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
WPT_DATA="${REPO_ROOT}/tests/wpt-runner/wpt-data"
WPT_REV="315976933870b34d6ea30e3f6643403edae678ba"

SENTINEL_TEST="${WPT_DATA}/webaudio/the-audio-api/the-biquadfilternode-interface/biquad-getFrequencyResponse.html"
SENTINEL_RES="${WPT_DATA}/webaudio/resources/biquad-filters.js"
SENTINEL_IDL="${WPT_DATA}/webaudio/idlharness.https.window.js"
SENTINEL_PARSER="${WPT_DATA}/resources/WebIDLParser.js"
SENTINEL_WA_IDL="${WPT_DATA}/interfaces/webaudio.idl"
if [[ -s "${SENTINEL_TEST}" && -s "${SENTINEL_RES}" && -s "${SENTINEL_IDL}" && -s "${SENTINEL_PARSER}" && -s "${SENTINEL_WA_IDL}" && "${FORCE:-0}" != "1" ]]; then
  echo "Web Audio full corpus already present (WPT ${WPT_REV}); FORCE=1 to refetch"
  exit 0
fi

TMP="$(mktemp -d)"
trap 'rm -rf "${TMP}"' EXIT

git init -q "${TMP}/wpt"
git -C "${TMP}/wpt" remote add origin https://github.com/web-platform-tests/wpt.git
git -C "${TMP}/wpt" sparse-checkout set --no-cone \
  "webaudio/the-audio-api/**" \
  "webaudio/resources/**" \
  "webaudio/js/**" \
  "webaudio/idlharness.https.window.js" \
  "resources/testharness.js" \
  "resources/testharnessreport.js" \
  "resources/idlharness.js" \
  "resources/webidl2/lib/webidl2.js" \
  "interfaces/webaudio.idl" \
  "interfaces/cssom.idl" \
  "interfaces/uievents.idl" \
  "interfaces/mediacapture-streams.idl" \
  "interfaces/html.idl" \
  "interfaces/dom.idl"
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

mkdir -p "${WPT_DATA}/webaudio" "${WPT_DATA}/resources" "${WPT_DATA}/interfaces"
for sub in the-audio-api resources js; do
  if [[ -d "${TMP}/wpt/webaudio/${sub}" ]]; then
    rm -rf "${WPT_DATA}/webaudio/${sub}"
    cp -R "${TMP}/wpt/webaudio/${sub}" "${WPT_DATA}/webaudio/"
  fi
done
cp "${TMP}/wpt/webaudio/idlharness.https.window.js" "${WPT_DATA}/webaudio/idlharness.https.window.js"
cp "${TMP}/wpt/resources/testharness.js" "${TMP}/wpt/resources/testharnessreport.js" \
  "${TMP}/wpt/resources/idlharness.js" "${WPT_DATA}/resources/"
mkdir -p "${WPT_DATA}/resources/webidl2/lib"
cp "${TMP}/wpt/resources/webidl2/lib/webidl2.js" "${WPT_DATA}/resources/webidl2/lib/webidl2.js"
cp "${TMP}/wpt/resources/webidl2/lib/webidl2.js" "${WPT_DATA}/resources/WebIDLParser.js"
for idl in webaudio cssom uievents mediacapture-streams html dom; do
  cp "${TMP}/wpt/interfaces/${idl}.idl" "${WPT_DATA}/interfaces/${idl}.idl"
done

COUNT=$(find "${WPT_DATA}/webaudio/the-audio-api" -name '*.html' | wc -l)
echo "Web Audio full corpus ready (${COUNT} html files + resources + idlharness, WPT ${WPT_REV})"
