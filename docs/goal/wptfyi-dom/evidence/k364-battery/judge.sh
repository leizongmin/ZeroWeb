#!/bin/bash
# k364 changed-set judge: BASE vs NEW per leg (multiset F/T diff + P delta)
W=/tmp/k363-work
for tag in dp tt imp cors san sri quirk; do
  b=$W/base-$tag.log; n=$W/k364-$tag.log
  [ -f "$b" ] && [ -f "$n" ] || { echo "== $tag: logs missing"; continue; }
  LC_ALL=C grep -a '^Fail' "$b" | LC_ALL=C sort > $W/j-$tag.baseF
  LC_ALL=C grep -a '^Fail' "$n" | LC_ALL=C sort > $W/j-$tag.newF
  LC_ALL=C grep -a '^Timeout' "$b" | LC_ALL=C sort > $W/j-$tag.baseT
  LC_ALL=C grep -a '^Timeout' "$n" | LC_ALL=C sort > $W/j-$tag.newT
  fixed=$(comm -23 $W/j-$tag.baseF $W/j-$tag.newF | wc -l)
  newred=$(comm -13 $W/j-$tag.baseF $W/j-$tag.newF | wc -l)
  tfix=$(comm -23 $W/j-$tag.baseT $W/j-$tag.newT | wc -l)
  tnew=$(comm -13 $W/j-$tag.baseT $W/j-$tag.newT | wc -l)
  bp=$(LC_ALL=C grep -ac '^Pass' "$b"); np=$(LC_ALL=C grep -ac '^Pass' "$n")
  echo "== $tag: P $bp->$np | F -$fixed/+$newred | T -$tfix/+$tnew"
  echo "-- F fixed:"; comm -23 $W/j-$tag.baseF $W/j-$tag.newF | head -40
  echo "-- F newred:"; comm -13 $W/j-$tag.baseF $W/j-$tag.newF | head -10
  echo "-- T fixed:"; comm -23 $W/j-$tag.baseT $W/j-$tag.newT | head -8
  echo "-- T new:"; comm -13 $W/j-$tag.baseT $W/j-$tag.newT | head -8
done
echo "JUDGE-RULES: dp changed-set == mxss 30 rows F->P only; tt confined navigate-006/Window-sink/create-policy; imp 6 pages; cors 2; san/sri/quirk EMPTY"
