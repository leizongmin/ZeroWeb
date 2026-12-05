# 刀197c · DOMMatrix2DInit canvas 消费形——geometry 174F→73F 零迁移（−101，2DInit-validate-fixup 105F→4F）（s10k197c）

日期：2026-12-05。刀面两文件：shim `part05.js`（+26 行：`_zwK197Fixup2D` 基座＋setTransform 1 参字典重载＋Path2D.addPath transform 臂）＋桥 `js_dom_bridge/canvas.rs`（addPath op 接可选仿射六值走 `Path2D::transformed` 烘焙）。

## 刀面

- `crates/engine/src/js_dom_shim/part05.js`（SRC-FREEZE `96b9cec21be6a905042294339ab642fc`）：
  - `_zwK197Fixup2D`（geometry-1 §6.1 validate and fixup (2D)）：DOMMatrix2DInit 字典成员仅 a-f＋六个 m 对——is2D 与 3D 槽位**不是成员**（未知成员 WebIDL 忽略，语料 `{m13:0, is2D:true}` 行按 identity 消费判官形），无 is2D 冲突门；复用 k197a 基座 `_zwK197Pairs`/`_zwK197SameVal`（六对冲突 SameValueZero TypeError）；m 键优先保 -0、null→0、缺省单位基值；undefined/null→空字典（WebIDL es-dictionary）、其余非对象 TypeError。与 `_zwK197FixupDict`（DOMMatrixInit 全形）分立不合并——k197a 块已收编验证不回改。
  - `ctx.setTransform` 1 参臂：fixup → 六值任一非有限 → return 不更新 CTM（HTML spec setTransform(transform)）；否则 host 六值。0 参 identity 臂与 6 参数字形不变；2-5 参仍走 `_zwNumArg` 缺参 TypeError（missingargs 判官形保持——本轮实测基线：setTransform(dict) 此前因第 2 参 undefined 经 `_zwNumArg` 抛 TypeError，invalid 行已 Pass、valid 行全 F＝105F 计数闭合）。
  - `Path2D.addPath(other, transform)`：transform !== undefined 时先 `_zwK197FixupDict`（DOMMatrixInit 全形 fixup，冲突臂 TypeError 传播＝WebIDL 字典转换先于方法步），仿射六值取 `m[0],m[1],m[4],m[5],m[12],m[13]`，任一非有限 → 静默中止不追加（语料 null 行判官形：NaN/±Infinity → 空画布）；3D 矩阵按 2D 仿射投影消费（Chrome 同形）。
- `crates/engine/src/js_dom_bridge/canvas.rs`（SRC-FREEZE `9fe10759cbc3e2572d2449b15de3e3df`＝提交域，电池域 `03654b21ed60c4ae1e13e849a90b071c` 见字节绑定）："addPath" op 接可选仿射六值（args≥8）→ `dest.add_path(&src.transformed(&zero_canvas::Transform2D{a,b,c,d,e,f}))`（`transform_point = (a·x + c·y + e, b·x + d·y + f)` 标准 canvas 仿射）；无 transform 参数保持原克隆追加。`Path2D::rect` 产 MoveTo/LineTo/ClosePath 全被 `transformed()` 逐点烘焙。

## 可行性探针（跑后已删）

`zz-k197c-raster-probe.html`（fillRect CTM vs 烘焙路径 fill 的 toDataURL 逐字节恒等）：旧 bin 8P/2F（skew-b2/skew-c2 Fail＝fillRect 两角包围盒 vs 多边形光栅结构性差异）；新 bin **8P/2F 恒等**＝桥改零光栅回归。轴对齐案（identity/scale/translate 族）全部逐字节恒等＝像素等价测试现栈成立，无需动 fill_rect 光栅。

## 字节绑定

