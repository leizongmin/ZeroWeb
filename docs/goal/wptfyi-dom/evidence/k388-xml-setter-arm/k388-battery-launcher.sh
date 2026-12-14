#!/bin/bash
# k388 电池 A/B：四语料串行双腿。A=k385b r2 bin 16af2779（HEAD cf1f9ee7e 字节＝刀前基线），
# B=k388 r3 bin bf0d2409（Edit A/B/C＋E1/E2/E3-helper＋k200 嫁接＋part04 笔误修）。
# 语料序＝san（主战场）→ dp → tt → dom；zz-k388 探针已 sweep 出语料（/tmp/k388-probes-backup）。
set -u
REPO=/home/lei/work/ZeroWeb-3
OUT=/tmp/k388bat
mkdir -p "$OUT"
ABIN=/tmp/zwrt-k385b-knife-r2-bin
BBIN=/tmp/zwrt-k388-knife-r3-bin
leg() { # $1=arm $2=bin $3=corpus $4=cap
  {
    echo "launcher-pid=$$"
    echo "arm=$1 corpus=$3"
    echo "bin-md5=$(md5sum "$2" | cut -d' ' -f1)"
    echo "head=$(git -C "$REPO" rev-parse HEAD)"
    echo "start=$(date '+%F %T')"
  } > "$OUT/launch-$1-$3.txt"
  "$REPO/target/test-guard" --per-proc-mem 6 --total-mem 12 --time-limit "$4" -- \
    "$2" "testharness-$3" > "$OUT/$3-$1.log" 2>&1
  echo "done rc=$? at $(date '+%F %T')" >> "$OUT/launch-$1-$3.txt"
}
leg A /tmp/zwrt-k385b-knife-r2-bin sanitizer-api 1800
leg B "$BBIN" sanitizer-api 1800
leg A /tmp/zwrt-k385b-knife-r2-bin domparsing 1800
leg B "$BBIN" domparsing 1800
leg A /tmp/zwrt-k385b-knife-r2-bin trusted-types 3600
leg B "$BBIN" trusted-types 3600
leg A /tmp/zwrt-k385b-knife-r2-bin dom 1800
leg B "$BBIN" dom 1800
echo "K388-B2R-DONE $(date '+%F %T')" >> "$OUT/DONE.txt"
echo "K388-B2R-DONE $(date '+%F %T')"
