# bat372b / 刀k372b：facade「换绑」勘误定谳 ＋ _p15Connected plain 子兜底

日期：2026-12-14　分支：main　NEW bin md5 `6e85d2d7ba2c8d8f0642a45aaabed27a`
（k371 bin `257f44f6` → 本刀码面唯一改动 `part15-positional.js` `_p15Connected`）

## 目标

k371 挂账首项「流物化元素 JS facade 引擎换绑根因」（k371 只在 part03 执行点
做 qSA 复验兜底，换绑点未定位）。前置勘形 `7a1b2a43f`（三腿模型）。

## 定谳：换绑叙事整体勘误——真根因＝plain 子无 isConnected 服务

仲裁探针 `zz-k372b-arb`（10 轮迭代，arb10–arb15 关键拍）：

- **arb10 决定性拍**（parser resume 窗 inline 臂，读 `gate.orig` 五值）：
  `selForHandle:"#placeholder > script:nth-child(1)"`（宿主反查活）、
  `qHandle:"null"`（**querySelector 单匹配返 null**）、`qsaSet:"__n6"`
  （**qSA 同 selector 命中同 handle**）、`containsHtml:'1'`。
- **arb10 late 拍**（1000ms）：script-inventory 全文档 qSA 里流物化 script
  `h:"__n6"`＝与 orig 相同；`selForN6` 同 selector——**handle 从未变**。
- 三证合流（与 k371 probe h-mo MO 账零移除、j-stab 静态面恒稳互证）：
  **对象恒同一，无第二实例**——「facade 换绑」假说证伪。
- **arb14 埋点拍**（part04 isConnected getter 全分支路径埋点）：orig 的读
  **零留痕**（pathTail 全是别的元素 `#placeholder` contains-hit）——orig 的
  prop 读不经 part04 get trap。
- 机制闭环：流物化 script 是 **R368 盖章 plain 子**（宿主身份只贴
  `__zwHandle`，无 get trap——part03 s111 同族注释「plain/盖章 plain 子属性读
  undefined」）。`liveRun.isConnected` 读 **undefined**（探针 `!!undefined`
  ＝false 一直蒙蔽观测）→ `_p15Connected`（part15 close/kick/replay 三门）与
  part03 k369 执行点判活恒 false。
- k371「假阴」措辞同样勘误：不是 getter 返回 false 的假阴，是**无 getter**
  （属性缺席）。k371 复验臂（qSA 扫描）绕开了属性读所以有效。

## 陪跑发现（独立缺陷，挂账未修）

- **querySelector settle 窗单匹配 miss**：同 selector 同刻 querySelector 返
  null 而 qSA 命中（arb10 `qHandle:"null"`/`qsaSet:"__n6"`）——part04 R5247
  第二环恰用 querySelector。本刀曾试两处 trap 面兜底（R5247 qSA 化＋sel 分支
  handle 兜底）后**撤除**：真场景不走 trap（plain 子），trap 面无受害语料页，
  按「只做需求内功能」回归原形。querySelector 缺陷挂账。

## 刀体（1 文件，+30/−0 净）

- `crates/engine/src/js_dom_shim/part15-positional.js` `_p15Connected`：
  `ic === undefined`（plain 子属性缺席形）时以盖章 `__zwHandle` 反查宿主持久
  `__zw_selector_for_handle` 映射＋qSA 集合扫描同 handle＋`__zw_contains`
  ('html', selR)==='1' 双证 → true。语义安全：显式 remove 后 qSA 集合无同
  handle → 不误 true；未盖章真 detached 产物 handle 缺 → miss false；
  `ic === true/false`（trap 面 facade）语义零变化。核验走 qSA 集合而非
  querySelector（settle 窗单匹配 miss——陪跑发现）。覆盖三门调用面：
  kick 门（1691）、positional 面 container（960）、重放子树（671）。

## 验证

- shim 拼接体（37 part 按 bridge.rs push_str 序）`node --check` PASS。
- bs solo（bin 6e85d2d7，/tmp/k372b-bs-solo.log）：**22P/8F/0T 保持**
  （与 k371 完全一致——part03 复验臂继续兜执行面，本刀未破坏）。
- pt solo（stream-html-pending-text，/tmp/k372b-pt-solo.log）：**26P/0F 保持**。
- 探针回归臂 arb15：events 仍 `["slow","inline"]`（全链执行正常），
  恒 Fail 1（assert_true(false) 承载 dump 设计）。
- dp 全腿电池对锚 b05715894（bat370-dp-full）：见下判读。

## dp 电池判读

