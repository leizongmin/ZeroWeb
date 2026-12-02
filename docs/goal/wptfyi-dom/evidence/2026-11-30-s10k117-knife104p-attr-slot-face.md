# s10k117 · 刀104'：Attr setter brand＋PI 兄弟 accessor＋attr/doctype 槽供值＋NodeIterator 3 op

**日期** 2026-11-30\
**刀位** s10k116 挂账清单四修面（刀103' 链式揭示③续）\
**刀体基座** 09228deed（刀103'，同流直落）\
**判读二进制** BIN_MD5 `ac796121bce4f362a51f188bcd144074`（k104b2 五腿电池；k104b1 `467d34a2` 为 Attr hasChildNodes 回归补钉前中间批）\
**HEAD 复验** push 时并入上游 css 流刀k184 `e0f8b5a65`（part03 @18451 WAAPI sizing regex 扩面，hunk 域与本刀不相交）＋.rs 域 9 文件——HEAD 复验 bin `08eb0e278bf893cee787616f6616272c`：solo 2655P/62F 与 k104b2 comm 零差＋Range-attribute-nodes 单页 26P/0F＝判读域自动闭合（提交号 rebase 重放 0a10fda28→f3aca08fb）\
**基线锚** 刀103'（solo 2636P/81F / dom 60,299P/91F / tt 2289P/15F / san 773P/5F / ref exit0）

## 四修面（part03 +59 行 / part06 +19 行 / part16 +30 行）

1. **Attr.value/nodeValue/textContent setter brand**（链式揭示③）：`_k104BrandSet(nm)`
   包层——instanceof Attr 判 throw TypeError＋name 钉 `set <name>`（length 1 天然）。
   接收者域全谱核过：part05 setAttribute 同步臂等经 `_zwMakeAttr` 产物 instanceof
   Attr 恒真，零行为变化。
2. **PI previous/nextElementSibling**：detached 厂 n7 在 `_zwMDefineSiblings` 后、
   mask 前装模块级共享描述符 `_zwDescPrev/NextElementSibling`（this 形闭包，无父臂
   返 null）——CharacterData.prototype deleg 自环 undefined 根因（og v5 基线契约
   不动，槽供值侧）。
3. **attr/doctype k91 槽供值**：`_zwMakeAttr` 补 6 null 槽（parentNode/parentElement/
   previousSibling/nextSibling/firstChild/lastChild）＋childNodes `[]` 盖
   `__zwLiveNL` 印（Symbol.hasInstance 判）；主文档 doctype（part06 IIFE）字面量后
   补 baseURI accessor（`_zwDocBaseURL()` 优先回落链）＋childNodes 印。
4. **NodeIterator.prototype 3 op**：刀89 循环缺席分支——brand check（instanceof
   NodeIterator，this=null/{} throw 面）＋`_zwMaskRawOf(this)[op]` 委托 own 闭包
   实现体＋name/length=0 钉＋w/e/c:true。

## k104b1 回归与追补（判读纪律一课）

k104b1 dom ADDED=1：`Range-attribute-nodes.html :: surroundContents() on an
Attr-rooted range throws HierarchyRequestError` 收 TypeError 非 DOMException。
**根因链**：childNodes 槽供值使 Range R210 partial check 的 `!cac.childNodes` 早退
臂对 Attr-rooted range 不再命中（undefined→[] truthy）→ 遍历真调
`node239.hasChildNodes()` → Node.prototype.hasChildNodes 是 k80 路由形
（`_k80DefOp` 读 `this[name]` 找真实现），Attr raw 无 own → 重入读自环
（`__zwK80Route` 命中）抛 TypeError('Illegal invocation')。探针 zz-k104rng r3
分步定谳（hCNcall THROW → 补钉后 boolean:false）。**追补**：`_zwMakeAttr` raw 补
`a.hasChildNodes = function () { return false; }`（spec：Attr 无子恒 false）——
k104b2 该行回 Pass、全腿零回归。

## 判读（五腿，BIN_MD5 `ac796121`）

| 腿 | 刀103' 基线 | k104b2 | 判定 |
|---|---|---|---|
| solo idlharness | 2636P/81F | 2655P/62F | **R=19/A=0**（ΔP+19＝ΔF−19 闭合） |
| dom 电池 | 60,299P/91F | 60,349P/72F T=3 | **R=19/A=0**（raw ΔP+50 含 zz 探针 9P；扣探针 ΔP+41＝19 翻面＋22 截断落位，F 集恒等） |
| TT | 2289P/15F | 2289P/15F | 恒等 |
| SAN | 773P/5F | 773P/5F | 恒等 |
| reftest | exit 0（521/521＋204/204） | exit 0 同 | 恒等 |

solo 19 行逐族＝Attr setter 2＋NodeIterator op 3×2页＋PI 兄弟 2＋doctype
baseURI/childNodes 2＋attributes[0] 槽 7，与四修面一一对应。dom comm 与 solo 同集
（REMOVED=19/ADDED=0）。探针页（zz-k104diag/zz-k104rng）判读后已删。

**判读纪律一记**：k104b1/b2 dom 电池跑时 zz 探针页尚在语料目录（9 Pass 行入
raw P）——基线 k103b2 log 零 zz 行（其探针发射前已删）；ΔP 扣探针行后再对账，
F 集 comm 为权威判。

## 挂账（105' 输入，s10k116 清单余项）

- **Event isTrusted own accessor 化 5 键**（value→accessor 形；写点谱广——
  part03:22422 R312＋part06 defineProperty 标记四处，须槽写点同步）
- Document.prototype 族 ~30（implementation/children/firstElementChild/
  lastElementChild/childElementCount/contentType instanceof/own 面＋fullscreen
  setter 形＋exitFullscreen/requestFullscreen reject promise）
- Element classList setter（PutForwards）/children/attributes instanceof
  （NamedNodeMap 全局缺席）；NodeList proto Array→Object（R198 RadioNodeList
  依赖面先核）/toString join 形/item own 面；Stringification HTMLDivElement 之谜
  （text 实例 own tag proxy 病面）；HTMLCollection primary；AbortSignal.onabort
  inherit
- Attr 同族余面：`contains` 等 k80 路由方法 own 缺席同形（本轮仅补 hasChildNodes
  回归所需——若后续刀触及 attr.contains 调用面再扩）

上游 TT 1 行跨流协调仍挂。DC-3 census 87,646 距验收线 ≥94,093 余 6,447（本刀
dom −19F/+41P 方向增益未入快照口径）。
