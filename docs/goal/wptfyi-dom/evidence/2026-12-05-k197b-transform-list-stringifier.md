# 刀197b · DOMMatrix `<transform-list>` 字符串解析＋stringifier 非有限分量＋setMatrixValue

日期：2026-12-05 · 基座 HEAD `05b9e0d48`（刀197c 已推） · 刀面 `crates/engine/src/js_dom_shim/part05.js`（SRC-FREEZE `fe19b71abb42befef11ef5cad564c6fe`） · 电池 bin `e61c8cf72e6d224cc65b46d341bf2bb9`（五照会 BEFORE/MID1/MID2/MID3/AFTER 恒等）

## 刀面

CSS Transforms 1 §4 `<transform-list>` 解析器（`_zwK197ParseTransformList`）＋DOMMatrix 构造器字符串臂＋stringifier（toString）＋setMatrixValue：

- **解析器**：函数名与 `(` 直连禁空白；顶层逗号 fail；严格参数个数（matrix 6／matrix3d 16／rotate 恒 1＝3 参逗号形 fail／translate·scale·skew 1-2／rotate3d 恒 4／perspective 恒 1）；大小写不敏感；`/*…*/` 注释剥离；空/纯空白/纯注释 fail；函数累乘 `M = M × Fn`。
- **calc()**：递归下降 sum→mul→atom；乘除至多一侧带单位；除数须纯数非零；加减归一后同单位；rad/grad/turn→deg 换算。
- **单位域**：长度仅 px；% 与相对单位（em/ex/ch/rem/cq*/vw/vh/vb/vi/vmin/vmax）fail；无单位零任意槽合法、无单位非零仅 `<number>` 槽；3D 函数族恒 `is2D:false`（translateZ(0px) 仍 3D＝Chrome 同形）；perspective d>0 且 m34=−1/d。
- **stringifier**：CSS `<number>` 序列化＝ECMAScript ToString 最短往返形（原生 `String()` 直接满足，精度判官 8 对全匹配）；2D 六值／3D 全 16 任一非有限 → InvalidStateError DOMException。
- **setMatrixValue**：undefined 默认 `'none'`；String() 强转；空/none→单位阵；解析失败保持 self 不变；返回 undefined。

## 验证

1. **node 探针 750/750**（`/tmp/k197b_probe.js`，34 chunk 拼接提取 k197 区块＋stub）：DOMMatrix-001 全判官形 ×2 构造器＋stringifier ×3 构造器（nonfinite 18／精度 8 对／throwing getters）＋spec-examples＋setMatrixValue（含 fail-keeps-self／none 归位）＋额外覆盖（rotate3d is2D／perspective m34／skewX m21／大写函数名）。探针两处假失败为探针自身算术错误（M=T×S 列主序 e=10 正确），修正期望后全绿。
2. **目标页三绿**（test-guard 包裹，k197b-pages-main.log）：
   - DOMMatrix-001.html 12F→**0F**（P=138）
   - DOMMatrix-stringifier.html 18F→**0F**（P=78）
   - spec-examples.html 1F→**0F**（P=7）
