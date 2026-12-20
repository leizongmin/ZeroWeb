# 刀k360 · 流式移动账 MV op＋替换元素 np 延迟落位——AAR 反应序收口蓝图与判读（2026-12-12）

- 刀面：domparsing `stream-html-custom-element.html` 51P/8F → **55P/4F（+4P/−4F，newF=0 goneF=4）**；dom 全腿 3061P/346F/7T → 3071P/341F/7T，changed 3 页（目标页＋sanitizer-img-ctor 抖动增益＋zz-k360-probe NEWIN 6P/0F），**regression rows = 0**。目标页残 4F＝k359 递延面原样（B1r iframe realm WritableStream＋B2 DOMParser ownerDocument＋E×2 adopted mid-stream registry）。
- 刀体：两文件 +348/−18（`parser.rs` 移动账＋walk emit_p＋np 旗；`part15-positional.js` M op 消费臂＋np 物化臂）；终 bin `f88f58159f50aad24d30bc1225e97208`（fmt 落盘前构建；fmt 仅 struct literal 换行零行为，tt 腿 cargo build 0.19s cached 复用同 bin——字节绑定守住）。

## 1. 根因与刀面选择

k359 定谳 D 组 ×4（misnested `<b><div><my-ce></b></div>` AAR 反应序）：树形重放正确但移动反应零派发——`parser.rs` seen 表只发 unseen 节点（E/T/C），已见节点父变更（adoption agency 重排）永不重发，shim 活树不感知移动。

修法＝会话 op 协议新增 **M（move）op**：解析器侧记移动账，`stream_ops_json` 尾部追加 M；shim 侧 M 臂按规范移动语义（显式 removeChild 断连再 appendChild 重连）重放，CE 恰好收到期望六拍反应序（constructed→connected→disconnected→connected→disconnected→connected）。

对应依据：html5ever 0.38.0 `adoption_agency` 的 TreeSink 调用序列（remove_from_parent+append 对＝步 13.9/14、create_element＝步 15、reparent_children＝步 16、append＝步 17）重放为真实 DOM 移动恰好产出期望反应序。

## 2. 刀体

### 解析器侧（`crates/dom/src/parser.rs`）

- `DomBuilderInner` 新增：`stream_move_log: Option<Vec<StreamMoveEvent>>`（`with_stream_tracking` 时开启）、`stream_move_targeted: HashSet<NodeId>`（替换元素延迟落位标记）、`stream_move_placed: HashMap<NodeId, NodeId>`、`stream_move_pending_remove: HashMap<NodeId, u64>`、`stream_move_first_parent: HashMap<NodeId, NodeId>`；`struct StreamMoveEvent { ord, child, new_parent }`。
- `stream_take_moves()`：take＋换入空账（同 `stream_take_pops` 语义）。
- `stream_move_note_placement(inner, parent, child)` 静态函数（避免 RefCell 双借——append 外层 `borrow_mut` 窗口内不能再用 `&self` 方法）四分支：①子有异父＝真移动记 M；②pending 摘除闭合记 M（frameset-only 路径 pending 永不闭合＝零行为变化）；③targeted＝AAR 替换元素延迟落位记 M＋move_placed 标记；④其余记 first_parent（or_insert）。
- sink 钩子：`append`/`append_before_sibling` 的 AppendNode 臂（树变更前）调 note_placement；`remove_from_parent` 记 pending（`let ord = inner.token_ord;` 先读后插，避 E0502）；`reparent_children` 记逐子 M＋targeted.insert。
- `stream_ops_json`：**先排空移动账**（`stream_take_moves()` 在 `inner.borrow()` 之前——排空与共享借用冲突会 panic）再 walk，尾接 M op：`{"k":"M","fid":<child>,"p":<new_parent|"0"=片段根>,"to":<ord>}`。`to` 记账＝创建递增计数、M 取事件时当前值→同 token 内创建先于其后移动，shim 稳定排序载荷序＝sink 调用序。
- `stream_walk_children` 新签名加 `first_parent`/`move_placed`/`frag_root` 参数：条目 `emit_p` 首落位父覆写（first_parent≠结构父时以 first_parent 为准，frag_root 折 0）；E op 对 move_placed 条目加 `"np":1`。
- **np（not-placed）旗语义**：AAR 替换元素壳早落位会对其移入子树提前派发连接反应；np 条目 E op 只建壳入 liveMap，落位交给后续 M op——创建 detached＋M 承担连接。
- 新钉 2 测试：`stream_session_aar_moves_emit_mv_ops`（单写 3 M、唯一 np、M0.to<newb.to）、`stream_session_aar_moves_two_chunk`（首写零 M、次写 3 M＋1 np）。

