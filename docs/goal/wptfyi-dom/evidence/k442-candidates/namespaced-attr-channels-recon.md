
## 探针定谳（17:13 solo，bin b06447d48c8b713b3479847a564e0519，HEAD 2f77c985a，P=2 F=6）

- P1 FAIL：`getAttributeNS(null,'style')` 返回 namespaced 值 "color: red"——**getAttributeNS
  本身 namespace-blind**（按 local 首中，ns 实参未参与匹配）。全档：probe-solo-findings.md。
- P2 PASS：存储形正确——setAttributeNS 双 ns 各建一条（count=2），**存储层无病，病在读取面**。
- P3 FAIL：ID 表登记 namespaced id（getElementById('unrelated') 非 null）——注册面 ns-blind。
- P4 FAIL：namespaced slot 全链生效（child.slot="target"/assignedSlot 非空/1 assigned）。
- P5 PASS：**setAttributeNodeNS 同 qname replace 通道已正确**（(ns,local) 匹配＋占位）——
  前缀形 replace 未被 P5 覆盖（见语料对勘勘误）。
- P6 FAIL：setAttributeNode 未按限定名跨 ns 替换（count=2）——**勘误：P6 探针期望编码错误**，
  spec setAttributeNode 按 qname+null-ns 查找跨 ns 本就不命中，现行为正确（见勘误节）。
- P7 FAIL：adoptNode 后 ns Attr ownerDocument 未翻转（元素 node document 未重章）。
- P8 FAIL：tagName T→T（XML 文档未重算）。

## 语料对账（19F oracle 全文核，2026-12-18 17:2x）

k437-landing-battery/battery-fset-k437-a-dom.txt 抽取 19F 归属：

- dom/nodes/namespaced-attribute-mutations.html ×10（style change/remove/replace × HTML/SVG
  ＝6、open/toggle ×1、slot ×1、src/iframe ×1、type/input ×1）
- dom/nodes/getElementById-namespaced-id.html ×4（append/change/remove/replace ns id）
- dom/nodes/Element-setAttributeNodeNS.html ×2（namespacedFirst=false/true 前缀替换后查名序）
- dom/nodes/Document-adoptNode.html ×2（adoptNode 后 Attr ownerDocument 翻转：plain＋ns）
- dom/nodes/Element-tagName-adopt.html ×1（HTML 建 't'→tagName 'T'，append 进 XML 文档应返 't'）

同页其余子测现状即绿（append-style ×2、onclick ×8、script-src、selected、multiple/size、
setAttributeNodeNS 第三测「preserves other attributes with the old qualified name」、
Document-adoptNode 插入臂两测）＝修形不得触碰其路径（NEW-F=0 门的负空间）。

## 引擎侧机制定谳（代码锚全档）

存储模型（part04 trap 面，handle 世界）：`_zwAttrInstances`（JS 实例层，(ns,local) 键
upsert，part04:6647）＋`_attrNSMeta`（qn→{ns,local,prefix} 登记，part04:6631）＋host 扁平
存储（`__zw_set_attr_handle` 按 qname，仅首 local 实例落 host，part04:6696）。读取族
getAttributeNS（part04:6735）实例层先 (ns,local) 双匹配——ns-aware；fallback
`_r116NsQName`（part04:5552）＋`_s26QNameEffNs`（part04:5573）守卫。Attr.ownerDocument 为
动态 getter 沿 ownerElement（part03:47210，R327）。

失配面逐条：

1. **style 通道（6F）**＝k198 style 臂（part04:6754-6757）在实例命中分支内无条件转 host
   live 读（`__zw_get_style_lw_handle`）——host 扁平存首 local 实例；null-ns style 非首
   实例时 host 存的是 ns-set style 值→gaNS(null,'style') 返 ns 值（P1 定谳形）。remove
   臂（part04:6821）删 host qname 'style' 同病；CSSOM 声明读（el.style）同源经 host。
   修形＝实例命中且该实例非 host 镜像（非首 local 实例）时直返实例值；CSSOM decl 读写
   源加同门。append 形现状绿因 null-ns 恰为首镜像——该形必须保持走 host live 读
  （k198 语义保留，防 CSSOM pending 窗回归）。
2. **slot 通道（1F）**＝slot IDL getter（part04:5462）host 扁平 qname 读 ns-blind；分配
   引擎同源（P4 assignedSlot/assignedNodes 全链生效实证）。修形＝host 读前
  `_s26QNameEffNs('slot')===null` 门＋实例层 null-ns 查询。
3. **iframe src（1F）**＝part04:19819 臂同 2 形；**input type（1F）**＝part04:19911 臂
   同 2 形（IDL 缺省语义各自保留：src 缺→''、type 缺→'text'）。
4. **details open/toggle（1F）**＝open IDL getter ns-blind（17:3x 收窄）：`prop === 'open'`
  （part04:7827）→ `_zwDialogHasOpen`（part01:3218）＝host 扁平
  `__zw_has_attr_handle(handle,'open')` presence 读——setAttributeNS(EX,'open','') 首实例
  落 host 后 details.open 判 true（语料 assert_false 失败面）。toggle 面：handle 世界
  setAttribute 尾钩（part04:6180 toggle/exclusivity）只在非 NS 臂；NS 臂（part04:6557
  尾）无 open 钩＝JS 侧不派 toggle，native 侧 host 写触发待实现时 solo 核（预期
  toggleCount===0 已绿）。修形＝part04:7827 调用点加 ns 门（实例层任意 'open' 条目在场
  则走 null-ns 实例查询，否则 `_s26QNameEffNs('open')===null` 才信 host 读）——不在
  part01 共享 helper 内改（IIFE 单元边界拿不到 part04 闭包态；dialog 其余消费点不动，
  防 NEW-F）。M 世界尾钩 part03:33795 hasAttribute('open') 同病同步修（共享路径）。
