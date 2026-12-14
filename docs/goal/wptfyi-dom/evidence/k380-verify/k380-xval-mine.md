k380 交叉验证终版注记（zeroweb-3-88 respawn 席，2026-12-14 12:14）
=====================================================================

判读域：bin 62fc36bd ↔ blob 3d6b37bfa ↔ commit d29977b0d 三点字节恒等
（rev-parse 复核）。

一、dom 全量腿独立复核（本席自有 awk 抽取，工件 k380-dom-verdicts-mine.txt
＋k378-dom-anchor-verdicts.txt ＋ k380-dom-{ft-mine,newft-mine}.txt）：
- NEW 60665P/130F/7T vs k378 锚 60464P/130F/6T
- F/T 多重集：GONE=0；NEW=1＝`Timeout dom/interface-objects.html` 整页
  ＝既有 wobble 族，与 VERDICT.md 判读一致
- P +201 页级归因：恰好两页 Range-mutations-dataChange +106／
  Range-mutations-replaceData +95＝已知抖动带，无外溢
→ 主回归门（qSA/qS 刀面零回归）本席独立确认。

二、reentrancy 残余争议定谳（VERDICT.md「stream-html-reentrancy solo
18P/3F（残 3F）」与电池矛盾处）：
- 机箱复跑（对席 dom 腿完跑后无争抢窗，/tmp/k380-xval-reentrancy-clean.log
  → 副本 k380-xval-reentrancy-clean.log.evi）：**18P/22F**（40 判定行）
- 三源一致：dp 电池（18P/22F）＋争抢窗 solo（11:44，18P/22F）＋机箱复跑
  （12:12，18P/22F）
- 「18P/3F」为截断形 solo：21/40 判定行中途止（页墙钟截断签名，承
  「solo 显行数＜全电池，期望数禁 solo 外推」条款）；contention 解释方向
  不成立（争抢只会增红不会减行，且机箱复跑仍 22F）
- 结论：**reentrancy 残余 22F＝domparsing 最大残余簇**（census：
  reentrancy 22／tt-adopt 18／stream-html-element 14／html-unsafe-ext 12/
  html-insertion-methods-html-element 12／tt-ext-scripts-async 11/
  defer-async 11／xml-scripting-support-disabled 11／stream-positional 10），
  建议下一刀目标按此排序；VERDICT.md 该行修订归对席写面。

三、其余全量门双席数字逐项一致（dp 电池 +15P/−15F、NEW-F=0、T 2=2、
页集 88=88、orphan=0；计分 domparsing +15 无分歧）。
