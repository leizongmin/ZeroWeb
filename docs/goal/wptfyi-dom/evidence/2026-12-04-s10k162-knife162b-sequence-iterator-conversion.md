# s10k162 续轮 · 刀162b WebIDL sequence @@iterator 转换＝webidl sequence-conversion 5F 翻面（2026-12-04）

簇C（legacy-platform-object 41F）归簇定位后最收敛子刀：sequence-conversion.html 全页 5 案。基线＝刀159.1 后 webidl 腿 352P/90F；本轮基座 HEAD `fc74bf551`（刀159.1 已推）。

## 0. 刀号消歧

初编刀162 与 css 流既有刀撞号（`078749385` `fix(css): 刀162 CSSStyleDeclaration supported property names…`，2026-11-29 落库，连 pin 命名同用 `k162` 标签）。按双席位刀号撞号协议取 b 后缀：**刀162b**，pin 名 `_k162b`；四处文件标签域改号后零残留（grep `\b` 判干净）。

## 1. 断言面

WebIDL #es-sequence：`sequence<unrestricted double>` 转换＝`GetMethod(V, @@iterator)` **恰取一次**，callable → 逐 `next()` 收集 until done，逐值 ToNumber；非 Object 实参 → TypeError。sequence-conversion.html 五案（generator / 数组覆盖 own @@iterator / 对象覆盖 @@iterator / 数组原型链覆盖 @@iterator / 覆盖 %ArrayIterator%.prototype.next）此前全落既有 array-join 回退（忽略覆盖迭代器），全 F。

## 2. 刀形（js_dom_shim part02.js / part05.js，净 ~+30 行）

- `setLineDash`（part05.js）：arity 门保留；object 实参先取 `segs[Symbol.iterator]` 一次，callable → 逐 next 拼串；非 callable 有 `length` → 保留既有 array-like join 回退（FIXME 标注纯 array-like 规范应 TypeError）；否则 TypeError。**逐值直接拼串不经中间 JS 数组**——开发期首版中间数组 `push` 撞 holey 案毒化窗口（`Array.prototype['1']` accessor-only getter → 新数组索引 1 的 `[[Set]]` 走原型链 → 严格模式 TypeError，ADDED=1 假红），Chrome 绑定层 C++ 内部收集等价规避；改直拼后 holey 案回归基线 Pass（旧 join 回退对 WPT 期望恰等值，未入 REMOVED 亦无 ADDED）。
- `URLSearchParams` ctor（part02.js）：`var it = init[Symbol.iterator]` 提升到 object 分支顶（单次读取，开发期首版 typeof 检查+取值双读 callCount=2 假红已修）；非数组且 callable @@iterator → 逐 next 收集二元组，非二元组 → TypeError；数组/forEach record/纯对象分派次序不变。

## 3. pin（js_dom_bridge_tests part02.rs / part14.rs，+2 测试）

- `test_canvas_setlinedash_sequence_k162b`：generator → `[4,5]`；数组 own @@iterator 覆盖 → `[6,7]` 且 callCount=1（GetMethod 恰一次）；原始数 5 → TypeError；holey 面（`Array.prototype['1']` accessor + `[13,,15,16]`）→ `[13,14,15,16]` 零异常。
- `test_url_search_params_sequence_iterable_k162b`：对象 @@iterator getter（callCount）→ `foo=bar&baz=quux` 且恰取一次；非二元组项 → TypeError；纯对象 record 形 `x=1&y=2` 不变。

## 4. 判读（终版字节，bin md5 `74e89b2da4d5cf5f`）

| 面 | 数 |
|---|---|
| webidl solo 腿 | **357P / 85F / 0T**（基线 352P/90F） |
| REMOVED | **5**＝sequence-conversion 五案逐键（generator / array-own-override / object-override / array-proto-override / %ArrayIterator%.next） |
| ADDED | **0**（holey 修复后无新增红） |
| ΔP | +5 == −ΔF 闭合 |
| dom 横护腿 | **60,322P / 22F / 4T**：F 集 22→22 恒等（REMOVED=0 ADDED=0）；T 3→4 差集恰＝`dom/interface-objects.html` 既有整页 Timeout wobble（基线 ~13% 案例率，solo 必不复现，非 REG）；ΔP+210 逐页闭合＝Range 双页已知截断抖动（dataChange 600→749 / replaceData 714→775）零刀面外溢 |
| engine lib | **4559P/5F**＝4557+2 新 pin，红集 {r138, t54, r41, r2979, wc_m1_ce_clone_initial_attr} 恒等 |
| fmt | 零 diff |

## 5. 字节绑定注记

pin/刀体注释改号（刀162→刀162b，.rs 标识符 + .js 注释字节）发生于首轮 webidl 判读之后；首轮判读（357P/85F，REMOVED=5/ADDED=0）与终版复跑 F 集 `diff` 逐字节恒等、engine lib 计数恒等——行为零差实证闭合，判读有效。dom 腿在改号后的终版字节整跑（首射于改号前字节仅编译期，杀后重射）。

## 6. census 记账

实测轨 91,379 → **91,384**；放大轨账面 94,110 → 94,115。DC-3 线 94,093：实测口径差 −2,709；放大轨既定「溢价陈旧算术伪越线」定性维持（s10k161 判定不变），不据此宣布达标。

## 附：日志

`/tmp/k162-leg-webidl.log`（改号前首轮判读）、`/tmp/k162b-leg-webidl.log`（终版复跑，F 集 diff 恒等）、`/tmp/k162-leg-dom.log`（终版字节 dom 横护）、`/tmp/k162b-englib.log`；F 集提取 `/tmp/k162-a2.s`、`/tmp/k162-n2.s`、`/tmp/k162b-n.s`（comm 四象限）、`/tmp/k162-dom-{a,n,ta,tn}.s`。
