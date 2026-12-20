#!/usr/bin/env bash
# Goal: wptfyi-html（docs/goal/wptfyi-html.md）DC-2 批三十七：html/editing
# UNCLAIMED 面通道扩张语料拉取（刀k421）。
#
# 面（k420 缺口勘形 survey1.json by_claim UNCLAIMED 37F/217S 四域收敛）：
# activation 3F/6S＋editing-0 六叶 47F/200S（autocapitalization 8／autocorrection 9／
# contenteditable 36／designmode 11／spelling 9＋0 子测试 spelling-markers-001..010
# reftest 形态／writing-suggestions 80）＋focus 两叶 7F/10S＋the-hidden-attribute
# 25F/48S（hidden-idl 17／hidden-ua-stylesheet 8／beforematch 族 ~20／零子测试
# hidden-1a..1g／hidden-until-found-00x reftest 形态）。
#
# rev 纪律：域内文件除 focus-management 外全 @pin 31597693 在树（API 200 探针
# 实证——pre-pin 老域，非 k419/k420 post-pin 波形），按默认 pin rev 拉取，
# 标记走 pin 通道与既有 goal 脚本同族。**focus-management 勘形修正**（fetch
# 首轮 404 实证）：post-pin 新增叶——pin rev html/editing/focus 下仅
# sequential-focus 一目录，12-08 cache rev 5897dd7e32 起 6 文件在树（summary
# 分母六键全对上：active-element/focus-blur/focus-on-all-elements/
# focused-area-removal/focusing-disconnected-noop/focusing-focused-noop）。
# 按 69 脚本波次纪律（post-pin 文件与 weekly 快照 aligned run rev 同源取材，
# 记账分母不漂）单独 @c154e12b61 拉取：WPT_REV/RAW_ROOT 临时覆写，标记按该
# rev 后缀与 pin 通道并存互不覆盖。69 波次未认领此叶（防双计已核）。另四件
# post-pin 散文件同按波 rev 逐键拉取（POSTPIN_FILES——activation 1＋contenteditable
# 2＋spelling 1，pin rev 404 / @c154e12b61 200 双向核过）。
# 零子测试 reftest 形态文件照拉（分母 0 键诚实记账；runner 无 testharness.js
# 引用门整案跳过）。
#
# runner 侧（同提交配套）：扫描根 = HTML_SYNTAX_CORPUS_SUBDIRS 批三十七十根
# （flat read_dir 非递归——深层叶子显式列根，批三十四同形）；writing-suggestions
# 80S 面配套 writingSuggestions 反射引擎刀（js_dom_shim part04 getter 专臂＋
# part05 set trap 专臂/has 白名单＋part266 常驻钉）。
#
# 防跨套件重复计账：html/editing/dnd 归 DND_CORPUS_SUBDIRS 既有账不拉不扫；
# editing/ 顶层树归 editing-compat goal（33 脚本）异树零重叠；本域此前全源码
# 根集零命中＝零 claim 冲突（learnings 2026-11-29 前缀匹配流程）。
#
# suite 侧接线：Makefile fetch-wpt-html-editing → testharness-html-syntax 依赖 +
# ci-shards.yml syntax-dom 分片 fetch 追加。
# 用法：bash tests/wpt-runner/scripts/goals/70-wptfyi-html-editing-channel.sh
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=lib.sh
source "${SCRIPT_DIR}/lib.sh"

GOAL="wptfyi-html"

FAILED_FETCHES=0

EDITING_DIRS=(
  "html/editing/activation"
  "html/editing/editing-0/autocapitalization"
  "html/editing/editing-0/autocorrection"
  "html/editing/editing-0/contenteditable"
  "html/editing/editing-0/making-entire-documents-editable-the-designmode-idl-attribute"
  "html/editing/editing-0/spelling-and-grammar-checking"
  "html/editing/editing-0/writing-suggestions"
  "html/editing/focus/focus-management"
  "html/editing/focus/sequential-focus-navigation-and-the-tabindex-attribute"
  "html/editing/the-hidden-attribute"
)

echo "editing channel fetch: ${#EDITING_DIRS[@]} dirs @ WPT ${WPT_REV:0:9}"
for dir in "${EDITING_DIRS[@]}"; do
  if [[ "${dir}" == "html/editing/focus/focus-management" ]]; then
    # post-pin 新增叶：按波次 rev 覆写拉取（69 脚本纪律，见头注释勘形修正）
    _rev_saved="${WPT_REV}" _root_saved="${RAW_ROOT}"
    WPT_REV="c154e12b61df783fb65da501f1b414c4a35db3bb"
    RAW_ROOT="https://raw.githubusercontent.com/web-platform-tests/wpt/${WPT_REV}"
    fetch_dir_html "${dir}"
    WPT_REV="${_rev_saved}"
    RAW_ROOT="${_root_saved}"
  else
    fetch_dir_html "${dir}"
  fi
done

# post-pin 散文件（summary 分母在键、pin rev 404 实证——12-08 起新增四件，
# 逐键核过 @c154e12b61 200）。fetch_raw 走 WPT_REV 全局——同上覆写取材。
POSTPIN_FILES=(
  "html/editing/activation/click-bail-on-disabled.html"
  "html/editing/editing-0/contenteditable/contenteditable-caret-rendering.html"
  "html/editing/editing-0/contenteditable/contenteditable-caret-stops-rendering-when-attribute-removed.html"
  "html/editing/editing-0/spelling-and-grammar-checking/spellcheck-default-behavior.html"
)
for rel in "${POSTPIN_FILES[@]}"; do
  _rev_saved="${WPT_REV}" _root_saved="${RAW_ROOT}"
  WPT_REV="c154e12b61df783fb65da501f1b414c4a35db3bb"
  RAW_ROOT="https://raw.githubusercontent.com/web-platform-tests/wpt/${WPT_REV}"
  if ! fetch_raw "${rel}"; then
    FAILED_FETCHES=$((FAILED_FETCHES + 1))
  fi
  WPT_REV="${_rev_saved}"
  RAW_ROOT="${_root_saved}"
done

if [[ "${FAILED_FETCHES}" -ne 0 ]]; then
  echo "EDITING FAILED_FETCHES=${FAILED_FETCHES}（失败目录无标记，重跑续拉）" >&2
  exit 1
fi
echo "editing channel ready (${#EDITING_DIRS[@]} dirs, WPT ${WPT_REV:0:9})"
