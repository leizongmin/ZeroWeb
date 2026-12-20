#!/usr/bin/env bash
# Goal: wptfyi-html（docs/goal/wptfyi-html.md）DC-2 批三十六：post-pin 语料波
# 次批导入（k420）＋ k419 semantics 355 文件波的 CI 复现通道。
#
# 背景与 rev 纪律（learnings patterns/2026-12/2026-12-17-wpt-corpus-gap-survey-artifacts.md）：
# 语料 pin 31597693（2026-10-15）之后上游新增的文件在 pin 树上不存在，按 pin
# 拉取永远 404；而 DC-3 验收线固定、分母随 weekly 漂移——post-pin 新 Pass 计入
# 净值。本脚本按 weekly 12-15 快照 aligned run rev **c154e12b61** 整目录补拉，
# 与记账分母同 rev 不漂。拉取完成标记按本 rev 后缀（.goal-fetched-<rev>），
# 与 pin rev 通道（25/57/58/59/62/64/65/66/67 等）互不覆盖；同目录两标记并存，
# 已落盘文件（-s 判定）零重复下载。
#
# 波面（k420 勘形，den = summary-chrome 5897dd7e32 ∩ 本地缺席 ∩ runner 通道
# 已认领，三重 artifact 过滤后）：
# 1. WAVE 31 目录——browsers/infrastructure/webappapis/editing 四域 claimed 缺口
#    （syntax 通道 59 文件 237S＋navigation 通道 58F/126S＋dnd 24F/57S＋infra
#    4F/15S＋dom 套件 named-access 4F/38S）。零 runner 代码改动：各通道扫描根
#    （HTML_SYNTAX_CORPUS_SUBDIRS / NAVIGATION_CORPUS_SUBDIRS / DND_CORPUS_SUBDIRS /
#    HTML_INFRA_TEST_SUBDIRS / DOM_TEST_SUBDIRS）既有，语料落盘即入扫。
#    UNCLAIMED 面（browsers windows/sandboxing/bfcache/overlapping-navigations/
#    remote-context-helper/the-windowproxy-exotic-object ~171F/348S 与 editing
#    editing-0/the-hidden-attribute ~37F/217S）不拉不扫——前者多窗口/多文档
#    runner 单文档通道外（window.open/iframe 谓词同族硬边界），后者通道扩张
#    挂 k421 裁量（writingSuggestions 反射等引擎面对端）。
# 2. K419 repro 51 目录——刀k419 语义导入波（355 文件 @ 同 rev）此前经临时脚本
#    落盘、无 goal 脚本通道，CI fresh checkout 零入账（批十五「分片语料隔离律」
#    同形风险）；本批补通道。fetch_dir_html 按标记幂等：已拉文件 -s 跳过，仅
#    补缺席——首轮重列 51 目录 API 后只下载 k419 临时脚本未覆盖的零星文件。
#
# 不拉面（批三十五 pin 纪律同款）：.worker.js/.sharedworker.js（runner 单文档
# 通道外，worker harness 形态）、.py/.yml/.md。.any.js 本批开（GOAL_PULL_ANY_JS=1
# ——origin/inheritance、unhandled-promise-rejections 等 20+ 变体源是 .any.js，
# runner any/worker 三车道批三十二已接）。
#
# runner 通道零改动；suite 侧接线：Makefile fetch-wpt-html-postpin →
# ci-shards.yml html-sem/syntax-dom fetch 追加 + fetch-wpt-navigation/dnd/
# html-infra/dom 四目标追加依赖（catch-all 分片自动覆盖）。
# 用法：bash tests/wpt-runner/scripts/goals/69-wptfyi-html-postpin-wave.sh
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=lib.sh
source "${SCRIPT_DIR}/lib.sh"

# 波 rev 覆写：fetch_raw/fetch_dir_html/RAW_ROOT 全部按 c154e12b61 取材与写标记。
WPT_REV="c154e12b61df783fb65da501f1b414c4a35db3bb"
RAW_ROOT="https://raw.githubusercontent.com/web-platform-tests/wpt/${WPT_REV}"

GOAL="wptfyi-html"
export GOAL_PULL_ANY_JS=1

FAILED_FETCHES=0

