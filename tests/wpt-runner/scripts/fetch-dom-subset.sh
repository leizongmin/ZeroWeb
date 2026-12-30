#!/usr/bin/env bash
# Fetch a pinned subset of the upstream WPT dom/ tests (testharness style)
# used by the JS/DOM nativization goal (docs/goal/archive/js-dom.md, M4 / DC-3).
#
# Strategy: first batch = main-thread .html cases of dom/nodes/ (the core
# Node/Element/Document surface — directly exercises native DOM bindings vs
# polyfill). Subdirectories (events/, collections/, lists/, ranges/,
# traversal/) are appended per M4 slices as the baseline grows.
#
# 与 fetch-canvas-subset.sh 同构（同 WPT_REV pin + GitHub API 列目录 + raw 拉单文件）。
# wpt-data 整体 gitignored，用例按需 fetch、不入库。

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
WPT_DATA="${REPO_ROOT}/tests/wpt-runner/wpt-data"
WPT_REV="378208ebc46feee452369329e2c06599f1d27ac8"
RAW_ROOT="https://raw.githubusercontent.com/web-platform-tests/wpt/${WPT_REV}"
API_ROOT="https://api.github.com/repos/web-platform-tests/wpt/contents"
# GitHub Contents API 认证（可选，goals/lib.sh 同款）：设 GITHUB_TOKEN 时列目录带
# Bearer 头——匿名 60 req/h 在 weekly coverage 多分片并发下会 403（run 40522731884
# misc 分片同类翻车实证）；认证 5000 req/h。raw 下载不走该配额。
GH_API_AUTH=()
if [[ -n "${GITHUB_TOKEN:-}" ]]; then
  GH_API_AUTH=(-H "Authorization: Bearer ${GITHUB_TOKEN}")
fi

# 第一批：dom/nodes/ 核心 Node/Element/Document 主线程 .html 用例。
# R21：追加 dom/events/（81 .html——Event-dispatch 系列 / EventTarget / EventListener，直接测试
# addEventListener/dispatchEvent/事件传播，是 JS↔DOM 事件桥核心能力面，高 ROI 缺口暴露）。
# 后续 M4 切片按需追加 "dom/collections" / "dom/lists" / "dom/ranges" / "dom/traversal"。
SUBDIRS=(
  "dom/nodes"
  "dom/events"
  "dom/collections"
  "dom/traversal"
  "dom/ranges"
  # dom-expansion goal M1（docs/goal/archive/dom-expansion.md DC-2）：OpaqueRange/
  # createValueRange 提案面——runner 扫描面（DOM_TEST_SUBDIRS）同步；crashtests/
  # 非断言崩溃页不拉不跑（ranges_case_skipped 双保险）。
  "dom/ranges/tentative"
  "dom/abort"
  "dom/lists"
  "dom"
  # slice28（RP-4，2026-10-04）：Window named access on the window object 用例集
  # （html/browsers/the-window-object/ 子域；RP-1 name 面修复的资产化对位）。
  "html/browsers/the-window-object/named-access-on-the-window-object"
)

fetch_raw() {
  local relative="$1"
  local target="${WPT_DATA}/${relative}"
  if [[ -s "${target}" && "${FORCE:-0}" != "1" ]]; then
    return 0
  fi
  mkdir -p "$(dirname "${target}")"
  local temporary="${target}.tmp"
  curl --fail --location --silent --show-error --retry 3 \
    --connect-timeout 8 --max-time 30 \
    "${RAW_ROOT}/${relative}" -o "${temporary}"
  # R176：合法空文件放行——Document-createElement-namespace-tests 的 empty.* 是
  # 设计为 0 字节的测试形态（空文档）；`test -s` 把 curl 成功的空响应当失败，
  # .tmp 残留使该 fixture 永远拉不到。curl --fail 已保证非 2xx 报错，这里只需
  # 确认文件存在。
  test -e "${temporary}"
  mv "${temporary}" "${target}"
}

