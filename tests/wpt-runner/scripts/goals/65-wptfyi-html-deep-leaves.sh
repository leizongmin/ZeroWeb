#!/usr/bin/env bash
# Goal: wptfyi-html（docs/goal/wptfyi-html.md，五目标计划 03 号）DC-2 批三十三：
# deep leaves worker lane 收口——批十八挂账「microtasks 7 源 worker-lane 批次随
# .worker.html 形整批议」兑现 + canvas/refresh 深 leaf 首接入。syntax 通道
# flat read_dir 非递归（testharness.rs HTML_SYNTAX_CORPUS_SUBDIRS 头注），深层
# 叶子须显式列根——批八「depth-2 叶子整枝漏扫」同形勘误。
#
# 拉取面（22 文件，summary-chrome @pin 31597693 逐键分母 28 键 90 subs）：
# - html/canvas 根 4 源（historical 双源 3 键 3 subs + canvas-css-random.html
#   1 + color.window.js 15 subs）+ createImageBitmap-resolves-in-task.any.js
#   （element/manual/imagebitmap 白名单单文件，window 34 + worker 13 = 47 subs；
#   目录整域 21 .html canvas 绘制面推迟不拉）
# - html/canvas/offscreen/canvas-context 15 源（2d.canvas.context.*.html 14 页
#   各 1 sub + 2d.getContext.options.any.js 双腿 2；chrome-567611695-crash.html
#   0 subs crash 页不拉；14 页页内 helper 仅 /html/canvas/resources/canvas-tests.js
#   在盘）。**防双计勘误（接线后定向腿实证）**：2d.canvas.context.*.html 14 键归
#   canvas 套件（run_canvas_cases 批七链 CANVAS_OFFSCREEN_SUBDIRS 主线程 .html
#   面先 claim——批七列根时语料不在盘零实际跑，本批拉取即为其供料，canvas 套件
#   腿 14 键全过实证）；本通道谓词目录门排除该 14 键，仅收 options 双腿（canvas
#   套件不跑 .any.js 变体）。
# - refresh/subresource.any.js 双腿 2 键 5 subs（.html/.window.js navigation 面
#   单页模型挂账不拉）
# - microtasks 7 源已在盘（25 脚本 11-22 拉取），classic worker 腿 3 键 3 subs
#   零新增拉取；-module 形 4 源腿级 Skip 分母外同形。
#
# pin 存在性核证（2026-11-29，三分记账法：jsdelivr 403/000 换 raw 复核双 host
# 一致）：上述 21 文件全部 200@pin 31597693。post-pin 漂移不拉：color.window
# 分母键源实为 color.window.js（200@pin）；canvas 根 crash 页 2 键 0 subs 不计
# 分不拉。createImageBitmap 首查 jsdelivr 单点 404 为限流扰动，raw+jsdelivr 双
# host 200 复核洗清（勘误在案）。
#
# 防跨套件重复计账（批六/批十八先例）：microtasks .html 计分页归 html-semantics
# 套件（scripting-1 根递归）skip 谓词目录门排除；import-attributes 源 window
# token 与 html-sem claim 面重叠（腿级 AnyJsLane::Window 与 worker variant 并存
# 无单腿放行机制）整目录挂账不列根、worker 键 3 subs 让渡；refresh .html/
# .window.js navigation 面挂账。
#
# runner 通道：HTML_SYNTAX_CORPUS_SUBDIRS 加收 5 根（microtasks / html/canvas /
# canvas-context / imagebitmap / refresh），skip 谓词加 3 门（防重 + 白名单防
# re-pin 补拉静默错跑，批四 worker 门先例）。
# 用法：bash tests/wpt-runner/scripts/goals/65-wptfyi-html-deep-leaves.sh（FORCE=1 强制重拉）
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=lib.sh
source "${SCRIPT_DIR}/lib.sh"

GOAL="wptfyi-html"
FAILED_FETCHES=0

# html/canvas 根直下（historical 双源 + color.window 源 + 1 sub .html 页）
fetch_raw "html/canvas/historical.any.js"
fetch_raw "html/canvas/historical.window.js"
fetch_raw "html/canvas/canvas-css-random.html"
fetch_raw "html/canvas/color.window.js"
# imagebitmap 白名单单文件（目录整域推迟，见头注释）+ 其 META script 合成期
# helper（./common.sub.js 相对路径——首版漏拉致双腿 tests:0 setup 抛，定向腿
# 实证后补）；/common/media.js 已在盘
fetch_raw "html/canvas/element/manual/imagebitmap/createImageBitmap-resolves-in-task.any.js"
fetch_raw "html/canvas/element/manual/imagebitmap/common.sub.js"
# canvas-context：14 页 + options 双腿源（crash 页 0 subs 不拉）
fetch_raw "html/canvas/offscreen/canvas-context/2d.canvas.context.arguments.missing.html"
fetch_raw "html/canvas/offscreen/canvas-context/2d.canvas.context.casesensitive.html"
fetch_raw "html/canvas/offscreen/canvas-context/2d.canvas.context.emptystring.html"
fetch_raw "html/canvas/offscreen/canvas-context/2d.canvas.context.exists.html"
fetch_raw "html/canvas/offscreen/canvas-context/2d.canvas.context.extraargs.cache.html"
fetch_raw "html/canvas/offscreen/canvas-context/2d.canvas.context.extraargs.create.html"
fetch_raw "html/canvas/offscreen/canvas-context/2d.canvas.context.invalid.args.html"
fetch_raw "html/canvas/offscreen/canvas-context/2d.canvas.context.prototype.html"
fetch_raw "html/canvas/offscreen/canvas-context/2d.canvas.context.shared.html"
fetch_raw "html/canvas/offscreen/canvas-context/2d.canvas.context.type.exists.html"
fetch_raw "html/canvas/offscreen/canvas-context/2d.canvas.context.type.extend.html"
fetch_raw "html/canvas/offscreen/canvas-context/2d.canvas.context.type.prototype.html"
fetch_raw "html/canvas/offscreen/canvas-context/2d.canvas.context.type.replace.html"
fetch_raw "html/canvas/offscreen/canvas-context/2d.canvas.context.unique.html"
fetch_raw "html/canvas/offscreen/canvas-context/2d.getContext.options.any.js"
# refresh：仅 subresource 双腿源（.html/.window.js navigation 面挂账不拉）
fetch_raw "html/browsers/browsing-the-web/navigating-across-documents/refresh/subresource.any.js"

if [[ "${FAILED_FETCHES}" -ne 0 ]]; then
  echo "${GOAL}: ${FAILED_FETCHES} fetch(es) failed" >&2
  exit 1
fi
echo "${GOAL}: deep leaves fetched"
