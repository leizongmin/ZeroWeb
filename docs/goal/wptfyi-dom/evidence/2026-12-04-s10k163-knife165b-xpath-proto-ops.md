# s10k163 · 刀165b Document.prototype XPathEvaluatorBase 三操作描述符面＝dom idlharness operation 6F 翻面（2026-12-04）

簇C Document 独立挂账子刀（刀164b 拆出）：`dom/idlharness.window.js`＋`dom/idlharness.any.js` `interface: operation createExpression/createNSResolver/evaluate` ×2 变体＝6F 翻面；any 变体 @@unscopables 残 1F 为刀105' 定谳接受面（fullscreen.idl 变体不对称，保持不动）。基线＝刀164b 后 dom 腿 60,247P/8F；基座 HEAD `e9334cdf2`（刀164b 已推）。

## 0. 刀号

刀165 撞 css 流既有刀（`583d6bca1` style() Range attr() 操作数域）；166-170 带全域占用。承 b 后缀惯例＝**刀165b**，钉名 `_k165b`。

## 1. 根因（探针＋挂账证据定谳，页判读后已删）

- **探针**（zz-s10k163b-probe-xpath.html）：`Document.prototype` 三操作均为数据函数 `gOPD={w=1,e=1,c=1,g=0}`，`fnName=value`；`createExpression/createNSResolver fnLen=1`、`evaluate fnLen=5`；instance 侧 `document.*` 三方法在案且 name 正确（domxpath 语料 1,150P/0F 实证行为面健康）。
- **根因**：刀111'（part06.js `Document.prototype` 兜底臂）以**描述符对象字面量匿名函数**挂载（`Object.defineProperty(_k111DocP, 'evaluate', { value: function (expression, contextNode, resolver, type, _result) {...}, ... })`）——ES 属性键 name 推断把匿名函数键名为描述符键 **"value"**；evaluate 声明形参 5 个且从未覆写 `.length`＝5。idlharness `do_member_operation_asserts`（holder＝`get_interface_object().prototype`）断言 `fn.length === minOverloadLength`（evaluate 必选参数 2）＋`fn.name === member.name` → 每变体 3 async_test 全 F（描述符 w/e/c 断言均过）。
- **@@unscopables any 变体残 F 甄别**：探针 Document keys=[prepend,append,replaceChildren,**fullscreen**]。fullscreen.idl:31 `[LegacyLenientSetter, Unscopable] readonly attribute boolean fullscreen`——**window 变体 idl 数组含 fullscreen.idl**（期望集含 fullscreen→extra-key 检查过）、**any 变体只载 dom.idl**（期望集无 fullscreen→「unexpected property fullscreen」1F）。同全局对象两 harness 视图结构性互斥：删键翻 any 面但 window 变体 per-member `fullscreen` unscopable 断言翻红＝净零换位。刀105' 已定谳保键（window 面优先），维持不动。

## 2. 刀形（part06.js 刀111' 臂单点，+6 行）

三匿名函数改**具名函数表达式**（`function evaluate (...)` 等——自带 name 绑定压过属性键推断）；evaluate 挂载后补 `.length=2` 覆写（createExpression/createNSResolver 既有 length=1 覆写保持）。行为体零改动（receiver 门/arity 门/委托通道原样）；part16 `_defOp` skip-guard（已存在即跳）使修复位＝刀111' 挂载点唯一有效位。

## 3. pin（part218_k165b_xpath_proto_ops_pins.rs 新文件，js_dom_bridge_tests.rs 注册）

`test_document_xpath_proto_ops_k165b`（V8 沙箱＝runner 同后端）：三操作 `name:length` 恒等断言（createExpression:1/createNSResolver:1/evaluate:2）＋instance 侧 `document.evaluate` 在案控制（刀94 面不回退）。常驻语料承载＝dom/idlharness 两变体 operation 面三键（runner 全链）。

## 4. 判读（bin md5 `7378b9f2f821add4a93d996b1363687d`）

| 面 | 数 |
|---|---|
| idlharness.window solo | 1960P/**0F**（前 1957P/3F）＝3 ops 翻面清零 |
| idlharness.any solo | 756P/**1F**（前 753P/4F）＝3 ops 翻面，残 1F＝Document @@unscopables（刀105' keeper，`unexpected property "fullscreen"`） |
| webidl solo 腿 | 366P/76F/0T＝F 集四象 comm 对刀163b **恒等零外溢**（76/0/0；基线文件前缀口径差已归一化） |
| engine lib | 4569P/**5F**＝红集 {r138, t54, r41, r2979, wc_m1_ce_clone_initial_attr} 恒等；+8P 闭合＝本刀 pin 1＋刀164b pin 补入 1（上轮 englib 跑先于 part217 注册）＋css 流 k265b 测试 6（HEAD 已含 fe89e1351） |
| fmt | 零 diff（RC=0） |

pin `test_document_xpath_proto_ops_k165b` 绿（1 passed / 4573 filtered）。

## 5. dom 横护

| 面 | 数 |
|---|---|
| dom solo 腿 | **60,356P / 2F / 3T**（对刀164b 腿 60,247P/8F/3T） |
| F 集四象限 | REMOVED **6**＝恰三操作 ×2 变体（any 3＋window?exclude 3）；ADDED **0**（残 2F＝keypress-dispatch-crash 预存＋any @@unscopables keeper） |
| T 集 | comm 三列空＝恒等 |
| ΔP | **+109＝+6 翻面**（any +3、window?exclude +3；include 变体不跑 Document 子测恒 613）＋**103** Range 双页已知抖动（dataChange 687→777 +90、replaceData 750→763 +13）；其余页零漂移 |

翻面算术精确闭合（+6 恰＝REMOVED 6），描述符面零 F 外溢。

## 6. 挂账

- any 变体 Document @@unscopables 1F＝runner 同窗仿真 worker × fullscreen.idl 变体不对称结构面（刀105' 定谳维持，非本刀域）。
- put-forwards face 2/5＝style 内部槽模型（刀164b 挂账沿承，css 流敏感另立刀位）。
- webidl 残簇：setter-argument 11F／global-object-implicit-this-value 7F／legacy-platform-object 族。

## 附：日志

`/tmp/k165b-ihw.log`、`/tmp/k165b-iha.log`、`/tmp/k165b-leg-webidl.log`、`/tmp/k165b-englib.log`、`/tmp/k165b-leg-dom.log`；F 集提取 `/tmp/k164b-wf.s`（C locale 归一＋前缀剥除）/`/tmp/k165b-wf.s`、dom `/tmp/k165b-dom-f-base.s` 对 `/tmp/k165b-dom-f.s`（comm 四象限）。勘误：首轮 comm 假满非恒等＝两因叠加（基线文件带 `webidl/` 前缀而新提取剥除＋双侧 collation 不同序），归一化后 76/0/0 真恒等；教训与 [wptroster 页名变体后缀剥离假对换] 同族——跨轮 comm 前必须核双侧提取口径与 LC_ALL=C 同序。
