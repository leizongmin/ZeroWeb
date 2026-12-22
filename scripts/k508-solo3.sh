#!/usr/bin/env bash
# k508 solo3 门链：等 r1b 链（.flock-k508-solo 持有者）退出（锁释放＝链完）→
# 重建（含 Fix A2 one-shot armed 旗）→ mc×3＋domparsing 硬门 → 过门自动进电池
#（k508-battery.sh，独立 .flock-k508-battery）。
# mc 期望 105F→90F（A2 愈 15：Stray3/NonMarker3/replaceInner3/MultipleNamed3/
# InterleavedB3）且三跑恒等；domparsing 恒 census 基线 22F 且 comm NEW-F=0。
set -u
cd "$(git rev-parse --show-toplevel)" || exit 1
export PATH="$HOME/.cargo/bin:$PATH"
EV=docs/goal/wptfyi-dom/evidence/k508-solo
CEN=docs/goal/wptfyi-dom/evidence/k507-census
LOG() { echo "[$(date '+%FT%T%z')] $*" | tee -a "$EV/solo-summary.txt"; }
RUNNER=./target/release/zero-wpt-runner

# 等 r1b 链退出（锁释放）——30s×60=30min 上限
exec 9>.flock-k508-solo
n=0
until flock -n 9; do
  n=$((n + 1))
  [ $n -gt 60 ] && { LOG 'ABORT wait-timeout-r1b-chain'; exit 5; }
  sleep 30
done
LOG "k508 solo3 START HEAD=$(git rev-parse --short HEAD) (r1b chain released lock)"

timeout 1500 ./target/test-guard --per-proc-mem 6 --total-mem 12 --time-limit 1400 -- \
  cargo build --release --bin zero-wpt-runner > "$EV/build3.log" 2>&1
rc=$?
[ $rc -eq 0 ] || { LOG "ABORT build3-rc=$rc"; exit 7; }
MD5=$(md5sum "$RUNNER" | cut -c1-8)
K508=$(LC_ALL=C grep -ac '_k508' "$RUNNER" || true)
[ "${K508:-0}" -ge 1 ] || { LOG "ABORT marker-gate k508=$K508"; exit 8; }
LOG "BUILD3-OK bin=$MD5 k508=$K508"

run() { # $1=tag $2=domain $3=filter-or-empty $4=gl
  local out="$EV/$1.log"
  timeout $(($4 + 120)) ./target/test-guard --per-proc-mem 4 --total-mem 8 --time-limit "$4" -- \
    env ZW_TIMEOUT_MULTIPLIER=3 "$RUNNER" "$2" ${3:+"$3"} > "$out" 2>&1
  local rc=$?
  local P=$(LC_ALL=C grep -ac '^Pass' "$out"); local F=$(LC_ALL=C grep -ac '^Fail' "$out"); local T=$(LC_ALL=C grep -ac '^Timeout' "$out")
  LOG "leg $1 rc=$rc P/F/T=$P $F $T bytes=$(wc -c < "$out")"
}

run s3-mc-1 testharness-web-components 'template-for-multiple-cases.html' 900
run s3-mc-2 testharness-web-components 'template-for-multiple-cases.html' 900
run s3-mc-3 testharness-web-components 'template-for-multiple-cases.html' 900
run s3-domparsing testharness-domparsing '' 1200

# ---- 硬门：mc 恒等 90F（±2 抖动带宽）；domparsing 22F＋NEW-F=0 ----
F1=$(LC_ALL=C grep -ac '^Fail' "$EV/s3-mc-1.log"); F2=$(LC_ALL=C grep -ac '^Fail' "$EV/s3-mc-2.log"); F3=$(LC_ALL=C grep -ac '^Fail' "$EV/s3-mc-3.log")
if [ "$F1" != "$F2" ] || [ "$F2" != "$F3" ] || [ "$F1" -lt 88 ] || [ "$F1" -gt 92 ]; then
  LOG "GATE-FAIL mc-identity F=$F1/$F2/$F3（期望 90±2）—不进电池"; exit 21
fi
DF=$(LC_ALL=C grep -ac '^Fail' "$EV/s3-domparsing.log")
LC_ALL=C grep -a '^Fail' "$EV/s3-domparsing.log" | sed 's/^Fail //; s/ *$//' | sort -u > /tmp/k508-dp3.txt
LC_ALL=C sed 's/^Fail //; s/ *$//' "$CEN/judge/testharness-domparsing.fail.new" | sort -u > /tmp/k508-dp3old.txt
NEWD=$(LC_ALL=C comm -13 /tmp/k508-dp3old.txt /tmp/k508-dp3.txt | wc -l)
if [ "$NEWD" -ne 0 ] || [ "$DF" -gt 22 ]; then
  LOG "GATE-FAIL domparsing F=$DF NEW-F=$NEWD（期望 22/0）—不进电池"; exit 22
fi
LOG "GATE-PASS mc=$F1 domparsing=$DF new-f=0 → 进电池"
bash scripts/k508-battery.sh
