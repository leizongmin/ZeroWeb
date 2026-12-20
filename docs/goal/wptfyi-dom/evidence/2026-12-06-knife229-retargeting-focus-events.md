# 刀 k229：retargeting-focus-events 三域失焦/获焦面对齐

- 日期：2026-12-06（knife 继承自已故兄弟轮 Round B 候选①）
- 语料：`shadow-dom/untriaged/events/retargeting-focus-events/`（test-001/002/003）
- 目标红键 5：test-001 T01/T02/T05/T06 ＋ test-002 A_05_03_02_T01
- 结果：语料 solo 全绿（test-001 6/6、test-002、test-003）；钉面零漂移；电池双轮判读见文末

## 根因谱：三个世界 × attachShadow 三产物

k229 前的误判是把语料页面当成单一执行域。探针 `zz-k229-d`（域拓扑取证，已删）
用 chainNames/marks/srcHead 三 dump器对 host/SR/child/body 逐节点定谳，发现同页
并存三个域，各自 attachShadow 产物事件面不同：

| 域 | 产物来源 | 元素原型链 | attachShadow 产物事件面 |
|---|---|---|---|
| trap/proxy | 主文档既有节点 | 带 `__zwHandle`/`__zwSelector` 标记 | part04 R148 funnel（既有） |
| M-world | innerHTML 解析（`_zwMEl`） | plain Node 链＋`__zwIsMEl` | part03 R194b 轻量 SR（自带 addEventListener→`_zwEvLs`） |
| factory | iframe 文档 `createElement` | HTMLDivElement>…>Node 真链、无标记 | part05 R179 SR——**无事件面**（层-1 缺陷） |

retargeting-focus-events 语料全部经 `createTestMediaPlayer`/`newRenderedHTMLDocument`
在 **iframe 文档**里构造（`d.createElement`）＝factory 域。三个红键机制：

1. **test-001 4 键（T01/T02/T05/T06）**：页面对 ShadowRoot（R179 产物）注册
   legacy alias 监听。工厂 SR 无自有 addEventListener/removeEventListener，沿
   `ShadowRoot.prototype > DocumentFragment > Node > EventTarget` 解析到
   part05:25982 泛型臂，无守卫读 `this._et_listeners[key]` → TypeError 抛出，
   页面 setup 段即死，整 async_test 判 Fail。T03/T04 因不依赖 SR 注册而幸存。
2. **test-002（blur@volume-slider）**：工厂元素 `focus` 是 B1 切片 2 的 no-op 桩
   （`focus: function () {}`）＝零焦点转移零事件。即使注册面修好，失焦序列也不存在。
3. **test-002 的旧主相位缺口**：`part03:30810 _zwMElFocus` 只处理 proxy 旧主
   （`_activeElKey` 通路），MEl→MEl 迁移（outside-control.focus() 抢走
   volume-slider 焦点，slider 为解析节点）零失焦派发＝slider 的 blur 监听恒
   not invoked。

## 修复面（3 编辑，88 行）

### Edit A — part03 `_zwMElFocus` 补 MEl→MEl 旧主 blur 相位

`globalThis._zwMElFocused` 旧主为解析节点且非新主时：先清所有权再经旧主自身
`dispatchEvent`（`_zwMElDispatchEvent` target 站）派发 `blur(bubbles:false)`。
序同 proxy 臂：blur 先于失焦相位其余事件（uievents-compat 6b）；派发前清所有权
（HTML focusing steps——旧 blur 监听内读 activeElement 走 body 回落）。

### Edit B — part05 工厂元素 focus 真面

替换 no-op 桩：already-focused no-op 检查；`_k229Mk(type,bubbles,rt)` 事件构造
（`_makeEvent` 降级 `new Event`，置 `relatedTarget`）；`_k229Disp(node,ev)` 分派
（plain 链节点走 `_zwMElDispatchEvent.call`，`__zwHandle`/`__zwSelector` 标记节点
走 `node.dispatchEvent`）。失焦相位：清 `_zwMElFocused` → blur(false,rt=新) →
focusout(true,rt=新) → DOMFocusOut(true,rt=新) 于旧主；获焦相位：置
`_zwMElFocused` → focus(false,rt=旧) → focusin(true,rt=旧) → DOMFocusIn(true,rt=旧)
于新主。blur() 保持 no-op 桩（语料未涉，避免扩面）。

派发经 `_zwMElDispatchEvent` 共享臂＝R167 retargeting 机器复用：shadow 站序列、
slot 绕行、同树止步（chain-build break `_s8RelAtHost === _s8HostN`）、轻 target
walk-back（`_s8AdjRoot` null → `_s8Sii=true` 不重指）。六种语料形状
（T01/T02 跨树重指、T03/T04 同树止步、T05/T06 分布节点不重指）全部落在既有
机器覆盖内，本刀零 dispatcher 改动。

### Edit C — part05 工厂 attachShadow 产物 SR 注册面

在 k176 注册点后逐字镜像 part03 R194b 的 `shadow.addEventListener`/
`removeEventListener`（写 `this._zwEvLs[type]` 数组表，capture/once 解析同形）。
R179 产物从 EventTarget 泛型链断开，注册不再落到 `_et_listeners` 死表。

### 收窄理由（未采纳的更大刀面）

曾考虑给工厂元素补自有 addEventListener/dispatchEvent（注册从死全局表翻到
活节点表）——blast radius 全电池级，否决。本刀只补 SR 注册面＋focus 相位经
共享派发臂，工厂元素注册面维持原状（test-001 对元素注册走 k176 shell 全局表，
既有页绿不受扰）。

