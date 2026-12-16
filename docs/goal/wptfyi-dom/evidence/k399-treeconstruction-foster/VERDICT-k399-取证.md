# 刀k399 取证定稿 — sethtml-tree-construction 5F（table 族 unwrap foster 落位）＋方案 Z 定谳（2026-12-16）

## 失败簇与期望形（zz-k399-tc-probe 探针 + 语料 .sub.dat 对照）

| 案 | 输入 | 引擎实测（foster 形） | 语料期望（提升形） |
|---|---|---|---|
| tc88 | `<table><tr><td>y</td></tr>x</table>` unwrap table | `["x", tbody[tr]]` | `[tbody[tr[td[y]]], "x"]` |
| tc89 | `<table><tr><td>y</td></tr><div>x</div></table>` | `[div[x], tbody[tr]]` | `[tbody[…], div[x]]` |
| tc90 | `a<table><tr><td>y</td></tr>b</table>c` | `["ab", tbody[tr], "c"]` | `["a", tbody[…], "bc"]` |
| tc91 | `<table><tbody><tr><td>y</td></tr>x</table>` unwrap table+tbody | `["x", tr[td]]` | `[tr[td[y]], "x"]` |
| tc119 | `<svg><foreignObject><div>x</div></foreignObject></svg>` unwrap foreignObject(SVG ns) | svg 子树形异 | foreignObject 提升后 div 进 svg |

统一规则反推：**unwrap 表族元素＝提升子插到原位，foster 前件移到提升子之后，随后相邻 Text 合并**（tc90 决定性：foster 件 b 与 table 后 c 合并为 "bc"；非 foster 前件 a 保持原位）。

## 关键定谳
1. **串域回环死路**（已证）：任何「提升子在前的串」经 `setHtmlUnsafeImpl` 重解析必被 foster 前插打回 foster 形——HTML foster 语义恒「插 foster root 前」。tc90 的 "bc" 合并同样无法经串域稳定达成（重解析按 InTable foster 拆开）。
2. **管线分叉**：WPT 页接收者是引擎 proxy（真树实体）→ `div.setHTML` 走 sel/handle **string face**（filter→serialize→写→重解析→rwcPostPass），mock 直装面（`_zwSanSetHtmlImpl` target 分支）不可达。tc 簇现状 foster 形＝写链重解析 foster 的自然产物。
3. **postPass 树域重排可行但需 foster 印记**：`rwcPostPass` 在真树上把标记 table 替换为子（树操作不重解析）——重排「foster 前件→提升子后」需区分「真 foster 前件 b」与「普通前件 a」（tc90），印记必须来自解析侧。
4. **解析侧基建在位**：zero-dom `TokenMeta{fostered, foster_target}`（parser.rs:336，html5ever foster 分支记账）；物化解析 `parse_html_fragment_with_scripting_materialized_meta` 已产 meta；**缺口＝发射面**：`deep_entry_json_unsafe`（非 `_m` 版）不发 foster 字段（`_m` 流式版发 `to`/`f`/`fid`）；shim mock 建树不消费。

## 方案 Z（下轮执行蓝图，跨 Rust/shim 多面刀）
1. Rust：`deep_entry_json_unsafe` 发射 fostered 印记（形如 `"fo":1`，meta 从 materialized_meta 取，元素/文本条目同发）。
2. shim：`_zwMBuildBodyTree`/`_zwMEl` 消费 `fo` 字段盖 `__zwFostered` 印记（k356 `__zwF` 同通道）。
3. sanitizer unwrap 臂（表族 defer 标记前）：mock 域重排——提升子插原位、带 `__zwFostered` 印记的前兄弟移到提升子后。
4. 串域保形：重排后 mock 树序列化→写真树→**postPass 真树域同语义重排**（写真树重解析仍 foster 形；标记元素真树前兄弟的 foster 件识别需真树侧印记链——**风险点**：真树 Node 印记通道待探，或改为 postPass 用「标记元素+解析 meta 交叉引用」旁路）。
5. 相邻 Text 合并：`_zwSanCoalesceTexts` 已有，接在重排后调用。
6. tc119（SVG ns foreignObject unwrap）单独取证：verdict ns 匹配命中后的提升域（SVG ns 序列化/重解析 ns 保形）——可能与 foster 簇无关的独立缺口。

## 关联小簇取证（2026-12-16 solo，bin 19de4ff9）
- DSR 族 3F（sethtml-with-declarative-shadow-root 2F＋sethtml-replace-with-children 1F）同根因：**unwrap/替换目标内的 `<template shadowrootmode>` 不应物化 SR**（保持普通 template）＋ unsafe 面 `{}` config 的 SR 物化缺口（`assert_not_equals null`）。k237 sr 视图印域。
- form-owner 1F：parseHTMLUnsafe form unwrap 后 input 的 form owner 断言 expected "i" got ""（语料语义待重读，可能 expected 侧是 form 关联成功形）。
- svg-animate 1F：setHTMLUnsafe 后 SVG `<set attributeName>` begin=0s 动画未执行（SMIL 执行面）。
- trustedtypes 1F：default policy fallback 面Unhandled rejection `TypeError: reading 'createPolicy' of undefined`——trustedTypes 全局/policy 工厂缺口。

## 环境备注
- 取证时盘上 bin 19de4ff9（孪生席重建，含 k398 码刀）；solo tree-construction 121P/5F 与 B 臂残量一致。
- zz-k399-tc-probe.html 留盘（gitignored 诊断脚手架；电池判读域 zz sweep 记账沿用）。
