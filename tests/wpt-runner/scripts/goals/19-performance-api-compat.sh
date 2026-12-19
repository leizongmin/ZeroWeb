#!/usr/bin/env bash
# Goal: performance-api-compat（编号 19——推进顺序见同目录 README.md）
# 资源/导航/事件时序扩面（10-timing 已圈 hr-time/timeline/user-timing/WAAPI，
# 本 goal 圈 performance-api 四件套）
# M1 资产预置：fetch performance-api 子集；基线运行（runner 通道 + Makefile target + skip
# 规则）= 各 goal M1 rally 轮落地，契约见 docs/goal/archive/performance-api-compat.md DC-1。
# 注意：resource/navigation-timing 需要 host 侧资源装载与导航生命周期数据管道——
# M1 盘点甄别可执行子集，缺面部分如实挂账（分母口径注记）。
# 用法：bash tests/wpt-runner/scripts/goals/19-performance-api-compat.sh（FORCE=1 强制重拉）
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=lib.sh
source "${SCRIPT_DIR}/lib.sh"

GOAL="performance-api-compat"
# WPT 无 performance-api 顶层目录（M1 实测：pin 315976933 顶层 295 目录无此名，
# curl 列目录 404）——wpt.fyi 的 performance-api 标签对应下列五个独立顶层套件，
# 与契约文档 Mission「四件套」一一对应（server-timing 为 wptfyi-network DC-3
# 导入腿追加）。
DIRS=(
  "resource-timing"
  "navigation-timing"
  "event-timing"
  "longtask-timing"
  # wptfyi-network DC-3 导入腿：Server-Timing 响应头 → PerformanceServerTiming
  # 条目面（含页面级 .sub.headers sidecar 与 sw.js 支持文件）。parsing/ 二级子目录
  # （header-parsing 页 85 段 `resources/parsing/${i}.js` 动态脚本）超 fetch_dir_html
  # 一层递归深，显式列入。
  "server-timing"
  "server-timing/resources/parsing"
  # 四件套共享的 entry-type 注册表支持页（resource-timing 等用例引用其
  # /timing-entrytypes-registry/resources 支持文件）。
  "timing-entrytypes-registry"
)

GOAL_PULL_ANY_JS=1
GOAL_PULL_IMAGES=1
goals_fetch_all
# 跨域 /common 依赖（cross_origin 等页 `<script src="/common/performance-timeline-utils.js">`
# delayedLoadListener/test_entries helper——page-state 27 单文件补拉先例）。
fetch_raw "common/performance-timeline-utils.js" || FAILED_FETCHES=$((FAILED_FETCHES + 1))
fetch_raw "navigation-timing/idlharness.window.js" || FAILED_FETCHES=$((FAILED_FETCHES + 1))
fetch_raw "resource-timing/idlharness.any.js" || FAILED_FETCHES=$((FAILED_FETCHES + 1))
fetch_raw "server-timing/idlharness.https.any.js" || FAILED_FETCHES=$((FAILED_FETCHES + 1))
goals_fetch_idlharness navigation-timing resource-timing server-timing performance-timeline hr-time dom html
goals_inventory
goals_next_steps "${GOAL}"
