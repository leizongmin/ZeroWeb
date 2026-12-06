---
date: 2026-12-06
modules: engine
---

# shim 判读面可达拓扑：innerHTML 产物走 plain 臂族，trap dispatcher 仅 trap proxy 可达

## 问题描述

刀k226（FACE 有效性聚合，ElementInternals-validation 2F）首版只修 part04 trap dispatcher 三臂（matches 伪类臂、form.checkValidity、k223 提交 funnel），目标页与探针十测**零行为变化**，且臂内 `data-k226dbg` 印记页内读回全 null——修复面根本不可达，等于没修。而同域写面刀（k222 Disassociation 等）修 part04 臂一直有效。

## 根因分析

双世界拓扑在**判读面**（伪类求值／约束聚合／提交激活门）与**写面**（[2026-11-15 写面拓扑](../2026-11/2026-11-15-shim-write-face-knife-dual-world.md)）不同：

- innerHTML 解析产物（querySelector/matches 调用方拿到的对象）的 matches、form.checkValidity、submit 激活三面走 part03 `Element.prototype` plain 臂族；part04 trap dispatcher 属性 getter 臂**仅 trap proxy（createElement 产物域，如 form-associated-callback / setFormValue 页）可达**。
- 「写面在 handle 世界」不推出「判读面也在 trap 世界」——每类 face 先定位可达臂再动刀。
- WeakMap 键身份是第二层陷阱：`_ceValidityStore`／`_ceFormStateVals` 的键＝页面侧 plain 对象；登记表 `_ceFaceLiveEls117` 成员可为孪生视图对象（k224「registry 不注册孪生」的对偶面），按登记表成员反查 WeakMap 恒 miss。

## 解决方案

- **可达性零成本判据**：在候选臂里埋 `data-k226dbg` 式印记，页内读回 null 即该臂不可达，立即换臂，不再扩写死臂。
- **身份敏感聚合一律同视图子树枚举**：`container.querySelectorAll('*')` 产物与调用方/WeakMap 键同视图恒等；登记表仅作「页内有实例」的空表零开销门（corpus 无 FACE 页常态零走查）。
- **双世界同构镜像**：定谳可达面后，trap 侧臂仍按同公式补齐（k223 `:disabled` 臂先例）——createElement 产物域的可观察行为依赖它。
- **计数多源不共享单刀面**：invalidCount 1/2/3 分别来自 form.checkValidity／reportValidity／submit 激活，三面各自需要 FACE 臂，缺一即页内某子测不闭合。
