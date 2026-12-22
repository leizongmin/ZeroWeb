#!/usr/bin/env bash
# k512 family① A 组刀 solo r4（方案 d 后重验）：gate 自 rootHandle DFS 预建 shadow
# 树内父映射，整链返回 {chain, hostSel, hostHandle}；walk shadow 段消费 chain 读
# flags，light 段自 host 起老 hop。判读锚（逐脸权威）：post-shadow-op 期望 12P/10F
# ＝PRE 10/12 ＋ #9,10（'of a fixed element when'）翻 P，其余 20 脸逐位 parity；
# 早期草稿 P14/F8 为算错已弃。#11,12 维持 F（op 已 null 毒性臂生效，残留 ol
# expected 85 got 93＝shadow-internal rect 域 C 组）；#1-4/#13,14/#17,18 维持 F
# （C/B 组 rect 域）。其余 6 腿与 k512-solo/pre-*（PRE 权威）逐位 parity。
set -u
cd "$(git rev-parse --show-toplevel)" || exit 1
export PATH="$HOME/.cargo/bin:$PATH"
EV=docs/goal/wptfyi-dom/evidence/k512-solo-r4
mkdir -p "$EV"
LOG() { echo "[$(date '+%FT%T%z')] $*" | tee -a "$EV/solo-summary.txt"; }
RUNNER=./target/release/zero-wpt-runner
exec 9>.flock-k512-solo
flock -n 9 || { echo "ABORT flock-busy" >> "$EV/solo-summary.txt"; exit 3; }

LOG "R4 START HEAD=$(git rev-parse --short HEAD) bin_pre=$(md5sum "$RUNNER" | cut -c1-8)"

timeout 1500 ./target/test-guard --per-proc-mem 6 --total-mem 12 --time-limit 1400 -- \
  cargo build --release --bin zero-wpt-runner > "$EV/build.log" 2>&1
rc=$?
[ $rc -eq 0 ] || { LOG "ABORT build-rc=$rc"; exit 7; }
MD5=$(md5sum "$RUNNER" | cut -c1-8)
K512=$(LC_ALL=C grep -ac '_zwOffsetSlottedFlatStart' "$RUNNER" || true)
[ "${K512:-0}" -ge 1 ] || { LOG "ABORT marker-gate k512=$K512"; exit 8; }
LOG "BUILD-OK bin=$MD5 marker=$K512"

run() { # $1=tag $2=channel $3=filter $4=gl
  local out="$EV/$1.log"
  timeout $(($4 + 120)) ./target/test-guard --per-proc-mem 4 --total-mem 8 --time-limit "$4" -- \
    env ZW_TIMEOUT_MULTIPLIER=3 "$RUNNER" "$2" "$3" > "$out" 2>&1
  local rc=$?
  local P=$(LC_ALL=C grep -ac '^Pass' "$out"); local F=$(LC_ALL=C grep -ac '^Fail' "$out"); local T=$(LC_ALL=C grep -ac '^Timeout' "$out")
  LOG "leg $1 rc=$rc P/F/T=$P $F $T bytes=$(wc -c < "$out")"
}

run post-shadow-op    testharness-shadow-dom 'offsetParent-across-shadow-boundaries.html' 300
run post-shadow-ol    testharness-shadow-dom 'offsetTop-offsetLeft-across-shadow-boundaries.html' 300
run post-ov-fixed     testharness-cssom-view 'offsetParent-fixed.html' 300
run post-ov-bodyhtml  testharness-cssom-view 'offsetParent-body-and-html.html' 300
run post-ov-nestedop  testharness-cssom-view 'offsetTop-offsetLeft-nested-offsetParents.html' 300
run post-ov-element   testharness-cssom-view 'offsetParent_element_test.html' 300
run post-ov-blockinl  testharness-cssom-view 'offsetParent-block-in-inline.html' 300

MD5B=$(md5sum "$RUNNER" | cut -c1-8)
LOG "marker-check bin_start=$MD5 bin_end=$MD5B"
if [ "$MD5" != "$MD5B" ]; then LOG 'MD5-DRIFT — 判读前先核哪腿重建'; fi
LOG 'ALL-DONE-k512-solo-r4'
