# k441 recon — xpath union detached 7F：id() detached 上下文空集单根因（只读，2026-12-18 16:4x）

- 刀位：triage #5（xpath union detached，7F/1 页，按已发布顺位 ①=k439 ③=k440 后我席顺位）。
- 页：`dom/xpath-evaluation-detached-nodes.html`（k437 a-arm 冻结证据 7F＋8P＋1T）。
- 探针：`tests/wpt-runner/wpt-data/dom/zz-k441-union-probe.html`（本 recon 新增，
  诊断页避开页尾 shadow/万节点段——整页在当前 bin 挂死，见下）。
  当前 bin solo（88543cdc＝HEAD c171b26ed＋兄弟 part15@233 行 WIP，×3 乘数）：
  - `id("target")` detached-attr 上下文 → **空集 len=0**（探针 id shape FAIL）
  - `(id("target") | .)` → len=1 仅 attr（items=2:data-test）＝「union 丢操作数」实为 id() 空
  - disconnected element 上下文同形（len=1 仅自身）
  - `.` 自轴 [attr] ✓、`(.|.)` 去重 len=1 ✓、UNORDERED 同形 FAIL ✓
- 根因：`part06.js:2789` `var rootDoc = _zxRootOf(ctx.node)`——id() 用 parent 链
  上溯树根；detached/disconnected 节点链断 → rootDoc＝节点自身 → getElementById
  扫自身子树＝空。XPath 1.0 id() key 语义＝context node 所在**文档**（ownerDocument），
  非 parent 链根。7F 全族（attr/element/disconnected 子树三形 ×snapshot/iterator）同因。
- 修形候选（一行，id() case 局部）：
  `var rootDoc = (ctx.node && ctx.node.ownerDocument) || _zxRootOf(ctx.node);`
  - 不动 `_zxRootOf` 本身（它服务绝对路径起点，shadow root/fragment 是合法根）。
  - ownerDocument 对 detached attr/element 均指向所在文档＝预期行为；document
    上下文 ownerDocument=null 回退旧形；shadow 树内 id() 语义从 shadow-root 域
    变 document 域——语料零覆盖（本页 shadow 段从未完跑），双臂 NEW-F=0 门在
    landing 时全语料核此无回归。
- 电池语境勘误：k437 电池该页 7F＋8P＋**1T**＝16 子测，页实有 19 test()——
  页尾 >10000 TraversalSort/shadow 段（16-19）从未出结果＝页预算截断族
  （memory wpt-runner 页预算截断按 run 语境浮动）。此前「TraversalSort 路径
  通过→存在路径分裂」推定系误读，无路径分裂，单根因。
- 页挂死交叉发现（兄弟席相关）：当前 bin（含 part15@233 行 WIP 字节）该页
  **整页挂死**（solo ×1 与 ×3 双证，timeout 40/60s rc=143）；k437/k438 双臂电池
  同页完跑 7F＋8P＋1T 恒等 → 挂死引入面＝part15@233 WIP（k438 fix 已被
  b-arm 反证排除）。已回写 NOTICE 附 solo 复现命令，请兄弟席 landing 前
  回归腿覆盖此页；其终态（332 行＋）是否仍挂以其自测为准。
- 窗口纪律：本 recon 只读（探针页新增无语料枚举面影响——/zz- judge 同滤；
  当前 bin 上 solo 零构建）。**k441 刀（part06.js 一行 hunk）等 ALL-DONE-k439
  后实施**——part06.js 不在 v3 守望器三面清单内，电池窗中段编辑＝未守卫
  T_A≠T_B 污染。part06.js 与 k440 已认领面同文件：hunk 域不相交（Range.expand
  新方法 vs id() case 体），按双 clone 同文件协议落地时 NOTICE 对账。
