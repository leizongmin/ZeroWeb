---
date: 2026-12-21
modules: engine
---

# DOMTokenList 反射扩族时 set trap 第二写路径漏参数化（k289 遗留八处硬编码）

## 问题描述

`_classListProxy(sel, handle, attrName, supportedTokens, ciTokens)`（`crates/engine/src/js_dom_shim/part03.js`）自 R374 起以 `attrName` 参数承载 relList/sandbox/sizes/htmlFor(output)/controlsList/blocking 等非 class 的 DOMTokenList 反射，k289 又补 ciTokens。但其 Proxy `set` trap 的 `value`/`nodeValue` 字面值写路径 8 处仍硬编码 `'class'`：attr 直写（`__zw_set_attr(_handle)`）、MO old 值读取（`_mo_any_wants_attr_old`/`_mo_read_attr`）、CEReactions 旧值与派发（`_ce_attrValue`/`_ce_dispatchAttrChange`）、实例层同步（qname 比对与 `_zwAttrInstUpsert`）、`_mo_notify` 的 attributeName。结果：`el.focusGroup.value = "x"`（经 part05 PutForwards setter 委派）把值写进 **class 属性**，缓存却已更新——读侧 `.value` 假绿、`getAttribute('focusgroup')` 恒 null（idl-reflection「写穿 null／清空不落」三钉面红）。relList/sandbox/sizes/controlsList/blocking 的 stringifier 写路径同病（潜伏面：既有测试只读不写故未爆）。

## 根因分析

扩 API 参数化时只改了「主写路径」（`write()` 函数——add/remove/toggle/replace 走的 runUpdate 臂，其内部 attrName 贯穿正确），漏了「第二写路径」（Proxy set trap 的字面值写臂——value setter 不规范化、独立于 write()）。两条写路径物理分离（相隔约 60 行）且 set trap 自成完整的缓存/attr/实例层/CEReactions/MO notify 五站序列，任何一站漏改都产生「缓存与属性分裂」的假绿。字面值写臂对 classList 行为逐位不变（attrName==='class'），故既有 class 面全绿掩盖了参数化缺口——只有非 class 列表的**写**测试能暴露，而当时新增的调用点（focusGroup）恰在后续刀才补写测试。

## 解决方案

set trap 八站全改 `attrName`（commit 6bd8bb038，刀k486）。避免方式：给既有多调用点的内部函数扩参数时，grep 该函数体内**全部**旧字面量（含 trap/get、双臂写路径），一次清零；新增非 class 反射调用点时，验证矩阵必须覆盖「value setter 写 → getAttribute 读回」往返（只测读侧会漏整条写路径）。同型审点：k485 的 `_defineDocOnHandler` 接线（IDL 表只供存在性、setter 落槽需清单）同属「第二接线点」遗漏族。
