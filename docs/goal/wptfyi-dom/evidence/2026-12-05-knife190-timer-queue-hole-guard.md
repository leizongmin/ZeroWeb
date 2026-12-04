# 刀190：runner 探针/泵/stub 破表守卫——window-named-properties-object.html 整页 crash 收口

日期：2026-12-05 ｜ 席位：dom track（k187/k188 同席）｜ 域：`tests/wpt-runner/src/testharness.rs`（与兄弟席 k189 shim accessor 域零交叠）

## 症状与解剖

webidl 残池 `window-named-properties-object.html` 以**页级行** 1F 挂账：

```
Fail webidl/ecmascript-binding/window-named-properties-object.html
  Script error: Runtime error: TypeError: Cannot read properties of undefined (reading 'at')
    at <anonymous>:1:1025
    at <anonymous>:1:1323
```

零子测行。14 个临时探针页（zz-k190-probe/timer/realm/hole/v2…，批前全数删除）逐层解剖定谳：

1. **crash 点不是页面内容**，是 runner 探测环胶水：`take_probe` 单行 JS（Rust `\` 续行拼接）读取破碎的 `globalThis.__zw_timers` 表。全管线仅四处 `.at` 裸读：stub 二分插入 `timers[mid].at`、fire 泵 `timers[0].at`、探针 complete 环 `timers[i].at`、探针 due_timer `[0].at`。任一处撞 undefined 条目即 TypeError → `execute_script` Err → take_probe Err → 整页 Fail 映射（testharness.rs 10879 一带）。
2. **写者指纹**（add_completion_callback 插桩，evidence/k190-solos/k190-late*.log）：completion 时 `__zw_timers = Array len=1, [0]=undefined`（空洞）+ `__zw_pending` 残 1 键 `__zwtid:2`（shim setTimeout 嵌套 wrapper，part01.js）。即 shim 经 stub 正常 arm 后，队列条目被某方置换成 undefined——**空洞写者未定谳**（FIXME 见下）。
3. **realm 模型实证**：页面脚本、harness 脚本、fire 回调共享同一 global（realm 钉页植 [undefined] 即令泵 crash）；探针胶水读同表。Accessor 拦截器日志为空 = 写者绕过属性访问路径（疑似 shim 数组 wrap/splice/shift 交互）。
4. **钉面页 pre/post 对证**（evidence/k190-solos/pin-pre-post.log）：植 `[undefined]` + `async_test(setTimeout(10))` 页，修复前首个泵轮 crash（栈帧直接点名 `globalThis.__zw_fire_due_timers :54:44`——泵读洞实锤），修复后同页 1 Pass 命名行。

## 修复面（五守卫）

`tests/wpt-runner/src/testharness.rs` timer_stub / take_probe：

| 站点 | 守卫 |
|---|---|
| stub 二分插入 | `var tm = timers[mid]; if (tm && tm.at <= at) …`（空洞按 +∞，插入点落洞前） |
| stub clearTimeout | `if (timers[i] && timers[i].id === id)` |
| fire 泵 | `if (!timers) break;` + `while (timers.length && !timers[0]) timers.shift();` 排干队首空洞 + `__zw_pending &&` 前置 |
| 探针 complete 环 | `var te = timers[i]; if (!te) continue;` 后再读 `.at`/`[te.id]` |
| 探针 due_timer | `!!(globalThis.__zw_timers\|\|[])[0] &&` 前置守卫 |

泵侧空洞排干使洞后真实到期条目照常派发（不只是不 crash）。

## 真 face 解锁（本刀 census 增益）

window-named-properties-object.html 修复后 13 行 6P/7F 全量收账（此前整页行吞噬；插桩期「14 行 7P/7F」系误计，solo/电池双侧实域 6P/7F 勘误在档）：

- F：`[[GetOwnProperty]]`（indexed desc 缺失）、`[[Get]]`（返回 `[object Object]` 非宿主 form 元素）、`[[Get]]` visibility（indexed 同形）、`[[Set]] (direct)`（不抛且值滞留 10）、`[[Set]] (Reflect.set)` / `[[Delete]]` / `[[OwnPropertyKeys]]`（shim trap 内部 `nodeType` 读 undefined crash）
- P：SetPrototypeOf/PreventExtensions/gOPD-visibility/DefineOwnProperty/HasProperty/Set-prototype-chain

7 个 F 即 WindowProperties named properties object 实现面残池（后续刀面，与 djcr iframe realm 基建、lpo/DefineOwnProperty V8 Proxy invariant 天花板并列）。

## 常驻回归

- `polluted_timer_queue_survives_probe_pump_k190`（testharness.rs mod tests，r5341 形：植 `[undefined]` + vendored 真 harness + async_test setTimeout(10)，断言 1 Pass 命名行）。runner bin 单测腿全绿 330P/0F/76I。

## 开放 FIXME（下一轮 RCA）

`__zw_timers` 队列空洞写者未定谳：指纹 = pending `__zwtid:N` + `timers[0]` 变 undefined；绕过属性访问器；疑似 shim 数组 wrap 或 splice/shift 与宿主桥交互。修复只锁防御面（五站点守卫），成因需 bridge-test 复现 harness 定位。v2 实验页（替换 stub 后仍 crash，帧 `:1:321/:1:696/:1:1324`）与列号取证（node 复现帧 465/962 与 runner 1025/1323 不闭合）两异常并入该 FIXME。

## 批程与判读

批 flock /tmp/k190-legs.lock 发射 03:43:21 HEAD b38d10493，源码冻结 md5 `aef86cc1`；bin 四照会＝三腿全程 `c412e029` 冻结（03:38 工作树编译态，含兄弟席 k189 在飞 WIP 字节）、AFTER 漂 `21632230`＝k189 席提交后重建（批窗外，判读域不受扰）。

- **webidl**（TIME_LIMIT=2400，44s 全语料走完，rc=2＝make 对 runner rc=1 有 F 行常态传递，只留痕）：436P/6F → **443P/11F**。全行多重集 comm（python Counter，collation 陷阱免疫）：F REMOVED=2 恰双归——①本刀目标 wholesale 页级行；②`attributes-accessors-unique-function-objects` 1F＝k189 席修复字节随我批 bin 入账（归其条目）。F ADDED=7 恰七命名子测行。P-only diff 双向净（零 P 丢失）：+1 attributes（k189）+6 命名 P。T 双向零。
- **dom**（TIME_LIMIT=2400，10.5min）：59,822P/2F/4T → **60,157P/2F/3T**。真 F 双向恒零迁移；T−1＝`Range-mutations-deleteData` 整页 Timeout，solo 复跑全 Pass 子测行＝wobble 抽签形复证（k189 条目同形解析；Range 双页 ±150+ 截断带既有噪声族，F 零差排除）；ΔP+335 全落 Range 回摆带。
- **runner bin 单测**（test-guard --compile-first 4G/8G/900s）：**330P/0F/76I** rc=0，含刀内常驻钉 polluted_timer_queue_survives_probe_pump_k190。
- 批判读域判读脚本对账：comm 通道（LC_ALL=C sort）在 dom 语料行上两度「not in sorted order」顽抗，终判换 python Counter 多重集差（±计数精确、collation 免疫）——后续批程判读脚本以此为准（k174 comm 剥前缀判例的延伸）。

census 增益 = **+6**（window-named 命名 6P；attributes +1 归 k189 条目）。批程结果详录见 master.md 刀190 条目。

