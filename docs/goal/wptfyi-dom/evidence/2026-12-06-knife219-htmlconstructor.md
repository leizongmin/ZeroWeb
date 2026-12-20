# 刀k219 判读证据：htmlconstructor 簇（WC-M1 直构 spec 门＋步 10 单读＋章窗消读）

日期：2026-12-06（s10k219）　bin（终判）：`765eca87d7f18fd423ae1c7e5db8d20c`
基线锚：k218-r2 = 18029P/296F/10T（F∪T 306 键，含 zz-k125 5F）

## 刀面

- part03：`_zwCeFindDefByCtor` 聚合反查 helper（_ce_byCtor 主表优先→_zwCeRealmTables 遍历）；
  WC-M1 直构臂重写（步 5 未注册 TypeError／步 7.1 autonomous AFO≠HTMLElement TypeError／
  步 8 customized valid-local-names 门／`_zwCeNewInFlight` 章窗＋createElement／步 10
  **receiver 原型法**：`Object.getPrototypeOf(this)` 读引擎按 newTarget.prototype 建的
  receiver 原型，不触发 countingProxy get trap）；16125 幂等检查章窗短路；16905 章路径删
  prototype 读；四 wrap 预查站（form/script/media/track）换聚合反查；`_ce_registry`
  name→entry 表＋`_ce_byCtor` 反查 Map；entry 增 localName/isCustomizedBuiltIn 字段；
  物化 own 盖章 configurable:true。
- part05：R90 tag 臂章窗门（`_r90Ctor = null`——原型由外层步 10 setPrototypeOf 章）。
- part06：createElement sync-create 升级站章窗整块 guard（9253 门判据＋9264 k199 健全
  检查两读都在章窗内短路）。
- `_zwCeNewInFlight` 升 globalThis（跨 part 引用；信任级同 _zw* 全局先例）。

## 核心发现：V8 eager receiver 读

普通 JS function 作 base 的 [[Construct]]，V8 进函数体前按 newTarget.prototype 建
receiver（this）——Proxy get trap 计数恒 +1。凡 getCount===0 断言键引擎面不可收（挂账：
HTMLElement-constructor #12、页4 两键、ncb 两键）；真平台 Chrome 是 WebIDL native ctor
（API 函数）无此读。receiver 原型法替代 spec 步 10 直读后 probe6 count=1 收敛；getter
异常在 receiver 创建时抛（ctor 体不执行，Test2 assert_throws_exactly 契约保持）；fallback
形 receiver 原型落 %Object.prototype%，判等不挂保持 createElement 默认链。

可达性定谳：可收 #3/#4/#5/#9/#10（+5）；挂账 #12＋页4 两键＋ncb 两键（getCount===0）；
#11（#7 形 no-inheritance localName undefined——元素是 proxy，nodeName/localName 是
get trap 物化读，delete/set/defineProperty 三法全无效；修法＝get trap tag-name 臂印记表
＋gen 门，另刀）；infer lastChild（全域 body 尾视图面）。

## REG 事故与归因（旧 bin d3ed3f2d，已弃）

首射 R1 03:31Z（bin d3ed3f2d3f70f27299ea3a6fa2db3988）8.8min：
18096P/366F/10T vs 锚 18029P/296F/10T。页级分解定谳唯一大 REG 源＝
`custom-elements/builtin-coverage.html` **68F**（基线 0F/444P→376P），全键形
「X: Operator 'new' should instantiate a customized built-in element」。

solo 失败/通过键分布定谳击穿面：
- FAIL 68 全是**专属接口 tag**（a/area/base/.../ul，走生成 stub）
- PASS 43 全是 HTMLElement 基类（Face H）＋四 wrap 站 tag（audio/form/script/track/video）

根因：生成 stub 模板（part03:12097）第三参传**接口构造器函数对象**
（`new Function('return function ' + _zn + '() {...}')` 具名面拼接标识符），Face S 步 8.2
门拿它与 `__zwHtmlTagIface` **字符串值**判等（`_k219SLIface !== _k219SVIface`）——
函数对象 ≠ 字符串恒真 → throw TypeError。wrap 站只传 2 参（SVIface 走 map[tag] 字符串）
恰好全过，HTMLElement 走 Face H 无此门——分布形状完全闭合。

修复（part03 单点）：Face S 步 8.2 门 ifaceCtor 归一——`typeof === 'function'` 取
`.name`（stub 皆 new Function 具名面，.name 与表值同源），归一后空回落站入 tag 反查。

修复后 solo（新 bin 765eca87）：
- builtin-coverage **0F/444P**（恒等 k218 基线）
- HTMLElement-constructor **9P/3F**（刀面 +5 态保持）
- htmlconstructor/newtarget **2P/8F**（挂账态不变）

