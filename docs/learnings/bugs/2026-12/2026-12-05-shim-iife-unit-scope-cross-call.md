---
date: 2026-12-05
modules: engine
---

# DOM shim 按单元 IIFE 切分——跨单元引用主 IIFE 闭包内名＝运行时 ReferenceError，只有 englib 全量能曝光

## 问题描述

刀192 批程 englib 腿（`cargo test -p zero-engine --lib`）一次性爆出 5 个
`t8k_websocket_*` 测试失败，报 `ReferenceError: _zwSafePush is not defined`，
栈定位 `WebSocket.addEventListener`。而同批 webidl/dom 语料腿（454/60,282 行
多重集）与钉测、探针页全部干净——问题路径不在任何语料页或 pin 覆盖面内。

## 根因分析

`js_dom_shim/` 的 part 文件是**字节精确切分的片段，不是作用域边界**，真实
单元结构由 IIFE 括号决定：

- 主 IIFE：part01..part06 前段（part06.js:28391 的 `})();` 收口）——
  `_zwSafePush` 等 `_zw*` 内部机具都是这个闭包的**局部名**；
- part06 尾段（28391..30099，WebSocket 单元）、part01c..part01h、part02a、
  part07..part18 各自是独立 IIFE 单元。

跨单元共享的唯一约定是 `globalThis.__zw_*` 单点出口（如
`__zw_ce_justify_*`）。刀192 批前一-session 把
`WebSocket.prototype.addEventListener` 的登记写改成 `_zwSafePush(_lstArr, cb)`
时，落在了 WebSocket 独立单元内——运行时标识符解析不达主 IIFE 闭包，
直接 ReferenceError。EventSource.addEventListener 同形改法落在主 IIFE
（part06:16）所以没事，说明这类错误与「改了哪一行」强相关，与「改法本身」无关。

暴露面窄的原因：ws addEventListener 只在 WebSocket 事件处理器注册时执行，
dom/webidl 语料页与六 cap 钉测都不触达；`node --check` 类静态拼接检查也
查不出（语法完全合法）。**englib 全量是唯一覆盖该路径的测试层**。

## 解决方案

该站点内联 `Object.defineProperty(arr, String(arr.length), {value: cb,
writable: true, enumerable: true, configurable: true})`（语义与 `_zwSafePush`
恒等，免共享原型 index key 分流），并加注释记录单元边界。

预防规则：往 shim 加函数调用前，先核调用点所在 IIFE 单元——分界锚点为
part06.js:28391；part01c 及以后的文件全部是独立单元，**凡引用 `_zw*`
裸名一律先确认同单元**，跨单元需求走 `globalThis.__zw_*` 出口或在站点
内联。判读时 englib 腿不可因语料腿全绿而省略——两者覆盖面不相交。

## 关联

- 刀192 批程判读：`docs/goal/wptfyi-dom/evidence/2026-12-05-knife192-hole-writer-family-closure.md`
- `_zwSafePush` 家族防护背景：part05.js `_zwSafePush` 头注（共享原型
  `Object.prototype` index key 污染分流）
