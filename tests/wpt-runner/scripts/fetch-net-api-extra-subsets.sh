#!/usr/bin/env bash
# Fetch the pinned upstream net-api extra corpora (wptfyi-network CI 语料接线刀，
# 2026-12-19)。runner `NET_API_CORPUS_SUBDIRS` 已扫描但 goals/20 不拉取的九目录——
# 本地各刀（fetch-metadata / nosniff-corp / corb-orb / fsmall / http-cache 47 号）
# 当年经临时 sparse 拉取落盘，fetch 脚本未随刀入库；CI 侧语料缺席 → 周账九组
# covered 0（wptfyi/coverage-2026-12-18：fetch/metadata 2,341、http-cache 554、
# orb 182、corp 107、range 另有 fetch-range-subset.sh、content-encoding 117、
# corb 77、nosniff 65、origin 43——本脚本十目录合计 3,486 分子挂零）。
#
# 与 fetch-security-1xx-subset.sh 同一 WPT_REV pin、同一 sparse blob:none 浅克隆
# 手法；子树全拉（页面 + resources helper——http-cache/metadata 页 importScripts
# 语料内 helper，runner 仅内嵌 .py 端点不内嵌 helper）。wpt-data 整体 gitignored，
# 用例按需 fetch、不入库。

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
WPT_DATA="${REPO_ROOT}/tests/wpt-runner/wpt-data"
WPT_REV="315976933870b34d6ea30e3f6643403edae678ba"

# 幂等：九目录任一缺席即重拉（FORCE=1 强制全量重拉）；齐备即跳过。
need_fetch=0
for dir in \
  fetch/metadata \
  fetch/nosniff \
  fetch/cross-origin-resource-policy \
  fetch/corb \
  fetch/orb/tentative \
  fetch/content-encoding/gzip \
  fetch/content-encoding/br \
  fetch/content-encoding/zstd \
  fetch/origin \
  fetch/http-cache; do
  if [[ ! -d "${WPT_DATA}/${dir}" || -z "$(ls -A "${WPT_DATA}/${dir}" 2>/dev/null)" ]]; then
    need_fetch=1
    break
  fi
done
if [[ "${need_fetch}" != "1" && "${FORCE:-0}" != "1" ]]; then
  echo "net-api extra subsets already present (WPT ${WPT_REV}); FORCE=1 to refetch"
  exit 0
fi

TMP="$(mktemp -d)"
trap 'rm -rf "${TMP}"' EXIT

git init -q "${TMP}/wpt"
git -C "${TMP}/wpt" remote add origin https://github.com/web-platform-tests/wpt.git
git -C "${TMP}/wpt" sparse-checkout set --no-cone \
  "fetch/metadata/**" \
  "fetch/nosniff/**" \
  "fetch/cross-origin-resource-policy/**" \
  "fetch/corb/**" \
  "fetch/orb/tentative/**" \
  "fetch/content-encoding/gzip/**" \
  "fetch/content-encoding/br/**" \
  "fetch/content-encoding/zstd/**" \
  "fetch/origin/**" \
  "fetch/http-cache/**"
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

for dir in \
  fetch/metadata \
  fetch/nosniff \
  fetch/cross-origin-resource-policy \
  fetch/corb \
  fetch/orb/tentative \
  fetch/content-encoding/gzip \
  fetch/content-encoding/br \
  fetch/content-encoding/zstd \
  fetch/origin \
  fetch/http-cache; do
  mkdir -p "${WPT_DATA}/${dir}"
  cp -R "${TMP}/wpt/${dir}/." "${WPT_DATA}/${dir}/"
done

echo "net-api extra subsets ready (WPT ${WPT_REV})"