launcher 事故一次在案：R2 已被串行 launcher 在旧坏 bin 上起跑——按 cwd 双证（/proc cwd
＝/home/lei/work/ZeroWeb-3）清点后叶先 -9 终止我链（runner 2213654→guard 2213653→launcher
2191557→陈旧包装壳 2191556）；兄弟租户链（cwd=/home/lei/work/ZeroWeb reftest-upstream）
全程未触。pgrep -f 自匹配杀自身 shell 一次（CC 包装器 eval 串命中——comm＋cwd 双证法替代）。
R1/R2 旧日志留盘作 REG 证据（/tmp/k219-battery-r1.log /tmp/k219-battery-r2.log）。

## REG 第二轮归因（s1/s2 电池揭出，bin 765eca87）

launcher2 两轮（s1 03:47Z/s2 同 bin）：s1 18353P/300F/10T、s2 18257P/300F/10T——**F∪T 310
键 r1↔r2 comm 空＝字节恒等**（P 差 96＝gethtml.html 截断 wobble 族已知噪声）。对 k218 锚：
GONE=14（HTMLElement-constructor 刀面 5＋zz 移除 8＋registries/Construct.html 意外 +1＝
scoped 反查面增益）＋**NEWIN=18**（HTMLElement-attachInternals 2＋state/* 10＋
form-associated/* 6）。

关键对照：18 键在旧坏 bin R1 里**也全 FAIL**——非 FaceS 修复引入，是原始刀面（两 bin 共
有）。solo 复现（attachInternals 2F、states 0P/4F 整页形、NotSupportedError 1F）＝确定性
刀伤非页序泄漏。

根因：part06:9258 章窗 guard 跳过**整块** sync-create 升级站——把 `_ceRunCtor` 也跳了，
`_ceUpgraded.set(el, true)` 章（16916，章路径 return 前先盖）缺席 → attachInternals 定
义门（part03:16675/16822 `_ceUpgraded.get` 章门）miss → "does not have a custom element
definition" NotSupportedError → 18 键统一。k117b 原契约本就是「章路径盖章后零 prototype
读返 el」——章窗真该跳的只是站内两处 `_r90Ctor.prototype` 读（门判据 9258＋k199 健全
检查 9269）与 k199 sanity。

修复（part06 单点重构）：章窗分支**仍进 `_ceRunCtor(_r90Ctor, el, true, undefined, true)`**
（章路径盖章＋零 prototype 读——章前路径仅 WeakMap 读＋k200 门〔第 6 参 undefined 跳〕），
非章窗走原 body 不变。

修复后 solo（终版 bin 2c20e208）：
- 18 NEWIN 键全数回绿：attachInternals **4P/0F**、ElementInternals-states **4P/0F**、
  state-pseudo-class **8P/0F**、NotSupportedError **1P/0F**；validation/form-disabled
  页 4 个 NEWIN 键不在红列
- 余红 17 键（validation 9＋form-disabled 8）逐键对 k218 基线 F∪T 集全命中＝既有
  form-associated 簇挂账（~21F 池），零 NEWIN
- 刀面态保持：builtin-coverage **0F/444P**、HTMLElement-constructor **9P/3F**、
  newtarget **2P/8F**

## 电池终判（launcher3：/tmp/k219-battery-launch3.sh，s3 04:10Z/s4，bin 2c20e208）

- s3 **17054P/278F/10T**、s4 **17929P/280F/12T**
- 对 k218 锚（306 键）：**NEWIN=0**（严格门过）；GONE=18＝HTMLElement-constructor 刀面 5
  ＋Construct.html 1（Face S 步 5 门合法增益——scoped-only definition 直构 throw TypeError，
  测试名 "should fail upon construction" 翻面）＋zz 移除 8＋declarative-shadow-dom-opt-in 4
  （k216/k217 在册 89↔110 摆动族，不入账）
- r3↔r4 F∪T diff：ElementInternals-target-element（GC 时敏页）Fail↔整页 Timeout 换形＋
  opt-in 回潮 3 键——两族均在册噪声；s4 +2T（target-element＋property-reflection 整页
  Timeout）与 s4 property-reflection 两页 −41/−36 截断同源
- 页级 ΔP multiset **双侧算术精确闭合**：s3 −975＝gethtml −936（截断族）＋opt-in −20＋zz
  −25＋刀 +6；s4 −100＝gethtml −4＋property-reflection −77（两页）＋zz −25＋刀 +6
- census 92,503 + 6 → **92,509**（HTMLElement-constructor +5＋Construct +1），距 DC-3
  验收线 ≥94,093 剩 **1,584**

刀面三页终版 bin solo 复核：builtin-coverage 0F/444P、HTMLElement-constructor 9P/3F、
newtarget 2P/8F。
