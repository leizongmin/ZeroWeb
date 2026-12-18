# dom 腿弥散残簇 triage（只读，2026-12-18 15:3x，rollover round 席）

- 性质：per-message 聚类 triage（m1-docel-facade-recon.md §残簇盘点附记点名的未展开面；
  与 k438 在飞刀面 part15/domparsing 域零接触，无树编辑、无构建、无语料探针）。
- 源绑定：k437 落库电池 a 臂（净 HEAD 冻结证据，k437 landing 已验「dom 腿与既有残池
  逐行恒等」）——`battery-fset-k437-a-dom.txt` md5 `980eb58f…`、
  `battery-k437-a-dom.log` md5 `08658123…`（evidence/k437-landing-battery/）。
- 方法：fset 123F 按页清点 → log 缩进感知提取逐 Fail 断言消息 → 按机制归族；
  原始提取件在本目录 `raw-{nodes,ranges,events,xpath,collections}.txt`。
- 总账：123F ＝ nodes 55 ＋ ranges 28 ＋ events 25 ＋ xpath 7 ＋ collections 4 ＋
  lists 1 ＋ idlharness 3，逐页清点闭合（各 raw 文件头部计数）。

## 族谱（按刀形得分排序：F 数 × 机制内聚 × 页跨度）

| # | 族 | F | 页 | 机制（log 消息实证） | 下刀注 |
|---|----|--:|---|----------------------|--------|
| 1 | events not-fully-active | 20 | 4 | removed iframe 内 EventTarget/window/Document/Element/handler/AbortSignal 的监听器在派发时照常运行（计数成倍 1→2、0→1 形）＋adopted-node realm sanity（`created in iframe's realm` 假阴）＋compiled handler 返 object 非 function。单机制＝派发 invoke 路缺「target 所在文档 fully active」门 | 首选。dispatch 热路径加门须防 #24/#25 形误伤（门挂 invoke 判定点，非 IPC 面）；keypress/passive 两单例同目录非本族 |
| 2 | namespaced 属性通道 | 19 | 5 | namespaced-attribute-mutations 10F（namespaced `style`/`slot` 属性被按裸名误读进 HTML 通道）＋getElementById-namespaced-id 4F（form 关联假阳）＋setAttributeNodeNS 2F（查找序）＋Document-adoptNode 2F（namespaced Attr 未随迁/重复）＋Element-tagName-adopt 1F（XML 文档 tag 改大写） | 主题一致（属性通道的 namespace 判别），但子面跨 style/id/slot/adopt 四通道——刀内按通道分 hunk |
| 3 | Range.expand 未实现 | 13 | 1 | `range.expand is not a function` ×13（word/sentence/block/document + shadow 含入/逃逸/UA shadow 语义） | 单 API 面加法刀（DOM Standard expand 算法）；shadow 边界判据为断言主体，注意 tentative 页名 |
| 4 | selector 面 | 20 | 15 页 | 三子形：①parser 收容缺口 7F（`:not(table p)`/`:scope in :not`/`:not(:has)`/`:is` 嵌套/`All-scope`/`All-multiple-not`——「is not a valid selector」或集合错）；②校验面 5F（comment-like 3F＋hyphen-prefix 2F——应抛 SyntaxError 不抛）；③匹配语义 8F（scope-change/host/parent-context/external-siblings/attribute-change/nested-nth-child 等） | ①②同属 selector 语法面可合刀；③每案独立根因另议 |
| 5 | xpath union detached | 7 | 1 | union（`|`）表达式中 detached/disconnected 操作数整体丢失（expected 2 got 1 形 ×5＋iterator 形 ×2） | 单页单机制：xpath 结果组装按连通性过滤/并集去重丢节点。注意该页另有整页 Timeout 行（wobble 观察面，F 行有真断言消息不受影响） |
| 6 | PI 面 | 6 | 2 | createProcessingInstruction 5F（非 ASCII target——À/‿/😀 等被「not a valid name」拒；XML Name 产式应收容 Unicode letter）＋processing-instruction-attributes 1F（PI data `a=">"` 在 `>` 截断——解析面） | 两子面同域分 hunk |
| 7 | Range tentative setup | 6 | 3 | `getRangeAt: index out of range` ×6（clone/extract/delete around-shadow tentative 共 3 页 setup helper 面——selection 基建页路径） | 先探 selection→range helper 链是否本引擎缺面；可能一修盖三页 |
| 8 | around-shadow Range 语义 | 5 | 2 | extractContents-around-shadow 4F＋cloneContents 1F——shadow host/unassigned text 的部分包含语义（expected 含 shadow 结构形） | tentative ①②之外的语义面 |
| 9 | Text/Comment sibling | 4 | 1 | NonDocumentTypeChildNode-sibling-element——Text/Comment 的 next/previousElementSibling 恒 null（mixin 未装或实现缺） | 小而干净；可作热身刀 |
| 10 | Range-mutations-normalize | 4 | 1 | Node.normalize 后 live range 边界未随合并文本补偿（ABBCCCDDDD 形） | 单页单机制 |
| 11 | window.event | 3 | 2 | 非 window 目标派发（AbortSignal/Performance）不置 window.event＋replaceable 复写位 | 单机制 |
| 12 | collections | 4 | 2 | detached-root-gc 3F（GC 后 length 翻倍——缓存/重建双计）＋live-item-removal 1F（removeChild null TypeError） | 两机制两案 |
| 13 | 杂单 | 9 | 9 | MutationObserver-overlapping-registrations 2F（重叠注册去重）、Node-normalize-2 2F（normalize×Range 边界）、post-connection-steps-shadow-tree 1F、ParentNode-properties 1F（document.children.item 缺）、DOMTokenList relList MathML ns 1F、keypress-dispatch-crash 1F（KeyboardEvent 类型收容）、passive-by-default 1F、idlharness 3F（unscopables fullscreen 多余键＋tentative IDL fetch ×2——语料侧缺接口文件，低优先） | 逐案另议 |

## 边界与后续

- 本 triage 是开工输入非验收目标（防 #37 伪影族）：上表机制列为 log 消息推定，
  开刀前仍须 per-page recon＋zz 探针定谳（先例：k438 recon→探针→修形）。
- a 臂冻结时点＝k437 落库（92dc8522e 域）；k438 落库后 dp 腿残池将 -12，
  dom 腿残池不受 k438 刀面影响（part15/domparsing 域与上表语料零交集，
  唯 ⑤ xpath 页面 Timeout wobble 见 memory interface-objects 族先例）。
- 顺位建议：k438 落库后下一 slot 按 ①→③→⑤ 开（20F/13F/7F 三单机制高值面）；
  ② 四通道刀与 ④①子面语法刀并列候选。本席不占刀号，认领请按撞号三查协议。
