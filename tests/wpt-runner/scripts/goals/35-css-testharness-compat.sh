#!/usr/bin/env bash
# Goal: css-testharness-compat（编号 35——推进顺序见同目录 README.md）
# 解锁 css/* 目录 testharness 面（coverage-2026-10-27 对账：css topdir
# 195,173 子测试 / 89 目录，覆盖 0——与 css-variables 病态案无关，主体是
# testharness 形态语料未导入；本地 wpt-data/css/ 各目录只有 reftest 清单
# 文件，渲染账归 rendering-compat 不在本 coverage 口径）。
#
# 本脚本预置 M0 试点两目录：css/css-values（10,364 子测试 / 519 文件，值
# 与单位语义——贴近引擎 css 值解析强项）+ css/selectors（6,229 / 833，选择
# 器匹配 API 面）。试点产出「通道 → 基线 → 分簇」模板后再按 top15 顺序
# 扩面（里程碑见契约 docs/goal/archive/css-testharness-compat.md）。
#
# runner 通道已落地（M0）：子命令 `testharness-css-values` / `testharness-selectors`
# （tests/wpt-runner/src/testharness_css_corpus.rs），运行面按内容规则筛减
# （`css_testharness_case_skipped`：manual / crash / 病态内存案名 / .https /
# helper 资产目录 / 非 testharness reftest 页；k38354 起 iframe 依赖面解锁入账）
# ——本脚本拉取面
# 与 runner 谓词两侧同源防漂移（html-semantics 先例）。全量跑走 Makefile 分片
# 通道 `make testharness-css-values` / `make testharness-selectors` /
# `make testharness-css-variables`（每案独立进程，run-css-testharness-corpus.sh）；
# 定向走 -one + FILTER。
# 内存治理（M1）已收口：单进程 RSS 无线性累积（归因实验否证立项前提，
# 8.8GB 实为病态案 4.9GB 抬升笼水位的平摊误读，见 goal evidence
# 2026-10-30-m1-rss-attribution.md）；病态案由 runner 谓词名级排除（M2 起
# `variable-exponential-blowup.html` 与 `*-crash.html` 同单点），css-variables
# 解禁进 CI coverage misc 分片（M2 / DC-3）。
# 注意 css/css-variables 本地数据源：fetch-wpt-data 精选仓（v1.10）只含 reftest
# 口径子集（harness 形态 59 页），上游 pin 全量 harness 面（250 文件）须本脚本
# GOAL_FETCH_DEEP 深挖补拉（FORCE=1 首次补拉——目录已含 .html 会走幂等快路径）。
# 用法：bash tests/wpt-runner/scripts/goals/35-css-testharness-compat.sh
# （FORCE=1 强制重拉；GITHUB_TOKEN 认证列目录）
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=lib.sh
source "${SCRIPT_DIR}/lib.sh"

# css 语料锁升级（wptfyi-css k335）：3159769338（2026-08-12）→ 92cf24df3e
# （2026-12-04，coverage-2026-12-05 对账的 aligned revision）。上游 css 四个月
# 漂移 +3,576 文件（grid +532/gaps +415/overflow +407/borders +276 等），周跑
# 分母（wptfyi aligned）随上游前移，本地语料滞留旧 pin＝未覆盖子测试虚高。
# 同 38 号先例：lib.sh 取数变量均为调用时引用，脚本内覆盖即生效，不改共享
# lib.sh、不影响其他 goal。新鲜 checkout 全量首拉天然带新 pin；本地存量目录
# 补差走 41 号脚本 hash 级 sync（一期批次目录已并入其 DIRS）。
WPT_REV="378208ebc46feee452369329e2c06599f1d27ac8"
RAW_ROOT="https://raw.githubusercontent.com/web-platform-tests/wpt/${WPT_REV}"

GOAL="css-testharness-compat"
GOAL_FETCH_DEEP=1
DIRS=(
  "css/css-values"
  "css/selectors"
  # M2 解禁（css-testharness-compat DC-3）：病态案 runner 谓词排除后
  # css-variables harness 面入账。数据双源——fetch-wpt-data 精选仓的 reftest
  # 子集 + 本脚本深挖的上游全量（首次须 FORCE=1 补拉缺失 harness 页）。
  "css/css-variables"
  # M3 扩面首批（top15 分母目录过 M0 模板）：css-color（12,714 子测试 /
  # getComputedStyle 颜色序列化）+ css-align（5,311 / box alignment）+
  # css-sizing（6,258 / sizing 属性）。三目录均须 FORCE=1 首拉（精选仓已含
  # .html 会走深挖幂等快路径，css-variables M2 先例）。
  "css/css-color"
  "css/css-align"
  "css/css-sizing"
  # M3 扩面批次 2（top15 分母目录过 M0 模板）：css-typed-om（13,445 子测试 /
  # CSS Typed OM API 面）+ css-fonts（8,665 / @font-face 匹配）+ css-shapes
  # （7,527 / shape-outside）。typed-om 与 shapes 本地原为空目录（深挖全量
  # 首拉），fonts 精选仓已含 476 页（深挖幂等快路径会漏——首拉后如需补差
  # 按 blob hash 定向，FORCE=1 会连带 1,650 个字体资产全量重拉，不划算）。
  "css/css-typed-om"
  "css/css-fonts"
  "css/css-shapes"
  # M3 扩面批次 3（top15 分母目录过 M0 模板）：css-anchor-position（13,657
  # 子测试 / anchor positioning API 面）+ css-masking（6,399 / mask 与
  # clip-path 断言）+ css-backgrounds（6,223 / background/border 解析序列
  # 化）。anchor-position 与 masking 本地为空目录（深挖全量首拉）；
  # backgrounds 精选仓已含存量页（幂等快路径会漏差——补差口径同 fonts，
  # 按 pin 树清单 blob hash 定向，不 FORCE 全量重拉）。
  "css/css-anchor-position"
  "css/css-masking"
  "css/css-backgrounds"
  # M3 扩面批次 4：css-transforms（5,516 子测试 / transform 解析序列化）+
  # motion（4,959 / offset-* 运动路径——上游目录名 css/motion 无 css- 前缀，
  # runner 扫描根同名单点）。两目录均深挖全量首拉（本地原为空/精选仓子集
  # ——transforms 若已含顶层 .html 会走幂等快路径，补差口径同 fonts）。
  "css/css-transforms"
  "css/motion"
  # M3 扩面批次 5（top15 收尾，重量级语料独立轮次）：css-grid（15,841 子
  # 测试 / grid 布局属性断言，上游 3,359 html）+ css-text（5,714 / text
  # 排版属性断言，2,811 html）。两目录精选仓大概率已含 reftest 口径存量页
  # ——幂等快路径会漏差，首拉后按 pin 树清单 blob hash 定向补差（不 FORCE
  # 全量重拉，fonts/backgrounds/transforms 先例）。
  "css/css-grid"
  "css/css-text"
  # css 面共享 helper 目录（/css/support/parsing-testcommon.js 等——runner
  # script fetcher 按绝对路径解析到 wpt-data/css/support；selectors focus-visible
  # 解析族 32 子测试依赖。css-testharness-compat M0 试点实测补拉）。
  "css/support"
)

