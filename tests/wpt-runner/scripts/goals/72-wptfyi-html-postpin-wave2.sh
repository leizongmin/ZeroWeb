#!/usr/bin/env bash
# Goal: wptfyi-html（docs/goal/wptfyi-html.md）DC-2 批三十九：post-pin 语料波第二波
# （刀k506）——html/dom + html/rendering + html/semantics 三池 runnable 缺文件整拉。
#
# 波面勘形（k506，2026-12-22）：weekly 12-22 快照 aligned rev **378208ebc4**
#（2026-12-17 commit，三家浏览器 aligned run 同 rev）在树、本地 wpt-data 缺席的
# runnable .html 计 **185 文件**（首版勘形 203 有误——rev 树清单误拉 master HEAD
# 与 live 清单同字节，17 个 master-only 文件混入；落盘后逐文件 contents API 复核
# 定谳）——html/dom 46（render-blocking 16 + partial-updates/fragment 10 +
# documents 两叶 12 + elements 三叶 6 + 顶层 reflection-overridden-methods 1 +
# tentative 1）、
# html/rendering 56（widgets 31 + tables 9 + fieldset 3 + attributes-for-embedded 4
# + 其余散叶）、html/semantics 83（interestfor 19 + popovers 13 + permission-element
# 19 含 icon-only 5 + menu/tentative 7 + customizable-select 6 + selectors
# pseudo-classes 5 + 九根散叶 14）。全部落盘（fetch 日志 + 逐文件 -f 核账，
# evidence/k506）。
#
# 后波挂账：master 2026-12-17 之后新增 17 文件（rendering 5 + semantics 12，
# widgets/the-select-element 2 + popovers 4 + interestfor 2 + menu/tentative 2 等
# ——contents API @378208ebc4 404 实证）不在本波，随下周快照 aligned rev 推进
# 入波（rev 纪律：拉取不越过记账分母 rev）。
#
# rev 纪律（69 脚本同款）：拉取与记账分母同 rev——378208ebc4 是 weekly 12-22 快照
# （docs/compat/wptfyi/coverage-2026-12-22.json meta.runs[*].revision）的 aligned
# run rev，本波文件全部在该分母内；早于该 rev 拉取会 404（pin 树无）、晚于则与
# 周账漂移。标记按本 rev 后缀（.goal-fetched-<rev>），与 pin rev 通道
# （25/57/58/59/62/64/65/66/67）及 c154e12b61 波（69/71）互不覆盖；同目录多标记
# 并存，已落盘文件（-s 判定）零重复下载。
#
# runner 通道零改动（一处例外）：dom 全部缺口文件落在 HTML_SYNTAX_CORPUS_SUBDIRS
# 既有 flat 列目录（批三/四/五/六清单）、rendering 通道整树递归
# （HTML_RENDERING_TEST_SUBDIR，collect 递归实现）、semantics 九根递归
# （HTML_SEMANTICS_TEST_SUBDIRS）与批六补簇 flat 列目录——语料落盘即入扫。
# 例外＝permission-element/icon-only 上游新增目录（与 permission-icon 并存），
# 语法通道 flat 扫描不列不扫，HTML_SYNTAX_CORPUS_SUBDIRS 批三十九加收 1 行
# （同提交）。
#
# 不拉面：html/semantics/embedded-content/media-elements/interfaces/（1 文件）——
# html-semantics 套件 skip 谓词 /media-elements/ 目录门排除（media goal 资产化域，
# 59 脚本头注释防重同款），拉取零记账不列。媒体二进制资产（.vtt/.mp4/.webm）不在
# fetch_dir_html 扩展名清单——wave 内 the-video-element 2 页引用的 resources/*.mp4
# 缺席即诚实 Fail（分母内子测试如实计，媒体资产通道挂 media goal）。
# GOAL_PULL_IMAGES=1 开（img/srcset/decode/canvas/dialog 页引用 png/gif/webp/jpg
# 助资产）；GOAL_PULL_ANY_JS=1 开（本波 .any.js 零缺席，flag 语义同 69 防漂）。
#
# 用法：bash tests/wpt-runner/scripts/goals/72-wptfyi-html-postpin-wave2.sh（FORCE=1 强制重拉）
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=lib.sh
source "${SCRIPT_DIR}/lib.sh"

