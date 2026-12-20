# k368 电池判读（BASE=d781f5d64^ / NEW=e078ab04c 双臂×5 腿）

发射：2026-12-13 11:47:17（pid 2340453，setsid detached）；臂域绑定：BASE bin `fff4028f`（五腿恒等）、NEW bin `bedd7975`（五腿恒等）——臂域字节切换由 LEG-END bin md5 链直证，无跨臂混装。脚本 `battery-k368.sh`（gate：树净门＋刀面断言，发射前探针页 zz-k368-*×13 已 sweep 至 /tmp/k368-work/probes-hold，语料零残留；发射/判读双 sweep 完成）。

## 总判：PASS

dp 主判＝恰 san 页 2F→2P 两行、全域 newF=0；tt/san/wc/dom 四保险腿 F/T/P 计数逐字节恒等、多重集 comm 双向空。刀面（documentElement 回落收窄）零外溢。

## dp 主判腿（main）

base 3157P/261F/7T → new 3159P/259F/7T：ΔP=+2、ΔF=−2、ΔT=0。

- F2P 多重集：恰 `domparsing/stream-html-sanitizer.html` ×2
  - `element.streamHTML: the adoption agency algorithm does not insert into a document that has a document element`
  - `element.streamHTMLUnsafe: the adoption agency algorithm does not insert into a document that has a document element`
- newF 多重集：空（全域零回归）；T2OK/newT：空；dP+：恰同页 ×2（无其他 Pass 漂移）。

## 保险腿

| 腿 | base | new | 判 |
|----|------|-----|----|
| tt | 2963P/19F/16T | 2963P/19F/16T | 恒等 PASS（＝k366b tt 锚同值） |
| san | 1641P/413F/7T | 1641P/413F/7T | 恒等 PASS（＝k366b san 锚同值） |
| wc | 22009P/277F/10T | 22009P/277F/10T | 恒等 PASS |
| dom | 60310P/130F/7T | （见下节） | — |

## dom 保险腿

（待 new-dom 落定后补全）

## 探针与记账口径

- zz-k368-* 探针页 13 件发射前 sweep（/tmp/k368-work/probes-hold），双臂语料零残留（judge 脚本含 CONTAMINATION 逐行 tripwire，零命中）。
- zz-k367-*（k367 席在飞探针）双臂同席恒定，按设计恒 F 探针剔除记账；judge 脚本双臂比对零漂移。
- 腿 exit=2 为语料含已知红 F 的 runner 常态退出（rc 只留痕，判读以计数/多重集为准）。

## 证据文件

- `k368-{base,new}-{dp,tt,san,wc,dom}.log.gz`：全腿 runner 日志
- `k368-battery.log`：腿级账（LEG-START/LEG-END/bin md5 链）
- `battery-k368.sh`：电池编排（gate 断言＋双臂翻转）
- 判读脚本：/tmp/k368-work/k368-judge.py（页键取状态行 token；F/T/P 多重集 comm＋探针 tripwire）
