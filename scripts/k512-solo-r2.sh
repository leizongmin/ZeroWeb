#!/usr/bin/env bash
# k512 family① A 组刀 solo r2（ShadowRoot wrapper 归一补丁后重验）：r1 断点实证
# ＝R51 反链给 rootHandle、root wrapper 再 hop 无出链全体耗尽。r2 仅 build＋POST
# 腿（PRE 基线已在 k512-solo/ 录得）。判读锚：post-shadow-op 期望 P14/F8——
# #9,10（'of a fixed element when'）翻 P，#5,6/#7,8/#15,16（r1 回归面）复原 P，
# #11,12（'must return null when'）维持 F（op 已 null，残留 ol=rect 域）。
set -u
cd "$(git rev-parse --show-toplevel)" || exit 1
export PATH="$HOME/.cargo/bin:$PATH"
EV=docs/goal/wptfyi-dom/evidence/k512-solo-r2
mkdir -p "$EV"
LOG() { echo "[$(date '+%FT%T%z')] $*" | tee -a "$EV/solo-summary.txt"; }
RUNNER=./target/release/zero-wpt-runner
exec 9>.flock-k512-solo
flock -n 9 || { echo "ABORT flock-busy" >> "$EV/solo-summary.txt"; exit 3; }

LOG "R2 START HEAD=$(git rev-parse --short HEAD) bin_pre=$(md5sum "$RUNNER" | cut -c1-8)"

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
LOG 'ALL-DONE-k512-solo-r2'
