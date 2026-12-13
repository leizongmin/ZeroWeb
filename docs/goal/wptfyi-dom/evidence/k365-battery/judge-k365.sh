#!/bin/bash
# k365 judgment: per-leg counts + changed-set comm multiset diffs (base vs new).
cd "${K365_WORK:-/tmp/k363-work}" || exit 9
EX='^(Pass|Fail|Timeout)'
for leg in dp tt wc dom; do
  for side in base new; do
    LC_ALL=C grep -a "$EX" k365-$side-$leg.log | sed 's/ :: .*/ ::/' > /dev/null 2>&1
    LC_ALL=C grep -a '^Pass' k365-$side-$leg.log > j-$side-$leg-P.txt
    LC_ALL=C grep -a '^Fail' k365-$side-$leg.log > j-$side-$leg-F.txt
    LC_ALL=C grep -a '^Timeout' k365-$side-$leg.log > j-$side-$leg-T.txt
  done
  echo "== $leg: base P=$(wc -l < j-base-$leg-P.txt) F=$(wc -l < j-base-$leg-F.txt) T=$(wc -l < j-base-$leg-T.txt) | new P=$(wc -l < j-new-$leg-P.txt) F=$(wc -l < j-new-$leg-F.txt) T=$(wc -l < j-new-$leg-T.txt)"
  # changed sets (sorted multiset diff)
  LC_ALL=C sort j-base-$leg-F.txt > j-base-$leg-F.s; LC_ALL=C sort j-new-$leg-F.txt > j-new-$leg-F.s
  LC_ALL=C sort j-base-$leg-T.txt > j-base-$leg-T.s; LC_ALL=C sort j-new-$leg-T.txt > j-new-$leg-T.s
  LC_ALL=C sort j-base-$leg-P.txt > j-base-$leg-P.s; LC_ALL=C sort j-new-$leg-P.txt > j-new-$leg-P.s
  echo "-- F removed (base-only):"; LC_ALL=C comm -23 j-base-$leg-F.s j-new-$leg-F.s | sed 's/domparsing\///;s/web-components\///;s/\/.*html :: / :: /' | sort | uniq -c | awk '{printf "   %s %s\n", $1, substr($0, index($0,$2))}' | head -50
  echo "-- F added (new-only):"; LC_ALL=C comm -13 j-base-$leg-F.s j-new-$leg-F.s | head -20
  echo "-- T diff lines: $(LC_ALL=C comm -3 j-base-$leg-T.s j-new-$leg-T.s | wc -l)"
done
