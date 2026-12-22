#!/usr/bin/env bash
# k508 A/B 电池：template-for multiple-cases 残池通道接线刀（四文件七刀面）对拍
#   F1  part03 _zwMBuildDeepEntry k==='C' PI 升级（ccf/template-contents tail 脸）
#   F2  part02 thin-doc armed 门＋outer 串 PI 重写（parse tail 脸）
#   W-parse part02 parseFromString DPU 预应用（parse matched 脸）
#   W-ccf   part06 createContextualFragment DPU 接线（ccf matched 脸）
#   W-iframe part03 k121 close 重建面 DPU 接线（iframe 脸）
#   W-stream part15-positional k438 streamed finalize marker 摘除（stream 脸）
# armB=刀 bin（当前树修复态）；armA=HEAD 四文件 blob 直写净重建。
# 判读门：NEWF=0、multiple-cases GONEF≥170（r2 solo 实证 176＝170 纯接线＋6 空名族
# 目标内治愈；漏治 33 见 evidence/k508-solo/missed-pure-wiring-39.txt 余集，靶二 72
# 预期红不进门）、DF≥1 四通道代表脸（r2 实证 parse 42/ccf 57/iframe 51/stream 26）、
# pages/lines parity、Timeout 页集两臂恒等。B2/B3 逐字节恒等仅报告（合法治愈不设硬门）。
# 结构沿用 k506-battery.sh 范式；多文件刀面 ABORT 全清单还原
#（knife-battery-multifile-abort-restore-all-faces 教训）。
set -u
cd "$(git rev-parse --show-toplevel)" || exit 3

