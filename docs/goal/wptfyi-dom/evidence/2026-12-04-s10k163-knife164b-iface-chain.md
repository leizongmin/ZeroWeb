# s10k163 · 刀164b 接口对象 ctor 链全域终修＝dom idlharness existence 14F 翻面（2026-12-04）

簇C 接口对象面子刀：`dom/idlharness.window.js`＋`dom/idlharness.any.js` 七接口 existence 面（Attr/CharacterData/Document/DocumentType/AbortSignal/CustomEvent/StaticRange）×2 变体＝14F 翻面。基线＝刀163b 后 dom 腿 60,384P/22F；基座 HEAD `8e9591c4f`（刀163b 已推）。

## 0. 刀号

刀164 与 css 流既有刀撞号（`0ccee1551` `fix(css): 刀164 style() Range 数学比较域`）；165-170 带全域占用。承 b 后缀惯例＝**刀164b**，钉名 `_k164b`。

## 1. 根因（探针链定谳，页判读后已删）

- **现象**：七接口 `getPrototypeOf(iface)`＝一个**名为基座但 ≠ `self[基座]`** 的函数（`attrProto===Node:false` 而 `attrProto.prototype===Node.prototype:true`）。
- **时序**：part16-idl-proto relink 相把七接口 ctor 链接到**当时**的 globalThis 基座（原始函数）→ part18 k129 wrap 换全局槽（`__zwK129Wrap` wrapper，`prototype` 槽**保值挪移**）→ k126 链修只遍历 `_k123Names`（表源 exclude 页语料），七接口**不在表内**从不回访 → 链指旧基座＝idlharness「prototype of X is not Y」existence 断言全 F（name/length/描述符/IsConstructor/call-throw 各断言均过——探针逐项排除）。

## 2. 刀形（part18-exclude-idl.js 单点，+34 行）

k126 ctor 半臂镜像按 `__zwIdlTable`（part16-idl-table 全域继承边，七接口 parent 全在案）遍历：child/parent 双函数在案且 `getPrototypeOf(child) !== parent` 才 `setPrototypeOf`（只错修＝幂等，k126 已修名同窗收敛零触碰）。原型半臂不动（wrap 保值挪槽＝原型对象跨 wrap 恒等，part16 relink 相原型链不陈旧）；`_k126ChainBlock` 例外名单语义沿用（TrackEvent ctor 半臂已由 k126 解锁承接）；基座非函数（对象形态接口）跳过。

## 3. pin（part217_k164b_iface_chain_pins.rs 新文件，js_dom_bridge_tests.rs 注册）

`test_interface_object_ctor_chain_k164b`（V8 沙箱＝runner 同后端）：七链恒等断言＋Event→Function.prototype（无父）/Node→EventTarget（k126 既有修不回退）两控制＋原型对象恒等控制（`getPrototypeOf(Attr).prototype === Node.prototype`）。常驻语料承载＝dom/idlharness 两变体 existence 面（runner 全链）。

## 4. 判读（bin md5 `bc74cf59a4bc9d085b4ad8864b799970`）

| 面 | 数 |
|---|---|
| idlharness.window solo | 1957P/**3F**（前 10F）＝7 existence 翻面，残 3＝Document XPath ops（createExpression/createNSResolver/evaluate） |
| idlharness.any solo | 753P/**4F**（前 11F）＝7 existence 翻面，残 4＝XPath ops ×3＋@@unscopables |
| webidl solo 腿 | 366P/76F/0T＝F 集四象 comm 对刀163b **恒等零外溢** |
| engine lib | 4561P/**5F**＝红集 {r138, t54, r41, r2979, wc_m1_ce_clone_initial_attr} 恒等 |
| fmt | 零 diff |

## 5. dom 横护（补记）

| 面 | 数 |
|---|---|
| dom solo 腿 | **60,247P / 8F / 3T**（对刀163b 腿 60,384P/22F/3T） |
| F 集四象限 | REMOVED **14**＝恰七接口 ×2 变体 existence 面；ADDED **0** |
| T 集 | comm 三列空＝恒等 |
| ΔP | −137＝**+14 翻面**（双 idlharness 页 +7/+7）− **151** Range 双页已知抖动（dataChange 792→686、replaceData 794→749）；其余页零漂移 |

翻面算术精确闭合（+7/+7 恰 14＝REMOVED 14），链修零 F 外溢。

## 6. 挂账

- **put-forwards face 2/5**（runner 缺 CSSStyleDeclaration 全局，刀163b 挂账收窄）：探针实测接收者语义深旋——face 2 形（own accessor 包 prototype cssText setter）下，原型 setter 若经 trap 往返（`this.cssText = v`）则 own 臂 `Reflect.set(_t,p,v)`（receiver 缺省＝raw target）与 own accessor 链回原型 setter **无限递归**；正确形＝Chrome 内部槽模型（setter 对 style-proxy receiver 直写解析/序列化/host 写，不走 trap 往返）＝style 代理内部槽化改造，css 流 .style 消费面高敏，另立刀位不并入。
- Document XPath ops ×3＋@@unscopables（both variants）独立面挂账。

## 附：日志

`/tmp/k164b-leg-dom.log`、`/tmp/k164b-leg-webidl.log`、`/tmp/k164b-ihw.log`、`/tmp/k164b-iha.log`、`/tmp/k164b-englib.log`；F 集提取 `/tmp/k163b-webidl-f.s`、`/tmp/k164b-webidl-f.s`（comm 四象限）。
