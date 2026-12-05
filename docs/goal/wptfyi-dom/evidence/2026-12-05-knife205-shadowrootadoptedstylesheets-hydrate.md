# 刀205（s10k205）证据：shadowrootadoptedstylesheets 声明捕获＋import-map 解析装表＋shadow 域 CSS 接线——SRAS 族 22F→13F 净 +9P

日期：2026-12-05 ｜ 基线：k203 收编后 ｜ A 臂 bin `1a6b79ee3e08ffec2a265f129b70442b`（HEAD 同源重建；round1 A/B 用 round1 bin `049d4c3eb201bfb7c3a84191b1350684`）／**B 臂（终版刀面）bin `8d48ecd3d17002cd5947e759f0f0ecea`**（特征串 `_eSrasR` grep=1 断言过）

## 目标族与签名

`shadow-dom/declarative/tentative/shadowrootadoptedstylesheets/` 10 页，修前族计 22F：
basic 0P/2F、multiple 0P/2F、idl-absent-and-empty 1P/1F、idl-feature-detection 0P/1F、idl-reflection 0P/2F、clonenode 2P/9F、serialization 1P/3F、invalid-specifier 0P/2F（same-document 1P/0F 已绿、document-parse-crash 0 子测）。

## 根因（三缺口链，探针逐环实证）

whatwg/html#12339 声明式 `<template shadowrootmode shadowrootadoptedstylesheets="...">` 三环全缺：

1. **Rust 捕获缺**：`ShadowRootData` 无 `adopted_stylesheets` 字段，两处 DSR 物化点（parse-time `materialize_declarative_shadow_roots`／fragment `attach_empty_declarative_at`）不读属性 → 桥 JSON 无载荷；
2. **shim hydrate 解析缺**：`_zwDeclarativeShadowHydrate`（part05）无 adoptedStyleSheets 臂，DSR 存在也不装表；
3. **IDL 反射派发缺**：prototype 有 `shadowRootAdoptedStyleSheets` 访问器（R5432 块早期未建；round1 诊断阶段补）但 element Proxy **set 陷阱按名单派发**（part04:17581+），未列名 → 赋值落 expando own-property、属性不回写（zz-k205-probe3：attrAfter=null＋ownAfter=own-now；对照 shadowRootReferenceTarget 正常回写）。

## 刀面（7 文件）

- `crates/dom/src/node.rs`：`ShadowRootData` 增 `adopted_stylesheets: Option<String>`（None＝属性缺席不回写序列化；Some 含 present-and-empty 空串形）。
- `crates/dom/src/document/shadow.rs`：两物化点捕获属性，attach 后写入 ShadowRootData。
- `crates/engine/src/js_dom_bridge.rs`：`declarative_shadow_deep_json_doc` 元组 7→8 元增 `asas`（null/字符串）。**挂账**：工厂域 `shadow_root_entry_json`（sr 条目）未同步扩——两臂不对称。
- `part03.js`：R5432 块增 `shadowRootAdoptedStyleSheets` DOMString 反射（读写穿属性，''＝present-and-empty）；`_zwSrasScopeRecords` 缓存＋`_zwSsRecomputeExt` 推 shadow 域 scoped records（host 键→正文拼接，NUL 归 U+FFFD 防 `__zw_set_shadow_css_entries` 记录格式串染）。
- `part04.js`：set 陷阱派发门增 `shadowRootAdoptedStyleSheets`。
- `part05.js`：hydrate 臂——`asas` 空白分隔说明符逐个 `__zw_importmap_resolve`，`data:text/css,` URL decodeURIComponent 后 `new CSSStyleSheet().replaceSync` 装表，**按 URL 缓存共享 sheet 身份**（clonenode「同一说明符解析到同一模块表」判据面）；表集写入 `_zwShadowAdoptedByKey[rootHandle]`＋正文经 `_zwSrasScopeRecords`/`_zwSsRecomputeExt` 推 shadow 域 CSS（engine `collect_shadow_scoped_sheets` 按 host 选择器锚定）。**刻意不调 `_zwAdoptedPush`**（防 document 级 cascade 泄漏 light DOM）。FIXME：非 data: URL 需异步 fetch（ResolveAdoptedStyleSheets），现静默跳过。
- `part06.js`：`_zwSrasSheetByUrl`/`_zwSrasTextByUrl` 双缓存。
- spec：https://github.com/whatwg/html/pull/12339 ；shadow 域锚定 https://drafts.csswg.org/css-scoping-1/ 。

