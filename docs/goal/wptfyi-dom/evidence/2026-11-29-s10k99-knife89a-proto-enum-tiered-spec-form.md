# 刀89-A：接口原型 enumerable 分档开放＋A 档规范形收口（s10k99 / s10k99v2）

日期：2026-11-29 ｜ 刀体：`4ed09881e`（六文件 part01/02/03/05/part16-idl-proto/part16-interface-proto，+300/−103）＋v2 修复 `db19f048c`（part16-idl-proto.js +14/−5） ｜ 判读 bin md5：`bbd1ef6788e618bfd20cf84bd7371da2`（chain89v2 四腿 md5 恒等实测）

## 刀位重定谳

刀88 挂账「own 遮蔽 mask 泛化（Document/xmlDoc 136 行）」经电池 F 族透视证伪为次级——残面主形态是 **「property should be enumerable」614 行**（电池域）＝原型成员 enumerable:false，非 own 遮蔽。

### 分档设计依据

- **R3046 考古**：commit `7350c4e2b`（2026-08-09）＝元素 proxy expando 枚举面（has/ownKeys/gOPD 三 trap 管 own 面）；「原型面 for-in 零进」是引申契约；破钉先例＝scrollTop/scrollLeft enumerable:true 回滚（真实页面 for-in 依赖，注释笔录无 commit 号）。
- **枚举解耦原理**：for-in 是唯一沿原型链枚举的操作（Object.keys/assign/spread 只 own）；enumerable:true 只改 for-in 行为。shim 内部 78 处 for-in 全对内部 map/表，无原型面遍历。
- **M3 先例**：`51d8a6949` 将 HTMLCollection 原型 length/item/namedItem 转 enumerable:true，`b13988f2a` 对齐 part13.rs for-in 期望断言，enginelib 域零回归。
- **A 档（开 e:true）**：工厂域实例（Range/TreeWalker/NodeIterator/XPathResult/Attr/DocumentType/Text/Comment/AbortSignal/MutationObserver/DOMImplementation 等）——实例全 own 字面量面，页面 for-in 面≈0，零危。
- **B 档反名单 `_k89EnumFalse`（11 接口留 e:false）**：Node/Element/Document/XMLDocument/CharacterData/EventTarget/Event/CustomEvent/NodeList/HTMLCollection/NamedNodeMap——真实页面 for-in 高频实例域；NamedNodeMap 另有因（`el.attributes instanceof NamedNodeMap`＝false，zz-k89 探针实证，getter instanceof 判定会断合法实例读面）。**留刀89-B，须真实页面 corpus for-in 回归证据先行。**

## 刀面

1. **_defOp**：`enumerable: !_k89EnumFalse[iface]` 按档开放。
2. **_defAcc 升级形（A 档五件套，断言链一次到位——刀88 v2「推进到下一断言层 F 换形」教训）**：①desc enumerable:true；②getter/setter `!(this instanceof I)` 一律 TypeError（wrong-object throw 断言；A 档实例 own 字面量面，原型 getter 只被 idlharness 异型 receiver 触发，19 接口 instanceof 探针矩阵实证）；③getter/setter 命名 "get X"/"set X"；④**A 档 readonly set:undefined**（assert desc.set===undefined）；⑤writable setter 保留委托落 own 槽＋length 1。
3. **造后赋值工厂改 defineProperty own 直落（刀80b 同款陷阱）**：A 档原型 readonly accessor set:undefined 后，「Object.create(proto)＋赋值建 own」形工厂的赋值沿链找 setter 遇 undefined 静默丢——_zwMakeAttr 6 IDL 字段＋MutationRecord 工厂 ×3（rec/rec370/_r189rec）全改 defineProperty own 直落。
4. **零散规范形收口**（solo4/solo5 两迭代）：
   - NamedNodeMap 四 op 占位（item/getNamedItem/setNamedItem/removeNamedItem）具名＋arity＋instanceof receiver guard（NS 三兄弟＋length e:false 留 B 档）；R122 同步闭包 _nnmItemFn/_nnmGetFn 具名。
   - DocumentFragment.getElementById 具名＋nodeType 11 receiver guard。
   - HTMLCollection item/namedItem 具名；length getter 具名 "get length"（defineProperty fn.name 重命名手法）＋readonly 去 set 键（`set: undefined` 仍使 `"set" in desc` 为 true，须整键省略）。
   - Event.initEvent / CustomEvent.initCustomEvent 具名＋minOverloadLength 形参收 1（optional 参数从 arguments 取）＋instanceof guard（子类链 ProgressEvent/FormDataEvent/MessageEvent/SubmitEvent 全链 Event.prototype 实证）。
   - AbortSignal throwIfAborted/abort/timeout/any 具名＋abort length 0（optional any 不计）；MutationObserver observe 具名＋length 1（options 从 arguments 取）。
   - DOMImplementation 四 op 规范形（hasFeature 0/createDocumentType 3/createDocument 2/createHTMLDocument 0＝minOverloadLength optional 不计）——泛化臂 `typeof proto[name]==='function'` 守卫对既有挂载跳过，升级须就地规范形（solo3 迭代修复）。
   - part16-interface-proto：NodeIterator 5 readonly accessor＋3 op、TreeWalker 3 readonly＋currentNode writable 双包装＋7 op、XPathResult getter/op 具名——覆盖重定义形（泛化臂守卫跳过既有挂载）。

## 验证链

### solo（idlharness 两页过滤）

