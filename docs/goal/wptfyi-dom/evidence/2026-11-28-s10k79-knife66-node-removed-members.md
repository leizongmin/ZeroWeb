# s10k79 刀66：DOM 历史 Node 成员＝historical 3F 清翻（非 Element 节点 namespaceURI/prefix/localName null→undefined）

- 日期：2026-11-28（UTC 03:10 chain79 发射）
- 基线：chain78（刀65 后 dom 失败行 36＝Fail 26＋Timeout 10；bin `98d4038d7b7d`）
- 刀体：单文件 part04.js 三臂（localName/prefix/namespaceURI 分支非 Element 臂 return null→undefined），bin `b9197b40ff33`（发射锚断言＋链尾 md5 恒等）

## 判定（chain79，03:10:49-03:28:24Z 四腿 17m35s，链尾 md5 `b9197b40ff33`==EXPECT_BIN 恒等）

- **san 773P/5F** 恒等（5F 构成同既有基线；rc=2 既有常态）。
- **dom multiset comm：REMOVED 恰 3**＝historical「Node member must be removed: localName/namespaceURI/prefix」；**ADDED 1＝zz-k66-probe 遗留探针自噪**（发射前漏删的 FORCE-DUMP 探针页，判读闭合后已删）→ **净 33＝Fail 23＋Timeout 10 恒**。
- dom P 总 57,806 → 57,858（+52＝页预算截断浮动带，F 构成恒等排除）。
- **tt 2290P/14F/18T**：F/T 集恒等＋Pass 多重集 md5 逐字节恒等（`3f6d0b180a89…`）。
- **ref 725/725**（Layout 521/521＋Text 204/204）恒等，0 Error。
- **census：+3 → 84,732，距 DC-3 校准线 ≥94,093＝9,361**。
- OR 残账刀后＝散池 23F＋T 10＝33。

## 结构定谳（散池归簇＋zz-k66 探针三迭代）

- chain78 dom 36 行归簇：26F/18 页（最大单页簇 historical.html 3F）＋10T/10 页（crash/incumbent/webkit-alias 结构性页级 Timeout）。
- historical.html `isRemovedFromNode(name)` 十名循环（hasAttributes/attributes/namespaceURI/prefix/localName/isSupported/getFeature/getUserData/setUserData/rootNode）：每名 `assert_false(name in doc/doctype/text)`＋`assert_equals(x[name], undefined)`。
- 探针三迭代（FORCE-DUMP `assert_true(false, 'DUMP …')` 形）定谳对象形状：
  1. **主 document.createTextNode 产物＝宿主节点 proxy**（part06 `createTextNode`→`_wrapHandle`→part05 `_wrapHandle`→part03 `_makeProxy`）：instanceof Text、getPrototypeOf trap 报 Text.prototype、ownKeys 空、get 陷阱未知串属性走 namespaceURI 臂返 **null**。
  2. `doc`/`doctype`（implementation.createDocument/createDocumentType 产物）＝plain 对象，三 prop 读 undefined 已 PASS 形。
  3. 三 prop `in` 均 false（has trap R129 白名单 miss）→ 首断言 `assert_false(name in x)` 全过，挂的恰是第二断言 null≠undefined。
- 根因位：part04 get 陷阱体（`_zwTrapGetBodyRef` 载体）三臂 `if (isFrag || isShadow || isComment || isText || isPI) return null;`——注释自称「非 Element → null」系 spec 误读：namespaceURI/prefix/localName 只在 **Element/Attr** 接口（Node 成员已移除），五类节点读均须 undefined。

## 刀面（part04 单文件三臂）

1. `prop === 'localName'`：非 Element 臂 `return null` → `return undefined`（spec 链接 dom-element-localname）。
2. `prop === 'prefix'`：同（dom-element-prefix）。
3. `prop === 'namespaceURI'`：同（dom-element-namespaceuri）；isNs（createElementNS handle）臂与元素 fallback（`_zwSelNs` 探测→XHTML ns）不动。
4. 五类（text/comment/PI/fragment/shadow）同改＝共享路径修复；真浏览器同观测（`(document.createTextNode('')).namespaceURI === undefined`）。

## 消费面普查（零回归面证据）

- 语料：dom/ 下 namespaceURI/prefix/localName 断言全落元素/Attr（Document-createElement、attributes、Node-cloneNode(-svg)、Document-createElement-namespace 等），无 factory text/comment 节点断 null 的用例。
- shim 内部：严格 `=== null` 比较仅 part04:5294（Attr 绑定 plain 对象）/part04:8343（R190 createElementNS use 归一，nodeType 1 门 plain 对象）两处注释引用；实际代码比较全 loose `!= null`（part05:2294/2296/2303/2371/2402、part03:1979——null/undefined 同臂）或作用于 plain 对象。
- 邻接 solo：historical 80P/0F rc=0（pre 3F）；Node-cloneNode 135P/0F；attributes 65P/2F＝chain78 基线既有簇（实体展开＋getAttributeNames，下一刀候选）逐行恒等。

## 挂账

- zz-k66-probe.html 探针页判读后已删（gitignored）；chain79 dom 行 34 含该 1 行自噪，净账 33。
- 散池残余簇（按规模）：window-named-properties 2F＋cross-origin T、attributes 2F、MO-document 2F、events 散点；T 10 页多为结构性（crash/incumbent/webkit-alias）。
- 渲染集成挂账（刀65 继承）：绘制层高亮几何＋跨节点 Range 逐字形几何 FIXME。
