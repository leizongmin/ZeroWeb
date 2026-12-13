#!/bin/bash
# k368 battery: BASE (knife_commit^ part03) vs NEW (knife_commit part03), 5 legs each arm.
# Legs: dp (judge: expect exactly stream-html-sanitizer.html AAA 2 rows F->P),
#       tt/san (part14 setHTMLUnsafe face insurance), wc/dom (documentElement face insurance).
# Gate asserts (battery-k368.sh <knife_commit>):
#   1. tree clean (no WIP) -- k367 part15 must be committed first (BATTERY-GATE 11:40).
#   2. <knife_commit> touched-file set contains part03.js below.
# k367 bytes (if committed) sit in BOTH arms = A/B diff self-cancel; no flip needed.
# Arms share one sequential script; part03 flip between arms; bin md5 bound per leg.
cd "$(git rev-parse --show-toplevel)" || exit 9
W=/tmp/k368-work
KNIFE_FILES="crates/engine/src/js_dom_shim/part03.js"
KC=$1
[ -n "$KC" ] || { echo "usage: battery-k368.sh <knife_commit>" >&2; exit 9; }

# gate 1: tree clean
DIRTY=$(git status --short | grep -v '^??' | wc -l)
[ "$DIRTY" = "0" ] || { echo "tree dirty ($DIRTY) -- commit knives first, abort" >&2; exit 8; }
# gate 2: knife commit contains part03.js
git diff-tree --no-commit-id --name-only -r "$KC" | grep -q "^$KNIFE_FILES$" \
  || { echo "knife commit does not touch $KNIFE_FILES, abort" >&2; exit 8; }

BASE_REF=$(git rev-parse "$KC^") || exit 7

mkdir -p $W
touch $W/k368-battery-inflight.marker
touch /tmp/k367-work/k368-battery-inflight.marker

arm() {
  local tag=$1
  echo "== k368 $tag arm start $(date '+%T')" >> $W/k368-battery.log
  for leg in dp tt san wc dom; do
    echo "LEG-START $tag-$leg $(date '+%T')" >> $W/k368-battery.log
    case $leg in
      dp)  T=1800; M=testharness-domparsing ;;
      tt)  T=1800; M=testharness-trusted-types ;;
      san) T=1800; M=testharness-sanitizer-api ;;
      wc)  T=2400; M=testharness-web-components ;;
      dom) T=3600; M=testharness-dom ;;
    esac
    make "$M" TIME_LIMIT=$T > $W/k368-$tag-$leg.log 2> $W/k368-$tag-$leg.err
    echo $? > $W/k368-$tag-$leg.exit
    echo "LEG-END $tag-$leg $(date '+%T') exit=$(cat $W/k368-$tag-$leg.exit) bin=$(md5sum target/release/zero-wpt-runner | cut -d' ' -f1)" >> $W/k368-battery.log
  done
}

echo "k368 battery start $(date +%s) pid=$$ knife=$KC base=$BASE_REF" > $W/k368-battery.log
git checkout "$BASE_REF" -- $KNIFE_FILES || exit 8
arm base
git checkout "$KC" -- $KNIFE_FILES || exit 8
arm new
git checkout HEAD -- $KNIFE_FILES
touch $W/k368-all-done.marker
rm -f /tmp/k367-work/k368-battery-inflight.marker $W/k368-battery-inflight.marker
echo "k368 all-done $(date '+%T')" >> $W/k368-battery.log
