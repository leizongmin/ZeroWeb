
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

## 站点 5/6/8 机制精读修订（2026-12-18 晚二，k437 逐断言＋核心通读）

**语料语义定谳（Element-setAttributeNodeNS.html 全文重核）**：plain `getAttribute`
＝**限定名按属性序首中**，非 ns 过滤（namespacedFirst=true 臂 ga('id') 期望
'replacement'＝替换者占 pos0、null-ns 'plain' 在 pos1；false 臂期望 'plain'＝序反转）。
gaNS 族才 ns 过滤（L27/28）。「旧限定名消失」（ga('p:id')===null＋hasAttribute false）
＝替换后旧 qname 不得残留。

**站点 5（ID 表 4F）——机制重锚＋修形改形（node.rs 剔除）**：k437 逐断言实证
getElementById 页 append/change/replace 失败值＝`getElementById('unrelated')` 返回
`<form id="unrelated">`（host 视图序列化 id 已被 NS 写占据）＝**NS-set 无前缀 'id'
实例共享 host qname 'id' 槽**（纯 `.id=` IDL setter 不登记实例层 → EX 实例是
`_r122IsFirst` 首实例 → host 写覆盖 'owner'）；remove 臂失败＝`form.elements` 空
（removeAttributeNS 的 `_s26QNameEffNs` 守卫（part04:6849）跨 ns 校验通过 → host
'id' 被删 → #owner 关联断）。主文档 getElementById 并非 native id 表——是 shim
`[id="…"]` 选择器读 host 属性视图（part06:9189，刀127 base-only）；node.rs:149/244/258
id 缓存为次要消费面。**bridge 丢 ns**：`__zw_set_attr_handle`（callbacks.rs:5595）只带
(handle,name,value) 字符串，ns 到不了 native——「node.rs 三臂加 ns 门」前提不成立
（ns 信息在 native 侧已不存在）。修形改形＝**shim host 镜像占用权门**：裸槽
（qname===local 的 'id'/'class'）仅 null-ns 实例可写/删——①写门 part04:6699
（`_r122IsFirst` 臂加 `ns===null || qname!==local`）；②删门 part04:6868
（被删实例非 null-ns 且 qname===local 裸形时跳过 `__zw_remove_attr_handle`）；③site-6
替换重写门同规则（见下）。gEBI/选择器/native id 缓存经 host 净化自动修复；
get_by_id shim 形不动。带前缀形（'p:id'）自占专属槽不受门影响（负空间零触及）。
「First set attribute」簇（ga('foo') 找 ns-set foo）现状绿经 host 或实例兜底均返同值
——门只限 id/class 裸槽，其余 local 不动。

**站点 6（setAttributeNodeNS 前缀替换 2F）——核心在 part05 非 part04**：
`_zwSetAttributeNodeCore`（part05:2783-2876）。失配＝替换臂（2829-2830）只删绑定表
（`bind.delete(oldQ)`），**旧 host qname 从不卸载**（ga('p:id') host-first 返 stale
'namespaced'＝首断言失败）；新 attr 写 host 用自身 qname（2849）。修形三件：
①卸旧：`old` 命中后 `__zw_remove_attr_handle(handle, oldQ)`（sel 变体同形）——裸槽
受限占用权门；②新写门：qname===local 裸形且 ns≠null 时跳过 host 写（true 臂 host
'id' 保持 'plain'）；③**ga 序面**：两臂 ga('id') 分叉只有实例层有序首中能同时满足
（host 扁平无序）——plain getAttribute（part04 getAttribute 臂）加窄门：实例层存在
qname 全等条目时按实例层序首中，否则现 host-first 不变；`local==='style'` 豁免走
刀198 host live 读（防 CSSOM stale NEW-F）。实例层 upsert 须**原位替换**保位（核
`_zwAttrInstUpsert` 是否 (ns,local) 命中原 index 替换——实现窗首验，push 形则补
splice 原位）。**upsert 语义已核（part05:2967-2980）**：(ns,local) 命中原位改值但
**qname/prefix 保持不变**（setAttributeNS spec 步骤 9「不改 prefix」语义，注记在
2973）——替换核心不能复用 upsert 换名，须核心内显式索引替换（命中 (ns,local) 索引
处改写 qname/prefix/value，位置自动保留，false 返回值语义不影响调用方）；「实现窗
首验」前提消解。第三测（L36-53 setAttributeNode plain＋q:id 换）现状绿＝序面窄门
不得触碰其路径（instance qname 'p:id' 存在时序首中 'plain' 与现 host 值同）。
removeAttributeNS(urn:test,'id') 后 ga('id')==='plain'（L31）＝删门②作用域核点。

