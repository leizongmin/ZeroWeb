#!/bin/bash
# landed-tt judgment: multiset comm vs base-tt + jrows md5 vs new2b-tt
W=/tmp/k366b-work
L=$W/k366b-landed-tt.log
[ -f "$L" ] || { echo "no landed-tt log"; exit 9; }
ex() { LC_ALL=C awk '/^(Pass|Fail|Timeout) /' "$1" | LC_ALL=C sort; }
ex "$L" > /tmp/k366b-work/landed-tt.rows
ex "$W/k366b-base-tt.log" > /tmp/k366b-work/base-tt.rows
ex "$W/k366b-new2b-tt.log" > /tmp/k366b-work/new2b-tt.rows
echo "== counts (landed / base / new2b)"
for f in landed-tt base-tt new2b-tt; do
  printf '%s: ' $f
  awk '/^Pass /{p++} /^Fail /{f++} /^Timeout /{t++} END{printf "%dP/%dF/%dT\n", p+0, f+0, t+0}' /tmp/k366b-work/$f.rows
done
echo "== jrows md5 (landed vs new2b vs base)"
md5sum /tmp/k366b-work/{landed-tt,new2b-tt,base-tt}.rows
echo "== landed-only (vs base)"
comm -13 /tmp/k366b-work/base-tt.rows /tmp/k366b-work/landed-tt.rows | head -30
echo "== base-only (vs landed)"
comm -23 /tmp/k366b-work/base-tt.rows /tmp/k366b-work/landed-tt.rows | head -30
echo "== landed vs new2b comm both"
comm -3 /tmp/k366b-work/new2b-tt.rows /tmp/k366b-work/landed-tt.rows | head -30
echo "== exit"
cat "$W/k366b-landed-tt.exit" 2>/dev/null || echo "no exit file"
