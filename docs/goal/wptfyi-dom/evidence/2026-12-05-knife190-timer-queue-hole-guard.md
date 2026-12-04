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

window-named-properties-object.html 修复后 14 行 7P/7F 全量收账（此前整页行吞噬）：

- F：`[[GetOwnProperty]]`（indexed desc 缺失）、`[[Get]]`（返回 `[object Object]` 非宿主 form 元素）、`[[Get]]` visibility（indexed 同形）、`[[Set]] (direct)`（不抛且值滞留 10）、`[[Set]] (Reflect.set)` / `[[Delete]]` / `[[OwnPropertyKeys]]`（shim trap 内部 `nodeType` 读 undefined crash）
- P：SetPrototypeOf/PreventExtensions/gOPD-visibility/DefineOwnProperty/HasProperty/Set-prototype-chain

7 个 F 即 WindowProperties named properties object 实现面残池（后续刀面，与 djcr iframe realm 基建、lpo/DefineOwnProperty V8 Proxy invariant 天花板并列）。

## 常驻回归

- `polluted_timer_queue_survives_probe_pump_k190`（testharness.rs mod tests，r5341 形：植 `[undefined]` + vendored 真 harness + async_test setTimeout(10)，断言 1 Pass 命名行）。runner bin 单测腿全绿 330P/0F/76I。

## 开放 FIXME（下一轮 RCA）

`__zw_timers` 队列空洞写者未定谳：指纹 = pending `__zwtid:N` + `timers[0]` 变 undefined；绕过属性访问器；疑似 shim 数组 wrap 或 splice/shift 与宿主桥交互。修复只锁防御面（五站点守卫），成因需 bridge-test 复现 harness 定位。v2 实验页（替换 stub 后仍 crash，帧 `:1:321/:1:696/:1:1324`）与列号取证（node 复现帧 465/962 与 runner 1025/1323 不闭合）两异常并入该 FIXME。

## 批程与判读

见 master.md 刀190 条目（批锚 = 本 evidence 提交域；webidl F comm 预期 REMOVED=1 页级行 / ADDED=7 命名子测行，dom 零迁移）。