# 波 rev 覆写：fetch_raw/fetch_dir_html/RAW_ROOT 全部按 378208ebc4 取材与写标记。
WPT_REV="378208ebc46feee452369329e2c06599f1d27ac8"
RAW_ROOT="https://raw.githubusercontent.com/web-platform-tests/wpt/${WPT_REV}"

GOAL="wptfyi-html"
export GOAL_PULL_ANY_JS=1
export GOAL_PULL_IMAGES=1

FAILED_FETCHES=0

# html/dom 波面（语法通道既有 flat 列目录；父目录 depth-1 递归 + 深叶显式——
# fetch_dir_html 只递归一层，批八「depth-2 叶子整枝漏扫」同形防）
fetch_dir_html "html/dom"
fetch_dir_html "html/dom/documents/dom-tree-accessors"
fetch_dir_html "html/dom/documents/dom-tree-accessors/document.getElementsByName"
fetch_dir_html "html/dom/documents/resource-metadata-management"
fetch_dir_html "html/dom/elements/elements-in-the-dom"
fetch_dir_html "html/dom/elements/global-attributes"
fetch_dir_html "html/dom/elements/the-innertext-and-outertext-properties"
fetch_dir_html "html/dom/partial-updates/tentative"
fetch_dir_html "html/dom/partial-updates/tentative/fragment"
fetch_dir_html "html/dom/render-blocking"

# html/rendering 波面（通道整树递归，落盘即入扫；父目录 depth-1 覆盖子叶）
fetch_dir_html "html/rendering/bidi-rendering"
fetch_dir_html "html/rendering/non-replaced-elements"
fetch_dir_html "html/rendering/non-replaced-elements/form-controls"
fetch_dir_html "html/rendering/non-replaced-elements/tables"
fetch_dir_html "html/rendering/non-replaced-elements/the-br-element"
fetch_dir_html "html/rendering/non-replaced-elements/the-fieldset-and-legend-elements"
fetch_dir_html "html/rendering/non-replaced-elements/the-page"
fetch_dir_html "html/rendering/replaced-elements/attributes-for-embedded-content-and-images"
fetch_dir_html "html/rendering/replaced-elements/images"
fetch_dir_html "html/rendering/replaced-elements/the-input-element"
fetch_dir_html "html/rendering/replaced-elements/the-select-element"
fetch_dir_html "html/rendering/the-css-user-agent-style-sheet-and-presentational-hints"
fetch_dir_html "html/rendering/widgets"
fetch_dir_html "html/rendering/widgets/button-layout"
fetch_dir_html "html/rendering/widgets/the-select-element"

# html/semantics 波面（九根递归域 + 批六补簇 flat 列目录；icon-only 为上游新增
# 目录——语法通道批三十九加收，同提交 testharness.rs 一行）
fetch_dir_html "html/semantics/document-metadata/the-link-element"
fetch_dir_html "html/semantics/embedded-content/the-img-element"
fetch_dir_html "html/semantics/embedded-content/the-object-element"
fetch_dir_html "html/semantics/embedded-content/the-video-element"
fetch_dir_html "html/semantics/forms/the-meter-element"
fetch_dir_html "html/semantics/forms/the-rangegroup-element"
fetch_dir_html "html/semantics/forms/the-select-element"
fetch_dir_html "html/semantics/forms/the-textarea-element"
fetch_dir_html "html/semantics/interactive-elements/the-details-element"
fetch_dir_html "html/semantics/interestfor"
fetch_dir_html "html/semantics/menu/tentative"
fetch_dir_html "html/semantics/permission-element"
fetch_dir_html "html/semantics/popovers"
fetch_dir_html "html/semantics/sections"
fetch_dir_html "html/semantics/selectors/pseudo-classes"
fetch_dir_html "html/semantics/the-button-element/command-and-commandfor"

if [[ "${FAILED_FETCHES}" -gt 0 ]]; then
  echo "postpin-wave2 fetch: ${FAILED_FETCHES} 文件拉取失败（重跑幂等续拉）" >&2
  exit 1
fi
echo "postpin-wave2 fetch: 完成 @ WPT ${WPT_REV:0:9}"
