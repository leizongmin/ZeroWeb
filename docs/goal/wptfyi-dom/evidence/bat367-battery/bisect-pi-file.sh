#!/bin/bash
# File-level bisect inside c833a7151: which part file's hunk adds the extra emissions.
# States: A + part01 + partX for X in 03 04 05 06 15, probe each.
cd "$(git rev-parse --show-toplevel)" || exit 9
W=/tmp/k367b-work
SHIM=crates/engine/src/js_dom_shim
FILES="$SHIM/part01.js $SHIM/part03.js $SHIM/part04.js $SHIM/part05.js $SHIM/part06.js $SHIM/part15-positional.js"
echo "file-bisect start $(date '+%T')" > $W/bisect-pi-file.log

for c in c3ded7421 d86fd45c7 c833a7151; do
  git show $c -- $SHIM/ | git apply -R || { echo "rev $c FAIL" >> $W/bisect-pi-file.log; exit 8; }
done

for X in part03 part04 part05 part06 part15-positional; do
  git show c833a7151 -- $SHIM/part01.js | git apply || { echo "part01 FAIL" >> $W/bisect-pi-file.log; git checkout HEAD -- $FILES; exit 8; }
  git show c833a7151 -- $SHIM/$X.js | git apply || { echo "$X FAIL" >> $W/bisect-pi-file.log; git checkout HEAD -- $FILES; exit 8; }
  make testharness-dom FILTER=zz-bat367-pi-probe TIME_LIMIT=300 > $W/probe-f-$X.log 2>> $W/bisect-pi-file.err
  echo "$X exit=$? $(LC_ALL=C grep -a -o 'PROBE records=[0-9]*' $W/probe-f-$X.log | head -1) $(date '+%T')" >> $W/bisect-pi-file.log
  git checkout HEAD -- $FILES
done
touch $W/bisect-pi-file-done.marker
echo "file-bisect done $(date '+%T')" >> $W/bisect-pi-file.log
