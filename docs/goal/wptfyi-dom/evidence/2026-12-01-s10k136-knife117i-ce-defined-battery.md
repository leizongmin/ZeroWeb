# s10k136 · 刀117i 电池收账：:defined v3＋template htmlFor＋CE 保留名＋creation-marker 全链

- 刀体：commit `27ee20597`（push 前 pull --rebase 并入 origin 6 commit 含 `45bded0b5` r3281 :link 钉测现代化，rebase 重放后推远端为 `6cb5f2e4e`，树字节恒等）。
- 刀面：`crates/dom/src/query.rs`（PCEN 8 保留名排除）＋part03（:defined v2 表/深度窗＋creation-marker 回落四站＋连接面升级＋realm 表）＋part04（template htmlFor 反射＋:defined v3 臂）＋part05（iframe getCS 转发＋customElements realm 注册表）＋part06（createElement {is} 印记两处）。
- 终形 bin：`/tmp/k117i-arm.bin` md5 `ae61e1719472aedc92b1d39704ca650d`（chmod 500 冻结）；发射器 `/tmp/k117i-battery.sh` 内嵌 8 路 md5 断言（part01/01b/02/03/04/05/06＋bin），HEAD 断言 `27ee20597`。
- 引擎套：`cargo test -p zero-engine --lib` 4485P/4F（r138/t54/r41/r2979 全 HEAD 既有，兄弟 session transcript `4483 passed; 4 failed` 铁证）；`cargo test -p zero-dom --lib` 含 r3281 现代化后全绿；fmt 零 diff、clippy `-p zero-engine` 零告警；pre-commit-guard PASS。

## 五页验证链（k117i 终版）

| 页 | 锚 |
|---|---|
| zz-k117i-pseudo-probe（探针） | 17F＝设计残差恒等（gcs-color/matches-defined/matches-notdefined 各 1＋14 面） |
| pseudo-class-defined 语料 | 18F→15F（残 3＝gCS 通道阻塞面，挂账） |
| customized-builtins 链 | 14F 恒（c Dhabi 面独立刀） |
| cbie（customized built-in createElement） | 1F→**0F**（marker 全链回落达成） |
| reflect-html-for | 38F→**0F** |

## 电池 v1 REG=2 两案定谳与修复（bin 与 v2 同字节，判读域差异）

1. **registries/CustomElementRegistry-upgrade REG（:defined 误 true）**：v2 臂按「注册表存在」判定，页首 main registry 同名 `a-b` 定义＋元素绑 scoped registry 形误判 true。v3 语义改订：`:defined` ＝「custom element state defined」＝升级态追踪——升级凭据＝原型同一（`Object.getPrototypeOf(proxy) === entry.ctor.prototype`；`_ceRunCtorInner` 硬 `setPrototypeOf`，WeakMap 章对 wrapper 重建不稳）。scoped/per-realm 绑定元素只认本 registry（主表不可见）；显式 null registry 钉扎（`_ZW_CE_NULL_REG`）→ is 值存在即 false、reserved/非 PCEN 恒 true；无升级凭据 → false。
2. **throw-on-dynamic-markup-insertion-counter-reactions 整页 Timeout（9「FIXED」死亡伪影）**：k117i 连接面升级让 iframe face 的 ctor 真跑（k117h executed=false 页尚能完成 11F），暴露 shim 两侧缺失面——spec throw-on-dynamic-markup-insertion counter 未实现＋`document.open(URL)` 3-arg 导航未实现——subtest3 load_promise 永挂 → 整页 Timeout。修复＝连接面升级限主文档（`node.ownerDocument === globalThis.document` 门）：iframe face 的 ctor 触发由工厂创建块/attach 走查承载，越界触发规避；counter 与 3-arg open 挂账。

## 电池 v2 判读（12:26–12:52Z 九腿，guard per-proc-mem 4/total-mem 8，ref 无内存限）

| 腿 | k117h 锚 | k117i | 判读 |
|---|---|---|---|
| solo | 7F | F 集恒等 | cmp 级恒等 |
| domparsing | 118F | F 集恒等 | 恒等 |
| dom | 11F/3T | 8F/4T＋P +159 | 见下 |
| quirks | 35F | F 集恒等 | 恒等 |
| wc | 783F | **734F，FIXED=49/REG=0** | 见下 |
| domxpath | 1F | 恒等 | 恒等 |
| tt | 33F | 恒等 | 恒等 |
| san | 5F | 恒等 | 恒等 |
| reftest | 521/521＋204/204 | 恒等 | rc=0 |

