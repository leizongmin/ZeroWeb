# 刀183 · BufferSource [AllowResizable] 边界 2F 清零（2026-12-04）

WPT `webidl/ecmascript-binding/allow-resizable.html` 2F：测1「APIs without [AllowResizable] throw when passed resizable ArrayBuffers」＋测2「APIs with [AllowShared] but without [AllowResizable] throw when passed growable SharedArrayBuffers」。https://webidl.spec.whatwg.org/#AllowResizable

## 根因

solo 详情（/tmp/k183-solo-resizable.log）两测同形 **did not throw**（无前置构造炸点）——V8 150 底座 resizable ArrayBuffer（`new ArrayBuffer(16,{maxByteLength:1024})` → `resizable===true`）与 growable SharedArrayBuffer（`new SharedArrayBuffer(16,{maxByteLength:1024})` → `growable===true`，测试页经 sab.js 的 shared `WebAssembly.Memory` 通道同形）在 sandbox 内全通，而 shim 两处 API 边界无拒绝门：

- **Response/Request body 提取**（`_zwResponseBodyBytes` 共享路径，part01）——BodyInit 的 BufferSource 无 [AllowShared]/[AllowResizable] 注解，resizable AB 背书视图照单全收。
- **TextEncoder.encodeInto destination**（part02）——[AllowShared] BufferSource 无 [AllowResizable]，growable SAB 背书 destination 照写。

同页候选 default-toJSON-cross-realm 2F 归因不落形：createRealm 依赖 `iframe.onload → contentWindow`（shim 无浏览器上下文，iframe 仅渲染面 replaced 元素）＋DOMQuad 全局缺位＋跨 realm 对象身份需独立全局环境基建——记残池备注待 iframe realm 基建轮。

## 刀形（part01＋part02，两门）

- **`_zwRejectResizableBufferSource(body)`**（part01，`_zwResponseBodyBytes` 入口共享一门）：BufferSource 本体/视图甄别 backing buffer（AB/SAB/视图 `.buffer`），`resizable===true || growable===true` → TypeError；fixed AB / fixed SAB（AllowShared 面放行）不拦。Response（9252）与 Request（9670）两调用方同门覆盖。
- **encodeInto destination 门**（part02）：`dst.buffer.resizable===true || growable===true` → TypeError，消息跟随既有 `Failed to execute 'encodeInto'` 形。

## 钉面（part231，~130 行）

V8 底座探针（resizable/growable 属性真值＋`maxByteLength`＋sab.js WAMemory shared 通道 buffer 构造器身份）＋Response 门四拒绝形（resizable AB 视图/本体/DataView/growable SAB 视图全 TypeError）＋fixed AB/fixed SAB 放行双门＋Request 共享路径第二调用方同形三门＋encodeInto 门（growable SAB/resizable AB TypeError，fixed AB `read=6/written=6/字节落位 'f'` 与 fixed SAB 放行）。钉面一次过（PIN-EXIT=0，4592 filtered）。

## 验证链（launcher flock pid 3367066）

- **钉 solo**（/tmp/k183-pin.log）：1P ok（4592 filtered，总面 4593），V8 底座探针全绿一次过。
- **靶页 solo**（/tmp/k183-solo2.log）：**2P/0F** rc=0。
- **englib 腿**：主链 launcher 目标名误（`make testharness-englib` 无此规则——englib 实为 `cargo test -p zero-engine --lib`，k182 同形）；锁窗内不可改在飞脚本，主链退出后补跑（/tmp/k183-englib-fix.sh）。**4587→4588P / 5F**＝part231 入册（+1），EXIT=101 五预存红原形。
- **webidl 腿**（bin `df06596c`）：428P/14F→**430P/12F/0T**。F 集对 k182 收账域锚（/tmp/k182-rv-webidl.log）comm：**REMOVED=2 恰 allow-resizable ×2 / ADDED=0**，逐页 P diff 唯靶页（0→2），余 35 页恒等。ΔP+2=−ΔF 闭合。
- **dom 腿**：60,329P→**60,278P** / 2F / 3T（k182 收账域锚 /tmp/k182-leg-dom.log）。F/T 集四象限 comm 双向全空；ΔP−51 恰 Range-mutations 两页截断带负向漂移（dataChange 758→736 −22＋replaceData 753→724 −29，已知 ±150 双向带在案，k182 同带 +16 同性质），余 384 页逐页恒等＝刀零 dom collateral。
- **bin md5 三点**：BEFORE=MID=AFTER `df06596c`（englib 前/后、webidl 后、dom 后四点恒零漂移＝工作树字节判读）。
- fmt RC=0；拼接 shim node --check 过（34 chunks）。