| 迭代 | F | Δ | 注 |
|---|---|---|---|
| 刀88 基线 | 1,226 | — | /tmp/k88-F.s |
| solo1 | 1,017 | −209 零 ADDED | 首轮刀面 |
| solo2 | 1,009 | −8 | R179 规范形 |
| solo3 | 985 | −24 | NNM/HC/DF＋AS/MO 编辑落 |
| solo4/5 | 979 | −6 | initEvent/initCustomEvent/throwIfAborted；solo5 恒等 979＝v2 setter 修复零门禁面影响 |

终态：**1,690P/979F，ADDED=0/REMOVED=247**。wrong .name/.length/getter-name 残面全清（B 档成员死于 enumerable 先短路，name/length 断言不达属预期）。

### 电池 chain89 v1 → 事故与 v2 修复

**chain89 v1（bin `c6400eab…`，13:53Z）**：san/tt/ref 三腿恒等，但 **dom 腿 ADDED=378**——单根因：_defAcc 重写把 readonly setter 对**全档**改 `set: undefined`，误伤 B 档 legacy 落 own 槽语义（刀81「readonly 在旧 own 数据属性形态一直可写，initEvent/initCustomEvent 重置面依赖」）。shim 内部 plain 节点创建/重置路径依赖原型 setter 落槽：

- DOMImplementation-createDocument.html **221 行**：XML 文档元素 prefix/localName/namespaceURI 赋值静默丢（`element.prefix expected null got undefined`＋`reading 'length'`）。
- Event-dispatch-single-activation-behavior.html **132 行**：`_zwMEl` 的 `node.classList = _zwMClassListFor(node)` own 挂载（part03:27645，R151/R152 先例修的正是本页）被 Element.prototype classList readonly accessor（set:undefined）拦截→sloppy 静默丢→getter 返 undefined→`e.classList.contains` TypeError。
- 零散 25 行：contentType（part06:9809 直赋）、detail 重置、cloneNode/lookupNamespaceURI/createAttribute 同根因。

**v2 修复（`db19f048c`）**：`set: (writable || !_upgrade) ? legacy 落槽 setter : undefined`——B 档 readonly 恢复 legacy 落 own 槽（B 档 idlharness test 死于枚举断言先短路，desc.set 断言从不执行，无门禁冲突）；A 档 readonly 保持 set:undefined；A 档 writable setter 不变。

**chain89v2（bin `bbd1ef67…`，13:17:52–13:34:41Z，16.8min，四腿 md5 恒等）**：

- san 773P/5F **恒等**（ADDED=0/REMOVED=0）
- **dom 59,483P/989F＝ADDED=0/REMOVED=247**（REMOVED 构成全落 idlharness 两页：any 129＋window?exclude=Node 118；族＝XPathResult/TreeWalker/XPathExpression/NodeIterator/Attr/DOMImplementation/AbortSignal/MutationObserver/NamedNodeMap/HTMLCollection/DocumentFragment/Event·CustomEvent init——与 solo 刀面吻合；行为页零 REMOVED）
- tt 2,288P/14F **恒等**
- ref 725/725（Layout 521/521＋Text 204/204）rc=0
- ΔP+24＝页预算截断落位（F 侧 comm 恒等为准；截断带先例不入归因）

### census

本轮未重测全量 census。按 battery REMOVED 247/ADDED 0（全落 idlharness 断言页）预期 **+247 → ~86,804**（刀88 基线 86,557），距 DC-3 ≥94,093 预期 ~7,289——下轮 census 实测收账。

## 门禁面教训（记录）

solo idlharness 页对 B 档 legacy 落槽语义**零覆盖**（B 档 test 死于枚举断言先短路）——setter 语义类变更的唯一安全网是全语料电池 dom 腿。v1 事故即 solo 全绿＋电池 378 误伤的组合：**原型 descriptor 语义变更必须先射电池再收账，solo 绿不构成免电池依据。**

## 残面挂账（更新）

- **刀89-B＝B 档 enumerable ~406 行**（Node 126/Element 105/Document 89/CharacterData 24/Event 46/EventTarget 6/NodeList 2/NamedNodeMap length＋NS 三兄弟 8 等）＋B 档升级形（wrong-object/name/length 断言层随 e:true 翻面解锁）——须真实页面 corpus for-in 回归证据先行（R3046 钉）。
- too-few-args 家族（operation arity throw 面，电池域 229）：HTMLCollection item/namedItem×2、DF getElementById×1、Event/CustomEvent init 已部分收（receiver guard 落），余量留独立刀位。
- iface-proto 46；EventTarget 9；Document/xmlDoc own 遮蔽 mask 泛化（降级次级——主形态 enumerable 已证伪）；XPathExpression createExpression Illegal invocation 4＋idl_test setup 2；classList 已 proxy 面 7 行独立刀位。
- 主文档 doctype isSameNode 路由自环（刀87 挂账，未触）。

## 工件

- solo 判读：/tmp/k89-solo{,2,3,4,5}.log＋/tmp/k89-F{,2,3,4,5}.s＋/tmp/k89-{add,rem}*.s
- 电池：/tmp/s10k99-chain89.log（v1）、/tmp/s10k99-chain89v2.log（v2）、/tmp/s10k99{,v2}-leg-{san,dom,tt,ref}.log、/tmp/k88-batt-{san,dom,tt}.s（基线名册）、/tmp/k89v2-b{add,rem}-dom.s
- 探针页 zz-k89-probe.html（跑后已删）
