---
date: 2026-12-21
modules: zero-engine
---

# 帧语境取宿主容器 URL：三个全局不可用，两通道可用

## 问题描述

referrer-policy gen 帧族（a-tag 等）中，锚导航的 Referer 计算需要「发起文档／宿主容器」的 URL。帧脚本语境（含 `_zwMElClick` 这类被帧内脚本调用的 shim 函数）下，多个看似等价的全局读取全部失效：导航 Referer 线上值出现 `"null/"`（`_zwUrlOrigin("about:srcdoc")` 得 opaque `"null"` 再拼 `"/"`），或静默拿到错误文档的政策。

## 根因分析

单 realm 模型下所有帧共享一个 QuickJS 全局，但三个「直觉全局」在帧语境都不可信：

1. **`globalThis.location`**：被活动帧换槽——帧脚本执行期 `globalThis.location.href` 返回帧自身地址（srcdoc 帧即 `about:srcdoc`），不是宿主页面地址。
2. **`globalThis.document._zwURL`**：`_zwURL` 印只在帧 entry finish 路径（`_zwFinishIframeEntry`）盖到帧 doc 上；主文档不是帧 entry，无印（undefined）。
3. **`_zwDocReferrerPolicy()`**：realm 全局单槽实现——meta 扫描有 `_zwRPStaticDone` 一次性锁存、结果落 realm 级 `_zwRPDynPol/_zwRPStaticPol`，帧文档自己的 meta 永不入读。

另外两个遮蔽陷阱：

- 帧文档元素走 `_zwIframeCreateElement` plain 字面量工厂（part05），不走 `_zwMEl`——`_zwMEl` 产物上的 own click 槽对它们缺席；R181 `setPrototypeOf` 所接接口原型链在 native-install 页是原生 FunctionTemplate 链，原型上的 click/dispatchEvent 对 plain 接收者抛 Illegal invocation。`if (!el.click)` 守卫会因原生链遮蔽而永不安装——需要 own 槽无条件覆盖。
- 静态创建的 scope 帧（gen 页面引导 iframe）走单 realm 旧形，帧 win 无 `__zwParentWin` 槽（该槽只在帧脚本语境导航的 flags 通道落位）；shim 函数（如 `_zwMElClick`）的 `globalThis` 恒为宿主 realm global，其 `__zwParentWin` 亦空。

## 解决方案

- 取宿主页面 URL 用 `__zw_get_page_url()`（runner 侧既有 helper，typeof 守卫）；或帧 win 的 `__zwParentWin` 链上溯（仅帧脚本语境导航创建的帧有槽）。
- 取帧文档自身政策：直接扫 `doc.getElementsByTagName('meta')`（doc 作用域），不依赖 realm 单槽 helper。
- 帧工厂元素补激活面：own 槽无条件落共享实现（`el.click = __zwMElClickFace`、`el.dispatchEvent = EventTarget.prototype.dispatchEvent`），不做存在性守卫。

## 验证

- srcdoc.meta/always 定向：修复前 Referer 线上值 `"null/"`（4F），修复后 `arm:ref,src=<宿主页 URL>` 且 4P（evidence/rptag2-probe13.log → probe14.log）。
- a-tag 族 458P/0F/0T（probe15）；全通道 run21 3799P 对 run20 3342P 净 +457（evidence/rptag2-run21.log）。控制面：docs/goal/wptfyi-network/master.md（二十）。
