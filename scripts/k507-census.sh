#!/usr/bin/env bash
# k507 残池 census 重测（wptfyi-dom）：十域串行，battery 口径（ZW_TIMEOUT_MULTIPLIER=3）。
# 目的：k506（template-for/DPU +103）＋k502（face 9 XML 序列化）＋k495c（sanitizer +5P）
# 落库后的残池脸集定谳——census 只认电池语境，solo/电池语境分裂由本轮统一收口。
# 基建承自 k478-census.sh v2（发射即显式构建＋发射即印门＋首尾 md5 恒等门）。
# 字节门改为当轮 HEAD 印记：bin md5 钉扎＋_k506 marker≥1（k506 刀面在场）。
set -u
cd "$(git rev-parse --show-toplevel)" || exit 1
export PATH="$HOME/.cargo/bin:$PATH"
# 语料预拉走代理（k478 v1 教训：fetch 相位直连逐文件磨超时）。
. "$HOME/use-proxy.sh" 2>/dev/null || true
EV=docs/goal/wptfyi-dom/evidence/k507-census
mkdir -p "$EV"
RUNNER=./target/release/zero-wpt-runner
HEAD=$(git rev-parse --short HEAD)
if ! make zero-wpt-runner-release > "$EV/build.log" 2>&1; then
  echo "BUILD-FAILED $(date '+%FT%T%z') HEAD=$HEAD" > "$EV/census-summary.txt"
  tail -30 "$EV/build.log" >> "$EV/census-summary.txt"
  exit 1
fi
K506=$(LC_ALL=C grep -ac '_k506' "$RUNNER" || true)
MD5=$(md5sum "$RUNNER" | cut -c1-8)
if [ "${K506:-0}" -lt 1 ]; then
  echo "BYTE-GATE-FAIL $(date '+%FT%T%z') HEAD=$HEAD runner=$MD5 k506=$K506" > "$EV/census-summary.txt"
  exit 1
fi
echo "k507 CENSUS START $(date '+%FT%T%z') HEAD=$HEAD runner=$MD5 k506=$K506" > "$EV/census-summary.txt"
export ZW_TIMEOUT_MULTIPLIER=3
DOMAINS="testharness-dom testharness-shadow-dom testharness-web-components testharness-quirks testharness-domparsing testharness-domxpath testharness-sanitizer-api testharness-trusted-types testharness-xml testharness-webidl"
for D in $DOMAINS; do
  T0=$(date '+%s')
  make TIME_LIMIT=2400 "$D" > "$EV/$D.log" 2>&1
  RC=$?
  T1=$(date '+%s')
  P=$(LC_ALL=C grep -ac '^Pass' "$EV/$D.log")
  F=$(LC_ALL=C grep -ac '^Fail' "$EV/$D.log")
  T=$(LC_ALL=C grep -ac '^Timeout' "$EV/$D.log")
  MD5L=$(md5sum "$RUNNER" | cut -c1-8)
  echo "census $D rc=$RC P/F/T=$P $F $T dt=$((T1-T0))s runner=$MD5L" | tee -a "$EV/census-summary.txt"
done
MD5B=$(md5sum "$RUNNER" | cut -c1-8)
echo "marker-check k506=$K506 runner_start=$MD5 runner_end=$MD5B" | tee -a "$EV/census-summary.txt"
if [ "$MD5" != "$MD5B" ]; then
  echo "MD5-DRIFT start=$MD5 end=$MD5B —判读前先核哪腿重建（参照 k478 字节劈分先例）" | tee -a "$EV/census-summary.txt"
fi
echo "ALL-DONE-k507-census $(date '+%FT%T%z')" | tee -a "$EV/census-summary.txt"
