#!/usr/bin/env bash
# Goal: net-api-compat（编号 20——推进顺序见同目录 README.md）
# 主攻切片（WebSocket 二期挂账）
# M1 资产预置：fetch xhr url mimesniff streams eventsource 子集；基线运行（runner 通道 + Makefile target + skip
# 规则）= 各 goal M1 rally 轮落地，契约见 docs/goal/archive/net-api-compat.md DC-1。
# 用法：bash tests/wpt-runner/scripts/goals/20-net-api-compat.sh（FORCE=1 强制重拉）
#
# **拉取面（2026-09-28 M1 rally 轮定稿，照 fetch-dom-subset.sh SUBDIRS 先例显式列目录）**：
# 逐 corpus 对准 M2/M3 语义簇 + 自包含面；`.any.js` window 变体拉取（GOAL_PULL_ANY_JS=1，
# lib.sh opt-in——streams/ 以 .any.js 为唯一形态）。resources/ 目录只拉 helper .js（运行面
# skip 规则排除，双保险）。
#
# **显式不拉（记账，重入条件见括号）**：
# - fetch/api/redirect|urls|scheme（wptserve .py 端点重依赖——runner fixture 通道扩展后；
#   cors 域 M4-S23 起拉取——preflight cache/OPTIONS 三前置已落）
# - fetch/api/policies：DC-3 全量对账 C 腿（刀dc3-c1，2026-12-13）起拉取——Referrer-Policy/
#   CSP sidecar 转注入 + absolute_helpers executor 载荷通道落地；余
#   fetch/api/metadata|cross-origin-resource-policy|local-network-access|security（策略/
#   头面——security-hardening goal 域）
# - fetch/http-cache|stale-while-revalidate|content-encoding|connection-pool|range|nosniff|orb|corb
#   （HTTP 栈本体/内容编码/ORB 读取算法——goal 排除「HTTP 栈本身」；nosniff 策略面归 security）
# - fetch/compression-dictionary|fetch-later（新 API + 服务器基建，二期评估）
# - fetch|streams|xhr 等域 crashtests/（崩溃回归面，非语义簇）
# - streams/transferable（postMessage transfer 面——runner 无跨窗/worker 结构化克隆管道）
# - mimesniff/sniffing（字节嗅探 .py 支持面——M3 重评估）
# - eventsource/dedicated-worker（worker 面）
# - websockets/handshake|create-*（wptserve websocket handler 的服务端行为面——
#   runner 内嵌 WS fixture 端点承接 echo/echo-raw 等语义端点，服务端握手变体面
#   按甄别结果记账）
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=lib.sh
source "${SCRIPT_DIR}/lib.sh"

GOAL="net-api-compat"
GOAL_PULL_ANY_JS=1
# M2-S3c（2026-10-29）：拉非 .py 静态资源 .txt——fetch/api/resources top.txt /
# cors-top.txt（.headers sidecar 已在）/ empty.txt（abort/general 载体）。
# 此前 resources/ 只落 helper .js + .headers sidecar（过滤器无 .txt），top.txt
# 缺失致 9 文件 73F 引用面「Failed to fetch」/404。
GOAL_PULL_TXT=1
DIRS=(
  # ── fetch：M2 主簇（Headers/Request/Response/Body/fetch 方法语义/abort/credentials）+ 自包含面 ──
  "fetch/api/headers"
  "fetch/api/request"
  "fetch/api/response"
  "fetch/api/body"
  "fetch/api/basic"
  "fetch/api/abort"
  "fetch/api/credentials"
  "fetch/api/resources"
  "fetch/api/cors"
  "fetch/api/cors/resources"
  # ── fetch/api/redirect：net-api-compat-v3 M1b（redirect.py per-token stash
  #    fixture 落地后导入；.h2. 形态案 runner 无 HTTP/2 skip 规则排除）──
  "fetch/api/redirect"
  # ── fetch/api/policies：DC-3 全量对账 C 腿（刀dc3-c1，2026-12-13）——4 referrer
  #    窗面页（Referrer-Policy sidecar meta 转注入）+ csp-blocked（CSP sidecar
  #    转注入）；worker wrapper 5 页 net-api worker 执行面源筛排除、SW 注册页 4 页
  #    net_api_case_skipped 筛减记账──
  "fetch/api/policies"
  "fetch/data-urls"
  "fetch/data-urls/resources"
  "fetch/content-type"
  "fetch/content-length"
  "fetch/h1-parsing"
  "fetch/images"
  "fetch/redirects"
  # ── xhr：状态机 + 事件序 + FormData（M3 主簇）──
  "xhr"
  "xhr/formdata"
  "xhr/resources"
  # ── url：URL/URLSearchParams 边缘语义（P1a 已落面修齐对象）──
  "url"
  "url/resources"
  # ── mimesniff：MIME 解析对齐 WHATWG 规则（sniffing 字节嗅探面记账不拉）──
  "mimesniff/mime-types"
  "mimesniff/mime-types/resources"
  # ── streams：Readable/Writable/Transform 底座（M4；transferable 记账不拉）──
  "streams"
  "streams/piping"
  "streams/readable-byte-streams"
  "streams/readable-streams"
  "streams/transform-streams"
  "streams/writable-streams"
  "streams/resources"
  # ── eventsource：SSE 解析/重连语义（M3；dedicated-worker 记账不拉）──
  "eventsource"
  "eventsource/resources"
  # ── websockets：P6 二期切片（M5；重入条件 2026-10-13 兑现——zero-web 流落 WS
  #    页面 API + zero-net 底座；runner 侧需内嵌 WS fixture 端点承接 wptserve
  #    websocket handler 面，handshake/* 服务端行为面按甄别结果记账）──
  "websockets"
  "websockets/resources"
  # ── websockets/interfaces：net-api-compat-v3 M2（DC-3 主增量——纯客户端 WS API
  #    语义面 74 案，连接面 /、/echo、/empty-message、/handshake_sleep_2 既有 +
  #    /echo_raw、/sleep_10_v13 两条 ws_fixture 新端点；wss 常数引用落未走分支）──
  "websockets/interfaces"
)

