# 刀194 · 孙代 no-src iframe contentWindow 惰性物化（k122 路由 accessor 缺省臂咨询钩）＝wnp [[GetOwnProperty]] indexed 面修复

日期：2026-12-05。基线：HEAD `07d4689bf`（k193 收账后）；终判读 bin `d9e4d8f506c20654d61f9a25e5f500c6`（k194v2，确定性重建两次 md5 恒等）；HEAD 基线归因 bin `3d6778d78f4388d2acb40f05e75e0ef1`。锚日志：`/tmp/k192r-leg-webidl.log`（webidl 基线）、`/tmp/k194r-leg-webidl.log`（本轮 webidl 腿）、`/tmp/k194{id,pos,d3,iso-a,iso-b,iso-c,wnp}.log`（探针）。探针页五枚（zz-k194-id/topo/mat/d3/iso/pos）判读后已删、未入库。

## 1 · 根因链定谳（identity 探针 /tmp/k194-id.log）

wnp `[[GetOwnProperty]]` 面失败机制＝`appendIframeWithName`（测试 L240-246：`w.document.createElement('iframe')` → `el.name = name` → `w.document.body.append(el)` → 返 `el.contentWindow`）的孙代 `contentWindow === null`。探针五臂定谳三事实：

- **A 臂**：`w.document` 自身 `getOwnPropertyNames` **含** `createElement`（ownKeys 列出）但 `getOwnPropertyDescriptor` 返 undefined——**刀87/94 族 mask 层**（assert_inherits 链面：gOPD 过滤方法描述符、ownKeys 放行）；`w.document.createElement !== document.createElement`（功能读各域分派）；`getPrototypeOf(w.document) === Document.prototype`。
- **B/C 臂**：子文档 createElement 产物 `__zwIsMEl` **false**（非 `_zwMEl` 实体元素）、own 无 `contentWindow` accessor、原型（主 realm 共享 `HTMLIFrameElement.prototype` 双子）k122 路由 accessor 在案（protoCW=object）→ 读缺省 null。
- **D 臂**：主文档 createElement iframe 产物 `contentWindow` **非 null**——主文档元素 trap 路由器（part04 R115）拦截读取先于 k122 accessor 物化。

⇒ 唯一缺口：**子文档 createElement 产物无 trap 路由**，`contentWindow` 读落到 k122 路由 accessor 缺省 null；R115 物化机（frame key 簿记）对该产物形态不可达。k193 探针 C0「contentWindow===null」与 C1「`el.name` 读回真、gOPD own 槽在」两面同域闭合：`_zwChildLookup37` iframe 名臂机制本体在（名臂经 `_zwNameOf37` own-value-槽回退命中 k122 setter 写的 own 数据槽——k193 次要挂点「_zwNameOf37 IDL 读回第三回退」**无需**），null 值即 desc 缺席，物化后 desc 合成通路全通。

## 2 · 判读修正（Edit 1 错位回收）

首轮手术（part03 `_zwMEl` S7 own accessor 惰性物化臂，bin `aea75dc99…`）**打在不可达路径**：B 臂实证 createElement 产物非 `_zwMEl`，S7 arm 从未在其上执行（mat 探针 C0 `cw-null=true` 在 Edit-1 bin 上复现）。parsed-path（innerHTML 物化节点）才走 S7 arm；wnp 面走 createElement 双子路径。Edit 1 已回收（29 行还原，part03 回 HEAD 字节）。探针先行协议再次拦截错位手术（k193 数字键假说同族第二次）。

## 3 · 刀面（part05 +49 / part17 +15）

