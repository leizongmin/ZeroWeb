#!/usr/bin/env bash
# k512 solo r3（插桩诊断）：build→zz 探针（trace dump）＋目标页。仅诊断用，
# 插桩与 trace 断言收账后移除。
set -u
cd "$(git rev-parse --show-toplevel)" || exit 1
export PATH="$HOME/.cargo/bin:$PATH"
EV=docs/goal/wptfyi-dom/evidence/k512-solo-r3
mkdir -p "$EV"
LOG() { echo "[$(date '+%FT%T%z')] $*" | tee -a "$EV/solo-summary.txt"; }
RUNNER=./target/release/zero-wpt-runner
exec 9>.flock-k512-solo
flock -n 9 || { echo "ABORT flock-busy" >> "$EV/solo-summary.txt"; exit 3; }

LOG "R3 START HEAD=$(git rev-parse --short HEAD)"
timeout 1500 ./target/test-guard --per-proc-mem 6 --total-mem 12 --time-limit 1400 -- \
  cargo build --release --bin zero-wpt-runner > "$EV/build.log" 2>&1
rc=$?
[ $rc -eq 0 ] || { LOG "ABORT build-rc=$rc"; exit 7; }
LOG "BUILD-OK bin=$(md5sum "$RUNNER" | cut -c1-8)"

run() { # $1=tag $2=channel $3=filter $4=gl
  local out="$EV/$1.log"
  timeout $(($4 + 120)) ./target/test-guard --per-proc-mem 4 --total-mem 8 --time-limit "$4" -- \
    env ZW_TIMEOUT_MULTIPLIER=3 "$RUNNER" "$2" "$3" > "$out" 2>&1
  LOG "leg $1 rc=$? bytes=$(wc -c < "$out")"
}

run probe-zz   testharness-web-components 'zz-k512-offset.html' 300
run target-op  testharness-shadow-dom 'offsetParent-across-shadow-boundaries.html' 300
LOG 'ALL-DONE-k512-solo-r3'
