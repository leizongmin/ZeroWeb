#!/usr/bin/env bash
# k512 C 组 A/B 电池（shadow-dom 几何域）：armA=HEAD（A组落地态）vs armB=工作树
#（C 组刀全量：piercing + P1 shadow-internal handle 身份 + P2 drain 后 stale 回落）。
# 腿 S = sd 池通道全量（10 页 render-coupled）；腿 W = wc 通道 shadow-dom/ 过滤
#（127 页，含 45 个几何 API 消费页——P1 身份域暴露面）。
# 协议：diff 冻结→stash→armA 构建→bin 冻结→stash pop 字节核验→armB 构建→bin
# 冻结→逐腿静窗门（对席 runner 两轮缺席）→judge 多重集 diff（GONEF=治愈/NEWF=回归）。
set -u
cd "$(git rev-parse --show-toplevel)" || exit 1
export PATH="$HOME/.cargo/bin:$PATH"
EV=docs/goal/wptfyi-dom/evidence/k512-c-battery
mkdir -p "$EV"
LOG() { echo "[$(date '+%FT%T%z')] $*" | tee -a "$EV/battery-summary.txt"; }
exec 9>.flock-k512-battery
flock -n 9 || { LOG "ABORT flock-busy"; exit 3; }

LOG "C-BATTERY START HEAD=$(git rev-parse --short HEAD)"

# ── 阶段 1：冻结工作树 diff（C 组刀全量）→ stash → armA 构建 ──
git diff > "$EV/c-group-worktree.patch"
git diff | md5sum | cut -c1-8 > "$EV/c-group-worktree.patch.md5"
STASHED=$(git stash push -m k512c-battery-armA -- crates/ | head -1)
[ -f "$EV/c-group-worktree.patch" ] || { git stash pop 2>/dev/null; LOG "ABORT freeze-missing"; exit 7; }
LOG "STASH-OK lines=$(wc -l < "$EV/c-group-worktree.patch") patchmd5=$(cat "$EV/c-group-worktree.patch.md5")"

timeout 1200 ./target/test-guard --per-proc-mem 6 --total-mem 12 --time-limit 1100 -- \
  cargo build --release --bin zero-wpt-runner > "$EV/build-armA.log" 2>&1
rc=$?
if [ $rc -ne 0 ]; then
  git stash pop || true
  LOG "ABORT armA-build-rc=$rc (stash restored)"
  exit 7
fi
BIN_A="$EV/zero-wpt-runner.armA"
cp target/release/zero-wpt-runner "$BIN_A"
MD5_A=$(md5sum "$BIN_A" | cut -c1-8)
LOG "ARMA-BUILT md5=$MD5_A"

# ── 阶段 2：stash pop 字节核验 → armB 构建 ──
POP_OUT=$(git stash pop 2>&1 | tail -2)
NOW_MD5=$(git diff | md5sum | cut -c1-8)
[ "$NOW_MD5" = "$(cat "$EV/c-group-worktree.patch.md5")" ] || { LOG "ABORT pop-byte-mismatch now=$NOW_MD5 want=$(cat "$EV/c-group-worktree.patch.md5") out=$POP_OUT"; exit 8; }
LOG "POP-VERIFIED bytes-match=$NOW_MD5"

timeout 1200 ./target/test-guard --per-proc-mem 6 --total-mem 12 --time-limit 1100 -- \
  cargo build --release --bin zero-wpt-runner > "$EV/build-armB.log" 2>&1
rc=$?
[ $rc -eq 0 ] || { LOG "ABORT armB-build-rc=$rc"; exit 7; }
BIN_B="$EV/zero-wpt-runner.armB"
cp target/release/zero-wpt-runner "$BIN_B"
MD5_B=$(md5sum "$BIN_B" | cut -c1-8)
[ "$MD5_A" != "$MD5_B" ] || { LOG "ABORT bins-identical md5=$MD5_B"; exit 8; }
LOG "ARMB-BUILT md5=$MD5_B markerP1=$(LC_ALL=C grep -ac 'handle_view_stale_rect' "$BIN_B")"

# ── 阶段 3：逐腿静窗门（对席 runner 进程连续两轮缺席才放行）──
WTPID() { pgrep -f 'zero-wpt-runner' 2>/dev/null; }
quiet_gate() { # $1=腿名
  local round=0 busy=1
  while [ $round -lt 240 ]; do
    busy=0
    for p in $(WTPID); do
      local c=$(readlink /proc/$p/cwd 2>/dev/null)
      case "$c" in
        "$PWD") ;;                       # 本席 own 树=允许（不该发生，腿串行）
        "") busy=1 ;;                    # cmdline/cwd 读空=归属未知=不可放行
        *) busy=1 ;;
      esac
    done
    if [ $busy -eq 0 ]; then
      sleep 30
      busy=0
      for p in $(WTPID); do
        local c=$(readlink /proc/$p/cwd 2>/dev/null)
        case "$c" in
          "$PWD") ;;
          "") busy=1 ;;
          *) busy=1 ;;
        esac
      done
      [ $busy -eq 0 ] && { LOG "QUIET-OK leg=$1 round=$round"; return 0; }
    fi
    round=$((round + 1))
    [ $((round % 10)) -eq 0 ] && LOG "QUIET-WAIT leg=$1 round=$round busy=$busy"
    sleep 30
  done
  LOG "ABORT quiet-timeout leg=$1"
  return 1
}

