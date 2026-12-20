# 刀197a · DOMMatrixReadOnly/DOMMatrix/DOMPoint 族引擎级实现——geometry 527F→174F（−353 全翻面零迁移）（s10k197a）

日期：2026-12-05。刀面仅 JS shim 一文件（part05.js），无 Rust 变更。前执行体已落 k197a 主块并完成旧 bin 电池 geometry/webidl 两腿判读；本执行体补 5 处判读后修正、终版 bin 重建、终 solo＋终电池全量判读。

## 刀面

`crates/engine/src/js_dom_shim/part05.js`（k197a 块替换原 11923-12052 旧 DOMMatrix/DOMPoint 简壳块，现块 11923-12361 共 439 行；终版 SRC md5 `c726d74452f34389f4d914ffaa2099d4`＝现工作树）：

- **fixup 基座**：`_zwK197Pairs`（a↔m11 等六对同值含 NaN≡NaN）、`_zwK197Slots3D`（m 键优先保 -0）、`_zwK197SameVal`/`_zwK197Neutral`（undefined=缺席、null→0、3D 槽中性判定）、`_zwK197FixupDict`（DOMMatrixInit validate-fixup：is2D 显式布尔优先否则派生；3D 槽非中性撞 is2D:true→TypeError）。
- **ctor 分派** `_zwK197CtorInit`：undefined→identity；string/null→CSS 'none' 剥注释空白后大小写不敏感，其余先按 SyntaxError DOMException 拒绝（FIXME k197b：`<transform-list>` 解析）；object-with-length→sequence（6 元素内部 2D 展开 16 槽）；其他→fixup。
- **DOMMatrixReadOnly**：内部槽 `_m`/`_2d` `defineProperty` **不可枚举**（判官形见「判读后修正」）；`_zwMRP` 原型只读 getters＋方法族全实现——translate/scale（legacy 全参形三步合乘）/rotate（self·RZ·RY·RX 零角跳步保 2D）/rotateFromVector/rotateAxisAngle（纯 z 轴保 2D）/skewX/skewY/flipX/flipY（页面钉死方向）/inverse（2D 逆闭式保 is2D、奇异→16 分量全 NaN）/multiply/transformPoint/toFloat32Array/toFloat64Array/toJSON；multiply/transformPoint 等用无名参数（IDL optional 全部 `.length===0` 判官形）；stringifier 2D matrix()/3D matrix3d()。
- **DOMMatrix**：prototype=Object.create(readonly)＋constructor 恢复＋toStringTag；is3D 挂本原型（spec 位置：mutable matrix 才有）；2D/3D 全 accessors 写内部槽（3D setter 写非中性值永久清 `_2d` sticky 旗标）；Self 全族（invertSelf/multiplySelf/preMultiplySelf/translateSelf/scaleSelf/rotateSelf/rotateFromVectorSelf/rotateAxisAngleSelf/skewXSelf/skewYSelf/flipXSelf/flipYSelf/setMatrixValue 先 SyntaxError）；statics fromMatrix（拒序列）/fromFloat32Array/fromFloat64Array。
- **WebKitCSSMatrix = DOMMatrix 同对象**；三全局 defineProperty {writable:true, enumerable:false, configurable:true}。
- **DOMPointReadOnly/DOMPoint**：`_x.._w` plain fields、accessors `+v`、matrixTransform（经 `_zwK197ArgMatrix` 实例直通/fixup）、fromPoint、toJSON、原型链＋constructor 恢复＋toStringTag。

### 判读后修正（5 处，先旧 bin 判读暴露再改）

1. 两 ctor 内部槽 `_m`/`_2d` 改 `defineProperty` 不可枚举——DOMMatrix-002 checkMatrix 以 for-in 遍历 expected 实例可枚举成员判官形，`_m` 可枚举→数组 assert_equals 恒等断言假红（13F 未翻）。
2. 同一判官形是**全局**的：checkMatrix 走枚举→invert 族 −0/NaN 数组比较假红（invert-invertible 6F＋invertSelf 4F）与 DOMMatrix-003 flip 面（19F→3F）随非枚举修复连带全翻。
3. is3D 从 DOMMatrixReadOnly 移挂 DOMMatrix.prototype（grep 零消费面后订正 spec 位置）。
4. `_zwK197SyntaxErr` 委托 `_zwDomException`（part05:8462）——旧 fallback 丢 name 且 TypeError realm 错（assert_throws_dom 报 wrong global＋code expected 12）；`globalThis.DOMException`＝页面原生构造器（part02:1338 R384 先例）。
5. ctor null→字符串臂：WebIDL union 消解 DOMMatrixInit 非可空，null 落 DOMString 臂转 "null"→SyntaxError（DOMMatrix-001 null 判官形，此前 TypeError）。

## 验证链

- 独立冒烟 `/tmp/k197a_smoke.js`：~210 断言（IIFE 包裹 eval＋`_zwDomException` stub 注入＋for-in 不可枚举断言），终态 `K197A-SMOKE-ALL-PASS`。
- 全 shim 34 chunk 拼接 `node --check` 通过（12,005,957 字节）。
- 块从 part05 重提取同步（python `[start:end+1]`，439 行）。

## 字节绑定

- 中间电池（判读修正前）：bin `875e1cc67a4a3a79bc4d8ccf7ee228a5`（release）BEFORE/MID1/MID2/MID3/AFTER 五照会恒等；SRC-FREEZE part05 `68dcfe23638d7caa713b580290f5621b`。
- 终电池：bin `2d5349d94f1247ff380c4629bdaca73b`，构建日志真实编译链（zero-engine→zero-page-runtime→zero-webview→zero-wpt-runner，Finished release 33.31s），特征串 `_zwK197FixupDict` 4 hits；SRC-FREEZE part05 `c726d744…`＝提交域。

