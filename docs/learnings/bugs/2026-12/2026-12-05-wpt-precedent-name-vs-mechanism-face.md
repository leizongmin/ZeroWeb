---
date: 2026-12-05
modules: style-system,engine
---

# WPT 判例名指现象不指机制面——「invalid 序列化为空串」实为消费端 var() 形态，registered 属性自身直读＝initial

## 问题描述

刀k286（typed 注册属性分型失败 IACVT 标记旁表）v1 按判例名「Invalid values for registered properties are serialized as the empty string」（var-reference-registered-properties.html）字面实现：engine gCS 直读分型失败的 registered 属性时返回 `''`。首代电池 recon pva P2F=1：registered-property-cssom.html「Stylesheets can be modified by CSSOM」中 `sheetStyle.setProperty('--length', 'banana')`（registered `<length>`）期望 `'0px'`（initial）实得 `''`——v1 把判例的机制面读错了。

## 根因分析

两个判例描述的是**同一 invalid 态的两个不同读形**：

- **registered 属性自身直读**（gCS 该属性名）：计算值落 initial 兜底（css-properties-values-api 既有 `computed_value`「无声明值→initial」通道），永不序列化为 guaranteed-invalid——cssom 判例 `'banana'`→`'0px'`。
- **消费端 var() 引用**（`--unreg: var(--reg)`，unregistered 消费者）：替换视图必须剔除 invalid 名使 var() 替换失败传播 IACVT，消费者才序列化 `''`——var-reference 判例的 HTML 是 `element.style = '${name}: red; ${unregistered}: var(${name})'`，断言读的是 `unregistered`。

判例名「Invalid values … serialized as the empty string」指向的断言目标是**消费端**，不是 invalid 声明所在的 registered 属性本身。只读判例名实现，两个读形被压成了一个。

## 解决方案

- v2 撤直读 `''` 臂（initial 兜底通道既有正确），保替换视图剔除臂（P2F 修复本体）。终代 recon：F2P=1（直靶空串键）＋P2F=0（cssom 回归消失）双向闭环。
- 实现规范行为前先打开判例 HTML 看断言读的是哪个属性/哪个元素——判例名是现象描述，消费面要从测试代码定位；同名判例簇常按读形分裂（自身直读/消费端传播/后代继承三个 face 语义可互不相同且并存）。
- 电池 recon 的 P2F 键级差分是这类读形错位的系统探针：v1 直读臂 P2F 键（cssom）与 v2 F2P 键（var-reference）正好是同一机制的两个 face。
