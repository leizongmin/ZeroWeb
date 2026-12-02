# s10k132 · 刀117e 收编判读：CE reaction 面（R98 路由让位＋ChildNode 连接派发＋classList CEReactions/R122 序）

- 日期：2026-12-01（UTC）
- 刀体提交：`4377f0122`（rebase 后推送号 `844c289b0`，顶 `fde5420b6`）
- 判读 bin：`/tmp/k117e2-arm.bin` md5 `86257815c5628ef07587d8c358c344b3`（release，终版字节）
- 判读基线：k117d2 九腿 F 集（`/tmp/j3e/base-*.s`）；判读脚本 `/tmp/k117e-judge.sh`（comm 改用 post2-*.s）

## 刀面（7 文件 +257/−4）

1. **R98 路由让位**（part16-idl-proto.js / part16-interface-proto.js）：刀80/89-B 路由 setter 打 `__zwK80Route` 标；part04 R98 set trap 原型链走查见标让位（`break` 落回 shim 反射臂）。CE 元素 id/className/slot/title/textContent/nodeValue 反射写不再被路由 setter 劫持（此前：委托回环落 own 槽、属性不落、MO record 缺、attributeChanged 零派发）。
2. **ChildNode handle 父臂连接派发**（part04）：before/after/replaceWith 的 `_mo_notify` 后补 `_ceParentConnected(null, handle)` ＋ `_ceApplyConn`（spec 阶段序：先 connected 后 disconnected）。
3. **translate/draggable/spellcheck handle 路径 moAttr**（part05）：733 行臂 if/else 补 handle 分支置 moAttr。
4. **classList CEReactions ＋ R122 序**（part03）：write 装 `_ce_dispatchAttrChange`（force 形，R46 同值仍写）；**R122 实例层同步移到派发前**——attributeChangedCallback 内 `getAttributeNS` 实例层优先读（part04:5516-5529），后置同步使 setAttribute 先行 fixture 的 record.actualValue 记 stale 旧值（6F 根因）。
5. 钉测 `part205_k117e_reflection_reaction_pins.rs` ×4（R98 让位/全局布尔 handle/classList 派发/ChildNode 连接），注册于 js_dom_bridge_tests.rs。

## 九腿电池（vs k117d2）

| leg | baseF | postF | FIXED | REG |
|---|---|---|---|---|
| solo | 7 | 7 | 0 | 0 |
| domparsing | 117 | 117 | 0 | 0 |
| dom | 8 | 8 | 0 | 0 |
| quirks | 35 | 35 | 0 | 0 |
| **wc** | **817** | **795** | **22** | **0** |
| domxpath | 0 | 0 | 0 | 0 |
| tt | 15 | 15 | 0 | 0 |
| san | 5 | 5 | 0 | 0 |
| reftest | rc=0 | rc=0 | — | — |

FIXED=22 明细（按机制）：R98 让位 Element id/className/slot ×2=6＋HTMLElement translate/spellcheck ×2=4；moAttr handle 路径并入 translate/spellcheck 面；ChildNode before/after/replaceWith connected ×3；DOMTokenList add/remove/remove-multiple/remove-nonexistent/toggle ×2/replace ×9（含 R122 序翻 6）。

ΔP 判读：postPass − basePass = +424＝gethtml.html +402（巨页截断抖动，Pass 多重集 comm 定位，已知 P 噪声非刀增益）＋真翻面 +22。REMOVED（Pass）0 行，ΔP_corpus = −ΔF_corpus 闭合。

## R122 序归因链（本轮方法论记录）

- R1 电池（bin 8c87045b…）16 FIXED 后残红 6F（DOMTokenList setAttribute 先行 fixture）静态读三轮假设全部与行为矛盾——转行为探针。
- 探针 1（zz-probe-clstale，同 fixture 无中间 takeLog）：值全对 → 与电池失败矛盾。
- solo 真实页提取消息：6 面 `expected "X" but got "原值"` 形＋3 面 stringifier `got []`（readonly 接受红）。
- clone 探针（verbatim t1/t2/t3 序＋record 全字段 dump）：`new=hello world ✓`、`attr=hello world ✓`、**`actual=hello ✗`**——失败面是 `assert_attribute_log_entry` 的 **actualValue** 检查（helpers `create_attribute_changed_callback_log` 回调时现读 `getAttributeNS`），消息形与 newValue 检查相同误导归因。
- 根因＝write 内 dispatch（回调）跑在 R122 实例层同步之前；修＝同步移前。R2 电池 DOMTokenList 9F→3F（残 3＝stringifier readonly 接受红，与 dom/nodes Element-classlist assignToClassList 互斥既有接受面）。

## 引擎套与门禁

- `cargo test -p zero-engine --lib`（test-guard compile-first --per-proc-mem 4 --total-mem 8）：**4484 passed / 3 failed**，恰为挂账三红（r138/r41/r2979），零新红。
- `cargo fmt --all -- --check` 绿；`cargo clippy -p zero-engine --all-targets -- -D warnings` 零告警。
- lei-pre-commit-guard：PASS（7 文件 257 新增行，0 安全发现 0 文件提醒）。
- wc_m1_ce_reactions_and_adopt 原第 4 红顺带修复（R1 时观测）。

## census

82,513（k117d2 后）＋22 → **82,535P，距 DC-3 校准线 ≥94,093 余 11,558**。

## 运维教训（防重蹈）

- `chmod 400` 剥执行位致 SOLO_EXIT=127 两犯；bin 冻结权限固定 500，发射链内嵌 `test -x` 断言。二犯同型错误即停线改造已执行。
- debug profile bin 986MB vs release 132MB——电池 bin 必须 release profile（debug 慢 ~10× 撞腿时限风险）；target/release/zero-wpt-runner 与历史电池 bin 体积/md5 序列闭合（8c87045b…＝pre-fix release）。
- `cargo test -p zero-engine`（全 target）链接峰值 19→26GB 连续触守卫；先例 `--lib`（s10k27/s10k28）在 4/8 阈值存活——引擎套回归一律 `--lib`。
- 探针页（zz-probe-clstale/zz-probe-clone）判读后已删，不入语料。

## 残面清单（wc 795F，下刀候选）

- B 家族子变异 connected/disconnected：Select 5＋Options 5＋Output 2＋Option 1＋Title 1＋Anchor 1＋HTMLElement innerText 1＋Document 部分＋Table 部分 ≈16F
- insertAdjacentHTML 升级顺序 2F（升级须先于连接派发）
- cloneNode CE 升级反应 3F
- Document importNode/adoptNode/execCommand 4F
- Table 13F（表 API 缺陷混合）
- document.write/throw-on-dynamic-markup-insertion-counter 22F（解析域独立刀）
- CSSStyleDeclaration cssText 尾分号 2F＋其余 4F
- CE textContent 落子既有缺口（刀80 Hijack 时代即坏）
- DOMStringMap 同值 force 1F、with-exceptions 异常后反应排空 1F、Node replaceChild 跨文档 adopted 1F
