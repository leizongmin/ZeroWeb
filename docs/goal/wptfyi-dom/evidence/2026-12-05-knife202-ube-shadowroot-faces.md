# 刀202（s10k202）证据：UBE SR 面三访问器（ownerDocument 爬链＋parentNode/parentElement null）＋轻量 shadow 跨文档插入 adopt 盖印——ownerdocument-002 18F / shadow-root-001 4F / ownerdocument-001 4F 全灭

日期：2026-12-05 ｜ 基线：k201 收编后 ｜ v1 电池 bin `5b708a0f06ff94d559a112c8af7f11aa`／**v2（REG 返修后）bin `4c5b3b44c4e49d83ecc831c85c710634`**

## 锚基线（k201 电池 `/tmp/k201-battery-wc.log`，Fail 多重集）

| 页 | 锚 F | 内容 |
|---|---|---|
| ownerdocument-002.html | 18 | `createNodeIterator(shadowRoot, 0xFFFFFFFF)` 逐节点断言 `node.ownerDocument === doc`（宿主＝detached createElement 产物，R194b 轻量面） |
| shadow-root-001.html | 4 | SR.parentNode/parentElement 恒 null（含嵌套 SR） |
| ownerdocument-001.html | 4 | T1/T2 SR.ownerDocument === doc；T4/T5 跨文档 append 后子树 ownerDocument 翻 host 文档 |

9 探针页（zz-k202-ube-probe{,2..9}.html）逐面定谳：轻量面（R179/R194b 字面量）SR 三属性全 undefined——`ShadowRoot.prototype`（part16 k105 块）仅 fullscreenElement，原型链不含 Node.prototype；handle 面（part04 trap）主文档域已正确（探针 Q3）。

## 刀面（3 文件 6 面）

| 文件 | 臂 | 内容 |
|---|---|---|
| part16-interface-proto.js | ShadowRoot.prototype 三访问器 | `ownerDocument`（`this.host` 沿 parentNode 爬链至 nodeType 9，断链回落 host.ownerDocument——spec dom-shadowroot-ownerdocument＝host 的 node document）＋`parentNode`/`parentElement`（恒 null，spec dom-node-parentnode——shadow root 恒为根）。`enumerable:false` 不入 idlharness own-keys 集（Node 继承成员不声明在 ShadowRoot 接口）；brand check `instanceof ShadowRoot` 同 fullscreenElement 形；handle 面经 get trap 先行不经此（零变化）。单点覆盖 R179/R194b/声明式视图/k123 克隆视图四面（均已 setPrototypeOf 本原型，逐一 grep 实证） |
| part03.js | R194b `_k202HostDoc`/`_k202Adopt` | host 的 node document 爬链（同 CE 派发 walk 形）＋盖印走查（复用 R330 形：handle 域 `__zwAdoptDocByHandle` 注册表／plain 域 own getter 遮创建 doc 槽 `__zwAdoptDoc330`＋childNodes 子树传播） |
| part03.js | R194b appendChild/insertBefore 钩 | 插入后 `_k202Adopt(c, _k202HostDoc())`——**appendChild 位次在 CE 派发之后**（见下 REG 返修） |
| part05.js | R179 同构三面 | 同 part03（宿主变量 `el`）——iframe 工厂等其余轻量宿主覆盖；detached 树 createElement 产物宿主走 R194b（part03:2191 注实证） |

spec：https://dom.spec.whatwg.org/#concept-node-insert step 1（parent 为 Document 或 shadow root → 以 parent 的 node document adopt）。

## 过程 REG 与返修（v1→v2，solo 配对 A/B 定谳）

v1 把 adopt 盖印放在 CE 派发（`_ceApplyConn`）**之前**：solo 配对 A/B 抓到 `custom-elements/adopted-callback.html` 71P/0F→57P/14F——14 红全为「Inserting a custom element into a shadow tree ... must enqueue and invoke adoptedCallback」：派发读 `c.ownerDocument` 作旧域，先章后 hook 使 old==new 跳派发。**k199 同形教训再命中**（该刀 v1 曾以 battery REG 实证后移位）。返修＝两文件 appendChild 盖印移至 CE 派发后（insertBefore 无 CE 派发维持原位）。