- 电池 bin `561a51870c8f5cc244cb6dc293b9429e`（release，构建链 zero-engine→zero-webview→zero-wpt-runner Finished 46.39s）；特征串 `_zwK197Fixup2D` 2 hits＋"inconsistent values for" 2 hits（grep -a，裸 grep 对 bin 静默零输出复证 wptlog-grep-binary-false-green 记忆）；BEFORE/MID1/MID2/MID3/AFTER 五照会恒等（/tmp/k197c-battery-main.log）。
- **fmt 重绑**：电池后 `cargo fmt -p zero-engine` 展开 Transform2D 字面量（canvas.rs `03654b21…`→`9fe10759cbc3e2572d2449b15de3e3df`＝提交域字节）→ 终 bin `1bbda1eace43689b2ed18a22c5d97023`；重跑全 geometry solo log **md5 `479f6b2c6b084e32d90b2ff74c2195f5` 与电池判读腿恒等**＝判读域完整传递到终字节（fmt 纯布局零行为）。

## 判读

- 目标页 solo（`css/geometry/DOMMatrix2DInit-validate-fixup.html`）：旧 bin 基线 **P=7 F=105**（唯一 P＝6 个 invalid setTransform 行〔第 2 参 undefined 抛 TypeError 误打误撞〕＋sanity without dictionary）→ 新 bin **P=108 F=4**。残 4F＝`addPath({b:2})`/`addPath({c:2})`/`addPath({m12:2})`/`addPath({m21:2})`（四处 b/c 斜切的 addPath 像素等价行——fillRect 两角包围盒 vs 多边形光栅结构性不可比；同名 setTransform 行只做矩阵回读已 Pass）。投影命中：105−4＝+101 全对投影，ADDED=∅。
- 全 geometry solo：**P=754 F=73**（总量 827=827 守恒）对 k197a 锚（bin `2d5349d94f…` 终 solo P=653 F=174，log md5 `3e66072f…` 复验恒等后作锚）——**REMOVED=101／ADDED=∅**（token 粒度 comm，/tmp/k197c-fset-{old,new}.txt）＝零迁移。
- 确定性双跑：终 solo 与终电池 geometry 腿 log **md5 恒等**（`479f6b2c6b084e32d90b2ff74c2195f5`）。
- webidl 腿：P=446 F=8 对 k197a 锚 F 集 comm **空**＝零漂移。
- dom 腿：P=60,156 F=3 T=5 对锚 P=60,065 F=3 T=4——**F 集 comm 空**（同 3 键：Event-disabled-dispatch/keypress-dispatch-crash/idlharness @@unscopables）；T 4→5 唯一增量＝`dom/interface-objects.html` wholesale Timeout（既有 wobble 族 ~13% 基线 tally，该页零 setTransform/addPath 消费面＝结构性不可能刀因；页级 Pass 计数与锚配对恒等＝子测行全在案零丢失 wobble 签名）；ΔP +91 全落 Range-mutations 截断噪声双页（dataChange +113／replaceData −22，净 +91 精确闭合），余 383 页两两恒等（385 页全配对无缺页）。
- units 腿：`cargo test -p zero-wpt-runner`（--compile-first 守卫）330 passed/0 failed/76 ignored（同 k197a/k196 锚）。
- bin BEFORE/MID1/MID2/MID3/AFTER 五照会恒等 `561a5187…`；K197C-EXIT=0。

## 残池（73F 构成）

- 2DInit 斜切像素 4F：addPath b/c 斜切行——需 fill_rect 路径化统一光栅（transform_rect 两角包围盒→精确四边形，canvas crate 深刀位）。
- structured-serialization 24F＋stringifier 18F＋DOMMatrix-001 valid-string 12F（k197b）＋小残 15F——k197a 残池账目不变顺延。

## census（fold 挂账轨）

k173 基 91,424 → k197a 后 92,043 ＋**本刀 +101**（geometry 零迁移全翻面）→ fold **92,144**，距 DC-3 校准线 ≥94,093＝**1,949**。webidl/dom/units 无净增不计入。
