#!/usr/bin/env bash
# Goal: wptfyi-html（docs/goal/wptfyi-html.md）DC-2 批三十八：html/interaction/
# focus 域 post-pin 语料补拉——focusreset 域（批三十八扫描根解锁，刀k480）。
#
# 背景与 rev 纪律（69 脚本同款）：66 脚本 GOAL_FETCH_DEEP=1 按 pin 31597693
# 全树拉取 html/interaction/focus 时 focusreset 域尚未在树（post-pin 新增叶，
# Open UI focus reset 提案测试）；按 pin 列目录 404。本脚本按 weekly 12-15
# 快照 aligned run rev **c154e12b61** 补拉（69 波次同 rev，标记互不覆盖：
# .goal-fetched-<rev> 后缀与 pin rev 通道并存）。
#
# 波面：focusreset 6 页 64 subs（Chrome den 全过；12-18 快照 html/interaction
# 组 den 850/zw 75 缺口构成之一）＋support/ helper 子树。focusreset-iframe 页
# 落 iframe 内容门剔除（runner 多 frame 管道外，五页 + support 2 助资产入账）。
#
# runner 通道零改动：focusreset 根由批三十八加列 HTML_SYNTAX_CORPUS_SUBDIRS
# （flat read_dir 非递归，本域无深层叶子）；support/ 不落扫描面（helper 目录门）。
# suite 侧接线：Makefile fetch-wpt-html-interaction-focusreset →
# testharness-html-syntax 依赖链 + ci-shards.yml syntax-dom fetch 追加
#（66 目标既有链路同款）。
# 用法：bash tests/wpt-runner/scripts/goals/71-wptfyi-html-interaction-focusreset.sh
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

RESET_DIRS=(
  "html/interaction/focus/focusreset"
)

echo "focusreset fetch: ${#RESET_DIRS[@]} dirs @ WPT ${WPT_REV:0:9}"
for dir in "${RESET_DIRS[@]}"; do
  fetch_dir_html "${dir}" || FAILED_FETCHES=$((FAILED_FETCHES + 1))
done

if [[ "${FAILED_FETCHES}" -ne 0 ]]; then
  echo "FOCUSRESET FAILED_FETCHES=${FAILED_FETCHES}（失败目录无标记，重跑续拉）" >&2
  exit 1
fi
echo "focusreset ready (${#RESET_DIRS[@]} dirs, WPT ${WPT_REV:0:9})"
