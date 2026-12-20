# 刀178 · legacy-platform-object 内方法簇 12F 回收＋2F V8 Proxy 不变量天花板（2026-12-04）

执行体：s10 续轮（刀177 同 session）；基座 HEAD `66a2ddc44`（刀177 收账后）。批3 判读域 rebase 并入上游 6 提交（含 05bb6b647 popover，part04.js hunk 域 16240+ vs 本刀 3546+ 零相交）。

## 目标

WPT `webidl/ecmascript-binding/legacy-platform-object/` 四页 14F（k177 条目挂账）：Set 5＋DefineOwnProperty 4＋GetOwnProperty 2＋OwnPropertyKeys 3。WebIDL §3.9 内方法簇（[[Set]]/[[DefineOwnProperty]]/[[GetOwnProperty]]/[[OwnPropertyKeys]]）对 legacy platform object 的 indexed getter＋named getter＋expando 面。

## 失败形态分解

1. **Set.html 5F**：childNodes strict numeric 写须 TypeError（shim R140 为 raw Array，写落实属性无 TypeError 通道）；attributes named sloppy/strict＋symbol sloppy/strict（expando 写读回恒 undefined，无 set trap）。
2. **DefineOwnProperty.html 4F**：classList/select/HTMLCollection(dataset 同形)/四测试块——defineProperty trap 缺位。
3. **GetOwnProperty.html 2F**：classList＋select 的 gOPD desc 断言（`{value,writable,enumerable,configurable}` 规范形）。
4. **OwnPropertyKeys.html 3F**：childNodes exact `["0","1","2"]`（raw Array 泄 length/item/junk 键）；attributes expando added-first＋symbols-after-strings 序。

## 刀形（6 文件 +412/−44＋常驻钉 part226 新文件）

### ① childNodes raw Array → Proxy-over-{}（part04 R140 重铸）

- canonical 索引 `[[Set]]` → false（Set.html strict TypeError 面）；`Reflect.ownKeys` 精确 `["0".."n-1"]`（raw Array length non-configurable 不可从 ownKeys 省略、item/`__zwLiveNL`/`__zwRefresh` junk 泄漏；`{}` target 全 configurable 可省）。raw arr 降为内部 store，refresh/`_zwLiveNLSync` 闭包原地维护，proxy trap 读时 refresh 后取值。
- `getPrototypeOf` 保持 `Array.prototype`——`Array.isArray(proxy-over-{})` false 是 MOP 强制（IsArray 穿透 proxy 读 target＝`{}`）且真浏览器 NodeList 亦非数组；NodeList instanceof 走 `__zwLiveNL` 印记 get 臂非原型链。

### ② R140 方法面路由（批1 dom 腿 58 红的修复）

`getPrototypeOf` trap 只服务 instanceof/显式原型读，**不参与属性查找**——get trap fall-through `Reflect.get(_t, prop)` 打在 `{}` target 的 Object.prototype 链上，Array.prototype 方法（indexOf/filter/map/slice/join…）全丢（批1 dom 腿四页 58 新红 `p.childNodes.indexOf is not a function` 直证）。修：

- get trap 尾部序＝target own（expando 覆盖，ordinary 语义）→ `Array.prototype[prop]` → `Reflect.get(_t, prop)`；
- has trap canonical 臂后补 `Array.prototype[prop] !== undefined → true`（`in` 可见性面）。

### ③ attributes（NamedNodeMap）trap 群（part04/05）

set/defineProperty trap（canonical 索引与 visible named → false，其余 expando 落侧表）＋get/has/ownKeys（indices 升序→named→expando→symbol 序）＋gOPD expando 臂。

### ④ dataset defineProperty trap（part05）

accessor（get/set 双形）→ false；data- 属性 → named setter 忽略 flags（desc 缺省落位后 gOPD `{w:true,e:true,c:true}`）。

### ⑤ classList 三 trap（part05）

gOPD index desc `{w:false,e:true,c:true}`＋defineProperty（data/accessor/越界全 false）＋ownKeys 仅 indices。

### ⑥ element proxy SELECT 三臂（part05）

gOPD in-range 索引 desc `{value: option, w:true, e:true, c:true}`（越界 undefined）＋ownKeys indices＋defineProperty accessor false / data 缺省经 indexed setter 落 option。

### ⑦ HC（datalist.options）四 trap＋expando 迁 target（part03）

