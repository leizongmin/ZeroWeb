# s10k154 · 刀127 窗回归机制级 bisect 与归因细分（2026-12-04）

s10k153 定谳「两簇 +146F＝刀127 窗引入」后，本轮在 k1652 worktree 做回退法 bisect，把归因从「窗」细分到「刀」，并发现上轮一个前提错误。

## 0. 上轮前提勘误：k1652 含 k129

上轮认定「k1652（`1652b59f1`）＝刀127 终态、无 k129」。实际 `git log fbcd5e546..1652b59f1` 显示窗口含三码刀：

| commit | 内容 | shim 面 |
|---|---|---|
| `6892619b4` | **k129** 接口对象裸调包装臂（html 流） | part18-exclude-idl.js +108 |
| `273f2b7c6` | **刀127 主体** 四鲸簿记＋键域 content_rev/instance_id 重定义 | part01/03/04/05/06＋bridge.rs＋callbacks.rs（+1,132/−521） |
| `1652b59f1` | **刀127.1** gEBI 深层 id 双臂 | part04 +44／part06 +12 |

故上轮「k129 零贡献」的排除无效（k129 就在 k1652 内）。666440eba 为 part94 测试域收尾（E0308 清零），docs 提交无码。

## 1. bisect 矩阵（k1652 worktree 回退法，bin 均经 rebuild＋md5 绑定）

跑法：k1652 rebuild＋主 clone 语料（k1652 的 wpt-data 现为无 gitignored 语料的跟踪资产壳；上轮 k1652 solo 三页 log 与主 clone 腿逐键恒等，同法可证）。判读基线：positional-methods.html solo 96F／idlharness.any.js solo 11F（全量窗态）。

| 步骤 | 码域 | positional | any | 结论 |
|---|---|---|---|---|
| 验证 | 全量 `1652b59f1`（bin `32cd64f03…`） | 252P/96F | 746P/11F | 与上轮 solo 恒等＝基线闭合 |
| A 剥刀127.1 | −part04.1/part06.1（bin `564e4580…`） | 252P/**96F** | 746P/**11F** | **刀127.1 双簇零贡献** |
| B 剥刀127 主体 | −part01/03/04/05/06/bridge/callbacks，剩 k129（bin `2b309e81…`） | 348P/**0F rc=0** | 746P/**11F 逐键恒等** | **positional 簇＝刀127 主体；existence 簇＝k129** |
| C 全 anchor 对照 | 剥 part18 → 全 `fbcd5e546` 域（bin `4bb57e34…`） | — | 753P/**4F 键集 diff=0**；window 1957P/3F | 恢复基线＝封口 |
| D1 单剥 part04 | 全量−part04（bin `4a7c5b4d…`） | 252P/**96F** | — | part04 无涉 |
| D2 单剥 part05 | 全量−part05（bin 未录） | 0P/**1F 页崩** | — | 键域重定义把 part03/05/06 绑成联动组，组内不可分剥 |

dataChange 旁证：步骤 B 域 solo 766P/1T＝旧簿记慢速形态带（锚 782 侧），确认刀127 主体已剥（build 生效）。

## 2. 最终归因（细分定谳）

- **positional 簇 132F（3 页）＝刀127 主体（`273f2b7c6`）引入**——k129-only 域 positional 全绿 348P/0F；剥刀127.1 无效应；part04 单剥无效应；组内（part03/05/06 键域联动）不可再分剥，机制定位需读组级联动 diff，挂下轮。
- **existence 簇 14F＝k129（`6892619b4`，html 流）引入**——k129-only 域 any 11F 与当前 bin 逐键恒等（comm diff=0、新增恰为 7 existence 键零 healed）；全 anchor 对照回 4F/3F 基线。
- 刀127.1（`1652b59f1`）双簇零贡献；刀145-148 零贡献维持成立（bisect 域不含它们而新红完全复现）。

## 3. k129 机制根因（移交包）

断言：`prototype of Attr is not Node`，expected 文本为 wrapper 源码（`// new.target 判臂…`）。WPT idlharness 继承断言 `Object.getPrototypeOf(Attr) === Node.prototype.constructor`。k129 `_k129WrapHost` 把 `wfpd.value.constructor` **改指 wrapper**，但 Attr wrapper 的 `[[Prototype]]`（`Object.setPrototypeOf(wrapperK129, Object.getPrototypeOf(origK129))`）仍指**原 Node ctor**——`X.prototype.constructor`（＝wrapper）与接口链父对象（＝原 ctor）**双读分叉**。原注释「ctor 父链由 k126 链修后处理承接」对这 7 个 dom 接口（CustomEvent/AbortSignal/Document/DocumentType/Attr/CharacterData/StaticRange）未生效；window 侧另有 @@unscopables 1 键。修复面在 part18-exclude-idl.js（k129 域）＝**html 流刀位**，移交对端定谳修复。

## 4. census 影响

两轨数字不变（严格 90,324／放大 93,091）。残缺口构成更新：positional 132＝**本流刀127 主体回归，本流修复回摆**；existence 14＝**k129 外溢，html 流协调**（k129 当时验证域 exclude/TT 面未见 dom idlharness 全量腿）。

## 附：bisect 日志

`/tmp/bisect0-verify.log`（基线验证）、`/tmp/bis{A,B,C,D}-{positional,any,window,window2,datachg,noP04,noP05}.log`、键集中间件 `/tmp/f-{k129only,ctrl}.txt`。
