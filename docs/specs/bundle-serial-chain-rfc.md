# Bundle 串行执行链 RFC（立项请求）

状态：立项请求（待拍板） | 日期：2026-12-26 | 前置归因：learnings 2026-12-24 bilibili 卷（归因链完整）

## 问题

bilibili 装载窗 load 窗 ~3.9s 的最大单块 = **页面 bundle 串行执行链 ~1.6s**：3MB+ 页面 JS 在 ZW 的 V8 + DOM shim 胶水层上执行，每 DOM 访问经 JS trap → FFI → Rust 处理 → 返回的 round-trip 累积。

## 成本模型（实测数据链）

| 分量 | 实测 | 来源 |
|---|---|---|
| wire 调用总量 | 225,511 次/load（3.0s CPU） | ZW_WIRE_TIMING 全量普查 |
| V8 线程内 JS 执行 | 22.1%（tick 普查） | V8 tick profiler |
| 共享库（wire 服务/布局/渲染 rust） | 70.4%（其中 zero-renderer rust 70%） | tick 共享库归属 |
| ntdll（syscall/分配） | 16.8% | 同上 |
| 主线程 CPU（load 窗） | +3.5s（tid21528） | 线程级差分 |
| **每类调用 top** | parent 71k/2.7µs、get_attr ~58k、get_ns 25k、gBCR batch 52×20ms | 分类普查 |
| Chrome 同 bundle 对照 | 总 680ms（同 DOM 量） | 同口径多窗 |

## 已排除的方向（实证归档）

- V8 code cache：只优化热装载，冷装载杠杆不成立（§6.4 spike）
- JHD flip 直读：loadMs null（-36ms 同批对照）——FFI round-trip 非主因
- wire 批量组包：序列化直击 0.2%
- html5ever 增量解析：解析实测仅 22ms/load（探针否定 0.9s 归因）
- impl-010 键级跳过：已落地（match 残差 -50% 判定量，-113ms/次级联）

## 剩余候选方向（RFC 主体）

1. **shim 层调用减量**（行为改动·中风险）：parent/get_attr 类纯读在 shim JS 侧缓存 + mutation 时失效——71k parent × 缓存命中替代 = wire 调用 -30%~-50%。验证面 = WPT DOM 语义全量。
2. **批量读 API**（行为改动·中风险）：shim 批量预取元素快照（一次 FFI 取 N 属性），页面按批消费——round-trip 数量级压缩。需页面适配层（shim 内透明批量窗口）。
3. **StyleSystem match 残差**（impl-010 后续）：univ_hinted 键级跳过已落地，剩余 = 候选构建（cand_build 76% 内 probe/sort 细分）压缩。

## 请求

三方向均为行为改动（WPT 语义风险），非快手术。**批准任一方向立项** → 按双验收面（全量 lib 失败集 + 真页 elements）+ WPT 语义全量推进；**暂缓** → 阶段 3 以当前状态收敛归档（loadMs 5475-5939 带内，impl-010 -113ms/次级联已落地）。
