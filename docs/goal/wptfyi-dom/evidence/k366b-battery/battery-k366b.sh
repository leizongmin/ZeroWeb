#!/bin/bash
# k366b battery: BASE (pre-knife shim 0c567df31) vs NEW (knife a36144fbf), 5 legs each arm.
# Legs: dp (judge: expect exactly stream-html-custom-element-sanitizer 20 rows F->P),
#       tt/san (part14 setHTMLUnsafe face insurance), wc/dom (part04 replaceWith face insurance).
# Arms share one sequential script; file flip between arms; bin md5 bound per leg.
cd "$(git rev-parse --show-toplevel)" || exit 9
W=/tmp/k366b-work
P4=crates/engine/src/js_dom_shim/part04.js
P14=crates/engine/src/js_dom_shim/part14-trusted-sinks.js
BASE=0c567df3183745d5923a5d5194e0357b31e52d8b
NEW=a36144fbf3f8677c9255227ffd1c8b41f1111e88

arm() {
  local tag=$1
  echo "== k366b $tag arm start $(date '+%T')" >> $W/k366b-battery.log
  for leg in dp tt san wc dom; do
    echo "LEG-START $tag-$leg $(date '+%T')" >> $W/k366b-battery.log
    case $leg in
      dp)  T=1800; M=testharness-domparsing ;;
      tt)  T=1800; M=testharness-trusted-types ;;
      san) T=1800; M=testharness-sanitizer-api ;;
      wc)  T=2400; M=testharness-web-components ;;
      dom) T=3600; M=testharness-dom ;;
    esac
    make "$M" TIME_LIMIT=$T > $W/k366b-$tag-$leg.log 2> $W/k366b-$tag-$leg.err
    echo $? > $W/k366b-$tag-$leg.exit
    echo "LEG-END $tag-$leg $(date '+%T') exit=$(cat $W/k366b-$tag-$leg.exit) bin=$(md5sum target/release/zero-wpt-runner | cut -d' ' -f1)" >> $W/k366b-battery.log
  done
}

echo "k366b battery start $(date +%s) pid=$$" > $W/k366b-battery.log
git checkout $BASE -- $P4 $P14 || exit 8
arm base
git checkout $NEW -- $P4 $P14 || exit 8
arm new
git checkout HEAD -- $P4 $P14
touch $W/k366b-all-done.marker
echo "k366b all-done $(date '+%T')" >> $W/k366b-battery.log
