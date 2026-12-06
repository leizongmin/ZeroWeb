# 刀k216：custom-elements/reactions 簇 C 收编（跨文档三连链 4F）

日期：2026-12-06。基线：k215 推送后 origin/main `a18abe2eb`，census 92,487（距 DC-3 线 94,093 差 1,606），电池基线 k215 round-2＝18686P/309F/10T（F∪T 319）。

## 探针归因（zz-k216-xdoc.html，逐面独立 container）

| 面 | 实际行为（修复前） | 根因 |
|---|---|---|
| B before / F replaceWith / G after（ChildNode ×3） | **未捕获 `Illegal invocation`**（子测中止＝corpus 3F 直接形态） | implementation-created 文档的 headEl（R207 工厂）无 before/after/replaceWith 自备供给 → `Element.prototype` 路由（part16-idl-proto `_defOp`）查 own 缺席抛 Illegal invocation（k80 安装器只盖主文档 doc/body/docEl；part05 _r522 只盖 CharacterData） |
| D replaceChild（Node ×1） | `['disconnected']`（链截断） | docEl 无 replaceChild own supply → 原型链回落通用臂——旧父摘除派 disconnected 后 adopted/connected 零补 |
| C appendChild（newDoc.body，对照） | 静默零反应 | body 字面无本地树方法（R3017 detached root 形态，s408 记档 corpus 未驱动不动）——非 corpus 面，探针页已剔除 |
| E adoptNode（对照） | `['disconnected']` | 同族缺口，非 corpus 面，探针页已剔除 |
| A 同文档 before（对照） | ['connected'] ✓ | 主文档域既有供给完好 |

## 刀面字节（part03.js 两处）

1. **docEl.replaceChild 自备供给**（R207 工厂，环 B 链形镜像）：NotFoundError 校验（childNodes identity）→ pre-insert 摘旧父（跨文档 disconnected 由旧父域派发）→ 定位 splice → `_ceApplyConn(newChild, true, doc)`（adopted+connected 补派，环 B 同参）→ `_r130WireSiblings`。
2. **headEl ChildNode 三件套**（before/after/replaceWith）：委托 `parentNode`（docEl）insertBefore **既有环 B 链面**（`_ceApplyConn(c,true,doc)` adopted/connected 补派在案，刀㉚ 先例）——零新链复用；字符串参数铸 ownerDocument Text；after 的 ref＝nextSibling（R130 getter→body，docEl.insertBefore(n, body) splice 即 spec 位）。

## 验证链

34 part 拼接 `node --check` PASS → `cargo build --release --bin zero-wpt-runner` 显式重建 → bin 刀面特征串 4/4 grep HIT（`grep -aF`）→ solo：探针页 **5P/0F**（A 对照＋B/D/F/G 全绿——disconnected→adopted→connected 三连完整序）＋ ChildNode.html **7P/0F**＋ Node.html **13P**（replaceChild 翻绿；残 cloneNode 1F 属簇 D 域另刀）。

## 电池判读（两轮纪律）

### round-1（bin md5 `a0557f18`，8.7 min EXIT=0）

**18177P / 305F / 10T**（F∪T 301；基线 k215 round-2＝18686P/309F/10T，F∪T 319）：

- **GONE=4 恰簇 C 键**（ChildNode after/before/replaceWith＋Node replaceChild，comm 字节级）。
- **NEWIN=0** · Timeout 10=10。
- **ΔP −509 页级精确闭合**：gethtml.html **−518**（截断 wobble 族下行摆，k215 轮 +432/+896 同族）＋刀面 **+4**（ChildNode 3/Node 1）＋zz-k216 探针页 **+5**（新页单侧，全绿）＝**−518+4+5=−509** ✓。

**round-1 零真 REG**。

### round-2 终判（同 bin md5 `a0557f18`，9.1 min EXIT=0）

**18337P / 301F / 10T**（F∪T 305）：

- **GONE=4 恰簇 C 键（字节级）· NEWIN=0 · Timeout 10=10**。
- comm 表观 GONE=8：另 4 键落 `declarative-shadow-dom-opt-in.html`——同页 110P→89P 截断摆动（k214 判例 110→86、k205/k206 110↔88 同签名）＝子测截断未跑非刀面收益，**不入账**（k214 同页同判先例）。
- **ΔP −349 页级精确闭合**：刀面 **+4**＋opt-in **−21**（110→89 截断族）＋gethtml **−337**（截断族）＋探针页 **+5**＝**+4−21−337+5=−349** ✓（零负项归零）。

## 判读门生效记录

两轮电池零真 REG：round-1 GONE=4 恰刀面键 CLEAN；round-2 键级复证（表观 GONE=8 中 opt-in 4 键判伪影排除）。本轮未捕获需修复回归面。

## census

92,487＋4→**92,491**（corpus-only；探针页不入 census），距 DC-3 线 94,093 差 **1,602**。

终判锚：bin md5 `a0557f187f129016b8e8515dc4d38f7a`（两轮同 bin）。
