#!/bin/bash
# k367.2 fix verify: PI guard in part03 _write arm.
# Expect: probe records=1; PI mutation row Pass; stream-* pages keep battery gains.
cd "$(git rev-parse --show-toplevel)" || exit 9
W=/tmp/k367b-work
echo "fix-verify start $(date '+%T')" > $W/fixverify-k367-2.log
make testharness-dom FILTER=zz-bat367-pi-probe TIME_LIMIT=300 > $W/fv2-probe.log 2> $W/fv2-probe.err
echo "probe exit=$? $(LC_ALL=C grep -a -o 'PROBE records=[0-9]*' $W/fv2-probe.log | head -1) $(date '+%T')" >> $W/fixverify-k367-2.log
make testharness-dom FILTER=processing-instruction-attributes TIME_LIMIT=600 > $W/fv2-pi.log 2> $W/fv2-pi.err
echo "pi exit=$? FailRows=$(LC_ALL=C grep -a -c '^Fail' $W/fv2-pi.log) $(date '+%T')" >> $W/fixverify-k367-2.log
LC_ALL=C grep -a 'mutation from html-parser' $W/fv2-pi.log | head -1 >> $W/fixverify-k367-2.log
make testharness-domparsing FILTER=stream- TIME_LIMIT=900 > $W/fv2-stream.log 2> $W/fv2-stream.err
echo "stream exit=$? P=$(LC_ALL=C grep -a -c '^Pass' $W/fv2-stream.log) F=$(LC_ALL=C grep -a -c '^Fail' $W/fv2-stream.log) $(date '+%T')" >> $W/fixverify-k367-2.log
touch $W/fixverify-k367-2-done.marker
echo "fix-verify done $(date '+%T')" >> $W/fixverify-k367-2.log