5. **ID 表（4F）**＝native id 缓存 ns-blind（crates/dom/src/node.rs:149 构造/244 set/258
   remove）——ns-set id 注册进表（P3 getElementById('unrelated') 非 null 实证）。修形
   ＝注册/摘除/构造三臂加 ns==null 门。表单关联（input.form/elements/FormData）经同表
   自动修复。shim 侧 id 别名表（k226 _zwIdAliasKeyFor 域）同步核写入面。
6. **setAttributeNodeNS 前缀替换（2F）**＝replace 后旧 qname 未卸载/新 qname 未安装——
   语料断言 getAttribute('p:id')===null（旧限定名消失）＋getAttribute('id') 按**位置序**
   首中（namespacedFirst 两臂分叉）。P5 探针双臂同 qname（无前缀形）故绿＝前缀形未覆盖。
   修形点＝`_zwSetAttributeNodeCore`（part04:5724）NS 臂 replace 时以新 attr 自身 qname
   重建实例条目＋`_attrNSMeta` 重登记＋host 镜像按首实例门重写；新条目占原位置（占位
   语义保留）。
7. **adoptNode Attr 翻转（2F）**＝`_r192adopt`（part06:12094）逐子树重章仅元素/文本/注释/
   doctype（nodeType 1/3/8/10），Attr（nodeType 2）不 walk 且元素 node document 未可靠
   重章——P7 定谳 ownerElement 绑定在（getAttributeNodeNS 返 attr 非 absent）、元素
   ownerDocument 未翻转（attr 动态 getter 沿 ownerElement 返旧文档）。修形＝_r192adopt
   元素臂兜底直写 own ownerDocument（defineProperty getter 失败时 plain 赋值回退）；
   t8q 物化臂（part06:12037-12077）return 前对原子树同章（现 early-return 原树零处理）。
   Attr 动态 getter 随元素自动翻转，零逐 Attr 处理。实现时先 3 行探针核断点形态
  （defineProperty 失败 vs 仅落表路径）再落 hunk。
8. **tagName 文档面（1F）**＝node.rs:184 tag_name() 仅判元素 ns，未按当前文档
   contentType 重算大小写。修形＝shim getter 加文档语境（HTML 文档 upper，否则原样）。

## 勘误（前版 recon 两处）

- 「setAttributeNodeNS 通道已正确零改动」仅对同 qname replace 成立——2F 是前缀形，
  通道必须修。
- 前版修形站点 5「setAttributeNode 匹配器改限定名跨 ns」＝误修形：P6 探针期望按
  spec 本就该 append（setAttributeNode 按 qname+null-ns 查找，跨 ns 不命中）；语料
  第三测（setAttributeNode 后 setAttributeNodeNS 换前缀）现状绿即证。P6 探针期望
  编码错误（自犯 wpt-test-name-direction-inverted 同形），k442 刀面剔除该站。

失档记档：本文件前版「五页机制定谳/引擎侧映射/探针设计」三节在 17:13 追加探针定谳时
整文件重写丢失（ledger 整文件重写教训同形）；本节由 k437 fset＋语料全文＋源码锚重建，
控制面 ceca5e7c4 头块存五机制口径。

k442 battery GONE-F 预期＝namespaced-attribute-mutations 10F＋getElementById 4F
＋setAttributeNodeNS 2F＋adoptNode 2F＋tagName 1F＝19F，NEW-F=0 硬门不变。

## 站点 7 静态消歧修订（2026-12-18 晚，P7 断点定谳）

上节失配面 7 的「_r192adopt 兜底直写」修形判定**作废**，依据 k437 a-dom log 逐断言
取证＋testharness 源码通读：

- 两 F 元素均产自 `implementation.createHTMLDocument`（M 世界，`__zwIsMEl` 章
  part03:37021/39521）→ adoptNode 命中 t8q 物化臂（part06:12025），`_wcRebuildAsHandle`
  重建副本 early-return（part06:12077），原对象零处理且**返回≠原节点**——_r192adopt
  （part06:12094）根本不可达。_r192adopt 对 handle 元素重章本就正确（test1/2 现状绿
  实证），无需改动。
- test5 首断言即身份：`adoptNode(div)===div` 失败，log 实录 "expected Element node
  `<div data-a="1"></div>` but got Element node `<div data-a="1"></div>`"（同形异体），
  attr/od 断言不可达。
- test7 首断言 `el.ownerDocument!==document`（Document-vs-Document 比较）：M 世界
  `_zwDescOwnerDocument` accessor（part03:33408，configurable:true）仍读
  `_zwOwnerDetDoc`＝detached 文档，未随 adopt 翻转。
- 修形点移至 t8q 臂：纯 MEl（createElement 直产，非 `_zwParseEl`/`__zwIsParseEl`
  快照来源）跳过物化——原位重章（ownerDocument accessor 重定义为 newDoc＋子树逐节点
  同章）＋恒等 return；快照域（`_ensureMutTree` 转换来源）保持现物化行为不动
  （bilibili npd.314 回归面）。Attr 翻转经 R327 动态 getter 随元素自动完成，零逐
  Attr 处理（原结论保留）。
- 「实现时先 3 行探针核断点形态」前提消解：断点已静态定谳＝t8q 早退（accessor
  configurable，非 defineProperty 失败、非仅落表路径）。part06 hunk 域移至
  ~12025-12095，与 k441（2789）仍不相交。