**站点 8（tagName 1F）——文档面标记已存在，修形纯 shim**：P8 元素＝主文档
createElement handle（isNs false）→ part04:4650 tagName getter 走 `_zwTagFast`
（native node.rs:184 仅判元素 ns＝恒 upper）。文档 HTML-ness 标记既有：
`contentType`（part06:10440 documentElement getter 同形谓词
`!(typeof od.contentType==='string' && od.contentType.indexOf('html')<0)`；
createDocument XML 产 contentType 非 html（part06:12555）；adopt 后 handle 元素
ownerDocument 经 _r192adopt 已正确翻转（test1/2 绿）。修形＝part04:4650 非 isNs 臂
`__zw_get_tag` 返回臂门从「foreign ns」扩展为「foreign ns **或** ownerDocument
contentType 非 html」——原样大小写返回（同 `_r5000` 臂调用形）。isNs 臂
（`_nsh.htmlUpper` create 时戳）不动（语料未覆盖 isNS 跨文档翻转，负空间不扩）。
node.rs:184 不动。**与 site-7 零耦合**（P8 元素带 `__zwHandle` → t8q 跳过走
_r192adopt，test2 现状绿证该路翻转已对）。

**刀面修订（k442 终形）**：crates/dom/node.rs 全线剔除（site 5 shim 门／site 8 shim
门；parse 期 ns id 构造臂无语料覆盖不动）——k442 收敛为**纯 JS shim 刀**：
part04（sites 1/2/3/4/5 写删门＋6 序面＋8 getter）＋part05（site 6 替换核心）＋
part06（site 7 t8q 恒等重章）＋part03（site 4 M 世界 open 同修）。无 Rust 重编译
（B'' 臂构建仅重拼 shim 拼接体），fmt 门禁无涉。**实施契约（18:4x 三件套预武装）**：
scripts/k442-battery.sh＋k442-judge.sh 已备（模板 k441 同款，dom 单腿双臂）；实现
hunk 必须内嵌 marker 字节串 `_k442NSGate`（当前树零命中＝A 臂 0/B 臂 ≥1 门成立；
judge GONE-F 恰 19 恰五页硬门）；冻结程序＝`git diff -- <四文件> > /tmp/k442-knife.patch`
＋md5 写 /tmp/k442-patch-md5.txt（脚本启动时对 worktree diff 逐字节绑定校验）；发射
窗前置＝k439/k441 已落库（脚本机械代理门＝part01 净树）＋兄弟字节静默 ≥1200s。
探针页 P7 已补身份断言（镜像 test5 首断形）。

## 站点 6 序面第三测互锁修正（2026-12-18 晚三）

**矛盾**：ga 序面窄门（实例序首中）会翻红第三测 L47 `ga('p:id')==='plain'`（现状绿：
引擎 plain setAttributeNode 走 (ns,local) miss→append@1＋host qname latest-wins 覆盖
→host-first 读 'plain'；P6 探针实测 count=2）。改序面后实例 @0 的 ns-set
'namespaced' 会先中。

**定谳（corpus-as-contract）**：L48 `getAttributeNode('p:id')===attribute`（plain attr
身份断言）本身要求 plain setAttributeNode **按限定名（ns 无关）替换**——append 语义
下 getAttributeNode 首中是 ns-set attr，身份断言即翻红；此即 DOM spec「get an
attribute given qualifiedName」（qname 首中，getAttribute/getAttributeNode/hasAttribute/
setAttributeNode/removeAttributeNode 共用）语义。上节勘误「P6 探针期望编码错误」的
spec 依据（qname+null-ns 查找跨 ns 不命中）作废——**P6 原期望（count===1＋
pid==='plain'）即目标模型**，探针文件从未改，修形后自然转绿。

**修形补件（并入 site 6 hunk，part05 核心）**：isNS=false 臂查找从 (ns,local) 改
qname（attr.name 全等）；old 命中→同 site-6 替换处理（unbind＋host 旧 qname 卸载
＝同 qname 即覆盖写＋实例层原位重写 {qname, ns:null, value}）。Qname 等而 ns 异时
现行为 append——改后 replace，第三测语义即目标。L50 removeAttribute('q:id')→plain
qname 删（现行为已 qname 面）零变化。**序面窄门负空间核毕**：mutations 页 16 断言
无 plain getAttribute（L43/44 仅 gaNS＋el.style）；getElementById 页/adoptNode 页/
tagName 页同核无 plain ga 序敏感断言（adoptNode L84 getAttributeNode('y')＝qname 面
不受序面影响）；attributes.html「First set attribute」簇 setAttribute 已 qname 原位
（R122 注记 5746+）序面无差。battery NEW-F=0 门为终裁。

