# k367 勘形：stream-html-pending-text 25F 家族谱系与刀形

**2026-12-13 · k367 席（k365 刀/电池原席续任）只读勘形**。树零改动、零构建、零腿跑
（NOTICE-k367-seat HOLD 至 k366b 链落库）。F 构成取 `k365-new-dp.log`（NEW bin
c4117fc 链终局）；判读协议与 k365 同章（`^Pass|^Fail|^Timeout` 多重集 comm）。

## 1. 全谱系（26 测试＝25F/1P）

唯一 PASS＝`Element.streamPrependHTMLUnsafe()`（loop 族）——该绿面是全篇最强的
机制活性证明：T 创建 op 物化、`ap` 增量 op 消费（part15-positional.js:1650 臂
appendData）、liveMap 寻址、characterData 观测面、close 冲刷**全部工作**。
Rust 侧 op 生产面同样工作：`DomBuilder::append` 文本合并进尾随 Text 保 NodeId
（parser.rs:905-950，测试 :1860/:1898 钉面），跨 feed 同 fid 生长 →
`stream_walk_children` 发 `{"k":"T","fid","ap"}` 增量（parser.rs:724-736）。

失败按机制分七族：

| 族 | 测试数 | 测试 | 静态根因 | 定谳级 |
|---|---|---|---|---|
| A1 接收器尾随 Text 合并缺失 | 10 | AppendHTML ×2、textarea ×2、style、BeforeHTML、ReplaceWithHTML ×2、Text.streamAfterHTML ×2、AppendHTMLUnsafe | `placeNodeS`（:1403）恒插入新节点，无「落位前检查前邻/receiver 为 Text → appendData」合并臂 | 静态钉死 |
| C ShadowRoot 零物化 | 6 | ShadowRoot ×6 loop | `_p15Materialize` mockSurface 臂（:610-616）对 shadow 容器（nodeType 11＋host）raw mock 直返＝非引擎节点，观测面/物化面双缺 | 静态钉死（翻面形待探针） |
| D script 阻塞 flush 时序 | 3 | BeforeHTMLUnsafe(runScripts) 中段移除、HTMLUnsafe 阻塞 script、self-removing script resume | 会话同步 feed 无 parser 暂停：外部 script 加载期尾随文本照常解析落位（「not been parsed while blocked」反向断言死） | 静态定性（刀面大） |
| B data-state U+0000 | 1 | streamHTML() coalesce（首 chunk 数据面） | html5ever 0.38 data state `\0`→NullCharacterToken→树构建字面入串（tokenizer/mod.rs:428、tree_builder/mod.rs:2191）；spec＝parse error **ignore**（WPT 页 :44 期望 `"ab"`），RCDATA/RAWTEXT 已 FFFD 正确（tokenizer/mod.rs:798-806） | html5ever 源码级钉死 |
| E abort 回滚过杀 | 1 | Aborting streamHTML retains flushed | abort 显式臂与写拒绝错误臂共用回滚（:2024-2031 章）；spec abort＝已落位内容保留，仅弃 pending | 静态定性（语义分叉点待核） |
| A2 safe Prepend 独挂 | 1 | streamPrependHTML()（safe） | test 5 纯文本流、消毒判读对 text 恒 keep（part13-sanitizer.js:1699-1716）＝safe/unsafe 代码路径静态同构，无法静态解释单侧挂 | **探针定谳** |
| B′ template.content mock 观测面 | 1 | template.streamHTML() | 同 C 的 mockSurface 直返臂；mock 有 .data 但 characterData/identity 观测面未知 | 探针定谳 |
| ? After-Element fresh coalesce | 2 | Element.streamAfterHTML ×2 | fresh 插入＋跨 chunk coalesce 形与 PASS 的 PrependUnsafe 同构，after 位锚链差异未定位 | 探针定谳 |

10+6+3+1+1+1+1+2＝25 ✓。

## 2. 关键源码证据

- **A1**：`procOpS` 物化臂 :1877-1891 `placeNodeS(liveS, plc)`；`placeNodeS`
  :1403-1447 全臂（foster/parent/prepend/after/append）无 text-merge。spec 依据
  「append a character→flush pending text 合并进尾随 Text 经 replaceData」
  （https://html.spec.whatwg.org/multipage/parsing.html#flush-pending-text）——
  流前既有 Text（`container.textContent = "start"`）与首 chunk 文本的合并只能
  shim 侧补（Rust mock 树不含流前活子）。
- **C**：mockSurface 判定 :610-616 `container.nodeType === 11 && host != null` →
  `return kid`（raw mock）→ `placeNodeS` 对真 ShadowRoot appendChild(mock) 或
  catch 静默丢＝「1-vs-0」零物化。该臂为 k358 期 mock 宿主面引入，翻面须探针
  核真 ShadowRoot appendChild/createTextNode 路径。
- **B**：html5ever 0.38 为 crates-io 直依赖（Cargo.lock :2230，未 patch）；
  data state `\0` 分派 `emit_char('\0')`→NullCharacterToken→字面 `push_char('\0')`。
  修复候选＝`DomBuilder::insert_text` 层剥 `\0`（届时 run 内字面 `\0` 唯一来源
  即 data-state NULL——RCDATA/RAWTEXT/foreign 均已 FFFD）＝1 行 Rust；
  **超出本席认领域（part15-only）**，扩域先补 NOTICE。
- **E**：错误臂回滚章 :2024-2031「sink abort 显式臂与 sink write 错误臂（chunk
  toString 抛/锚死）共用」——显式 abort 保留 vs 拒绝案回滚两语义须分叉。
- **D**：spec 暂停协议（parser pauses at blocking script, flushes pending text
  first, resumes after）＝sink 级 feed 门控（script pop 时挂起、解析冻结、
  script settle 后续 feed），横跨 writer sink/执行时序，刀面显著大于 A1/C/E。

## 3. 刀形蓝图（待 k366b 落库后启动）

主刀＝**A1 合并臂**（10F 上限，单点 shim 修改，置换率最高）＋**E abort 分叉**
（1F，同文件小刀）＋**C 物化臂**（6F，探针先行定翻面形）。三者同在
part15-positional.js 本席认领域，与 k366b（part14:1601＋part04/05 attachShadow
key 域）零交集。solo 探针页 zz-k367-probe 五臂一次定谳：①A1 append-into-text
（逐 write 印 childNodes.length/data/records 计数）②safe vs unsafe Prepend 对照
③ShadowRoot 接收器物化面④template.content 观测面⑤After-Element chunk2 面。
B（Rust \0 剥离）与 D（暂停协议）按收益/风险顺延 k368+（扩域或独立刀）。

预期收益 dp 腿 +13~19P（A1 10＋C 6 视探针翻面形＋E 1；A2/B′/After 探针定谳后
并入）。
