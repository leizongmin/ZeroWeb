#!/usr/bin/env bash
# Goal: wptfyi-html（docs/goal/wptfyi-html.md）DC-2 批四十一：共享 helper 刷新波
# （刀k526）——html/dom 反射族两 helper 对齐 aligned rev 378208ebc4。
#
# 波面勘形（k526，2026-12-23）：chrome summary @378208ebc4 与本地腿逐文件对账，
# reflection-* 十页 chrome 子测试全面高于本地（10%±，净面 ~4.5k 子测试）——页面
# 与 elements-*.js 枚举文件多数同字节，根因在**共享 helper 漂移**：
# - html/dom/reflection.js：上游新增一行 `reflects("boolean", "inert", element)`
#   （每枚举元素 +1 子测试）。shim part17 HTMLElement IDL 表已含
#   `["inert",1,0,16]` 反射布尔——刷新即可转 Pass，无需引擎改动。
# - html/dom/elements-forms.js：setup_tree 增 shadowOptions 形参（attachShadow
#   options 默认 open）——reflection-forms 页 +39 子测试（本地 A/B 实测 8,271→8,310
#   全绿）。
#
# 刷新纪律（k526 A/B 同二进制双腿）：同文件 FORCE 重拉（fetch_raw 幂等跳过已
# 存在文件——刷新波必须 FORCE）；逐页 before/after 六桶对账（reflection-metadata
# 3,110→3,344、reflection-forms 8,271→8,310，P2F=0）。已勘形不刷新面：
# popover-utils.js（shadowIncludingActiveElement 断言路径本地零命中，F2P=0）、
# dir-shadow-utils.js（零变化）、constraints validator.js（files/DataTransfer
# 分支风险 > 2 子测试收益）——维持旧版。
#
# rev 纪律：与 69/72/73 波同 rev（378208ebc4）；仅触两 helper 文件，不重拉页面
# （勘形实证 reflection-* 页面同字节，整目录 fetch_dir_html 会引入无账漂移）。
#
# 用法：bash tests/wpt-runner/scripts/goals/74-wptfyi-html-helper-refresh.sh
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=lib.sh
source "${SCRIPT_DIR}/lib.sh"

# 波 rev 覆写：与 12-22 weekly 快照 aligned rev 同源。
WPT_REV="378208ebc46feee452369329e2c06599f1d27ac8"
RAW_ROOT="https://raw.githubusercontent.com/web-platform-tests/wpt/${WPT_REV}"

GOAL="wptfyi-html"
FAILED_FETCHES=0

# FORCE 必需：两 helper 本地已存在旧版（fetch_raw 对非空文件幂等跳过），
# 不 FORCE 则刷新波静默空跑。
FORCE=1 fetch_raw "html/dom/reflection.js"
FORCE=1 fetch_raw "html/dom/elements-forms.js"

if [[ "${FAILED_FETCHES}" -gt 0 ]]; then
  echo "helper 刷新波：${FAILED_FETCHES} 文件拉取失败" >&2
  exit 1
fi
echo "helper 刷新波完成：reflection.js + elements-forms.js @ 378208ebc4"
