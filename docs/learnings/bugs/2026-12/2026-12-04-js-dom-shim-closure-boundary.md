---
date: 2026-12-04
modules: engine
---

# js_dom_shim 闭包边界：part01 `(function(){` 起、part06 尾 `})();` 止，part07+ 全部闭包外

## 问题描述

刀174（window [Global] 成员品牌门）把 origin accessor 块初版放进
`part17-html-idl.js`，块内引用 part01b 定义的闭包助手 `_zwK174WinRecv`。
pin 首跑即 `ReferenceError: _zwK174WinRecv is not defined`（get origin 运行时），
而 part01/part01b/part05/part06 内的同名引用全部正常。

## 根因分析

shim 由 `generate_js_dom_shim()`（crates/engine/src/js_dom_bridge.rs）按
`include_str!` 顺序直接拼接为**一个**脚本，但不是单层作用域：

- `part01.js` 第 1 行开 `(function() {`，该 IIFE 到 **part06.js 结尾的列 0
  `})();`** 才闭合（`grep -n '^})();' part0*.js` 仅 part06 一处命中）。
- part01…part06 的顶层 `var`/函数声明共享这一层闭包，跨文件互见（函数提升
  与闭包捕获均适用）。
- **part07 及之后（part01c–part01h、part02a、part07…part18 等）在闭包外**，
  运行于全局作用域，只能消费 `globalThis` 上的公开面——注释里反复出现的
  「自包含 IIFE，仅消费 globalThis 公开接口面」即此含义。
- 拼接顺序上 part06 先于 part07：闭包内安装的 accessor 在 part07 的 boot
  赋值之前就位，这正是把 origin accessor 化放进 part06 闭包尾（而非 part17）
  的第二个理由——否则 boot 赋值会把 accessor 顶回数据属性。

## 解决方案

- 闭包内需要跨 part 共享的 shim 内部助手，定义放在 part01…part06 任意处；
  part07+ 的新块**禁止引用闭包符号**，只能走 `globalThis` 公开面或自包含。
- 需要在 part07 boot 赋值之前生效的属性改形（data→accessor），安装点必须
  在闭包内且早于 part07；part07 侧用
  `Object.getOwnPropertyDescriptor(globalThis, prop)` 探测 accessor 已挂
  即让位（刀174 的 boot yield-guard 形）。
- 排查手法：pin 报 `X is not defined` 且 X 明明在某个 part 里定义过时，先
  `grep -n '^})();'` 定闭包闭合行，再对符号定义点与消费点做「闭包内/外」
  归位，不要先怀疑拼接顺序或提升失效。
