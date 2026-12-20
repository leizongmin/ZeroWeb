# Dependency Upgrade Backlog

待升级但存在 **API 破坏性变更** 的依赖项清单，需通过专项逐个处理。

> 最后检查日期：2026-12-14（本轮复核：2026-12-13 以来依赖面变动一笔，不入积压——commit `02ffd7368`（刀fsmall，fetch/content-encoding br 静态/py 臂 CE 解码）tests/wpt-runner 新增 `brotli = "8"`：8.0.4 已在锁树（zero-net reqwest brotli feature 同版本），Cargo.lock 仅 +1 行去重格式行，零锁变更，非积压项版本升级。六项积压/已完成条目版本与 Cargo.lock 实测一致（winit 0.30.13 / html5ever 0.38.0 / reqwest 0.12.28 / v8 150.2.0 / wasmi 0.40.0，wgpu 30 / html5ever 0.38 已完成），无漂移）。上轮复核（2026-12-13）：2026-12-11 以来依赖面变动两笔，均不入积压——① commit `a0ea50488` 逐字节恢复笔（原 `08444a179` 面）engine 接线 workspace 既有 `hashbrown` 0.17（k356 流式 token 侧表消费），Cargo.lock 相应 +1 行去重格式行；② commit `21f60d570`（刀xhr-dec）crates/engine 与 tests/wpt-runner 新增 `flate2 = "1"`（gzip/deflate 压缩回显端点与 dispatch 响应 Content-Encoding 透明解码层）——均非积压项版本升级。六项积压/已完成条目版本与 Cargo.lock 实测一致（winit 0.30.13 / html5ever 0.38.0 / reqwest 0.12.28 / v8 150.2.0 / wasmi 0.40.0，wgpu 30 / html5ever 0.38 已完成），无漂移）。上轮复核（2026-12-11）：2026-12-04 以来依赖面变动两笔，均不入积压——① 2026-12-10 commit `5524860d2` 新增 `crates/html5ever-local` 本地补丁 crate 经 `[patch.crates-io]` 接入（taffy-local 先例）：html5ever 0.38.0 逐行 vendored，仅 tokenizer 对 EOF 截断处理指令断面按现行 HTML 规范丢弃节点，html5ever 版本不变，第 3 节「已完成」状态维持，上游升级时再评估回收该补丁；② 同日 commit `56abe3d53` script-sandbox 新增消费 `percent-encoding` 2（动态 import blob: URL 取回的 data: 合成，新增消费面）。六项积压/已完成条目版本与 Cargo.lock 实测一致（winit 0.30.13 / html5ever 0.38.0 / reqwest 0.12.28 / v8 150.2.0 / wasmi 0.40.0，wgpu 30 / html5ever 0.38 已完成），无漂移）。上轮复核（2026-12-04）：2026-11-30 以来 Cargo.toml 与 Cargo.lock 零变动——`70d286c51..731dd5361` 近 58 提交均为源码与文档变更，无依赖面变化；六项积压/已完成条目版本与 Cargo.lock 实测一致，无漂移。上轮复核（2026-11-30）：2026-11-28 以来依赖版本零漂移（Cargo.lock 无变动）；唯一依赖面变动为 layout-engine 为 taffy 启用 `detailed_layout_info` feature（commit `2bd51353d`，刀 A' gCS grid-template resolved used echo 配套），版本不变、不入积压。上轮复核（2026-11-28）：2026-11-27 以来依赖变动为 Cargo 1.100 未用依赖清理（commit `f634df5f2`/`112dbadf8`）——workspace.dependencies 移除 `anyhow`/`swash`/`compact_str`，Cargo.lock 相应减 8 包（swash 链 font-types/read-fonts/skrifa/yazi/zeno 与 compact_str 链 castaway），`v8`/`wasmtime`/`wasmi` 版本声明由各 crate 收拢为 workspace 统一引用（版本不变）——均为清理与声明收拢而非积压项版本变化；六项积压/已完成条目版本与 Cargo.lock 实测一致（winit 0.30.13 / html5ever 0.38.0 / reqwest 0.12.28 / v8 150.2.0 / wasmi 0.40.0，wgpu 30 / html5ever 0.38 已完成；`memmap2` 0.9.11 未受清理影响），无漂移。上轮复核（2026-11-27）：2026-11-20 以来依赖变动仅两条新增消费面——`tracing`（workspace 既有依赖，script-sandbox 接线）与新增 `memmap2` 0.9（render-foundation 平台字体 mmap 驻留），均为新增消费面而非积压项版本升级，不入积压；Cargo.lock 无积压项版本漂移。上轮复核（2026-11-20）：六项积压/已完成条目版本与 Cargo.lock 实测一致（winit 0.30.13 / html5ever 0.38.0 / reqwest 0.12.28 / v8 150.2.0 / wasmi 0.40.0，wgpu 已完成 30 / html5ever 已完成 0.38），无漂移；2026-11-10 以来依赖变动仅新增纯 Rust `jpeg-encoder`（2026-11-13/15 s423 canvas 导出编码接线，新增消费面不入积压）。上轮复核（2026-11-10）：html5ever 已于 2026-11-07（commit `ebaea54b7`，selectedcontent 元素族落地随升）由 0.29 升至 `0.38`（Cargo.toml `html5ever = "0.38"` / Cargo.lock 0.38.0），第 3 节改记已完成；`rustls` Cargo.lock 随上游 patch 0.23.45→0.23.46（0.23.x 内）；其余积压项版本与 Cargo.lock 实测一致（winit 0.30.13 / reqwest 0.12.28 / wasmi 0.40.0 / v8 150.2.0），无漂移。上轮复核（2026-10-20）：上表五项版本与 Cargo.lock 实测一致（winit 0.30.13 / html5ever 0.29.1 / reqwest 0.12.28 / wasmi 0.40.0 / v8 150.2.0），无漂移；2026-10-19 以来依赖变动仅 engine 接线 `simplecss` 0.2（workspace 既有依赖，CSS 解析面新增消费而非版本升级），不入积压。上轮复核（2026-10-19）：2026-10-15 以来依赖变动为 2026-10-17 webcrypto subtle 面接线一批加密 crate（engine 消费 `aes` / `cbc` / `ctr` / `rsa` / `p256` / `p384` / `p521` / `ed25519-dalek` / `x25519-dalek` 等，均为新增消费面而非积压项版本升级）与 2026-10-14 `rustls` Cargo.lock 升至 0.23.45（GHSA-2mjx-qc3c-rqvc，reqwest/WebSocket 传输侧传递依赖，0.23.x 内升级），均不入积压。上轮复核（2026-10-15）：2026-10-10 以来依赖变动仅上述 rustls 一项。上轮复核（2026-10-10）：2026-10-03 以来依赖变动仅 2026-10-08 WebSocket 页面 API 为 `tungstenite` 启用 `rustls-tls-webpki-roots` feature（版本 0.29 不变），不入积压。上轮复核（2026-10-03）：2026-09-14 以来依赖变动为 2026-09-24 security-hardening M2-s1 zero-security 接线 `sha2`（workspace 既有依赖，hash 门禁用）与 2026-10-02 encoding-compat M2 engine/dom 接线 `encoding_rs` 0.8（Cargo.lock 0.8.35，net 同款 workspace 既有依赖），均为新增消费面而非版本升级，不入积压；另 tests/playwright-matrix 为 Node 测试-only 工程（playwright-core 1.63.0 pin + ws），不属 Rust 依赖积压范畴）

