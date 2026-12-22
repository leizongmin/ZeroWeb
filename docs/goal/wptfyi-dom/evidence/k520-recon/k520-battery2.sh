#!/usr/bin/env bash
# k520 电池 v2（attempt-2 wcpre 速死勘误链：孤儿 POST wc 腿复用 + csspre 复用 + 补跑 wcpre/csspost）。
# PRE=/tmp/k520-pre-runner（f9c40105，attempt-2 同字节）；POST=target/release（f5b639da，
# 孤儿腿 /proc/exe md5 已核同字节）。16 核机，wcpre 与孤儿腿并发各占 1 核。
# 验收同 v1：wc NEW-F=0 NEW-tout=0；css NEW=0 GONE=0 tout=0（目标页双侧排除）。
set -u
cd "$(git rev-parse --show-toplevel)" || exit 1
export PATH="$HOME/.cargo/bin:$PATH"
EV=docs/goal/wptfyi-dom/evidence/k520-recon
LOG="$EV/battery-k520.log"
RUNNER=./target/release/zero-wpt-runner
PRE_BIN=/tmp/k520-pre-runner
EXCL='Document-caretPositionFromPoint\.tentative\.html'
lines() { local n; n=$(grep -acE '^(Pass|Fail|Timeout)' "$1" 2>/dev/null); echo "${n:-0}"; }

exec 9>"$EV/.flock-k520-battery"
# 孤儿 POST wc 腿经 v1 继承 fd 持锁中——有界等待锁释放（其后无并发窗）。
if ! flock -w 3600 9; then echo "BATTERY-ABORT: lock wait timeout $(date +%H:%M:%S)" | tee -a "$LOG"; exit 3; fi

POST_BIN=$(md5sum "$RUNNER" | cut -d' ' -f1)
PRE_MD5=$(md5sum "$PRE_BIN" | cut -d' ' -f1)
[ "$PRE_MD5" = "f9c4010581fc8afb9517d77998df6506" ] || { echo "BATTERY-ABORT: PRE bin drift $PRE_MD5" | tee -a "$LOG"; exit 5; }
[ "$POST_BIN" = "f5b639dac8b3053b874b6383ec5a631f" ] || { echo "BATTERY-ABORT: POST bin drift $POST_BIN" | tee -a "$LOG"; exit 5; }
echo "k520 battery v2 resume $(date +%H:%M:%S) PRE=$PRE_MD5 POST=$POST_BIN" | tee -a "$LOG"

export ZW_TIMEOUT_MULTIPLIER=3
run() { # $1=tag $2=bin $3=channel $4=filter $5=limit $6=outlog
  local out="$6"
  # 9>&-：腿子树不继承 battery flock——脚本身死锁即释放，防孤儿持锁复发（v1 事故根因）。
  timeout $(($5 + 120)) ./target/test-guard --per-proc-mem 4 --total-mem 8 --time-limit "$5" -- \
    "$2" "$3" "$4" > "$out" 2>&1 9>&-
  echo "RUN $1 rc=$? lines=$(lines "$out")" | tee -a "$LOG"
}
judge() { # $1=tag $2=新log $3=基线log $4=排除正则(可空)
  local tag="$1" new="$2" old="$3" excl="$4"
  if [ -n "$excl" ]; then
    grep -a '^Fail' "$new" | sed 's/^Fail //' | grep -avE "$excl" | sort > "$EV/$tag.new.f" || true
    grep -a '^Timeout' "$new" | sed 's/^Timeout //' | grep -avE "$excl" | sort > "$EV/$tag.new.t" || true
    grep -a '^Fail' "$old" | sed 's/^Fail //' | grep -avE "$excl" | sort > "$EV/$tag.old.f" || true
    grep -a '^Timeout' "$old" | sed 's/^Timeout //' | grep -avE "$excl" | sort > "$EV/$tag.old.t" || true
  else
    grep -a '^Fail' "$new" | sed 's/^Fail //' | sort > "$EV/$tag.new.f" || true
    grep -a '^Timeout' "$new" | sed 's/^Timeout //' | sort > "$EV/$tag.new.t" || true
    grep -a '^Fail' "$old" | sed 's/^Fail //' | sort > "$EV/$tag.old.f" || true
    grep -a '^Timeout' "$old" | sed 's/^Timeout //' | sort > "$EV/$tag.old.t" || true
  fi
  # 无 local：NEWF/GONEF/NEWT 需泄漏到调用方（v1 同约定）。
  NEWF=$(comm -23 "$EV/$tag.new.f" "$EV/$tag.old.f" | wc -l)
  GONEF=$(comm -13 "$EV/$tag.new.f" "$EV/$tag.old.f" | wc -l)
  NEWT=$(comm -23 "$EV/$tag.new.t" "$EV/$tag.old.t" | wc -l)
  echo "JUDGE $tag NEW-F=$NEWF GONE-F=$GONEF NEW-tout=$NEWT" | tee -a "$LOG"
}

