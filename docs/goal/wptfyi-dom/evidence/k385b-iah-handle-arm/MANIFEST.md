# 刀k385b evidence manifest

刀体：iAH handle-only 臂 M2 runScripts 执行＋viaPolicy 输入切串＋R368 registry 手递手＋M3 XML 门（收窄终态）。
终刀 bin `/tmp/zwrt-k385b-knife-r2-bin` md5 `16af2779…`（/tmp/k385b-bin5.md5）；A 锚 bin `/tmp/zwrt-k385b-anchor-bin` md5 `c1dfa431…`（anchor-bin.md5）。

## 文件组

- `baseline-s1..s5.log`：刀前四页＋s3 基线 solo log（claim 41F 来源）。
- `r1-*`：刀首版 solo（s1/s2/s4/s5）。`r2-*`/`r3-*`：刀二/三版 solo（r3＝定谳：s1 253P/0F、s2 165P/1F、s4 16P/0F、s5 96P/1F）。`r4-s2.log`/`r4-xmldoc.log`：M3 门收窄后复验（xml-document-sanitizer 21P/5F，残 5F＝A 臂同集；s2 165P/1F 保持）。
- `probe.log..probe5.log`、`iah-diag.log..iah-diag8.log`：探针链（静态元素探针假阴→序列插桩定谳；#8 身份 Dump 闭环 R368 registry 缺口）。
- `knife-hunk-r2.patch`：终刀 7 shim 文件全量 diff（含 part03 iAH／part06 ccf 两处 M3 门收窄 hunk）。`knife-files.md5`：7 文件 md5 锚（r2 冻结态）。
- `base-build.log`、`build.log..build5.log`：各代 bin 构建日志；`bin.md5..bin5.md5`：对应 bin md5（bin5＝r2 终刀 16af2779）。
- `launch-A/B-sanitizer-api.txt`、`launch-A/B-dom.txt`：旧 bin 电池首跑回执。`sanitizer-api-A/B.log`：首跑 san 双臂全 log（A 1904P/154F、B 1943P/115F，M3 过射捕获来源）。
- `k385b-b2r-sanitizer-api-B2.log`：B2R 补跑链 r2 终刀 san 腿全 log（1947P/111F/6T）。
- `k385b-launch-B2-{sanitizer-api,dom,domparsing,trusted-types}.txt`、`k385b-launch-A-{domparsing,trusted-types}.txt`：B2R 六腿回执（launcher pid 1697109，head=90417e86a，bin md5 逐腿打印：B2 腿 16af2779、A 腿 c1dfa431）。
- `k385b-judge2-out.txt`：终判读（A×B2 四语料 F/Timeout 多重集 comm＋ΔP＋P2F/F2P 键剥离状态 token＋页集恒等＋zz 扫描）。

## 未入库超大工件（/tmp，会话级）

- `/tmp/k385bat/dom-A.log`（8.3MB）、`dom-B2.log`（8.4MB）、dp/tt 四腿全 log：恒等性语料，判读结论见 judge 输出，全 log 不入库。

## 终判读（B2R 电池 19:23:38 完跑，judge2 19:24:02）

- sanitizer-api：A 1904P/154F/6T × B2 1947P/111F/6T＝**+43P/−43F**（GONE-F=43/F2P=43 对称、P2F=0/NEW-F=0、Timeout 6=6、页集 49=49、zz=0）＝r1 的 2 P2F xmldoc 脸翻绿＋收窄红利 4 脸全兑现。
- dom：A 59979P/129F/6T × B2 60516P/129F/6T＝F 面逐键恒等（129=129、GONE/NEW/P2F/F2P 全 0、Timeout 6=6、页集 464=464）；ΔP+537 全落 Range-mutations 双页（+323/+214，页预算截断抖动已知噪声族，非刀面、不记账）。
- domparsing：A 3295P/172F/2T × B2 3296P/171F/2T＝**+1P/−1F**（F2P=1：`unsafe-and-trusted-types-external-scripts-async` innerHTML runScripts:true 外部脚本执行脸＝iAH handle-only M2 直证；P2F/NEW-F=0）。
- trusted-types：A 2963P/19F/16T × B2 2963P/19F/16T＝全恒等（3541=3541 行、F-delta=0、页集 194=194）。
- 四语料合计记账 **+44P/−44F**，P2F=0/NEW-F=0、Timeout 双集恒等、zz 扫描全零。
