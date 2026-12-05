# 刀197d · geometry [Serializable] 类型感知克隆＋DOMRectList 引擎级落形

日期：2026-12-05 · 基座 HEAD `ee1a7d20d`（k197b 已推＋html-semantics docs 并入） · 刀面 `part02.js`（克隆臂 +74）＋`part01.js`（DOMRectList 类 +37）＋`part03/04/05/06.js`（getClientRects 返回类型语义化）· 电池 bin `c16a9e587a15ba6aecdb14f92578b778`（五照会 BEFORE/MID1/MID2/MID3/AFTER 恒等）· SRC-FREEZE 六文件 md5 在案（launch 04:02:15Z）

## F 面判读（24F＋4F 全域解释）

structured-serialization.html 24F 全部源于七接口落旧版 plain-object 克隆臂（`Object.keys` 拷 own 可枚举成员）：

- **basic**：克隆体 `[object Object]`（类串红）＋值读公有名 undefined；
- **custom property**：own 可枚举 expando `foo` 随迁；
- **throwing getters** 分化三形＝内部槽布局自证：`defineProperty(obj, attr, {get})` 对 **既有 own prop 继承 enumerable**——DOMRect(ReadOnly) 槽＝own data prop（x/y/width/height）→ 换装成可枚举 accessor → 克隆臂读 getter 抛 assert_unreached → 红；DOMPoint（`_x.._w` plain 槽＋x/y/z/w 原型 accessor）/DOMMatrix（`_m/_2d` 不可枚举槽＋公有名原型 accessor）/DOMQuad（`_p1.._p4`＋p1..p4 原型 accessor）→ 槽不被触碰 → 旧版即绿；
- **non-initial (2d)**：m13 等置 −0 后克隆体须 +0（WPT assert_equals 区分 ±0）——2D 序列化只写 a-f 六槽的判官形。
- **DOMRectList clone**：`getClientRects` 返裸 Array 可克隆 → promise resolve → `promise_rejects_dom` 红（"Should have rejected"）。

DOMRectList.html 4F：全局缺席＋`instanceof Array` 真＋`item()` TypeError＋`[0]` 类串 `[object Object]`（DOMRect 簇无 Symbol.toStringTag）。

## 刀面

1. **part02 克隆臂**（`_zw_structured_clone`，插 OffscreenCanvas 与 Error 臂之间）：原型 `Symbol.toStringTag` 类型识别（鸭子形；跨 realm 身份属 k195 单 realm 近似既定边界不扩）。七接口内部槽直读不走 attribute getter（throwing-getters 判官形）；DOMPoint(ReadOnly) `_x.._w`／DOMQuad `_p1.._p4` 逐点递归（seen 先行）；DOMRect(ReadOnly) `x/y/width/height` 经 `_zwGeoSlotRead` 安全读（own accessor 遮蔽后原值不可恢复兜 0——测试该案只断不抛不比值）；DOMMatrix(ReadOnly) 2D 仅序列化 a-f 六槽（m13 等克隆体 +0）＋`_2d!==false` 3D 全 16 槽 `slice()`。`_geoTg==='DOMRectList'` → DataCloneError（无 [Serializable]）。构造器经 `globalThis` 取＋typeof 门（R9/R382 wrong-global 先例）。
2. **part01**：`DOMRectReadOnly.prototype`/`DOMRect.prototype` 补 Symbol.toStringTag（类串面）；`DOMRectList` 类（array-like：own 索引 prop 全描述符真＋length＋`item(i)` 越界 null＋toStringTag）＋**`@@iterator`=Array.prototype.values**（R2828 既有库兼容面 `[...getClientRects()]` popper.js/tether spread——spec 无 iterable/Chrome 同，ZW 有意偏离，part08.rs R2828 钉测在案）＋`globalThis.__zwMakeDOMRectList` 跨单元工厂。
3. **getClientRects 六收编位**返 DOMRectList（typeof 门兜底裸数组）：part03 `_zwMElGetClientRects`、part04 R2828 trap（三 return 位）、part05 iframe 工厂元素、part06 Range 字面量、part06 OpaqueRange；part05:13814 经 trap 委托自动覆盖。消费面核验：语料 `.length`/`[i]`/`item()`/`Array.from`（array-like 即可）＋spread（iterator）全兼容；shim 内部消费（highlightsFromPoint `rects.length/[k]`）兼容。

## 验证

1. 全 shim 34 chunk 拼接 `node --check` OK；bin 特征串 `grep -a`：`_zwGeoSlotRead` 5／`__zwMakeDOMRectList` 6／拒绝文案 1 hits。
2. 目标页 solo（bin `c16a9e58…`）：structured-serialization.html **31/31 全绿（24F→0F）**；DOMRectList.html **5/5 全绿（4F→0F）**。
3. 全 geometry solo：**813P/14F**（总量 827=827 守恒）；F 集 token 粒度 comm 对 k197b 锚 **REMOVED=28（恰 24+4 两目标页）/ADDED=∅** 零迁移；solo 与电池 geometry 腿 log **md5 恒等**（`4f37e82ed32e6a5dc4570bcde22a86bc`＝确定性双跑）。
4. 电池四腿（EXIT=0 04:16:25Z，bin 五照会恒等）：
   - webidl：446P/8F＝k197b 锚逐数恒等。
   - geometry：813P/14F＝solo。
   - dom：P=59,960 F=3 T=4。F 集 3 键 comm 恒等；T 7→4＝Range-mutations 截断噪声族往复（k197b 两 wholesale T 页 deleteData/surroundContents 本轮完跑回绿）＋interface-objects 既有 wobble（~13% 基线，有利向；页零消费面）；ΔP −12 页级配对 385 页全配对、唯四漂移页全落 Range 噪声族（dataChange −128/deleteData +146/replaceData −72/surroundContents +42＝**净 −12 精确闭合**）。
   - units：**330P/0F/76I rc=0**——兄弟流 r2000 DOCTYPE 归位修复（未提交工作树字节，03:31Z 在案）随本轮电池首次并入编译，r2000/r2005/r2014 三红全灭（k197b units 3F 挂账收口；归因兄弟 layout 流 R4443 后续，非本刀面）。修复仍属兄弟流，本流不代提交。
5. lib 回归：R2828 `test_element_get_client_rects_r2828`＋`test_dom_rect_constructors_r3319`＋`test_get_bounding_client_rect_returns_domrect_r3319`＋structured_clone 6 测＋port_transfer 2 测全绿（新 shim 编入测试二进制）。OpaqueRange-geometry 五页 targeted 45P/0F/0T（`Array.from(range.getClientRects())` array-like 消费面）。

## 残池 14F（geometry）

2DInit 斜切像素 4F（fill_rect 路径化统一光栅，canvas crate 深刀位挂账）＋DOMRect-002 3F（readonly setter＋fromRect 静态面）＋DOMMatrix-003 rotate 数值 3F＋newobject multiply 返回身份 2F＋historical scaleNonUniformSelf nuked 1F＋invert-preserves-2d 1F。

## census fold

92,175＋28→**92,203**，距 DC-3 校准线 ≥94,093＝**1,890**。

判读工件：`/tmp/k197d-*`（battery-main／leg-{webidl,geometry,dom,units}／solo-geometry／solo-main／pages-main2／domrectlist／opaque／fset-{old,new}.s／pc-{old,new}.txt／src-freeze-before／bin）。电池发射器 `/tmp/k197d_battery.sh`（flock 单例＋SRC-FREEZE 六文件＋bin 五照会）。
