#!/usr/bin/env bash
# k511 A/B 电池：template-for region end 配对栈式化（两刀面）对拍
#   D1 crates/engine/src/js_dom_shim/part15c-dpu.js _dpuFindTarget region end
#      界定栈式化（end 一律关栈顶不看名；start 形任何名压栈；unclosed 延伸臂不变）
#   D2 crates/engine/src/js_dom_shim/part15-positional.js k438FindMarkerS 同款
#      （stream 面，仅活 PI）
# armA=净 HEAD cb0e579b5（bin 8116dffc，ZW-k511-armA-wt 独立 worktree；与 k509 席
# armA 逐字节相同＝构建确定性互证）；armB=刀 bin（23064dba，ZW-k511-wt）。
# 双臂各自 worktree 跑腿（bin＋语料自包含），无共享树暂离重建 phase——
# A 臂窗内不触碰本席刀树；主 clone 在飞面（k510 三文件／k508-r2 十四行）全隔离。
# 判读门：
#   tf 域   NEWF=0 硬门；GONEF∈[46,50]（solo 实证 48＝四族×5 通道×3 变体 45＋
#           四族 stream 1chunk 3；2 脸抖动余量）；pages/lines parity；
#           Timeout 页集恒等（锚 2 页：navigateerror-dynamic-markup-insertion/
#           customized-builtin-innerhtml）。
#   tt 域   双臂面集＋P/T 计数恒等（域与本刀正交；k509 席在飞 2 脸
#           setTimeout/setInterval default-policy 差在 A/B 同态＝不显影）。
#   rng 域  NEWF=0 且差集⊆已知 wobble 页 Range-mutations-dataChange.html
#           （k507 勘误同页 P-413 行数抖动族）；pages parity＋行数差仅白名单页。
# 历史抽取件（/tmp/k511-*.base|new）只作归因参考不作门（census 代差隔离）。
# 结构沿用 k508-battery.sh 范式；发射 marker 门置于 cp 备份前
#（battery-script-gate-before-backup 教训）；腿级 expected-bin 硬门。
set -u