## 配对 A/B solo 判读（A＝k201 终版 bin 同源重建，B＝刀面 bin）

| 页 | A | v1 B | v2 B |
|---|---|---|---|
| ownerdocument-001 | 2P/4F | 6P/0F | 6P/0F |
| ownerdocument-002 | 0P/18F | 18P/0F | 18P/0F |
| shadow-root-001 | 0P/4F | 4P/0F | 4P/0F |
| adopted-callback | 71P/0F | **57P/14F REG** | **71P/0F 闭合** |
| dom-tree-accessors-001（挂账域） | 1P/13F | 1P/13F | 1P/13F 恒等 |
| dom-tree-accessors-002 / selectors-api-001/002 / test-005 | 全绿 | 恒等 | 恒等 |
| test-007/009/011、window-named-001（挂账域） | 1F/7F/1F/1F | 恒等 | 恒等 |
| upgrading / slots / slotchange-event | 28/26/32 全绿 | 恒等 | 恒等 |
| declarative-shadow-dom-attachment | 654P/0F | 654P/0F | 654P/0F |
| Element-interface-attachShadow（既有 2F 挂账域） | 4P/2F | — | 4P/2F 恒等 |

v2 判读：**+26 目标增益全数翻转，15 页 REG 集恒等（v1 adopted-callback REG 已闭合），挂账域红面零触碰**。

## 电池终判（20:49–20:58，corpus-only，bin md5 `4c5b3b44` 发射前断言）

F 478→452（−26 恰三目标页）、T 10→10 恒等、P 18,245。**页级 comm：GONE 恰三目标页（全页 F 清零）、NEW=∅**；(page,status,count) 三元组 comm：anchor-only 恰三目标页三行、new-only=∅；**描述级（page+desc 前五词）多重集 comm：new-only=0**（余页 Fail 集逐字节恒等）。电池 rc=1（有 Fail 常态留痕）。

## 判读方法注记

首轮 comm 曾双侧假不相交（NEW=462/GONE=488 全错）——提取式字段位错（`$3` 误作页名）产出退化行；memory「comm 基线提取式不对称假恒等」同族反向形（假恒等 vs 假不相交）。订正＝先 head 对比双侧行形状再以 `$2` 页名重提取，页级→三元组级→描述级三层收口。

## 电池终判（20:49:48–20:58:28，bin md5 `4c5b3b44c4e49d83ecc831c85c710634` 发射前断言，探针页已 park＝corpus-only）

wc 腿：**F 478→452（−26）、T 10→10 恒等、P 18,163→18,245（原始 ΔP+82＝确定性增益 +26＋gethtml.html 截断噪声族 +56〔逐页 Pass delta 唯一变动页，在案族不折入 census〕）**。F∪T 多重集 comm（子测粒度，锚＝k201 电池 488 行）：

- **only-anchor 26 行恰三目标页**（ownerdocument-002 ×18＝逐节点 ownerDocument===doc；shadow-root-001 ×4＝SR.parentNode/parentElement null；ownerdocument-001 ×4＝SR.ownerDocument＋跨文档 append 翻 host 文档）
- **only-new 0 行＝零 REG**（gethtml 截断噪声族本轮多重集恒等零漂移）

伴证：dom 语料侧 A/B sweep（Document-adoptNode／Document-importNode／Node-cloneNode／Node-appendChild）双侧 4/5/135/11 P 全绿恒等＝共享面零扰动。census：92,318＋26＝**92,344**，距 DC-3 校准线 ≥94,093 余 **1,749**。

## 残面挂账（非本刀域）

- dom-tree-accessors-001 13F：迭代器 set HEAD 先行时 BODY className Illegal invocation——访问路径依赖 stale-wrapper 面，独立刀。
- test-009 7F（selector 形状）、test-007 1F（label.for）、test-011 1F、window-named-001 1F（iframe）、disabled-shadow 1F、adoptedstylesheets 19F 簇：k201 挂账维持。
- k201 sel 域种子消费不对称 5F 潜面：独立刀（`_zwMQueryAll` 序列化源，波及共享面）。