WAVE_DIRS=(
  "html/browsers/browsing-the-web/history-traversal"
  "html/browsers/browsing-the-web/history-traversal/event-order"
  "html/browsers/browsing-the-web/navigating-across-documents"
  "html/browsers/browsing-the-web/navigating-across-documents/initial-empty-document"
  "html/browsers/browsing-the-web/navigating-across-documents/refresh"
  "html/browsers/browsing-the-web/navigating-across-documents/replace-before-load"
  "html/browsers/browsing-the-web/navigating-across-documents/source"
  "html/browsers/browsing-the-web/scroll-to-fragid"
  "html/browsers/history/the-location-interface"
  "html/browsers/origin/inheritance"
  "html/browsers/origin/origin-keyed-agent-clusters"
  "html/browsers/origin/origin-keyed-agent-clusters/1-iframe"
  "html/browsers/origin/origin-keyed-agent-clusters/popups"
  "html/browsers/the-window-object"
  "html/browsers/the-window-object/named-access-on-the-window-object"
  "html/browsers/the-window-object/open-close"
  "html/editing/dnd/datastore"
  "html/editing/dnd/events"
  "html/editing/dnd/reload"
  "html/editing/dnd/remove"
  "html/infrastructure/common-dom-interfaces/collections"
  "html/infrastructure/safe-passing-of-structured-data/shared-array-buffers"
  "html/webappapis/animation-frames"
  "html/webappapis/dynamic-markup-insertion/html-unsafe-methods"
  "html/webappapis/dynamic-markup-insertion/opening-the-input-stream"
  "html/webappapis/scripting/event-loops"
  "html/webappapis/scripting/events"
  "html/webappapis/scripting/events/event-handler-processing-algorithm-error"
  "html/webappapis/scripting/processing-model-2"
  "html/webappapis/scripting/processing-model-2/unhandled-promise-rejections"
  "html/webappapis/timers"
  "html/semantics/document-metadata/the-link-element"  # K419 repro
  "html/semantics/document-metadata/the-link-element/tentative"  # K419 repro
  "html/semantics/document-metadata/the-meta-element/pragma-directives"  # K419 repro
  "html/semantics/document-metadata/the-style-element"  # K419 repro
  "html/semantics/embedded-content/media-elements"  # K419 repro
  "html/semantics/embedded-content/media-elements/loading-the-media-resource"  # K419 repro
  "html/semantics/embedded-content/media-elements/media-playback-while-not-visible-permission-policy"  # K419 repro
  "html/semantics/embedded-content/media-elements/track/track-element"  # K419 repro
  "html/semantics/embedded-content/the-area-element"  # K419 repro
  "html/semantics/embedded-content/the-frame-element"  # K419 repro
  "html/semantics/embedded-content/the-iframe-element"  # K419 repro
  "html/semantics/embedded-content/the-iframe-element/cross-site"  # K419 repro
  "html/semantics/embedded-content/the-img-element"  # K419 repro
  "html/semantics/embedded-content/the-img-element/current-pixel-density"  # K419 repro
  "html/semantics/embedded-content/the-img-element/sizes"  # K419 repro
  "html/semantics/embedded-content/the-img-element/srcset"  # K419 repro
  "html/semantics/embedded-content/the-object-element"  # K419 repro
  "html/semantics/embedded-content/the-persistentwidget-element/tentative"  # K419 repro
  "html/semantics/embedded-content/the-video-element"  # K419 repro
  "html/semantics/forms/constraints"  # K419 repro
  "html/semantics/forms/form-control-infrastructure"  # K419 repro
  "html/semantics/forms/form-submission-0"  # K419 repro
  "html/semantics/forms/textfieldselection"  # K419 repro
  "html/semantics/forms/the-button-element"  # K419 repro
  "html/semantics/forms/the-datalist-element"  # K419 repro
  "html/semantics/forms/the-fieldset-element"  # K419 repro
  "html/semantics/forms/the-form-element"  # K419 repro
  "html/semantics/forms/the-input-element"  # K419 repro
  "html/semantics/forms/the-label-element"  # K419 repro
  "html/semantics/forms/the-optgroup-element"  # K419 repro
  "html/semantics/forms/the-option-element"  # K419 repro
  "html/semantics/forms/the-progress-element"  # K419 repro
  "html/semantics/forms/the-rangegroup-element"  # K419 repro
  "html/semantics/forms/the-select-element"  # K419 repro
  "html/semantics/forms/the-select-element/customizable-select"  # K419 repro
  "html/semantics/forms/the-select-element/customizable-select-listbox"  # K419 repro
  "html/semantics/interactive-elements/commands/option"  # K419 repro
  "html/semantics/interactive-elements/the-dialog-element"  # K419 repro
  "html/semantics/links/downloading-resources"  # K419 repro
  "html/semantics/links/links-created-by-a-and-area-elements"  # K419 repro
  "html/semantics/scripting-1/the-script-element"  # K419 repro
  "html/semantics/scripting-1/the-script-element/fetch-src"  # K419 repro
  "html/semantics/scripting-1/the-script-element/microtasks"  # K419 repro
  "html/semantics/scripting-1/the-script-element/module"  # K419 repro
  "html/semantics/scripting-1/the-script-element/module/dynamic-import"  # K419 repro
  "html/semantics/scripting-1/the-script-element/module/dynamic-import/microtasks"  # K419 repro
  "html/semantics/scripting-1/the-script-element/module/import-meta"  # K419 repro
  "html/semantics/scripting-1/the-script-element/text-module"  # K419 repro
  "html/semantics/scripting-1/the-template-element"  # K419 repro
  "html/semantics/scripting-1/the-template-element/template-for"  # K419 repro
  "html/semantics/tabular-data/the-table-element"  # K419 repro
)

echo "post-pin wave fetch: ${#WAVE_DIRS[@]} dirs @ WPT ${WPT_REV:0:9}"
for dir in "${WAVE_DIRS[@]}"; do
  fetch_dir_html "${dir}"
done

if [[ "${FAILED_FETCHES}" -ne 0 ]]; then
  echo "WAVE FAILED_FETCHES=${FAILED_FETCHES}（失败目录无标记，重跑续拉）" >&2
  exit 1
fi
echo "post-pin wave ready (${#WAVE_DIRS[@]} dirs, WPT ${WPT_REV:0:9})"
