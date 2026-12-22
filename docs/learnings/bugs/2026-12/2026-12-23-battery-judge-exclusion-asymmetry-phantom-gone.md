---
date: 2026-12-23
modules: engine
---

# 电池 judge 排除正则单侧施用产生幻 GONE——删页基线残留冒充治愈

## 问题描述

刀k518 电池 wc 腿判读报 GONE-F=27，表面像「本刀顺带治愈 27 脸」。逐页分解后：22 脸全落 `zz-k512b-probe*.html`——上一刀（k512b）收账时已删除的探针页，其基线 Fail 行仍在旧 failset 里；真治愈仅 3 脸（shadowroot-methods test-006/007 ×3）；另有 2 脸（declarative-shadow-dom-opt-in ×2）系**截尾伪治愈**——新 log 该页 Timeout 116/119 截尾点前移、两 XHR 脸未及判定即整页死，单页复跑仍 Fail。删页残留之外，这是第二种幻 GONE 形：基线与新 log 的**截尾点位移**同样把未判定脸算成离场。

## 根因分析

judge 函数的排除正则（`zz-k512b-probe*|zz-k518-*probe*` 页域）只施于 new 侧 failset 抽取，old 侧基线抽取无排除。探针页已从磁盘删除 → new log 不含其判定行，old 基线仍含其 Fail 行 → comm 差集必然出现这批"GONE"。这是 multiset 判读的通用陷阱：两侧集合的**页域不同**（new 无删页、old 有），恒等/GONE 统计把「页集收缩」计成「脸治愈」。验收门若只看 NEW-F=0 则不受影响（本例 BATTERY-PASS 有效），但 GONE 归因不分解就会虚报战果、污染残池台账。

## 解决方案

①judge 抽取两侧同施排除正则（old 侧同样 `grep -avE "$excl"`），或对 old 侧先按现役页集过滤；②GONE-F 非预期放大时（判据：数量≈已删探针页基线行数），逐页分解 GONE 集——`sed 's/ :: .*//'` 取页名去重对照磁盘存在性与新 log 页级 Timeout（截尾页脸数异常），删页残留与截尾位移均标幻治愈、不计战果，存疑页单页复跑定谳；③验收门设计上继续只绑 NEW-F/NEW-tout（幻 GONE 不产生假 PASS），GONE 仅作归因输入不作门判据，但贴预算页（判定行接近 Timeout 上限）的 GONE 需配 P 计数门防截尾伪治愈。
