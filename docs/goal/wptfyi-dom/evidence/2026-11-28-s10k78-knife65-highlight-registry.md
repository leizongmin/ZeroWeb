# s10k78 刀65：CSS Custom Highlight API 地基＝高亮 19F 清翻（Highlight Set-like＋CSS.highlights registry＋highlightsFromPoint 命中面）

- 日期：2026-11-28（UTC 02:44 chain78 发射）
- 基线：chain77（刀64 后 dom 失败行 55＝Fail 45＋Timeout 10；bin `87e45ed4c374`）
- 刀体：单文件 part06.js（OpaqueRange 块后追加 Highlight/registry/fromPoint 面），bin `98d4038d7b7d`（发射锚断言＋链尾 md5 恒等）

## 判定（chain78，02:44:49-03:02:19Z 四腿 17m30s，链尾 md5 `98d4038d7b7d`==EXPECT_BIN 恒等）

- **san 773P/5F** 恒等（已知基线构成；rc=2 既有常态）。
- **dom 失败行 55 → 36＝Fail 45→26＋Timeout 10 恒**：multiset comm **ADDED 0**、REMOVED 恰 19＝highlight 8F＋highlightsFromPoint 11F。
- tentative Pass 170 → 189（恰 +19，其余 tentative 行零变化）；dom P 总量 57,725 → 57,806＝+81＝目标 +19＋其余 +62（既有页预算截断浮动带，F 构成恒等排除）。
- **tt 2290P/14F/18T**：F/T 集恒等＋Pass 多重集 md5 逐字节恒等（`3f6d0b180a89…`）。
- **ref 725/725**（Layout 521/521＋Text 204/204）恒等，0 Error。
- **census：+19 → 84,729，距 DC-3 校准线 ≥94,093＝9,364**。
- OR 残账刀后＝散池 26F＋T 10＝36。

## 结构定谳（pre-fix solo＋FORCE-DUMP 探针）

- pre-fix solo（`FILTER=OpaqueRange-highlight`）**19 Fail 恰两页全量**（highlight 8＋highlightsFromPoint 11）＝`new Highlight` undefined→ReferenceError 逐测试 Fail 形（非页级 Timeout）。
- 探针（zz-k65-probe，FORCE-DUMP 两臂）定谳几何地基三面：
  1. **span 几何处零**——light `span#text` gBCR=(0,0,0,0)、gcrs=0；shadow 内 span 同。宿主布局 rect 在 testharness 页缺席、R34xx 文本几何注册不覆盖 innerHTML 解析产物（textContent=/data= 写通道才注册）→ DOM Range gBCR/gcrs 全零。
  2. **OpaqueRange 局部几何正常**——light (0,0,48,20)、shadow textarea (0,0,124.8,20)＝`_zwOpaqueRangeControlBox` 行模型（刀62/63 面）不依赖宿主布局。
  3. **shadow 门可用**——`attachShadow` root nodeType 11＋`.host` 恒等；mEl textarea/span `parentNode` 爬链 top root＝shadowroot（light span 爬链＝document）。
- 命中模型定案（自洽优先）：**OpaqueRange 用行 rect 内域谓词**（x/y 严格内域——语料取点恒 rect 中心；断连/死条目 rect 空天然不命中；零域边界点 (0,0) 不误命中）；**DOM Range 用 startContainer 容器元素 gBCR 同源面**（语料以 `span.getBoundingClientRect()` 中心取点＝同一调用恒等，harness 语境零 rect 时取点 (0,0) 落原点包含面——边界含谓词）。
- highlight.html 收缩断言（disconnect/remove→collapsed＋has 保持）＝刀62 死条目机械既有面（`_k61Elaborate` remove 断祖链判死→offsets (0,0)），零新刀面。

## 刀面（part06 单文件）

1. **`globalThis.Highlight`**：varargs 构造（OpaqueRange/DOM Range 混收，`Object.create(Highlight.prototype)`）＋Set-like 成员面 `has`（indexOf 身份）/`size` getter/`delete`（splice 返 boolean）＋`priority` getter/setter（缺省 −1＝spec 默认）。
2. **`CSS.highlights` registry**：有序 named map（`_zwHlRegistry` [{name,hl}] 插入序）——`set`（同名换值保位）/`get`/`has`/`delete`/`clear`。
3. **`highlightsFromPoint(x, y, options)`**：注册**逆序**迭代→每 highlight 收命中 ranges→命中面三闸（shadowRoots 门：条目宿主树 top root nodeType 11＋host 不在 `options.shadowRoots` →剔除；OpaqueRange 死条目剔除＋行 rect 内域；DOM Range 容器 gBCR 包含）→`entries.push({highlight, ranges})`→**priority 降序稳定排序**（V8 sort 稳定＝同 priority 保逆序迭代序＝后注册先，语料「registered last comes first」断言面）。
4. shadowRoots 门先于命中检测（shadow 两用例「without→0／with→1」双断言形）；DOM Range 无容器/gBCR 通道条目剔除。
5. 渲染集成挂账：真 Chromium 语义＝绘制层高亮几何（paint-stage collection），本刀命中面走既有局部几何；跨节点 Range 逐字形几何（R34xx shadow innerHTML 通道）FIXME 挂账，接入后换 `_zwRangeClientRects` 精确面。

## 验证（solo）

- 拼接序 29 part 全量 concat（js_dom_bridge.rs include_str 顺序）`node --check` OK（10,524,482 B）。
- post-fix solo：highlight 页 **8P/0F**＋highlightsFromPoint 页 **11P/0F**（rc=0）；tentative 家族全量 **195P/0F/0T rc=0**（几何/交互/programmatic/validation/range-updates 零回归）。
- 探针页判读后已删。
