# VERDICT k403b — stream-html-with-trusted-types-adopt 18F 双缺陷闭合

刀号 k403b（wptfyi-dom 06 DOM 与 Shadow DOM · domparsing TT/stream 族；原编号 k403，
与対端 popovers 刀k403 撞号，2026-12-17 落库轮取 b 后缀消歧）。
作者席 2f0b70e1，2026-12-16。冻结 bin：A=`/tmp/k403-bin-a`（d6fdc83f，k400 WIP+fix、无 k403）、
B=`/tmp/k403-bin-b`（64fc142e，＋k403）。同轮 A/B 同树构建，delta 恰 k403 三文件。
落库：2026-12-17 cherry-pick 到 origin/main(3d4562ced) 组合态为 30f7a3ce3；
组合态复验 solo 目标页 24P/0F＋探针 7/7P（见 k403b-k400-landing-battery/VERDICT-k400.md
落库线节），电池判读以 landing 电池 domparsing/trusted-types 双腿为准。

## 目标与根因

目标页 `domparsing/stream-html-with-trusted-types-adopt.tentative.html`（A 臂 18F/6P）。
主文档 meta `require-trusted-types-for 'script'`＋passThrough policy（非 default 名，
`trustedTypes.defaultPolicy` 为 null）。两族循环：

- 循环 1（12 方法）：`iframe.contentWindow.Function("target","method",ts)` 构造
  `runInNonTT` 后调 `adoptedDiv[method]()`（帧文档创建 → 主文档 adopt）。
  safe 期望返 WritableStream；unsafe 期望 TypeError（接收者 node document＝主文档
  TT enforced＋无 default policy）。
- 循环 2（6 方法）：主帧直调 adopt 出帧文档的元素方法，全部期望返 WritableStream
  （接收者 node document＝无 TT 帧文档）。

双缺陷：

