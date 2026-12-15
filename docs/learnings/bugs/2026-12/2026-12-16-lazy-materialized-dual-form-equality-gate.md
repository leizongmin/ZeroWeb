---
date: 2026-12-16
modules: engine/js_dom_shim
---

# 等值门必须锚定懒物化后的形态，不能对物化前原串

## 问题

k120 印章臂（data:/blob: text/html 载荷文档级树）引入脚本变异 resync 时，变异门用
「body 视图 live 序列化 ≠ 原始 markup bodyInner」判「脚本是否触碰过文档」。门对
未触碰文档恒误触发，resync 把 body 视图物化伪形喂回 recon 再解析，24 案
（scriptdata01/tests16 族，script-data-escaped 或未闭合 script 形）翻红。

## 根因

body 视图（part03 bodyView）是懒物化双形态面：`_tree` 未建时 `innerHTML` getter
返回原串 bodyHtml；首次查询经 `ensureTree()`→`_zwMBuildBodyTree(bodyHtml)` 以
`<body>…</body>` 包装层走全文档解析。script-data-escaped（`<!--`→escaped→
`<sCrIpt>` 双转义→`</script>` 回 escaped）或未闭合 script 的 tokenizer 状态下，
包装层自身 `</body>` 落 script text（end-tag-other→字符 token），物化序列化恒含
`</body></script>` 伪形尾。物化前后 getter 形态不同（原串 vs 序列化伪形），
对原串的等值判在物化后恒失准。

五钉时序 diag（factory/entry/pre-exec/post-exec/pre-resync/resync 六观测点）是
定位关键：树 B（消费面）全程稳定、脚本体零改变，污染在 resync 首读树 A 时已
存在——排除脚本、排除 resync 自身，收敛到建树期。

## 解决

比较两侧统一到同一形态：工厂期先经 `textContent` 读取触发 `ensureTree()` 强制
物化（同惰性查询路径，零外部行为），再取 `innerHTML` 快照作门基准；resync 时
live 用同一 getter 读取。伪形两侧同形抵消——未触碰文档零重建，脚本变异才过门。
顺带消除「物化时点漂移」：物化提前到工厂期后，脚本查询不再触发物化不连续。

## 避免方式

- 对懒物化/双形态面（同一属性 getter 在不同状态下返回不同形式）写等值门时，
  门基准必须在消费时刻同通道同形式采集，不能存物化前原串。
- 引入「序列化→重解析」回写链路前，先验证序列化对目标形态是否 round-trip
  稳定：raw text（script/textarea/style）内容含标记序列时，包装层自身闭合
  标签会被 tokenizer 吞并，一次 roundtrip 即定着污染。
- 全量腿 A/B 是此类回归的最终网：门误触发表现为跨桶散布翻红（24 案无 共同
  码面），六桶 F2P/P2F/other 对账能把「刀面收益」与「门伪触发污染」分开。
