#!/usr/bin/env bash
# Fetch the pinned upstream referrer-policy/gen corpus (wptfyi-network DC-2 分片二).
#
# 与 fetch-security-csp-subset.sh 同一 WPT_REV pin、同一 sparse blob:none 浅克隆
# 手法（gen 生成树 11 变体目录 × 8 策略 × 12 投递形态 ≈ 2,100 文件，逐文件 raw
# 拉 = GitHub 匿名限额面，克隆 checkout 一次落全量）。wpt-data 整体 gitignored，
# 用例按需 fetch、不入库。
#
# gen 页形态（pin `315976933870b34d6ea30e3f6643403edae678ba` 实页解码）：
# - 自包含 TestCase() 页（`common/security-features/tools/generate.py --spec
#   referrer-policy/` release 模板产物），4 script：testharness/testharnessreport/
#   common.sub.js/`../../../generic/test-case.sub.js`（SanityChecker release 空实现
#   在 common.sub.js 内置，页不引 sanity-checker.js——debug 模板才有）。
# - 策略投递按变体目录：*.http-rp = 页 `.headers` sidecar（Referrer-Policy 头），
#   *.meta = 页内 `<meta name="referrer">`，req.attr = 元素 referrerpolicy 属性，
#   req.rel-noref = rel=noreferrer；iframe.*/srcdoc* 为上下文变体（runner 无
#   iframe 执行面，后续通道接线时按名排除或实现）。
# - 判据链 common.sub.js getRequestURLs（announce put / test purge / assert take，
#   path=/mixed-content）+ checkResult（assert document.referrer 与子资源请求
#   HTTP Referer 头，双重 assert_in_array）。**引擎刀前置**：本仓 engine/net 无
#   Referer 发射与 referrer policy 机制（2026-12-10 源面核查），未落刀前接线
#   该语料 = 全面 undefined 伪过（三 expectation resolver 均含 undefined）——
#   刀序与接线条件记 docs/goal/wptfyi-network/master.md，接线前不入通道。
#
# worker-classic/worker-module 变体目录为 worker 上下文形态（页内 spawn worker），
# 一并落盘仅磁盘开销；后续通道接线按变体目录名排除（文件名前缀规则不覆盖——
# 目录内文件按投递形态命名，如 a-tag.http.html）。

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
WPT_DATA="${REPO_ROOT}/tests/wpt-runner/wpt-data"
WPT_REV="315976933870b34d6ea30e3f6643403edae678ba"

# 幂等：标记目录已就位（非空）即跳过，FORCE=1 重拉。
SENTINEL="${WPT_DATA}/referrer-policy/gen/top.http-rp"
if [[ -d "${SENTINEL}" && -n "$(ls -A "${SENTINEL}" 2>/dev/null)" && "${FORCE:-0}" != "1" ]]; then
  echo "referrer-policy/gen subset already present (WPT ${WPT_REV}); FORCE=1 to refetch"
  exit 0
fi

TMP="$(mktemp -d)"
trap 'rm -rf "${TMP}"' EXIT

git init -q "${TMP}/wpt"
git -C "${TMP}/wpt" remote add origin https://github.com/web-platform-tests/wpt.git
git -C "${TMP}/wpt" sparse-checkout set --no-cone \
  "referrer-policy/gen/**" \
  "referrer-policy/generic/**"
git -C "${TMP}/wpt" fetch --filter=blob:none --depth 1 --no-tags origin "${WPT_REV}" 2>&1 | tail -1
# checkout 触发懒 blob 补取（promisor 批量）：代理抖动会单批失败中断——已落 blob
# 留在本地，重试只补缺，不重头下载。
checkout_ok=0
for attempt in 1 2 3 4 5; do
  if git -C "${TMP}/wpt" checkout --detach FETCH_HEAD 2>&1 | tail -1; then
    checkout_ok=1
    break
  fi
  echo "checkout attempt ${attempt} failed; retrying" >&2
  command sleep 5
done
if [[ "${checkout_ok}" != "1" ]]; then
  echo "checkout failed after retries" >&2
  exit 1
fi

mkdir -p "${WPT_DATA}/referrer-policy/gen"
cp -R "${TMP}/wpt/referrer-policy/gen/." "${WPT_DATA}/referrer-policy/gen/"
# generic/ 判据链 helper（gen 页 ../../../generic/test-case.sub.js 引 TestCase；
# 缺失＝TestCase 未定义整面抛错，gap-batch1 只拉 generic 判据面不含 gen 页面）。
mkdir -p "${WPT_DATA}/referrer-policy/generic"
cp -R "${TMP}/wpt/referrer-policy/generic/." "${WPT_DATA}/referrer-policy/generic/"

echo "referrer-policy/gen subset ready (WPT ${WPT_REV})"