- **part05**（`_zwMakeIframeWin` 尾）：`globalThis.__zwK194MaterializeFrame(el)`——跨单元 globalThis 钩（part17 k122 机器独立单元，裸名跨单元＝运行时 ReferenceError，刀192 教训）。物化形与 R115 k3 no-src fallback 同构（no-src entry＋`_zwMakeIframeDoc('html','')`＋合成 key `_zwPlainFrame::p<seq>` 入 `_iframeDocCache`（刀120 plain 帧域不入宿主注册表）＋`_zwMakeIframeWin`＋`__r115SetWin`/`_zwCERegistry` 接线＋元素印 `__zwNestedEntry` 保 identity）。三门：已印走印；带 src/srcdoc 返 undefined（真实导航管线另案 FIXME）；未插入树（parentNode 链 walk 64 步无 nodeType 9/11 且 isConnected 假）返 undefined——spec browsing context 随插入创建，detached iframe 缺省 null 照旧。
- **part17**（`_k122Accessor` get 臂）：`mName === 'contentWindow'` 且钩在场时先咨询；返非 undefined 即用，否则缺省 null 照旧。主文档 iframe 读取被 R115 trap 拦截不到此臂，主文档行为零触碰。

## 4 · 验证

- **POS 探针**（/tmp/k194-pos.log）：`ins=true id=true det=true src=false gOPDtypeof=object gOPDval===true w=true e=false c=true`——插入帧物化＋跨读 identity 恒等＋detached null＋src 帧维持 null（FIXME 边界）；NPO desc 形恰 `assert_prop_desc` 期望（writable T/enumerable F/configurable T）。
- **wnp solo**（/tmp/k194-wnp.log）：`[[GetOwnProperty]]` F→P；`[[GetOwnProperty]] (visibility)` 恒 Pass。
- **webidl 腿 multiset 判读**（对 /tmp/k192r-leg-webidl.log）：456 行（含 2 枚在册探针页）；剥探针页后 F 集 10 对基线 11，comm 唯一差＝`window-named-properties-object :: [[GetOwnProperty]]` 移除，**ADDED=0/REMOVED=1 零迁移**。wnp 余 6F（[[Get]]×2/[[Set]]×2/[[Delete]]/[[OwnPropertyKeys]]）＝k193 定谳跨子测 realm 污染域不变。
- **电池**：englib 腿 4613P/5F（`test_event_proto_methods_native_overlay_r138`/`test_style_proxy_invalid_value_rejected_t54`/`test_treewalker_api_surface_r41`/`test_window_dialog_methods_r2979`/`wc_m1_ce_clone_initial_attr`——全 ⊆ k192 基线 10F 名册，余 5F＝websocket 族环境依赖本轮未现；**零新增**）；dom 腿 60,252 行 F 集 3=3 与 /tmp/k192-leg-dom.log comm **ADDED=0/REMOVED=0**、Timeout 4=4 恒等。bin md5 断言在册 /tmp/k194v2-battery-main.log。

## 5 · 新缺陷发现：innerHTML 含 iframe 标签＝进程级静默崩溃（k194-b 候选挂账）

k194-mat 探针 D3 臂（子文档 `body.innerHTML = '<iframe name="9"></iframe>'`）零字节日志 RC=1。三臂隔离（/tmp/k194-iso-{a,b,c}.log，bin d9e4d8f5）：a＝子文档 innerHTML **div** 正常完成（throw-dump 全文在案）；b＝**主文档** innerHTML iframe 零字节；c＝子文档 innerHTML iframe 零字节——**与文档域无关，innerHTML 赋值含 `<iframe>` 标签即杀 runner 进程**（初载 markup 解析路径不受累，语料在册页均走初载）。HEAD 基线归因：checkout 两刀面文件至 HEAD 重建 bin `3d6778d7…` 复跑 b 臂同形零字节——**先在缺陷，非本刀引入**（刀面文件回填后重建 md5 与首建恒等 d9e4d8f5，确定性域闭环）。修复域＝innerHTML 片段解析管线（宿主 Rust 侧 panic 或原生栈溢出嫌疑，未溯），独立刀面候选。

> **2026-12-05 k194-b 翻案订正**：上述「进程级静默崩溃」结论**作废**——零字节 RC=1 实为 corpus skip 规则（`webidl_case_skipped` 按 `source.contains("<iframe")` 滤页）把三臂探针静默滤空后空用例集 exit(1) 零输出的正常退出形态，页面从未执行；innerHTML 含 iframe 主/子文档两面真实执行均正常（setter-ok/物化/IFRAME）。完整翻案链与落地面见 [k194b 翻案证据](2026-12-05-k194b-innerhtml-iframe-crash-refutation.md)。
