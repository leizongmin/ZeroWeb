## 基线刷新：全部切片落地后 bench_batch（2026-12-25）

6 有效样本：loads = 3823/3835/3845/3995/4058/4117，**中位 3995ms**（与前值
3926-3996 持平）。DCL ~500-550ms。

包含切片：§5.3 memo 增量失效（route ON 写风暴修复）、S-C.0 attr 写面、
S-C.1 树写面、S-C.2 身份桥、S-C.3 className flip、TextDecoder ASCII 快路、
className 前置、IO rect 批量、远端 rebase（web-animations 补齐 + color-mix
6F 清零）。

结论：**原生路由切片全部增量对 bench_batch loadMs 零可验证影响**（预期内
——切片优化的是原生通道自身性能与正确性，未改变生产读路由，route 默认关）。
差距 3.3s 的主体 = 架构性 per-op trap→wire→Rust 开销 + 页面 bundle 执行 +
settle 窗口，需 §6.3 三路径之一的全量投入才能收敛。

基线数据文件：target/zero-bili-cur-*.json
