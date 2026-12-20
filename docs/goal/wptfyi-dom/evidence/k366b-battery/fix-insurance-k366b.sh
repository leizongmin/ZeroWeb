#!/bin/bash
# k366b2 fix insurance: re-run 4 insurance legs on FIXED bytes (bin 1008c79a, tree=HEAD+part13 fix).
# Judge legs against battery BASE logs (base arm bytes unchanged by fix).
cd "$(git rev-parse --show-toplevel)" || exit 9
W=/tmp/k366b-work
echo "k366b2 fix-insurance start $(date +%s) pid=$$" > $W/k366b2-insurance.log
for leg in san tt wc dom; do
  echo "LEG-START $leg $(date '+%T')" >> $W/k366b2-insurance.log
  case $leg in
    san) T=1800; M=testharness-sanitizer-api ;;
    tt)  T=1800; M=testharness-trusted-types ;;
    wc)  T=2400; M=testharness-web-components ;;
    dom) T=3600; M=testharness-dom ;;
  esac
  make "$M" TIME_LIMIT=$T > $W/k366b-new2-$leg.log 2> $W/k366b-new2-$leg.err
  echo $? > $W/k366b-new2-$leg.exit
  echo "LEG-END $leg $(date '+%T') exit=$(cat $W/k366b-new2-$leg.exit) bin=$(md5sum target/release/zero-wpt-runner | cut -d' ' -f1)" >> $W/k366b2-insurance.log
done
touch $W/k366b2-all-done.marker
echo "k366b2 all-done $(date '+%T')" >> $W/k366b2-insurance.log
