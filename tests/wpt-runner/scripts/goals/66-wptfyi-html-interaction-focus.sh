#!/usr/bin/env bash
# Goal: wptfyi-html（docs/goal/wptfyi-html.md，五目标计划 03 号）DC-2 批三十四：
# html/interaction/focus 域非 tentative 计分面接入——批三十四候选笔（分母全域
# 差集三分类）第一落地批。
#
# 拉取面：GOAL_FETCH_DEEP=1 走 git trees 全树拉取（217 blob，4 次 API 调用；
# WEB_FEATURES.yml 6 个不匹配扩展名分流自然跳过）。tentative 域文件（focusgroup/
# 138 键 476 subs + focusreset 6 键 64 subs + 散点 3 键）**随树在盘但扫描根不列**
# ——spec 未定域（Open UI focusgroup 属性等）runner 引擎无实现，接入零分子价值
# ＝推迟挂账，re-pin 后想接随时可接（在盘备用）。support//resources/ helper 同树
# 拉取（autofocus resources/utils.js 25 脚本此前已拉单文件，幂等）。
#
# 分母（summary-chrome @pin 31597693 逐键）：域全分母 210 键 842 subs（chrome 全
# 过）——本批接非 tentative 计分面 ~62 键 ~274 subs（根直下 17 键 82 含
# composed.window 腿＋sequential 7 键 134＋the-autofocus-attribute 27 键 38＋
# processing-model 10 键 35＋focus-management 3 键 8＋document-level-focus-apis
# 2 键 5）；让渡 1 键＝sequential/focus-tabindex-default-value.html
# （HTML_INTERACTION_CASES DC-1 时代 testharness-html 套件既有账，
# run_html_interaction_cases 实证）；域内 .tentative.html 推迟挂账（@pin 树实证
# 2 键均在根直下：sequential-focus-navigation-starting-point /
# setSequentialFocusStartingPoint），谓词域限定前缀门排除（re-pin 新增同门防
# 静默错跑，批四 worker 门先例）。候选笔初记「focus-fixup-rule-disabled
# tentative」不在当前树——processing-model 现盘 10 blob 全非 tentative（8 页＋
# helper＋yml），以腿实跑对账。
#
# 防跨套件重复计账（learnings 2026-11-29 全根集核证流程）：grep 全 testharness*.
# rs 根集——html/interaction 零根覆盖（206 根差集实证）＝零 claim 冲突；唯一命中
# HTML_INTERACTION_CASES 单文件数组即上述让渡键。autofocus resources helper
# html-sem 25 脚本拉过但 html-sem 9 根不含 interaction＝.html 页无 claim。
#
# runner 通道：HTML_SYNTAX_CORPUS_SUBDIRS 加 6 根（根直下＋5 子目录；flat
# read_dir 非递归深层叶子显式列根）＋skip 谓词 2 门（让渡键＋域内 tentative）。
# 用法：bash tests/wpt-runner/scripts/goals/66-wptfyi-html-interaction-focus.sh（FORCE=1 强制重拉）
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=lib.sh
source "${SCRIPT_DIR}/lib.sh"

GOAL="wptfyi-html"
GOAL_FETCH_DEEP=1
DIRS=( "html/interaction/focus" )

goals_fetch_all

if [[ "${FAILED_FETCHES}" -gt 0 ]]; then
  echo "  ⚠ ${FAILED_FETCHES} 个文件拉取失败（瞬时错误不计入中止；重跑脚本幂等续拉）" >&2
fi

echo "${GOAL}: interaction focus fetched"
