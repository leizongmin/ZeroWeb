#!/usr/bin/env bash
# Fetch the pinned upstream fetch/security 1xx corpus (wptfyi-network fetch/api
# 余量分片三首刀，2026-12-13)。1xx 信息性状态面——fetch/security/
# 1xx-response.any.js 四子测（pipe=status(100)/(101)/(103)/(199)，静态回退
# pipe 通道）＋ 载体文件 /common/text-plain.txt。sparse 仅两文件：不拉
# fetch/security/ 全目录（dangling-markup / embedded-credentials /
# redirect-to-url-with-credentials 深导航基建面不入本轮，余面挂账）。
#
# 与 fetch-range-subset.sh 同一 WPT_REV pin、同一 sparse blob:none 浅克隆手法。
# wpt-data 整体 gitignored，用例按需 fetch、不入库。

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
WPT_DATA="${REPO_ROOT}/tests/wpt-runner/wpt-data"
WPT_REV="315976933870b34d6ea30e3f6643403edae678ba"

# 幂等：标记文件已就位即跳过，FORCE=1 重拉。
SENTINEL="${WPT_DATA}/fetch/security/1xx-response.any.js"
if [[ -f "${SENTINEL}" && "${FORCE:-0}" != "1" ]]; then
  echo "fetch/security 1xx subset already present (WPT ${WPT_REV}); FORCE=1 to refetch"
  exit 0
fi

TMP="$(mktemp -d)"
trap 'rm -rf "${TMP}"' EXIT

git init -q "${TMP}/wpt"
git -C "${TMP}/wpt" remote add origin https://github.com/web-platform-tests/wpt.git
git -C "${TMP}/wpt" sparse-checkout set --no-cone \
  "fetch/security/1xx-response.any.js" \
  "common/text-plain.txt"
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

mkdir -p "${WPT_DATA}/fetch/security" "${WPT_DATA}/common"
cp "${TMP}/wpt/fetch/security/1xx-response.any.js" "${WPT_DATA}/fetch/security/"
cp "${TMP}/wpt/common/text-plain.txt" "${WPT_DATA}/common/"

echo "fetch/security 1xx subset ready (WPT ${WPT_REV})"
