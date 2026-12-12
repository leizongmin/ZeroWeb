#!/usr/bin/env bash
# Fetch the pinned upstream fetch/range corpus (wptfyi-network DC-2 fetch/ 余量
# 分片二刀，2026-12-12)。Range 请求面——blob URL fetch Range 切片（shim
# `_zwExtractBlobRange` 既有）＋ CORS-safelisted Range 值面（preflight 判定）＋
# Accept-Encoding: identity 附加（HTTP-network-or-cache fetch）＋ partial-script
# 206 脚本面。分片预勘见 docs/goal/wptfyi-network/evidence/
# 2026-12-12-fetch-api-shard-recon.md（range＝次片候选）。
#
# 与 fetch-security-uir-subset.sh 同一 WPT_REV pin、同一 sparse blob:none 浅
# 克隆手法（fetch/range 全树一次 checkout，resources/ 端点随树落盘——端点消费
# 由 runner py 路由注册表承接，不落 wptserve）。
# wpt-data 整体 gitignored，用例按需 fetch、不入库。

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
WPT_DATA="${REPO_ROOT}/tests/wpt-runner/wpt-data"
WPT_REV="315976933870b34d6ea30e3f6643403edae678ba"

# 幂等：标记文件已就位即跳过，FORCE=1 重拉。
SENTINEL="${WPT_DATA}/fetch/range/general.any.js"
if [[ -f "${SENTINEL}" && "${FORCE:-0}" != "1" ]]; then
  echo "fetch/range subset already present (WPT ${WPT_REV}); FORCE=1 to refetch"
  exit 0
fi

TMP="$(mktemp -d)"
trap 'rm -rf "${TMP}"' EXIT

git init -q "${TMP}/wpt"
git -C "${TMP}/wpt" remote add origin https://github.com/web-platform-tests/wpt.git
git -C "${TMP}/wpt" sparse-checkout set --no-cone \
  "fetch/range/**"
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

mkdir -p "${WPT_DATA}/fetch/range"
cp -R "${TMP}/wpt/fetch/range/." "${WPT_DATA}/fetch/range/"

echo "fetch/range subset ready (WPT ${WPT_REV})"
