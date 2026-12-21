#!/usr/bin/env bash
# k505 CE reactions 域裁决 solo：census 12-21 的 4 页 REGRESSION candidate 对
# CURRENT HEAD 净 bin 重判（k492/k493 落库在 census 之后，可能连带修复）。
# 门：拼接体语法门→PRE/POST md5 漂移门→guard 构建→逐页 solo（×3 乘数）。
# 输出：每页 P/F/T＋Fail 行，供 scope.md 现态分类（已绿销案／仍红进根因）。
set -u
export PATH="$HOME/.cargo/bin:$PATH"
cd "$(git rev-parse --show-toplevel)" || exit 1
command -v cargo >/dev/null || { echo 'ABORT cargo-not-on-path'; exit 9; }
command -v node >/dev/null || { echo 'ABORT node-not-on-path'; exit 9; }
exec 9>>.flock-k505-adjud
flock -n 9 || { echo "k505-adjud $(date '+%FT%T%z') ABORT lock-held"; exit 5; }
EV=docs/goal/wptfyi-dom/evidence/k-ce-reactions-scope
mkdir -p "$EV"
LOGF="$EV/adjud.log"
LOG() { echo "k505-adjud $(date '+%FT%T%z') $*" | tee -a "$LOGF"; }
SD=crates/engine/src/js_dom_shim
RUNNER=./target/release/zero-wpt-runner
LOG "start HEAD=$(git rev-parse --short HEAD)"

# ---- 拼接体语法门 ----
grep -o 'include_str!("js_dom_shim/[^"]*")' crates/engine/src/js_dom_bridge.rs \
  | sed 's/include_str!("js_dom_shim\///;s/")//' > /tmp/k505-parts.txt
: > /tmp/k505-concat.js
while read -r p; do cat "$SD/$p" >> /tmp/k505-concat.js; done < /tmp/k505-parts.txt
node --check /tmp/k505-concat.js || { LOG 'ABORT syntax-gate'; exit 8; }
LOG 'syntax-gate OK'

# ---- guard 构建（PRE/POST md5 漂移门）----
PRE_MD5=$(md5sum "$SD"/part0*.js "$SD"/part1*.js 2>/dev/null | awk '{print substr($1,1,8)}' | tr '\n' ' ')
timeout 1500 ./target/test-guard --per-proc-mem 6 --total-mem 12 --time-limit 1400 -- \
  cargo build --release --bin zero-wpt-runner > "$EV/build.log" 2>&1
RC=$?
POST_MD5=$(md5sum "$SD"/part0*.js "$SD"/part1*.js 2>/dev/null | awk '{print substr($1,1,8)}' | tr '\n' ' ')
[ "$PRE_MD5" = "$POST_MD5" ] || { LOG "ABORT pre-post-drift PRE=$PRE_MD5 POST=$POST_MD5"; exit 7; }
[ $RC -eq 0 ] || { LOG "ABORT build rc=$RC"; exit 7; }
BIN=$(md5sum "$RUNNER" | cut -c1-8)
LOG "build-ok bin=$BIN"
echo "$BIN" > "$EV/bin-md5.txt"

# ---- 逐页 solo（CE 页 corpus＝testharness-web-components）----
solo() { # $1=filter $2=outname
  timeout 420 ./target/test-guard --per-proc-mem 4 --total-mem 8 --time-limit 360 -- \
    env ZW_TIMEOUT_MULTIPLIER=3 "$RUNNER" testharness-web-components "$1" > "$EV/$2" 2>&1
  local rc=$?
  local p f t
  p=$(grep -ac '^Pass' "$EV/$2" || true)
  f=$(grep -ac '^Fail' "$EV/$2" || true)
  t=$(grep -ac '^Timeout' "$EV/$2" || true)
  LOG "page $2 rc=$rc P=$p F=$f T=$t bin=$BIN"
  [ "${f:-0}" -gt 0 ] && grep -a '^Fail' "$EV/$2" >> "$EV/still-red-fails.txt"
}

: > "$EV/still-red-fails.txt"
solo custom-elements/custom-element-reaction-queue.html adj-reaction-queue.log
solo custom-elements/reactions/Element.html adj-reactions-Element.log
solo custom-elements/reactions/NamedNodeMap.html adj-reactions-NamedNodeMap.log
solo custom-elements/upgrading/upgrading-enqueue-reactions.html adj-upgrading-enqueue.log
LOG 'ALL-DONE'
