---
date: 2026-12-23
modules: engine, webview
---

# 交付面 raw 扫描计数 script raw text 内的标签字面量，与 DOM 枚举错位一侧

## 问题

刀cspmeta（meta CSP 插入点作用域旗标 `extract_script_before_csp_meta_flags`）首轮探针（probe-meta2）暴露：`default-src 'self'` 页 body inline 脚本未受检执行（BODY_RAN:true、零 SPV），而 meta 前脚本反而正常豁免。旗标表按原文 `<script` 出现序对齐 `extract_script_csp_info` 的 DOM 全量 script 序号，逐面复核两表各自正确，错位发生在「原文扫描」这一侧。

## 根因

runner 投递面把整份 testharness.js 源内联进 harness 块（`replace_script_source_fidelity` 原位替换）。vendored 源 4987 行 JS 文档注释含 `<script>` 字面量（`get_script_url` 注释：「first <script> tag in the page」）。按 HTML tokenizer 语义，script 元素 raw text 内的字面量不是开标签，DOM 枚举不计；朴素 `find("<script")` 扫描计入。旗标表因此比 DOM 枚举多一项，且此后每个 DOM 序号读到的都是**更靠前一项**的旗标——在本页形态恰好读到 harness 注释项（meta 前 = true）＝body inline 被误豁免。错位方向恒向「更早、更可能 meta 前」偏，失效模式是**误豁免**而非误拦截。

关键结构点：harness 内联在页 testharness.js 标签原位（不总是 head 顶），字面量数随 vendored 源固定（当前 1 项）；凡 DOM 序号 ≥ 字面量所在 raw 序号的脚本全部偏一位。`extract_script_source_positions`/`extract_script_first_code_lines` 同为 raw 扫描、同承此错位，仅因 runner 经 config 覆盖面（csp_script_positions）兜住而未暴露——新对齐表不能沿用「raw 扫描天然对齐」假设。

## 解决

扫描改内容感知（tokenizer 对齐）：

1. 顶层面取 `<script`/`<style`/`<!--` 三者最先者；script 计数并记 `lt < meta_end` 旗标。
2. script/style 开标签后跳到闭合标签 `>` 之后再继续扫描——raw text 内字面量不再计入。闭合名后随字母数字不算闭合（`</scriptx` 不终止，tokenizer end-tag 名全等）。
3. 注释体单独分支：`<!--` 本身不含 `>`，闭合必须找 `-->`；若复用开标签 `>` 扫描会命中第一个 `-->` 的 `>`，随后找下一个 `-->`，静默漏掉一整段注释体和其后真元素（实现期自捕，测试钉面覆盖）。
4. 残差显式挂账：attribute value / template 内容含 `<script` 仍可能错位（同既有口径注记）。

钉测四形：脚本体字符串/注释字面量、注释体字面量＋`</scriptx` 边界、style raw text 字面量、meta 前后 style 真元素不占 script 序号。

## 避免方式

- 在「内联 JS 源的投递面」上做任何 raw 文本扫描并与 DOM 枚举对齐时，必须内容感知（raw text + 注释）；裸 `find("<标签")` 只在无内联源注入的面安全。
- 对齐类修复的探针判据要含「页内 JS 字符串写目标标签字面量」的负形——字面量错位的失效方向是误放行（安全面），探针只测「该拦的拦了」会漏判。
