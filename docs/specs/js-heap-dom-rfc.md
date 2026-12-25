# JS 堆 DOM 内核（JHD）架构 RFC

- 状态：草案 v0.1（2026-12-25）
- 前置：`docs/specs/native-dom-routing-rfc.md`（§6.3-6.5 三路径评估与 A/B 复测定谳）
- 决策来源：用户 2026-12-25 拍板「彻底解决」——采纳阶段 1（JS 堆内 DOM 内核）路线，授权架构设计先行

---

## 0. 执行摘要

**目标**：消灭页面 JS 与 DOM 状态之间的逐操作跨语言往返（trap→wire→Rust，实测 25-30x 税），把 DOM 状态搬进 V8 堆内——页面 JS 持有的是真实 JS 对象而非 proxy。Rust 侧（zero_dom/布局/渲染）退为订阅者：经既有 `DomMutation` drain 管线逐帧消费变更。

**核心架构决策**（详见 §4-§5）：

1. **JHD 内核 = JS class 层次**（`JhdNode`/`JhdElement`/`JhdDocument`…），固定 shape 字段，属性/子树/文本全在本地字段
2. **身份键过渡保留**：每个 JHD 节点携带 `__zwSel`/`__zwHandle`——未迁移的 legacy 行为域经既有 wire 通道以 sel/handle 寻址复用，**行为面不重写**
3. **写路径复用 drain**：JHD 写操作 → `DomMutation` 队列（复用 S-C.0/C.1 记录漏斗协议）→ 每帧 drain `apply_dom_mutations` → Rust doc/布局/渲染管线**零改动**
4. **读路径分域**：已迁移域读本地字段（零往返）；未迁移域走既有 wire；布局读（getBoundingClientRect/IO）保持同步 wire（升级挂账 §5.4）

**迁移模式**：kill-switch `ZW_JHD=0` 整体回退 legacy document；按域切片迁移（WPT 门 + 钉测守护），wire 税随迁移进度消失。

**验收标尺**（§8）：dom-bench 200k×4 属性读 186-200ms → **<20ms**；bilibili loadMs 多窗交错 A/B 目标 -1.5s 量级；全量失败集零新回归。

**风险 top**：proxy trap 语义面（expando/unscopables/named getter）在真对象上的等价实现；迁移期双世界跨域交互。缓解见 §7。

**第一步**：JHD 内核类层次 + 核心树操作域（appendChild/insertBefore/removeChild/childNodes）在 pin 测试环境（V8Sandbox + 钉测）落地。

---

## 1. 背景与证据链（为什么渐进微刀到不了）

全部数据来自本仓测量基建（2026-12-22~25 累积，见 `docs/learnings/performance/2026-12/2026-12-24-bilibili-image-wire-lazy-dom-shim-fast-paths.md`）：

