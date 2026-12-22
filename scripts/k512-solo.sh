#!/usr/bin/env bash
# k512 family① A 组刀 solo 验证链（slotted-light flat walk，part05 offsetParent）：
# PRE 腿（旧 bin）→build→marker 门→POST 腿→尾门 md5。判读锚：shadow-op
# F12→F8（'of a fixed element when'×2 与 'must return null when'×2 四脸翻 P），
# 其余腿 P/F/T 与 PRE 逐位 parity。承 k508-solo 机械（test-guard 包裹＋bin md5
# 锚＋flock 单驱）；ZW_TIMEOUT_MULTIPLIER=3 全程一致。
set -u
cd "$(git rev-parse --show-toplevel)" || exit 1
export PATH="$HOME/.cargo/bin:$PATH"
EV=docs/goal/wptfyi-dom/evidence/k512-solo
mkdir -p "$EV"
LOG() { echo "[$(date '+%FT%T%z')] $*" | tee -a "$EV/solo-summary.txt"; }
RUNNER=./target/release/zero-wpt-runner
exec 9>.flock-k512-solo
flock -n 9 || { echo "ABORT flock-busy" >> "$EV/solo-summary.txt"; exit 3; }

MD5PRE=$(md5sum "$RUNNER" | cut -c1-8)
LOG "START HEAD=$(git rev-parse --short HEAD) bin_pre=$MD5PRE"

run() { # $1=tag $2=channel $3=filter $4=gl
  local out="$EV/$1.log"
  timeout $(($4 + 120)) ./target/test-guard --per-proc-mem 4 --total-mem 8 --time-limit "$4" -- \
    env ZW_TIMEOUT_MULTIPLIER=3 "$RUNNER" "$2" "$3" > "$out" 2>&1
  local rc=$?
  local P=$(LC_ALL=C grep -ac '^Pass' "$out"); local F=$(LC_ALL=C grep -ac '^Fail' "$out"); local T=$(LC_ALL=C grep -ac '^Timeout' "$out")
  LOG "leg $1 rc=$rc P/F/T=$P $F $T bytes=$(wc -c < "$out")"
}

run pre-shadow-op    testharness-shadow-dom 'offsetParent-across-shadow-boundaries.html' 300
run pre-shadow-ol    testharness-shadow-dom 'offsetTop-offsetLeft-across-shadow-boundaries.html' 300
run pre-ov-fixed     testharness-cssom-view 'offsetParent-fixed.html' 300
run pre-ov-bodyhtml  testharness-cssom-view 'offsetParent-body-and-html.html' 300
run pre-ov-nestedop  testharness-cssom-view 'offsetTop-offsetLeft-nested-offsetParents.html' 300
run pre-ov-element   testharness-cssom-view 'offsetParent_element_test.html' 300
run pre-ov-blockinl  testharness-cssom-view 'offsetParent-block-in-inline.html' 300

timeout 1500 ./target/test-guard --per-proc-mem 6 --total-mem 12 --time-limit 1400 -- \
  cargo build --release --bin zero-wpt-runner > "$EV/build.log" 2>&1
rc=$?
[ $rc -eq 0 ] || { LOG "ABORT build-rc=$rc"; exit 7; }
MD5=$(md5sum "$RUNNER" | cut -c1-8)
K512=$(LC_ALL=C grep -ac '_zwOffsetSlottedFlatStart' "$RUNNER" || true)
if [ "${K512:-0}" -lt 1 ]; then LOG "ABORT marker-gate k512=$K512"; exit 8; fi
LOG "BUILD-OK bin=$MD5 marker=$K512"

run post-shadow-op    testharness-shadow-dom 'offsetParent-across-shadow-boundaries.html' 300
run post-shadow-ol    testharness-shadow-dom 'offsetTop-offsetLeft-across-shadow-boundaries.html' 300
run post-ov-fixed     testharness-cssom-view 'offsetParent-fixed.html' 300
run post-ov-bodyhtml  testharness-cssom-view 'offsetParent-body-and-html.html' 300
run post-ov-nestedop  testharness-cssom-view 'offsetTop-offsetLeft-nested-offsetParents.html' 300
run post-ov-element   testharness-cssom-view 'offsetParent_element_test.html' 300
run post-ov-blockinl  testharness-cssom-view 'offsetParent-block-in-inline.html' 300

MD5B=$(md5sum "$RUNNER" | cut -c1-8)
LOG "marker-check bin_start=$MD5 bin_end=$MD5B"
if [ "$MD5" != "$MD5B" ]; then LOG 'MD5-DRIFT — 判读前先核哪腿重建（k478 字节劈分先例）'; fi
LOG 'ALL-DONE-k512-solo'
