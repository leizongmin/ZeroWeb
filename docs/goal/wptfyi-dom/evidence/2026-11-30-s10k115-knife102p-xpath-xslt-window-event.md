# s10k115 · 刀102'：createNSResolver 直返＋XPathEvaluator/XSLTProcessor constructible＋Window.event own 访问器

**日期** 2026-11-30\
**刀位** k101' 挂账①（idl_test setup Illegal invocation ×2）＋其下游全掩盖域\
**刀体提交** `c9dabefab`（push 时 pull --rebase 并入上游 html-semantics/rendering-compat 两 docs 收账——docs-only 零码域相交：rebase 前本地号 `3409ea8ec`、patch-id `f14acc12c2082c4cd` 重放保真，bin 判读域自动闭合）\
**判读二进制** BIN_MD5 `5ed4388e2644e766c2d4bfe6fcd68dd9`（k102b2 v2 电池＋k102b3 净 dom 腿同 bin）\
**基线锚** 刀101'（solo 2547P/122F / dom 60,000P/132F / tt 2289P/15F / san 773P/5F / ref exit0）

## 三层掩盖域连环揭示

**层1（k101' 挂账①根因）**：`document.createNSResolver` routed 桩 delegate 自环恒抛
Illegal invocation（k80 注记同款病面——刀94 修了 createExpression 漏本方法）。XPathNSResolver
是 callback 接口（idlharness.js:2777-2779 对象断言无独立 test 包装）→ 断言归属当前活动
test（'idl_test setup'）→ 键 FAIL ×2（include/exclude 两 variant）。修＝spec 直返
nodeResolver 本身（`dom-xpathevaluatorbase-creatensresolver`）。

**层2（setup 修复后 ADDED=25）**：idlharness `idl_array.test()` 曾被对象 eval 异常提前
中断（exception 保留 setup_error → 后续对象断言域不跑）——XPathEvaluator 8 键＋
XSLTProcessor 16 键（两接口由 part16-idl-proto 缺席臂建 Illegal constructor →
`new X()` eval 抛异常短路全部对象断言）＋Window interface: attribute event 1 键。
setup 修复暴露它们为真缺口。

**层3（对象键修复后 solo ADDED=26）**：接口级断言域进一步浮出——
「existence and properties of interface object」（接口对象非 new 调用须抛 TypeError）
＋「interface: operation X」（do_member_operation_asserts 全链）。

## 修形（三修面，part05 +1 块 / part06 +2 块）

1. **createNSResolver**（part06 Document ops，k94 createExpression 后）：直返
   `nodeResolver || null`。
2. **XPathEvaluator/XSLTProcessor constructible**（part06 k94 XPathExpression 块后，
   part06 先于 part16 → idl-proto `_defOp` `typeof proto[name]==='function'` 跳过＝
   预装不被覆盖）。全形五要件（v1 缺后三件 → solo ADDED=26 二轮暴露）：
   - 接口对象**非 new 调用抛 TypeError**（「didn't throw TypeError when called as a
     function」）；
   - **具名函数形**（匿名赋值 `.name` '' → 「property has wrong .name」）；
   - **`.length` 对齐 IDL 最小重载数**（createExpression required 1 形参 2、evaluate
     required 2 形参 5 → defineProperty 覆写）；
   - **brand check**（do_member_operation_asserts 以 this=null 调用须 TypeError）；
   - toStringTag（primary interface/Stringification 断言面）＋arity 守卫（too-few
     must throw TypeError）。
   XSLT 参数存储四方法（setParameter/getParameter/removeParameter/clearParameters/
   reset）按参数表直实现；importStylesheet 存样式表节点接收；transformToFragment/
   transformToDocument 引擎未建 FIXME 抛 TypeError（页面旧形 ReferenceError 同 F 形）。
3. **Window.event own 访问器**（part05 Window 接口装配块）：dom.idl:45 partial Window
   `[Replaceable] readonly attribute (Event or undefined) event`。idlharness is_global
   分支约束：own 落 globalThis（**不得落 Window.prototype**——assert_false in
   prototype）；`getter.call(undefined)` 免接收者（「Gets on a global should not
   require an explicit this」）；`desc.get/set.call({})` 抛 TypeError（非
   LegacyLenientThis）；[Replaceable] → setter 须在（length 1、name 'set event'）；
   desc 无 value/writable 字段＋enumerable/configurable true。内部闭包槽存储＝访问器
   永久保持（非 Replaceable 字面 CreateDataProperty——Chrome 赋值后 own 仍 accessor
   同形）；part01b/part03 M3 XV/part05 各 dispatch save/restore 赋值对经 setter/getter
   兼容（赋值即写槽、读取即读槽）。

## 判读（五腿，BIN_MD5 `5ed4388e`）

| 腿 | k101' 基线 | k102' | 判定 |
|---|---|---|---|
| solo idlharness | 2547P/122F | 2598P/119F | **R=3/A=0**（ΔP+51＝54 新子测全 Pass） |
| dom 电池（净跑） | 60,000P/132F | 60,276P/129F | **R=3/A=0**（ΔP+276＝Δtotal+273+3 算术闭合） |
| TT | 2289P/15F | 2289P/15F | 恒等 |
| SAN | 773P/5F | 773P/5F | 恒等 |
| reftest | exit 0 | exit 0（Layout 521/521＋Text 204/204） | 恒等 |

REMOVED=3：`idl_test setup` ×2（window 两 variant）＋`Window interface: attribute
event` ×1（any 页——include/exclude variant 键控归 exclude 面不重复）。

**v1 电池二进制漂移事故**：v1 电池 dom 腿在飞时构建 v2 字节（tt/san/ref 腿将 exec 新
inode＝混合二进制电池）→ 按 cmdline 核属（本 clone 本任务发射器）后 leaf-first kill，
launcher MD5 断言门重锚 v2 重发。判读全部取 v2 电池＋k102b3 净 dom 腿（探针两页删除后
重跑，排除 zz-k102b 复刻页 ~2.3k 子测 P 污染）。

**页级 comm 纪律**：键文本剥离页前缀的 comm 会把跨页同键（idlharness.window 与 any 同
键）计成假 ADDED（v1 判读误报 ADDED=93）——保留 `Fail <page> :: <key>` 全行 comm 定谳
R=3/A=0。

## k101' 挂账①污染嫌疑除名

k101' evidence 曾记「④工厂产物 Stringification 6 键＝setup 域污染嫌疑」——本刀 setup
修复后 6 键仍红（createTextNode/createComment/df/querySelectorAll/body.children/PI）→
独立根因确认（环境分裂病面非 setup 污染）。①正式清账。

## 残挂账（下一刀输入）

**solo 余 119F**（dom 129F 同源）：②prototype getter 无 brand check 族、③remove 族
writable iff not unforgeable、④工厂产物 Stringification 6 键、⑤PI 原型 EventTarget
断裂（PI 键随流程跑通散布扩大：CharacterData after/before/appendData 等 too-few 族）、
⑥customElementRegistry 全族 3 键。

上游 TT 1 行跨流协调仍挂。DC-3 census 87,646 距验收线 ≥94,093 余 6,447（本刀 dom
+276P 未入快照口径，方向增益）。