1. **Function 编译门 realm 判**（part14 `_zwTtCompileGate`）：enforced 按
   `_zwTtEnforced()` 全局（主文档）判，spec
   [EnsureCSPDoesNotBlockStringCompilation](https://w3c.github.io/trusted-types/dist/spec/#ensure-csp-does-not-block-string-compilation)
   按**构造器 realm 的 CSP container** 判——帧文档无 TT，12 次编译全被主文档
   enforcement 外溢阻断（`Failed to compile a string: This document requires a
   TrustedScript for compilation.`）＝循环 1 全 12F 根因。
2. **stream sink 门全局判**（part15 `_posStream` 步骤 2）：`enforcedS` 同样全局判，
   接收者已 adopt 出主文档时仍按主文档态抛 TypeError＝循环 2 全 6F 根因
   （探针 P6 同形）。

## 刀面（三文件，零宿主改动）

- **part14-trusted-sinks.js**：新增 `_zwTtEnforcedForDoc403(doc)`（判定序：44b 帧自有
  交付记录优先 → 主文档走既有全局路径恒等 → 其余文档 head meta 轻扫
  `require-trusted-types-for 'script'`，per-doc 指纹缓存、单次枚举同采指纹与扫描——
  workers OOM 教训：热路径禁重复 gETN）；新增编译窗 override
  `_zwTtDocEnfOverride403`＋`_zwTtWithDocEnforcement403(doc,fn)`（save/restore 抗默认
  政策重入）；gate enforced 行改 override 优先；§7 导出 `__zwTtEnforcedFor`／
  `__zwTtWithDocEnforcement`。
- **part05.js**（R302 BoundFunction 体 ~8916，与 k400 part05 hunks 11158–11315 不相交）：
  `Function.apply(null, args302)` 包 `__zwTtWithDocEnforcement(doc, …)` 窗——工厂闭包
  持有本帧 doc，**否决宿主 this 透传方案**（v8/quickjs 跳板 this=orig 无法携带域；
  R302 绑定构造器是跨 realm Function 唯一咽喉，闭包直取 doc 更短且两后端零改动）。
- **part15-positional.js**（`_posStream` 步骤 2）：`_docR403`＝ShadowRoot 走
  `host.ownerDocument`、其余走 `self.ownerDocument`；`enforcedS` 改
  `__zwTtEnforcedFor(_docR403)`，doc 缺席内部回落全局＝旧行为恒等。

## solo 判读（同轮冻结 bin）

探针 `sanitizer-api/zz-k403-probe.html`（7 独立 promise_test）：

| 案 | 基线 802b3dd3 | B 64fc142e | 语义 |
|----|--------------|-----------|------|
| P1 跨 realm plain Function | Fail（编译阻断） | **Pass** | 面 A 翻绿 |
| P2 跨 realm Function(createScript) | Pass | Pass | TT 实参直通恒等 |
| P3 主 realm Function(createScript) | Pass | Pass | 主文档路径恒等 |
| P4 adopted-into-TT safe stream | Pass | Pass | safe 路径恒等 |
| P5 adopted-into-TT unsafe 抛 TypeError | Pass | Pass | 主文档接收者恒等 |
| P6 adopted-into-nonTT unsafe 返 writer | Fail（全局门外溢） | **Pass** | 面 B 翻绿 |
| P7 ownerDocument adopt 双向 | Pass | Pass | 判定输入可靠性 |

探针断言 bug 记档：P1 首跑 Fail 为断言自身缺陷（probe() helper 对非 null 返回恒追加
`writer=` 后缀，编译成功后期望串失配）——修为前缀匹配（同 P2/P3 形）后 7/7。

目标页 solo：A 臂 6P/**18F**（`k403-solo-a-6P-18F.log`）→ B 臂 **24P/0F**
（`k403-solo-b-24P-0F.log`），Timeout 双臂 0。

## 电池段（A/B 链 dom＋domparsing＋trusted-types）

落库组合态电池（A=origin/main 3d4562ced 冻结 bin `cb8613b6`、B=组合态 bin
`9b8eb610`、B'=同 realm 回归修复 fix bin `1d7380cb`；判读件与三腿 log 见
k403b-k400-landing-battery/，全程数字见 VERDICT-k400.md 电池判读节）：

- **domparsing 腿**：B vs A +13P/−13F——GONE-F=18 全部为本刀目标页
  stream-html-with-trusted-types-adopt.tentative.html（循环 1 12 方法＋循环 2
  6 方法全子测翻绿）；NEW-F=5＝all-stream-methods-with-trusted-types-no-policy
  的 head/html 惰性文档接收者（`_zwTtEnforcedForDoc403` per-doc head meta 轻扫
  把 noBC 文档误判出域——语料契约 noBC 文档继承创建侧 settings object，
  enforcement 随创建 global）。B' 臂（part06 两工厂盖 `_zwDocSameRealm` 章＋
  门恒等比对分支）：**GONE-F=18 / NEW-F=0**，F 集＝B 减恰 5 条回归行、Timeout
  恒等＝回归完全闭合；目标页 solo 24P/0F 保持。
- **trusted-types 腿**：A/B/B' 三臂 2946P/26F/18T，F/T 多重集逐字节恒等
  （本刀三文件不触 tt corpus 面）。
- **sanitizer-api 腿**：zz-k403-probe P1/P6 2 行 GONE（探针在 A 臂预期 Fail＝
  编译门 realm 判＋stream 门 per-doc 判双面翻绿直证）、NEW-F=0；B' F 集与 B
  逐字节恒等（探针 solo 7/7P 保持）。

记档：无 k403b 时 A 臂上惰性文档页 5 子测恰因旧全局判「侥幸」通过——本刀
按 spec 修正判域后暴露，回归修复以显式 stamp 恢复契约而非回退全局判。

## 边界与挂账

- `_processOptions`（part15:151）全局 TT 门**不扩本刀**：目标页不传 options，
  vetting-free 豁免路径（无政策 createParserOptions 时仅「需审」字典抛）不触发；
  Unsafe＋需审字典＋帧接收者形态语义待独立刀。
- part15:991 `_ttHtml`（positional 写面）per-doc 化不扩本刀；part05 innerHTML sink
  （全局态）同病不扩。
- stream 族其余 ~89F（reentrancy/defer-async-script/positional/run-scripts-option/
  live-document 等）属独立机制族，待后续刀。
- 帧文档自持 TT meta（override=true 方向）无语料钉面；violation originalPolicy
  载体仍走主文档 `_zwTtParseCsp()`（不可达角落，FIXME 不扩）。
