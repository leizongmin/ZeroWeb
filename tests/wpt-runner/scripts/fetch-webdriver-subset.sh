#!/usr/bin/env bash
# Fetch the pinned upstream WPT WebDriver corpus (`webdriver/` tests + `tools/webdriver/`
# Python client) via sparse blob:none shallow clone.
#
# 2026-12-30 立项：webdriver/tests 714 文件 / 10,712 子测在 wpt.fyi 评测体系里是
# pytest 函数（.py），与 testharness 通道互斥；独立 Python/WebDriver harness 入口见
# tests/wpt-runner/scripts/wptfyi_webdriver.py，本脚本负责语料落地：
#   tests/wpt-runner/wpt-data/webdriver/              （tests/、META.yml 等）
#   tests/wpt-runner/wpt-data/tools/webdriver/webdriver/  （客户端包，import webdriver）
#   tests/wpt-runner/wpt-data/_pdf_js/                    （PDF.js，print 测试解 PDF 文本/渲染页面）
#   tests/wpt-runner/wpt-data/print_pdf_runner.html       （print 测试渲染 PDF 为 PNG 的页面）
# FORCE=1 重拉。

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
WPT_DATA="${REPO_ROOT}/tests/wpt-runner/wpt-data"
WPT_REV="378208ebc46feee452369329e2c06599f1d27ac8"

SENTINEL="${WPT_DATA}/webdriver/.full-fetched-webdriver-v2-${WPT_REV}"
if [[ -f "${SENTINEL}" && -s "${WPT_DATA}/webdriver/tests/support/fixtures.py" \
  && -s "${WPT_DATA}/tools/webdriver/webdriver/client.py" \
  && -s "${WPT_DATA}/_pdf_js/pdf.js" && -s "${WPT_DATA}/_pdf_js/pdf.worker.js" \
  && -s "${WPT_DATA}/print_pdf_runner.html" && "${FORCE:-0}" != "1" ]]; then
  echo "WebDriver corpus already present (WPT ${WPT_REV}); FORCE=1 to refetch"
  exit 0
fi

TMP="$(mktemp -d)"
trap 'rm -rf "${TMP}"' EXIT

git init -q "${TMP}/wpt"
git -C "${TMP}/wpt" remote add origin https://github.com/web-platform-tests/wpt.git
git -C "${TMP}/wpt" sparse-checkout set --no-cone \
  "webdriver/**" \
  "tools/webdriver/**" \
  "tools/third_party/pdf_js/**" \
  "tools/wptrunner/wptrunner/print_pdf_runner.html"
fetch_ok=0
for attempt in 1 2 3 4 5; do
  if git -C "${TMP}/wpt" fetch --filter=blob:none --depth 1 --no-tags origin "${WPT_REV}" 2>&1 | tail -1; then
    fetch_ok=1
    break
  fi
  echo "fetch attempt ${attempt} failed; retrying" >&2
  sleep 5
done
if [[ "${fetch_ok}" != "1" ]]; then
  echo "webdriver corpus fetch failed after retries" >&2
  exit 1
fi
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
  echo "webdriver corpus checkout failed after retries" >&2
  exit 1
fi

mkdir -p "${WPT_DATA}/tools/webdriver"
rm -rf "${WPT_DATA}/webdriver"
cp -R "${TMP}/wpt/webdriver" "${WPT_DATA}/webdriver"
rm -rf "${WPT_DATA}/tools/webdriver/webdriver"
cp -R "${TMP}/wpt/tools/webdriver/webdriver" "${WPT_DATA}/tools/webdriver/webdriver"
rm -rf "${WPT_DATA}/_pdf_js"
cp -R "${TMP}/wpt/tools/third_party/pdf_js" "${WPT_DATA}/_pdf_js"
cp "${TMP}/wpt/tools/wptrunner/wptrunner/print_pdf_runner.html" "${WPT_DATA}/print_pdf_runner.html"
touch "${SENTINEL}"
echo "WebDriver corpus ready (WPT ${WPT_REV})"
