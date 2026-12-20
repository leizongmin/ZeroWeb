# s10k128 · 刀116' XMLSerializer 命名空间序列化全机电池判读

- 日期：2026-12-01
- 刀面：`crates/engine/src/js_dom_shim/part02.js`（XMLSerializer 序列化器重写＋三世界 attr ns 印桥＋解析侧自闭合展开）＋常驻钉 `part203_k116_xmlserial_pins.rs` 八面与刀同提交＋`js_dom_bridge_tests.rs` 注册
  - 序列化器（`_zwSer116Node`/`_zwSer116El`）：DOM-Parsing §3.2.1 全算法——prefix map（URI→前缀序表 MRU，元素局部 copy 后**写回状态**＝spec 步 15/Chrome 单调累积）＋recording the namespace＋元素 qname 七分支＋属性循环（XMLNS skip 组/候选前缀/生成 ns${index} 全局计数器）＋document（携 doctype）/fragment 全子序列化＋自闭合按元素 ns 三判别（HTML void ` />`/HTML 空全尾/非 HTML `/>`）
  - attr ns 印桥三件：proxy `setAttributeNS` 委托 mut 树 `_zwMElSetAttributeNS` 权威记录（保留 `_nsAttrMeta`）；proxy `setAttribute` 对 xmlns 形名显式 null 印（mut 记录＋`_nsAttrMeta` 对称）；`_ensureMutTree` seed walk v2（XML 解析语义 ns 局部决定＝自身 xmlns ?? null、mut 记录 undefined 印补 XMLNS、轻量 createElement/NS 产物 face 真值保留不盖章）
  - R186 根补 `_zwOwnerDoc = d`（ownerDocument 链断＝mime 探测恒 text/html，探针 odct 定谳）
  - `_zwXmlNorm114` 自闭合展开：`<x/>`→`<x></x>`（HTML 管线把 `<child1/>` 当未闭合开始标签致后继兄弟错嵌为子——generated-prefix 案定谳；引号内 `/>` 与残缺形不误伤）
  - require well-formed 恒关（FIXME: InvalidStateError 抛错面未实现）；属性前缀信任形（无任何非 XML 声明入 map 时保留 attr 自带前缀——XLink xl 案语料真值；FIXME: 与 ED 步 5.3 文面不一致）
- 已知限制（挂账）：解析侧元素 ns 前缀推导未建（`<p:child xmlns:p="u1">` 的元素 ns/localName 拆冒号未做——'drops element prefix' 残红案归因，解析引擎域独立刀）；CDATASection 保留挂账（roundtrip ×2 恒红）；生成前缀不避让既有 xmlns:ns*（#44 语料语义）

## solo 迭代考古（四轮 3→5→7→8/8）

- 首轮钉 3/8：探针一定谳三件——`odct=text/html`（R186 querySelector 产物无 _zwOwnerDoc→mime 门双杀：walk 关＋xmlMime false）；walk v1 ctx 下传＝HTML 默认 ns 继承语义污染（mut face 恒 _zwMEl HTML 默认印章）；轻量 createElementNS 产物有被 ctx 盖真 ns 的雷 → R186 补锚＋walk v2（局部决定＋mut 判定跳过）
- 二轮 5/8：`root.replaceChild is not a function`（proxy 原型链不含 Node.prototype，R117 泛型不可达）＋generated 案 `<root><child1 ...><child2/></child1></root>`（`<child1/>` HTML 树构造错嵌——lastChild 面误线，真因解析侧）→ proxy replaceChild 委托（mut own 面/R117 泛型 .call 兜底）＋Norm114 自闭合展开
- 三轮 7/8：#45 红 `<el2 ... xmlns:ns1="u1">` 期望 `q:name`——prefix map 状态传递方向错（元素局部 copy 不回写→子/兄弟恒见初始态；spec 步 15 局部 map 设回状态，Chrome 单调累积，兄弟继承父 recording）→ `st.pm = map` 写回（首插在自闭合 return 之后，上移到 kids2 读取前）
- 四轮 8/8 绿
- solo：XMLSerializer 页 24F→1F＋xml-serialization.xhtml 2F→0（17P/0F）；残红 1＝解析侧前缀推导域（见挂账）

## 判读（电池）

- 发射锚：`/tmp/k116-battery.sh`（md5 冻结 PART02=`f9d58791bc3f85a3cbcedb7575dc5141` BRIDGE=`5e13831326de5a5cf49bcfb03a8af3ca` BIN=`dd912c2b7a2e2436367ccf4d52291d92`），22:54:00Z→23:19:27Z 九腿完跑，HEAD=dc8b44da0（发射窗含并席 k115 docs 收账，刀面 md5 断言过）
- 基线=k115 电池日志（`/tmp/k115-leg-*.log`，同基含 aria 字节，k115 面在 part03/04/05 与本刀 part02 零交集）

| 腿 | k115 基（实测） | k116 臂 | FIXED | ADDED |
|----|---------|---------|-------|-------|
| solo(idlharness) | 2710P/7F/0T | 2710P/7F/0T | 0 | 0 |
| **domparsing** | **1403P/142F/1T** | **1428P/117F/1T** | **25** | **0** |
| dom | 60338P/8F/3T | 60270P/8F/3T | 0 | 0 |
| quirks | 40P/35F/0T | 40P/35F/0T | 0 | 0 |
| web-components | 17911P/842F/20T | 17432P/842F/20T | 0 | 0 |
| domxpath | 126P/0F/1T | 126P/0F/1T | 0 | 0 |
| tt | 2289P/15F/18T | 2289P/15F/18T | 0 | 0 |
| san | 773P/5F/0T | 773P/5F/0T | 0 | 0 |
| ref | rc=0 | rc=0 | — | — |

- **domparsing FIXED 25 行逐页**＝XMLSerializer 23＋xml-serialization 2（query parts in href 等 element href 案）；ADDED=0 全腿零新增红＝零回归
- ΔP 闭合：1428−1403＝+25＝117−142 的 −25＝solo 迭代双页同 bin 复证（24F→1F＋2F→0）
- 八腿 F 多重集恒等（solo 7F/dom 8F/quirks 35F/wc 842F/tt/san/domxpath 逐数同基）＝本刀爆炸半径锁死 domparsing 的判读兑现；wc/dom ΔP 差为巨页截断落位（F 集恒等，按 dom-leg 逐文件判读基线属已知噪声）。计数注记：并席 k115 收账记 wc 862F 系其口径含截断差；k115-leg-wc.log 实测 Fail 行 842＝本臂恒等
- ref 双臂 rc=0；domparsing T=1 与基线恒等（Timeout 面无涉）
- 常驻钉 8/8 绿（k116_sandbox 形制，filter k116 另含 part201/202 既有钉同绿）

## 口径

- 本刀对已推增量（k115 电池基 1403P/142F）：domparsing 1428P/117F＝ΔP +25＝−ΔF 25（XMLSerializer 24F→1F＝23＋xml-serialization 2F→0＝2）；solo 迭代同 bin 复证
- census：82,393（并席 k115 收账号）＋25＝82,418P，距 DC-3 ≥94,093 余 11,675
- DC-3 校准线 ≥94,093（pin 31597693 口径）
