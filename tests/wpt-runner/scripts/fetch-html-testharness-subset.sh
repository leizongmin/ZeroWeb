#!/usr/bin/env bash
# Fetch the pinned upstream WPT files used by the HTML interaction harness.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
WPT_DATA="${REPO_ROOT}/tests/wpt-runner/wpt-data"
WPT_REV="378208ebc46feee452369329e2c06599f1d27ac8"
RAW_ROOT="https://raw.githubusercontent.com/web-platform-tests/wpt/${WPT_REV}"

FILES=(
  "resources/testharness.js"
  "resources/testharnessreport.js"
  "common/subset-tests.js"
  # legacy-mb encode-form 页的 form 提交目标（encode-form-common.js
  # `form.action = "/common/blank.html"`，onload 后读 iframe location query
  # 断言序列化）。缺失时 CI fresh checkout 导航回路不完成——form 面全部
  # async_test 挂起到单案预算杀掉（合成 Timeout「completion callback was
  # not called」），run 41037174647 form 面 550k 子测试贡献 0 的根因。
  # 本地 goal 时代已拉过该文件，从不暴露。上游该文件为 0 字节合法空文档
  # （blank.html 上游 content-length: 0）——下载守卫用 -f 存在性检查，
  # -s 会拒收空文件。
  "common/blank.html"
  # open-close 域 window.open 页（is-popup-barprop/message-opener 回路）的
  # postMessage 适配层——缺失时 open-features/window-open 页 async_test 全挂
  # （k188 勘察：148F 中 132F 语料缺此文件）。runner 内建 testdriver 适配只兜
  # testdriver.js 缺失，不兜本文件。
  "common/PrefixedPostMessage.js"
  # autofill 页 support 脚本（input-autocomplete 簇断言机——parsing 断言面），
  # 缺失时该域 async_test 挂起（刀188 落位）。
  "css/support/parsing-testcommon.js"
  "html/semantics/forms/the-output-element/output.html"
  "html/semantics/forms/the-input-element/input-whitespace.html"
  "html/interaction/focus/sequential-focus-navigation-and-the-tabindex-attribute/focus-tabindex-default-value.html"
  "html/semantics/embedded-content/media-elements/networkState_initial.html"
  "html/semantics/embedded-content/media-elements/readyState_initial.html"
  "html/semantics/embedded-content/media-elements/interfaces/HTMLElement/HTMLTrackElement/readyState.html"
  "uievents/constructors/inputevent-constructor.html"
  # 2026-12-30：跨分片共享 helper——run 52695979128 产物按 `X is not defined` 聚类，
  # 逐用例解析 <script src> 定位到以下 5 个文件；全部未被 git 跟踪、不属于任何单一
  # 套件，按分片各自补拉既啰嗦又易漏（preload/csp/navigation-api 报 token、cors/csp/
  # css-sizing/rp/trusted-types 报 get_host_info、webrtc-GC/cssom 报 garbageCollect、
  # html-rendering 报 getVideoURI、css-selectors/shadow-dom 报 pressAccessKey）。
  # 与 blank.html 同属「缺失即整面假 Fail」的引导资产，同走 jsdelivr→raw 回落。
  "common/utils.js"
  "common/get-host-info.sub.js"
  "common/gc.js"
  "common/media.js"
  "resources/accesskey.js"
)

for relative in "${FILES[@]}"; do
  target="${WPT_DATA}/${relative}"
  if [[ -f "${target}" && "${FORCE:-0}" != "1" ]]; then
    continue
  fi
  mkdir -p "$(dirname "${target}")"
  temporary="${target}.tmp"
  # 并发 100+ CI 分片同时启动时 raw.githubusercontent.com 偶发 15-30s HTTP 503 浪涌；
  # 优先经 jsdelivr CDN（同 pin rev 锁定，goals/lib.sh 先例），失败回落 raw 并使用
  # curl 原生指数退避（不固定 --retry-delay 2），避免单次 503 浪涌杀死整个分片。
  if ! { curl --fail --location --silent --show-error \
    --retry 3 --retry-all-errors --retry-max-time 60 \
    --connect-timeout 15 --max-time 60 \
    "https://cdn.jsdelivr.net/gh/web-platform-tests/wpt@${WPT_REV}/${relative}" \
    -o "${temporary}" || curl --fail --location --silent --show-error \
    --retry 6 --retry-all-errors --retry-max-time 180 \
    --connect-timeout 15 --max-time 60 \
    "${RAW_ROOT}/${relative}" -o "${temporary}"; }; then
    rm -f "${temporary}"
    echo "fetch failed: ${relative}" >&2
    exit 1
  fi
  test -f "${temporary}"
  mv "${temporary}" "${target}"
done

echo "HTML testharness subset ready (${#FILES[@]} files, WPT ${WPT_REV})"
