---
date: 2026-12-21
modules: wpt-runner, battery-judge
---

# 电池 NEW-F 假回归第三形：基线臂页级报告截断（页 Timeout 截尾）而非刀面回归

## 问题描述

k467r4 电池 judge（armA=c5a423bc 基线 vs armB=f431f034 刀面）报 NEW-F=2：`shadow-dom/declarative/declarative-shadow-dom-opt-in.html` 的两个 XMLHttpRequest document.open 子测脸被判「刀面新增回归」，阻断落库门（NF=0）。但同日双 bin standalone（单页、同 guard 包络、同乘数）两臂逐行恒等：110P+8F，两脸**双臂同红**且报文相同（`doc.close is not a function`／`Unable to find wrapper element`）——刀面若真回归，standalone 必现差异。

## 根因分析

电池双腿是**单进程跑全语料**（405 页共享运行时状态），同一页的行为与报告完整性与 standalone 不同；face 级 comm 差集读的是**报告行**，不是行为。本案真相分两层：

1. **报告截断（假 NEW-F 的直接机制）**：该页尾部有两个依赖 postMessage 的 async 子测永不完成→页必然走到页级 Timeout；Timeout 触发时已「完成但未落盘」的尾部子测归组随墙钟抖动。r4 轮 armA 的 DSD 页段恰在末尾 3 个子测（XHR 三件套：1 Pass＋2 Fail）落盘**前**被截，armB 则全数落盘。per-page 报告行数对账：405 页中**仅此一页**失配（armA 116 vs armB 119，差 3＝XHR 三件套）——其余 404 页逐页计数恒等，截断定谳铁证。r2 轮电池 armA 同页该两脸有 Fail 记录（log 行 5455）佐证基线字节本来同红。
2. **基线真红（与刀面无关的共有行为）**：XHR responseXML 文档是 `_zwParsedDoc` 薄产物（part02 工厂），其 prototype 只有 open/write/writeln，**无 close face**——`doc.close` 在新鲜进程恒 `undefined`（探针 DIAG `types1.c:"undefined"` 双臂同值）；face2 的 clone 丢 wrapper 同为 `_zwParsedDoc.prototype.cloneNode` 产物形态。这 2 脸在语料语境本就是红的，刀面既未引入也未修复，comm 镜像把它读成 NEW 纯属 armA 报告缺失。

与同轮另一假信号同族：judge 管道 `grep -v` 缺 `-a` 吞 NUL 流（假地板 592）——两者都是**报告流完整性**问题而非行为回归：一个吞中间段（NUL），一个截尾段（页 Timeout 竞报告窗口）。

## 解决方案

judge 判 NEW-F/GONE-F 前增加 **per-page report-count parity 门**：对两腿日志按页名 join 计数（`grep '^Pass\|^Fail\|^Timeout' | 按页名 uniq -c | join`），失配页＝截断嫌疑页；脸级差集只在计数恒等页可信。截断定谳三证：①计数失配页（且仅该页）脸数差＝差集脸数；②同 bin standalone（或跨轮同字节腿日志）行为恒等；③历史轮同臂日志有同脸记录。成立则补跑截断臂，不改刀面、不动 bin 槽。

本案落库由孪生席以三证合流先行裁定（commit 0f7be6dde，基线臂「自漂移」表述），本席事后 forensic 独立同结论并补机制层——非行为漂移，是**报告截断**：armA 行为与其他任何轮恒等，缺的是 3 行报告。残账：该页两 XHR 脸作为基线域观察项（`_zwParsedDoc` close/cloneNode face 缺席），与刀面族账分离。
