#!/usr/bin/env bash
# Goal: wptfyi-html（docs/goal/wptfyi-html.md，五目标计划 03 号）DC-2 批三十一：
# html/semantics 根级单文件接入——interfaces.html（438 子测试）与
# rellist-feature-detection.html（4 子测试）。html-semantics 套件 9 扫描根
# （fetch 25）与 syntax 通道补簇（fetch 59）都只拉子目录，根级计分面从未入语料
# （summary-chrome 通道内 2 键 442 子测试 chrome 全过 436）。
#
# 拉取面：显式 fetch_raw 单文件（根级仅此两键；interfaces.js 为 interfaces.html
# 页内 script src 引用的 helper，根级 helper 此前同样未拉，本批一并拉取）。
# 不拉不计分面（2026-11-29 逐文件 pin 存在性核证，curl 404@pin 31597693 /
# 200@run 67903cd58b）：html/webappapis、html/infrastructure、html/browsers
# 变体归一后「真缺口」16 文件全数为 post-pin 上游新增（timers/arguments、
# nested-raf-not-sync、document-without-browsing-context.window 等），已在
# DC-3 校准口径 3,705 项 post_pin 漂移扣除内——pin 纪律不拉，证据见 master.md
# 批三十一收账笔。agent-clusters iframe/popup 族与 named-access（归 DOM 套件
# slice28 既有记账域）维持批五排除不拉。
#
# runner 通道：HTML_SYNTAX_CORPUS_SUBDIRS 加收 html/semantics 根（flat 扫描
# 仅取根下 .html；interfaces.js 非 .any.js/.window.js 不入账）。
# 用法：bash tests/wpt-runner/scripts/goals/64-wptfyi-html-semantics-root-files.sh（FORCE=1 强制重拉）
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=lib.sh
source "${SCRIPT_DIR}/lib.sh"

GOAL="wptfyi-html"
FAILED_FETCHES=0

fetch_raw "html/semantics/interfaces.html"
fetch_raw "html/semantics/interfaces.js"
fetch_raw "html/semantics/rellist-feature-detection.html"

if [[ "${FAILED_FETCHES}" -ne 0 ]]; then
  echo "${GOAL}: ${FAILED_FETCHES} fetch(es) failed" >&2
  exit 1
fi
echo "${GOAL}: root files fetched"
