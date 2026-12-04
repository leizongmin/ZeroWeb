# 刀188 · webidl 残池双散单收口（legacy 工厂 NewTarget＋ports @@iterator 序列）（2026-12-05，wptfyi-dom）

`webidl/ecmascript-binding/legacy-factor-function-subclass.window.js` 1F ＋ `no-regexp-special-casing.any.js`「Conversion to a sequence works」1F。

## 根因（solo 探针定谳）

**① legacy 工厂子类**：判据 `class CustomImage extends Image {}` 后断言实例 proto ＝ CustomImage.prototype。Image/Audio/Option 三具名构造器（刀155 class 置换形）ctor 显式 `return el`——ES 语义：ctor 返回对象时 new 结果＝该对象，其 [[Prototype]] 是 createElement 产物自带链（HTMLImageElement.prototype），**OrdinaryCreateFromConstructor(NewTarget, I.prototype) 步被绕过**（WebIDL §3.6.4 legacy factory functions 要求实例 proto ＝ Get(NewTarget, "prototype")）。探针 zz-k188-probe P2/P3 复现（proto 恒接口原型＋instanceof 派生类 false）；首跑修复零效果系**陈旧二进制**（`make browser-build` 只编译 app 链不重链 tests/wpt-runner 包 bin，zero-engine 亦 cached——字节绑定核对 bin mtime 02:32 定谳；显式 `cargo build --release --bin zero-wpt-runner` 重链后探针 7/7 绿。方法学教训：runner 域改动的验证构建必须显式 --bin zero-wpt-runner 并 grep 刀体特征串入 bin）。

**② ports 序列转换**：判据 `new MessageEvent("type", { ports: regExp })`（regExp[Symbol.iterator] 产出 port1）断言 ev.ports ＝ [port1]。MessageEvent ctor `_zwMePorts` 用 `Array.prototype.slice.call(options.ports)`——只认 length/索引仿形，RegExp 无索引属性静默转 `[]`。WebIDL §3.2.1 convert to sequence 自 bbb2bde 去 RegExp 特判后 **GetMethod(V, @@iterator) 唯一路径**：可迭代枚举、非可迭代 TypeError（探针 P6 证旧版 `{}` ports 不抛）。

## 刀形（part03 +30／part05 +22）

**①** 三工厂 ctor 尾 NewTarget 装配块：`new.target.prototype` 为对象且 ≠ 接口原型时 `Object.setPrototypeOf(el, _ntK188.prototype)`（恒等门——本类 new 时 X.prototype 已置换为接口原型＝同对象跳过，Audio→HTMLMediaElement 链、Option→HTMLOptionElement 链同形）；参数面（Image width/height、Option text/value）不动。挂账：其余具名构造器同族缺口如有新判据面再并刀（FIXME 在码）。

**②** ports 改 @@iterator 路径：`options.ports[Symbol.iterator]` 为函数→迭代枚举 push；否则 TypeError（"The provided value cannot be converted to a sequence"）。数组经迭代与 slice 同形零漂移（P4＋frozen 回归钉面保形）。

## 钉面（part236，~180 行）

九证：Image 子类 proto/instanceof 双向＋本类 new 接口原型回归＋width/height 参数面＋Audio 子类装配（HTMLMediaElement 链）＋Option 子类装配＋参数面；ports 数组路径＋冻结面＋RegExp@@iterator 枚举＋非可迭代 TypeError＋缺席冻结空数组。首版编译 E0308（回读 `.value` 误加 Option match——part235 形为直接 String），订正后 solo 1P/0F（新钉先 solo 再进批判例执行）。

## 验证链（批 flock /tmp/k188-legs.lock，发射 02:55:52 HEAD 823027ba9）

锚＝k187 复验腿（推送域 1a80d7631 内容：webidl 434P/8F／dom 60103P/2F/2T／englib 4600P/5F，bin 497b17a5 发射点）。

- webidl **436P/6F**＝434+2 翻行闭合，F comm REMOVED=2 恰双靶行／ADDED=0，ΔP=+2=−ΔF。
- dom **59773P/2F**＝F comm 双向空；T 面 deleteData 新增整页 Timeout（ΔP−330 恰其页 P 量级）——solo 全 Pass＝电池语境 wobble 既有类（k174 判例 Range 双页带形；replaceData/dataChange 两 T 锚批同形振荡），零 F 迁移。
- englib **4601P/5F**＝4600+1（part236 钉入册）＋五预存红恒等（r138/t54/r41/r2979/wc_m1）。
- fmt RC=0；拼接 shim node --check 34 chunks 过；探针页 zz-k188-probe.html 用后即删（批发射时语料零 zz 页）。

## census

本刀 **+2**（webidl）。实测轨 fold 挂账顺延：k173 基 91,424 起，k176 ~133＋k177 +3＋k178 +12＋k179 +11＋k180 +8＋k181 +3＋k182 +2＋k183 +2＋k184 +1＋k185 +1＋k186 +1＋k187 +1＋本刀 +2 并轨，下轮电池轮实测收账。webidl 残池 6F/4 页：djcr 2F（default-toJSON-cross-realm，待 iframe realm 基建）＋lpo/DefineOwnProperty 2F（k178 V8 Proxy 不变量天花板）＋window-named-properties-object 1F（页级行名——待解剖）＋attributes-accessors-unique-function-objects 1F（每副本内建函数对象恒等，疑 iframe realm 域）。散单四候选中两枚清零。
