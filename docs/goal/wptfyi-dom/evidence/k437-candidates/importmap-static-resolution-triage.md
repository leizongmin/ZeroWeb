# 刀k437 triage（定稿）：stream importmap 静态决议＋iframe 窗拓扑 2F（stream-html-defer-async-script test4）

- 日期：2026-12-18 · 席位：5582fc1f 续实例（k437 作者席）
- 语料：`domparsing/stream-html-defer-async-script.html` 子测
  `element.stream{AppendHTMLUnsafe,HTMLUnsafe}: streamed importmap registers and resolves specifiers for streamed module scripts`
- 失败形：两子测 `Error: timed out`（failOnTimeout(done.promise) 不决）。
- 结果：**solo 2F→0F**（evidence/k437-candidates/k437-solo-realpage-r1.log，双变体 Pass，
  其余子测零漂移）。

## 根因链（三层，逐层探针定位）

test4 流程：iframe 靶流式写入 importmap 元素（`{"imports":{"#streamed-dep":"data:..."}}`）
＋ inline module `import { value } from "#streamed-dep"; window.mapped = value;
window.done.resolve()`；close 后 drain（k435b deferQueue）经 s250
`__zw_compile_inline_module` 编译求值；done 桥与断言面挂 `iframe.contentWindow`。

1. **`__zw_compile_inline_module` 全新 registry 无 import map**（webview.rs s250 桥）：
   `#streamed-dep` 在 `resolve_registered_specifier` map 阶段 Miss → fragment join 伪命中
   自 URL → 取回失败 → 契约空态 → 元素 fire error → done 不决。修：closure 前
   `Arc::clone(&runtime_import_map)`，registry 创建后非空快照 `set_import_map`（与刀㊽
   三 resolver 同形——调用时点快照）。配套 `import_map.rs::is_empty()`（空 map 不入册，
   既有 None 路径零漂移）。
2. **`collect_module_deps_recursive` s87 裸 specifier 门先于一切 map 咨询**（决定性层，
   webview.rs）：`is_dep && is_bare → DepResolution` 直接失败，`__zw_importmap_resolve`
   已能解析的 `#streamed-dep` 在依赖收集处照样死。修：裸 specifier 先过
   `import_map().resolve_mapped(spec, parent_url)` map 阶段（Resolved→shadow spec 继续；
   Blocked/Miss→维持 DepResolution 语义）。用 `resolve_mapped` 而非 `resolve`：后者含
   asURL 回退，`#` 裸名经 fragment join 会被伪命中为自 URL（M10 探针实证）。
3. **drain eval 无跨文档窗绑定**（M12 定谳：`win-m12p=m12-importmap icw-m12p=undefined
   done-err=Cannot read properties of undefined (reading 'resolve')`——模块体
   `window.done.resolve()` 落主窗找不到 → TypeError → done 不决）。spec：模块
   settings object/realm 归属 importing document（单 isolate 共享全局，子文档 realm 以
   形参绑定承载——s339/s338 根因链同判）。修（part15 drain module eval 臂）：刀k380b
   classic 臂同形——`elC.ownerDocument.defaultView` 在场且非主 window 时
   `new Function('window','self','document', …)` 形参绑定 ＋ s339 双槽
   （`__zwActiveIframeWin/Doc`，体内嵌套动态 import 的 prelude 包裹在求值时读槽）＋
   finally 换回含槽缺席恢复（`_zwCallHandlerSwapBase` 同款纪律）。主文档面
   `defaultView === globalThis` → 既有 native eval 路径逐字节零变化。

## 修法面

- `crates/script-sandbox/src/import_map.rs`：`pub fn is_empty()`。
- `crates/webview/src/webview.rs`：`__zw_compile_inline_module` registry 快照接入；
  `collect_module_deps_recursive` s87 门裸 specifier map 阶段先行。
- `crates/engine/src/js_dom_shim/part15-positional.js`：drain module eval 臂跨文档窗绑定。

## 范围界定与挂账

- 静态页面载入面（webview.rs page_import_map 页载快照）保持不动；FIXME（静态图×动态
  注册）仍无语料目标。
- **M1 动态 import 挂死面**（探针 `import("#k437m1").then` 永不决，reg=1/ran 落但 dyn
  不达）——独立面，非本刀范围，另刀。
- **`import.meta.resolve` 探针-only 潜伏面**（M3：drain 求值模块体
  `import.meta.resolve` 抛错中止——`import.meta.url` 有（M6 Pass）而 resolve 缺）——
  语料目标（test4）不含 meta.resolve，另刀。
- part03 s250 动态插入 module 臂（`_zwScriptMaybeStartDynamic`）同样未接 k380b 跨文档
  形——无本刀语料目标，FIXME 记档。
- 探针页 M2/M12 窗身份断言已按修正后语义重写（icw 侧断言＋主窗负证＋promise.then 真
  决议跟踪替代 race-bounded 恒真缺陷）；归档 evidence/k437-candidates/probes/。
- 落库按双臂电池硬门 NEW-F=0（k435-battery.sh 模板）。
