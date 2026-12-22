#!/usr/bin/env bash
# k508 刀 bin solo 验证链（template-for DPU 六刀面）：build→marker 门→
# multiple-cases ×3（基线 133P/281F/0T，期望 −209F 形）→探针页→domparsing／
# dom/ranges（ccf）／ttypes 三邻域腿。承 k506-battery 机械（test-guard 包裹＋
# bin md5 锚＋flock 单驱）；无人值守 systemd 脱管发射。
# 邻域基线（f1840493 census 同 HEAD 同乘数）：domparsing 3474/22/2、
# ttypes 2947/25/18、dom 全域 61669/52/6（ranges 为其子集，只核 NEW-F）。
set -u
cd "$(git rev-parse --show-toplevel)" || exit 1
export PATH="$HOME/.cargo/bin:$PATH"
EV=docs/goal/wptfyi-dom/evidence/k508-solo
mkdir -p "$EV"
LOG() { echo "[$(date '+%FT%T%z')] $*" | tee -a "$EV/solo-summary.txt"; }
RUNNER=./target/release/zero-wpt-runner
exec 9>.flock-k508-solo
flock -n 9 || { echo "ABORT flock-busy" >> "$EV/solo-summary.txt"; exit 3; }

LOG "k508 solo START HEAD=$(git rev-parse --short HEAD)"
timeout 1500 ./target/test-guard --per-proc-mem 6 --total-mem 12 --time-limit 1400 -- \
  cargo build --release --bin zero-wpt-runner > "$EV/build.log" 2>&1
rc=$?
[ $rc -eq 0 ] || { LOG "ABORT build-rc=$rc"; exit 7; }
MD5=$(md5sum "$RUNNER" | cut -c1-8)
K508=$(LC_ALL=C grep -ac '_k508' "$RUNNER" || true)
K506=$(LC_ALL=C grep -ac '_k506' "$RUNNER" || true)
if [ "${K508:-0}" -lt 1 ] || [ "${K506:-0}" -lt 1 ]; then
  LOG "ABORT marker-gate k508=$K508 k506=$K506"; exit 8
fi
LOG "BUILD-OK bin=$MD5 k508=$K508 k506=$K506"

run() { # $1=tag $2=domain $3=filter-or-empty $4=gl
  local out="$EV/$1.log"
  timeout $(($4 + 120)) ./target/test-guard --per-proc-mem 4 --total-mem 8 --time-limit "$4" -- \
    env ZW_TIMEOUT_MULTIPLIER=3 "$RUNNER" "$2" ${3:+"$3"} > "$out" 2>&1
  local rc=$?
  local P=$(LC_ALL=C grep -ac '^Pass' "$out"); local F=$(LC_ALL=C grep -ac '^Fail' "$out"); local T=$(LC_ALL=C grep -ac '^Timeout' "$out")
  LOG "leg $1 rc=$rc P/F/T=$P $F $T bytes=$(wc -c < "$out")"
}

run solo-mc-1 testharness-web-components 'template-for-multiple-cases.html' 900
run solo-mc-2 testharness-web-components 'template-for-multiple-cases.html' 900
run solo-mc-3 testharness-web-components 'template-for-multiple-cases.html' 900
run probe testharness-web-components 'zz-k508-channels.html' 300
run domparsing testharness-domparsing '' 1200
run ranges testharness-dom 'dom/ranges/' 1200
run ttypes testharness-trusted-types '' 1800

MD5B=$(md5sum "$RUNNER" | cut -c1-8)
LOG "marker-check k508=$K508 bin_start=$MD5 bin_end=$MD5B"
if [ "$MD5" != "$MD5B" ]; then LOG 'MD5-DRIFT — 判读前先核哪腿重建（k478 字节劈分先例）'; fi
LOG 'ALL-DONE-k508-solo'