## 验证

### 语料 solo（bin cef185675，rebase 前基座 31af16728）

- test-001：6/6 Pass（T01–T06；T03/T04 保持绿且非空洞绿——SR 注册面修好后
  其断言体真正执行）
- test-002：Pass（A_05_03_02_T01 blur@volume-slider）
- test-003：Pass（保持绿，focus@volume-slider 面未受扰）

拼接体 `/tmp/k229-concat.js` `node --check` rc=0；特征串 grep 断言
（`_k229OldM`×5、`_k229Mk`×7、`_k229Disp`×7、`DOMFocusOut`×3）全数入 bin。

### 探针（已删，zz-glob=0）

- `zz-k229-d`（域拓扑）：HOST 原型链＝k176 shell、INP1 focus=no-op、
  S.reg=THROW、KHITS s=["t=kslider"] body=["t=khost"]——共享臂端到端 retargeting
  实证（s 站见原始 target、body 站见 host 重指）。
- `zz-k229-a`（6 子测行为学）：t5 改建 test-002 真实 MEl 形状后 Pass（blur@
  slider 经 Edit A 臂）；t3 Pass。t1/t2/t4/t6 空数组＝探针设计伪影——建在
  主文档代理域（`document.createElement` 主文档产物≠iframe 工厂域），与语料
  iframe 域形状不同构；语料页自身（同构形状）已 6/6 绿，探针域判别任务完成即删。

### 钉面零漂移（solo）

| 钉面 | solo 结果 |
|---|---|
| label-delegatesFocus | 2P/0F |
| disabled-delegatesFocus | 1P/0F |
| ElementInternals-reportValidity-delegatesFocus | 1P/0F |
| form-disabled-callback | 10P/0F |
| ElementInternals-setFormValue | 55P/0F（solo 语境；电池语境 57P＝页预算截断差，Fail 集恒等为准） |
| Node-appendChild / insertBefore / replaceChild | 11P / 40P / 29P，0F |
| ParentNode-append / prepend | 25P / 22P，0F |

focus-within-shadow.html 双语料族均空集（skip 规则滤净，非电池 267 键锚内键，
不属本刀门面），跳过。

### rebase 后复证

刀体 commit 12323be11 重放到 f73842f9e（来件 k213 runner 命中环＋k320
animation revert 关键字，与本刀 part03/part05 零重叠）。rebuild（bin
6ddebf7c，`-p` 形）后特征串 grep -a 断言全嵌入＋语料三页 solo 全绿复证。

## 电池双轮判读

### bin 形状漂移与门拦截

发射器逐轮 md5 内嵌断言在 round 2 拦截到 bin 漂移：launcher 断言的
6ddebf7c 是显式 `cargo build -p zero-wpt-runner --bin`（`-p` 形，包级
feature 解析）产物，而电池 make 目标走 `cargo build --release --bin
zero-wpt-runner`（无 `-p`，workspace 统一解析）——s1 起跑时 make 重链出
f17ad99a 形后才执行页面。k228 锚经同一 make 通道生成＝make 形是权威域，
s1 数据有效（语料行为在两形 bin 上 solo 全绿同值）。round 2 重发射
（/tmp/k229r2-battery-launch.sh）改断言现盘 make 形 f17ad99a，与 s1 同域。

### s1 判读（14:33:19Z→14:43:18Z，~10 min）

- 计数：**P=17,952 F=251 T=10，ft 键 261**（make rc=1＝Fail 存在常态留痕）
- 对 k228-s1 锚 comm：**GONE=6 / NEWIN=0**，算术闭合 267−6+0=261、
  F 257−6=251、T 10→10 恒等
- GONE(knife)=5 恰中：test-001 T01/T02/T05/T06＋test-002 A_05_03_02_T01
- **GONE(bonus)=1**：`retargeting-relatedtarget/test-001 :: A_05_02_01_T1`
  ——姐妹语料（05_02 related-target 章）同被工厂 SR 注册面＋focus 相位
  翻绿，非直接目标键、零成本增益
- ΔP=+204：翻绿页跑满全程后子测行完整打印（页预算截断落位）＋relatedtarget
  页增益，F 集零差约束下无伪装刀增益面
- 上游 k213/k320 增益键不在本族 267 键锚内（html/css 族），本电池 comm
  零牵涉

### s2 判读与严格双轮闭合（14:44:50Z→14:54:49Z，~10 min）

- 计数：**P=17,190 F=251 T=10，ft 键 261**（EXIT=0）
- 对 k228-s2 锚 comm：**GONE=6 / NEWIN=0**——六键与 s1 GONE 集逐字节恒等
- **s1↔s2 ft 集恒等：diff=0 行**（严格双轮闭合；P 浮动 17,952→17,190＝
  −762 属页预算截断噪声，k228 双轮 −587 同形零键差，F/T comm 恒等为准）
- 判读工件：/tmp/k229-s{1,2}-ft-sorted.txt（261 键）、gone/newin 四件、
  双 launcher 与四日志留 /tmp

### census

GONE 6 键＝6 子测翻绿（test-001 4＋test-002 1＋relatedtarget 1），按控制面
键数记账惯例：**92,538 + 6 → 92,544，距 DC-3 校准线 ≥94,093＝1,549**。
（ΔP=+204/−762 为截断噪声不入账，与 刀51 键数记账、刀②b 子测记账同口径。）