# ── 1. wcpre（attempt-2 速死补跑，PRE bin）──
run wcpre "$PRE_BIN" testharness-web-components '' 3400 "$EV/base-wc-pre-k520.log"
if [ "$(lines "$EV/base-wc-pre-k520.log")" -eq 0 ]; then
  echo "BATTERY-ABORT: wcpre leg empty（速死复现，须 dmesg/环境排查）$(date +%H:%M:%S)" | tee -a "$LOG"; exit 6
fi

# ── 2. csspre 复用（attempt-2 已跑 389 行，PRE bin 同字节）──
CSL=$(lines "$EV/base-cssshadow-pre-k520.log")
if [ "$CSL" -lt 100 ]; then
  run csspre "$PRE_BIN" testharness-css-shadow '' 850 "$EV/base-cssshadow-pre-k520.log"
  CSL=$(lines "$EV/base-cssshadow-pre-k520.log")
fi
if [ "$CSL" -eq 0 ]; then echo "BATTERY-ABORT: csspre empty $(date +%H:%M:%S)" | tee -a "$LOG"; exit 6; fi
echo "PRE-DONE $(date +%H:%M:%S) wc=$(lines "$EV/base-wc-pre-k520.log") css=$CSL（csspre 为 attempt-2 复用腿）" | tee -a "$LOG"

# ── 3. 孤儿 POST wc 腿等待/复用（attempt-2 遗孤，exe md5 已核 f5b639da）──
ORPHAN_PID="${K520_ORPHAN_PID:-}"
for i in $(seq 1 240); do
  if [ -n "$ORPHAN_PID" ] && ! kill -0 "$ORPHAN_PID" 2>/dev/null; then break; fi
  if [ -z "$ORPHAN_PID" ]; then
    ORPHAN_PID=$(pgrep -f 'zero-wpt-runne[r] testharness-web-components' | head -1)
  fi
  sleep 10
done
if [ "$(lines "$EV/wc-k520.log")" -eq 0 ]; then
  echo "BATTERY-ABORT: 孤儿 wc 腿无产出，回退自跑 $(date +%H:%M:%S)" | tee -a "$LOG"
  run wc "$RUNNER" testharness-web-components '' 3400 "$EV/wc-k520.log"
fi
if [ "$(lines "$EV/wc-k520.log")" -eq 0 ]; then echo "BATTERY-ABORT: POST wc empty $(date +%H:%M:%S)" | tee -a "$LOG"; exit 6; fi
echo "POST-wc-DONE $(date +%H:%M:%S) wc=$(lines "$EV/wc-k520.log")（attempt-2 孤儿腿 exe=POST bin 已核）" | tee -a "$LOG"

# ── 4. cssshadow POST 腿 ──
run cssshadow "$RUNNER" testharness-css-shadow '' 850 "$EV/cssshadow-k520.log"
if [ "$(lines "$EV/cssshadow-k520.log")" -eq 0 ]; then echo "BATTERY-ABORT: POST css empty $(date +%H:%M:%S)" | tee -a "$LOG"; exit 6; fi

# ── 5. 判读 + 门 ──
judge wc "$EV/wc-k520.log" "$EV/base-wc-pre-k520.log" 'zz-k520-'
WCF_NEW=$NEWF; WCF_GONE=$GONEF; WCT_NEW=$NEWT
judge css "$EV/cssshadow-k520.log" "$EV/base-cssshadow-pre-k520.log" "$EXCL"
CSS_NEW=$NEWF; CSS_GONE=$GONEF; CSS_T_NEW=$NEWT

if [ "$WCF_NEW" -ne 0 ]; then
  echo "BATTERY-FAIL: wc NEW-F=$WCF_NEW" | tee -a "$LOG"
  comm -23 "$EV/wc.new.f" "$EV/wc.old.f" | tee -a "$LOG"; exit 10
fi
if [ "$WCT_NEW" -ne 0 ]; then echo "BATTERY-FAIL: wc NEW-tout=$WCT_NEW" | tee -a "$LOG"; exit 12; fi
if [ "$CSS_NEW" -ne 0 ] || [ "$CSS_GONE" -ne 0 ]; then
  echo "BATTERY-FAIL: css 面集漂移 NEW=$CSS_NEW GONE=$CSS_GONE" | tee -a "$LOG"
  echo "-- css NEW faces --" | tee -a "$LOG"; comm -23 "$EV/css.new.f" "$EV/css.old.f" | tee -a "$LOG"
  echo "-- css GONE faces --" | tee -a "$LOG"; comm -13 "$EV/css.new.f" "$EV/css.old.f" | tee -a "$LOG"
  exit 10
fi
if [ "$CSS_T_NEW" -ne 0 ]; then echo "BATTERY-FAIL: css NEW-tout=$CSS_T_NEW" | tee -a "$LOG"; exit 12; fi
echo "BATTERY-PASS $(date +%H:%M:%S)" | tee -a "$LOG"
