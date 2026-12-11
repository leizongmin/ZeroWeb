# shim 字节偏移翻转 plain-mock append 臂——对账修复须用偏移鲁棒的章门

**date**: 2026-12-11
**modules**: engine

## 问题描述

刀k289 接手 429 中断轮时发现：main（HEAD）上 `setHTMLUnsafe-runScripts.html` 两子测确定性 2F（「runScripts is ignored for parseHTMLUnsafe」append parser 产物 script 后 `window.did_run` 变 true）。归因时出现反常：把并行流 svgnav 提交（part03 +32 行注释级代码）revert 后 2F 消失；且在 pre-svgnav 基线上**任意追加 1 行 part03 注释**（`// pad1`）2F 复现——行为对 shim 字节偏移敏感，与代码逻辑无关。

## 根因分析

`Document.parseHTMLUnsafe`（part03）走 detached doc＋write 流，产物是 plain mock（无 `__zwSelector`/`__zwHandle`、无 s118 `__zwFragNoExec` 章）。把这种无身份对象 append 进 engine 容器时，shim 内存在两态分支：

- 态 A（静默不挂载）：JS 视图 parentNode 不变、isConnected false → prepare 连接门早退 → 脚本不执行。WPT 判据**因错误原因通过**（元素根本没插入）。
- 态 B（真挂载）：parentNode=container、isConnected true → prepare 连接门通过 → 无章拦截 → inline eval 执行。WPT 判据正确地红。

**哪一态生效由 shim 字节偏移决定**（机制未究——JS 逻辑逐字相同，唯字符串字节不同；非块边界、非行数阈值，1 行即翻）。svgnav 刀 +32 行恰把 main 从态 A 翻到态 B，暴露了 parseHTMLUnsafe 产物缺 already-started 章这个 spec 缺口（setHTMLUnsafe/positional 族均有 s118 章，唯 parseHTMLUnsafe 走 write 流无章）。

## 解决方案

在 spec 层修，不追偏移机制：`Document.parseHTMLUnsafe` 尾部经 `d.querySelectorAll('script')` 给全部产物 SCRIPT 盖 `__zwFragNoExec = true`（s18/part15 同章）。要点：

- **章读在对象本体**（`_zwScriptMaybeStartDynamic` 首门 `el.__zwFragNoExec`），plain mock 无 sel/handle 也拦得住；append 走哪一态都 Pass＝对偏移翻转免疫。
- **打章走 querySelectorAll 取视图**，不能走 `d.childNodes` 手递归——detached doc 的 childNodes 访问会重建 wrapper，章落在临时对象上丢失（探针 fe:false 定谳）；querySelectorAll 与消费方同一取视图，身份稳定。

## 避免方式

1. 全量腿 A/B 双臂必须**同谱系配对**：开工先 `git reflog` 查 pull --rebase 事件——base 二进制若建于 rebase 前（并行流代码并入），其对比结果混入他刀效应，P→F 不可归因本刀。
2. 涉及 plain mock（detached doc/DOMParser/工厂产物）append 的对账面，修复优先选「章门/身份键」这类**分支鲁棒**的 spec 机制，不依赖特定 append 臂的行为。
3. 遗留「看似 Pass」的子测可能建立在静默失败的插入上（态 A）；主 main 基线重建时这类隐藏错因会翻红，属修复而非回归。
