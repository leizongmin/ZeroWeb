---
date: 2026-12-28
modules: crates/engine, tests/wpt-runner
---

# 变异后原生面不可靠三联症——插桩即愈与拆桩即死的双向海森陷阱

## 问题

刀k591 实现 declarative-partial-updates `template[for][src]` 流式消费（fetch → MIME 门 → 净化 → 应用）。单模板页全绿，但同页第二个模板在兄弟模板应用落地后永远不被应用：registry 状态已 ready、文本已净化落位，页面级表现却是目标容器零落位＋MutationObserver 永不触发（src-mime-type 页 TO）。更诡异的是：往 shim 里加任何调试代码（console.log、页面可见步进数组）行为就恢复正常，全部拆掉后连此前能过的路径也 4/4 确定性死——「拆桩即死」让每轮验证都在测量插桩自身。

## 根因

DPU 应用（模板摘除＋marker 落位）是一次 DOM 变异，变异后 shim 的 JS wrapper 层出现三联不可靠面：

1. **isConnected 布尔漂移**：对同一活节点，逐次读 `nd.isConnected` 在 true/false 间非确定翻转（假阴性弃收）。
2. **fresh wrapper 丢 expando**：变异后 walk 递出的是重新包裹的 wrapper，先前附着的 expando（`__zwDpuConsumed` 等）读 undefined——按 expando 判「已消费」的防重入门整体失效。
3. **parentNode 链断**：fresh wrapper 的 `parentNode` 上溯不达 document——「链可达即真连通」的兜底同样救不回活节点。

而插桩「治好」它的机制恰恰是海森性的：walk 回调里的 console.log（原生桥调用）与探针对 `nd.isConnected` 的额外 getter 读面，隐式强制 wrapper 与原生树再同步。所以：加桩→同步→过；拆桩→失同步→死。任何「拆桩后复跑通过」或「插桩状态下测得的行为」都不是生产路径的证据。

## 解决

- 状态不挂 wrapper，按稳定键（`getAttribute('for')`，fresh wrapper 上读面完好）登模块级 registry——免疫 2。
- conn 门兜底不再问 wrapper 自述（isConnected/parentNode），改问**宿主 light 视图同在性**：`doc.getElementsByTagName('template')` 现存项与本节点 wrapper 恒等（强判）或同 for 名（弱判）。gETB 视图随变异正确换代（活模板在列、幽灵不在列）；幽灵误放行由「消费时 PI 已摘除＋tgt 搜索落空」结构性拦截。同页双模板页 4/4 稳定通过且无旗标依赖。
- 取证分级：①方向侦察用页面可见步进数组（`globalThis` 数组，断言内 dump），不用 console trace（桥通道丢行）；②定谳用**无旗标 registry 条目 marker**（`entry.lastWalk/lastErr` 等一个属性写，比数组轻一个量级）——轻到不翻转行为时才拿得到真根因（本例 `walk=drop-conn` 一条即定谳）。

## 避免方式

- shim 内凡「变异后再枚举/再判连通」的路径，不要信任 wrapper 自述面（isConnected/parentNode/expando）；以原生视图集合成员资格为 oracle。
- 插桩出现「加桩就好」时，把插桩本身列为头号嫌疑变量，而不是继续在插桩状态下追页面逻辑；先用最小口径无旗标取证复测，再定根因。
- 单模板页绿≠多模板页绿：变异引入的 wrapper 退化只在「应用过一次之后」的第二轮收集中显现，验证语料至少要两个待应用模板。
