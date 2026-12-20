---
date: 2026-12-15
modules: engine,dom
---

# querySelector 三实现臂拓扑——selector 缺口须按 face 归因后三臂齐修

## 问题描述

刀k392（sanitizer javascriptURLs 字段族）收口时语料 `sanitizer-javascript-url.html` 残 1F：`div.querySelector("[*|href]")` 兜底断言恒 null。前期诊断把该查询归因到 k388 mock 树 walker（part02.js），修补后 probe 仍 `hit=false`；对真实语料 face 的实现身份误判使第一轮修复不可达。

## 根因分析

shim 的 `querySelector` 按**元素来源**分派到三套实现，同一选择器语法在三套里的支持面不同：

1. **real-tree 臂**（`crates/dom/src/query.rs` `parse_simple_selector_ctx`＋match 臂）——真实文档/真树元素：`Element.prototype` 级 R158 守卫 wrapper（part04.js）→ 刀176 主文档臂（part06.js）→ host `__zw_query_match` → 桥进 Rust。
2. **k388 mock 树 walker**（part02.js）——`parseHTMLUnsafe`/解析产物包装节点，仅 `#id`/裸 tag/（k394 起）`[*|attr]`。
3. **R2928 handle-world 匹配器**（part05.js `_handleQueryFirst`→`_parseSelectorListOf`→`_parseCompoundOf`→`_parseAttrInner`/`_matchAttrOf`）——`createElement`/shadow root/fragment 等 handle 元素的子树查询；属性内名 regex `[\w:-]+` 不接受 `*|` 前缀。

判别方法：探针里 `String(el.querySelector).slice(0,60)` 取实现函数头的注释锚（「R158：非法选择器守卫」「刀176：主文档 own 查询面」等），对照 part 文件源码定位实际被调臂——一次探针直接终结三选一猜测。

## 解决方案

- 修 selector 语义缺口前先跑实现身份探针（impl identity），确定语料 face 走哪一臂；同一语义按 face 清单**多臂齐修**（k394 三臂：query.rs/node.rs `any_ns` 分派＋part02 `_zwK392AttrHit`＋part05 `_parseAttrInner` anyNs 旗）。
- 语料断言常见 `主路 || 兜底` 结构（`a, mrow`?.hasAttributeNS || `[*|href]`）：主路在任何引擎命中则兜底永不执行——探针必须对准语料**实际到达**的 face 与分支，而非按读代码建立的模型 face。
- 任何一臂的 `any_ns=false`/非接管形路径保持逐点恒等（`get_attribute` 直落、helper 返 null 不接管）＝其余选择器零回归的结构证明。
