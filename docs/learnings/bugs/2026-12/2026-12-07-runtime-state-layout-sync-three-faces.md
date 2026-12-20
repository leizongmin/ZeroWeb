---
date: 2026-12-07
modules: engine,style-system,webview,wpt-runner
---

# 无 DOM mutation 的运行时态变化后，布局同步须按读形分三面承接；强制刷新须作用域门控

## 问题

刀k215（menulist 关态 UA display:none，evidence/2026-12-07-knife215-menulist-closed-display.md）引入的 popover showing 运行时态通道暴露：showPopover/hidePopover **不产生 DOM mutation**，`refresh_if_html_changed` 的 HTML 差分门恒 no-op——UA 注入生效后 render 与布局矩形快照滞留关态几何。且三族断言面各有独立时序，单臂无法全覆盖：

- clickOn（popover-utils）链：`await waitForRender()` 在 OFF 路径 rAF＝**微任务派发**（同 execute_script turn 内 resolve），页侧 gBCR 读与 showPopover **同 turn 级联**——探测环拍间刷新恒晚一拍，坐标已按关态零矩形烘焙。
- 直 JS `showPopover()`＋hoverOver：不走 test_driver 命令队列，命令批缝也不可达。
- 关态布局页外溢：命令批 resolve 前的强制 render 对 menulist 页是修复，对 popover-focus 族（`:focus`/`:focus-within` 边框 2px→5px 改变布局）是纯外溢——corner-cases P→F。

## 根因

1. `getBoundingClientRect` 真语义＝CSSOM View「rect 读须先 update the style and layout steps」（强制同步布局）；本引擎 rect 读走快照，快照只随 mutation 差分刷新——运行时态（只存 shim JS 栈/宿主回调的态：showing、modal、focus 后续同形通道）变化后快照失真。
2. 强制刷新臂（render＋快照）是**全局副作用**：render fresh-parse 重放的是 cached_html＋当前注入，对无关页面也可能扰动（focus 边框布局页实测翻转 P→F）。

## 解决（三面承接＋作用域门控）

1. **命令批 resolve 缝**（testharness.rs `sync_showing_layout_if_changed`）：test_driver 命令 resolve 前轮询态串，变化即推注入源＋`refresh_runtime_state()`——承接 send() 续体读形。**门控＝态的作用 tag**（UA 面唯一作用 tag＝menulist，showing 集含/刚含过才刷新）——外溢归零且零收益损失。
2. **gBCR 回调现算臂**（computed_style_cache.rs `runner_showing_rect_face_stale` 门）：bridge 态 ≠ 上次快照已承载集 → 开 pending-view 现算（视图 doc 注入态集；`bump_dom_view_gen` 换代失效；webview 刷新尾 `mark_runner_showing_snapshot_synced` 回写关门）——承接同 turn 直读形。现成机制：s423 pending-view 槽本就是「rect 读先 update layout」的既有实现，只是门此前只认 mutation pending 窗口。
3. **探测环拍间臂不做刷新**：拍间刷新晚于同 turn 读，实测零贡献；拍间只喂注入源。

## 避免方式

- 新增「只存 shim/宿主态」的样式相关通道（modal/popover/后续 interest 显示态等）时，默认按三面核：①同 turn 续体读（命令缝或 gBCR 现算臂）②拍间读（探测环喂源）③关闭/清态面（回写关门）。refresh_if_html_changed 的 mutation 差分门对这些通道恒 no-op，不要指望它。
- 强制 render 类修复必须问「这个刷新对不含目标 tag/态的页面改变了什么」；有全局副作用（fresh-parse 重放、focus 重置）就加作用域门控，先 solo 双臂对照再全量腿。
- 调试 runner 探测环类问题时记住：OFF 路径 rAF 是微任务派发——「await waitForRender()」不产生 host turn 边界。
- englib 失败名册提取用 failures 段（`awk '/^failures:/'`），`^test .* FAILED` 行在并行交错下漏计（刀215 实测 24F 只提得 11 行）。