# cargo PATH 门（接管/无人值守环境自带 source）
command -v cargo >/dev/null 2>&1 || { [ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"; }
command -v cargo >/dev/null 2>&1 || { echo 'ABORT no-cargo' >&2; exit 5; }

# flock 单驱动门（k492 双驱动双写教训；先到为驱主）
exec 9>.flock-k508-battery
flock -n 9 || { echo 'ABORT another-k508-battery-driver' >&2; exit 4; }

SHIM=crates/engine/src/js_dom_shim
KNIFE_FILES="$SHIM/part02.js $SHIM/part03.js $SHIM/part06.js $SHIM/part15-positional.js"
RUNNER=target/release/zero-wpt-runner
EV=docs/goal/wptfyi-dom/evidence/k508-battery
mkdir -p "$EV/freeze"
LOG() { echo "[k508 $(date '+%T')] $*" >> "$EV/battery.log"; }

# ---- 发射即门（置于 cp 备份前）----
# 逐文件 k508 刀 marker 门（token 按刀面实落变量命名——part06 大写 K 特异）
M02=$(grep -ac '_k508' "$SHIM/part02.js" || true)
M03=$(grep -ac '_k508' "$SHIM/part03.js" || true)
M06=$(grep -ac '_eK508ccf' "$SHIM/part06.js" || true)
M15=$(grep -ac '_k508' "$SHIM/part15-positional.js" || true)
[ "${M02:-0}" -ge 8 ]  || { LOG "ABORT marker-part02=$M02"; exit 6; }
[ "${M03:-0}" -ge 6 ]  || { LOG "ABORT marker-part03=$M03"; exit 6; }
[ "${M06:-0}" -ge 1 ]  || { LOG "ABORT marker-part06=$M06"; exit 6; }
[ "${M15:-0}" -ge 6 ]  || { LOG "ABORT marker-part15=$M15"; exit 6; }
# HEAD 四文件 blob 锚（armA 基线）＋刀≠HEAD 预检（每文件）
declare -A HEAD_BLOB KNIFE_PRE
for F in $KNIFE_FILES; do
  HEAD_BLOB[$F]=$(git cat-file blob "HEAD:$F" | md5sum | cut -c1-8)
  KNIFE_PRE[$F]=$(md5sum "$F" | cut -c1-8)
  [ "${KNIFE_PRE[$F]}" != "${HEAD_BLOB[$F]}" ] || { LOG "ABORT $F knife-equals-head"; exit 6; }
done
LAUNCH_HEAD=$(git rev-parse HEAD)
# 基底稳定锚：engine 域树态（排除本刀四文件行）launch→phaseA 不变
STATUS_HASH=$(git status --porcelain crates/engine | grep -vE 'part02\.js|part03\.js|part06\.js|part15-positional\.js' | LC_ALL=C sort | md5sum | cut -c1-8)

# ---- Phase B0：armB bin 自建（PRE/POST 逐文件 md5 门）----
for F in $KNIFE_FILES; do
  cp "$F" "/tmp/k508-knife-$(basename "$F").bak"
  cp "$F" "$EV/freeze/$(basename "$F")-knife-${KNIFE_PRE[$F]}.js"
done
timeout 1500 ./target/test-guard --per-proc-mem 6 --total-mem 12 --time-limit 1400 -- \
  cargo build --release --bin zero-wpt-runner > "$EV/build-armB.log" 2>&1
rc=$?
if [ $rc -ne 0 ]; then LOG "ABORT armB-build-rc=$rc"; exit 7; fi
for F in $KNIFE_FILES; do
  POST=$(md5sum "$F" | cut -c1-8)
  [ "$POST" = "${KNIFE_PRE[$F]}" ] || { LOG "ABORT armB-drift $F PRE=${KNIFE_PRE[$F]} POST=$POST"; exit 8; }
done
BIN_B=$(md5sum "$RUNNER" | cut -c1-8)
cp "$RUNNER" "$EV/freeze/bin-armB-$BIN_B"
LOG "start armB=$BIN_B knife p02=${KNIFE_PRE[$SHIM/part02.js]} p03=${KNIFE_PRE[$SHIM/part03.js]} p06=${KNIFE_PRE[$SHIM/part06.js]} p15=${KNIFE_PRE[$SHIM/part15-positional.js]} launch_head=$LAUNCH_HEAD status=$STATUS_HASH"

# comm 方向合成自测（GONE=A 独有走 comm -23；NEW=B 独有走 comm -13）
printf 'Fail x.html :: a\nFail x.html :: b\n' > /tmp/k508-selftest-a.txt
printf 'Fail x.html :: a\n' > /tmp/k508-selftest-b.txt
LC_ALL=C comm -23 /tmp/k508-selftest-a.txt /tmp/k508-selftest-b.txt > /tmp/k508-selftest-gone.txt
LC_ALL=C comm -13 /tmp/k508-selftest-a.txt /tmp/k508-selftest-b.txt > /tmp/k508-selftest-new.txt
if [ "$(wc -l < /tmp/k508-selftest-gone.txt)" != "1" ] || [ "$(wc -l < /tmp/k508-selftest-new.txt)" != "0" ]; then
  LOG 'ABORT comm-selftest-fail'; exit 9
fi

restore_knife() {
  local ok=1
  cp /tmp/k508-knife-part02.js.bak "$SHIM/part02.js" || ok=0
  cp /tmp/k508-knife-part03.js.bak "$SHIM/part03.js" || ok=0
  cp /tmp/k508-knife-part06.js.bak "$SHIM/part06.js" || ok=0
  cp /tmp/k508-knife-part15-positional.js.bak "$SHIM/part15-positional.js" || ok=0
  return $((1 - ok))
}

run_leg() { # $1=tag $2=domain $3=filter-or-empty $4=gl $5=expected-bin-md5
  local tag="$1" domain="$2" filter="$3" gl="$4" want_bin="$5"
  local out="$EV/battery-$tag.log"
  local got_bin=$(md5sum "$RUNNER" | cut -c1-8)
  if [ "$got_bin" != "$want_bin" ]; then
    LOG "ABORT leg $tag bin-mismatch got=$got_bin want=$want_bin"; exit 12
  fi
  LOG "leg $tag bin=$got_bin"
  timeout "$((gl + 120))" env ZW_TIMEOUT_MULTIPLIER=3 ./target/test-guard --per-proc-mem 4 --total-mem 8 --time-limit "$gl" -- \
    env ZW_TIMEOUT_MULTIPLIER=3 "$RUNNER" "$domain" ${filter:+"$filter"} > "$out" 2>&1
  LOG "leg $tag EXIT=$? bytes=$(wc -c < "$out")"
}

# ---- Phase B：刀臂四腿 ----
# 腿域＝四刀面消费语料域：template-element（multiple-cases 全通道目标域）、
# custom-elements（part02/03 共享面保脸）、trusted-types（TT sink 既序＋p15 流臂）、
# domparsing（part02 parseFromString/part06 ccf 直域）。
run_leg B1-tmplelem testharness-web-components 'the-template-element/' 1200 "$BIN_B"
run_leg B2-customel testharness-web-components 'custom-elements/' 2580 "$BIN_B"
run_leg B3-ttypes testharness-trusted-types '' 1800 "$BIN_B"
run_leg B4-domparsing testharness-domparsing '' 600 "$BIN_B"
LOG "phase-B done"

# ---- Phase A：四文件暂离（HEAD blob 直写）→ 重建 → 四腿 ----
# 窗内漂移硬门：engine 域树漂移（他席在飞编辑）／HEAD blob 漂移（上游落库）＝假 NEWF 雷。
if [ "$(git status --porcelain crates/engine | grep -vE 'part02\.js|part03\.js|part06\.js|part15-positional\.js' | LC_ALL=C sort | md5sum | cut -c1-8)" != "$STATUS_HASH" ]; then
  LOG 'ABORT phaseA-engine-tree-drift (sibling WIP changed since launch)'; exit 11
fi
if [ -n "$(git diff --name-only "$LAUNCH_HEAD" HEAD -- crates/engine | head -1)" ]; then
  LOG "ABORT phaseA-head-engine-drift launch=$LAUNCH_HEAD now=$(git rev-parse --short HEAD)"; exit 11
fi
for F in $KNIFE_FILES; do
  DRIFT=$(md5sum "$F" | cut -c1-8)
  [ "$DRIFT" = "${KNIFE_PRE[$F]}" ] || { LOG "ABORT phaseA-drift $F=$DRIFT/${KNIFE_PRE[$F]}"; restore_knife; exit 11; }
  NOWBLOB=$(git cat-file blob "HEAD:$F" | md5sum | cut -c1-8)
  [ "$NOWBLOB" = "${HEAD_BLOB[$F]}" ] || { LOG "ABORT phaseA-head-blob-drift $F"; restore_knife; exit 11; }
  git cat-file blob "HEAD:$F" > "$F" || { LOG "ABORT head-blob $F"; restore_knife; exit 6; }
done
if [ "$(md5sum $KNIFE_FILES | awk '{print $1}' | LC_ALL=C sort | md5sum | cut -c1-8)" = "$(printf '%s\n' "${KNIFE_PRE[@]}" | LC_ALL=C sort | md5sum | cut -c1-8)" ]; then
  LOG 'ABORT head-equals-knife-midrun'; restore_knife; exit 6
fi
timeout 1500 ./target/test-guard --per-proc-mem 6 --total-mem 12 --time-limit 1400 -- \
  cargo build --release --bin zero-wpt-runner > "$EV/build-armA.log" 2>&1
rc=$?
if [ $rc -ne 0 ]; then LOG "ABORT armA-build-rc=$rc"; restore_knife; exit 7; fi
BIN_A=$(md5sum "$RUNNER" | cut -c1-8)
if [ "$BIN_A" = "$BIN_B" ]; then LOG 'ABORT armA-bin-identical'; restore_knife; exit 8; fi
LOG "armA-build bin=$BIN_A"
run_leg A1-tmplelem testharness-web-components 'the-template-element/' 1200 "$BIN_A"
run_leg A2-customel testharness-web-components 'custom-elements/' 2580 "$BIN_A"
run_leg A3-ttypes testharness-trusted-types '' 1800 "$BIN_A"
run_leg A4-domparsing testharness-domparsing '' 600 "$BIN_A"
LOG "phase-A done"

# ---- 还原门：四文件回树＋逐文件 marker＋bin 重置冻结件 ----
restore_knife || { LOG 'RESTORE-FAIL cp'; exit 10; }
for F in $KNIFE_FILES; do
  [ "$(md5sum "$F" | cut -c1-8)" = "${KNIFE_PRE[$F]}" ] || { LOG "RESTORE-FAIL $F"; exit 10; }
done
[ "$(grep -ac '_k508' "$SHIM/part02.js")" -ge 8 ] || { LOG 'RESTORE-FAIL marker p02'; exit 10; }
[ "$(grep -ac '_k508' "$SHIM/part03.js")" -ge 6 ] || { LOG 'RESTORE-FAIL marker p03'; exit 10; }
[ "$(grep -ac '_eK508ccf' "$SHIM/part06.js")" -ge 1 ] || { LOG 'RESTORE-FAIL marker p06'; exit 10; }
[ "$(grep -ac '_k508' "$SHIM/part15-positional.js")" -ge 6 ] || { LOG 'RESTORE-FAIL marker p15'; exit 10; }
cp "$EV/freeze/bin-armB-$BIN_B" "$RUNNER"
LOG "restore 4-files OK bin-reset=$BIN_B"

# ---- judge：面级 comm-diff ----
grep -ah '^Fail' "$EV"/battery-A1-tmplelem.log "$EV"/battery-A2-customel.log "$EV"/battery-A3-ttypes.log "$EV"/battery-A4-domparsing.log | LC_ALL=C sort > /tmp/k508-af.txt
grep -ah '^Fail' "$EV"/battery-B1-tmplelem.log "$EV"/battery-B2-customel.log "$EV"/battery-B3-ttypes.log "$EV"/battery-B4-domparsing.log | LC_ALL=C sort > /tmp/k508-bf.txt
LC_ALL=C comm -23 /tmp/k508-af.txt /tmp/k508-bf.txt > "$EV/judge-GONEF.txt"
LC_ALL=C comm -13 /tmp/k508-af.txt /tmp/k508-bf.txt > "$EV/judge-NEWF.txt"
LA=$(cat "$EV"/battery-A1-tmplelem.log "$EV"/battery-A2-customel.log "$EV"/battery-A3-ttypes.log "$EV"/battery-A4-domparsing.log | grep -ac '^\(Pass\|Fail\|Timeout\)')
LB=$(cat "$EV"/battery-B1-tmplelem.log "$EV"/battery-B2-customel.log "$EV"/battery-B3-ttypes.log "$EV"/battery-B4-domparsing.log | grep -ac '^\(Pass\|Fail\|Timeout\)')
PA=$(cat "$EV"/battery-A1-tmplelem.log "$EV"/battery-A2-customel.log "$EV"/battery-A3-ttypes.log "$EV"/battery-A4-domparsing.log | grep -ah '^Pass\|^Fail\|^Timeout' | awk '{print $2}' | LC_ALL=C sort -u | wc -l)
PB=$(cat "$EV"/battery-B1-tmplelem.log "$EV"/battery-B2-customel.log "$EV"/battery-B3-ttypes.log "$EV"/battery-B4-domparsing.log | grep -ah '^Pass\|^Fail\|^Timeout' | awk '{print $2}' | LC_ALL=C sort -u | wc -l)
GMC=$(grep -c 'template-for-multiple-cases' "$EV/judge-GONEF.txt")
# 通道锚按测试名后缀（语料 label 形「<scenario> - <channel>[ with N chunks]」，
# 「 :: 」后是场景标签非通道——前席 ' :: parse' 形恒读 0 假 FAIL，r2 实证后缀锚
# 治愈分布 parse 42/ccf 57/iframe 51/stream 26）。
D_PARSE=$(grep -cE ' - parse($| )' "$EV/judge-GONEF.txt")
D_CCF=$(grep -cE ' - contextualFragment($| )' "$EV/judge-GONEF.txt")
D_IFRAME=$(grep -cE ' - iframe($| )' "$EV/judge-GONEF.txt")
D_STREAM=$(grep -cE ' - stream($| )' "$EV/judge-GONEF.txt")
B2B3=$(cmp -s "$EV/battery-B2-customel.log" "$EV/battery-A2-customel.log" && echo B2-ident || echo B2-differ; cmp -s "$EV/battery-B3-ttypes.log" "$EV/battery-A3-ttypes.log" && echo B3-ident || echo B3-differ)
echo "NEWF=$(wc -l < "$EV/judge-NEWF.txt") GONEF=$(wc -l < "$EV/judge-GONEF.txt") MC-GONE=$GMC/170 D-parse=$D_PARSE D-ccf=$D_CCF D-iframe=$D_IFRAME D-stream=$D_STREAM pagesA=$PA pagesB=$PB linesA=$LA linesB=$LB $B2B3" | tee -a "$EV/battery.log"
grep -ah '^Timeout' "$EV"/battery-A1-tmplelem.log "$EV"/battery-A2-customel.log "$EV"/battery-A3-ttypes.log "$EV"/battery-A4-domparsing.log | awk '{print $2}' | LC_ALL=C sort -u > /tmp/k508-ta.txt
grep -ah '^Timeout' "$EV"/battery-B1-tmplelem.log "$EV"/battery-B2-customel.log "$EV"/battery-B3-ttypes.log "$EV"/battery-B4-domparsing.log | awk '{print $2}' | LC_ALL=C sort -u > /tmp/k508-tb.txt
TDIFF=$(LC_ALL=C comm -3 /tmp/k508-ta.txt /tmp/k508-tb.txt | wc -l)
[ "$(wc -l < "$EV/judge-NEWF.txt")" -eq 0 ] || { LOG "JUDGE-FAIL NEWF>0 see $EV/judge-NEWF.txt"; exit 20; }
[ "${GMC:-0}" -ge 170 ] || { LOG "JUDGE-FAIL MC-GONE=$GMC <170（r2 solo 实证 176＝170 纯接线＋6 空名族，地板留 6 脸抖动余量）see $EV/judge-GONEF.txt"; exit 21; }
[ "${D_PARSE:-0}" -ge 1 ] && [ "${D_CCF:-0}" -ge 1 ] && [ "${D_IFRAME:-0}" -ge 1 ] && [ "${D_STREAM:-0}" -ge 1 ] || { LOG "JUDGE-FAIL channel-anchor parse=$D_PARSE ccf=$D_CCF iframe=$D_IFRAME stream=$D_STREAM"; exit 22; }
[ "$PA" -eq "$PB" ] && [ "$LA" -eq "$LB" ] || { LOG "JUDGE-FAIL parity pagesA=$PA pagesB=$PB linesA=$LA linesB=$LB"; exit 23; }
[ "${TDIFF:-1}" -eq 0 ] || { LOG "JUDGE-FAIL timeout-page-set-diff=$TDIFF"; exit 24; }
LOG 'JUDGE-PASS'
