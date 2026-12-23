---
date: 2026-12-23
modules: zero-engine, engine/js-dom-shim, renderer
---

# bilibili 收养身份错位与图片预取风暴：NodeId 跨文档复用、picture source MIME 过滤、同 URL fetch 合并

## 问题描述

`https://www.bilibili.com/` 对比 Chrome 时出现四类偏差：

1. `document.querySelectorAll('*')` 与 `document.getElementsByTagName('*')` 计数不一致，重复选择器条目大量出现；`document.querySelector('div.left-entry-main')` 返回父级 `div.left-entry`。
2. 页面图片请求数量远高于实际图片元素数，单个封面 URL 被重复请求 10 次以上；`Network.requestWillBeSent` 数量显著高于 `zero_net` 实际 HTTP fetch。
3. `document.images` 中多数图片 `complete:false`、`naturalWidth:0`，图片未正常 settle。
4. 首页大量属性读、contains/parentNode 读与 gBCR/布局重建拖慢脚本加载。

## 根因

- k233 收养表 `ADOPT_NODE_BY_HANDLE` 只保存裸 `NodeId`（slotmap 下标）。NodeId 在每次结构 apply / reparse 新建 `Document` 后独立编号，旧代 `NodeId` 在新代可能指向另一个完全无关的节点。`adopt_after_apply`、`adopt_live_sel_for_handle` 与 `BindHandleToSel` 沿用旧直绑后，收养 handle 被绑定到错误元素，fresh 选择器错位，并连锁导致 shim 元素集合重复与图片管线身份错乱。
- `extract_img_srcs` 将 `<picture><source srcset=...>` 的所有候选 URL 当成可预取资源，不检查 `source[type]`。bilibili 的 picture 同时声明 `image/avif` 与 `image/webp`；宿主解码器不支持 AVIF，AVIF 字节永远无法进入 `image_cache`，于是每次发布/渲染都重复发起同一批 AVIF 请求（`fetch_image_payloads_with_cache` 只跳过已入缓存或已发送成功的 key）。
- shim 图片装载在同一次 relevant mutation 风暴里会对同一元素/同 URL 多次进入 `__zwImgRunUpdate5277`。pending 守卫要求 `_imPl289` 为 loaded 才早退，首次未加载时每次重入都新发 `fetch()`；相同 URL 的并发图片元素也各自发请求。
- `__zw_contains` / `__zw_parent` 走未缓存的 `find_by_selector`；`_zwTrapGetBodyRef` 每次字符串属性读都执行 Node 常量 `hasOwnProperty` 以及（无 custom element 定义时仍执行）CE 原型 memo Map 查找。gBCR pending 分支每次克隆整份 HTML，并在缓存键里比较整段 CSS/entries 字符串。

## 解决方案

- 收养直绑改为 `(doc_instance, node_u64)`：注册点记录 `Document::instance_id()`；`BindHandleToSel`、`adopt_after_apply`、`adopt_live_sel_for_handle` 只在实例号与当前文档一致时使用直绑，否则回落当前代 drain/选择器解析；reparse 重锚显式传入新文档实例号。
- `extract_img_srcs` 在文档树和 `<template>` fragment 两处跳过 `type` 不在宿主支持 MIME 白名单（`source_type_supported`）内的 `<source>` 候选。
- shim 图片装载增加 `__zwImgFetchBlob5277` 同 URL 在飞请求表，按 URL + crossorigin + referrerpolicy + picture 通道分组共享一次 `fetch().then(blob)`，每个 run 仍独立进行 epoch 检查与 `createImageBitmap`；settle/失败后清表。
- `__zw_contains` / `__zw_parent` 改走视图代 memo 的 `find_by_selector_cached` / `unique_selector_for_node_cached`；get trap 增加 `_ce_registry_gen` 空 registry 快路与 Node 常量大写长度门；gBCR pending 分支直接借用锁守卫，缓存键中的 `Arc` 级联源改为 `Arc::ptr_eq`。

## 验证

- 定向测试：`adopt_direct_binding_does_not_retarget_node_id_in_another_document`、`editing_adopt_reverse_identity_and_detached_pruning`、`extract_img_srcs_skips_unsupported_source_mime`、`img_inflight_fetch_coalesces_same_url_r5277`、`test_s42*`、`test_element_contains`、`test_parent_selector_*` 均通过。
- bilibili CDP bench（renderer=cpu）：`querySelectorAll('*').length === getElementsByTagName('*').length`，`div.left-entry-main` 标签/类名正确；图片请求从 m47 的 311 降到 53–68，`requestCount` 139–169（Chrome 155 左右），图片 `currentSrc` 与 complete 状态收敛到 eager 图片为 `true`；`loadMs` 约 7.7–8.4s（Chrome 约 0.65s），剩余瓶颈集中在 V8 脚本执行、`ResolveAsyncCallback` 续体与 pending 视图全量布局重建。