3. **全 geometry solo**：785P/**42F**（总量 827=827 守恒）；F 集 token 粒度 sorted comm（LC_ALL=C）**REMOVED=31 / ADDED=∅** 零迁移；solo 与电池 geometry 腿 P/F 计数恒等（785P/42F）确定性双跑。
4. **电池四腿**（K197B-EXIT=0 03:26:05Z）：
   - webidl：446P/8F，F 集对 k197c 锚 comm 空。
   - geometry：785P/42F == solo。
   - dom：P=59,972 F=3 T=7。F 集对锚恒等（3 键：Event-dispatch-on-disabled-elements／keypress-dispatch-crash／idlharness Document @@unscopables）；T 5→7＝Range 家族 2 页新 wholesale Timeout（Range-surroundContents／Range-mutations-deleteData）；ΔP −184 页级配对精确闭合 4 页全落 dom/ranges 截断噪声家族（deleteData −146／dataChange −43／surroundContents −42／replaceData +47），余 381 页两两恒等。
   - units：327P/**3F** rc=101——归因见下节，非本刀回归。
5. bin 五照会恒等 `e61c8cf72e6d224cc65b46d341bf2bb9`；特征串 `_zwK197ParseTransformList` grep -a 4 hits。

## units 3F 跨流归因（挂账）

电池腿 r2000（print pagination end-to-end）断言失败 `off=600 on=1172.5`（期望 Δ>900）＋r2005/r2014 PoisonError（r2000 panic 毒化 PRINT_ENV_MUTEX 级联）。同 bin solo 复跑三测 **3 passed / 0 failed**（0.05s，`/tmp/k197b-units-solo.log`）＝运行语境依赖，非确定性布局语义。

归因链：

1. r2000 页面静态 HTML 无脚本——本刀 JS 面（DOMMatrix 字符串解析/stringifier/setMatrixValue）在该测试零执行路径，结构性无耦合。
2. off=600＝quirks body 填 ICB 形（R4443 `e00f05f83` quirks body-fills-html 语义）；solo 语境 off≈150（预 R4443 形，Δ>900 通过）。R4443/R4444 于 k197b 轮 pull 入树；k197c units 绿（02:53:15Z）跑在 R4443 入树前旧 bin（R4444 提交 02:51:40Z 后仅 95s，不足以完成 units 二进制重建）＝电池语境 quirks-fill 行为随 R4443/R4444 首现。
3. tests.rs 注释在案 PRINT_ENV_MUTEX env 竞态家族（历史失败形 extent_off==extent_on，单线程零失败）——本轮失败形不同（off=600），主因判 R4443/R4444 电池语境行为，env 竞态并存可能。

**挂账**：origin 已推 R4450 `524845ea4`（principal mode body 传播臂＋根盒字段对齐）恰动 body 传播语义——下轮 pull 后电池 units 复验；若仍红则升级跨流碰头信号（打印 pin 断言阈值 900 按预 R4443 off≈150 校准，可能需 R4443 作者按新语义校准或测试页补 DOCTYPE）。修复归属 layout 流，本流不硬解。

**归因后补强（03:38Z 记）**：兄弟流写者已于 units 腿结束后 5 分 50 秒（tests.rs mtime 03:31:55Z vs 腿终 03:26:05Z）在本 clone 工作树落 DOCTYPE 归位修复——r2000 页加 `<!DOCTYPE html>` 归 standards 语义（无 DOCTYPE 时 R4443 quirks body auto 高 fills ICB＝600 抬高分页关臂 extent），与 R4443 对 11 个 lib 测试页的同款处理；改动未提交，不吞入本流提交。此修复的存在与内容即红面定性的旁证：兄弟流独立得出同一定性（R4443 quirks fill vs 旧 pin）。本刀电池腿编译于 03:26 前＝修复前字节，判读域与归因域一致。

## 残池 42F（geometry）

structured-serialization 24F（引擎序列化器类型感知＝独立刀位）＋DOMRectList 4F＋2DInit 斜切像素 4F（fill_rect 路径化）＋DOMRect-002 3F＋DOMMatrix-003 3F＋DOMMatrix-newobject 2F＋historical 1F＋DOMMatrix-invert-preserves-2d 1F。

## census fold

92,144＋31→**92,175**，距 DC-3 校准线 ≥94,093＝**1,918**。

判读工件：`/tmp/k197b-*`（battery-main／leg-{webidl,geometry,dom,units}／solo-geometry／units-solo／fset-old.s·new.s／dom-pcensus-old·new／dom-pdelta3）。电池发射器 `/tmp/k197b_battery.sh`（flock 单例＋SRC-FREEZE＋bin 五照会）。