### shim 侧（`crates/engine/src/js_dom_shim/part15-positional.js`）

- procOpS M op 臂：子寻 liveMap（miss 且 inPay 未判死→defer）；redirect 链解父；`p:0`→st.container；父 stash→drop 记账；规范移动＝`mvOldPS.removeChild(mvChildS)`（try 包裹，旧父可缺）再 `mvParentS.appendChild(mvChildS)`——断连/重连各派发一次 CE 反应。
- np 旗臂（物化后）：`np===1` 时只入 liveMap、跳过 placeNodeS/inserted push；消毒判读/script stash/锚死检查仍在前序路径不受影响。

### 零行为变化面

- 非 stream 会话：移动账恒空（`with_stream_tracking` 才开启），批解析面零触碰（探针 D-d 对照过）。
- `close` 尾 `document_ops_json` 独立走查＝首见终树位、无移动史角落，既有行为不变。

## 3. 判读（dom 全腿，同窗同语料，bin f88f58159）

judge（基线 `/tmp/k359-work/dom-NEW.log` 3061/346/7）：

```
TOTALS base P/F/T = 3061/346/7  new P/F/T = 3071/341/7
  domparsing/stream-html-custom-element.html: 51P/8F -> 55P/4F  (newF=0 goneF=4)
  domparsing/stream-sanitizer-img-ctor.html:  72P/3F -> 72P/2F  (newF=0 goneF=1)
  domparsing/zz-k360-probe.html:               0P/0F ->  6P/0F  (NEWIN)
regression rows (new Fail keys): 0
```

- **确定性增益＝目标页 +4P/−4F**（D 组 misnested AAR 反应序 ×4 全收，残 4F＝递延面 B1r/B2/E×2 与 k359 §1 一一对应）。
- sanitizer-img-ctor +1P/−1F＝**抖动增益非刀面**：两轮该页都有页面级 Timeout 与 `Unhandled rejection "Error: timed out"`，rejection 归属子测抽签不同（k359 抽中 `Control check for streamPrependHTMLUnsafe`，本轮未抽中）——同整页 Timeout wobble 族，不计入刀收益。
- 探针 6/6 PASS（`evidence/k360-probes/probe1-r2.log`；probe1 首轮 D-d 用 `t.add_cleanup` 无 `t` 参数笔误假红，修后全绿）。D-a 单写/D-b 两写/D-c Unsafe 无 options/D-d 静态对照/D-e safe streamHTML/D-f streamAppendHTMLUnsafe 全部断言六拍反应序＋终树恒等。

## 4. 保险验证

- zero-dom lib：944P/0F（含新钉 2 测试）。
- tt 保险腿：**2963P/19F/16T——对 k359 账面逐位恒等**（changed pages 空、regression rows=0；k355..k360 五连轮 tt 恒等谱承；守卫 EXIT=2＝腿内存在 F 的既有退出码）。
- engine lib：4640P/39F——39 失败名对 k359 基线名单 `comm -3` **空＝家基底逐名恒等**（k359 §5 同章，k294 账面 39F 承）非本刀造成。
- fmt `cargo fmt --all -- --check` 干净（两处 struct literal 换行）；clippy `-p zero-dom -p zero-engine --all-targets -D warnings` 零告警（42.92s）。
- 探针页 sweep 出语料，副本＋日志入 `evidence/k360-probes/`。

## 5. 挂账（下一刀候选）

- **E×2**：adopted mid-stream registry——翻 ownerDocument 已对但反应零派发＋物化 docK fallback 主文档；M op 落地后重勘（可能同域缺口收窄）。
- **B1r**：`iframeWin.WritableStream` per-realm 窗构造器暴露缺口。
- **B2**：DOMParser 文档 `ownerDocument` getter 域（与 E1 同根：plain-world ownerDocument）。
- **深链 AAR**：html5ever 13.9 多重格式元素重建的多重 reparent 深链（超出当前语料需求，移动账已记逐子 M，重放路径未探针验证）。
- 跨流挂账承 k359 §4：DSR 43/6＋sanitizer 300/38＝−18P/+18F（k298 模板 contents 槽刀所致，BASE 在席），本刀 dom 腿 regression=0 不涉。