run_leg() { # $1=臂 $2=腿名 $3=bin路径 $4=channel $5=filter $6=gl
  quiet_gate "$2" || return 1
  local out="$EV/leg-$1-$2.log"
  local binmd5=$(md5sum "$3" | cut -c1-8)
  LOG "LEG-START $1-$2 bin=$binmd5"
  timeout $(($6 + 120)) ./target/test-guard --per-proc-mem 4 --total-mem 8 --time-limit "$6" -- \
    env ZW_TIMEOUT_MULTIPLIER=3 "$3" "$4" "$5" > "$out" 2>&1
  local rc=$?
  local P=$(LC_ALL=C grep -ac '^Pass' "$out"); local F=$(LC_ALL=C grep -ac '^Fail' "$out"); local T=$(LC_ALL=C grep -ac '^Timeout' "$out")
  LOG "LEG-DONE $1-$2 rc=$rc P/F/T=$P $F $T bytes=$(wc -c < "$out") binmd5=$binmd5"
}

run_leg A sd-pool "$BIN_A" testharness-shadow-dom 'shadow-dom/' 1800
run_leg B sd-pool "$BIN_B" testharness-shadow-dom 'shadow-dom/' 1800
run_leg A wc-shadow "$BIN_A" testharness-web-components 'shadow-dom/' 2700
run_leg B wc-shadow "$BIN_B" testharness-web-components 'shadow-dom/' 2700

# ── 阶段 4：judge 多重集 diff（合成自测内嵌）──
# 方向约定：armA=基线、armB=刀；GONEF=F(仅A)=治愈面；NEWF=F(仅B)=回归面。
J="$EV/judge"
mkdir -p "$J"
# 合成自试跑：方向验证（内存 battery-judge-comm-direction-synthetic-selftest）
printf 'Fail p1.html :: t1\nPass p1.html :: t2\n' > "$J/syn-a.log"
printf 'Pass p1.html :: t1\nFail p1.html :: t3\n' > "$J/syn-b.log"
grep -ahE '^(Pass|Fail|Timeout) ' "$J/syn-a.log" | sed -E 's/ :: /|:: /' | sort > "$J/syn-a.key"
grep -ahE '^(Pass|Fail|Timeout) ' "$J/syn-b.log" | sed -E 's/ :: /|:: /' | sort > "$J/syn-b.key"
comm -23 "$J/syn-a.key" "$J/syn-b.key" | grep -ac '^Fail' > "$J/syn-gonef"
comm -13 "$J/syn-a.key" "$J/syn-b.key" | grep -ac '^Fail' > "$J/syn-newf"
[ "$(cat "$J/syn-gonef")" = "1" ] && [ "$(cat "$J/syn-newf")" = "1" ] || { LOG "ABORT judge-selftest gonef=$(cat "$J/syn-gonef") newf=$(cat "$J/syn-newf")"; exit 9; }
LOG "JUDGE-SELFTEST-OK (GONEF/NEWF 方向锁定)"

judge() { # $1=腿名
  local a="$EV/leg-A-$1.log" b="$EV/leg-B-$1.log"
  [ -f "$a" ] && [ -f "$b" ] || { LOG "JUDGE-SKIP $1 (leg missing)"; return; }
  grep -ahE '^(Pass|Fail|Timeout) ' "$a" | sed -E 's/ :: /|:: /' | sort > "$J/a-$1.key"
  grep -ahE '^(Pass|Fail|Timeout) ' "$b" | sed -E 's/ :: /|:: /' | sort > "$J/b-$1.key"
  local ta=$(wc -l < "$J/a-$1.key") tb=$(wc -l < "$J/b-$1.key")
  comm -23 "$J/a-$1.key" "$J/b-$1.key" | grep -aE '^Fail' > "$J/gonef-$1.txt"
  comm -23 "$J/a-$1.key" "$J/b-$1.key" | grep -acE '^Fail' > "$J/gonef-$1.n"
  comm -13 "$J/a-$1.key" "$J/b-$1.key" | grep -aE '^Fail' > "$J/newf-$1.txt"
  comm -13 "$J/a-$1.key" "$J/b-$1.key" | grep -acE '^Fail' > "$J/newf-$1.n"
  # 整页死亡盲区（memory: judge-newf-blind-to-page-timeout）：行数 parity 门——
  # A/B 判定行数不等 = 有页 Timeout 截尾，fail-set 恒等不可信，逐页标记。
  [ "$ta" = "$tb" ] || LOG "JUDGE-LINES-PARITY-BREAK $1 A=$ta B=$tb (整页截尾盲区——NEWF/GONEF 需逐页核对)"
  LOG "JUDGE $1 A=$ta B=$tb GONEF=$(cat "$J/gonef-$1.n") NEWF=$(cat "$J/newf-$1.n")"
}

judge sd-pool
judge wc-shadow
LOG 'ALL-DONE-k512-c-battery'