## 换基说明（推送域）

push 前 rebase 并入上游 fix(layout-engine) `c0d0c55d6`（竖排块 trailing margin，改动面全在 `crates/layout-engine/`：vertical_block_flow＋两测试文件）——与刀183 域（`crates/engine/src/js_dom_shim/`＋js_dom_bridge_tests）**零相交**，rebase 无冲突。推送组合（HEAD cdf5e562c）的 shim/bridge 源码字节与判读域恒等（patch 域不相交的结构保证），判读绑定不依赖 bin 整体 md5（layout-engine 传入会漂但不在判读面），无需重跑腿——区别于 k182 换基复验（上游同为 fix(engine) 同 crate 才需字节复验）。

## census

本刀 **+2**（webidl）。实测轨 fold 挂账顺延：k173 基 91,424 起，k176 ~133＋k177 +3＋k178 +12＋k179 +11＋k180 +8＋k181 +3＋k182 +2＋本刀 +2 并轨，下轮电池轮实测收账；DC-3 结论维持 s10k161 九腿判定。

## 残面与下一步

webidl 残池 **12F/10 页**：djcr 2F（归因在案不落形：iframe realm 基建＋DOMQuad/DOMRectReadOnly 跨 realm 缺位）＋lpo/DefineOwnProperty 2F（k178 V8 Proxy 不变量天花板）＋iterator-prototype-object 1F（next 品牌检查）＋window-named-properties 1F＋no-regexp-special-casing 1F＋legacy-factor-function-subclass 1F＋interface-prototype-constructor-set-receiver 1F＋global-immutable-prototype 1F＋builtin-function-properties 1F＋attributes-accessors-unique-function-objects 1F。**下一刀候选：interface-prototype-constructor-set-receiver 1F**（原型 constructor [[Set]] receiver 落点语义）或 builtin-function-properties 1F（包装函数 length/name getter 枚举序）。

证据日志：/tmp/k183-solo.sh（归因 solo）、/tmp/k183-solo-djcr.log（djcr 归因基线 2F）、/tmp/k183-solo-resizable.log（根因 did-not-throw 详情）、/tmp/k183-pin.log（钉 solo）、/tmp/k183-solo2.log（终形靶页）、/tmp/k183-leg-{englib,webidl,dom}.log、/tmp/k183-legs-main.log（launcher）、/tmp/k183-judge.sh（判读）、/tmp/k183-concat.js＋/tmp/k183-shim-concat.js（拼接语法查）。

## 核验回执（双执行体收口分化，2026-12-05）

englib 腿同脚本双跑互证：兄弟席 00:05:38–00:06:07Z 先跑 /tmp/k183-englib-fix.sh（EXIT=101，bin md5 前后恒 `df06596c`，finished 26.93s——evidence 引值锚其腿日志），核验席 00:08:47–00:09:32Z 重跑同脚本（EXIT=101，finished 28.51s）——**双腿同值 4588P/5F / 4593 tests**（/tmp/k183-leg-englib.log 现存核验席腿，兄弟腿被同路径 `>` 覆盖，k174 碰撞形态；数字互证闭合无 VOID 面）。`883698b2` bin md5 出现＝兄弟席 rv-solo（00:08，make testharness-webidl FILTER 重编译 44.39s，rebase 并入 c0d0c55d6 后组合字节）恰夹在核验席补跑 BEFORE/AFTER 窗内——非判读域漂移（englib 是 cargo test 不消费该 bin；webidl/dom 腿判读三点 `df06596c` 恒等成立）。推送域独立实测：rv-solo 靶页 **2P**（兄弟席）＋rv-pin 钉 solo **1P**（核验席，RV-PIN-EXIT=0）——rebase 域刀面绿。
