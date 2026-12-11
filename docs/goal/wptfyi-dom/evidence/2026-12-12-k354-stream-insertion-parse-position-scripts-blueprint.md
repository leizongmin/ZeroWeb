# k354 刀蓝图：stream write 逐 kid 解析位 script 执行＋锚双判定位（stream-insertion-logic C 族 47F）

时间：2026-12-11 深夜发射，2026-12-12 凌晨收账。刀位：`crates/engine/src/js_dom_shim/part15-positional.js`（`_p15Flush` 插入循环＋`_p15WriteSink` 拒绝传播）。
spec：https://wicg.github.io/declarative-partial-updates/ （stream write 的 parser-inserted script 同步执行序）。

## 起点（k353 收账残面 + v1 页定形）

k353 收账时 `domparsing/stream-insertion-logic.html` 基线 **82P/71F**（HEAD 基线 bin zwpt-HEADBASE，md5 同 k353v5 c382a00a 字节域）。C 族「ref_node 位移 mid-chunk」矩阵 ~44F 为最大单簇。

v1 刀（2026-12-11 23:54，bin ea35b87a）落地主臂后 solo 页 **121P/32F**（+39P/−39F，0 新 F），剩 32F 定形中发现 8 形未翻（预期外）：removeElements subtree ×4、adoption agency ×4。

## 根因（单机制：整批落位后 flush 尾才执行 script）

旧序：`_p15Flush` 先把整批 inert kid 全部落位，flush 尾统一执行批内 script。批内 script（语料用 `window.remove_ref()` 等位移 ref_node）的副作用恒发生在**全部 token 落位之后**——写恒 resolve、位移后的 token 照插。spec 流式插入＝parser-inserted script 语义：script 元素插入即同步执行，阻塞后续 token 插入；位移后任何插入尝试（含消毒剔除 token 的解析、不产节点的杂散闭标签）都触发 invalid-reference-child 检查 → 写拒绝（轻中止：已落位节点存活）。

## 修法（`_p15Flush` 双判定位＋`_p15WriteSink` 拒绝传播）

1. **执行前锚复校**（逐 kid，物化前）：`_p15AnchorDead()` 判死 → `abortF` → 该 kid 永不物化（inert 断言面：CE 不构造、img 不装载）。
2. **逐 kid 解析位执行**：kid 落位后立即 `_p15EvalScripts(_collectScripts([kidF]))`（门同旧 flush 尾：runScripts 有效性＋连接性＋模板 contents 永不执行）。script 相对执行序不变（逐 kid doc 序＝旧 flush 尾 doc 序），仅相对后续落位前移＝spec 序。
3. **执行后锚复校**（k354 第二判定位，v2 补臂）：script 是**末位幸存 kid** 时检查位 1 不触发（script 后 token 已被消毒剔除/不产节点）。宽容语义按语料「no tokens follow → 无插入尝试 → 无错」钉形：①尚有后续 kid 或 ②head 内末个 `</script>` 之后存在非空白内容（杂散闭标签 `</b>` 面）→ abort；末 kid 且 script 后零内容 → 写 resolve（「moving ref back ... continue」宽容案，v2/v3 页 8 形实证不变绿）。
4. **拒绝传播**：`_p15WriteSink` 见 flush 返真 → `HierarchyRequestError`＋`__zwP15ParserAbort` 标 → `Promise.reject`（后续 write 走 WritableStream errored 态 storedError 重掷）；close 尾冲刷锚死弃余 kid 但 close resolve＝ FIXME spec-gap（语料无断言面）。

宽容形（「temporarily displaced ... restore」案）保形依据：判定位＝逐 kid 检查点而非位移事件位——同一 kid 子树内 script1 位移＋script2 复位在执行后检查位前完成 → 锚活流继续；跨 kid 的「位移后下一插入前复位」由检查位 1 的物化前时点保证。

## 回归面与 v1→v3 迭代

- v1（ea35b87a）：主臂（检查位 1＋逐 kid 执行＋拒绝传播）。solo 页 121P/32F。8 形未翻＝script 恒末位幸存 kid。
- v2（baabf9f3，树 5d4a9293）：补臂（检查位 2＋尾内容探针）。solo 页 **129P/24F**（v1 基础上 +8P/−8F 恰为 8 形全翻，0 新 F）。
- v3（6fa27296，树 8d056658）：注释补 spec 链接（字节级行为与 v2 恒等——页级 P/F multiset diff 空），落库绑定字节。

## 判读收账（待腿完跑落账）

- dom 全腿 vs 同轮 HEAD 基线 base-domparsing.log（2905P/502F/7T，k353 domparsing-neutral 复验）
- tt 保险腿 vs k352 冻结基线 /tmp/k352-work/testharness-trusted-types.log（2963P/19F/16T）

### v3 腿判读（2026-12-12 00:17 完跑，bin zwpt-K354v3 md5 6fa272966df8a5353087635afcbe8a4b）

- dom 全腿 vs 同轮 HEAD 基线（base-domparsing.log 2905P/502F/7T）：**2953P/454F/7T，dP=+48 dF=−48，changed=2/88，regression_rows=0**——target 页 82P/71F→129P/24F（恰 +47P/−47F）＋顺带红 `stream-html-reentrancy.html` 1P/20F→2P/19F（+1P/−1F，script 执行序前移的同语义增益）；F/T 行 multiset comm：base-only=48（47+1）/v3-only=0＝零新 F 零噪声。
- tt 保险腿 vs k352 冻结基线（2963P/19F/16T）：**2963P/19F/16T，changed=0/180 全恒等**。
- fix 落库 `f5fa5caab`（初 commit a17bf26ac，rebase 入兄弟 `10493a51d` xhr-ep 收账后推送；docs-only 邻座，引擎源码恒等，v3 bin 字节绑定不失效）。

## 残面（k355 交接）

solo 页剩 24F 四族：

- **表族上下文 script ×14**：foster parenting 4 案 ×4 位置＋rWCE document-element 1＋rWCE children-dropped 1（同批 foster 兄弟仍先落位；真解析位执行需引擎 parser 深项刀位——inert parse 内表族 token 的逐 token 执行语义）。
- **preposition 捕获 ×6**：「inserts before the first child at call time」×2＋「on a last child appends after children added later」×4——插入点驻留语义（call-time 快照 vs current-first-child），与 k348 prepend 写序臂同域。
- **adopting-target ×3**：mid-stream 文档收养后继续插 target 不跑 script。
- **cross-realm ×1**：WritableStream/HierarchyRequestError 落 this 的 relevant realm。