fetch_dir_html() {
  local dir="$1"
  local local_dir="${WPT_DATA}/${dir}"
  # 幂等快路径：WPT_REV 固定 → 目录文件集稳定。若目录已含 .html 用例（此前已 fetch），且
  # 未设 FORCE=1，则跳过 GitHub Contents API 列目录步骤（避免无谓的未认证 API 调用触发
  # GitHub 60/h 速率限制 → 403 阻断 `make testharness-dom`）。缺文件时仍逐文件 fetch_raw（其
  # 自身 `-s` 跳过已存在）；FORCE=1 强制重列目录拉最新文件集。
  if [[ "${FORCE:-0}" != "1" && -d "${local_dir}" ]]; then
    if compgen -G "${local_dir}/*.html" > /dev/null; then
      echo "  ${dir}: 已含 .html 用例，跳过 API 列目录（FORCE=1 可强制重列）"
      return 0
    fi
  fi
  local names
  # slice28（2026-10-04）：目录列表同样 pin 到 WPT_REV（?ref=）——Contents API 默认列
  # master HEAD，上游已新增而 pin rev 没有的文件会逐个 404（fetch_raw --fail +
  # set -e 整脚本中断；fresh 环境 dom/ranges 等 8 文件实证）。
  names=$(curl --fail --location --silent --show-error --retry 3 --connect-timeout 8 --max-time 30 \
    "${GH_API_AUTH[@]}" \
    "${API_ROOT}/${dir}?ref=${WPT_REV}" | grep -o '"name": "[^"]*"')
  while IFS= read -r line; do
    local name="${line#\"name\": \"}"
    name="${name%\"}"
    # 拉主线程 .html + .js 依赖（用例常引用同目录 .js 测试体，如 Document-createElementNS.js）。
    # 排除 .worker.js / .any.js 变体（需 dedicated worker / 不同 harness）。
    # R176：追加 .xml/.xhtml/.svg——Document-createElement-namespace-tests 子目录的
    # iframe fixture 是四扩展全集（fetch_dir_html 复用于该子目录时需要）。
    # 2026-12-30：追加 .xht——dom/nodes/ParentNode-querySelector-All-xht.xht（1,975 子测，
    # HTML 孪生全过）此前漏拉；runner dom 通道同步收录 .xht/.xhtml（testharness_xml_form）。
    case "${name}" in
      *.html | *.js | *.xml | *.xhtml | *.svg | *.xht) fetch_raw "${dir}/${name}" ;;
    esac
  done <<< "${names}"
}

# testharness.js / testharnessreport.js 为所有 dom 用例共享（canvas fetch 已拉 testharness.js 则跳过）。
# testharnessreport.js：runner 内联替换为空，但仍需文件存在（prepare_harness_html 替换 src）。
fetch_raw "resources/testharness.js"
fetch_raw "resources/testharnessreport.js"
# dom 根共享 JS（dom/nodes 用例引用 ../constants.js / ../common.js）。
fetch_raw "dom/constants.js"
fetch_raw "dom/common.js"

# 刀79（wptfyi-dom DC-2，2026-11-29）：dom/idlharness.{any,window}.js 接口面资产——
# `idl_test(['dom','fullscreen'], ['html'])` 运行期 fetch('/interfaces/<id>.idl') 取 IDL、
# META script 内联 /resources/{WebIDLParser,idlharness}.js 与 /common/subset-tests-by-key.js
# （window 形 variant ?include/?exclude 按 location.search 过滤 idl_array）。
# WebIDLParser.js 为 wpt build 期生成物（上游部署形 = resources/webidl2/lib/webidl2.js 的
# webpack UMD dist，暴露 globalThis.WebIDL2）——webgl goal 99 先例同配方；interfaces/*.idl
# 为 webref 提取生成物，repo 内存在按 pin rev 直拉（2026-10-22 用户裁决③同款补拉）。
fetch_raw "resources/idlharness.js"
fetch_raw "resources/webidl2/lib/webidl2.js"
cp "${WPT_DATA}/resources/webidl2/lib/webidl2.js" "${WPT_DATA}/resources/WebIDLParser.js" \
  || fetch_raw "resources/WebIDLParser.js"
fetch_raw "common/subset-tests-by-key.js"
for idl in dom html fullscreen; do
  fetch_raw "interfaces/${idl}.idl"
