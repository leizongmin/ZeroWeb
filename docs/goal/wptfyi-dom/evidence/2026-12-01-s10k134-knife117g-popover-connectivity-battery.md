# s10k134 · 刀117g 判读：popoverTargetElement 连通门 root 归一（k111 暗雷 225F 清偿）

- 日期：2026-12-01
- 基线：k117f 收口态（1046c6b9f + 恢复的刀117e 条目 de01c7b2f）
- 刀面：`crates/engine/src/js_dom_shim/part04.js`（+41，md5 `5d5e469d9c71ffa4b709e2843265f6ef`）
- 钉测：`crates/engine/src/js_dom_bridge_tests/part09.rs` `test_popover_target_connectivity_k117g`（+82）
- 终形 bin：`/tmp/k117g2-arm.bin` md5 `0745da1bb42d896f0f6093da23f3761d`
- 废弃 bin：`/tmp/k117g1-arm.bin` md5 `b82abafd630d636e3fe400b5470d2877`（v1 ownerDocument 逐键版，有 detached 错放缺陷，未用于判读）

## 一、根因链（probe 六臂定谳）

k111（2f969bef0）给 `popoverTargetElement` getter 加了 spec「get the attr-associated
element」连通门：显式引用 store 命中后，以「invoker 祖先链集合 ∩ 目标祖先链集合」
非空判定 shadow-including root 相等，miss → null。

WPT `shadow-dom/reference-target/tentative/property-reflection-idl-setters.html`
225F 全页 `expected Element but got null` 的形态（三臂 A/B 定谳归 k111 非 117f，见
s10k133 判读）在本轮定位到精确根因——**R220 双树伪影**：

- 测试序列：runtime `createElement('button')` + `appendChild(document.body)`，目标
  host 由 `setHTMLUnsafe` 产出（parse 形）。
- probe P5 拓扑 dump：`HOST[DIV#zz-host-p5 > BODY]`（链两跳即终——parse 树链顶合成
  body 字面量 parentNode=null）vs `BTN[BUTTON > BODY > HTML > N9]`（runtime 链完整）。
- **两个 BODY 是不同对象**：parse 侧集合 {DIV, BODY_parse}，runtime 侧集合
  {BUTTON, BODY_rt, HTML, N9}——交集恒空 → `_pteConn=false` → getter null。
- 邻居对照：anchorElement/interestForElement/commandForElement 同序列 Pass（通用
  反射臂无连通门），独 popoverTargetElement 失败——k111 新面自证。
- probe 四臂分型：P1 runtime×runtime 连通 Pass（原语义）、P2 parse-form host Fail
  （修复面）、P3 setter 写 attr 健康 Pass（store/attr 无涉）、P4 attr 臂解析 Pass。

## 二、刀面两版演进

- **v1（k117g1 bin）**：交集 miss 后逐链取首个非空 ownerDocument 恒等即连通。
  probe 复验 P2 翻绿，但推演发现 detached 缺陷：摘除后的 host ownerDocument 仍恒等
  主 document，OD 门会错放连通——spec 要求 detached 目标 root=自身 → null。
  （v1 bin 冻结后废弃，电池发射 2 分钟内停批，未用于任何判读。）
- **v2 终形（k117g2 bin，判读域）**：root 归一键——链上行（含 nodeType 11→host 跨
  shadow 跳转）到顶层：顶层 BODY/HTML 字面量取 ownerDocument 折到 document 键；
  nodeType 9 即 document 自身；其余顶层（detached 元素、shadow 片）直接做键。
  终形 probe 六面全绿：P1/P2/P3/P4 ＋ P6 detached 断连（v1 会错放）＋ P7 shadow
  invoker 同 root 连通。

## 三、电池九腿判读（vs post2 k117e 锚 + k117f9 wc 锚）

| 腿 | F（post2 锚） | F（本刀） | 判读 |
|----|----|----|----|
| solo | 7 | 7 | F 集恒等 |
| domparsing | 117 | 117 | 恒等 |
| dom | 8 | 8 | 恒等 |
| quirks | 35 | 35 | 恒等 |
| domxpath | 0 | 0 | 恒等 |
| tt | 15 | 15 | 恒等 |
| san | 5 | 5 | 恒等 |
| wc | 795 | 787 | FIXED=225/REG=0（对 k117f9 锚 1012F） |
| reftest | — | — | Layout 521/521 + Text 204/204 |

- **wc 判读域教训**：post2 锚是 k117e 态（k111 之前的 795F）——225F 的 property-
  reflection-idl-setters 在该锚里全 Pass，对它判读本刀增益恒为不可见。正确基线是
  k117f9 态（1012F，含 k111 的 225F）：1012 − 225 − 1（probe2 页污染）= 786？否——
  1012 − 225 = 787，probe2 删页后复跑 wc2 腿恰 787F。**census 增量对正确基线做 key
  join**（battery-anchor-contains-earlier-gains 的反向：锚缺刀前红）。
- **probe 页 corpus 污染**：首跑 wc 腿 788F 含 zz117g-probe2 探针页故意红 1F（P5
  assert_true(false) dump 面是探针自伤非页面行为）。删三个探针页后重跑 wc2 腿取
  洁净判读 787F。探针页用完即删（s10k28 zz 探针教训重演）。
- 七腿恒等的锚域传递：k117f9 态七腿 F 集＝post2 态（s10k133 判读已证），故本刀对
  post2 恒等 ⇒ 对 k117f9 亦恒等，传递闭合。

## 四、钉测与全套验证

- `test_popover_target_connectivity_k117g`：①parse×runtime 交叉连通（k111 钉测
  R3073 ② 只钉同链 parse 组合的盲区补面）②detached 断连 ③setter 写 attr 契约。
  单测 1P；引擎套 --lib 4484P/4F（4 红 = r138/t54/r41/r2979 HEAD 既有挂账，
  4484P = 上轮 4483P + 本钉测）。
- fmt 零 diff；clippy `-p zero-engine` 零告警；pre-commit-guard PASS。

## 五、挂账新增

- popovertarget.html（tentative）3F＝HEAD 既有（基线臂恒等）：「host should not be
  toggled if valid reference target is set expected 0 but got 1」——referenceTarget
  有效性 × popover 激活交叉域，独立刀候选。
- probe P5 dump 中 shadowRoot 的 ownerDocument ≠ 主 document（sdOD=diff）——合成
  shadowRoot 归属域待归因，暂无失败面。
