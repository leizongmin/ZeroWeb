# ZeroWeb 文档索引

## 入门

| 文档 | 说明 |
|------|------|
| [ROADMAP.md](../ROADMAP.md) | 对外路线图，说明已经做完什么、正在推什么、接下来补什么 |
| [CHANGELOG.md](../CHANGELOG.md) | 对外发布层面的变更记录 |
| [architecture.md](architecture.md) | 面向贡献者的整体架构、crate 分层与阅读路径 |

## 开发

| 文档 | 说明 |
|------|------|
| [development/linux-macos.md](development/linux-macos.md) | Linux 和 macOS 开发环境配置 |
| [development/windows.md](development/windows.md) | Windows 开发环境配置 |
| [development/building-and-testing.md](development/building-and-testing.md) | 构建、测试、reftest 与本地运行入口 |
| [engineering/quality-gates.md](engineering/quality-gates.md) | 命令与质量门禁 |
| [engineering/wpt-binding-gate.md](engineering/wpt-binding-gate.md) | WPT 冻结源码、构建产物与批次结果的绑定门禁 |
| [releases/packaging.md](releases/packaging.md) | 打包、签名公证与自动发布 |
| [zeroweb-knowledge](../.agents/skills/zeroweb-knowledge/SKILL.md) | 按领域定位源码、架构约束和历史原因 |
| [zeroweb-verify](../.agents/skills/zeroweb-verify/SKILL.md) | 按用户任务选择验证流程、判据和证据范围 |
| `crates/*/README.md` | 各子系统的细节说明 |

## 规格与进度

| 文档 | 说明 |
|------|------|
| [specs/zero-web-spec-rfc.md](specs/zero-web-spec-rfc.md) | 主规格与技术 RFC |
| [goal/zero-web/master.md](goal/zero-web/master.md) | 当前实现状态与里程碑控制面 |
| [goal/rendering-compat.md](goal/rendering-compat.md) | 渲染兼容性（reftest / WPT 兼容性）执行控制面与进展记录 |
| [goal/README.md](goal/README.md) | 各专项 goal 入口 |
| [Sticky 几何一致性与滚动成本](research/research-zeroweb-sticky-2026-12-26.md) | 同步读与截图分叉、同页复现、偏移表和增量更新的实施顺序与验收，待实施 |
| [CSS 属性元数据单源预研](research/research-zeroweb-css-property-metadata-2026-12-20.md) | 16 项属性的 ID／槽位适配、继承与 WAAPI 调用链、完整性门禁；设计待实施 |
| [Range 增量端点索引预研](research/research-zeroweb-range-incremental-endpoint-index-2026-12-20.md) | 节点/祖先索引、Selection/GC 契约与回归验收；尚未实施 |
| [Wasm 语料完整性专项核验](research/research-zeroweb-wasm-corpus-integrity-2026-12-20.md) | WPT_SOURCE、缓存与读取错误核验；统一清单、版本锁与变体对账方案；附未应用的最小 diff，新增覆盖不等同于兼容性提升 |
| [research/rust-cross-platform-browser-research.md](research/rust-cross-platform-browser-research.md) | 早期技术路线与许可证调研 |
| [research/research-zeroweb-dom-read-view-2026-12-20.md](research/research-zeroweb-dom-read-view-2026-12-20.md) | DOM 同步读取、语义版本、稳定身份与分阶段验收；关联 pending-apply RFC v0.5，设计待实施 |

## 治理与发布

| 文档 | 说明 |
|------|------|
| [governance/contribution-responsibility.md](governance/contribution-responsibility.md) | 贡献责任、风险等级、责任域和 owner 路由 |
| [releases/github-metadata.md](releases/github-metadata.md) | GitHub 仓库介绍、Topics、tag 和 release 标题建议 |
| [releases/v0.1.0-alpha.0.md](releases/v0.1.0-alpha.0.md) | 首个预发布版本的 release 文案草稿 |
