#!/bin/bash
# bat367 NEW2 terminal arm: 5 legs on fixed tree (k367.2 PI guard in part03 _write arm).
cd "$(git rev-parse --show-toplevel)" || exit 9
W=/tmp/k367b-work
DIRTY=$(git status --short | grep -v '^??' | wc -l)
[ "$DIRTY" = "1" ] || { echo "expected exactly 1 dirty path (part03 fix), got $DIRTY -- abort" >&2; exit 8; }
git status --short | grep -v '^??' | grep -q 'part03.js' || { echo "dirty path is not part03.js -- abort" >&2; exit 8; }
echo "NEW2 arm start $(date '+%T') HEAD=$(git rev-parse HEAD --short)" > $W/bat367-new2.log
for leg in dp tt san wc dom; do
  echo "LEG-START new2-$leg $(date '+%T')" >> $W/bat367-new2.log
  case $leg in
    dp)  T=1800; M=testharness-domparsing ;;
    tt)  T=1800; M=testharness-trusted-types ;;
    san) T=1800; M=testharness-sanitizer-api ;;
    wc)  T=2400; M=testharness-web-components ;;
    dom) T=3600; M=testharness-dom ;;
  esac
  make "$M" TIME_LIMIT=$T > $W/bat367-new2-$leg.log 2> $W/bat367-new2-$leg.err
  echo $? > $W/bat367-new2-$leg.exit
  echo "LEG-END new2-$leg $(date '+%T') exit=$(cat $W/bat367-new2-$leg.exit) bin=$(md5sum target/release/zero-wpt-runner | cut -d' ' -f1)" >> $W/bat367-new2.log
done
touch $W/bat367-new2-done.marker
echo "NEW2 all-done $(date '+%T')" >> $W/bat367-new2.log
