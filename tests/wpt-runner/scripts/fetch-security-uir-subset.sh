#!/usr/bin/env bash
# Fetch the pinned upstream upgrade-insecure-requests corpus (wptfyi-network DC-2
# 刀uir-gen，2026-12-11)。uir 为 secfeat 端点族 shim 复用杠杆最高的未导入新块
# （evidence/2026-12-11-xhr-cookies-ws-recon.md §五：gen 193 文件 974 子测）。
#
# 与 fetch-security-mixed-content-gen.sh 同一 WPT_REV pin、同一 sparse blob:none
# 浅克隆手法（顶层 + gen 全树，一次 checkout 落全量）。wpt-data 整体 gitignored，
# 用例按需 fetch、不入库。
#
# gen 页形态（上游 generate.py --spec upgrade-insecure-requests/ 产物）：自包含
# TestCase() 页，判据链与 csp/mixed gen 同族（common.sub.js getRequestURLs
# announce put / test purge / assert take）。页锚接线复用
# `security_gen_case_uses_ported_origin` 谓词扩展（mixed-content/gen 导入批同形，
# testharness.rs 注释已预告）。worker/iframe 形态由 runner 侧既有排除规则处理。

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
WPT_DATA="${REPO_ROOT}/tests/wpt-runner/wpt-data"
WPT_REV="315976933870b34d6ea30e3f6643403edae678ba"

# 幂等：标记目录已就位（非空）即跳过，FORCE=1 重拉。
SENTINEL="${WPT_DATA}/upgrade-insecure-requests/gen"
if [[ -d "${SENTINEL}" && -n "$(ls -A "${SENTINEL}" 2>/dev/null)" && "${FORCE:-0}" != "1" ]]; then
  echo "upgrade-insecure-requests subset already present (WPT ${WPT_REV}); FORCE=1 to refetch"
  exit 0
fi

TMP="$(mktemp -d)"
trap 'rm -rf "${TMP}"' EXIT

git init -q "${TMP}/wpt"
git -C "${TMP}/wpt" remote add origin https://github.com/web-platform-tests/wpt.git
git -C "${TMP}/wpt" sparse-checkout set --no-cone \
  "upgrade-insecure-requests/**" \
  "common/security-features/**"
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

mkdir -p "${WPT_DATA}/upgrade-insecure-requests"
cp -R "${TMP}/wpt/upgrade-insecure-requests/." "${WPT_DATA}/upgrade-insecure-requests/"
# common/security-features 判据链：gen 页（release 模板 4 script 标签）调
# new SanityChecker()，其定义内置在 pin 形 common.sub.js（「does nothing in
# release mode」no-op stub）——页不引 sanity-checker.js，上游在本 pin 已删
# uir/generic/sanity-checker.js（cp 该文件无因果，勿再走 shim 弯路）。
# 12-19 实证：无 pin 形 common.sub.js＝gen 面整面 ReferenceError（15 页全抛、
# 刀uir 账面 50P 归零）；本地真修复＝fetch-wpt-referrer-policy 依赖链的
# gap-batch1 脚本刷入。本脚本自带拉取，uir 分片不依赖该偶然邻居。
mkdir -p "${WPT_DATA}/common/security-features"
cp -R "${TMP}/wpt/common/security-features/." "${WPT_DATA}/common/security-features/"

echo "upgrade-insecure-requests subset ready (WPT ${WPT_REV})"
