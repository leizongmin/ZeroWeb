#!/bin/bash
# bat367 battery: BASE (HEAD minus k367 chain on 6 shim files) vs NEW (HEAD), 5 legs each arm.
# Knife chain: c833a7151 (k367 main: part01/03/04/05/06/15) -> d86fd45c7 (k367b: part06)
#              -> c3ded7421 (k367.1: part06). Intervening foreign knives (k371/k307-k310)
#              touch the same files, so BASE must be HEAD with ONLY the chain reverse-applied
#              (not a file checkout of c833a7151^).
# Judgment domain: dp leg (stream-html-pending-text ~22 rows F->P expected);
#                  tt/san/wc/dom insurance legs.
cd "$(git rev-parse --show-toplevel)" || exit 9
W=/tmp/k367b-work
SHIM=crates/engine/src/js_dom_shim
FILES="$SHIM/part01.js $SHIM/part03.js $SHIM/part04.js $SHIM/part05.js $SHIM/part06.js $SHIM/part15-positional.js"
KCS_NEWEST_FIRST="c3ded7421 d86fd45c7 c833a7151"
EXPECT_TIP=2284d85fea810ea045a3e20ad5b821c860715e5d
MARK=_mo_any_wants_char_old_deep

DIRTY=$(git status --short | grep -v '^??' | wc -l)
[ "$DIRTY" = "0" ] || { echo "tree dirty ($DIRTY) -- abort" >&2; exit 8; }
[ "$(git rev-parse HEAD)" = "$EXPECT_TIP" ] || { echo "HEAD moved: $(git rev-parse HEAD) -- abort" >&2; exit 8; }
[ -f $W/solo-new-done.marker ] || { echo "solo NEW face not confirmed -- abort" >&2; exit 8; }

arm() {
  local tag=$1
  echo "== bat367 $tag arm start $(date '+%T')" >> $W/bat367-battery.log
  for leg in dp tt san wc dom; do
    echo "LEG-START $tag-$leg $(date '+%T')" >> $W/bat367-battery.log
    case $leg in
      dp)  T=1800; M=testharness-domparsing ;;
      tt)  T=1800; M=testharness-trusted-types ;;
      san) T=1800; M=testharness-sanitizer-api ;;
      wc)  T=2400; M=testharness-web-components ;;
      dom) T=3600; M=testharness-dom ;;
    esac
    make "$M" TIME_LIMIT=$T > $W/bat367-$tag-$leg.log 2> $W/bat367-$tag-$leg.err
    echo $? > $W/bat367-$tag-$leg.exit
    echo "LEG-END $tag-$leg $(date '+%T') exit=$(cat $W/bat367-$tag-$leg.exit) bin=$(md5sum target/release/zero-wpt-runner | cut -d' ' -f1)" >> $W/bat367-battery.log
  done
}

echo "bat367 battery start $(date +%s) pid=$$ HEAD=$(git rev-parse HEAD)" > $W/bat367-battery.log
touch $W/bat367-inflight.marker

# ---- BASE arm: reverse-apply chain (newest first) ----
for c in $KCS_NEWEST_FIRST; do
  git show $c -- $SHIM/ | git apply -R || {
    echo "REVERSE-APPLY $c FAILED -- abort" >> $W/bat367-battery.log
    git checkout HEAD -- $FILES; exit 8; }
done
N=$(grep -c "$MARK" $SHIM/part01.js || true)
[ "$N" = "0" ] || { echo "BASE marker present x$N -- abort" >> $W/bat367-battery.log; git checkout HEAD -- $FILES; exit 8; }
echo "BASE tree bytes ready $(date '+%T')" >> $W/bat367-battery.log
arm base
echo "BASE bin marker grep: $(grep -a -c "$MARK" target/release/zero-wpt-runner || echo 0)" >> $W/bat367-battery.log

# ---- NEW arm: restore HEAD bytes ----
git checkout HEAD -- $FILES
N=$(grep -c "$MARK" $SHIM/part01.js || true)
[ "$N" -ge 1 ] || { echo "NEW marker absent -- abort" >> $W/bat367-battery.log; exit 8; }
echo "NEW tree bytes ready $(date '+%T')" >> $W/bat367-battery.log
arm new
echo "NEW bin marker grep: $(grep -a -c "$MARK" target/release/zero-wpt-runner || echo 0)" >> $W/bat367-battery.log

git checkout HEAD -- $FILES
touch $W/bat367-all-done.marker
rm -f $W/bat367-inflight.marker
echo "bat367 all-done $(date '+%T')" >> $W/bat367-battery.log
