---
date: 2026-12-23
modules: zero-engine, engine/js-dom-shim, renderer
---

# bilibili 前台页 30s 长任务定位：能力门缺项 + 每读探针 + form img 子树扫描

## 问题描述

`https://www.bilibili.com/` 对比 Chrome 的基线多次出现 30s 看门狗：worker busy 99%，
`ResolveAsyncCallback` 或 `Execute` 单臂 30000ms，导航后 `Runtime.evaluate` 快照超时；
页面内出现大量 `getElementsByTagName` 遍历、属性读宿主回调风暴。

## 根因

1. `IntersectionObserverEntry.prototype` / `ResizeObserverEntry.prototype` 缺默认成员。
   站点 polyfill 能力门检查 `'intersectionRatio' in IntersectionObserverEntry.prototype`、
   `'contentRect' in ResizeObserverEntry.prototype`，缺项时覆盖本实现，对所有目标反复
   gBCR/gCS，单个 debounce tick 420ms–1.5s，累积触发看门狗。
2. 原生 Event 构造函数注册覆盖了已装载的 shim 构造器：`new Event` 走 native 模板后，
   shim `_makeEvent` 的 `_zwEvD` 私有槽不再可达，`event.type` 读成 undefined，派发期
   inline handler 编译抛 TypeError，事件监听与资源 settle 失配。
3. `_zwPvHiddenByState`（popover 无盒探针）原本在元素 get trap 入口无条件求值，每次
   任意属性读都付 1–2 次宿主 has-attr/get-attr 回调；它只服务少数几何属性分支。
4. form named 的 img 最近祖先回退 `_zwK504SubtreeHasImg` 按 `childNodes` 递归扫整棵
   form 子树，每个节点多次代理属性读；named lookup 批次中放大成数千万次 get trap。

## 解决方案

- shim 与 `dom_bridge` 回落 polyfill 同步补齐 Observer Entry 原型默认成员（实例 own 值仍遮蔽）。
- `dom_bindings::event::register_ctor` 在同名全局已是函数时保留既有实现（bootstrap 序
  native 先 shim 后本就让 shim 构造器生效；未预定义的构造器仍装 native）。
- `_zwPvHiddenByState` 改为只在 `offset*/client*` 几何分支内按需求值；`_zwReadPopover`
  缺属性立即返回，去掉重复探测。
- `_zwK504ImgOwnerIsForm` 同身份域（sel↔sel / handle↔handle）改走
  `_zwIsAncestorOf` 上行父链（`__zw_parent` / `_zwNodeParent` 已含 pending 视图），
  仅跨身份域保留 legacy 子树扫描。
- named-access 候选名与 iframe 计数读取走直接宿主 attr / 先判 tag；canvas
  `decodeImageBitmap` 结果加有界 wire 缓存，img 同 URL settle wire 复用。

## 验证

- 定向测试：`test_s424_observer_entry_prototype_members`、`native_install_preserves_existing_shim_event_ctors_s424`、
  `test_decode_image_bitmap_wire_cache_reuses_and_stays_bounded`、`test_s421_pending_handle_rect_pseudo_chain_replaces_synthetics`、
  `test_popover_api_r3071` 均通过。
- bilibili CDP bench（renderer=cpu，带 CDP）：`loadMs=8131`、`dclMs=704`；
  `t15000ms` 与 `t25000ms` 两个 `Runtime.evaluate` 快照均成功（旧基线两者 timeout），
  `requestCount=287`。单次 30s 长任务消失，慢跳仅剩普通 fetch 续体 ~1.2s。
