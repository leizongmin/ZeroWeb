#!/usr/bin/env bash
# Fetch the pinned upstream mixed-content/gen corpus (wptfyi-network DC-2).
#
# 与 fetch-security-referrer-policy-gen.sh 同一 WPT_REV pin、同一 sparse blob:none
# 浅克隆手法（gen 生成树 ~380 文件，克隆 checkout 一次落全量）。wpt-data 整体
# gitignored，用例按需 fetch、不入库。
#
# gen 页形态（上游 generate.py --spec mixed-content/ 产物）：自包含 TestCase() 页，
# 判据链 common.sub.js getRequestURLs（announce put / test purge / assert take）+
# mixed-content expectation resolver。页锚 http 形按 `security_gen_case_uses_
# ported_origin` 谓词扩展接线（master.md 分片序）。

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
WPT_DATA="${REPO_ROOT}/tests/wpt-runner/wpt-data"
WPT_REV="315976933870b34d6ea30e3f6643403edae678ba"

# 幂等：标记目录已就位（非空）即跳过，FORCE=1 重拉。
SENTINEL="${WPT_DATA}/mixed-content/gen"
if [[ -d "${SENTINEL}" && -n "$(ls -A "${SENTINEL}" 2>/dev/null)" && "${FORCE:-0}" != "1" ]]; then
  echo "mixed-content/gen subset already present (WPT ${WPT_REV}); FORCE=1 to refetch"
  exit 0
fi

TMP="$(mktemp -d)"
trap 'rm -rf "${TMP}"' EXIT

git init -q "${TMP}/wpt"
git -C "${TMP}/wpt" remote add origin https://github.com/web-platform-tests/wpt.git
git -C "${TMP}/wpt" sparse-checkout set --no-cone \
  "mixed-content/gen/**" \
  "mixed-content/generic/**" \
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

mkdir -p "${WPT_DATA}/mixed-content/gen"
cp -R "${TMP}/wpt/mixed-content/gen/." "${WPT_DATA}/mixed-content/gen/"
# generic/ 判据链 helper（gen 页 ../../../generic/test-case.sub.js 引 TestCase；
# sanity-checker.js 为 debug helper 页不加载）＋ common/security-features 判据链
# （gen 页调 new SanityChecker()，定义内置在 pin 形 common.sub.js no-op stub；
# CI sec-mixed 分片 fetch 链不含 gap-batch1，缺失＝gen 面整面 ReferenceError）。
mkdir -p "${WPT_DATA}/mixed-content/generic"
cp -R "${TMP}/wpt/mixed-content/generic/." "${WPT_DATA}/mixed-content/generic/"
mkdir -p "${WPT_DATA}/common/security-features"
cp -R "${TMP}/wpt/common/security-features/." "${WPT_DATA}/common/security-features/"

echo "mixed-content/gen subset ready (WPT ${WPT_REV})"
