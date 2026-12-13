#!/bin/bash
# k365 battery: BASE (pre-knife f095b9903 shim) vs NEW (knife 29adc1b4c shim), 4 legs each arm.
# Legs: dp (judge: expect exactly stream-html-sanitizer 36 rows F->P), wc/dom/tt (insurance: zero drift).
# Arms share one sequential script; file flip between arms; bin md5 bound per leg.
cd "$(git rev-parse --show-toplevel)" || exit 9
W=/tmp/k363-work
P=crates/engine/src/js_dom_shim/part15-positional.js
L=crates/engine

arm() {
  local tag=$1
  echo "== k365 $tag arm start $(date '+%T')" >> $W/k365-battery.log
  for leg in dp tt wc dom; do
    echo "LEG-START $tag-$leg $(date '+%T')" >> $W/k365-battery.log
    case $leg in
      dp)  T=1800; M=testharness-domparsing ;;
      tt)  T=1800; M=testharness-trusted-types ;;
      wc)  T=2400; M=testharness-web-components ;;
      dom) T=3600; M=testharness-dom ;;
    esac
    make "$M" TIME_LIMIT=$T > $W/k365-$tag-$leg.log 2> $W/k365-$tag-$leg.err
    echo $? > $W/k365-$tag-$leg.exit
    echo "LEG-END $tag-$leg $(date '+%T') exit=$(cat $W/k365-$tag-$leg.exit) bin=$(md5sum target/release/zero-wpt-runner | cut -d' ' -f1)" >> $W/k365-battery.log
  done
}

echo "k365 battery start $(date +%s) pid=$$" > $W/k365-battery.log
git checkout f095b9903 -- $P || exit 8
arm base
git checkout 29adc1b4c -- $P || exit 8
arm new
git checkout HEAD -- $P
touch $W/k365-all-done.marker
echo "k365 all-done $(date '+%T')" >> $W/k365-battery.log
