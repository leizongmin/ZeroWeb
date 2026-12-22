#!/usr/bin/env bash
# k516 落库波后残池 census（wptfyi-dom 十域，battery 口径 ZW_TIMEOUT_MULTIPLIER=3）。
# 目的：k507 census 后当日落库波（k505/k508/k508-r2/k510/k511/k512/k38388/k38391）
# 组合态残池定谳；基线＝k507 快照（judge 逐域 Fail/Timeout 名集 comm）。
# 隔离（k495c/k509-wt 先例）：worktree 锚发射时点 origin/main；target cp -al 农场
# （同盘硬链接增量构建，主 target 零写入）；rusty_v8 archive 换实体文件（主仓为
# symlink→~/.cache，worktree 内真复制防冷构建 rc=101 空跑假象）；tests/wpt-runner/
# wpt-data 语料层 cp -al 补层（fresh worktree 缺层 harness 秒死坑）；wptfyi-cache
# 不复制（k509-wt 无缓存照跑，腿自建）。字节门：_k506/_k508/_k511 三波 marker≥1
# ＋首尾 bin md5 恒等。
# 发射前提（发射席静默窗双查以上）：无 zero-wpt-runner/test-guard 腿在飞；run 模式
# 自带发射门复检（busy→WINDOW-BUSY exit 3，busy 进程清单落 window-busy.txt）。
# unattended 由 systemd-run 包裹（RuntimeMaxSec 墙钟＋MemoryMax 单元帽；腿级
# test-guard 由 Makefile 内建，编译段不双包裹窄帽）。dom 腿 TL=3600（k507 先例：
# 2400 预算杀 flush 丢行 VOID），其余域 TL=2400。
# 用法：scripts/k516-census.sh setup|run|judge（judge 亦可独立重跑）。
set -u
GITCOM=$(git rev-parse --path-format=absolute --git-common-dir) || exit 1
MAIN=$(dirname "$GITCOM")
cd "$MAIN" || exit 1
export PATH="$HOME/.cargo/bin:$PATH"
# 语料补拉走代理（k478 教训：fetch 相位直连逐文件磨超时）。
. "$HOME/use-proxy.sh" 2>/dev/null || true
WT=${ZW_CENSUS_WT:-$MAIN/../zw-census-wt}
EV=$MAIN/docs/goal/wptfyi-dom/evidence/k516-census
mkdir -p "$EV"
DOMAINS="testharness-dom testharness-shadow-dom testharness-web-components testharness-quirks testharness-domparsing testharness-domxpath testharness-sanitizer-api testharness-trusted-types testharness-xml testharness-webidl"

picklog() { # $1=dir $2=domain：r2/retry 补跑日志优先（k507 dom 预算杀 VOID 先例）
  if [ -f "$1/$2-r2.log" ] && [ "$(LC_ALL=C grep -ac '^Pass' "$1/$2-r2.log")" -gt 0 ]; then
    echo "$1/$2-r2.log"; return
  fi
  if [ "$2" = testharness-dom ] && [ -s "$1/testharness-dom-retry.log" ]; then
    echo "$1/testharness-dom-retry.log"; return
  fi
  echo "$1/$2.log"
}