批2 englib 钉测暴露：独立侧表 `_dlExpando` 存 ordinary-default c:false expando＋裸 `{}` target 组合 → `Object.keys` gOPD 不变量 13a TypeError（target 无键与 trap 回报矛盾）。修＝expando store 迁 **proxy target `_t` 本体**（s137 element proxy 同形；六处读写点同迁，gOPD 直读 `Reflect.getOwnPropertyDescriptor(_t, prop)`）。

### ⑧ shim 内部 isArray 门改存在性（part01 三处 innerText 走查＋part03 r5241 walk）

`Array.isArray(childNodes)` 对 proxy-over-{} 恒 false（①的 MOP 强制）→ 门改存在性判定 `el.childNodes ? … : null`（raw 直装/proxy 两形 length+index 读等价）。part05 k120 walk 三站、part03:14366 hasOwnProperty 门、数据对象三处核实为安全面不动。

## V8 Proxy 不变量天花板（2F 定谳＝本刀架构边界）

DefineOwnProperty「setter support」2F（select/dataset 的 c:false 显式 desc define 须不抛且后续 gOPD 观测 `{w:false,e:false,c:true}`）对 **任意 JS proxy 层叠不可满足**：

- `[[DefineOwnProperty]]` trap 对 configurable:false desc 返回 truish 时，引擎校验 target 须持有同形真 non-configurable（invariant 步骤 17/18）；
- 真 non-configurable 属性不可被任何上层 proxy 隐藏（gOPD 步骤 14a）也不可报 c:true（12b）；
- oracle inner-proxy 镜像方案落码后 solo 变形 `'getOwnPropertyDescriptor' on proxy: trap reported non-configurability`（镜像 c:false desc 本身被内层校验按 13a 拒绝——target 纯对象无键）→ **整块 byte-exact 回退**，零残留。
- Chrome 通过该面因其平台对象为**原生对象非 JS proxy**，不变量由 C++ 内部状态承担。
- **c 缺省 desc（configurable 字段未给）不进 17/18 校验窗**（settingConfigFalse 要求显式 false）→ setter 路径正常工作（钉面 `dsDataCA`/`selDpDataCA` no-throw 实证）。等价可达语义已由「c 缺省 desc 经 setter 落位＋gOPD 全 true desc」达成；唯 c:false 显式 desc 形 2F 挂账＝引擎级（原生对象内部槽）刀位。

## 验证链（三腿门禁批，launcher `/tmp/k178-legs-launcher.sh` flock 串行，bin md5 三点断言）

### 批1（bin `82719b47286d363f46b283c5089022e0`，proxy 落形＋trap 群，无方法路由/门修/HC 迁移）

- **webidl 腿**：392→**404P** / 50→**38F**，F 集对 k177 锚（/tmp/k177-webidl-F-full.txt 50F）全行同形 comm：REMOVED=**12**（Set 5＋GetOwnProperty 2＋OwnPropertyKeys 3＋DefineOwnProperty classList/HC 2）/ADDED=**0**，ΔP+12=−ΔF 算术闭合。
- **dom 腿**：**58 新红**（四页 `p.childNodes.indexOf is not a function`／`_r211kids.indexOf` 族）＝②的缺口暴露，触发方法面路由修复。
- **englib 腿**：本刀钉 part226 format string 字面 `{}` 撞 positional 占位编译错（`"Proxy-over-{{}}"` 修；test-guard --compile-first 吞明细，去 --compile-first 直跑 cargo test --no-run 取完整诊断）。

### 批2（bin `e8d145b87f8f3e5665d32f8161e939a4`，＋②方法路由；无⑦⑧/foo2 钉修）

