# 刀k368 电池判读（单轮收账，2026-12-13）

## 发射域绑定

- 刀体 `e078ab04c`（rebase 后终字，part03 +19/−2；rebase 前 `29a062444` 同 patch，发射前 md5 对账恒等）；BASE＝父 `d781f5d64`。
- 电池 pid 2340453，11:47:17 发射，13:10:53 完跑（83.5min，十腿无触顶，全部 exit=2＝含 F 正常态）。
- BASE 臂五腿 bin 恒 `fff4028f11bf2074f`；NEW 臂五腿 bin 恒 `bedd79750b381c4d4`（现盘 md5 复验一致）。base-dp make 前工作树实测翻转 +2/−19 vs HEAD＝精确 BASE 字节；NEW bin `grep -ac _k368Ln`=3、`_k368Dln`=3＝刀体正证嵌入。
- 语料 zz-k368 探针页 13 个发射前 sweep 出语料（/tmp/k368-work/probes-hold/，不入库）；dom 腿 zz-* 行数＝0。

## 主判：dp 腿（domparsing）

BASE 3157P/261F/7T → NEW **3159P/259F/7T**。F 多重集 comm：BASE-only 恰 2 行、NEW-only 空：

```
domparsing/stream-html-sanitizer.html :: element.streamHTML: the adoption agency algorithm does not insert into a document that has a document element
domparsing/stream-html-sanitizer.html :: element.streamHTMLUnsafe: the adoption agency algorithm does not insert into a document that has a document element
```

＝恰好 AAA 2F→2P 目标行，零附带零回归。**domparsing 面 +2P 持久计分。**

## 保险腿

- tt（2963P/19F/16T）、san（1641P/413F/7T）、wc（22009P/277F/10T）：双臂日志 md5 逐字节恒等（3bc92351/f255270f/7dbb028e），零漂移。
- dom：60310P/130F/7T → 60481P/130F/6T。F 多重集 130≡130 comm 双向空。ΔP=+171 全落 Range-mutations-dataChange（880→981P）＋Range-mutations-replaceData（828→898P）＝已知截断抖动族（±150 带内）；ΔT=−1＝interface-objects 整页 Timeout wobble 页新臂完跑（P 恒 23）＝已知 wobble 族非 REG。页集 464≡464。

## 结论

刀k368 CLEAN：san 页 AAA 2F 收口（366P/2F→368P/0F solo 先证、电池双臂坐实），五腿零回归。挂账不变：docEl mock attributes 缺槽（format_value 掩蔽面 harness-face 审计项）。

## 核验席复核（k368 本体席，2026-12-13 13:2x）

判读主文由同 session 孪生执行体先落（judge-k368.py 13:11:27 / judge-k368.md 13:12:53），本体席按收口分化协议独立复核，全部断言逐项复验通过：

1. dp 主判四步多重集（本体席独立 python 实现）：BASE 3157P/261F/7T/TOun=21 → NEW 3159P/259F/7T/TOun=21；F comm BASE-only 恰 AAA 2 行、NEW-only 空、P comm NEW-only 恰同 2 行＝2F→2P 精确翻转，newF=0。
2. 保险腿日志 md5 恒等复验：tt `3bc92351`、san `f255270f`、wc `7dbb028e` 双臂一致（作者席主张复现）。
3. NEW bin 内嵌刀体正证复验：`grep -ac _k368Ln=3、_k368Dln=3`（bedd79750 现盘复验一致）；BASE 臂发射前工作树翻转 +2/−19 实测在案（发射序列 NOTICE）。
4. zz 污染三证：zz-k368 全 13 页发射前 sweep（probes-hold）；dom 腿 zz-k368 行数=0；zz-k367 双臂恒 0P/11F/0T（恒 F 探针记账外剔除）。
5. dom 噪声族归因复验：Range-mutations-dataChange 880→981P、replaceData 828→898P（+171 全落已知截断抖动族）；interface-objects 整页 Timeout 7T→6T＝已知 wobble 页新臂完跑（F 多重集 130≡130 恒等为主证）。

复核结论：判读主文成立，无修正项。domparsing 面 +2P 持久计分确认。
