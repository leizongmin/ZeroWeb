# 簇 A 规范锚钉定：Range.expand 非标准，契约＝Chromium 行为（seat 3d38c415，2026-12-19）

结论：**`Range.expand()` 不在 WHATWG DOM 标准内**；实现契约钉定为 Chromium 行为（语料页唯一 `rel=help` 锚），实现注释须标 non-standard 并引证。

## 证据三件

1. **DOM Standard 无锚**：经代理 fetch 全文 https://dom.spec.whatwg.org/ （2,691,486 字节，/tmp/dom-spec.html），python 定位 `id="dom-range-expand"` = **-1**（不存在）；全文唯一 "expand" 匹配＝`dom-nodeiterator-expandentityreferences`（NodeIterator 遗留属性，无关）。
2. **WPT 官方标记**：页名 `Range-expand-shadow.tentative.html` 的 `.tentative` 后缀＝WPT 约定的「对应规范文本尚未定型」标记。
3. **语料唯一帮助锚＝Chromium issue**：页头唯一 `rel=help` 指向 https://issues.chromium.org/issues/567936269 （Chromium shadow 边界修复的回归测试页）。MDN Range.expand 页 fetch 只回 JS shell 无正文（35,371 字节，非决定性，仅佐证该 API 文档地位边缘）。

## 实现契约（由 13 子测断言形态导出，最小实现面）

- **核心不变量**（10/13 containment 断言）：`expand()` 端点移动**不得跨越 `getRootNode()` 边界**——word/sentence 文本段搜索只在当前树的文本内走；遇 ShadowRoot 边界即止。
- **唯一语义断言**：after-host 面 `expand('word')`/`expand('sentence')` 自折叠点 `(textAfter,0)` 须扩到 `toString() === 'world'`——即 word/sentence 须沿同树相邻文本求词/句界。这是语料对分段质量唯一施压点（"world" 单词单句，简单分段算法即可满足）。
- **其余子测均为 containment-only**（flex-box 空元素点、video、嵌套 closed、display:none）：无相邻文本时保守不动（no-op）即可通过；block/document 粒度取同树块级祖先界/当前树整棵，Chromium 精确分段行为未被语料施压。
- **实现注释要求**：shim 实现处标 non-standard（引本档＋语料页＋Chromium issue），并按 recon 簇 A 修形行执行（R203 钳制约定兼容）。

## 对刀计划的影响

RECON 簇 A「规范锚实现时再钉」一项就此闭合——无标准文本可等，实现时以本档契约为准，不再有外部依赖。风险评级不变（低：新方法面）。
