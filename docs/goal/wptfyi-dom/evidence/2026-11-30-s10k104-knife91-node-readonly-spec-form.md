# s10k104 · 刀91：Node readonly attr 11 个规范形升级＋写点全谱迁移（v5 面）

- 日期：2026-11-30（本地）
- 执行体：k91 刀席（writer）＋核验席（verifier，独立复核）
- 基线：k90 已推态（HEAD 16795c7cc 之前，dom F=603/solo F=593/san 5/tt 14，钉门五红）
- 二进制：仓库同级独立目录 `../k91-target/release/zero-wpt-runner` md5 `b26f8f085d29a9d7a5a0947e8ad99667`（v5 终面；k90 同款隔离 target 方案，收账后删除）
- 钉门二进制：`target/debug/deps/zero_engine-1993fa8daf76c5fe` md5 `b76fab650e6999ee506fccb1a7c4758d`（含 part23 终面）

## 目标

`idlharness do_interface_attribute_asserts`（webidl.idl → idlharness.js:3033）对 readonly
attribute 的断言链要求：`enumerable:true`／readonly 成员 `desc.set === undefined` 硬比较／
`get.name === 'get X'`／`desc.get.call({})` throw TypeError。基线 `_k80DefAcc` 挂载形
（enumerable:false＋set 落 own 槽函数）四项全不满足，`Node interface: attribute X` 11×2 页
恒红。

## 刀位

### 一、part16 刀91 段：11 attr 换挂载形（v1→v5 演化）

`_k91Attrs = [nodeType, nodeName, baseURI, ownerDocument, parentNode, parentElement,
childNodes, firstChild, lastChild, previousSibling, nextSibling]`，逐个读旧 desc→包壳原
getter（og 委托，90-C 同构，回环/槽读逻辑全保留）→`delete`＋重挂
`{ get: g, set: undefined, enumerable: true, configurable: true }`＋`g.name='get X'`／
`g.length=0`。

守卫（this 判据）五版演化，两次被证据证伪：

- v1：`_k90BrandN`（读 `o.nodeType` 判品牌）——getter 挂上后 Node.prototype 自取值路径
  重入自身，RangeError 替代 TypeError（爆栈）。
- v2/v3：引用判＋hasOwnProperty own 槽判——钉门/电池证伪：proxy receiver（HTML 元素是
  引擎 proxy）gOPD trap **不回 own 槽**（part05 IDL setter 内部委托路径以 receiver=proxy
  调包壳 getter→误抛 Illegal invocation），realm/factory deleg 节点 own 槽非恒在
  （node-creation-realm、create-element-realm-after-adoption 三红）。探针页
  zz-k91realm-probe.html 21 步实证：误杀面收敛于「非主文档 creator/host 链上的 deleg
  供值节点」。
- v4：isPrototypeOf 链判 OR own＋og 委托＋**undefined 归一 throw**——钉门 10F 证伪：
  deleg 自环臂（`_k80Deleg (o,name)` 二次进入）og 合法返 undefined，TreeWalker/Range/
  innerHTML 解析核心路径依赖该基线契约（红栈 r2803/r42/img/ihtml/R366 全落归一行）。
- **v5（终面）**：身份判＋`Node.prototype.isPrototypeOf(this) OR own nodeType` 二选一
  （两判皆不触发属性 getter，递归结构上断根）＋og 委托，**不归一 undefined**。
  `{}` 缺口由链判在 og 之前封死（idlharness `get.call({})` throw 断言不依赖本层）。

### 二、写点全谱迁移（158 站）

11 attr 的引擎侧写点从裸赋值迁 `_zwK91Set`（defineProperty own 槽，
writable/enumerable/configurable 全 true）——裸赋值会走 proxy set trap/原型 setter 不经
own 槽。分布：part01 3／part02 19／part03 57（helper＋globalThis 暴露另 2）／part04 15／
part05 40／part06 24。两处手工形：part06:11313 值消费形、part06:1467 多行右值站。
grep 闭合核：动态键/Object.assign/with/Rust `.set` 全零。

