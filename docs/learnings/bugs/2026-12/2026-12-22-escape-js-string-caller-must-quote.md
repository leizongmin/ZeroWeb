---
date: 2026-12-22
modules: engine,webview
---

# escape_js_string 产无引号体，调用方必须自补引号

## 问题描述

刀rpvpos（SPV 位置归因）注入 `globalThis.__zwSpvLaneSrc={};`（`escape_js_string` 产物直拼）后，probe 页位置字段停在旧值（inline 脚本 col 恒 11），无任何报错。

## 根因分析

`escape_js_string` 只返回转义后的内容体，**不带外层引号**；调用方把它当作完整字符串字面量拼接时，产生 `globalThis.X=raw code;` 形的语法错误。该注入点用 `let _ = sandbox.execute(...)` 吞掉了执行错误，语法错误静默——lane 载体从未落位，下游全部回退旧值。同族调用点若此前都带 `{}` 引号形则正常，唯独新刀点漏补。

## 解决方案

注入字符串载体一律 `{}` 手工补引号：`format!("globalThis.__zwSpvLaneSrc='{}';", escape_js_string(src))`。排查时若怀疑注入未生效，先探针读载体变量本身（`typeof globalThis.__zwSpvLaneSrc === 'string'`），不要只看下游字段值；注入点错误被 `let _` 吞掉时下游读 undefined 才是第一信号。
