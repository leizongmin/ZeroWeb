#!/bin/bash
# k467 judge — base vs cur per-page P/F multiset comm（EXIT 双门＋方向自测）
# 判读纪律：judge-multiset-diff-two-traps（multiset 键控）＋battery-judge-comm-direction-synthetic-selftest
BASE=${1:-/tmp/k467-battery-base.log}
CUR=${2:-/tmp/k467-battery-cur.log}
OUT=${3:-/tmp/k467-judge-out.txt}
extract() {
  LC_ALL=C awk '
    /^Pass / {sub(/^Pass[ \t]+/, ""); print "P\t" $0}
    /^Fail / {sub(/^Fail[ \t]+/, "");  print "F\t" $0}
    /^T[ \t]/ {print "T\t" $0}
  ' "$1" | LC_ALL=C sort -u
}
selftest() {
  local d=$(mktemp -d)
  printf 'Fail a :: X\nPass a :: Y\nFail a :: W\nEXIT=0\n' > "$d/b.log"
  printf 'Pass a :: X\nFail a :: Z\nEXIT=0\n' > "$d/c.log"
  local r
  r=$("$0" "$d/b.log" "$d/c.log" "$d/out.txt" 2>/dev/null; cat "$d/out.txt")
  local ok=1
  echo "$r" | LC_ALL=C grep -q "FLIP-F-P.*a :: X$" || { echo "SELFTEST-FAIL: FLIP X missing"; ok=0; }
  echo "$r" | LC_ALL=C grep -q "VANISH-F.*a :: W$" || { echo "SELFTEST-FAIL: VANISH W missing"; ok=0; }
  echo "$r" | LC_ALL=C grep -q "NEW-F.*a :: Z$" || { echo "SELFTEST-FAIL: NEW-F Z missing"; ok=0; }
  rm -rf "$d"
  [ "$ok" = 1 ] && echo "SELFTEST-PASS"
}
if [ "$1" = "--selftest" ]; then selftest; exit 0; fi
{
echo "K467-JUDGE $(date '+%H:%M:%S')"
for f in "$BASE" "$CUR"; do
  if [ ! -f "$f" ] || ! LC_ALL=C grep -aq "^EXIT=" "$f"; then
    echo "VOID-NO-EXIT: $f"
    exit 1
  fi
done
echo "base=$(LC_ALL=C grep -a '^EXIT=' "$BASE" | tail -1) cur=$(LC_ALL=C grep -a '^EXIT=' "$CUR" | tail -1)"
extract "$BASE" > /tmp/k467-base.pf
extract "$CUR" > /tmp/k467-cur.pf
LC_ALL=C awk -F'\t' '{print $1"\t"$2}' /tmp/k467-base.pf | LC_ALL=C sort -u > /tmp/k467-base.keys
LC_ALL=C awk -F'\t' '{print $1"\t"$2}' /tmp/k467-cur.pf | LC_ALL=C sort -u > /tmp/k467-cur.keys
echo "base P=$(LC_ALL=C grep -ac '^P' /tmp/k467-base.keys) F=$(LC_ALL=C grep -ac '^F' /tmp/k467-base.keys) T=$(LC_ALL=C grep -ac '^T' /tmp/k467-base.keys)"
echo "cur  P=$(LC_ALL=C grep -ac '^P' /tmp/k467-cur.keys) F=$(LC_ALL=C grep -ac '^F' /tmp/k467-cur.keys) T=$(LC_ALL=C grep -ac '^T' /tmp/k467-cur.keys)"
echo "--- GONE-F（base F、cur 非 F）——FLIP=F→P 翻绿；VANISH=F 蒸发（须归因） ---"
LC_ALL=C comm -23 /tmp/k467-base.keys /tmp/k467-cur.keys | LC_ALL=C grep '^F' > /tmp/k467.gonef
while IFS=$'\t' read -r _ k; do
  if LC_ALL=C grep -qF "P	${k#F	}" /tmp/k467-cur.keys; then echo "FLIP-F-P: ${k#F	}"
  else echo "VANISH-F: ${k#F	}"; fi
done < /tmp/k467.gonef
echo "--- NEW-F（cur F、base 非 F）——回归候选，逐条归因 ---"
LC_ALL=C comm -13 /tmp/k467-base.keys /tmp/k467-cur.keys | LC_ALL=C grep '^F' | LC_ALL=C sed 's/^F\t/NEW-F: /'
echo "--- GONE-P / NEW-P（页面枚举/覆盖churn） ---"
LC_ALL=C comm -23 /tmp/k467-base.keys /tmp/k467-cur.keys | LC_ALL=C grep '^P' | head -20
LC_ALL=C comm -13 /tmp/k467-base.keys /tmp/k467-cur.keys | LC_ALL=C grep '^P' | head -20
} > "$OUT" 2>&1
echo "judge-written: $OUT"
