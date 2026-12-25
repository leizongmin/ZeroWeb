---
date: 2026-12-25
modules: style-system, engine/js_dom_shim, engine/js_dom_bridge
---

# gCS `:visited` 隐私泄漏跨双通道：单面修不翻绿，探针定界先行

## 问题

WPT css-color 两页 `relative/color-mix-currentcolor-visited-getcomputedstyle` 恒红：
`<a href="">` 内 `<span>` 的 `currentcolor` 引用把 `a:visited` 色漏进 getComputedStyle。
先修 native 面（style-system matcher 隐私门）后两页仍红，且 kill-switch
`ZW_VISITED_SELF_MATCH=0`（:visited 全引擎永不匹配）也不翻绿——红值根本不是
native 级联产生的。

## 根因

computed/gCS 值面有**两条独立泄漏通道**，只修其一必然不翻绿：

1. **native 级联**：`StyleSystem::compute_styles` 的 `:visited` 同文档臂
   （R5382，paint 面需要真匹配）被 gCS 咨询复用——gCS 桥代际缓存
   （`with_cached_document_styles`）与 handle 视图槽
   （`ensure_handle_view_slot_from`）的 compute 都在无隐私门状态下跑 matcher。
2. **shim JS 作者声明 matcher**：part01c.js `_zwPlainAuthorMatches` 把
   `:link/:visited` 同域近似为 a[href] 全匹配（"visited 历史不可查"旧注）。
   近似让 `a:visited { color: red }` 参与级联并按文档序压过 `a:link`——
   经 `__zwPlainComputed` qvMode 作者臂 → RCS `currentcolor` 代换链把 visited
   色直接漏进最终 gCS 回值。这是实测主源。

关键判别证据：native 隐私门生效（探针见 `privacy=true m=false` 的 compute）
后 Fail 仍在，且泄漏值来自 :visited 规则——说明泄漏不经 native 级联，
锁定 JS 通道。

## 解决

- shim 侧：`_zwPlainAuthorMatches` 的 `:visited` 臂永不匹配（:link 维持
  a[href] 全匹配＝未访问语义）。该 matcher 的消费方
  （`__zwPlainComputed` qvMode／`__zwPlainAuthorDecl`）全部是 computed 值面，
  paint 面走原生管线不经此，故"永不匹配"对全部消费方都是隐私正确解。
- native 侧：style-system 加 thread-local 深度计数＋RAII 守卫
  `gcs_privacy_pass_enter`，matcher `is_same_document_visited` 单点门
  （:visited 臂置 false、:link 臂经取反自动恢复全匹配）；gCS 桥两入口包裹，
  paint 管线不置位（R5382 reftest 面不回退）。
- 规范锚：Selectors L4 §18 privacy（getComputedStyle 须按未访问语义回值）。

## 诊断技巧：runner 子进程 stderr 不透传

testharness runner 每案把页跑在 WebView 子进程里，Rust 侧 `eprintln!` 探针
全部不可见（merge `2>&1` 也收不到）。可靠诊断通道是 **file-based 探针**：
探针点 append 写 `/tmp/<刀号>/probe.log`（带 `std::process::id()`），跑完读
文件。本次靠它一步定位：pipeline 8 次 compute visited m=true（paint 面，
正常）、`full` 1 次 privacy=true m=false（native 门生效）、两页仍 Fail →
第三条通道存在。

## 避免

- 隐私/安全语义修复先穷举"同一语义的多个实现面"（native cascade、shim JS
  matcher、UA fallback 臂），再逐面修；单面绿不等于语义收敛。
- runner 内核态排查直接上 file-based 探针，不走 eprintln。