# M5-S8：formdata image submitter 坐标腿 fixture（上游原件——期望值 23/46 的几何
# 标定源 200×200 svg + 1x1 png；wpt-data 不跟踪，经本脚本随语料续拉）。
fetch_raw "images/100px-green-rect.svg" || FAILED_FETCHES=$((FAILED_FETCHES + 1))
fetch_raw "media/1x1-green.png" || FAILED_FETCHES=$((FAILED_FETCHES + 1))

# M2-S3c（2026-10-29）：fetch/api/resources 静态 .txt 三件——top.txt（9 文件
# 73F 引用面：mode-same-origin/integrity/cors-filtering/cookies 族 +
# response-consume）与 cors-top.txt（cors-expose-star 载体，.headers sidecar
# 已在）+ empty.txt（abort/general 载体）。显式列文件免目录列举（resources/
# 含 .html 即被 goals_fetch_all 短路，.txt 靠 DIRS 递归拉不到；GitHub API
# 限流面下 jsdelivr 直拉最稳）。
fetch_raw "fetch/api/resources/top.txt" || FAILED_FETCHES=$((FAILED_FETCHES + 1))
fetch_raw "fetch/api/resources/cors-top.txt" || FAILED_FETCHES=$((FAILED_FETCHES + 1))
fetch_raw "fetch/api/resources/empty.txt" || FAILED_FETCHES=$((FAILED_FETCHES + 1))

# 刀xhre-sprn3（2026-12-13）：xhr/resources/utf16.txt（18B，send-receive-utf16
# 载体；此前语料 404 致该页全红）。resources/ 同 M2-S3c 先例——.txt 靠 DIRS
# 递归拉不到，显式列文件。
fetch_raw "xhr/resources/utf16.txt" || FAILED_FETCHES=$((FAILED_FETCHES + 1))

# wptfyi-network fetch/api 残量刀（2026-12-19）：根级 idl harness 七件——
# idlharness.https.any.js（fetch API 接口一致性面，pin 根级唯一文件，runner
# 扫描「fetch/api」根条目＝walker 非递归仅此一页，九族子目录由 DIRS 承接）＋
# 判据链 helper 两件（/resources/WebIDLParser.js、/resources/idlharness.js，
# META script 直引）＋ idl_test fetch_spec 四件（/interfaces/{fetch,
# referrer-policy,html,dom}.idl——html/dom 为依赖闭包，缺成员仅单子测红非整页）。
# 纯 JS 接口面无 py 端点依赖。
fetch_raw "fetch/api/idlharness.https.any.js" || FAILED_FETCHES=$((FAILED_FETCHES + 1))
fetch_raw "resources/idlharness.js" || FAILED_FETCHES=$((FAILED_FETCHES + 1))
# WebIDLParser.js 为 wpt build 期生成物（repo 内不存在，css corpus 先例即跳过）
# ——deploy 形 = resources/webidl2/lib/webidl2.js，cp 成 WebIDLParser.js
# （fetch-dom-subset.sh 同款两行）。
fetch_raw "resources/webidl2/lib/webidl2.js" || FAILED_FETCHES=$((FAILED_FETCHES + 1))
mkdir -p "${WPT_DATA}/resources/webidl2/lib"
cp "${WPT_DATA}/resources/webidl2/lib/webidl2.js" "${WPT_DATA}/resources/WebIDLParser.js" \
  || fetch_raw "resources/WebIDLParser.js" || FAILED_FETCHES=$((FAILED_FETCHES + 1))
fetch_raw "interfaces/fetch.idl" || FAILED_FETCHES=$((FAILED_FETCHES + 1))
fetch_raw "interfaces/referrer-policy.idl" || FAILED_FETCHES=$((FAILED_FETCHES + 1))
fetch_raw "interfaces/html.idl" || FAILED_FETCHES=$((FAILED_FETCHES + 1))
fetch_raw "interfaces/dom.idl" || FAILED_FETCHES=$((FAILED_FETCHES + 1))

goals_fetch_all
goals_inventory
goals_next_steps "${GOAL}"
