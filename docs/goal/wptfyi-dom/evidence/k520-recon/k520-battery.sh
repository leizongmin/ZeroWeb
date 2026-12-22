#!/usr/bin/env bash
# k520 电池（刀k520 缺陷 A：block-mixed 匿名片段盒 rect 覆写 + 片段 inline 元素无盒）。
# PRE=/tmp/k520-pre-runner（HEAD~1 字节现建 f9c40105）、POST=target/release（HEAD=833b74b7e
# 现建 f5b639da，solo 锚 13P/1F）。两相串行单驱动。
# 验收：wc NEW-F=0 NEW-tout=0（GONE 信息性，翻绿脸允许）；
#       cssshadow NEW-F=0 GONE-F=0 NEW-tout=0（目标页 Document-caretPositionFromPoint
#       .tentative.html 两侧同施排除——翻绿脸归 solo 锚管，恒等门只守其余面）。
set -u
cd "$(git rev-parse --show-toplevel)" || exit 1
export PATH="$HOME/.cargo/bin:$PATH"
EV=docs/goal/wptfyi-dom/evidence/k520-recon
LOG="$EV/battery-k520.log"
RUNNER=./target/release/zero-wpt-runner
PRE_BIN=/tmp/k520-pre-runner
EXCL='Document-caretPositionFromPoint\.tentative\.html'

exec 9>"$EV/.flock-k520-battery"
if ! flock -n 9; then echo "BATTERY-ABORT: lock held $(date +%H:%M:%S)" | tee -a "$LOG"; exit 3; fi

POST_BIN=$(md5sum "$RUNNER" | cut -d' ' -f1)
PRE_MD5=$(md5sum "$PRE_BIN" | cut -d' ' -f1)
EXP_POST="${K520_EXPECT_BIN:-}"
if [ -z "$EXP_POST" ] || [ "$POST_BIN" != "$EXP_POST" ]; then
  echo "BATTERY-ABORT: POST bin drift got=$POST_BIN exp=$EXP_POST $(date +%H:%M:%S)" | tee -a "$LOG"; exit 5
fi
INFLIGHT=0
for _pid in $(pgrep -x zero-wpt-runner 2>/dev/null; pgrep -x test-guard 2>/dev/null); do
  _cwd=$(readlink "/proc/$_pid/cwd" 2>/dev/null || true)
  if [ "$_cwd" = "$PWD" ]; then INFLIGHT=1; break; fi
done
if [ "$INFLIGHT" = "1" ]; then echo "BATTERY-ABORT: runner inflight (this clone)" | tee -a "$LOG"; exit 4; fi

echo "k520 battery start $(date +%H:%M:%S) PRE=$PRE_MD5 POST=$POST_BIN" | tee -a "$LOG"

export ZW_TIMEOUT_MULTIPLIER=3
run() { # $1=tag $2=bin $3=channel $4=filter $5=limit $6=outlog
  local out="$6"
  timeout $(($5 + 120)) ./target/test-guard --per-proc-mem 4 --total-mem 8 --time-limit "$5" -- \
    "$2" "$3" "$4" > "$out" 2>&1
  echo "RUN $1 rc=$? lines=$(LC_ALL=C grep -acE '^(Pass|Fail|Timeout)' "$out")" | tee -a "$LOG"
}
judge() { # $1=tag $2=新log $3=基线log $4=排除正则(两侧同施,可空)
  local tag="$1" new="$2" old="$3" excl="$4"
  if [ -n "$excl" ]; then
    LC_ALL=C grep -a '^Fail' "$new" | sed 's/^Fail //' | grep -avE "$excl" | sort > "$EV/$tag.new.f" || true
    LC_ALL=C grep -a '^Timeout' "$new" | sed 's/^Timeout //' | grep -avE "$excl" | sort > "$EV/$tag.new.t" || true
    LC_ALL=C grep -a '^Fail' "$old" | sed 's/^Fail //' | grep -avE "$excl" | sort > "$EV/$tag.old.f" || true
    LC_ALL=C grep -a '^Timeout' "$old" | sed 's/^Timeout //' | grep -avE "$excl" | sort > "$EV/$tag.old.t" || true
  else
    LC_ALL=C grep -a '^Fail' "$new" | sed 's/^Fail //' | sort > "$EV/$tag.new.f" || true
    LC_ALL=C grep -a '^Timeout' "$new" | sed 's/^Timeout //' | sort > "$EV/$tag.new.t" || true
    LC_ALL=C grep -a '^Fail' "$old" | sed 's/^Fail //' | sort > "$EV/$tag.old.f" || true
    LC_ALL=C grep -a '^Timeout' "$old" | sed 's/^Timeout //' | sort > "$EV/$tag.old.t" || true
  fi
  NEWF=$(comm -23 "$EV/$tag.new.f" "$EV/$tag.old.f" | wc -l)
  GONEF=$(comm -13 "$EV/$tag.new.f" "$EV/$tag.old.f" | wc -l)
  NEWT=$(comm -23 "$EV/$tag.new.t" "$EV/$tag.old.t" | wc -l)
  echo "JUDGE $tag NEW-F=$NEWF GONE-F=$GONEF NEW-tout=$NEWT" | tee -a "$LOG"
}

# ── PRE 腿（当前代际现采基线，PRE bin=HEAD~1 字节）──
run wcpre "$PRE_BIN" testharness-web-components '' 3400 "$EV/base-wc-pre-k520.log"
run csspre "$PRE_BIN" testharness-css-shadow '' 850 "$EV/base-cssshadow-pre-k520.log"
WCL=$(LC_ALL=C grep -acE '^(Pass|Fail|Timeout)' "$EV/base-wc-pre-k520.log" 2>/dev/null || echo 0)
CSL=$(LC_ALL=C grep -acE '^(Pass|Fail|Timeout)' "$EV/base-cssshadow-pre-k520.log" 2>/dev/null || echo 0)
if [ "$WCL" -eq 0 ] || [ "$CSL" -eq 0 ]; then
  echo "BATTERY-ABORT: PRE leg empty wc=$WCL css=$CSL（基建失败非判读信号）$(date +%H:%M:%S)" | tee -a "$LOG"; exit 6
fi
echo "PRE-DONE $(date +%H:%M:%S) wc=$WCL css=$CSL" | tee -a "$LOG"

# ── POST 腿（刀面 bin）+ 判读 ──
run wc "$RUNNER" testharness-web-components '' 3400 "$EV/wc-k520.log"
if [ "$(LC_ALL=C grep -acE '^(Pass|Fail|Timeout)' "$EV/wc-k520.log" 2>/dev/null || echo 0)" -eq 0 ]; then
  echo "BATTERY-ABORT: POST wc leg empty（基建失败非判读信号）$(date +%H:%M:%S)" | tee -a "$LOG"; exit 6
fi
judge wc "$EV/wc-k520.log" "$EV/base-wc-pre-k520.log" ''
WCF_NEW=$NEWF; WCF_GONE=$GONEF; WCT_NEW=$NEWT
run cssshadow "$RUNNER" testharness-css-shadow '' 850 "$EV/cssshadow-k520.log"
if [ "$(LC_ALL=C grep -acE '^(Pass|Fail|Timeout)' "$EV/cssshadow-k520.log" 2>/dev/null || echo 0)" -eq 0 ]; then
  echo "BATTERY-ABORT: POST css leg empty（基建失败非判读信号）$(date +%H:%M:%S)" | tee -a "$LOG"; exit 6
fi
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
