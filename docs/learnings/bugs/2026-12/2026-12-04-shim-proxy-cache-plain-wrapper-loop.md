---
date: 2026-12-04
modules: zero-engine
---

# shim `_proxyCache`/复活表只准存规范 proxy——plain wrapper 入缓存即委托自环

## 问题描述

刀170 给 standalone canvas（`_zwMakeCanvas` plain object 工厂产物，非标准
proxy）补 remove/popover/offset 委托后，WPT
`popover-attribute-all-elements` 页在 canvas dir/wm 案整页挂死（968 tests
unreported）；二分钉到「canvas show→hide→remove→parent.appendChild 重挂」
后，最简 `document.createElement('canvas')` 都无法完成。inline 二次 remove
直接抛 `Maximum call stack size exceeded`。

## 根因分析

s393 不变量：`_makeProxy` 契约恒返 proxy，凡非 proxy 对象进入规范缓存，后续
`_makeProxy(null, h)` 取回壳自身，壳内委托体再调 `_makeProxy` 即无限自环。
刀170 实挂通道有两条，排查顺序相反：

1. **R4005 复活表（真凶）**：R52 purge 时 `_zwProxyWeakResurrect.set('@'+h,
   new WeakRef(_rv))` 的 `_rv` 是 remFlat 成员＝树记账对象。普通元素该对象
   恒为 proxy（零差异），canvas 家族是 `_recordHandleChild` 推入的页面
   plain wrapper。首次 remove 触发 purge（stash 壳＋删缓存），二次 remove
   时缓存 miss 经 WeakRef 把壳复活为规范对象 → 委托自环。
2. **R315 翻转（同族防御面）**：`_recordHandleChild` 重挂时把页面持有的
   对象翻转入缓存，守卫只探 own-`addEventListener`（R368 stub 家族印章），
   canvas 委托壳无该 own 键可穿透。本页形 re-append 时缓存已被 purge 删空，
   守卫短路未达（插桩 flip=0 实证）——但 append→re-append 未经理 purge 的
   序列仍可达。

排查教训：初判翻转后加守卫无效，插桩计数器（flip/skip）才定谳「翻转根本
没跑」；栈帧 bundle 行号需按 `js_dom_bridge.rs` 拼接序累加 `wc -l` 映射回
源文件（part01→part01b→part02→part03→…），V8 列号可分辨同行内两个调用点。

## 解决方案

- R4005 stash 优先取 `_proxyCache['@'+h] || _rv`（stash 时缓存条目还在，
  下一行才删）；普通元素零变化。
- R315 翻转守卫补 `globalThis._zwHandleCreateTag[handle]==='canvas'` 排除。
  注意：印章表只存在于 `globalThis`（工厂以
  `globalThis._zwHandleCreateTag = ...` 写入），脚本作用域裸标识符未声明，
  `typeof` 守卫恒 'undefined' 恒不触发——跨表引用必须走 `globalThis.`。

## 避免方式

给 plain wrapper 家族（委托壳/盖章 stub）新增任何内部调用 `_makeProxy` 的
成员时，先审计该家族可能进入 `_proxyCache`/`_zwProxyWeakResurrect` 的全部
通道（翻转、复活、其他回写点）；删除→重挂序列（testharness cleanup 常态）
会依次触发 purge 与重挂，两条通道都走到。
