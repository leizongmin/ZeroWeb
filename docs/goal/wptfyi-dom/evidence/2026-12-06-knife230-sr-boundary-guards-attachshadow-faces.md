# 刀 k230：SR 边界守卫＋attachShadow 双面（cloneNode/importNode NotSupportedError＋非 Element 门＋轻量路径 safelist）

- 日期：2026-12-06
- 语料：`shadow-dom/` 根页三页（Node-prototype-cloneNode / Document-prototype-importNode / Element-interface-attachShadow）
- 目标红键 6：cloneNode open/closed 2＋importNode open/closed 2＋attachShadow "Nodes other than Element"＋"non-safelisted elements" 2
- 结果：语料 solo 全绿（attachShadow 页 7/7 全绿）；钉面零漂移；电池双轮 GONE=6/NEWIN=0，见文末

## 根因谱：三个红键面

电池红键消息＋探针（zz-k230-probe，判读后删净）双轮定谳：

1. **cloneNode/importNode 四键（"did not throw"）**：测试经主文档 `document.createElement('div').attachShadow(...)` 建 SR＝trap 域产物，SR handle 同在
   `_fragmentHandles`＋`_shadowHandles` 双表。part04 cloneNode get-trap 臂
   branch 序 text→comment→PI→fragment——SR 落 fragment 分支被静默克隆
   （`globalThis.Node.prototype.cloneNode.call(_makeProxy(...))`）。
   `Document.importNode` 经 part06:11405 `copy = node.cloneNode(isDeep)` 委派，
   同臂传递同缺陷。断言 `assert_throws_dom('NotSupportedError')` 收到静默克隆
   返回值＝"did not throw"。
2. **attachShadow "Nodes other than Element"**：part04:2131 attachShadow
   get-trap 臂无条件返回闭包——comment/text 实例 `attachShadow === function`
   （探针实测 cm/tx=function；docFrag 同形）。子测首断言 comment 实例红即整
   子测红；document/DOMParser doc 面既有 undefined 不涉。
3. **attachShadow "non-safelisted elements"（canvas 独宗）**：探针显示
   img/input/table/button/video 全部正确抛 NotSupportedError（全消息
   "Shadow root cannot be created on a host which is not a valid shadow host
   name"＝part05 `_attachShadow` safelist 在 get-trap 路径正常工作），唯
   canvas attachShadow 成功且产物 SR 形为 `nodeName:'#shadow-root'`＋
   `host===cv`＝part03 R194b 轻量产物。根因＝刀113 standalone canvas 工厂
   fork（part05:14328+，plain 对象 `localName:'canvas'`/`nodeName:'CANVAS'`，
   无 get trap）→ `Element.prototype.attachShadow`（R194b）直落轻量路径，
   该路径有 namespace 检查（2284）但缺 safelist 检查。

## 修复面（3 编辑）

### Face 1 — part04 cloneNode 臂顶 SR 守卫

`_shadowHandles[handle]` 命中即 `_throwDom('NotSupportedError')`（part04
作用域既有 helper，17280/20494/20743 三处在用）。插入在 text/comment/PI 臂
之前＝arm 顶。spec dom#concept-node-clone（context object 为 shadow root 抛
NotSupportedError）。importNode 两键经 part06 委派传递修复，零额外编辑。

### Face 2 — part04 attachShadow 臂五表门

comment/text/PI/fragment/SR handle receiver 的 get 返回 undefined
（spec dom#dom-element-attachshadow：attachShadow 是 Element 接口成员，
非 Element 节点无此成员）。

### Face 3 — part03 R194b safelist 门

namespace 检查（2284-2288）之后、`var el194` 之前插入：host tag 经
`this.localName || this.nodeName` 解析（canvas 两字段在身＝part05:14316
实证），safelist regex＋custom element name PCEN bypass 与 part05
`_attachShadow`（9903-9932）同式镜像，抛同消息 NotSupportedError。
空 ln 回落不抛（同 part05 `_hostLn2926 && ...` 门形）。slotAssignment
TypeError 检查在其后＝spec attach a shadow root 步序（host 校验先于
init 枚举校验）。

## 验证

### 拼接体与 bin

- 拼接体（34 part 按 js_dom_bridge.rs include 序）`node --check` rc=0
- bin 重建 make 形单形状（`cargo build --release --bin` 无 `-p`，与电池
  make 通道同形——k229 双形漂移教训前置消解）：md5 `1d00f636b9041044a9cc15797ae7912a`
