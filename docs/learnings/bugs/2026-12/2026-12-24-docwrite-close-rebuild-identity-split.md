---
date: 2026-12-24
modules: engine, html5ever-local
---

# doc.write 写入期构造节点被 close 全量重建丢弃——identity 敏感升级必须挂重建树

## 问题描述

iframe 文档 `document.open()/write()/close()` 流程里，customized built-in（`<template is="x-y">`，tag 无连字符）在写入体升级走查（k118 write 臂）同步构造成功（ctor runs=1、captured 非空），但测试断言 `doc.getElementById("is-tpl") === captured` 失败：两个同序列化的不同对象。`this` 的元素 getter 全部 Illegal invocation 的形态还出现过一例（proto 挂上了但底层不是真元素）。

## 根因分析

两层分裂：

1. **CE 链断**：`class X extends HTMLTemplateElement` 的 super() 命中**接口 stub 生成体**（`new Function` 拼接）。升级在途时 `__zwIfaceSuperCreate` 按门返 null，而 k209 form/script wrap 与 HTMLElement 桥都在 part03 闭包内直接读 `_zwCeExisting` 消费——生成体是独立函数作用域，闭包变量不可达，消费缺失 → derived ctor 的 `this` 落普通对象。
2. **身份分裂**：k121 close 走 `_zwMakeIframeDoc(fullDoc=true)` 全量重建，写入期 k118 构造的节点被丢弃。重建树才是终态文档树；写入期 upgrade 产物成了孤儿节点。任何以「写入期构造对象 === 终态树查询对象」为断言的测试恒红。

## 解决方案

1. 闭包桥：在 `__zwIfaceSuperCreate` 同作用域暴露 `globalThis.__zwK533CeTake()`（取走并清位 `_zwCeExisting`，与 HTMLElement 桥消费同形），生成 stub 体内经 globalThis 调用消费。
2. 升级走查移到 k121 close 重建树（`_k533ReWalk`，只补 is-attr 臂）：写入臂撤 is-attr 升级。hyphen tag（autonomous CE）的写入期构造**不动**——其构造日志/序语义（k212 connected/constructed 序）依赖写入期时序，补挂重建走查会双构造。
3. getElementById 路由：close 重建盖后继章（`doc.__zwK533SuccessorDoc`），wrap 先走后继活树 childNodes walk（detHtml 重解析视图 ≠ 活树节点；模板内容不入 childNodes 故 getElementById 不泄漏 template content）。

## 避免方式

- 对 doc.write 流程做 identity 敏感的升级/标记时，先确认消费树是写入期树还是 close 重建树；close 全量重建是 iframe 文档的常态（k121），不是例外。
- CE 升级新通道（新接口 stub、新 wrap）必须回答「升级在途消费在哪」；`new Function` 生成体一律走 globalThis 桥，不直接引用闭包变量。
- AB 电池防假账：runner 的 positional filter 缺省时 `--wpt-dir` 的值会被吃成 filter（零命中假空跑），全量腿 filter 必须显式传 `''` 占位。
