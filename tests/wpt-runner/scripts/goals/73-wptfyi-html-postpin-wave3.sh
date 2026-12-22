#!/usr/bin/env bash
# Goal: wptfyi-html（docs/goal/wptfyi-html.md）DC-2 批四十：post-pin 语料波第三波
# （刀k507）——html/syntax + html/interaction + html/webappapis + html/editing +
# html/obsolete 五池 runnable 缺文件整拉 @378208ebc4（与波二同 rev——12-22 weekly
# 快照 aligned rev 记账分母未换）。
#
# 波面勘形（k507，2026-12-22）：九池（browsers/webappapis/infrastructure/editing/
# interaction/syntax/links/meta/obsolete）git/trees（root tree sha 链自 rev commit
# 逐层解析，无 k506 首版误拉 master HEAD 之弊）× runnable 形过滤（-ref/-notref/
# -manual/.https/.worker/idlharness./resources/support/crashtests/bfcache 路径门）
# × 本地落盘 diff —— **46 文件**：html/syntax/parsing 21（adoption-agency
# repainting 7＋custom-element reparenting 3＋foster/template 4＋其余散叶）＋
# parsing-html-fragments 3＋parsing-xml-fragments 1＋html/interaction/focus
# processing-model 10（delegatesFocus/no-scroll 族＋focus fixup tentative）＋
# focusgroup/tentative 5（feed-navigation/feed-role-inference 2＋idl-reflection-v2
# ＋grid-grammar-conflicts）＋focus-management 1＋the-autofocus-attribute 1＋
# html/webappapis/events 2＋html/editing/editing-0 spelling custom-dictionary 1＋
# html/obsolete window-external 1。
#
# 不拉面（勘形内排除，零 fetch）：html/browsers 148 文件全部为 iframe/window.open/
# 多文档机器面（sandboxing 25、windows/* 53、overlapping-navigations 25、
# back-forward-cache 11、windowproxy-exotic 9、open-close/GC 11、print/manual 形）——
# runner 单文档 file:// 通道外（skip 谓词同源边界账，wpt.fyi 计分但本通道不可诚实
# 执行），不虚拉。history/the-history-interface 2 文件归 navigation goal 通道
# （60 脚本域），防跨 goal 重复计账不列。
#
# runner 通道改动（批四十 3 行，同提交）：语法通道 flat 扫描（read_dir 单层）新增
# html/syntax/parsing-xml-fragments、html/webappapis/events、html/editing/editing-0/
# spelling-and-grammar-checking/custom-dictionary 各 1 行——上游目录在树但扫描根
# 未列；其余波面目录均已在扫描清单（parsing/focus 各根/obsolete 归 infra 递归根）。
#
# rev 纪律：拉取与记账分母同 rev（378208ebc4，12-22 快照）；标记按该 rev 后缀与
# 波一/波二（69/72）并存零覆盖。GOAL_PULL_ANY_JS=1 开（同域 .window.js/.any.js
# companion 窗口腿）；图片资产无需（本波无 img 引用页）。
#
# 用法：bash tests/wpt-runner/scripts/goals/73-wptfyi-html-postpin-wave3.sh（FORCE=1 强制重拉）
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=lib.sh
source "${SCRIPT_DIR}/lib.sh"

# 波 rev 覆写：fetch_raw/fetch_dir_html/RAW_ROOT 全部按 378208ebc4 取材与写标记。
WPT_REV="378208ebc46feee452369329e2c06599f1d27ac8"
RAW_ROOT="https://raw.githubusercontent.com/web-platform-tests/wpt/${WPT_REV}"

GOAL="wptfyi-html"
export GOAL_PULL_ANY_JS=1

FAILED_FETCHES=0

# html/syntax 波面（语法通道既有 flat 扫描根 + 批四十 xml-fragments 加收）
fetch_dir_html "html/syntax/parsing"
fetch_dir_html "html/syntax/parsing-html-fragments"
fetch_dir_html "html/syntax/parsing-xml-fragments"

# html/interaction 波面（语法通道批三十八/六既有扫描根）
fetch_dir_html "html/interaction/focus/processing-model"
fetch_dir_html "html/interaction/focus/focusgroup/tentative"
fetch_dir_html "html/interaction/focus/focusgroup/tentative/grid-navigation"
fetch_dir_html "html/interaction/focus/focus-management"
fetch_dir_html "html/interaction/focus/the-autofocus-attribute"

# html/webappapis + html/editing + html/obsolete 波面（events/custom-dictionary
# 为批四十加收扫描根；obsolete 归 infra 通道递归根零配置改动）
fetch_dir_html "html/webappapis/events"
fetch_dir_html "html/editing/editing-0/spelling-and-grammar-checking/custom-dictionary"
fetch_dir_html "html/obsolete/requirements-for-implementations/other-elements-attributes-and-apis"

if [[ "${FAILED_FETCHES}" -gt 0 ]]; then
  echo "postpin-wave3 fetch: ${FAILED_FETCHES} 文件拉取失败（重跑幂等续拉）" >&2
  exit 1
fi
echo "postpin-wave3 fetch: 完成 @ WPT ${WPT_REV:0:9}"