## 实施轮勘误（2026-12-18 晚四，scratch 20 hunk 落盘＋冻结后）

scratch /tmp/k442-scratch/{part03,04,05,06}.js 全 hunk 落盘（25 diff hunk，marker
计数 part03=5/part04=10/part05=9/part06=2，HEAD 基线全 0），37-part 拼接体
node --check 双过（head/knife 各 14.0MB），冻结补丁 /tmp/k442-knife.patch
（md5 c6a9ef5439c951918cd7ff2c83eefd1f，主仓 git apply --check PASS）。实施中五处
设计修订，逐条记档：

1. **M 世界 Attr 身份缓存**（part03:33423/33455/33673）：test5 `getAttributeNode
   ('data-a')===attr` 身份断言要求 getAttributeNode/getAttributeNodeNS 缓存化——
   attrs 条目挂 `entry._zwAttrObj` 非枚举槽，命中直返；`_zwMElSetAttribute` 原位
   臂同步 `._zwAttrObj._r122V`。原设计只盖 `_zwOdOwn`（ownerDocument 跟随）不够
   ——无缓存每次新建 Attr，身份断言翻红。ownerDocument 翻转链＝Attr R327 动态
   getter（47210 沿 ownerElement 读）× adopt 恒等路径 `_zwOdOwn` 盖章，零额外
   Attr 侧代码。
2. **探针 P1 ga 期望勘误**：探针页重建（/tmp/zz-k442-ns-attr-probe.html，P1-P8
   全档 spec 正确期望）——change 形 `ga('style')` 期望改 'after'（spec「get an
   attribute given qualifiedName」qname 全等序首中 @0 EX 占位；原探针 host-first
   期望 'color: green' 误）。P5 镜像 corpus namespacedFirst=true 臂七断言、P6
   镜像第三测（count===1＋身份＋邻接 q:id 隔离）。CSSOM 门澄清：`_k442csNull`
   是 null-ns 实例对象非哨兵串——change 形非首落 else 臂 `return String(实例.value)`
   ＝'color: green'，cssom 期望全 shape 'green' 成立。
3. **序面窄门收窄**：plain getAttribute qname 全等序首中门仅在
   `_s26QNameEffNs(n) !== null`（该 qname 有 NS 写史）时启用——classList/style
   直写不经实例同步面会产生 stale 实例（实例层值落后），纯 null-ns 形态必须保持
   host-first 零漂移（k437 已绿面禁扰动）；'style' 豁免保留（k198 CSSOM pending
   窗）。
4. **helper 三态化**：`_zwAttrInstNullNsRead` 原二态（undefined/string）无法区分
   present-empty（'' 值实例）与 NS-only 缺席——details open（present-empty=true vs
   缺席=false）、iframe src（present-empty 走 k295 解析 vs 缺席=''）语义分叉必翻红。
   改三态：undefined=无该 local 条目（回落 host 路径零漂移）／string=null-ns 命中
   值／null=有条目无 null-ns（NS-only 缺席哨兵）。slot 分配引擎四点（part05
   12756/12836/12855/13025）同三态：null→''（default 分配）、undefined→原读。
5. **site 6 core 卸载新语义**：旧代码 replace 不卸旧 host 值（host qname 残留旧值
   ＝plain 读面假绿/假红源）——新 core 按 `_k442OldQ` 卸载（bind old 用 oldQ、
   instance-only hit 用旧实例 qname）＝spec 替换步删旧；bind 命中路径补实例层同步
   （按 qname===oldQ 定位重写）防 (ns,local) 双实例 stale（getAttributeNS 吃首个
   stale 实例）；显式索引重写保位（`_k442RewL[_k442OldIdx]===_k442OldInst` 恒等
   守卫，else upsert 回退）。

**冻结补丁形态教训**：/tmp/k442-scratch 平铺文件 `git diff --no-index` 头路径非
仓库相对——改临时 worktree（`git worktree add --detach /tmp/k442-wt HEAD`＋cp＋
`git -C diff`）产标准 a/ b/ 头补丁，主仓 apply --check PASS 后 worktree remove。
k442-battery.sh 门 0c 前提＝发射时 `git diff -- <4文件>` 与冻结补丁逐字节恒等，
故补丁必须由主树形态生成（落库程序 cp scratch 四文件入主树 → diff 复核恒等 →
发射）。

## 基底漂移勘误（2026-12-18 20:45，k441 在飞期预核）

冻结 kit `/tmp/k442-scratch`（18:55-57）早于 k439 落库（19:40:51）——实测
sandbox（HEAD 40f6d350e + k442 patch 零 fuzz apply）对比：part03 缺 k439 字节
52 行、part05 缺 133 行、part06 缺 k441 字节（scratch part06 == HEAD + k442
p06 hunk，不含 k441）。直接 cp 会静默回退 k439/k441 两刀面。