done
# 2026-12-30：dom/idlharness.window.js 的 idl_test setup 报
# Error fetching /interfaces/document-load-promises.tentative.idl——补拉该依赖。
fetch_raw "interfaces/document-load-promises.tentative.idl"
# dom/events 共享 JS（js-dom R113：webkit-animation/transition 四用例引用
# resources/prefixed-animation-event-tests.js——缺文件时 runner 报 script fetch failed）。
fetch_raw "dom/events/resources/prefixed-animation-event-tests.js"
# 2026-12-30：event-listener-not-fully-active-* 系列依赖 not-fully-active-helpers.js
# （addFrame/addSrcFrame/navigateFrame）；缺文件时 runner 报 ReferenceError 假 Fail。
# 同时补 common/gc.js（dom/nodes/attr-identity-preserved-across-gc 等用例的
# garbageCollect()）。fetch_dir_html 不递归 resources/ 子目录，需显式补拉。
fetch_raw "dom/events/resources/not-fully-active-helpers.js"
fetch_raw "common/gc.js"
# js-dom R198：dom/nodes/support/ 共享 JS（NodeList-static-length-getter-tampered-{1..3,-indexOf-{1..3}}
# 六用例引用 support/NodeList-static-length-tampered.js——fetch_dir_html 只列子目录顶层 .html/.js，
# 不递归 support/；缺文件时六用例 "script fetch failed" 整簇 fail）。
fetch_raw "dom/nodes/support/NodeList-static-length-tampered.js"
# wptfyi-dom 刀56（2026-11-28）：dom/traversal/support/ 三件——assert-node.js 是 TreeWalker
# 钉面页共享断言 helper（9 用例引用，缺文件时 "assert_node is not defined" 28F 整簇假败）；
# cross-realm 两页经 iframe src 取 empty-document.html 与 -subframe.html（后者在 subframe
# 全局定义包 parent.document.createNodeIterator 的 dummy-filter 代理函数）。
fetch_raw "dom/traversal/support/assert-node.js"
fetch_raw "dom/traversal/support/empty-document.html"
fetch_raw "dom/traversal/support/TreeWalker-acceptNode-filter-cross-realm-null-browsing-context-subframe.html"
# wptfyi-html 刀k557（2026-12-26）：wpt-data 重拉后散佚的共享支撑件三件补拉——
# ① dom/events/resources/empty-document.html：EventListener-handleEvent-cross-realm
#   等 3 用例的 iframe src（缺文件时 contentWindow 面整簇假败）；②
#   event-global-is-still-set-when-coercing-beforeunload-result-frame.html：同名用例
#   动态 src 子帧（缺文件时 window.event beforeunload 断言恒红）；③
#   common/reftest-wait.js：remove-from-shadow-host-and-adopt-into-iframe 的
#   reftest-wait 协议脚本。assert-node.js 缺失即 TreeWalker 断言簇 "assert_node is
#   not defined" 28F 整簇假败（刀56 已列，重拉波未物化实证——支撑件须随脚本重拉）。
fetch_raw "dom/events/resources/empty-document.html"
fetch_raw "dom/events/resources/event-global-is-still-set-when-coercing-beforeunload-result-frame.html"
fetch_raw "common/reftest-wait.js"
# dom 根共享 /common/ 静态文档（js-dom R115：Document-createElement/case/createElementNS 等
# ~750 subtest 经 <iframe src="/common/dummy.xml|.xhtml"> 取 XML/XHTML 文档——缺文件时
# contentDocument 恒 undefined）。dummy.xml/xhtml 是最小静态文档，R115 iframe
# contentDocument 切片消费。
fetch_raw "common/dummy.xml"
fetch_raw "common/dummy.xhtml"

# js-dom R176：Document-createElement-namespace 的 iframe fixture 子目录（40 subtest 经
# `<iframe src="Document-createElement-namespace-tests/<name>.<ext>">` 取 4 扩展 × 10 形态
# 的外部文档——fetch_dir_html 只拉 .html/.js 且不递归子目录，缺文件时 contentDocument
# 恒 null → "Cannot read properties of null (reading 'contentType')" 整簇 fail）。全 41
# 文件（4 扩展 × 10 形态 + generate.py）逐个拉。
fetch_dir_html "dom/nodes/Document-createElement-namespace-tests"

# slice28（RP-4）：named-access 用例集由下方 SUBDIRS 循环 fetch_dir_html 拉取
#（WPT_REV 时点该目录为 16 个顶层 .html、无 resources/ 子目录——上游 cross-origin
# 变体在后续版本才引入，本 pin 不含）。

# T44（site-optimizer perf-mem T44，2026-11-06）：navigator.plugins/mimeTypes 行为用例
# 单文件导入——DOM_TEST_SUBDIRS 扫描 the-navigator-object 目录，本 pin 时点仅此一文件
# fetch_raw 入库（同目录 protocol-handler/manual 族不导入不跑；设计卡判据④）。
fetch_raw "html/webappapis/system-state-and-capabilities/the-navigator-object/plugins-and-mimetypes.html"

for dir in "${SUBDIRS[@]}"; do
  fetch_dir_html "${dir}"
done

echo "DOM testharness subset ready (${#SUBDIRS[@]} dirs, WPT ${WPT_REV})"