## 配对 A/B solo 判读（A＝stash 7 文件重建 HEAD bin，B＝刀面 bin；35 页 wc 18＋SRAS 10＋dom 7）

round1（bin 049d4c3e，slice-1 五面）：basic/multiple/idl-absent/idl-feature 即翻绿，但 idl-reflection 仍 0P/2F——probe3 诊断 set 派发门缺名；补 part04 后 round2（终版 bin 8d48ecd3，A 臂 `_eSrasR` grep=0 断言、恢复重建 md5 恒等复证）：

| 页 | A | B |
|---|---|---|
| basic | 0P/2F | **2P/0F** |
| multiple | 0P/2F | **2P/0F** |
| idl-absent-and-empty | 1P/1F | **2P/0F** |
| idl-feature-detection | 0P/1F | **1P/0F** |
| idl-reflection | 0P/2F | **2P/0F** |
| clonenode | 2P/9F | **3P/8F**（1 sanity 判据随共享 sheet 身份面翻绿） |
| serialization / invalid-specifier / same-document / document-parse-crash | 恒等（挂账域，见下） | 恒等 |
| 其余 wc 18＋dom 7 页 | 除 slots.html wobble（见电池节）外逐页恒等，零漂移 | |

探针页 3 页停车 `/tmp/k205-probe-backup/` 并移出语料（电池 PROBE-NOT-PARKED 门断言）。

## 电池（wc 腿，bin 8d48ecd3，22:20:38–22:29:12）

发射断言过：bin md5＋特征串＋探针停车门。EXIT=1（有 F 常态）。

**k203 电池 P=18352/F=449/T=10 → k205 P=17146/F=436/T=10**。F∪T 多重集 comm **GONE=13／NEWIN=0＝零 REG**：
GONE=9 真刀增益（上表 6 页）＋4 opt-in.html 行（**截断伪影**：opt-in P 110→88 前移截断、4F 未发射非翻面，判读按 P 降不按 F 消失）。ΔP=−1206 闭合：
gethtml.html −1193（电池 run 语境截断落位——3517→2324 超历史带 3357/3413/3517；**配对 solo A/B 定谳刀中性**：刀面 bin solo P=3496 vs HEAD bin P=3334，刀面反高）＋opt-in −22（同上截断）＋刀增益 +9。slots.html round2 solo wobble（32P vs 26P）经 3 抽 solo（26P/0F ×3）＋电池两侧恒等（26P/0T）证为并发争抢时敏伪影，刀中性。

census 刀键入账 **92,347＋9→92,356，距 DC-3 ≥94,093 剩 1,737**。

## 本地门禁

`cargo fmt --all -- --check` 干净；`cargo clippy -p zero-dom -p zero-engine --all-targets -D warnings` 干净（既有 callbacks.rs:7448 collapsible_if HEAD 既红独立修复）；zero-dom 单测 926 过/1 红＝`test_invalid_selector_form_fieldset_ancestors_r153`（**HEAD 既有红**，stash A/B 双臂同红实证；:valid 域属兄弟流刀184 邻域，不属本刀面）。

## 挂账（另刀域，本刀不扩）

- **serialization 3F**：序列化需回写 `shadowrootadoptedstylesheets` 属性（getHTML round-trip 面）；
- **clonenode 余 8F**：克隆树 DSR 重解析＋getHTML 往返＋iframe importNode 目的文档语义（slice 2）；
- **invalid-specifier 2F**：非法说明符面需 setHTMLUnsafe 路径 DSR gCS 通道（探针实证现 gCS color 读空＋CSSStyleSheet setter Illegal invocation——shim 无 `__zwHandle` 面）；
- **工厂域两臂不对称**：`shadow_root_entry_json` sr 条目无 asas 键；
- **非 data: URL 装表**：需异步 fetch，现静默跳过。
