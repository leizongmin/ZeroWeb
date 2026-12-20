#!/usr/bin/env bash
# Goal: wptfyi-html（docs/goal/wptfyi-html.md，五目标计划 03 号）DC-2 批三十五：
# html/semantics 九根冻结缺口解冻（thaw）——2026-10-15 M1 首拉走浅递归
#（fetch_dir_html depth-1 + 幂等快路径），the-input-element 等目录的文件从未整批
# 落盘且此后被「目录已含 .html 即跳过」快路径固化缺席（25 脚本 ③b 同型坑的域级
# 大面版）。pin 31597693 树上可拉而本地未落盘 505 文件（404 .html + 71 .htm +
# 17 .js 支撑 + 9 .headers + 2 .css + 1 .txt + 1 .xhtml；2026-12-08 git trees
# 逐文件核证）。
#
# 计分面（2026-12-08 逐键勘面，den = 5897dd7e32 chrome summary ∩ 本地缺席 ∩
# pin 在树，已扣 -manual/-ref/-notref/.https/idlharness/worker/sharedworker
# 形态与 resources/support 排除域）：174 文件 / 2,156 子测试 / chrome 全过
# 1,971（上界）——forms 137F/1,981S（the-input-element 冻结缺口 113F/1,781S
# cp1,599 主项：type-change-state 380、type-change-state-weekmonth 82、
# cloning-steps 68、input-valueasnumber 66、show-picker-* 等）、document-metadata
# 6F/138S、embedded-content 31F/37S（the-video/the-audio 小额）。形态 168 .html
# + 4 .window.js（深挖默认臂落盘，runner any_js_window 通道既有）+ 1 .htm +
# 1 .xhtml（后两形态套件 is_html 仅认 .html 后缀，6 子测试让账另列）。
#
# 不拉面（pin 纪律，批三十一先例）：post-pin 上游新增 241 文件 / 1,189 子测试 /
# chrome 过 797（command-and-commandfor、textfieldselection 变体页、
# the-rangegroup-element、permission-element install 族、json-module
# sharedworker 形态等——10-15 pin 之后上游新增）不在本批可回收面，DC-3 校准
# 口径 3,705 项 post-pin 漂移列已含此形。worker/sharedworker 不拉
#（GOAL_PULL_WORKER_JS 不设，runner 单文档通道外）。media-elements/、
# the-iframe-element/、the-template-element/ 排除域文件随树落盘但 runner skip
# 规则零执行记账（25 脚本头注释「②段递归带落盘 + skip 兜底」同款）。
#
# 机制：摘九根拉取完成标记（fetch_dir_deep 标记在即跳过深挖）后
# GOAL_FETCH_DEEP=1 深挖重列 pin 树全量清单，fetch_raw 按「已在即跳过」语义
# 只补缺席 ⇒ 恰等「缺啥补啥」回填，不在文件零下载。FORCE 不开（fetch_raw 的
# FORCE 语义是全量重下，非本批所需）。失败续拉：重跑本脚本即可——每次运行先
# 摘标记，与 25 浅拉互写同名标记的交错自愈（25 补写标记不阻断本脚本重列）。
# runner 通道零改动：九根递归扫描与 .window.js/.any.js 通道
#（testharness_html_semantics.rs HTML_SEMANTICS_TEST_SUBDIRS / is_window_js）
# 既有，语料落盘即入扫。
# 用法：bash tests/wpt-runner/scripts/goals/67-wptfyi-html-semantics-thaw.sh
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=lib.sh
source "${SCRIPT_DIR}/lib.sh"

GOAL="wptfyi-html"
FAILED_FETCHES=0
export GOAL_PULL_ANY_JS=1
export GOAL_PULL_TXT=1

# 解冻域 = 25 脚本 ② 段九根（同清单——冻结缺口经勘面全部位于九根内；
# popovers/permission-element/selectors 等补簇归 syntax 通道批六认领，不在列）。
THAW_DIRS=(
  "html/semantics/forms"
  "html/semantics/embedded-content"
  "html/semantics/document-metadata"
  "html/semantics/grouping-content"
  "html/semantics/text-level-semantics"
  "html/semantics/tabular-data"
  "html/semantics/interactive-elements"
  "html/semantics/scripting-1"
  "html/semantics/links"
)

# 摘九根标记（fetch_dir_deep 与 fetch_dir_html 共用同一标记文件名；语义见头注释）。
for dir in "${THAW_DIRS[@]}"; do
  rm -f "${WPT_DATA}/${dir}/.goal-fetched-${WPT_REV}"
done

DIRS=("${THAW_DIRS[@]}")
export GOAL_FETCH_DEEP=1
goals_fetch_all

if [[ "${FAILED_FETCHES}" -ne 0 ]]; then
  echo "${GOAL}: ${FAILED_FETCHES} fetch(es) failed" >&2
  exit 1
fi
echo "${GOAL}: semantics nine-root thaw complete"
