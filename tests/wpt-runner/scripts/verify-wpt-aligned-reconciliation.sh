#!/usr/bin/env bash
# 同版本对账专项离线验收门禁：不联网、不跑浏览器，只校验锁、语料/分片/桥接
# 工具自测、CI 分片唯一性/边界与本地 reftest 计划枚举一致性。
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
cd "$REPO_ROOT"
PYTHON="${PYTHON:-python3}"
TMP_DIR="$(mktemp -d "${TMPDIR:-/tmp}/zw-wpt-aligned-gate.XXXXXX")"
trap 'rm -rf "$TMP_DIR"' EXIT

check() {
  echo "== $1"
  shift
  "$@"
}

check "wptfyi_aligned self-test" "$PYTHON" tests/wpt-runner/scripts/wptfyi_aligned.py self-test
check "wptfyi_integrity self-test" "$PYTHON" tests/wpt-runner/scripts/wptfyi_integrity.py self-test
check "wptfyi_bridge self-test" "$PYTHON" tests/wpt-runner/scripts/wptfyi_bridge.py self-test
check "wptfyi_reftest self-test" "$PYTHON" tests/wpt-runner/scripts/wptfyi_reftest.py self-test
check "wptfyi_strict self-test" "$PYTHON" tests/wpt-runner/scripts/wptfyi_strict.py self-test
check "wptfyi_paired self-test" "$PYTHON" tests/wpt-runner/scripts/wptfyi_paired.py self-test
check "wptfyi_gap self-test" "$PYTHON" tests/wpt-runner/scripts/wptfyi_gap.py self-test

if [[ -f tests/wpt-runner/wptfyi-aligned/lock.json ]]; then
  check "version lock shape" "$PYTHON" tests/wpt-runner/scripts/wptfyi_aligned.py verify-lock
  check "WPT fetch/import pins match lock" "$PYTHON" tests/wpt-runner/scripts/wptfyi_aligned.py audit-pins
  check "scripts WPT fetch pin matches lock" "$PYTHON" tests/wpt-runner/scripts/wptfyi_aligned.py \
    audit-pins --scripts-dir scripts
  if [[ -d "${WPTFYI_CACHE:-tests/wpt-runner/wptfyi-cache}" ]]; then
    check "version lock summary hashes" "$PYTHON" tests/wpt-runner/scripts/wptfyi_aligned.py \
      verify-lock --cache "${WPTFYI_CACHE:-tests/wpt-runner/wptfyi-cache}"
    check "aligned lock drift report" "$PYTHON" tests/wpt-runner/scripts/wptfyi_aligned.py \
      drift-check --cache "${WPTFYI_CACHE:-tests/wpt-runner/wptfyi-cache}" \
      --out "$TMP_DIR/aligned-lock-drift.json"
  fi
fi

check "shard discovery unique/boundary" "$PYTHON" tests/wpt-runner/scripts/ci_discover_shards.py \
  --runner-src tests/wpt-runner/src/main.rs \
  --tuned tests/wpt-runner/ci-shards.yml \
  --registry tests/wpt-runner/ci-catchall.tsv \
  --out-shards "$TMP_DIR/shards.json"

if [[ -d tests/wpt-runner/wpt-data ]]; then
  check "reftest local plan enumeration" "$PYTHON" tests/wpt-runner/scripts/wptfyi_reftest.py plan \
    --corpus tests/wpt-runner/wpt-data \
    --skip-list tests/wpt-runner/reftest-skip-list.txt \
    --total 6 --out "$TMP_DIR/reftest-plan.json"
  "$PYTHON" - "$TMP_DIR/reftest-plan.json" <<'PY'
import json, sys
plan = json.load(open(sys.argv[1]))
assert plan["total_shards"] == 6 and plan["case_count"] > 0
union = [c for shard in plan["shards"] for c in shard["case_ids"]]
assert len(union) == plan["case_count"] == len(set(union))
print(f"reftest plan: {plan['case_count']} cases / shards "
      f"{[s['case_count'] for s in plan['shards']]}")
PY
fi

echo "wpt-aligned-reconciliation gate: PASS"