### 三、R271 钉测订正（part23:3516）

`_zwK91Set` defineProperty 写穿 XML-realm wrapper closure 后 `c2.parentNode === null`
恰为 DOM 规范正确结果（whatwg dom #concept-node-remove）；基线钉的是「closure 吞写」限制
（expected 'live'）。订正期望为 null＋规范引用＋刀注记。R366 族 v3 误杀三红由 v5 守卫
isPrototypeOf 臂救活，无需改期望。

## 判读（五腿，对账基线 k90-v4 已推态）

| 腿 | 基线 | v5 | REMOVED | ADDED | 判定 |
|---|---|---|---|---|---|
| solo（testharness-dom idlharness） | 593F | 571F | 22 | 0 | 目标集全翻 |
| san（sanitizer-api） | 5F | 5F | 0 | 0 | 恒等 |
| dom（testharness-dom 全量） | 603F | 581F | 22 | 0 | 目标集全翻，realm 三红消 |
| tt（trusted-types） | 14F | 14F | 0 | 0 | 恒等 |
| ref（reftest） | — | EXIT=0 | — | — | Layout 521/521＋Text 204/204 |

REMOVED 明细＝`Node interface: attribute X` 11 attr × {any.js, window.js?include=Node}。
钉门（终面 debug）：4401P/5F，五红名单与详情逐字节恒等 k90 基线
（xpath_r2981／r138／t8g_npo／treewalker_api_surface_r41／wc_m1）；R271 钉转绿。
dom 腿 v3 误杀三行（node-creation-realm、create-element-realm-after-adoption ×2）恢复绿。

## 冻结 md5（终面源码）

```
08431d7b9a908df689ee30e3d8fcabfb  part16-interface-proto.js
db0e8fc1e3810ad3a856a9823dc7a47d  part01.js
08321ff5cdc89ccf750475c5c2d33618  part02.js
013bcef398262e62017ed7d6f020955d  part03.js
e09e0acb894c4645685439ee76680dc6  part04.js
6e510b9071f4e0881c9d520944af8ddb  part05.js
9cf1cc19d19b1118e20a33009052c2b0  part06.js
16524f971e0bd9cac984a024ad9db936  part21.rs（R219/R366 测试场景串写点迁移）
0dedc4c47d4f85f54c334804e0561527  part23.rs（R271 期望订正）
db3f4204c1a0bda40996d01002d3afeb  part32.rs（测试场景串写点迁移）
aaac611bbedea2ab34312f8ce0113f5d  part38.rs（钉测 node_readonly_attr_spec_form_k91＋探针删除）
```

## 残余与挂账

- **XML face inherit 线 12 行**（doctype/attr[0]/element/newDocument/xmlDoc/xmlDoc-PI 的
  baseURI 等 inherit 检查）：v5 面 deleg 缺槽返 undefined，与基线同形。中间面 f210235c
  （v4 归一形，已废）曾翻绿该 12 行但其值语义不可考（归一 throw 路径伪绿风险），不追。
  挂账＝XML wrapper deleg 对 11 attr 的供值面，另立刀位。
- `idl_test setup` 两域基线同毒（Illegal invocation，v5 与基线计数恒等 8=8），不在本刀域。
- 钉门五红为跨刀既有基线，非本刀引入。

## 协调与分工

v1→v5 全程双席（writer/verifier）同 clone 协作：v3 ABORT（realm 误杀）→v4（守卫重写）→
v4 归一形被钉门证伪→v5 终面。v4 首射混链 ABORT（兄弟重建换字节）后 v4-b 重射成功。
核验方独立复核五腿＋钉门，回执 /tmp/k91-v3-verify-receipt.md。
产物 battery 发射器 /tmp/k91-v4-batt.sh（BIN md5 断言内嵌）；发射日志 /tmp/k91-v4-launch.log。