# cargo PATH 门
command -v cargo >/dev/null 2>&1 || { [ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"; }
command -v cargo >/dev/null 2>&1 || { echo 'ABORT no-cargo' >&2; exit 5; }

# flock 单驱动门（common git dir——两 worktree 共享同一对象库，锁统一）
COMMON_GIT_DIR=$(git rev-parse --path-format=absolute --git-common-dir) \
  || { echo 'ABORT not-in-worktree' >&2; exit 3; }
exec 9>"$COMMON_GIT_DIR/.flock-k511-battery"
flock -n 9 || { echo 'ABORT another-k511-battery-driver' >&2; exit 4; }

WT_B=$(git rev-parse --show-toplevel)                 # 刀树（D1/D2 已应用，脚本所在 worktree）
WT_A="$(dirname "$WT_B")/ZW-k511-armA-wt"             # 净 HEAD cb0e579b5（兄弟目录推导）
EV="$WT_B/docs/goal/wptfyi-dom/evidence/k511-battery"
SHIM=crates/engine/src/js_dom_shim
RUNNER=target/release/zero-wpt-runner
mkdir -p "$EV/freeze"
LOG() { echo "[k511 $(date '+%T')] $*" >> "$EV/battery.log"; }

# ---- 发射即门（置于 cp 备份前）----
# 双臂 bin 冻结件（发射时从各自 target 取，跑腿一律用冻结副本——窗内树态漂移不侵判读）
BIN_A=$(md5sum "$WT_A/$RUNNER" | cut -c1-8)
BIN_B=$(md5sum "$WT_B/$RUNNER" | cut -c1-8)
[ "$BIN_A" != "$BIN_B" ] || { LOG "ABORT bins-identical $BIN_A"; exit 6; }
# 冻结件幂等守卫：同 md5 冻结件已存在则跳过 cp——重发/接管重跑撞「冻结 bin 正被
# 本链前腿执行」的 ETXTBSY（12:48 ABORT freeze-A 实证），且避免覆盖在跑腿的执行件。
if [ -e "$EV/freeze/bin-armA-$BIN_A" ]; then
  [ "$(md5sum "$EV/freeze/bin-armA-$BIN_A" | cut -c1-8)" = "$BIN_A" ] || { LOG 'ABORT freeze-A-corrupt'; exit 6; }
else
  cp "$WT_A/$RUNNER" "$EV/freeze/bin-armA-$BIN_A" || { LOG 'ABORT freeze-A'; exit 6; }
fi
if [ -e "$EV/freeze/bin-armB-$BIN_B" ]; then
  [ "$(md5sum "$EV/freeze/bin-armB-$BIN_B" | cut -c1-8)" = "$BIN_B" ] || { LOG 'ABORT freeze-B-corrupt'; exit 6; }
else
  cp "$WT_B/$RUNNER" "$EV/freeze/bin-armB-$BIN_B" || { LOG 'ABORT freeze-B'; exit 6; }
fi
# 刀面 marker 门（D1 _k511depth、D2 _k511dep——token 按刀面实落变量命名）
MD1=$(grep -ac '_k511depth' "$WT_B/$SHIM/part15c-dpu.js" || true)
MD2=$(grep -ac '_k511dep' "$WT_B/$SHIM/part15-positional.js" || true)
[ "${MD1:-0}" -ge 2 ] || { LOG "ABORT marker-D1=$MD1"; exit 6; }
[ "${MD2:-0}" -ge 2 ] || { LOG "ABORT marker-D2=$MD2"; exit 6; }
# worktree 树态锚（B 树刀面两文件＋engine 域全态；窗内漂移＝ABORT）
KN1=$(md5sum "$WT_B/$SHIM/part15c-dpu.js" | cut -c1-8)
KN2=$(md5sum "$WT_B/$SHIM/part15-positional.js" | cut -c1-8)
ST_HASH=$(cd "$WT_B" && git status --porcelain crates/engine | LC_ALL=C sort | md5sum | cut -c1-8)
LAUNCH_HEAD_B=$(cd "$WT_B" && git rev-parse HEAD)
LAUNCH_HEAD_A=$(cd "$WT_A" && git rev-parse HEAD)
[ "$LAUNCH_HEAD_B" = "$LAUNCH_HEAD_A" ] || { LOG "ABORT head-divergence B=$LAUNCH_HEAD_B A=$LAUNCH_HEAD_A"; exit 6; }
# 对席同域静默门：同域腿交叠＝判读级污染（跨域腿仅 CPU 争抢，恒等门兜）。
# 不排队直接 ABORT（发射席负责择窗重发）。
if pgrep -af 'zero-wpt-runner testharness' 2>/dev/null | grep -v 'bash -c\|eval\|grep' \
   | grep -qE 'the-template-element/|trusted-types|ranges/'; then
  LOG 'ABORT sibling-same-domain-leg-in-flight（择窗重发）'; exit 7
fi
BIN_A_F="$EV/freeze/bin-armA-$BIN_A"
BIN_B_F="$EV/freeze/bin-armB-$BIN_B"
LOG "start armA=$BIN_A armB=$BIN_B knife p15c=$KN1 p15p=$KN2 st=$ST_HASH headB=$LAUNCH_HEAD_B"

# comm 方向合成自测（GONE=A 独有走 comm -23；NEW=B 独有走 comm -13）
printf 'Fail x.html :: a\nFail x.html :: b\n' > /tmp/k511-selftest-a.txt
printf 'Fail x.html :: a\n' > /tmp/k511-selftest-b.txt
LC_ALL=C comm -23 /tmp/k511-selftest-a.txt /tmp/k511-selftest-b.txt > /tmp/k511-selftest-gone.txt
LC_ALL=C comm -13 /tmp/k511-selftest-a.txt /tmp/k511-selftest-b.txt > /tmp/k511-selftest-new.txt
if [ "$(wc -l < /tmp/k511-selftest-gone.txt)" != "1" ] || [ "$(wc -l < /tmp/k511-selftest-new.txt)" != "0" ]; then
  LOG 'ABORT comm-selftest-fail'; exit 9
fi

run_leg() { # $1=tag $2=worktree $3=frozen-bin $4=domain $5=filter-or-empty $6=gl
  local tag="$1" wt="$2" binf="$3" domain="$4" filter="$5" gl="$6"
  local got_bin=$(md5sum "$binf" | cut -c1-8)
  LOG "leg $tag wt=$wt bin=$got_bin"
  ( cd "$wt" && timeout "$((gl + 120))" env ZW_TIMEOUT_MULTIPLIER=3 \
      ./target/test-guard --per-proc-mem 4 --total-mem 8 --time-limit "$gl" -- \
      env ZW_TIMEOUT_MULTIPLIER=3 "$binf" "$domain" ${filter:+"$filter"} \
      > "$EV/battery-$tag.log" 2>&1 )
  LOG "leg $tag EXIT=$? bytes=$(wc -c < "$EV/battery-$tag.log")"
}

# ---- 六腿双臂对拍（A 臂净 HEAD／B 臂刀）----
# r2 修正（r1 aborted：双 worktree 语料树 readdir 序不同→runner 页预算截断点分叉，
# A 臂 80 页 vs B 臂 60 页，判读域失效——wptrunner-page-budget 语境雷）：两臂统一
# 以 $WT_A 为语料场（cwd 同树→同枚举同页序→同预算截断页集；runner 由 cwd 解析
# wpt-data，bin 按臂切换冻结副本）。两树语料内容同源（cp -al 同 inode）。
# 域＝DPU 刀面消费语料域（template-for 全通道目标域＋正交恒等域 trusted-types/
# dom ranges——后者兼收 k507 已知 wobble 页白名单门）。
run_leg A-tf  "$WT_A" "$BIN_A_F" testharness-web-components 'the-template-element/' 1200
run_leg B-tf  "$WT_A" "$BIN_B_F" testharness-web-components 'the-template-element/' 1200
run_leg A-tt  "$WT_A" "$BIN_A_F" testharness-trusted-types '' 1800
run_leg B-tt  "$WT_A" "$BIN_B_F" testharness-trusted-types '' 1800
run_leg A-rng "$WT_A" "$BIN_A_F" testharness-dom 'ranges/' 1200
run_leg B-rng "$WT_A" "$BIN_B_F" testharness-dom 'ranges/' 1200
LOG 'legs done'

# ---- judge ----
# uniq 化（r1 实证 log 页段双写——判定行重复；sort -u 后 comm 计数不失真）
failset() { grep -ah '^Fail' "$@" | LC_ALL=C sort -u; }
verdict() { grep -ah '^\(Pass\|Fail\|Timeout\)' "$@" | LC_ALL=C sort -u | wc -l; }
pages()   { grep -ah '^\(Pass\|Fail\|Timeout\)' "$@" | awk '{print $2}' | LC_ALL=C sort -u | wc -l; }
tpages()  { grep -ah '^Timeout' "$@" | awk '{print $2}' | LC_ALL=C sort -u; }

# tf 域
failset "$EV/battery-A-tf.log" > /tmp/k511-bat-af.txt
failset "$EV/battery-B-tf.log" > /tmp/k511-bat-bf.txt
LC_ALL=C comm -23 /tmp/k511-bat-af.txt /tmp/k511-bat-bf.txt > "$EV/judge-tf-GONEF.txt"
LC_ALL=C comm -13 /tmp/k511-bat-af.txt /tmp/k511-bat-bf.txt > "$EV/judge-tf-NEWF.txt"
# tt 域恒等（面集＋P/T/pages 计数）
failset "$EV/battery-A-tt.log" > /tmp/k511-bat-att.txt
failset "$EV/battery-B-tt.log" > /tmp/k511-bat-btt.txt
LC_ALL=C comm -3 /tmp/k511-bat-att.txt /tmp/k511-bat-btt.txt > "$EV/judge-tt-diff.txt"
# rng 域（差集须⊆白名单页）
failset "$EV/battery-A-rng.log" > /tmp/k511-bat-arng.txt
failset "$EV/battery-B-rng.log" > /tmp/k511-bat-brng.txt
LC_ALL=C comm -13 /tmp/k511-bat-arng.txt /tmp/k511-bat-brng.txt > "$EV/judge-rng-NEWF.txt"
LC_ALL=C comm -23 /tmp/k511-bat-arng.txt /tmp/k511-bat-brng.txt > "$EV/judge-rng-GONEF.txt"
grep -h 'Range-mutations-dataChange' "$EV/judge-rng-NEWF.txt" "$EV/judge-rng-GONEF.txt" > /tmp/k511-bat-rng-wl.txt || true
RNG_OUTSIDE=$(LC_ALL=C comm -23 <(LC_ALL=C sort -u "$EV/judge-rng-NEWF.txt" "$EV/judge-rng-GONEF.txt") <(LC_ALL=C sort -u /tmp/k511-bat-rng-wl.txt) | wc -l)

LA_TF=$(verdict "$EV/battery-A-tf.log"); LB_TF=$(verdict "$EV/battery-B-tf.log")
PA_TF=$(pages  "$EV/battery-A-tf.log"); PB_TF=$(pages  "$EV/battery-B-tf.log")
tpages "$EV/battery-A-tf.log" > /tmp/k511-bat-ta.txt
tpages "$EV/battery-B-tf.log" > /tmp/k511-bat-tb.txt
TDIFF=$(LC_ALL=C comm -3 /tmp/k511-bat-ta.txt /tmp/k511-bat-tb.txt | wc -l)
GONE_TF=$(wc -l < "$EV/judge-tf-GONEF.txt")
NEW_TF=$(wc -l  < "$EV/judge-tf-NEWF.txt")
TT_D=$(wc -l < "$EV/judge-tt-diff.txt")
RNG_NEW=$(wc -l < "$EV/judge-rng-NEWF.txt")
PA_TT=$(pages "$EV/battery-A-tt.log"); PB_TT=$(pages "$EV/battery-B-tt.log")
PA_RG=$(pages "$EV/battery-A-rng.log"); PB_RG=$(pages "$EV/battery-B-rng.log")
echo "GONEF-tf=$GONE_TF NEWF-tf=$NEW_TF pagesA=$PA_TF pagesB=$PB_TF linesA=$LA_TF linesB=$LB_TF TDIFF=$TDIFF tt-diff=$TT_D rng-outside-wl=$RNG_OUTSIDE rng-new=$RNG_NEW pagesTT=$PA_TT/$PB_TT pagesRNG=$PA_RG/$PB_RG" | tee -a "$EV/battery.log"

# 窗内树态漂移门（判读前终检——窗内他席动 B 树 engine 域＝判读作废）
NOW_ST=$(cd "$WT_B" && git status --porcelain crates/engine | LC_ALL=C sort | md5sum | cut -c1-8)
NOW_KN1=$(md5sum "$WT_B/$SHIM/part15c-dpu.js" | cut -c1-8)
NOW_KN2=$(md5sum "$WT_B/$SHIM/part15-positional.js" | cut -c1-8)
[ "$NOW_ST" = "$ST_HASH" ] || { LOG "JUDGE-ABORT tree-drift st=$NOW_ST/$ST_HASH"; exit 11; }
[ "$NOW_KN1" = "$KN1" ] && [ "$NOW_KN2" = "$KN2" ] || { LOG 'JUDGE-ABORT knife-drift'; exit 11; }

[ "$NEW_TF" -eq 0 ] || { LOG "JUDGE-FAIL NEWF-tf=$NEW_TF see $EV/judge-tf-NEWF.txt"; exit 20; }
[ "$GONE_TF" -ge 40 ] && [ "$GONE_TF" -le 60 ] || { LOG "JUDGE-FAIL GONEF-tf=$GONE_TF ∉[40,60]（solo mc 域实证 48；电池预算页集先验不可靠）see $EV/judge-tf-GONEF.txt"; exit 21; }
# 页集 multiset 恒等硬门（r2：同树同页序后两臂页集必须逐页恒等）
grep '^\(Pass\|Fail\|Timeout\)' "$EV/battery-A-tf.log" | awk '{print $2}' | LC_ALL=C sort > /tmp/k511-bat-afpages.txt
grep '^\(Pass\|Fail\|Timeout\)' "$EV/battery-B-tf.log" | awk '{print $2}' | LC_ALL=C sort > /tmp/k511-bat-bfpages.txt
PAGEDIFF=$(LC_ALL=C comm -3 /tmp/k511-bat-afpages.txt /tmp/k511-bat-bfpages.txt | wc -l)
grep -c 'template-for-multiple-cases' /tmp/k511-bat-bfpages.txt >/dev/null || { LOG 'JUDGE-FAIL mc-page-absent-in-B（预算页集未含 GONE 主域页）'; exit 26; }
[ "$PAGEDIFF" -eq 0 ] || { LOG "JUDGE-FAIL tf-page-multiset-diff=$PAGEDIFF（r1 页序预算分叉复发）"; exit 26; }
[ "$PA_TF" -eq "$PB_TF" ] && [ "$LA_TF" -eq "$LB_TF" ] || { LOG "JUDGE-FAIL tf-parity pages=$PA_TF/$PB_TF lines=$LA_TF/$LB_TF"; exit 22; }
[ "$TDIFF" -eq 0 ] || { LOG "JUDGE-FAIL tf-timeout-page-set-diff=$TDIFF"; exit 23; }
[ "$TT_D" -eq 0 ] || { LOG "JUDGE-FAIL tt-arm-diff=$TT_D see $EV/judge-tt-diff.txt"; exit 24; }
[ "$PA_TT" -eq "$PB_TT" ] || { LOG "JUDGE-FAIL tt-pages-parity=$PA_TT/$PB_TT"; exit 24; }
[ "$RNG_OUTSIDE" -eq 0 ] || { LOG "JUDGE-FAIL rng-diff-outside-whitelist=$RNG_OUTSIDE"; exit 25; }
[ "$PA_RG" -eq "$PB_RG" ] || { LOG "JUDGE-FAIL rng-pages-parity=$PA_RG/$PB_RG"; exit 25; }
LOG 'JUDGE-PASS'