# CI coverage 分片定向（css-testharness-compat M4）：CSS_FETCH_ONLY 空格分隔
# 的 DIRS 白名单，只拉子集（weekly css-face 三分片按语料体量均分，~2 万文件
# 顺序拉取单 job 装不下 150min 预算；本地 rally 轮不设则全量，行为不变）。
if [[ -n "${CSS_FETCH_ONLY:-}" ]]; then
  want=" ${CSS_FETCH_ONLY} "
  FILTERED=()
  for d in "${DIRS[@]}"; do
    if [[ $want == *" $d "* ]]; then
      FILTERED+=("$d")
    fi
  done
  echo "CSS_FETCH_ONLY 过滤：${#FILTERED[@]}/${#DIRS[@]} 目录（${CSS_FETCH_ONLY}）"
  DIRS=("${FILTERED[@]}")
fi

goals_fetch_all

# 根级 support 单文件定向补拉（不入 DIRS——上游根 resources/ 目录体量大，按需
# 点拉）：css-align/css-sizing 等目录 200+ 页 testharness 用 data-* 布局断言库
# check-layout-th.js（自包含，仅依赖 testharness.js）。M3 基线分簇实证缺它 →
# 页脚报 checkLayout undefined（css-sizing 29 子测直接报错 + 挂起超时簇）。
# testdriver*.js 不在此列：runner 装配层对 testdriver script 标签置空注入
# （testharness.rs 装配管道），本地无需落盘。
fetch_raw "resources/check-layout-th.js" \
  || echo "  ⚠ resources/check-layout-th.js 拉取失败（重跑脚本幂等续拉）" >&2
# 2026-12-30：CSS testharness 跨目录共享 helper 与 idlharness 资产（CI 分片
# 新鲜语料缺失导致 createDiv/addStyle/addDiv、scroll helper、getVideoURI、
# idl_test 等成批假 Fail；本地因其他 goal 已拉不暴露）。全部幂等补拉。
# 2026-12-30 复核（run 52695979128 产物逐用例解析 script src）：本分片面（css-face-a/b、
# selectors）真实缺的是 css-transforms 的 transitions helper（waitForAnimationFrames）、
# css-values 的 matchmedia-utils、css-anchor-position 的 cq-testcommon/popover-utils、
# selectors 的 autofocus utils；common/gc、get-host-info、accesskey 改走引导脚本
# （fetch-html-testharness-subset.sh），computed-testcommon 已由 css/support 目录覆盖。
for css_support in \
  "web-animations/testcommon.js" \
  "dom/events/scrolling/scroll_support.js" \
  "common/media.js" \
  "common/utils.js" \
  "html/resources/common.js" \
  "common/subset-tests-by-key.js" \
  "css/css-transitions/support/helper.js" \
  "css/mediaqueries/resources/matchmedia-utils.js" \
  "css/css-conditional/container-queries/support/cq-testcommon.js" \
  "html/semantics/popovers/resources/popover-utils.js" \
  "html/interaction/focus/the-autofocus-attribute/resources/utils.js"; do
  fetch_raw "${css_support}" || echo "  ⚠ ${css_support} 拉取失败（重跑续拉）" >&2
done
goals_fetch_idlharness \
  css-anchor-position css-animations css-animations-2 css-animation-worklet \
  css-cascade css-cascade-6 css-color-5 css-conditional css-conditional-5 \
  css-contain css-counter-styles css-font-loading css-fonts css-fonts-5 \
  css-highlight-api css-images-4 css-layout-api css-masking css-mixins css-nav \
  css-nesting css-paint-api css-parser-api css-properties-values-api css-pseudo \
  css-regions css-scroll-snap-2 css-shadow css-sizing-4 css-transitions \
  css-transitions-2 css-typed-om css-viewport css-view-transitions \
  cssom cssom-view dom html SVG pointerevents web-animations

goals_inventory
goals_next_steps "${GOAL}"
