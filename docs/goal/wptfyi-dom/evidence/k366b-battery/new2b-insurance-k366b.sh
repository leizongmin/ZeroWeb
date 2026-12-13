#!/bin/bash
# k366b-new2b: clean re-run of tt+san insurance legs on fix bytes (bin 1008c79a).
# Incident context: sibling double-writer collision garbled k366b-new2-{tt,san,wc}.*
# (quarantined). Unique filenames + flock guard so a stray duplicate instance
# fails fast instead of garbling output again.
W=/tmp/k366b-work
exec 9>"$W/k366b-new2b.lock"
flock -n 9 || { echo "another new2b instance holds the lock, abort" >&2; exit 91; }
cd "$(git rev-parse --show-toplevel)" || exit 9
echo "k366b-new2b start $(date +%s) pid=$$" > "$W/new2b-insurance.log"
for leg in tt san; do
  case $leg in
    tt)  T=1800; M=testharness-trusted-types ;;
    san) T=1800; M=testharness-sanitizer-api ;;
  esac
  echo "LEG-START $leg $(date '+%T')" >> "$W/new2b-insurance.log"
  make "$M" TIME_LIMIT=$T > "$W/k366b-new2b-$leg.log" 2> "$W/k366b-new2b-$leg.err"
  echo $? > "$W/k366b-new2b-$leg.exit"
  echo "LEG-END $leg $(date '+%T') exit=$(cat "$W/k366b-new2b-$leg.exit") bin=$(md5sum target/release/zero-wpt-runner | cut -d' ' -f1)" >> "$W/new2b-insurance.log"
done
touch "$W/k366b-new2b-all-done.marker"
echo "new2b all-done $(date '+%T')" >> "$W/new2b-insurance.log"
