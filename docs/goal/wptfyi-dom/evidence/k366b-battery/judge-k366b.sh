#!/bin/bash
# k366b battery judge: per-leg BASE vs NEW multiset comm of Pass/Fail/Timeout rows.
# Usage: judge-k366b.sh <leg>   e.g. judge-k366b.sh dp
LC_ALL=C
W=/tmp/k366b-work
leg=$1
b=$W/k366b-base-$leg.log
n=$W/k366b-new-$leg.log
for side in b n; do
  f=${!side}
  LC_ALL=C awk '/^(Pass|Fail|Timeout) /{print}' "$f" | LC_ALL=C sort > "$f.jrows"
done
echo "== leg $leg =="
for cls in Pass Fail Timeout; do
  nb=$(grep -c "^$cls " "$b.jrows"); nn=$(grep -c "^$cls " "$n.jrows")
  echo "$cls: base=$nb new=$nn"
done
echo "-- NEW-only rows (appeared in NEW arm) --"
LC_ALL=C comm -13 "$b.jrows" "$n.jrows" | awk '{print substr($0,1,160)}' | head -40
echo "-- BASE-only rows (vanished in NEW arm) --"
LC_ALL=C comm -23 "$b.jrows" "$n.jrows" | awk '{print substr($0,1,160)}' | head -40
