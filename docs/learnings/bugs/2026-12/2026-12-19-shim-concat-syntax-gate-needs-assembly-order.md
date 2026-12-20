---
date: 2026-12-19
modules: engine
---

# shim 拼接语法门必须按 generate_js_dom_shim 装配序拼接，glob 字母序出假 SyntaxError

## 问题描述

shim 修改后做 `node --check` 语法门时，用 shell glob `cat js_dom_shim/part*.js`
按字母序拼接 37 个 part 文件，得到 `Unexpected token 'var'`（part02 crypto 区
`var parts = out.split(',')` 处）等 SyntaxError——而真实 runner（cargo 构建，
shim 由 Rust 侧 `include_str!` 按显式顺序拼接）刚跑完 1286 页全量腿零语法问题。
同一份「看似合法」的 /tmp 旧 concat 产物通过检查，进一步误导定位到自己的 diff。

## 根因分析

1. **装配序 ≠ 字母序**：`crates/engine/src/js_dom_bridge.rs`
   `generate_js_dom_shim()`（约 8507 行起）以固定顺序 push
   `include_str!("js_dom_shim/…")`：part01 → part01b → part02..06 →
   part01c..01h → part02a → part07 → part08a → part08 → part08c → part08b →
   part08d → part09 → part09b → …。glob 字母序把 part01c–01h 排在 part02 前、
   part02a 排在 part02 后、part08c/b 顺序颠倒——拼接串根本不是构建产物形态。
2. **边界在字面量内部**：part01b/part02 边界在 `_zwSubtle` 对象字面量内部、
   part02 尾在语句中间（历史上字节精确切分残留），乱序拼接必然在语句中间断开。
3. **parts 自平衡**：part01.js 首行 `(function() {`，part19-pepc.js 尾自带
   `})();`——拼接后**无需**外补闭合；多补一个 `})();` 反而在 236000 行处报
   `Unexpected token '}'`。旧 /tmp concat 通过检查可能是构建者用了正确顺序，
   不能当作 glob 法可行的证据（对照物谱系要先核，见
   [[2026-12-19-baseline-artifact-lineage-must-match-current-tree]] 类教训）。

## 解决方案

语法门用与构建一致的顺序拼接（37 个文件名可从
`js_dom_bridge.rs` `generate_js_dom_shim()` 的 `include_str!` 行按行序提取）：

```bash
cd crates/engine/src/js_dom_shim
cat part01.js part01b.js part02.js part03.js part04.js part05.js part06.js \
    part01c.js part01d.js part01e.js part01f.js part01g.js part01h.js \
    part02a.js part07.js part08a.js part08.js part08c.js part08b.js part08d.js \
    part09.js part09b.js part10-typed-om.js part11-color.js part11-computed-color.js \
    part12-trusted-types.js part13-sanitizer.js part14-trusted-sinks.js \
    part15-positional.js part15b-docwrite-session.js part15c-dpu.js \
    part16-idl-table.js part16-idl-proto.js part16-interface-proto.js \
    part17-html-idl.js part18-exclude-idl.js part19-pepc.js > /tmp/concat37.js
node --check /tmp/concat37.js
```

要点：不加闭合括号；文件清单以 `grep -c include_str` 计数与 `ls` 对账（当前
37 个）；新增 part 文件时先在 `generate_js_dom_shim()` 挂序再进语法门。
