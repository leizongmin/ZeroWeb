# s10k157 · TT set-attributes ~1,000 定谳＋刀157 export async function 三面接线（2026-12-04）

上轮（s10k156）挂账「TT set-attributes ~1,000 同法待核」。本轮定谳该簇为**池地图口径漂移**（pin 口径内零缺口，循 sanitizer-javascript-url ~783 先例），其下真实残量＝两个 event-handler module 页（此前整页 Timeout 计 0），并完成**刀157**：ES modules shim `export async function` 声明导出四环接线，两页 0→511P 解锁。

## 1. TT set-attributes ~1,000 定谳（漂移，pin 口径零缺口）

- **逐子测复跑**：set-attributes 族 4 页本地 **738 子测全过**（738P/0F/0T，全绿）。
- **语料恒等**：上游 master `trusted-types/support/attributes.js`（10,555B）与 pin `31597693` 版**逐字节恒等**——wpt.fyi 池地图 ~1,000 来自 pin 之后上游扩测（与 sanitizer-javascript-url ~783 同型），**pin 口径内零缺口**。
- 该项从残缺口构成移除；真实残量＝`set-event-handlers-content-attributes.tentative.html` 与 `TrustedTypePolicyFactory-getAttributeType-event-handler-content-attributes.tentative.html` 两页 module 死面（此前整页 Timeout＝0 收案）。

## 2. 刀157 根因链（四环）

两页首部 `<script type="module">` + `import { getEventHandlerAttributeWithInterfaceNames } from './support/event-handler-attributes.mjs'` + promise_setup。探针分治定谳（最小 mjs 三变体：export function 过／副作用 import 过／export async function 挂）：

1. **链接期**：`module_provides_export` 静态近似声明清单缺 `async function ` → CompileError「does not provide an export named …」→ 单元不执行 → promise_setup 未注册 → **0 tests → runner 1s Timeout**。
2. **求值期（独立第二死面）**：动态 import／内联臂走 `transform_export` 回退臂原样保留 `export` → 经典 IIFE SyntaxError「Unexpected token 'export'」。
3. **导出接线**：`local_export_bindings` 同缺 → 体首导出 getter 缺失。
4. **deferred 提升**：函数提升判定同缺。

修法：四处 declaration 清单一并补 `async function `（tc39 [ExportDeclaration:HoistableDeclaration](https://tc39.es/ecma262/#prod-ExportDeclaration) 含 AsyncFunctionDeclaration）；`transform_export` 新增 async function 臂只发裸声明（接线由体首 getter 承担）。commit `a46240936`（es_module.rs +64/−3，fetch-sanitizer-tt-subset.sh +14/−1；发射号 `8df9906cc`，rebase 并入上游 `0f02ee039` 重放号变）。

**语料闭包**：`event-handler-attributes.mjs` 按接口暴露条件 fetch `/interfaces/html.idl`、encrypted-media.idl（`HTMLMediaElement` in self）、svg-animations.idl（`SVGAnimationElement` in self）；后两 idl 从 pin sparse 补拉（fetch 脚本入清单+MISSING 报错）。缺文件 → regexp match null → promise_setup 拒绝 → 0 tests。

## 3. 验证

| 面 | 数 |
|---|---|
| `cargo test -p zero-script-sandbox` | **459 passed / 0 failed**（含新测试 ×2：具名导入链接+thenable 面；compile_dependency_iife 体无 export 残留） |
| `cargo test -p zero-wpt-runner` | 329 passed / 0 failed（基线恒等） |
| fmt/clippy | 干净 / 零警告 |
| 全 TT 腿对 k129 锚 | P 2,370→2,796（ΔP=+426）、F 16→102、T 18→16 |

**REG 对账（/tmp/f{129,157}.txt）**：added 恰为两页子测（**511P/100F**）；removed 恰为探针行（85P/14F）+2T；其余页 F 集逐字节恒等＝零回归。fetch 脚本 FORCE=1 重拉 rc=0、440P 复现。

## 4. census 重账（放大轨口径）

93,358 − 85（TT 探针清理）− 4（dom 探针清理）+ 511（两页解锁）= **93,780，距 DC-3 校准线 ≥94,093 余 313**。

**新 F 库存（100F）定性**：81F set-event-handlers「calls default policy」＋19F getAttributeType＝**TT event-handler content attribute sink 表面**（part12/part14 域），独立刀位挂下轮。

## 5. 挂账

- **TT event-handler sink 表 100F**（81 default policy＋19 getAttributeType）——下轮首选刀位。
- webidl worker 腿（8 源 dedicatedworker ≈300+ 子测）。
- webidl 307F 四簇（A interface-objects 198F／C legacy-platform-object 44F／B DOMException 30F／D cross-realm 25F）。
- 沿承：custom-elements zz-k125-p1..3 探针未测量（下次 wc 腿对账）；existence 14F（k129，html 流）；`cargo test -p zero-engine --lib` E0308 ×4（part146 scratch，html 流）；solodata rc=101 观察项。

## 附：日志

`/tmp/k157-leg-tt.log`（全 TT 腿 P=2796/F=102/T=16）；`/tmp/k129-leg-tt.log`（锚）；`/tmp/f{129,157}.txt`（F 集对账）。