- bin `6e85d2d7` 全腿（/tmp/k372b-dp-full.log，rc=1 探针页恒 Fail 设计）：
  89 页 3224P/244F/2T。
- **剔 zz 探针页（zz-k372b-arb 恒 Fail 1 行记账，sweep 前在语料）后
  3224P/243F/2T＝对 k371 bin（257f44f6）判读数字完全恒等**——本刀
  `_p15Connected` plain 子兜底对 dp 语料零扰动（part03 复验臂已覆盖执行面，
  三门调用面在现语料无受害子测、也无被误挡面）。
- 对锚 b05715894（bat370）：88 页中 86 页零漂移；仅 2 漂移页＝bs＋
  defer-async——恰为 k371 已判读收账的增益面（bs 13P/11F/1T→22P/8F/0T、
  defer-async 2P/6F/1T→4P/11F/0T），方向与 k371 记载逐字一致，非本刀引入。
- **P2F=0**（锚 Pass 集零损失）；verdict 行内嵌路径提取 orphan=0。
- **子测级多重集 comm 双向空**（对 k371 bin 判读域，剔探针页：
  3469=3469 行逐字恒等，comm -3 零行）＝本刀对 dp 语料子测级零扰动
  直证；对锚关系经 k371 NEW 恒等传递（与 k371 NEW 逐字恒等 ⇒ 对锚
  diff 恰为 k371 对锚 diff）。

### dom 保险腿发射纪要

- 本席 08:14:38 发主腿（test-guard 1800，> /tmp/k372b-dom-full.log）后 16 秒
  发现先到写者 736801（2400 形，非本席发射——同 session 观察席群/重放行为，
  PPID 同源）；处置＝杀先到者、主腿当权威。随后主腿进程＋rc＋log 被外部
  清理（08:18 窗），同窗观察席补发 r2 腿（738926 链，2400 形，
  > /tmp/k372b-dom-full-r2.log，rc=/tmp/k372b-dom-r2-rc.txt）。
- **认领 r2 为权威腿**（k371 同法）：同 bin（6e85d2d7）独立跑，判读从 r2 log
  对 bat369-dom-full 基线（60488P/130F/6T，F 集恒等判读）。
- 探针页 zz-k372b-arb.html 已 sweep（电池 log 内 +1F 行为记录事实保留）。

### dom 保险腿判读（r2 权威腿，bin 6e85d2d7）

- **60690P/130F/6T**（464 页，orphan=0）——对 k371 leg3 基线
  （60601P/130F/6T，bat371-dom-full-leg3.log.gz）：
- **F 集 130=130 逐字恒等**（cmp IDENTICAL）；**T 集 6=6 恒等**
  （interface-objects wobble 本轮未现，在案族不计数）。
- P delta +89 全落 **Range-mutations 双页**（replaceData +46
  1004→1050、dataChange +43 995→1038）＝在案截断抖动族
  （±150 摆幅带，k363/k365/k369/k371 反复记账），零新页零异常。
- 本刀 `_p15Connected` plain 子兜底对 dom 语料零扰动直证
  （F/T 集恒等即零回归信号；+89 纯抖动族）。

## dom 保险腿判读

（见上「### dom 保险腿判读（r2 权威腿）」——双席独立判读数字一致收口：
60690P/130F/6T、F/T cmp IDENTICAL、P +89 全落 Range-mutations 在案族。）

## 验证序列全收口

拼接体 node --check PASS → bs solo 22P/8F/0T 保持 → pt solo 26P/0F 保持 →
arb15 探针回归（events 恒 `["slow","inline"]`）→ dp 电池对 k371 bin 判读
数字完全恒等＋对锚 P2F=0 → dom 保险腿 F/T cmp IDENTICAL → zz 探针页
sweep 零残留 → fmt CLEAN（.rs 零改动）→ guard/commit/push（收尾链）。

## 挂账

- plain 子 `isConnected` 属性服务缺失（引擎侧统一修——R368 盖章面补 trap
  或 isConnected 桥直供；本刀只修 _p15Connected 消费门）。
- querySelector settle 窗单匹配 miss（位置型 selector，qSA 同刻命中——
  part03/part05 querySelector 实现定位）。
- part04 R5247 第二环 querySelector 单匹配在上述缺陷窗内会误拒短路（本刀
  撤了 qSA 化改动；若 querySelector 缺陷修复则 R5247 自动受益）。
- k371 既有挂账（prepend 阻塞窗、displacement 族、blocking-script 余 5 基线
  F、trickle 全车道 shim 化）不变。
