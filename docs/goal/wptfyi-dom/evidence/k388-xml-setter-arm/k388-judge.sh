#!/bin/bash
# k388 电池 A×B 判读：per-corpus F/Timeout 多重集 comm + ΔP + P2F/F2P（键剥离状态 token）
# + 页集恒等 + zz 扫描。用法: bash /tmp/k388-judge.sh > /tmp/k388-judge-out.txt 2>&1
set -u
OUT=/tmp/k388bat
CORPUSES="sanitizer-api domparsing trusted-types dom"

for C in $CORPUSES; do
  A="$OUT/$C-A.log"; B="$OUT/$C-B.log"
  echo "================ corpus=$C"
  for pair in "A:$A" "B:$B"; do
    tag="${pair%%:*}"; f="${pair#*:}"
    if [ ! -f "$f" ]; then echo "MISSING $f"; continue; fi
    P=$(LC_ALL=C grep -ac '^Pass ' "$f"); F=$(LC_ALL=C grep -ac '^Fail ' "$f"); T=$(LC_ALL=C grep -ac '^Timeout' "$f")
    echo "arm=$tag  Pass=$P Fail=$F Timeout=$T  lines=$(wc -l < "$f")"
  done
  [ -f "$A" ] && [ -f "$B" ] || { echo "SKIP (missing arm)"; continue; }
  LC_ALL=C awk '/^(Pass|Fail|Timeout) /{print $2}' "$A" | LC_ALL=C sort -u > /tmp/k8-pa.txt
  LC_ALL=C awk '/^(Pass|Fail|Timeout) /{print $2}' "$B" | LC_ALL=C sort -u > /tmp/k8-pb.txt
  echo "-- page-set: A=$(wc -l < /tmp/k8-pa.txt) B=$(wc -l < /tmp/k8-pb.txt) " \
       "A-only=[$(LC_ALL=C comm -23 /tmp/k8-pa.txt /tmp/k8-pb.txt | tr '\n' ' ')]" \
       "B-only=[$(LC_ALL=C comm -13 /tmp/k8-pa.txt /tmp/k8-pb.txt | tr '\n' ' ')]"
  echo "-- zz-pages: A=[$(LC_ALL=C grep -a 'zz-' /tmp/k8-pa.txt | tr '\n' ' ')] B=[$(LC_ALL=C grep -a 'zz-' /tmp/k8-pb.txt | tr '\n' ' ')]"
  # 键＝剥离状态 token 的断言全行（页路径+消息），P2F/F2P 才能真正交集
  LC_ALL=C awk '/^Fail /{ $1=""; sub(/^ /,""); print }' "$A" | LC_ALL=C sort -u > /tmp/k8-fa.txt
  LC_ALL=C awk '/^Fail /{ $1=""; sub(/^ /,""); print }' "$B" | LC_ALL=C sort -u > /tmp/k8-fb.txt
  LC_ALL=C awk '/^Pass /{ $1=""; sub(/^ /,""); print }' "$A" | LC_ALL=C sort -u > /tmp/k8-ppa.txt
  LC_ALL=C awk '/^Pass /{ $1=""; sub(/^ /,""); print }' "$B" | LC_ALL=C sort -u > /tmp/k8-ppb.txt
  echo "-- GONE-F (count=$(LC_ALL=C comm -23 /tmp/k8-fa.txt /tmp/k8-fb.txt | wc -l)):"
  LC_ALL=C comm -23 /tmp/k8-fa.txt /tmp/k8-fb.txt | LC_ALL=C awk '{split($1,a,"/"); print "   GONE " $1 " :: " substr($0, index($0,$2))}' | LC_ALL=C awk '{print substr($0,1,160)}'
  echo "-- NEW-F (count=$(LC_ALL=C comm -13 /tmp/k8-fa.txt /tmp/k8-fb.txt | wc -l)):"
  LC_ALL=C comm -13 /tmp/k8-fa.txt /tmp/k8-fb.txt | LC_ALL=C awk '{print "   NEW  " substr($0,1,155)}'
  echo "-- P2F (count=$(LC_ALL=C comm -12 /tmp/k8-ppa.txt /tmp/k8-fb.txt | wc -l)):"
  LC_ALL=C comm -12 /tmp/k8-ppa.txt /tmp/k8-fb.txt | LC_ALL=C awk '{print "   P2F  " substr($0,1,155)}'
  echo "-- F2P (count=$(LC_ALL=C comm -12 /tmp/k8-fa.txt /tmp/k8-ppb.txt | wc -l))"
  LC_ALL=C comm -12 /tmp/k8-fa.txt /tmp/k8-ppb.txt | LC_ALL=C awk '{print "   F2P  " substr($0,1,155)}'
  LC_ALL=C awk '/^Timeout/{ $1=""; sub(/^ /,""); print }' "$A" | LC_ALL=C sort -u > /tmp/k8-toa.txt
  LC_ALL=C awk '/^Timeout/{ $1=""; sub(/^ /,""); print }' "$B" | LC_ALL=C sort -u > /tmp/k8-tob.txt
  echo "-- Timeout: A=$(wc -l < /tmp/k8-toa.txt) B=$(wc -l < /tmp/k8-tob.txt)" \
       "new=[$(LC_ALL=C comm -13 /tmp/k8-toa.txt /tmp/k8-tob.txt | tr '\n' ' ' | cut -c1-200)]" \
       "gone=[$(LC_ALL=C comm -23 /tmp/k8-toa.txt /tmp/k8-tob.txt | tr '\n' ' ' | cut -c1-200)]"
done
echo "JUDGE-DONE $(date '+%F %T')"
