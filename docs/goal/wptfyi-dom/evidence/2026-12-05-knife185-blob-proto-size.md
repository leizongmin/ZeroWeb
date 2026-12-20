# 刀185 · Blob.prototype own `size` accessor 缺位 1F 清零（2026-12-05）

WPT `webidl/ecmascript-binding/builtin-function-properties.any.js` 子测③「Getter property enumeration order of "length" and "name"」1F。https://webidl.spec.whatwg.org/#es-attributes

## 根因（探针定谳）

F 行断言详情是 `assert_own_property: expected property "size" missing`——**枚举序未及检查，前置 `assert_own_property(Blob.prototype, "size")` 炸**。探针（zz-k185-probe.html，用后即删）十证：`Blob.prototype` 是字面量整体赋值（part02:5174，slice/text/arrayBuffer 等方法）无 `size` accessor；实例构造 `this.size = size` own 数据属性正常；方法/构造器枚举序天然对（slice `["length","name"]`、ctor `["length","name","prototype"]`）；File.prototype 链 = Blob.prototype；toStringTag 在。WebIDL readonly attribute 应在 interface prototype object 上挂 accessor（get 为 function，enumerable/configurable: true）。

## 刀形（part02 +33）

prototype 字面量赋值后（toStringTag 同区）`Object.defineProperty(Blob.prototype, 'size', {get, configurable: true, enumerable: true})`。getter 体**内联累加 `_parts` 槽**（string→UTF-8 长／AB·视图→byteLength／Blob→size 递归／余 0），不引用 `Blob._partSize`——首版走全局 `Blob._partSize` 被批 B 抓红：`delete globalThis.Blob` 后 structuredClone 克隆 FileList（part61 m3 钉面「interface deleted from the global must still deserialize」）构造器 `_partSize` 读 File part `.size` → 经新原型 getter → `Blob` 标识符全局查找 ReferenceError。shim 无局部 `function Blob` 声明（仅 `globalThis.Blob = globalThis.Blob || function` 形态），getter 必须无全局依赖。实例拓扑迁移＝Chrome 对齐形：构造赋值被 getter-only accessor 吞（sloppy 静默）→ 实例无 own `size`、读经原型 getter（真实浏览器 `getOwnPropertyDescriptor(blob,'size')` 同为 undefined；strict 写抛 TypeError 同浏览器）。`type` 同 face 同构缺位无现判据收益留待 fileapi 判据（FIXME 在码）。写点审计：5148/5191 两写点被吞后 getter 恒等兜底（探针 04/10 实证），QueuingStrategy 两类 `.size`（3546/3558）原型无 accessor 零波及。

## 钉面（part233，~110 行）

原型 accessor 形五证（desc/get function/无 setter/enumerable/configurable）＋三枚举序（子测③ getter 序＋子测①构造器序＋子测②方法序）＋实例 Chrome 对齐形（own 缺＋getter 读值）＋空 Blob/File 链/slice/裸链宽容器五回归＋toStringTag 保形。首轮 pin `instOwn` 按旧拓扑断言（期待实例 own data）假红——实为断言写错非刀错，订正为 Chrome 对齐形断言（own 缺＋值经 getter）。

## 验证链（批 1（弯路）＋批 2（终版）双发射，flock /tmp/k185-legs.lock）

锚＝k184 批 B 日志（HEAD 825a261a2 内容，blob-bound IDENT 已核，无需新锚批）：

- **批 1**（bin 7f1eee16）：webidl 442P/10F REMOVED=1 恰靶（442＝446−15 k184 探针页移出＋1 靶页，算术闭合）；englib **4588P/7F 抓双红**＝pin 旧拓扑假红＋m3 structured_clone 真 ReferenceError（getter 全局依赖）——刀体返工＋pin 订正。
- **批 2**（bin BEFORE 7f1eee16→MID/AFTER 50a65dad）：webidl **432P/10F/0T**＝446−15＋1 闭合，F comm REMOVED=1 恰靶行/ADDED=0，靶页三测全 Pass。dom **60,079P/2F/3T**＝F/T 四象限双向空，ΔP−153 恰 Range 双页截断带（replaceData 688→624 −64＋dataChange 728→639 −89，已知 ±150 双页带；Blob accessor 与 Range 面零机制关联，页预算截断既有形态），余 383 页恒等。englib **4590P/5F**＝五预存红恒等＋part233 pin ok（+1）＋m3 克隆修复复绿。
- fmt RC=0；拼接 shim node --check 34 chunks 过（批前批后双跑）。

## 换基复验（推送域 198be9c25）

push 前 rebase 并入上游刀174 `11c71e265`（feat(engine)：:heading 伪类＋headingOffset/headingReset IDL，改动面 part04 +52／part05 +65）——**同 shim 拼接体**（k182 判例适用），推送域三腿复验（flock /tmp/k185-legs.lock，bin 35c6dbdb 三点一致）：webidl 432P/10F/0T F 集对批 2 双向恒等；dom 60,271P/2F/3T F/T 双向空、ΔP+192 恰 Range 双页带回摆（dataChange +55/replaceData +137）余 383 页恒等（headingoffset 页不在 dom 语料，k174 增益不落本 goal 计分面）；englib 4590P/5F 五红恒等＋k184/k185 双 pin ok。刀174 为 get trap 新属性名分支，与 R95 constructor 短路（part03）/Blob accessor（part02）不同名不同域，机制零交互，复验实证恒等。

## census

本刀 **+1**（webidl）。实测轨 fold 挂账顺延：k173 基 91,424 起，k176 ~133＋k177 +3＋k178 +12＋k179 +11＋k180 +8＋k181 +3＋k182 +2＋k183 +2＋k184 +1＋本刀 +1 并轨，下轮电池轮实测收账；DC-3 结论维持 s10k161 九腿判定。
