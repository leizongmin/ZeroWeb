#!/usr/bin/env bash
# Goal: wptfyi-html（docs/goal/wptfyi-html.md，五目标计划 03 号）DC-2 批三十六：
# html/canvas manual 池首接入——上游 html/canvas/{element,offscreen}/manual/ 已
# testharness 化（chrome stable CI 实跑在 den 且 94% 全过），fetch-canvas-subset.sh
# 头注「manual 交互面不在目标范围」是 testharness 化前的历史口径，本批按深挖
# 全量接入（reftest 形态文件仍由 canvas 套件 rel=match/-ref/-expected 门记 NotRun）。
#
# 拉取面：GOAL_FETCH_DEEP=1 深挖两 manual 根（.html/.js/.json/.svg 等扩展名分流
# 全量落盘；.worker.js 不设 opt-in——worker 变体归 canvas-worker 套件域，本批
# 零认领）＋跨域资产补拉 12 文件（/images/ 与 css-image-orientation support 的
# .png/.jpg——两根之外且扩展名分流不含，fetch_raw 逐文件补拉，假 Fail 防线）。
#
# 勘面（2026-12-08 git trees@pin 逐文件核证，den=5897dd7e32 chrome summary ∩
# 本地缺席 ∩ runner skip 形态已扣）：at-pin 计分面 **170 文件/1,906 子测试/
# chrome 全过 1,802（上界）**——element/manual 144F/1,782S/cp1,679（wide-gamut-
# canvas display-p3 族 11F/1,044S/cp972 大头＋drawing-images drawImage 矩阵
# 5F/284S/cp284＋imagebitmap 19F/281S/cp259＋draw-element-image 族 ~80F/114S）＋
# offscreen/manual 26F/124S/cp123；element/video 1F/1S 不在两根内不拉。
# post-pin 171F/634S/cp358 按批三十一 pin 纪律不拉（校准漂移列已含）。
# yield 预测腿（canvas 套件既有语料全量腿，HEAD=6b74688dd）：2,707 案/2,989 子
# 测试 Pass 2,216（74%）；drawing-images 既有面 27/37（73%）→ drawImage 矩阵族
# ~+200，p3 族 0~20%（sRGB-only canvas 面未知），合计预期 +385~770。
#
# runner 通道：testharness.rs CANVAS_TEST_SUBDIRS/CANVAS_OFFSCREEN_SUBDIRS 追加
# 17+9 manual 叶子目录（canvas 套件 flat read_dir 逐目录扫描——manual 子树逐叶
# 显式，与本脚本两根深挖同一清单契约）；reftest-format 门与 CANVAS_SKIP_FILES
# 不变。misc 分片 fetch 清单同步（分片语料隔离律）。
# 用法：bash tests/wpt-runner/scripts/goals/68-wptfyi-html-canvas-manual.sh
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=lib.sh
source "${SCRIPT_DIR}/lib.sh"

GOAL="wptfyi-html"
FAILED_FETCHES=0

# manual 两根（勘面缺口全部位于其子树内；leaf 目录清单见 testharness.rs 批三十六块）
DIRS=(
  "html/canvas/element/manual"
  "html/canvas/offscreen/manual"
)
export GOAL_FETCH_DEEP=1
goals_fetch_all

# 跨域资产补拉：manual 用例引用两根之外的图像资产（fetch_dir_deep 扩展名分流
# 不含 .png/.jpg，.images/ 与 css-image-orientation support 也不在两根内）——
# fetch_raw 逐文件补拉（扩展名无关，同 pin）；缺席即资产缺席假 Fail（刀231
# meta-color-scheme 族先例），12 文件 2026-12-08 逐键核证在 pin。
ASSETS=(
  "css/css-images/image-orientation/support/exif-orientation-3-lr.jpg"
  "css/css-images/image-orientation/support/exif-orientation-3-lr-pre-rotated.jpg"
  "css/css-images/image-orientation/support/exif-orientation-7-rl.jpg"
  "css/css-images/image-orientation/support/exif-orientation-8-llo.jpg"
  "images/black-rectangle.png"
  "images/green-100x100.png"
  "images/left-half-rectangle-50.png"
  "images/left-half-rectangle-50.svg"
  "images/pattern.png"
  "images/pattern.svg"
  "images/red-100x100.png"
  "images/threecolors.png"
)
for asset in "${ASSETS[@]}"; do
  fetch_raw "${asset}" || FAILED_FETCHES=$((FAILED_FETCHES + 1))
done
# manual canvas 页面引用两根之外的 runner helper：wait-for-canvas-paint.js（98
# 子测 ReferenceError waitForCanvasPaint）+ get-host-info.sub.js（跨源 imagebitmap）。
fetch_raw "html/canvas/resources/wait-for-canvas-paint.js" || FAILED_FETCHES=$((FAILED_FETCHES + 1))
fetch_raw "common/get-host-info.sub.js" || FAILED_FETCHES=$((FAILED_FETCHES + 1))
# 2026-12-30：draw-element-image/canvas-content-attribute-reflection.tentative.html
# 引用 /html/dom/original-harness.js、new-harness.js、reflection.js（mergeElements）；
# canvas manual 分片链此前不含这些跨域资产，整页 ReferenceError 假 Fail。
for support in \
  html/dom/original-harness.js \
  html/dom/new-harness.js \
  html/dom/reflection.js; do
  fetch_raw "${support}" || FAILED_FETCHES=$((FAILED_FETCHES + 1))
done

if [[ "${FAILED_FETCHES}" -ne 0 ]]; then
  echo "${GOAL}: ${FAILED_FETCHES} fetch(es) failed" >&2
  exit 1
fi
echo "${GOAL}: canvas manual pool fetched"