- **englib LEG1**：4579P/**9F**＝5 预存红（r138/t54/r41/r2979/wc_m1）＋4 新红三族：p112×2＝part01 innerText 走查 isArray 门恒 false；r290＝part23 钉自身 `Array.isArray(parentNode.childNodes)` 期望 0（浏览器真值 false，翻 `nl`）；pin＝⑦侧表 gOPD TypeError。三修落码（⑦⑧＋part23 期望）。
- **webidl LEG2**：**404P/38F/1T 对批1 恒等**（②零 webidl 扰动，日志另存 /tmp/k178-leg-webidl.batch2-e8d1.log）。
- **dom LEG3**：**60,300P / F·T 集对 k177 锚（/tmp/k177-dom-F2.txt 2F＋3T）comm 双向空＝恒等**——②单独在 wpt-dom 面全量回收 58 红、零迁移零新增（ isArray/HC 修零 dom 扰动的中态定谳）。
- **englib2 solo**（⑦⑧修复后源码，/tmp/k178-englib2.log）：4582P/6F＝5 预存＋**钉测 foo2 期望错**——钉脚本 `_at.foo='foo'`（sloppy）后 `_at.foo='foo2'`（strict）亦成功（'foo' 非 visible named 无拒写，expando 写 strict 放行正是 WPT Set.html「must allow assigning to a named property … in strict mode」钉的语义），读回 foo2 正确＝**期望值错非 shim 错**，期望翻 `foo2`。

### 批3（终判，现源码全量：⑦⑧＋foo2 钉修＋上游 rebase 并入）

发射 pid 2901241（21:14:08Z）；BIN-BEFORE e8d145b8 → **BIN-MID=AFTER `dbd8c22358872897248172725ad3416f`**（webidl 腿 release 重建为终版字节，webidl/dom 同域判读；DRIFT-WARN 仅 BEFORE 旧 bin 预期形）。判读后钉测 5 处数组断言转义形修正＋foo2（test-only，零 release 二进制影响），englib 补 solo 腿：

- **webidl 腿**（bin dbd8c223）：**404P/38F/1T**，F 集对 k177 锚全行同形 comm **REMOVED=12/ADDED=0**（与批1/批2 恒等），ΔP+12=−ΔF 闭合。
- **dom 腿**（bin dbd8c223）：**60,309P/2F/3T**，F/T 集对 k177 锚 comm **双向空＝恒等**；逐页 ΔP+153 精确闭合＝Range-mutations-dataChange +63＋replaceData +90（已知截断带），余 384/386 页零漂移，页集 386=386。
- **englib solo 腿**（/tmp/k178-englib3.log，钉测转义形修正后源码）：**4583P/5F**＝恰五预存红（r138/t54/r41/r2979/wc_m1），`test_lpo_internal_methods_k178_pins ... ok` 入册（4582+1 算术闭合）。

## 常驻钉 part226（六站点 54 键 JSON 断言面）

`crates/engine/src/js_dom_bridge_tests/part226_k178_lpo_pins.rs`＋bridge_tests include。六组断言：①childNodes Proxy-over-{} MOP 面（identity/ownKeys exact/strict TypeError/sloppy 不落/Array generics identity/NodeList instanceof/item/越界/has/gOPD/symbol expando）；②attributes expando 写读回（sloppy/strict 双形——strict expando 写亦成功读回新值）＋visible named/canonical 索引 strict TypeError＋ownKeys 序；③dataset defineProperty（accessor TypeError/c:false 天花板钉/c 缺省 setter 落位）；④classList 三 trap；⑤SELECT 三臂（含天花板钉）；⑥HC 四 trap（named desc e:false/named define false/expando define/strict named TypeError）。迭代史四诊（钉面自错三例记档防重蹈）：format string 字面 `{}` 撞占位编译错→⑦侧表 gOPD 暴露→foo2 期望（strict expando 写读回新值，归因自 panic dump 手工核对）→**数组断言字面形状错（真正首炸点）**——`_rk`/`_dj` 产物是 JSON 字符串，外层 stringify 再编码＝raw 文本 `"cnKeys":"[\"0\",\"1\"]"` 转义串形，内嵌数组形 `"cnKeys":["0","1"]` 恒 miss 臂首块 line 155 永远先炸；foo2 修正确但次生误诊（首块未过永远到不了第二块），5 处数组断言全转转义形后 4583P/5F 闭合。教训入钉：断言形状纪律注释在 part226 头部。

## 挂账与下一步

- **2F V8 Proxy 不变量天花板**：select/dataset DefineOwnProperty「setter support」c:false 显式 desc 面——引擎级原生对象刀位（Chrome 免疫＝Blink 非JS proxy）；近似语义（c 缺省 desc setter 落位）已达成，FIXME 在 part05 两 defineProperty 臂。
- webidl 残 38F 构成不变（本刀 12 回收后），余簇按控制面序列推进。
- [[IsHTMLDDA]] 引擎级 DDA 刀（k174 起在案）不变。

证据日志：/tmp/k178-legs*.log（launcher 三点 md5）、/tmp/k178-leg-{englib,webidl,dom}.log（批3）、*.batch2-e8d1.log（批2 中态）、/tmp/k177-webidl-F-full.txt＋/tmp/k177-dom-F2.txt（k177 锚）、/tmp/k178-englib2.log、/tmp/k178-solo3.log（21P/2F 天花板 solo）、/tmp/k178-solo4.log（NodeIterator 766P/0F 回归臂）。探针页已删净（wpt-data 零 zz-k178 残留）。
