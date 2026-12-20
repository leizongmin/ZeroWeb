# 刀k388 B2R 电池终判读（2026-12-14 21:12）

A=k385b r2 bin 16af2779（HEAD 3221b03d8 刀前基线）× B=k388 r3 bin bf0d2409（Edit A/B/C＋E1/E2/E3＋helper+k200 嫁接＋part04 笔误修）。
launcher 1806221 20:08:12 起跑，DONE 21:12:47，八腿串行（san→dp→tt→dom ×A/B）。

- sanitizer-api：A 1947/111/6 → B 1837/105/7＝**+6P/−6F 计分**。GONE-F 恰 6 案＝两目标页脸（sethtml-with-trustedhtml-createParserOptions +1P/−1F、sethtml-xml-document-sanitizer +5P/−5F）；NEW-F=0、P2F=0、页集 49=49、zz=0。唯一异常＝trustedhtml-unvetted-parser-options-default-createHTML.html B 臂 64P/1T（dP=−116）＝负载窗 wobble（见下），非字节回归。
- domparsing：3296/171/2 双臂全恒等（F 多重集零 diff、页集 88=88）＝零漂移。
- trusted-types：2963/19/16 双臂全恒等（页集 194=194）＝零漂移。
- dom：F 多重集 129=129 恒等、T 6=6 恒等、页集 464=464；ΔP=−223 全落 Range-mutations-dataChange（−109）/replaceData（−114）已知 ±150 截断抖动族，其余 462 页零漂移＝零回归。

## wobble 定谳（unvetted-default-createHTML 页）

「r3 bin 挂死」假说证伪记录：页 180 并发 promise_test＋WebSocket violation churn 贴预算边界，兄弟流 ZeroWeb-2 cargo test（load 30-47）争抢窗内 A/R1 早窗 180P 干净 vs r3 负载窗 64/96/101/141/156P 漂移截断——5 探针页＋12 体量切分页＋同源重建 r4（5d0a62ee）全部不能区分 bin（重建对照继承毒化时间窗反加强假理论）。**基线 A bin 同负载窗对照 59P@150s 否证字节绑定**；空闲三对照（load 2.36，21:05-21:11）**A/r4/r3 三 bin 全部 180P/0T/0F rc=0**＝interface-objects wobble 同族（时间窗双峰、bin 无判别力）。battery B 臂该页 64P/1T 系 B 腿（20:14-20:21）撞兄弟负载窗所致。

判读工件：judge-final.txt（全语料）＋san/dp/tt/dom 双腿 log＋launch 回执＋wobble-trio-idle.txt＋wobble-timeline.txt＋探针页副本（zz-k388p1-p12，语料内已 sweep）。
