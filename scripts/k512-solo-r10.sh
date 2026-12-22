#!/usr/bin/env bash
# k512 C 组 r10 刀验：P1（_zwRectIdent shadow-internal 优先裸 handle）+ P2（drain
# 后 stale 视图回落 handle_view_stale_rect）→ build → 克隆探针（debug 窗）+
# target-op + target-ol。判读锚：克隆 same-tree closed/nested 双模、85/93 脸翻 P；
# target-op 期望 #2/#3/#4/#12 翻 P（#17,18 若 rp 早退是根因则同翻）。
set -u
cd "$(git rev-parse --show-toplevel)" || exit 1
export PATH="$HOME/.cargo/bin:$PATH"
EV=docs/goal/wptfyi-dom/evidence/k512-solo-r10
mkdir -p "$EV"
LOG() { echo "[$(date '+%FT%T%z')] $*" | tee -a "$EV/solo-summary.txt"; }
RUNNER=./target/release/zero-wpt-runner
exec 9>.flock-k512-solo
flock -n 9 || { echo "ABORT flock-busy" >> "$EV/solo-summary.txt"; exit 3; }

LOG "R10 START HEAD=$(git rev-parse --short HEAD) bin_pre=$(md5sum "$RUNNER" | cut -c1-8)"

timeout 1500 ./target/test-guard --per-proc-mem 6 --total-mem 12 --time-limit 1400 -- \
  cargo build --release --bin zero-wpt-runner > "$EV/build.log" 2>&1
rc=$?
[ $rc -eq 0 ] || { LOG "ABORT build-rc=$rc"; exit 7; }
MD5=$(md5sum "$RUNNER" | cut -c1-8)
K512=$(LC_ALL=C grep -ac 'handle_view_stale_rect' "$RUNNER" || true)
[ "${K512:-0}" -ge 1 ] || { LOG "ABORT marker-gate stale=$K512"; exit 8; }
LOG "BUILD-OK bin=$MD5 marker=$K512"

run() { # $1=tag $2=channel $3=filter $4=gl $5=env
  local out="$EV/$1.log"
  timeout $(($4 + 120)) ./target/test-guard --per-proc-mem 4 --total-mem 8 --time-limit "$4" -- \
    env ZW_TIMEOUT_MULTIPLIER=3 $5 "$RUNNER" "$2" "$3" > "$out" 2>&1
  local rc=$?
  local P=$(LC_ALL=C grep -ac '^Pass' "$out"); local F=$(LC_ALL=C grep -ac '^Fail' "$out"); local T=$(LC_ALL=C grep -ac '^Timeout' "$out")
  LOG "leg $1 rc=$rc P/F/T=$P $F $T bytes=$(wc -c < "$out")"
}

run probe-clone testharness-web-components 'zz-k512-real-clone.html' 300 'ZW_K512_DEBUG=1'
run target-op  testharness-shadow-dom 'offsetParent-across-shadow-boundaries.html' 300 ''
run target-ol  testharness-shadow-dom 'offsetTop-offsetLeft-across-shadow-boundaries.html' 300 ''
LOG 'ALL-DONE-k512-solo-r10'
