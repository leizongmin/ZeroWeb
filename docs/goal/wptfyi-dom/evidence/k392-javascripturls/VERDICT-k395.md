# 刀k395 VERDICT — quirks-mode 5F：fragment 解析 quirks 继承（2026-12-15 01:5x）

## 根因定谳链
sanitizer-api sethtml-quirks-mode.html 5 脸全「expected `<p><table></table></p>` but got `<p></p><table></table>`」（首脸 compatMode Pass）：
1. 语料页无 DOCTYPE＝quirks 文档；`document.createElement("div")` 写 `<p><table></table>` 期望 quirks 行为（in-body `<table>` start tag 不闭 p）——spec tree construction「If the Document is not set to quirks mode … close a p element」。
2. 引擎非流式 fragment 解析（innerHTML/setHTML/setHTMLUnsafe 写链）恒 no-quirks：`parse_html_fragment_with_scripting` 族未把 context 元素 node document 的 quirks 种进 `ParseOpts.tree_builder.quirks_mode`（html5ever-local rules.rs:786 的 quirks 门读该 cell）。
3. WPT 页面域（proxy/handle 域）真执行链取证：setHTML/setHTMLUnsafe＝`_zwSetHtmlUnsafeImpl`→`_zwFragmentAddedUnsafe(html, handle)`；innerHTML control＝part04 proxy set→`_zwFragmentAdded(html, null, sel)`——两链 5 参调 `_zwMBuildBodyTree`，quirks 缺席。
4. 对照面：流式会话 `HtmlStreamSession::create` 已有 C5 传播先例（stream_session.rs:48 quirks 种子）；本次把同一传播接到非流式 fragment 入口族。

## 刀面（+9 文件）
1. **crates/dom/src/parser.rs**：`parse_html_fragment` / `parse_html_fragment_with_scripting` / `_meta` / `_materialized` / `_materialized_meta` 五函数 +`quirks_quirks: bool` 参数——`opts.tree_builder.quirks_mode` 种子（stream_session C5 同口径）＋产物 `doc.set_quirks_mode`（spec fragment parsing algorithm 步骤 4 mode 继承）。zero-dom 内部测试调用传 false 保原状。
2. **crates/engine/src/js_dom_bridge.rs**：`parse_html_subtree_deep_json` / `_unsafe` +quirks 参数（fragment 臂透传）；`replace_inner_html` / `_unsafe` / `insertAdjacentHTML` / `outerHTML` 写链从 `doc.quirks_mode()` 取值传；`child_nodes_json_full` foreign 臂 / `fragment_children_json` 回调域保 false（FIXME 挂账——回调域无目标文档句柄，foreign context 不入 in-body 行为等价）。
3. **crates/engine/src/js_dom_bridge/callbacks.rs**：`__zw_parse_html_subtree` / `_unsafe` 读 args[5] quirks（'1'='Quirks'）。
4. **shim part03.js**：`_zwMBuildBodyTree` +第 6 参 quirks（深臂透传 host）；`_zwFragmentAdded`（innerHTML sel/handle 域）＋`_zwInnerHTMLSet`（MEl plain 面）＋ShadowRoot setHTML/setHTMLUnsafe 降级臂三处取 `ownerDocument.compatMode === 'BackCompat'` 传 '1'。
5. **shim part05.js**：`_zwFragmentAddedUnsafe`（setHTMLUnsafe 引擎桥漏斗）＋R181 iframe/detached 工厂元素 setter 两处同款。
6. **shim part13-sanitizer.js**：mock 域物化臂（`target.ownerDocument.compatMode`）。
7. **tests/wpt-runner/src/reftest/reftest_scripts.rs**：签名适配传 false。
8. **常驻回归**：zero-dom tests_7_parser.rs `parse_html_fragment_quirks_table_keeps_p_k395`（quirks 嵌套/no-quirks 兄弟形/产物 mode 继承三断言）；语料页本身（sanitizer-api sethtml-quirks-mode.html）为常驻 WPT 面。

## 判读绑定
- B bin `2712a6bf0c3b05cadb36048131cd9484`：chain 头部 echo＝发射时盘上值（status_dirty=9 全本刀 WIP）；HEAD 333348a80 起跑。
- A 臂＝k392b committed 干净腿（k392b-san.log 3347P/44F/T6、dp 3296P/171F/T2、tt 2963P/19F/T16）。
- 电池链 /tmp/k395-battery.sh pid 2591841 detached，01:46:46 起跑 san→dp→tt guarded。
- judge /tmp/k395-judge.sh（md5 a1a61e09）。

## 结果
| 腿 | A（k392b committed） | B（k395 bin 2712a6bf） | 判定 |
|---|---|---|---|
| san | 3347P/44F/T6 | **3352P/39F/T6** | GONE-F=5 恰 quirks 页 5 脸全簇、NEW-F=**0**、ΔP 3347+5=3352 零残差、T 6=6 |
| dp | 3296P/171F/T2 | 3296P/171F/T2 | **cmp 空＝513386B 逐位恒等** |
| tt | 2963P/19F/T16 | 2963P/19F/T16 | **A/B 文件 md5 恒等（813d088a，475376B 逐位）**＝cmp 空、GONE-F=0、NEW-F=0、T 集恒等 |

- quirks 页 solo（发射前，bin 2712a6bf）：**6P/0F**（首脸 compatMode＋5 脸全簇）。
- zero-dom 常驻单测 `parse_html_fragment_quirks_table_keeps_p_k395`：1 passed（quirks 嵌套形/no-quirks 兄弟形/产物 mode 继承三断言）。
- workspace `cargo check` 全绿（签名加参调用面编译器指路收口）；`cargo fmt --all -- --check` 零 diff。
- 双 clone 并发记账：兄弟席 k393（clone zw3-k393，exe 8623228a）san 腿 01:51:46 起跑与本席 chain2 并发＝独立判读域无涉；本席 dp/tt cmp 逐位恒等（513386B / 475376B 双侧）证争抢未毒化两域；tt T 集 16=16 恒等（trustedhtml-unvetted 等 wobble 族页两臂同态）。
- chain1 腿名笔误记账：tt 腿误写 testharness-tree-construction（k392b 脚本 tt 实为 trusted-types）→ 零行 rc=1 VOID；chain2 换正名重跑 dp/tt 两腿（san 腿首跑有效），bin/树未动（HEAD 333348a80 / dirty 9 / bin 2712a6bf 双链头部 echo 恒等）。

## 挂账
- 全文档臂（ctxTag 空时 `<body>` 包裹全文档解析）的 quirks 推断基于包裹串 DOCTYPE（无 DOCTYPE→html5ever initial mode 恒 Quirks）——standards 文档 mock 域 ctxTag 空路径的 close-p 应生效面为既有潜伏缺陷（本刀语料域不涉，挂账不扩刀）。
- 回调域（`__zw_parse_html_child_nodes` / `__zw_parse_fragment_children`）quirks 传播挂账（FIXME(k395) 注）。
