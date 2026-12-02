# s10k133 · 刀117f B 家族 connected/disconnected 刀面——归因四根因＋九腿电池收账

- 日期：2026-12-01
- 刀体：`9c2e4dd14`（rebase 落 `50e549cc7` = k117e + k111 + k201 + s876 之上；diff 仅 part03/part04/part05 三 shim 文件，399 insertions/18 deletions）
- bin：`/tmp/k117f9-arm.bin` md5 `e9871ae18885a9f1217a21fef09520e3`（release，rebased 树重链，k111 特征串 `_zwPopoverTargetActivate`×3 ＋本刀 `_k117fSelectRemove`×4/`_e117i0`×1/`_k30Conn`×4 字节对账）
- 源码冻结（电池发射断言）：part01 `d369bdf1…` part03 `520bdc86…` part04 `d65b9406…` part05 `fe2a0201…`
- 判读锚：`/tmp/j3e/post2-*.s`（k117e 收口态）＋原始日志 `/tmp/k117e2-leg-*.log` 页级对账

## 一、归因链（四根因，探针定谳）

1. **刀㉚ 快径短路（最深根因，先于本刀全部工作即存在）**：`_ceApplyConn` 的 `_k30HasReg` 探测＝主 `_ce_registry` for-in ＋ `WeakMap.size`——WeakMap 无 `.size` 属性 → 仅 per-realm 定义页（reactions test_with_window 族）恒判空 → 连接/断开派发整体静默。修：`_zwMakeCERegistry` 递增 `globalThis.__zwCeRealmRegCount` ＋快径第三门。probe V 臂 cbFired 0→1 定谳。
2. **`_zwMElAppendChild` 刀㉚ nodeType-9 walk**：解析形 append 连接判定找 nodeType 9 祖先，iframe 双树链止于合成 body 字面量恒 miss。修：统一 `_k117fPlainConnected`（part05 顶层提升可见；legacy walk 留 else 兜底）。solo6 两测试断言点前移实证。
3. **WC-M1 docElement 链 walk**：同构 miss（只认 `doc.documentElement` 终止）。修：同 helper 替换，保留 `_ceConn` 回落。
4. **select 反射面缺失＋own 盖章遮蔽**（两层）：
   - 反射面只由 R181 `createElement('select')` 钩触发安装；parse 形（`body.innerHTML`）从不调 createElement → 面根本没装（probe U2 因自身 `createElement('select')` 假装好面——probe 自副作用污染观测第二例，typeof 静默降级为第一例）。修：part05 **顶层**幂等安装（`__zwK117fSelSurface` 印；part05 顶层执行晚于 part03 接口表装配）。
   - 解析形 select own 盖章 `_zwMElRemove`（part03:29109，与 `_zwMElAppendChild` 并排）遮蔽原型 remove → `select.remove(0)` 走自摘臂不摘 option（solo7 残留 F 定位）。修：抽 top-level `_k117fSelectRemove`（spec HTMLSelectElement.remove(optional long index = 0) 完全遮蔽 ChildNode.remove），原型与盖章位共用。

## 二、solo 演进（reactions 腿，各 bin 逐版冻结）

| bin | md5 | 版本 | F/P | 事件 |
|---|---|---|---|---|
| v2 | 793719fa | B1 初版＋B2 surface | 92F/441P | +2F＝probe 页自身 |
| v3 | 024f9945 | chain-top helper | — | — |
| v4 | bb897536 | A2 get() 重写 | — | — |
| v5 | 11233554 | 快径计数门 | 93F/441P | probe V connected 打通 |
| v6 | 3cd8cc2f | `_zwMElAppendChild` 修复 | 93F/441P | length/insert 断言点前移 |
| v7 | f00ca41d | 顶层 surface 安装 | 89F/445P | select 5F→1F |
| v8 | b7fd57d4 | select.remove 换签 | **88F/446P** | select-F=0 全清 |

假绿教训两则：①probe 页读 shim 内部（`_zwCeRegEntries`/`_ceApplyConn`）是闭包作用域，typeof 守卫静默降级产 null＝「WeakMap 全断」假象——判可达性用会 throw 的直接调用；②发射器 `set -e` 被 runner 非零退出码截断（v7 首射）——`|| RC=$?` 收口。

## 三、九腿电池（rebased 树，bin `e9871ae1…`）

