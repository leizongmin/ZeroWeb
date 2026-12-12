# 刀k362b · ElementInternals ARIA 反射纯反射化——accessibility-values 48F 全收＋engine lib r2807 期望联动判读（2026-12-13）

- 刀面：`custom-elements/ElementInternals-accessibility-values.html` **1P/48F → 49P/0F（battery 48F→48P，newF=0）**。电池三腿：wc **21983P/299F/10T**（base 21938/343/10）、englib **4640P/40F**＝39F 家基底逐名恒等＋r2807 独苗（期望联动 rerun 后 **4640P/39F 家基底恢复**）、tt **2963P/19F/16T 逐位恒等**（七连轮谱承）。[判读蓝图](2026-12-13-k362b-aria-pure-reflection.md)；solo 与 triarm 工件存档 `evidence/k362b-solos/`。
- 刀体：`part04.js` +27/−50 四臂＋`part06.rs` r2807 期望联动（`''`→`null`）＝**同一逻辑收口**（commit `645931c18`，rebase 并入 990995291 xhr＋206f11a41 range-shard 后组合态 solo 复验 49P/0F）。
- 会话谱系：本刀原号 k362 与并行席撞号（双席纪律取 b 后缀消歧）；主 clone 存在 twin 未提交 WIP（`js_dom_bridge.rs` innerHTML 替换臂）会污染 include_str! 拼接域，故全程在独立 worktree `knife-k362b`（branch @ `eebd96ca7`，新 target、语料 rsync 镜像 510M、v8 archive 软链三前置）执行。session 三度重启，电池链（bash 孤儿进程）全程存活未断，未重发射。

## 1. 根因

三簇失败（role/enum/plain 缺省值＋invalid 处理）共同根因＝R5009 片 e 把 **computed semantics**（invalid keyword 归一、缺省值回落、keyword canonical 化）误植入 **IDL getter 面**。WAI-ARIA 1.3 ED（<https://w3c.github.io/aria/>）定谳纯反射模型：

- §6.3.2：「Default values from the ARIA values tables MUST NOT reflect to IDL」「a missing ARIA attribute will return null」「ARIA attributes are not validated on get」——invalid 值逐字透传（Examples 26/27）。
- §6.3.4：set `null` → `removeAttribute`。
- §10.1：复数 7 成员 `FrozenArray<Element>?`、`ariaActiveDescendantElement` `Element?`。

setter 两侧早已正确（part05 enum setter 逐字、part04 role setter 逐字 String），修复全部落在 part04 getter 侧；ElementInternals 委托链（part03 `_zwInstallInternalsAria117` → `host[name]` 访问器）不动即受益。

## 2. 刀体

`part04.js` 四臂（27+/50−）：

1. **role getter**：missing → `return null`（原 `|| ''`），present 逐字回读。
2. **enum getter 整臂替换**：missing → `return null`；present → 属性值逐字返回。删 `_p5arDef` 表、`toLowerCase`、keyword canonical 化、invalid/descendant 缺省回落、`_zwAriaExplicit` set-then-remove 舞蹈全部。
3. **复数 freeze**：`Object.freeze(_aeList.slice())`（§10.1 `FrozenArray<Element>?`）；identity 缓存 `_zwAriaElCache` 不变（命中返回同一冻结数组）。
4. **plain `_ariaName` 臂**：missing → `return null`，present 逐字。

`part06.rs` `test_element_aria_r2807`：缺省期望 `''`→`null`（2 断言 role/ariaLabel，注释引 §6.3.2＋R5009 退役）——刀语义的测试期望联动，与刀体同一提交。setter 侧 `_zwAriaExplicit` 写点成无害残留不强删。

拼接体：34 parts 全量拼接 `node --check` 通过；刀后 **13,269,414 字节**＝基线 13,270,211 − 797（恰净删字节）；rebase 后组合拼接体 13,278,741 字节 `node --check` 通过（并入 xhr/range-shard 两刀 part01 增量）。

## 3. 判读

### solo A/B

- BASE 臂（k361 锚 bin `064a2216`）：1P/48F＝电池名册逐数一致（锚定语料同一性）。
- NEW 臂（bin `2532221c`）：**49P/0F**。日志 `evidence/k362b-solos/solo-k362b-{BASE,NEW}.log`。

### wc 腿（bin `2532221c` @ `eebd96ca7`＋刀，23:47 发射）

