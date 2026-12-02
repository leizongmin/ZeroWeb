# s10k106 · 刀93：op WebIDL 最短重载长度 arity 门全谱（v1 面一次收敛）

- 日期：2026-11-30（本地）
- 执行体：k93 刀席（单执行体轮）
- 基线：刀92 已推态（HEAD f8a349a24；dom F=368/solo 358F/san 5F/tt 14F+18T/ref 725 全绿）
- 二进制：`target/release/zero-wpt-runner` md5 `d474830246c6d27c8a37ba0d9a5b03bf`
- 源码冻结：part16-interface-proto.js `68e6b3c6ac221bdfb61170aa80727a13`（发射日志
  `/tmp/k93-launch.log`）

## 目标

刀92 收账后 solo idlharness 残 358F 三族分解（`/tmp/k93-resid.s`）：too-few-args 185 行
（52%）、proper-type 90、other 83。too-few-args 族根因＝idlharness.js
do_member_operation_asserts（resources/idlharness.js:2958-2996）对 arguments.length>0 的
operation 逐 i∈[0,minOverloadLength) 调 fn（i 个 suitable object）断言 throw
TypeError；shim op 是普通 JS 函数，少参静默走 undefined 形参＝不 throw＝恒红。刀90-D
只包 null-this 守卫无 arity 门。

## 刀面（单文件，part16-interface-proto.js 刀91 段后新增 IIFE，+185 行）

表驱动 14 原型对象 75 op＋AbortSignal.timeout static own 面：

- Node 9 op／Document 14／DOMImplementation 2／Element 15／CharacterData 5／Text 1／
  Range 12／EventTarget 3／**AbortSignal.prototype 3（part02 独立原型不走
  EventTarget 链）**／DOMTokenList 4／HTMLCollection 2／NodeList 1／XPathExpression 1／
  XPathResult 1。
- 壳形：读现行 desc.value 为 old → 新壳 `arguments.length < req` 先 throw TypeError
  （Chrome 消息形 `Failed to execute 'X' on 'Y': N argument(s) required, but only M
  present`）→ old.apply（90-D 守卫壳自然叠层，null-this 层行为零变化）。
- req 逐 op 对齐 minOverloadLength（leading 非 optional 非 variadic——createDocument=2
  非 3、prepend/append/before/after/replaceWith/replaceChildren/add/remove variadic
  req=0 不设门；createHTMLDocument/abort req=0 不设门）。
- fn.name/length 按 req 保留（90-A length 断言恒等）；重挂**原 desc 旗标**
  （routed op enumerable:false 面不翻）；window own 面下行重指（90-D 同循环——
  window.addEventListener === EventTarget.prototype.addEventListener 恒等保持）。
- 幂等钉 `fn._zwK93Arity`（重射防叠壳）。

### 包壳安全审计

shim 内部对全部表 op 零少参调用（危险形状 grep 全零：`appendChild()`/`insertBefore(`
单参/`setAttribute()`/`setStart(`单参等 31 形态全 0；唯一 `.supports()` 命中为注释）。
首版审计脚本 ERE 括号未转义全哑（无输出假绿）——重跑转义形态后定谳，零真实命中。

### 接收者 own 方法副本域（残行不归本刀的机制定谳）

卡住行＝接收者对 op 解析到 **own 方法副本**（assert_inherits 前置失败，探针实证）：
engine 实例 own 方法（document.createElement/getAttribute/setAttribute、Range 实例
setStart、impl.createDocumentType）、工厂字面量（xmlDoc.insertBefore）、proxy 面
（classList.toggle、qSA NodeList.item）。此域与刀87/92 own 遮蔽 mask 同族，属 mask
扩展刀位（engine 实例 own 方法域为下一刀候选）。

## 判读（v1 面一次收敛，chain 全绿）

| 腿 | v1 | 基线（刀92 v3） | comm |
|---|---|---|---|
| solo idlharness | 2344P/325F/0T | 2311P/358F | REMOVED=33/ADDED=0 |
| dom | 60,129P/335F/3T | 60,207P/368F/3T | REMOVED=33/ADDED=0 |
| san | 773P/5F/0T | 773P/5F | 双空恒等 |
| tt | 2290P/14F/18T | 2290P/14F/18T | F/T 双空恒等 |
| ref | 725/725 EXIT=0 | 725/725 | 恒等 |

- REMOVED=33 构成（三 idlharness 页）：any 6＋?exclude 19＋?include 8——EventTarget 族
  （add/remove/dispatch×多接收者）＋AbortSignal.timeout static＋HTMLCollection
  item/namedItem＋XPathResult snapshotItem＋Element attachShadow/insertAdjacent×2＋
  Node isEqualNode×6/replaceChild×3。
- **ΔP 算术闭合**：60,080−60,158＝−78＝靶域 +33（idlharness 三页 +18/+9/+6 恰等
  REMOVED）＋Range-mutations 双页 +5（dataChange +27/replaceData −22 已知截断振荡带）
  −单侧页 zz-k92xml-probe 116（刀92 探针页 k92 电池时在语料、本轮发射前已删——本轮
  探针页 zz-k93arity-probe 同样判读后、电池发射前删除，P 零污染）。零未解释残差。
- 探针 42 钉全过（门命中处 throw 本刀 TypeError 消息／足参路径全通／length-name 保留／
  window 恒等／desc 旗标保真 w=true,e=true,c=true）。

## 守卫与发射

- 全部跑动经 `./target/test-guard --per-proc-mem 4 --total-mem 8`（probe 300s/solo
  900s/ref 1200s）；两段式发射器 `/tmp/k93-p1.sh`（探针+solo）→ 删探针 →
  `/tmp/k93-p2.sh`（五腿，脚本内置探针在场 ABORT 门）。
- 电池 v1：23:21:59Z–23:38:26Z（16.5min，BIN_MD5 断言发射）。
- 构建期兄弟席 ZeroWeb-2 并发构建（独立 target 互不相涉）。

## census

census fold **87,428＋33＝87,461，距 DC-3 ≥94,093 余 6,632**。

## 残面挂账

- **too-few-args 余 152 行**：接收者 own 方法副本域（engine 实例 own 方法/工厂字面量/
  proxy 面）——mask/原型化扩展刀位，非 arity 门域。
- proper-type 90 行：own 遮蔽（attr0 engine own 模板/new Document()/doctype baseURI/
  childNodes 供值）＋类型检查面。
- other 83 行：Stringification/NodeList iterable/prototype object/NodeIterator
  detach/ShadowRoot customElementRegistry/idl_test setup（基线既有）等。