| 腿 | post2F | f9F | FIXED | REG | Pass（k117e2 → f9） |
|---|---|---|---|---|---|
| solo | 7 | 7 | 0 | 0 | 2710 → 2710 |
| domparsing | 117 | 117 | 0 | 0 | 1428 → 1428 |
| dom | 8 | 8 | 0 | 0 | 60275 → 60172（−103＝Range-mutations 双页截断噪声） |
| quirks | 35 | 35 | 0 | 0 | 40 → 40 |
| **wc** | 795 | 1012 | 10 | 227 | 17663 → 17214（见下归因） |
| domxpath | 0 | 0 | 0 | 0 | 126 |
| tt | 15 | 15 | 0 | 0 | 2289 |
| san | 5 | 5 | 0 | 0 | 773 |
| reftest | — | — | — | — | Layout 521/521 · Text 204/204（100%/100%） |

### wc 腿 227 REG 页级归因（python 页级 P−F/总数对账，ΔP−F 总差 −666 闭合）

- **−225：`shadow-dom/reference-target/tentative/property-reflection-idl-setters.html`（popoverTargetElement IDL setter ReflectsHost 面）＝刀111 引入**——A/B 定谳：`50e549cc7`（k111 有、本刀无）专用 bin（md5 `3155025…`）同页同 225F。非本刀，挂账独立归因轮（见 §五）。
- **−2：`custom-elements/upgrading/upgrade-custom-element-error-event.html` 失败形态迁移**——k117e2 期＝整页 Timeout（4 子测全不报）；本刀＝2F＋1Timeout＋1NotRun（0 Pass 两态恒等，P 零变化）。F 集簿记 +2F 但非行为回归。探针（双臂）实证：两 bin `w2.HTMLUnknownElement` 均 undefined（空 markup 第二窗接口面既有缺位）；本刀臂 error 事件同步可达（target=other），k111only 臂无事件（原页整页挂死根因）。F 集只读 `^Fail` 前缀对整页 Timeout 盲——单页核验须 `grep -E '^(Pass|Fail|Timeout|NotRun)'`。
- **−234：gethtml.html 截断抖动**（dTot=+234，本臂少截断），已知噪声。
- **+10 本刀真增益**：HTMLSelectElement +5（5F→5P）、Node-cloneNode +2、upgrading +1（20F/8P→19F/9P）、HTMLElement reactions +1、CustomElementRegistry +1。

### ΔPass 算术闭合

−449 = −225（k111 面）− 234（gethtml）＋ 10（本刀）＋ 0（upgrade-error 形态迁移）✓

census（s10k120 权威 82,257P 基）：82,535（117e 后）+10（wc F2P）→ **82,545P，距 DC-3 校准线 ≥94,093 余 11,548**。

## 四、引擎套

`cargo test -p zero-engine --lib`（守卫 4/8）：4483P/4F——`test_event_proto_methods_native_overlay_r138`/`test_treewalker_api_surface_r41`/`test_window_dialog_methods_r2979`/`test_style_proxy_invalid_value_rejected_t54` 全 HEAD 既有（前三 k117d2 证据在案；t54 经 stash A/B 定谳：`git stash` 三刀文件复跑同红，HEAD（含 k200）既有红，patch 备份 `/tmp/k117f-wip-backup.patch`，pop 后逐文件 md5 对账 OK；旧四红清单的 `wc_m1_ce_reactions_and_adopt` 已转绿）。

## 五、挂账

1. **刀111 wc 语料回归**（兄弟刀面）：property-reflection-idl-setters.html −225P（A/B bin 实证）；k111 自报 +1198P 为其自有语料口径，wc 电池口径为净负——待 k111 收账对账时并入。
2. 空 markup 第二窗（`create_window_in_test(t)` 无 script 形）接口构造器缺位（HTMLUnknownElement undefined 双 bin 恒）——跨 realm upgrade-error 页整页挂死的根因，与刀111 面同页纠缠，归因轮并案。
3. 旧挂账不变：parse 形 Output/Option/Anchor 4F、Document.html 12F、HEAD 3 红单测归因（r138/r41/r2979/t54）、stringifier 3F 接受红、insertAdjacentHTML 升级顺序 2F、cloneNode CE 升级 3F（本刀已修 2）、Table 13F、document.write counter 22F、CSSStyleDeclaration cssText 6F、DOMStringMap 2F、replaceChild 跨文档 adopted 1F。