- 特征串 grep -a 断言：'Shadow roots cannot be cloned'×1、'Nodes other than
  Element should not have attachShadow'×1、`_hostLn194`×5、'not a valid
  shadow host name'×2（part05 原版＋part03 镜像）全嵌入

### 语料 solo（test-guard 包装，bin 1d00f636）

- Node-prototype-cloneNode：open/closed throws 2 键 Pass（翻绿）；元素侧
  "should not clone its shadow root" open/closed 保持 Pass
- Document-prototype-importNode：open/closed 2 键 Pass（翻绿）
- Element-interface-attachShadow：**7/7 全绿**——两红键翻绿＋五绿键零扰动
  （existence/TypeError mode/instance of ShadowRoot/double-attach throw）

### 钉面零漂移（solo）

| 钉面 | solo 结果 | 定谳 |
|---|---|---|
| imperative-slot-api | 15P/1F | 1F "Assigning invalid nodes"＝k228-s1/s2 双锚存量红 |
| reference-target/property-reflection | 2700P/1F | 1F ".labels"＝双锚存量红（时敏 wobble 族） |
| retargeting-focus-events/test-001 | 6P/0F | k229 增益完好 |
| dom/nodes/attach-shadow-realm-after-adoption | 5P/0F | R194b 起源页净（Face 3 直邻域） |

钉面路径勘误：imperative-slot-api 在 shadow-dom 根（非 untriaged/），
attach-shadow-realm 在 dom/nodes/，reference-target 在 tentative/ 下——
首射路径错跑空集（零行＝与崩溃同形信号，corpus-skip 记忆族），find 核实后重跑。

## 电池双轮判读

launcher（/tmp/k230-battery-launch.sh，flock 单例＋逐轮 md5 内嵌断言
1d00f636＋zz-k230-glob=0 门）；锚 k229-s1/s2 261 键。

### s1 判读（15:13:04Z→15:22:32Z，~9.4min）

- 计数：**P=17,330 F=241 T=10，ft 键 251**（make RC=2＝含失败面常态）
- 对 k229-s1 锚 comm 表面 GONE=10/NEWIN=0，闭合 261−10+0=251 精确

### 截断伪影筛除（判读纪律案例）

表面 GONE=10 中 4 键来自 declarative-shadow-dom-opt-in.html
（DOMParser/document.write/iframe/iframe, no sandbox）。核查：
该页 s1 只跑 **99/115 子测**（k229-s1 跑满 115，尾 4 行即此四键）＝页预算
尾部截断 16 子测，红键未及打印＝**假 GONE**。三证：①缺席形（无 Pass 无
Fail 行）；②页子测计数 99<115 尾部截断位；③轮 2 该页跑满 115、四键 Fail
在列。此四键 k227 期已 stash 仲裁裁定基座位移存量红（非刀域）。T 集双轮
恒等（10=10 diff=0）排除整页消失形。

### s2 判读与严格双轮闭合（15:22:32Z→15:31:06Z，~8.6min）

- 计数：**P=17,656 F=245 T=10，ft 键 255**（launcher EXIT=0）
- 对 k229-s2 锚 comm：**GONE=6 / NEWIN=0**，闭合 261−6+0=255 精确
- GONE 恰中六刀键：cloneNode 2＋importNode 2＋attachShadow 2，零 bonus
- **s1↔s2 ft diff=4 行**＝恰 s1 截断影四键（s2 有 s1 无；非刀键不稳）
- knife tally：6 键 × 2 轮＝12 行双 GONE 集恒等
- P 浮动 −622/+326＝页预算截断噪声已知带（k229 双轮 −762 同形），不入账

### census

GONE 6 键＝6 子测翻绿，按键数记账：**92,544 + 6 → 92,550，距 DC-3 校准线
≥94,093＝1,543**。

## 下一刀候选（余池盘点）

- reference-target 33（tentative/ 群＋property-reflection .labels 时敏键；html 流 k213 interestfor 域重叠＝碰头信号，保持让位观察）
- untriaged 29（styles/shadow-trees 群）
- declarative 25（含本刀筛除确认的 4 存量红＝DOCTYPE 基座位移族，需独立基座刀）
- htmlconstructor 18、registries 16、element-internals 14（锚内最大红页 element-internals-behaviors.tentative）
