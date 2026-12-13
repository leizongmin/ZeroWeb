#!/bin/bash
# bat367 chain bisect for PI P2F: probe record multiplicity at 4 chain states.
# State A = BASE (chain reversed), B = A + c833a7151, C = B + d86fd45c7, D = NEW (HEAD).
cd "$(git rev-parse --show-toplevel)" || exit 9
W=/tmp/k367b-work
SHIM=crates/engine/src/js_dom_shim
FILES="$SHIM/part01.js $SHIM/part03.js $SHIM/part04.js $SHIM/part05.js $SHIM/part06.js $SHIM/part15-positional.js"
echo "bisect start $(date '+%T') HEAD=$(git rev-parse HEAD --short)" > $W/bisect-pi.log

# State A: reverse whole chain
for c in c3ded7421 d86fd45c7 c833a7151; do
  git show $c -- $SHIM/ | git apply -R || { echo "rev $c FAIL" >> $W/bisect-pi.log; exit 8; }
done
make testharness-dom FILTER=zz-bat367-pi-probe TIME_LIMIT=300 > $W/probe-A.log 2>> $W/bisect-pi.err
echo "A exit=$? $(LC_ALL=C grep -a -o 'PROBE records=[0-9]*' $W/probe-A.log | head -1) $(date '+%T')" >> $W/bisect-pi.log

# State B: forward-apply c833a7151
git show c833a7151 -- $SHIM/ | git apply || { echo "fwd k367 FAIL" >> $W/bisect-pi.log; exit 8; }
make testharness-dom FILTER=zz-bat367-pi-probe TIME_LIMIT=300 > $W/probe-B.log 2>> $W/bisect-pi.err
echo "B exit=$? $(LC_ALL=C grep -a -o 'PROBE records=[0-9]*' $W/probe-B.log | head -1) $(date '+%T')" >> $W/bisect-pi.log

# State C: forward-apply d86fd45c7
git show d86fd45c7 -- $SHIM/ | git apply || { echo "fwd k367b FAIL" >> $W/bisect-pi.log; exit 8; }
make testharness-dom FILTER=zz-bat367-pi-probe TIME_LIMIT=300 > $W/probe-C.log 2>> $W/bisect-pi.err
echo "C exit=$? $(LC_ALL=C grep -a -o 'PROBE records=[0-9]*' $W/probe-C.log | head -1) $(date '+%T')" >> $W/bisect-pi.log

# State D: restore HEAD (= chain + foreign knives on these files)
git checkout HEAD -- $FILES
make testharness-dom FILTER=zz-bat367-pi-probe TIME_LIMIT=300 > $W/probe-D.log 2>> $W/bisect-pi.err
echo "D exit=$? $(LC_ALL=C grep -a -o 'PROBE records=[0-9]*' $W/probe-D.log | head -1) $(date '+%T')" >> $W/bisect-pi.log
touch $W/bisect-pi-done.marker
echo "bisect done $(date '+%T')" >> $W/bisect-pi.log