do_setup() {
  if [ ! -e "$WT/.git" ]; then
    git worktree add --detach "$WT" origin/main >> "$EV/setup.log" 2>&1 || {
      echo "WORKTREE-ADD-FAILED $(date '+%FT%T%z')" | tee "$EV/census-summary.txt"; exit 1; }
  fi
  # 发射时点重锚 origin/main（复用树陈旧 detach 时跟进；脏树拒绝）。
  git -C "$WT" checkout --detach origin/main >> "$EV/setup.log" 2>&1 || {
    echo "WT-CHECKOUT-FAILED（见 setup.log）" | tee "$EV/census-summary.txt"; exit 1; }
  if [ -n "$(git -C "$WT" status --porcelain | head -1)" ]; then
    echo "WT-DIRTY（worktree 有未提交编辑——拒绝在脏树定谳）" | tee "$EV/census-summary.txt"; exit 4
  fi
  if [ ! -d "$WT/target" ]; then
    rm -rf "$WT/.target-farm" 2>/dev/null || true
    echo "farm cp -al target（同盘硬链接，主 target 零写入）$(date '+%FT%T%z')" >> "$EV/setup.log"
    cp -al "$MAIN/target" "$WT/.target-farm" >> "$EV/setup.log" 2>&1 || {
      rm -rf "$WT/.target-farm"
      echo "FARM-FAILED（半程农场已清理）" | tee "$EV/census-summary.txt"; exit 1; }
    mv "$WT/.target-farm" "$WT/target"
  fi
  # 农场指纹脏带修复（k516 r1 实证）：cp -al 农场把主仓构建的 local crate 指纹/
  # rlib 带进 worktree 后 cargo 误判 Fresh（css-parser 源已变仍 Fresh → style-system
  # E0599 拿陈旧 rlib；engine 同类风险＝bin 混入主仓脏树刀面）。local crate（按
  # workspace_root 归属过滤，含 patch 进来的 taffy/html5ever local）一律强制重编；
  # registry 第三方产物（v8 archive 链接等）保留农场增量。哨兵防重发重复清理。
  if [ ! -f "$WT/.zw-census-local-cleaned" ]; then
    echo "clean-local fingerprints（跨树指纹误新鲜修复）$(date '+%FT%T%z')" >> "$EV/setup.log"
    LPKGS=$(cd "$WT" && cargo metadata --format-version 1 2>/dev/null | python3 -c 'import sys,json
d = json.load(sys.stdin)
print(" ".join("-p " + p["name"] for p in d["packages"] if d["workspace_root"] in p["manifest_path"]))') || true
    if [ -n "${LPKGS:-}" ]; then
      ( cd "$WT" && cargo clean --release $LPKGS ) >> "$EV/setup.log" 2>&1 || {
        echo "LOCAL-CLEAN-FAILED（见 setup.log）" | tee "$EV/census-summary.txt"; exit 1; }
    fi
    touch "$WT/.zw-census-local-cleaned"
  fi
  ARCH=$(readlink -f "$MAIN/.cargo/rusty_v8/archive" 2>/dev/null || true)
  if [ -n "$ARCH" ] && [ ! -f "$WT/.cargo/rusty_v8/archive" ]; then
    mkdir -p "$WT/.cargo/rusty_v8"
    cp "$ARCH" "$WT/.cargo/rusty_v8/archive.tmp" >> "$EV/setup.log" 2>&1 || {
      echo "ARCHIVE-COPY-FAILED" | tee "$EV/census-summary.txt"; exit 1; }
    mv "$WT/.cargo/rusty_v8/archive.tmp" "$WT/.cargo/rusty_v8/archive"
  fi
  # 语料 marker 用真实语料文件（worktree checkout 自带 tracked 子集目录，
  # [ ! -d ] 会误跳过——k516 setup 实证：924K 子集在、521M 数据缺＝秒死坑）。
  if [ ! -f "$WT/tests/wpt-runner/wpt-data/dom/ranges/Range-mutations-dataChange.html" ]; then
    # overlay 用 -alf：dst 已有 tracked 子集文件（同字节），-f 覆盖成硬链接保 exit 0。
    cp -alf "$MAIN/tests/wpt-runner/wpt-data/." "$WT/tests/wpt-runner/wpt-data/" \
      >> "$EV/setup.log" 2>&1 || {
      echo "WPTDATA-FARM-FAILED" | tee "$EV/census-summary.txt"; exit 1; }
  fi
}

if [ "${1:-run}" = judge ]; then
  # ---- judge：逐域 Fail/Timeout 名集 comm 对 k507 快照（raw 层 grep+comm，
  # 不做 awk 状态机；名集＝完整「page :: test」行；方向合成自测先行）----
  BASE=$MAIN/docs/goal/wptfyi-dom/evidence/k507-census
  OUT=$EV/judge
  mkdir -p "$OUT"
  printf 'a\nb\n' > "$OUT/.t1"; printf 'a\nc\n' > "$OUT/.t2"
  N23=$(comm -23 "$OUT/.t1" "$OUT/.t2" | tr -d '\n'); N13=$(comm -13 "$OUT/.t1" "$OUT/.t2" | tr -d '\n')
  if [ "$N23" != "b" ] || [ "$N13" != "c" ]; then echo "COMM-SELFTEST-FAIL 23=[$N23] 13=[$N13]"; exit 1; fi
  rm -f "$OUT/.t1" "$OUT/.t2"
  : > "$OUT/verdict.txt"
  total_new=0; total_gone=0; total_nt=0; total_gt=0
  for D in $DOMAINS; do
    NEW_LOG=$(picklog "$EV" "$D"); OLD_LOG=$(picklog "$BASE" "$D")
    if [ ! -f "$NEW_LOG" ]; then echo "== $D MISSING-NEW" >> "$OUT/verdict.txt"; continue; fi
    if [ ! -f "$OLD_LOG" ]; then echo "== $D MISSING-BASE $OLD_LOG" >> "$OUT/verdict.txt"; continue; fi
    grep -a '^Fail' "$NEW_LOG" | sed 's/^Fail //' | LC_ALL=C sort -u > "$OUT/$D.fail.new"
    grep -a '^Fail' "$OLD_LOG" | sed 's/^Fail //' | LC_ALL=C sort -u > "$OUT/$D.fail.old"
    grep -a '^Timeout' "$NEW_LOG" | sed 's/^Timeout //' | LC_ALL=C sort -u > "$OUT/$D.tout.new"
    grep -a '^Timeout' "$OLD_LOG" | sed 's/^Timeout //' | LC_ALL=C sort -u > "$OUT/$D.tout.old"
    comm -23 "$OUT/$D.fail.new" "$OUT/$D.fail.old" > "$OUT/$D.fail.NEW"
    comm -13 "$OUT/$D.fail.new" "$OUT/$D.fail.old" > "$OUT/$D.fail.GONE"
    comm -23 "$OUT/$D.tout.new" "$OUT/$D.tout.old" > "$OUT/$D.tout.NEW"
    comm -13 "$OUT/$D.tout.new" "$OUT/$D.tout.old" > "$OUT/$D.tout.GONE"
    NF=$(wc -l < "$OUT/$D.fail.NEW"); NG=$(wc -l < "$OUT/$D.fail.GONE")
    NT=$(wc -l < "$OUT/$D.tout.NEW"); GT=$(wc -l < "$OUT/$D.tout.GONE")
    PN=$(LC_ALL=C grep -ac '^Pass' "$NEW_LOG" || true); FN=$(LC_ALL=C grep -ac '^Fail' "$NEW_LOG" || true)
    TN=$(LC_ALL=C grep -ac '^Timeout' "$NEW_LOG" || true)
    if [ "$PN" -eq 0 ] && [ "$FN" -eq 0 ] && [ "$TN" -eq 0 ]; then
      echo "== $D: VOID-LEG P/F/T=0 0 0（预算杀 flush 丢——comm 跳过防假 GONE，腿须补跑）" >> "$OUT/verdict.txt"
      continue
    fi
    {
      echo "== $D: P/F/T=$PN $FN $TN | NEW-F=$NF GONE-F=$NG NEW-T=$NT GONE-T=$GT"
      if [ "$NF" -gt 0 ]; then echo "NEW-FAIL (前20):"; head -20 "$OUT/$D.fail.NEW"; fi
      if [ "$NT" -gt 0 ]; then echo "NEW-TIMEOUT (前10):"; head -10 "$OUT/$D.tout.NEW"; fi
    } >> "$OUT/verdict.txt"
    total_new=$((total_new+NF)); total_gone=$((total_gone+NG))
    total_nt=$((total_nt+NT)); total_gt=$((total_gt+GT))
  done
  echo "TOTAL NEW-F=$total_new GONE-F=$total_gone NEW-T=$total_nt GONE-T=$total_gt" >> "$OUT/verdict.txt"
  cat "$OUT/verdict.txt"
  exit 0
fi

do_setup

if [ "${1:-run}" = setup ]; then
  echo "SETUP-OK anchor=$(git -C "$WT" rev-parse --short HEAD) wt=$WT $(date '+%FT%T%z')" \
    | tee -a "$EV/census-summary.txt"
  exit 0
fi

# ---- run：发射门复检（busy→exit 3）＋构建＋字节门＋十域串行 ----
pgrep -af 'test-[-]guard|zero-[-]wpt-[-]runner' > "$EV/window-busy.txt" 2>/dev/null || true
BUSY=$(wc -l < "$EV/window-busy.txt")
if [ "${BUSY:-0}" -gt 0 ]; then
  {
    echo "WINDOW-BUSY n=$BUSY（腿在飞；发射席静默窗双查后重发）$(date '+%FT%T%z')"
    sed 's/^/  busy: /' "$EV/window-busy.txt" | head -6
  } | tee "$EV/census-summary.txt"
  exit 3
fi
cd "$WT" || exit 1
ANCHOR=$(git rev-parse --short HEAD)
if ! make zero-wpt-runner-release > "$EV/build.log" 2>&1; then
  echo "BUILD-FAILED $(date '+%FT%T%z') HEAD=$ANCHOR" > "$EV/census-summary.txt"
  tail -30 "$EV/build.log" >> "$EV/census-summary.txt"
  exit 1
fi
RUNNER=$WT/target/release/zero-wpt-runner
K506=$(LC_ALL=C grep -ac '_k506' "$RUNNER" || true)
K508=$(LC_ALL=C grep -ac '_k508' "$RUNNER" || true)
K511=$(LC_ALL=C grep -ac '_k511' "$RUNNER" || true)
MD5=$(md5sum "$RUNNER" | cut -c1-8)
if [ "${K506:-0}" -lt 1 ] || [ "${K508:-0}" -lt 1 ] || [ "${K511:-0}" -lt 1 ]; then
  echo "BYTE-GATE-FAIL $(date '+%FT%T%z') HEAD=$ANCHOR runner=$MD5 k506=$K506 k508=$K508 k511=$K511" \
    > "$EV/census-summary.txt"
  exit 1
fi
echo "k516 CENSUS START $(date '+%FT%T%z') HEAD=$ANCHOR(=发射时点 origin/main) runner=$MD5 k506=$K506 k508=$K508 k511=$K511 wt=$WT" \
  | tee "$EV/census-summary.txt"
export ZW_TIMEOUT_MULTIPLIER=3
for D in $DOMAINS; do
  TL=2400; [ "$D" = testharness-dom ] && TL=3600
  T0=$(date '+%s')
  make TIME_LIMIT=$TL "$D" > "$EV/$D.log" 2>&1
  RC=$?
  T1=$(date '+%s')
  P=$(LC_ALL=C grep -ac '^Pass' "$EV/$D.log" || true)
  F=$(LC_ALL=C grep -ac '^Fail' "$EV/$D.log" || true)
  T=$(LC_ALL=C grep -ac '^Timeout' "$EV/$D.log" || true)
  MD5L=$(md5sum "$RUNNER" | cut -c1-8)
  echo "census $D rc=$RC P/F/T=$P $F $T dt=$((T1-T0))s runner=$MD5L" | tee -a "$EV/census-summary.txt"
done
MD5B=$(md5sum "$RUNNER" | cut -c1-8)
echo "marker-check k506=$K506 k508=$K508 k511=$K511 runner_start=$MD5 runner_end=$MD5B" \
  | tee -a "$EV/census-summary.txt"
if [ "$MD5" != "$MD5B" ]; then
  echo "MD5-DRIFT start=$MD5 end=$MD5B —判读前先核哪腿重建（k478 字节劈分先例）" | tee -a "$EV/census-summary.txt"
fi
echo "ALL-DONE-k516-census $(date '+%FT%T%z')" | tee -a "$EV/census-summary.txt"
