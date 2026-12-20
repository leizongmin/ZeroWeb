---
date: 2026-12-19
modules: engine
---

# handle 域收集面对流物化内层的册缺盲区与双 handle 分叉数据源纪律

## 问题描述

真案 `stream-html-run-scripts-option.html` 案 B：target adopt 到他文档后流写
`<svg><script>…`，`target.querySelector("svg > script")` 恒 null（qSA 单
compound、qS 无命中）。流物化 svg/script 层明明有 `__zwHandle` 属性，
`_handleSubtreeNodes` visit 却看不见 script 本体。

## 根因分析

两个叠加机制，插桩路由定谳＋双源对质：

1. **流物化 wire 只给顶层子建 registry 册**。visit 序探针：P 层册=[内容
   text]（正常注册形态），svg/script 内层册=undef——`__zwHandle` 属性在而
   `_handleChildren` 册缺，script 本体只存在于 DOM 面 childNodes。查询路由
   （target sel=null → part04 handle 域分支）走 handle 收集面，收集不到内层
   元素子。qSA 侥幸靠 R517 MEl 区域并查捡回单 compound（链形保守不并），
   qS 无并查恒 null。手动 appendChild 后子册补挂自愈（n=2 vs n=5 对质）。
   注意册是初始化建**空数组**（truthy）不是 undef：`if (!kids)` 漏空册门，
   窄门须写 `!kids || !kids.length`。
2. **双 handle 分叉**：adopt/重挂后 wrapper 闭包持物化原 handle，而
   `__zwHandle` 属性已换代。`_wrapHandle(node.__zwHandle)` 重造 proxy 的
   childNodes 走新 handle 数据源（[#text] 分叉视图），原 wrapper 的
   childNodes 走正确子视图（['script']）——两源对质才显形。

## 解决方案

part05 `_handleSubtreeNodes` visit 增 `_hdExpandKids` 回落：册缺失/空/过滤后
零元素子三触发，沿**调用方传入的 parentInfo.proxy**（本层 wrapper）childNodes
展开（R140 handle-only 链，见
[视图成员基线门](2026-12-14-view-membership-sync-truth-for-identity-less-stream-nodes.md)
——childNodes 视图是流物化形态的同步真源），元素子以现 wrapper 入收集面，
有 handle 者续递归 visit。数据源纪律：**回落展开永远用调用方传入的 proxy，
禁 `_wrapHandle(__zwHandle)` 重造**——重造 proxy 在 adopt/重挂后指向换代
handle，视图分叉。窄门＝未注册形态才回落（注册制正常树零变化，全语料
GONE-F/NEW-F=0 实证）。

避免方式：handle 域收集面新增数据源时，先探针判别「属性在册缺」与「册在
内容错」两种形态（`_handleChildren[handle]` 直读＋visit 序打印）；涉及
adopt/重挂的路径，凡要重造 proxy 先对质原 wrapper 同名视图，分叉即数据源
选错。
