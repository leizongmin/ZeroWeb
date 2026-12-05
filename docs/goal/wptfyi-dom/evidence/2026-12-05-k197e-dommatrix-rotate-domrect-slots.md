# 刀197e · DOMMatrix rotate 单参 2D 化＋multiply 缺参字典＋DOMRect 槽位化/fromRect＋scaleNonUniformSelf 移除

日期：2026-12-05 · 基座 HEAD `ba414756b`（k197d 已推） · 刀面 `part05.js`（rotate/rotateSelf/ArgMatrix/scaleNonUniformSelf 四处）＋`part01.js`（DOMRect 槽位化＋fromRect ×2） · 电池 bin `20653fe1dbb26ddee8c4a15b9e04c514`（五照会 BEFORE/MID1/MID2/MID3/AFTER 恒等）· SRC-FREEZE 六文件 md5 在案（launch 04:32:31Z）

## F 面判读（10F 全域解释）

- **DOMMatrix-003 rotate() 2d／rotateFromVector()／rotateFromVector x=0（3F）**：shim rotate 缺 geometry-1 step 1——rotY/rotZ 均未传时 rotZ←rotX、rotX←0；旧形 rotate(-90) 走 RX(-90)，期望臂 getRotationMatrix(0,0,1,-90)＝RZ 面全错位（m11 expected −0.4999… got 1）。
- **DOMMatrix-invert-preserves-2d rotate（1F）**：同根因——rotate(r) 单参走 RX 基阵（is2D=false）→ `assert_true(m.is2D)` 红；scale 臂绿自证 inverse/invertSelf 2D 保持面无恙。
- **DOMMatrix-newobject multiply ×2（2F）**：multiply() 无参＝FixupDict(undefined) TypeError；spec DOMMatrixInit 为 optional dictionary——缺参落空字典＝单位阵，[NewObject] 两次调用须两个新实例。
- **DOMRect-002 readonly set（1F）**：DOMRectReadOnly x/y/width/height 此前 own data prop——赋值直写假可变（r.x=5 got 5）；spec 为只读属性（赋值静默 no-op）。
- **DOMRect-002 fromRect ×2（2F）**：静态缺席（`DOMRect.fromRect is not a function`）。
- **historical scaleNonUniformSelf（1F）**：spec 已移除成员（fxtf commit 99e3212）仍在原型；语料无其他消费面（全仓 grep 只 historical.html）。

## 刀面

1. **part05 rotate/rotateSelf**：presence-based swap——`ryGiven/rzGiven = arguments.length > N && arguments[N] !== undefined`（WebIDL optional 缺席语义），双缺 → `rz=rx; rx=0`。**三参 rotate(90,0,0) 仍走 RX**（003「test rotate() order」链式判官形约束＝不可按值换：值判 0 会翻绿该绿测）。rotateSelf 同 swap＋组合结果 `_zwK197Assign` 写回（此前组合后丢弃＝静默 no-op，无语料/lib 覆盖的潜伏 spec 缺陷；typed-om cssTransformComponent/cssTransformValue expectedX.rotateSelf(90) 变异面依赖）。零角跳步与全零角 [NewObject] 新实例语义保持。
2. **part05 _zwK197ArgMatrix**：`other == null` → 单位阵中间形（multiply/multiplySelf/preMultiplySelf/matrixTransform 四调用面全 optional dictionary）。
3. **part05 scaleNonUniformSelf 删除**（留注释锚；只读形 scaleNonUniform 保留）。
4. **part01 DOMRect 族**：内部槽 `_x/_y/_width/_height`（DOMPointReadOnly `_x.._w` plain field 同族）；`_zwDomRectProto` 增 x/y/width/height getter-only accessor（sloppy 赋值静默 no-op）；DOMRect 构造器委托 `DOMRectReadOnly.call`＋子类原型可写 accessor（setter `+v`，null→0/undefined→NaN 与 DOMPoint 同形）。派生 top/left/right/bottom getter 经公有名读取自动走 accessor，零改动。k197d 克隆臂 `_zwGeoSlotRead` 公有名安全读兼容（throwing-getters defineProperty 遮蔽语义不变）。`DOMRectReadOnly.fromRect`/`DOMRect.fromRect` 静态（null/undefined 落空字典；instanceof 面由共享原型链闭合——DOMRect.fromRect 产物双 instanceof 真、DOMRectReadOnly.fromRect 非 DOMRect）。

## 验证

1. 全 shim 34 chunk 拼接 `node --check` OK；bin 特征串 `grep -a`：`ryGiven` 4／`fromRect` 8／`_width` 34／`scaleNonUniformSelf` 1（＝删除注释锚自身，定义行已除）。
2. 全 geometry solo（bin `20653fe1…`）：**823P/4F**（总量 827 守恒）；F 集 token 粒度 comm 对 k197d 锚 **REMOVED=10（恰本轮 10 目标）/ADDED=∅** 零迁移。
3. 电池四腿＋lib 腿（EXIT=0 04:44:09Z，bin 五照会恒等）：
   - webidl：446P/8F＝k197d 锚逐数恒等。
   - geometry：823P/4F＝solo；**solo==电池腿 log md5 恒等 `c5b16450cd921e4c58028dc75f0fa98b`**＝确定性双跑。
   - dom：P=59,771 F=3 T=4。F 集 3 键 comm 恒等；ΔP −189＝Range-mutations 两噪声页精确闭合（dataChange −104/replaceData −85，已知截断抖动族；无 geometry/DOMRect 相关页漂移）。
   - units：330P/0F/76I rc=0（k197d 锚恒等）。
   - lib：r2773/r3319/r2828/gbcr/r2985/r2989/worker_structured_clone/m3_structured_clone×4/m3_port_transfer×2 **14 测全绿 rc=0**（新 shim 编入测试二进制；R2828 spread 钉测与 matrix math multiply 钉测在列）。

## 残池 4F（geometry）

DOMMatrix2DInit-validate-fixup 斜切分量 b/c/m12/m21 像素 4F（addPath 斜切矩阵 fill_rect 路径化统一光栅，canvas crate 深刀位挂账——k197d 同挂账不重复展开）。

## census fold

92,203＋10→**92,213**，距 DC-3 校准线 ≥94,093＝**1,880**。

判读工件：`/tmp/k197e-*`（battery-main／leg-{webidl,geometry,dom,units,lib}／solo-geometry／fset-{old,new}.s／dom-ft-{old,new}.s／dom-pc-{old,new}.txt／concat）。电池发射器 `/tmp/k197e_battery.sh`（flock 单例＋SRC-FREEZE 六文件＋bin 五照会＋GEOM-DET md5 对账）。