- 计数 21983P/299F/10T vs base 21938/343/10（k361 账面 `/tmp/k361-work/wc-NEW.log`）。
- **+48P/−48F 目标页全收**：`accessibility-values` 48 子测翻绿（BASE 已有 1P 恒等）＝solo 预测复证。
- NEWIN 另有 `zz-k362-probe.html` 4F/1P＝并行席设计恒 F 探针页，剔除记账不重跑（非本刀回归）。
- GONE 另有 `property-reflection-idl-setters.html` 4 子测（form.anchorElement/ariaOwnsElements/commandForElement/popoverTargetElement）静默截断＝页预算抖动，见 triarm 定谳，非本刀回归。
- 名册总账 Δ+1 行＝probe 5 行新增 − wobble 4 行截断，对账闭合。

### wobble 页 triarm 定谳（`evidence/k362b-solos/idlsetters-wobble-triarm-k362b.txt`）

2700 子测海量贴预算页，三臂：NEW bin 两轮分裂（2700 全绿 vs 2686+T1 unreported）、**BASE 臂同形状（2667+T1）**→页自身预算抖动、bin 无因果力，4 子测截断完全豁免本刀。

### englib 腿（保险腿，冷编译）

- 刀字节直跑 **4640P/40F**：39F 家基底逐名恒等（normalized roster comm 只有 `test_element_aria_r2807` 独苗 only-in-k362b，only-in-k361 空）——新红即刀语义联动的 legacy 期望（缺省断言 `''`），无引擎侧意外面。
- part06.rs 期望修复后 rerun **4640P/39F 家基底恢复**（r2807 翻绿），独立两套 rerun 同数。
- D 实例 wc repeat 腿（交叉火力复盘时仍在飞，事后确认完成）：**21970P/299F/11T——对 battery 除 idlsetters 页外逐名恒等**（comm 非该页差异空）、F 299 恒等、idlsetters 页 2683P＋整页 T1（尾部截 17 行）——battery 语料级复现第三重加固（wobble 六样本谱系 2700/2696/2683+T1 电池语境＋2700 绿/2686+T1/2667+T1 solo 语境，零翻红）。

### tt 腿

2963P/19F/16T 逐位恒等（norm 多重集零差异）。

### 组合态复验（push 前）

rebase 并入 990995291（xhr 刀，part01-03）＋206f11a41（range-shard 刀，part01）后：重建 bin `3062b755`，目标页 solo **49P/0F** 保持全绿；cargo fmt --check 零 diff；lei-pre-commit-guard PASS（2 blobs `0c0498d1c`+`64b71cb4`，0 发现 0 提醒）。

## 4. 双席协调与执行体事故记

- 撞号消歧：本刀取 `k362b`（twin 334124 已占 k362 号）。
- worktree 隔离：主 clone twin WIP 会污染任何 rebuild 的判读域（include_str! 全量拼接），独立 worktree＋三前置（新 target/语料镜像/v8 软链）规避；twin WIP 原样未动。
- 重启存活：CC 三度重启将后台链标 orphan，电池链 bash 实际全程存活；等待器重挂按 `/proc/<pid>` 判活（pgrep 自命中两连实测排除）。
- triple-launch 交叉火力（00:08-00:12）：本席 rerun（475911）被并行席二次发射（497432）覆盖日志、其 wc-repeat 被并发 make 守卫杀（143）、并行席 re2 用重建 bin（`a6e9a7064`，fresh 重建 md5 漂移族）再验 englib 4640P/39F 同数——判读实质在事故前已收口（battery＋triarm＋englib rerun 双套），重复 wc repeat 腿不再依赖。双席 CROSSFIRE AUTOPSY 记录对齐（NOTICE-k362-seat.txt）。

## 5. 未决与下一步

- wc 存量红下一刀候选：`innerhtml-on-templates` file-load（part15 iframe 资源文档 template 内容替换臂重勘；twin WIP 的 bridge.rs 假设已被其自身 r2/r3 同形数据反证，探针应打 getter 序列化侧）／`innerhtml-mxss` 30F／`stream-html-sanitizer` 38F／`pending-text` 25F／`parser-blocking-script` 21F。
- 探针页 `zz-k362-probe.html` 留在 wc 语料目录（并行席工件，设计恒 F），后续轮次判读须继续剔除记账。