修正 kit `/tmp/k442-kit-r2/`（PROVENANCE.txt 记档）：
part03/05 = HEAD(含 k439) + k442 patch；part06 = HEAD + k441 patch + k442 p06
hunk（两段零 fuzz，hunk 域不相交）；part04 沿用。k441 落库后 cp kit-r2 四件
入主树 → `git diff -- 4文件` 即 k442-only delta → 冻结为 patch r2 → 门 0c →
solo 探针 → 发射。原 /tmp/k442-knife.patch 退役（其 part06 hunk 基底为净
HEAD，落库后门 0c 必失配）。

另：k441 电池链起跑时会 checkout 恢复净树（A''=净 HEAD bin 前提）——树上
未提交的 k441 字节在窗开前必须以 HEAD+patch 重推导，不能依赖工作树残留。

## 发射前 solo 双臂证据与门 19→11 勘误（2026-12-18 23:0x，本席）

**solo 实测（ZW_TIMEOUT_MULTIPLIER=3，同语境 A/B 双 bin）**：
A bin b81cbdd970b425a74843d6bb15723f1e（净 HEAD b332052fd，markers=0）：
mutations 10F / gEBI 4F / setAttributeNodeNS 2F / adoptNode 2F / tagName 1F
＝电池 A 基线 19F 逐线恒等（k441 r3 a-dom fset 对账）。
B bin b73b87c2a40f0279bea141c20cef5211（树+冻结补丁 19038b4c，markers=26）：
mutations 3F / gEBI 4F / setAttributeNodeNS 0F / adoptNode 0F / tagName 1F。
**GONE-F＝11，残 8F，B-solo F 集 ⊆ A-solo F 集（零 NEW-F，负空间零触碰）。**

原门 19 假设「五页全绿」不成立——残 8F 定谳为四个先在/潜伏缺陷点（k442b 候选，
逐点 corpus 断言级取证）：

1. **getById 页 4F（assert 断言推进暴露）**：门修后 assert1（gEBI('owner')）/assert2
  （gEBI('unrelated')===null）双绿；test 死于 assert4 `form.elements` []（remove 形
  A-solo 同线＝先在缺陷，先前被 gEBI 断言 assert2 早退遮蔽）。机制＝t8f 同 turn
  createElement 控件对 host 列表（__zw_form_controls）失明＋walk 臂显式跳过
  form=-attr 控件（formAttr!==null 不收）→ 无任何路径收集；assert5 checkValidity
  （_collectControls 同盲）/assert6 FormData 未达。修形方向＝_formControls walk 臂
  增 form=-attr 控件 owner 解析臂（复用 input.form 已通的解析路径——assert3
  input.form===form 现状绿即解析器存在），_collectControls/FormData 同构。
2. **tagName 1F**：site 8 门（part04:4674）依赖 globalThis.__zwAdoptDocByHandle
  收养章——corpus 用 `xmlEl.appendChild(el)`（k199 插入收养章路径）实测未盖章
  → 门 miss 返 'T'。修形方向＝门文档源换 ownerDocument accessor 桥（append 翻转
  已对——test1/2 现状绿实证）或 insert 路径补章。
3. **remove-style 2F（got "before"）**：EX 首写 'style' 占 host 镜像；null-ns 写
  （isFirst=false）不落 host；removeAttributeNS(EX) 经刀69 effNs 早退（qname 裸形
  effNs null≠EX）**不卸 host** → site 1 门 `_k442sh1` 判 host 在场 → host live 读
  返 stale 'before'。修形方向＝host 镜像身份追踪（写臂盖 `_zwHostMirror` 章＋门
  改验章非验 first-by-local），或 remove 臂裸形镜像卸载＋k198 CSSOM 语义保留
  （CSSStyleDeclaration.html 13F 史＝负空间高危，需 solo 对账）。
4. **type 1F（assert2 got ""）**：assert1（input.type='text'）已绿＝site 3 读门有效；
  NS type 写（非 id/class 裸形）照旧镜像 host='file' → input.value getter 模式
  解析读反射 type（ns-blind）→ filename 模式返 ''（_zwApplyInputTypeChange 未
  参与——NS 臂无调用点，非 reset）。修形方向＝value getter 模式源加 site 3 同款
  null-ns 门（_zwAttrInstNullNsRead(key,'type')）。

**judge 门改**：scripts/k442-judge.sh GONE-F 恰 11＋off-target=0＋NEW-F=0＋TO
恒等＋markers（19 门的三处硬编码全改，头注记勘误因由）。k442b 候选清单＝本节
四点，发射窗关闭后另刀。
