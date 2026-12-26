#!/usr/bin/env bash
# 按 pinned revision 稀疏拉取上游 WPT reftest 语料（供 wptfyi-coverage-reftest 全量对账）。
#
# 与 tests/wpt-runner/wpt-data（zeroweb-wpt-data v1.10，供 reftest-trend 保持历史分母）
# 物理隔离，落盘到 tests/wpt-runner/wpt-data-reftest-pinned（gitignored）。
# 使用 git --depth=1 --filter=blob:none --sparse 单次 pack 拉取，不消耗 GitHub REST API 配额；
# 先在临时目录完成 checkout 后再原子替换目标目录，失败时不破坏既有语料（zeroweb-guidelines #31）。
#
# 用法：
#   bash tests/wpt-runner/scripts/fetch-wpt-reftest-pinned.sh
#   FORCE=1 bash tests/wpt-runner/scripts/fetch-wpt-reftest-pinned.sh

set -euo pipefail

WPT_REV="378208ebc46feee452369329e2c06599f1d27ac8"
WPT_REPO="${WPT_REFTEST_REPO:-https://github.com/web-platform-tests/wpt.git}"

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
TARGET_DIR="${WPT_REFTEST_PINNED_DIR:-${REPO_ROOT}/tests/wpt-runner/wpt-data-reftest-pinned}"
MARKER="${TARGET_DIR}/.reftest-pinned-${WPT_REV}-v2"

if [[ "${FORCE:-0}" != "1" && -f "${MARKER}" ]]; then
  echo "wpt-data-reftest-pinned 已就绪 (${TARGET_DIR}, rev=${WPT_REV:0:10})；强制刷新请设 FORCE=1"
  exit 0
fi

SPARSE_DIRS=(
  common
  fonts
  images
  resources
  css
  html/canvas
  html/rendering
  html/semantics
  html-ruby-extensions
  mathml
  png
  selection
  shadow-dom
  svg
)

TMP_DIR="$(mktemp -d "${TARGET_DIR}.tmp.XXXXXX")"
cleanup() {
  rm -rf "${TMP_DIR}"
}
trap cleanup EXIT

echo "fetch WPT reftest pinned corpus @ ${WPT_REV:0:10} → ${TARGET_DIR}"
(
  cd "${TMP_DIR}"
  git init -q
  git remote add origin "${WPT_REPO}"
  git config core.sparseCheckout true
  git sparse-checkout set --cone "${SPARSE_DIRS[@]}"
  git fetch --depth=1 --filter=blob:none origin "${WPT_REV}"
  git checkout -q FETCH_HEAD
  rm -rf .git
)
: > "${TMP_DIR}/.reftest-pinned-${WPT_REV}-v2"

# 仅在临时目录完整拉取并 checkout 成功后才替换目标目录（失败由 trap 清理 TMP_DIR，不动旧目录）。
BACKUP_DIR=""
if [[ -e "${TARGET_DIR}" ]]; then
  BACKUP_DIR="${TARGET_DIR}.bak.$$"
  mv "${TARGET_DIR}" "${BACKUP_DIR}"
fi
mv "${TMP_DIR}" "${TARGET_DIR}"
trap - EXIT
if [[ -n "${BACKUP_DIR}" ]]; then
  rm -rf "${BACKUP_DIR}"
fi

echo "wpt-data-reftest-pinned 就绪 (${TARGET_DIR}, rev=${WPT_REV:0:10})"