**wc FIXED=49 分解（8 页，F 多重集 comm 逐行，探针页两侧对称剔除）**：reflect-html-for 38＋pseudo-class-defined 4＋reactions/Element 2＋upgrading 1＋scoped-registry-append 1＋form-associated/ElementInternals-validation 1＋builtin-coverage 1＋Document-createElement-customized-builtins 1。REG=0；判读工件复验：现跑日志剔除 zz 探针页后 FIXED 集**字节恒等**于冻结快照（734 行闭合，探针页 17F 设计残差单独在册）。

**ΔP 全对账（wc 腿 raw P 17753→17673＝−80）**：+49＝FIXED 双射（上列 8 页 P 增量恰 38+4+2+1×7，与 F 减量逐页相等）＋25＝zz-k117i 探针页 corpus 新增 Pass（其 17F 同为新增，不入 corpus 计）−154＝shadow-dom/declarative/gethtml.html 截断抖动（既有 P 噪声族，双腿同 T 标、F 集恒等）。`−ΔF(+49) ＝ ΔP_fix(+49)` 精确闭合。

**dom 腿**：F 8=8 恒等；P +159 恰 Range-mutations 双页（dataChange +113／replaceData +46）已知截断落位噪声族；T 3→4 唯一增量＝interface-objects.html 整页 Timeout——**wobble 定谳见下节**。

## dom/interface-objects.html 整页 Timeout＝既有 wobble 非 REG（三重定谳）

1. **页内全量结果在案**：双腿该页子测行 23 Pass **逐行恒等**；k117i 仅多一行页级 `Timeout dom/interface-objects.html`，死亡消息 `testharness completion callback was not called (…state={"loaded":false,"pending":0,"phase":3,"tests":23}, test_wait=false)`——runner 超时路径把已收 partial results 与页级 Timeout 合并打印（testharness.rs:10688），零结果丢失。
2. **机制**：vendored testharness.js `phases`＝HAVE_RESULTS:3／COMPLETE:4；死态＝23 测全部完成（pending 0）但窗口 `load` 事件未派发 → `test_environment.all_loaded` 恒 false → `complete()` 不跑 → phase 卡 HAVE_RESULTS；runner 终态判据全部要求 phase 4 → 探针空转到案超时。同 bin solo（页过滤双腿 A/B）均 23 行完成＝**非确定性页面生命周期竞态，非刀面语义**。
3. **历史基线**：逐日志 tally 全部 /tmp 历史腿——同字节签名（`loaded:false,pending:0,phase:3,tests:23`）共 **8 例**：s10k97／s10k99（11-29）／k91-v3／k105b2（11-30）／k110B／k117e2／k117f9（12-01，均早于本刀 bin 存在）／k117i（12-01），约 60 腿基线率 ~13%。归因：既有环境 wobble，T=1 型，非本刀回归。

挂账（runner 域独立刀候选，本刀不动）：runner 对「phase 3＋pending 0＋tests==results＋load 未达」补终态臂可消此 wobble 的 60s 案超时空转（现探针 complete 门 ③ `st.phase===3` 系 HAVE_RESULTS 误配终态号，恒真但 runner 侧不采信，仅多余轮询）；window-load-miss 真根因在 shim 导航/生命周期派发域。

## census

s10k135 权威 **82,786P** ＋49（wc F2P 净翻面，FIXED 双射逐页相等）→ **82,835P，距 DC-3 校准线 ≥94,093 余 11,258**（k111 `2f969bef0` +1198P 腿口径仍未并入待其收账）。

## 挂账

- :defined gCS 通道（pseudo-class-defined 残 15F，含 customized/svg ns/iframe createElement{is} 14 面＋probe 设计残差同源）＝per-element state flag IPC 域独立刀。
- throw-on-dynamic counter＋`document.open(URL)` 3-arg 导航（主文档门规避中）。
- iframe plain-world getComputedStyle；iframe realm 升级路由（instanceof-cls）。
- runner interface-objects wobble 终态补形（上文）；k111 +1198P census 并账；DC-3 ≥94,093 全量对账验收。
- 构建续作：cbie customized-builtins Dhabi 面 14F 独立刀候选。
