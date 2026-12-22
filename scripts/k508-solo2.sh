#!/usr/bin/env bash
# k508 solo2 复验链（Fix A：F2 重写 off-by-one 修正；Fix B1：stream finalize abort
# 守卫）——重建后复跑 mc×3／domparsing／tmplelem(dir)／customel／ttypes 五腿。
# 期望：mc 111F→~90F（parse −21 形）＋domparsing 25F→22F 零 NEW-F（abort 3 脸复绿）。
# 基线（census f1840493 同乘数）：tmplelem 405F／customel 0F／ttypes 25F／domparsing 22F。
set -u
cd "$(git rev-parse --show-toplevel)" || exit 1
export PATH="$HOME/.cargo/bin:$PATH"
EV=docs/goal/wptfyi-dom/evidence/k508-solo
mkdir -p "$EV"
LOG() { echo "[$(date '+%FT%T%z')] $*" | tee -a "$EV/solo-summary.txt"; }
RUNNER=./target/release/zero-wpt-runner
exec 9>.flock-k508-solo2
flock -n 9 || { echo "ABORT flock-busy" >> "$EV/solo-summary.txt"; exit 3; }

LOG "k508 solo2 START HEAD=$(git rev-parse --short HEAD)"
timeout 1500 ./target/test-guard --per-proc-mem 6 --total-mem 12 --time-limit 1400 -- \
  cargo build --release --bin zero-wpt-runner > "$EV/build2.log" 2>&1
rc=$?
[ $rc -eq 0 ] || { LOG "ABORT build2-rc=$rc"; exit 7; }
MD5=$(md5sum "$RUNNER" | cut -c1-8)
K508=$(LC_ALL=C grep -ac '_k508' "$RUNNER" || true)
[ "${K508:-0}" -ge 1 ] || { LOG "ABORT marker-gate k508=$K508"; exit 8; }
LOG "BUILD2-OK bin=$MD5"

run() { # $1=tag $2=domain $3=filter-or-empty $4=gl
  local out="$EV/$1.log"
  timeout $(($4 + 120)) ./target/test-guard --per-proc-mem 4 --total-mem 8 --time-limit "$4" -- \
    env ZW_TIMEOUT_MULTIPLIER=3 "$RUNNER" "$2" ${3:+"$3"} > "$out" 2>&1
  local rc=$?
  local P=$(LC_ALL=C grep -ac '^Pass' "$out"); local F=$(LC_ALL=C grep -ac '^Fail' "$out"); local T=$(LC_ALL=C grep -ac '^Timeout' "$out")
  LOG "leg $1 rc=$rc P/F/T=$P $F $T bytes=$(wc -c < "$out")"
}

run s2-mc-1 testharness-web-components 'template-for-multiple-cases.html' 900
run s2-mc-2 testharness-web-components 'template-for-multiple-cases.html' 900
run s2-mc-3 testharness-web-components 'template-for-multiple-cases.html' 900
run s2-domparsing testharness-domparsing '' 1200
run s2-tmplelem testharness-web-components 'the-template-element/' 1200
run s2-customel testharness-web-components 'custom-elements/' 2580
run s2-ttypes testharness-trusted-types '' 1800

MD5B=$(md5sum "$RUNNER" | cut -c1-8)
LOG "marker-check k508=$K508 bin_start=$MD5 bin_end=$MD5B"
if [ "$MD5" != "$MD5B" ]; then LOG 'MD5-DRIFT — 判读前先核哪腿重建'; fi
LOG 'ALL-DONE-k508-solo2'