## 概要

| 依赖 | 当前 | 目标 | 破坏性 | 风险 | 优先级 |
|------|------|------|--------|------|--------|
| [wgpu](#1-wgpu) | ✅ 已完成（`24`→`30`，R3275） | — | — | — | — |
| [winit](#2-winit) | `0.30` | `0.31` | pre-1.0 minor | 中 | P2 |
| [html5ever](#3-html5ever) | ✅ 已完成（`0.29`→`0.38`，2026-11-07） | — | — | — | — |
| [reqwest](#4-reqwest) | `0.12` | `0.13` | pre-1.0 minor | 低 | P3 |
| [v8](#5-v8原-rusty-v8已更名) | `150.2.0` | 上游最新 | 受 Deno 发布制约 | 高 | P3 |
| [wasmi](#6-wasmi) | `0.40` | `1.1` | Major 1.x（0→1） | 高 | P2 |

---

## 1. wgpu — ✅ 已完成（2026-08-12，R3275）

- **当前**: `30`（从 `24` 一次性升级 6 个主版本，超越原目标 `29`）
- **涉及 crate**: `render-foundation`, `host-runtime`, `canvas`, `engine`
- **完成情况**: R3275「build(wgpu): 升级 wgpu 24→30（真 dma-buf 前置）」——为 compositor 真 dma-buf 纹理导出铺路；升级后全 workspace 编译/测试/clippy 通过。
- **备注**: 升级跨度超出原 backlog 目标（24→29），一次到位到 30；后续 API 适配问题按新版本回归即可。

---

## 2. winit

- **当前**: `0.30`
- **目标**: `0.31`（beta）
- **涉及 crate**: `host-runtime`
- **跳过原因**: `0.31` 仍处于 beta 阶段，窗口创建、事件循环 API 有调整。
- **升级策略**:
  1. 等待 `0.31` 正式发布
  2. 关注 `ApplicationHandler` trait 变化（0.31 重构了事件处理模型）
  3. `host-runtime` 是唯一消费者，影响面可控

---

## 3. html5ever — ✅ 已完成（2026-11-07）

- **当前**: `0.38`（Cargo.toml `html5ever = "0.38"`，Cargo.lock 0.38.0）
- **涉及 crate**: `dom`
- **完成情况**: 2026-11-07 commit `ebaea54b7`（selectedcontent 元素族落地）随升 0.29→0.38，`dom` 的 `TreeSink` 适配完成，DOM 构建 + WPT 全通道随例行门禁通过。
- **备注**: 后续 `0.38`→`0.39` 为常规 minor 跟进，不再列破坏性积压；上游 [changelog](https://github.com/servo/html5ever/releases) 照常关注。2026-12-10 起该依赖经本地补丁 crate `crates/html5ever-local` 接入 `[patch.crates-io]`（版本不变，仅 tokenizer PI EOF 一断面偏离上游，详见头部 2026-12-11 复核记录）。

---

## 4. reqwest

- **当前**: `0.12`
- **目标**: `0.13`
- **涉及 crate**: `net`
- **跳过原因**: pre-1.0 minor bump，HTTP 客户端 API 可能调整（TLS 配置、连接池、`ClientBuilder` 等）。
- **升级策略**:
  1. 检查 `reqwest` release notes
  2. `net` crate 封装了 HTTP 能力，改动集中在 `net/src/` 
  3. 网络相关测试覆盖即可

---

## 5. v8（原 rusty_v8，已更名）

- **当前**: `150.2.0`（crate 已从 `rusty_v8` 更名为 `v8`，仓库不变，仍由 Deno 维护）
- **目标**: 上游最新
- **涉及 crate**: `script-sandbox`
- **跳过原因**: `v8` crate 的发布周期受 Deno 上游 V8 版本制约，API 变化频率高且不可预测。跨版本升级可能涉及 V8 isolate 创建、inspector、snapshot 等底层 API 变更。
- **升级策略**:
  1. 关注 [rusty_v8 releases](https://github.com/denoland/rusty_v8/releases)（crate 名已为 `v8`，仓库路径不变）
  2. 确保 CI 中相关平台（Linux x86_64/aarch64、macOS x86_64/aarch64、Windows x86_64）的 V8 archive 可用（`make setup-rusty-v8`）
  3. `script-sandbox` 是唯一消费者，升级后需跑 V8-backed 测试套件
  4. 同步更新 CI 中 Windows ARM64 的 V8 archive 可用性检查

---

## 6. wasmi

- **当前**: `0.40`
- **目标**: `1.1`
- **涉及 crate**: `wasm-sandbox`
- **跳过原因**: 0.40 → 1.1 是主版本升级，`wasmi::core` 模块变为私有，`ValType`、`TrapCode`、`HostError` 等类型导出路径变更。
- **具体 breaking changes**（基于编译错误）:
  - `wasmi::core::ValType` → 需通过公共 API 重新导出
  - `wasmi::core::TrapCode` → 同上
  - `wasmi::core::HostError` → trait 移动到其他位置
  - `wasmi::core` 模块整体变为私有，须通过 `wasmi::` 根路径访问
- **升级策略**:
  1. 查阅 [wasmi changelog](https://github.com/wasmi-labs/wasmi/releases)
  2. 适配 `wasm-sandbox/src/wasmi_backend.rs` 中的类型引用
  3. 升级后跑 wasm-sandbox 测试

---

## 升级流程建议

每次专项升级一个依赖时：

1. **创建 feature 分支**: `upgrade/<dependency-name>`
2. **修改 `Cargo.toml`** 中的版本约束
3. **`cargo check --workspace`** 定位编译错误
4. **逐文件修复** API 适配
5. **`cargo test --workspace`** 确保测试通过
6. **`cargo clippy --workspace --all-targets -- -D warnings`** 无新增警告
7. **提交 PR** 附带 changelog 链接和改动说明
8. 如测试/CI 未覆盖受影响路径，需手动验证
