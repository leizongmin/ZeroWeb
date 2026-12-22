#!/usr/bin/env bash
# k508-r1d 验证门链（stream finalize 补摘恒等门修复 pi===streamTgt.pi）：
#   重建（PRE/POST 四文件 md5 门）→ tmplelem(dir) vs 电池 A1 臂 face-diff 零 NEW-F
#   ＋ :has() 流脸绿 ＋ mc 90±2F ＋ domparsing 22F/NEW-F=0 → 过门自动重发电池
#   （scripts/k508-battery.sh 全量重跑，取 JUDGE-PASS 落库证据）。
set -u
cd "$(git rev-parse --show-toplevel)" || exit 1
export PATH="$HOME/.cargo/bin:$PATH"
EV=docs/goal/wptfyi-dom/evidence/k508-solo
BT=docs/goal/wptfyi-dom/evidence/k508-battery
CEN=docs/goal/wptfyi-dom/evidence/k507-census
mkdir -p "$EV/freeze"
LOG() { echo "[$(date '+%FT%T%z')] $*" | tee -a "$EV/solo-summary.txt"; }
RUNNER=./target/release/zero-wpt-runner
SHIM=crates/engine/src/js_dom_shim

exec 9>.flock-k508-solo4
flock -n 9 || { LOG 'ABORT flock-busy'; exit 3; }
LOG "k508-r1d START HEAD=$(git rev-parse --short HEAD)"

KF="part02.js part03.js part06.js part15-positional.js"
declare -A PRE
for F in $KF; do
  PRE[$F]=$(md5sum "$SHIM/$F" | cut -c1-8)
  cp "$SHIM/$F" "$EV/freeze/r1d-$F-${PRE[$F]}.js"
done

timeout 1500 ./target/test-guard --per-proc-mem 6 --total-mem 12 --time-limit 1400 -- \
  cargo build --release --bin zero-wpt-runner > "$EV/build4.log" 2>&1
rc=$?
[ $rc -eq 0 ] || { LOG "ABORT build4-rc=$rc"; exit 7; }
for F in $KF; do
  P=$(md5sum "$SHIM/$F" | cut -c1-8)
  [ "$P" = "${PRE[$F]}" ] || { LOG "ABORT drift $F=$P/${PRE[$F]}"; exit 8; }
done
MD5=$(md5sum "$RUNNER" | cut -c1-8)
K508=$(LC_ALL=C grep -ac '_k508' "$RUNNER" || true)
[ "${K508:-0}" -ge 1 ] || { LOG "ABORT marker-gate k508=$K508"; exit 8; }
LOG "BUILD4-OK bin=$MD5"

run() { # $1=tag $2=domain $3=filter-or-empty $4=gl
  local out="$EV/$1.log"
  timeout $(($4 + 120)) ./target/test-guard --per-proc-mem 4 --total-mem 8 --time-limit "$4" -- \
    env ZW_TIMEOUT_MULTIPLIER=3 "$RUNNER" "$2" ${3:+"$3"} > "$out" 2>&1
  local rc=$?
  local P=$(LC_ALL=C grep -ac '^Pass' "$out"); local F=$(LC_ALL=C grep -ac '^Fail' "$out"); local T=$(LC_ALL=C grep -ac '^Timeout' "$out")
  LOG "leg $1 rc=$rc P/F/T=$P $F $T bytes=$(wc -c < "$out")"
}

run r1d-tplem testharness-web-components 'the-template-element/' 1200
run r1d-mc testharness-web-components 'template-for-multiple-cases.html' 900
run r1d-dp testharness-domparsing '' 1200

# 门 1：tmplelem face-diff vs 电池 A1 臂（HEAD bin 同乘数基线）零 NEW-F
LC_ALL=C grep -a '^Fail' "$EV/r1d-tplem.log" | sed 's/^Fail //; s/ *$//' | LC_ALL=C sort -u > /tmp/k508-r1d-tp.txt
LC_ALL=C grep -ah '^Fail' "$BT/battery-A1-tmplelem.log" | sed 's/^Fail //; s/ *$//' | LC_ALL=C sort -u > /tmp/k508-r1d-tpa.txt
NF=$(LC_ALL=C comm -13 /tmp/k508-r1d-tpa.txt /tmp/k508-r1d-tp.txt | wc -l)
[ "$NF" -eq 0 ] || { LOG "GATE-FAIL tmplelem NEW-F=$NF vs A1（见 solo-summary 尾）不进电池"; LC_ALL=C comm -13 /tmp/k508-r1d-tpa.txt /tmp/k508-r1d-tp.txt | head -20 >> "$EV/solo-summary.txt"; exit 21; }
# 门 2：:has() 流脸绿（r1 刀面曾 NEW-F 红）
grep -aq '^Pass .*stream-append-has-invalidation' "$EV/r1d-tplem.log" || { LOG 'GATE-FAIL has-stream-face-not-green'; exit 22; }
# 门 3：mc 90±2F
FMC=$(LC_ALL=C grep -ac '^Fail' "$EV/r1d-mc.log")
[ "$FMC" -ge 88 ] && [ "$FMC" -le 92 ] || { LOG "GATE-FAIL mc=$FMC（期望 90±2）"; exit 23; }
# 门 4：domparsing ≤22F 且 vs census 零 NEW-F
FDP=$(LC_ALL=C grep -ac '^Fail' "$EV/r1d-dp.log")
LC_ALL=C grep -a '^Fail' "$EV/r1d-dp.log" | sed 's/^Fail //; s/ *$//' | LC_ALL=C sort -u > /tmp/k508-r1d-dp.txt
LC_ALL=C sed 's/^Fail //; s/ *$//' "$CEN/judge/testharness-domparsing.fail.new" | LC_ALL=C sort -u > /tmp/k508-r1d-dpo.txt
NDP=$(LC_ALL=C comm -13 /tmp/k508-r1d-dpo.txt /tmp/k508-r1d-dp.txt | wc -l)
[ "$NDP" -eq 0 ] && [ "$FDP" -le 22 ] || { LOG "GATE-FAIL domparsing F=$FDP NEW-F=$NDP"; exit 24; }
LOG "GATE-PASS r1d tp-new=0 mc=$FMC dp=$FDP → 重发电池"
bash scripts/k508-battery.sh
