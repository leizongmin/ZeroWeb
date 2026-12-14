# 刀k390 · sanitizer-in-adoption-agency 12F 族机制定谳与挂档（2026-12-14）

页面：`sanitizer-api/sanitizer-in-adoption-agency.html`（59 案，47P/12F）。
失败集：Testcase #6/12/13/14/15/18/20/29/43/46/48/55，全部 `replaceWithChildrenElements` 配置案。

## 根因定谳

引擎 setHTML 管线＝**先解析后过滤**（html5ever 全解析含 AAA → mock 树 → `_zwSanFilterList` 后置 rWC 解包＝保序就地 splice）。
现行 spec（已并入 WHATWG HTML，dynamic-markup-insertion.html §8.6 ＋ parsing.html §13.2.6）规定 setHTML **解析期消毒**（"sanitizes the markup as it is parsed"）：

- `replaceWithChildren` 目标元素在 create-element 时**不入树**，记入 parser 的 `insertion target redirection map[element] = (targetParent, referenceChild)`（parsing.html "To create an element for a token" switch）；元素仍推入 stack of open elements。
- 后续插入经 **adjusted insertion location** 解析 redirect map——rWC 元素的子内容直接落在该元素本应插入的位置。
- AAA（adoption agency algorithm）内置消毒钩子：furthestBlock 为 rWC 目标时 `lastNode = null`（克隆链不再收纳内容）＋`pendingRedirects` 收集并回写 map；克隆链成员为 rWC 目标时不 append lastNode；newElement 为 rWC 目标时同样只记 map 不插入。
- spec 注：`newElementParent differs from furthestBlock only if furthestBlock was replaced with its children, in which case furthestBlock has no children`——replaced furthestBlock 的子内容**留在原处**，不随 AAA 克隆链迁移。

## 实证（tc6 `<b><div>Text</b>` rWC[div]）

- 我们的 PRE（setHTMLUnsafe）＝`[b-empty, div[b[Text]]]`——与 Chrome 无配置解析一致（tc25 no-config dump 交叉验证）。
- 我们 POST（splice 解包）＝`[b-empty, b[Text]]`；语料期望＝`[b[Text], b-empty]`。
- spec 模型逐步推演＝`[bS[Text], b-new-empty]`：Text 在解析期直接落入 bS（div 从未入树），`</b>` AAA furthestBlock=div（rWC）→ lastNode 置空、克隆链空转，b-new（空）插入 root，EOF div 弃置。**与期望树逐位吻合**。
- tc12/14/29/43 同法推演全部吻合（Text 回填 subject 原链空壳、b-new 空壳落在 map 解析位、余下子文本随后；tc18 依赖 AAA 外层循环重复发 b-new 壳，循环出口语义另证）。

## 结论

分歧不在 unwrap 实现细节，而在**解析期 vs 解析后**两个不相交的管线语义：AAA 在解析期看到的树形不同（div 在场 vs 从未入树），克隆链壳与内容落位由 redirect map 决定，无法从后置树形可靠反推。

## 修复路径评估（挂档理由）

可行路径＝Rust 侧 html5ever TreeSink 实现 redirect-map（create_element 跳过插入＋append/insert 目标命中 map 时改道＋rWC 节点保持不入树），需把 sanitizer 配置穿入宿主解析调用并逐 sink 调用对账 spec AAA 钩子（pendingRedirects 回写、map 级联更新、text coalescing）。属结构刀（k347/k389 量级），影响全部解析面，需独立轮次规划＋全语料电池验证。
后置模拟（content 回填 subject 空壳＋空壳克隆占位）已推演 11/12 案可闭合，但触发检测依赖「E 是 AAA furthestBlock」的后置签名，与普通 rWC 内容无法可靠区分（假阳会破坏现 40+ 通过案），不采。

## 佐证工件

- /tmp/k389/probe1-v3.log（12 案 PRE/POST dump）、/tmp/k390-aaa.log（solo F 清单）
- spec 文本快照：/tmp/k390-dmi.txt（dynamic-markup-insertion §8.6）、/tmp/k390-parsing.txt（parsing.html AAA＋create-element＋adjusted-insertion-location）
- dat 期望树提取脚本：/tmp/k390-parse-dat.py