## 中间电池（旧 bin，判读修正前中间证据）

| 腿 | rc | 结果 | 对锚 |
|---|---|---|---|
| webidl | 1 | P=446 F=8 | k196 剥探针锚 F=9→8，F 集 comm 双空零迁移 |
| geometry | 1 | P=530 F=297 | k196 基 P=300 F=527，−230F 零迁移 |
| dom | 1 | P=60,256 F=3 T=4 | k195/k196 dom F3T4 恒等 |
| units | 0 | 330 passed/0 failed/76 ignored | k196 330P 锚恒等 |

确定性双跑：旧 solo 与旧电池 geometry 腿 log **md5 恒等**（`acabafd98102f3a1d2b4da659a59dbd5`）。dom 页级 Pass census 385 页双侧全配对，唯二漂移＝Range-mutations 截断噪声族（dataChange 744→728 −16、replaceData 733→712 −21，带内方向随机）；F/T 测试级集 7 行逐键恒等（3F＝keypress-dispatch-crash/Event-dispatch-on-disabled-elements/idlharness Document＋4T 同 k196）。

## 终电池（最终字节全量判读）

| 腿 | rc | 结果 | 对锚 |
|---|---|---|---|
| webidl | 1 | P=446 F=8 | F 集 comm 对 k196 锚**空**＝零漂移 |
| geometry | 1 | P=653 F=174 | k196 基 P=300 F=527，**−353F 全翻面**；总量恒等 827=827；ADDED=0（token 粒度 comm） |
| dom | 1 | P=60,065 F=3 T=4 | F/T 测试级集 7 行对 k196 锚 comm **空**＝逐键恒等；页级 census 385 页全配对，唯二漂移＝Range-mutations 截断噪声族（dataChange 744→626 −118、replaceData 733→623 −110，合计 −228＝P 差额闭合，方向随机带内） |
| units | 0 | 330 passed/0 failed/76 ignored | k196 330P 恒等 |

确定性双跑：终 solo（P=653 F=174）与终电池 geometry 腿 log **md5 恒等**（`3e66072f662366c2fef1ae8715de952c`）＝独立两次执行逐字节一致。

**geometry 翻面构成（527→174）**：DOMMatrix-001 96F→12F（invalid-string 族 ~74F 随 SyntaxErr 委托＋null 臂翻绿；'unset' 等 wrong-global＋code-12 双症同源）、DOMMatrixInit-validate-fixup 62F→0、DOMMatrix-002 13F→0、DOMMatrix-003 19F→3F、DOMMatrix-attributes 10F→0、DOMMatrix-stringifier 78F→18F、newobject 30F→2F、DOMPoint-002 21F→0、historical 18F→1F、spec-examples 4F→1F、WebKitCSSMatrix/invert-non-invertible/DOMPoint-001 整页清零、invert 族 10F→0（判官形连带，preserves-2d 1F 残留）、structured-serialization 25F→24F（−1）。

## geometry 残池（174F 构成，k197b/c 刀位依据）

- DOMMatrix2DInit-validate-fixup 105F：canvas Path2D.addPath/ctx.setTransform 的 DOMMatrix2DInit 消费形——**k197c**。
- structured-serialization 24F：geometry 全族 Structured Serialize clone——独立刀（引擎序列化器类型感知）。
- DOMMatrix-stringifier 18F：CSS 数字格式化——**k197b**。
- DOMMatrix-001 12F：valid-string 族（scale/translate/rotate 链＋calc()＋空串→identity）＝`<transform-list>` 解析——**k197b**。
- 小残 15F：DOMRectList 4F（接口暴露面）、DOMRect-002 3F（readonly setter＋fromRect statics）、DOMMatrix-003 3F（rotate/rotateFromVector 数值）、newobject 2F（multiply 返回对象身份）、historical 1F（scaleNonUniformSelf 须不存在）、spec-examples 1F（NaN）、invert-preserves-2d 1F（rotate 保 2D）。

## census（fold 挂账轨）

k173 基 91,424 起：k176~k195 前账 +175＋k196 +91（累计 +266→ **91,690**）＋**本刀 +353**（geometry，零迁移全翻面）→ fold **92,043**，距 DC-3 校准线 ≥94,093＝**2,050**（原线 ≥99,947＝7,904）。webidl/dom/units 无净增不计入。实测轨 fold 汇总收账仍挂（k195/k196 同款注记）。

## 残相挂账

- k197b：`<transform-list>` 字符串解析（ctor＋setMatrixValue）＋stringifier CSS 数字格式≈33F 面。
- k197c：DOMMatrix2DInit canvas 消费形 105F。
- structured-serialization 24F：引擎序列化器 geometry 类型感知，独立刀。
- 小残 15F：DOMRectList/DOMRect-002/rotate 数值/newobject/historical/spec-examples 尾巴。
- wnp 6F＋DefineOwnProperty 2F＝realm 域挂账不变（k193/k195 判读）。

## 核验方独立复核

续轮执行体（收编 commit 后接手）独立复跑全部判据，与上文逐位一致：终 solo==终电池 geometry 腿 md5 恒等、webidl/dom F 集（T 集）对 k196 锚 comm 空、units 330P、bin 五照会＋SRC-FREEZE 字节绑定、token 粒度 ADDED=0。订正一处归因措辞：判官形连带翻面为 invert 族 10F（invert-invertible 6＋invertSelf 4；invert-preserves-2d 1F 残留于残池），此前「11F→0」多计 1F，页级总量 827=827 与 −353 硬数字不受影响。复核证据文件：/tmp/k197-dom-pass-k197-final.txt（census）、/tmp/k197-fset-final.txt（F 集）、/tmp/K197A-VERIFIER-NOTICE.txt（双执行体协调记录）。