| # | 证据 | 结论 |
|---|---|---|
| E1 | 逐操作 DOM 读税：ZeroWeb 186-200ms vs Chrome 5-9ms（200k×4 属性读，25-30x）；600k 次 `__zw_get_attr_handle` wire | 税在**每次往返**（trap→序列化→Rust→回程）。批量/缓存只是摊薄 |
| E2 | route ON（className flip）削 JS 忙 2.7×（3168→1174 ticks）但 loadMs 两批 8 对 A/B 无差异 | 微观优化要么落 settle 窗，要么在散布带内——**不碰架构的刀收敛上限锁死** |
| E3 | native top 符号化：V8 执行+GC ≈55%（Scavenger/Marking/**WeakMap Ephemeron** 密集）、zero_dom ≈22%、html5ever ≈12% | GC 压力源自 wrapper+WeakMap 补丁层本身；IC 全 megamorphic（KeyedLoadIC_Megamorphic top） |
| E4 | 段级分解：bundle 执行段（页面 JS baseline IC + rust wire）= load 关键路径主体 | load 窗由「页面 JS × 每访问跨语言成本」主导 |
| E5 | 三轮微刀否证（§5.2/§5.3/s81）+ 单窗 A/B 伪效应教训 | 渐进补丁路径已系统性证伪；测量纪律：多窗交错 A/B |

**根本矛盾**：页面 JS 是第三方产物（bilibili 3MB bundle），无法改造成批量 API；只要逐操作跨语言往返存在，E1 的税就在。唯一出路是**消灭边界**——DOM 状态与页面 JS 同堆。

## 2. 目标与非目标

### 目标

- **G1**：页面可见的 `document`/元素对象为 V8 堆内真实 JS 对象；已迁移域的属性/子树/文本读写零跨语言往返
- **G2**：Rust 布局/渲染管线经既有 drain 机制消费变更，行为等价（快照发布语义不变）
- **G3**：渐进迁移——kill-switch 可整体回退；每域迁移独立可验证（WPT + 钉测）
- **G4**：性能标尺见 §8（dom-bench <20ms；bilibili loadMs 多窗 A/B -1.5s 量级）

### 非目标

- N1：不重写页面行为逻辑（25 万行 shim 行为面按域**搬运**到新存储层，不重设计）
- N2：不新建 HTML 解析器（parse 仍由 html5ever host 完成，产物经既有 JSON deep 树物化为 JHD 节点）
- N3：不做 GPU 渲染管线（阶段 3，另行立项）
- N4：不做网络栈改造
- N5：迁移期不追求 JHD/legacy 双世界的跨域语义完备——跨域交互经身份键走 legacy 通道（§5.3），已知限制挂账

## 3. 现状架构（被替换的部分）

```
页面 JS
  │ 属性访问/方法调用
  ▼
shim proxy 层（part01-06，~17.7 万行）
  get/set/has trap：expando 表 + sel/handle 键解析 + pending world 补偿
  │ wire 回调（__zw_get_attr_lw / __zw_append_child / ...）
  ▼
register_callback 桥（callbacks.rs，~5000 行）
  │ Arc<Mutex> 共享状态 / mutations 队列
  ▼
zero_dom::Document（Rust 堆）── 布局（taffy）── CPU 渲染
```

痛点（对应 §1 证据）：每访问跨语言往返（E1）；proxy trap 废掉 V8 内联缓存（E3）；wrapper+WeakMap 缓存层的 Ephemeron GC 压力（E3）；pending world/墓碑/live collection 补偿机制是 wire 异步语义的衍生复杂度（part05 ~3.1 万行大部分）。

## 4. 目标架构

```
页面 JS
  │ 直接属性访问（零 trap、零往返）
  ▼
JHD 内核（JS class 层次，V8 堆内）
  JhdNode/JhdElement/JhdDocument/...：本地字段存储
  已迁移域：方法操作本地字段
  未迁移域：方法经身份键（__zwSel/__zwHandle）走既有 wire 通道
  │ 写操作 → DomMutation 记录（复用 S-C.0/C.1 漏斗）
  ▼
mutations 队列 ── 每帧 drain ──▶ apply_dom_mutations（Rust，零改动）
                                        │
                              zero_dom / taffy 布局 / CPU 渲染（零改动）
```

- **读路径**：已迁移域 = 本地字段（JS 堆内，IC 命中）；未迁移域 = 既有 wire；布局读 = 同步 wire（§5.4）
- **写路径**：统一 DomMutation 记录 → drain。Rust 是订阅者，不知道 JHD 的存在

## 5. 核心设计

### 5.1 JHD 类层次（hidden class 友好约束）

伪代码（接口定义，非实现）：

```js
// 字段声明顺序即 hidden class 链——构造时全量赋值、之后只写不增、永不 delete。
// 所有类禁用动态属性添加（API 面经 prototype 挂载）。
class JhdNode {
  constructor(kind, nodeName) {
    this.nodeType = kind;        // number
    this.nodeName = nodeName;    // string（恒定）
    this.parentNode = null;      // JhdNode|null
    this.childNodes = [];        // JhdNode[]（真数组）
    this.firstChild = null;      // JhdNode|null（与 childNodes[0] 同步维护）
    this.lastChild = null;
    this.previousSibling = null;
    this.nextSibling = null;
    this.ownerDocument = null;   // JhdDocument|null
    // 迁移期身份键（§5.3）；迁移完成后退役
    this.__zwSel = '';
    this.__zwHandle = null;
    this.__zwListeners = null;   // Map<type, fn[]>——events 域迁移点
  }
  hasChildNodes() { return this.childNodes.length > 0; }
  // …方法面见迁移域表
}

class JhdElement extends JhdNode {
  constructor(tagName) {
    super(1, tagName.toUpperCase());
    this.localName = tagName.toLowerCase();
    this.attributes = new Map();      // name(lower) -> value
    this.attrOrder = [];              // string[]——属性插入序（outerHTML 序列化需要）
    this.className = '';              // 反射缓存（classList 域迁移点）
    this.id = '';                     // id 索引注册点（getElementById O(1) 表）
    this.textContent = '';            // 仅文本直存；元素子树经 childNodes
    this.innerHTMLCache = null;       // 序列化 memo（mutation 时失效）
    this.styleMap = null;             // style 域迁移点
  }
}

class JhdDocument extends JhdNode {
  constructor() {
    super(9, '#document');
    this.documentElement = null;
    this.body = null;
    this.head = null;
    this.idIndex = new Map();         // id -> JhdElement（getElementById O(1)；mutation 维护）
  }
}
```

**hidden class 纪律**（NFR，实现审查项）：

- 字段只允许在 constructor 内按固定序初始化；运行期禁止 `obj.newField =`（审查：grep 动态赋值）
- prototype 方法挂载一次性完成（install 时），禁运行期改 prototype
- expando（页面随意加属性）是 dictionary mode 来源——**接受**（Chrome 同样如此），expando 落实例不篡改字段序（V8 自动处理）

### 5.2 与 legacy shim 的关系：域迁移表，不是重写

行为面 25 万行分两类：

- **存储访问**（wire 调用 + sel/handle 键解析 + pending 补偿）——迁移中**删除**
- **行为逻辑**（spec 语义：树操作规则/异常/DOMException/事件序）——**搬运**到 JHD 方法，输入从 wire 返回值改为本地字段

迁移域排序（按 bilibili 重要性 × WPT 覆盖）：

| 序 | 域 | 内容 | 主要 part 来源 |
|---|---|---|---|
| D0 | 内核骨架 | 类层次 + document 装载（bootstrap HTML → JHD 树）+ kill-switch | 新文件 js_dom_jhd/ |
| D1 | 核心树操作 | appendChild/insertBefore/removeChild/replaceChild/childNodes/parentNode/firstChild | part04 树段 |
| D2 | attributes | get/setAttribute/removeAttribute/id/className/attributes 迭代 | part03 attr 段 + part17 IDL |
| D3 | 查询 | getElementById（idIndex O(1)）/querySelector(All)（本树走查）/matches | part03/05 query 段 |
| D4 | text/HTML | textContent/innerHTML/outerHTML/insertAdjacentHTML（JSON deep 物化建 JHD 树） | part04 HTML setter 段 |
| D5 | events | addEventListener/dispatchEvent/监听器 store（`__zwListeners`） | part01/04 事件段 |
| D6 | style/classList | CSSOM face + classList（DOMTokenList） | part03 style 段 |
| D7 | CE/MO | customElements 升级链 + MutationObserver 记录 | part03 CE 段/part04 MO 段 |
| D8 | Range/Selection/Traversal | Range/TreeWalker/NodeIterator | part04 Range 段 |
| D9 | 其余面 | forms/tables/iframe…逐域按 WPT 覆盖排 | 各 part |

**每域迁移的统一手法**（以 D2 attributes 为例）：

1. JHD Element 实现 `getAttribute/setAttribute/...`（本地 Map 操作 + DomMutation 记录 + id/class 索引维护）
2. legacy 同名实现标记 `JHD_MIGRATED('D2')` 注释（保留不删——回退通道仍用）
3. WPT 该域子集 + 该域钉测转绿 → 域完成

### 5.3 迁移期兼容协议（双世界桥）

**未迁移域读 JHD 写入**：legacy 函数以 sel/handle 经 wire 读 host doc；host doc 由 drain 每帧更新；drain 前窗口内 legacy 读经 **lw（latest-wins）通道**（`__zw_get_attr_lw` 已消费 mutations 队列——既有语义）。结论：**零新增协议**。前提：JHD 写必须同步记录 mutation（本地写 + 队列 append 原子完成，与 S-C.0/C.1 同手法）。

**已迁移域调用未迁移功能**：JHD 方法遇到未迁移子功能（如 D1 树操作遇到 Range 对象）——经身份键调用 legacy 函数（`node.__zwSel` 参与通道）。限制：legacy 返回 wrapper 与 JHD 节点身份不同（`!==`）——挂账，逐域迁移消除。

**身份键维护**：JHD 节点 `__zwSel` 由 JHD 树位置派生（unique selector，同 `unique_selector_for_node` 语义的 JS 实现）；结构性变更时重派生（O(子树)，与现有逻辑同复杂度）。`__zwHandle` 仅在 legacy 通道需要时惰性注册（sel_handle_map 既有表）。

### 5.4 布局读（getBoundingClientRect/IO/offset 族）

保持同步 wire（读 host 布局）——语义与现状逐位一致，仅寻址从 proxy 换为身份键。升级路径（挂账阶段 2）：JHD 突变 → 布局失效标记 → 读时 dirty 则强制 flush（Chrome 强制同步布局语义）。

### 5.5 document 装载与 bootstrap

- bootstrap HTML（host 解析产物，既有 JSON deep 树 wire）→ JS 建树（D4 物化逻辑复用）
- `ZW_JHD=1`：bootstrap 装载 JHD document 以 `globalThis.document` 暴露；shim proxy document 不装载（省 bootstrap 成本）
- `ZW_JHD=0`（迁移期默认）：既有 shim document——零变化
- 页面脚本视角两形态差异 = 未迁移域行为差异，由迁移域表逐域收敛

### 5.6 kill-switch 与回退

`ZW_JHD`：未设/=0 → legacy（现状）；=1 → JHD document。回退粒度 = 整体（域级回退不提供——域间身份键耦合，域级开关复杂度大于收益）。JHD 代码全部位于新文件 `js_dom_jhd/`，legacy shim 文件不删（回退依赖）。

## 6. 迁移计划与验证

### 6.1 分阶段实施（每阶段独立可回退）

| 阶段 | 内容 | 出口判据 | 预估 |
|---|---|---|---|
| P0 | D0 内核骨架：类层次 + bootstrap 装载 + kill-switch + drain 接线（JHD 写 → DomMutation → apply_dom_mutations） | pin：JHD 树装载 + 写→drain→host doc 收敛；ZW_JHD=0 零变化 | ~1 周 |
| P1 | D1+D2+D3（树/属性/查询三域） | WPT 三域子集通过率 ≥ legacy 基线；dom-bench 属性读 <20ms 首验 | ~2 周 |
| P2 | D4+D6（text/HTML/style/classList） | bilibili 页面 JHD 模式渲染内容完整（快照 elements/pinia 校验同现有 bench 门） | ~2 周 |
| P3 | D5+D7（events/CE/MO） | 事件派发钉测 + CE 升级链 WPT | ~2 周 |
| P4 | D8+D9 逐域 | 全量 WPT 通过率 ≥ 基线 | ~2-4 周 |
| P5 | 性能收尾：GC 压力复测（Ephemeron 消失）+ 多窗 A/B（≥3 时段）| loadMs 多窗 A/B -1.5s 量级确认 | ~1 周 |

### 6.2 验证纪律（沿用既有 + 本 session 教训）

- 每域迁移：WPT 该域子集通过率不回退 + 该域钉测全绿 + 全量失败集零新回归（HEAD~1 交换法核验漂移）
- 性能声明：**多窗交错 A/B（≥3 个不同时段）**——单窗结论不采信（§6.5 伪效应教训）
- 无人值守构建/测试走 test-guard 资源守卫

### 6.3 回滚计划

- 迁移期：`ZW_JHD=0` 整体回 legacy（shim 文件不删）
- JHD 代码全部在新文件 `js_dom_jhd/`（engine crate 内新模块）——删除该目录 + kill-switch 即物理回退
- drain 管线与 Rust 侧零改动——回退不涉及 renderer/engine Rust 行为

## 7. 风险与开放问题

| # | 风险 | 等级 | 缓解 |
|---|---|---|---|
| R1 | proxy trap 语义面（has/deleteProperty/unscopables/named getter）在真对象上无 trap 等价 | 高 | 逐语义清单化：能用 getter/defineProperty 实现的挂 prototype；确需 trap 的少数对象（如 `document.all`）保留局部 Proxy 包装（仅该对象，非全树）——挂 D3/D9 域处理 |
| R2 | 双世界身份分裂（legacy wrapper ≠ JHD 节点） | 中 | 身份键桥（§5.3）；域迁移表推进即消除；跨域交互场景挂账清单随迁移维护 |
| R3 | 布局读语义偏差（上帧快照 vs 强制同步） | 中 | 阶段 1 保持同步 wire（零语义变化）；失效标记升级留阶段 2 |
| R4 | pending world 补偿机制的隐式依赖（live collections 假设 wire 异步） | 中 | JHD 树是同步真值——补偿机制在 JHD 域内自然退役；legacy 域照旧 |
| R5 | WPT 通过率基线未盘点 | 低 | P0 出口前完成（wpt-runner 现状盘点 + 基线记录） |
| R6 | 工程量超预期（>200% 触发紧急停止条款） | 中 | 域迁移表细粒度切片；每域独立出口；按域止损 |

**开放问题（不阻塞 P0 开工）**：
- OQ1：CE（customElements）升级链在 JHD 树上的 upgrade 时机语义——D7 域设计时定
- OQ2：`document.write` 流式解析与 JHD 树的接合——D4 域设计时定
- OQ3：worker/iframe document 的 JHD 形态时序——D9 域

## 8. 验收标尺（NFR）

| 标尺 | 基线（2026-12-25 实测） | JHD 目标 | 验证方法 |
|---|---|---|---|
| dom-bench 属性读（200k×4） | 186-200ms | **<20ms** | dom-bench.mjs 双引擎对照 |
| bilibili loadMs（多窗 A/B ≥3 时段） | ~4000ms（OFF） | **-1.5s 量级**（即 ~2500ms 附近） | 交错 A/B + bench_cdp 校验门 |
| WPT 通过率 | P0 前盘点为基线 | 每域不回退 | wpt-runner |
| 全量失败集 | 106F（engine，含远端漂移） | 零新回归 | HEAD~1 交换法 |
| GC 压力 | Ephemeron 密集（native top） | Scavenger/Marking 份额显著下降 | prof 符号化复测 |
| JS 忙（bilibili 11s 窗） | OFF 3168 ticks | 显著低于 ON 的 1174 ticks（wire 消失） | 同协议 prof 对照 |

## 9. 实施交接（Implementation Handoff）

**新文件清单**（engine crate）：

- `crates/engine/src/js_dom_jhd/mod.rs`——模块入口 + kill-switch（`jhd_enabled()`，读 `ZW_JHD`）
- `crates/engine/src/js_dom_jhd/kernel.js`——JHD 类层次 + install（JS，~初期 2-4k 行按域增长）
- `crates/engine/src/js_dom_jhd/mutation.rs`——JHD 写 → DomMutation 序列化 helper（复用 `js_dom_bridge::DomMutation`，selector 字段填身份键）
- `crates/engine/src/js_dom_jhd/tests.rs`——钉测（装载/树操作/写→drain 收敛/回退零变化）

**既有文件修改点**（最小面）：

- `apps/renderer/src/js_worker.rs`：bootstrap 处 `if jhd_enabled() { 装载 kernel.js + JHD document }` else 既有路径；mutations 队列/drain 复用不动
- `crates/engine/src/lib.rs`：`pub mod js_dom_jhd;`
- 既有 js_dom_shim/** 不动（回退依赖）

**推荐顺序**：mod.rs 骨架 → kernel.js 类层次 → bootstrap 装载（JSON deep → JHD 树）→ mutation 接线 → P0 pin → D1 域。

**首批提交建议**：P0 一个提交（骨架 + 装载 + drain 收敛 pin + kill-switch），钉测含 `ZW_JHD=0 零变化` 守卫。后续每域一提交。

**Spec Lint 结论**：结构检查通过（执行摘要/FR 映射/验收标尺/实施交接齐备）；R1-R6 与 OQ1-3 为显式未决项，不阻塞 P0（R5 在 P0 出口前闭合）。
