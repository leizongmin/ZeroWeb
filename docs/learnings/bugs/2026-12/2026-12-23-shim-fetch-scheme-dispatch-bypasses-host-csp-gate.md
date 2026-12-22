---
date: 2026-12-23
modules: engine,security,webview
---

# shim fetch scheme dispatch 对 data:/blob: 直解绕过 host CSP 检查门

## 问题描述

WPT content-security-policy/script-src/wildcards-disallowed 语料断言 `blob:`/`data:` URL 不被 `script-src *` 放行：shim 侧动态 classic 臂（`_zwPrepareSrcScript`）对 in-shim 可直解的 scheme 走 fetch dispatch 直返，不落 host `__zw_fetch` 桥的 script 车道 `check_script` 门——CSP 政策对该类动态脚本恒失效。`filesystem:` 因落 host 桥反而被拦（放行面先到），形成「该拦的过、该过的拦」双面缺口。

## 根因分析

host 侧 CSP 检查点只挂在 fetch 桥车道上；shim fetch dispatch（part01 `_zwFetchSchemeDispatch`）为性能把 data:/blob: 在 shim 内直解成 `{response}`，检查门被旁路。任何后续新增的 in-shim 直解 scheme 臂都会复现同型旁路——门的位置依赖「流量必须过桥」这一隐含前提。

## 解决方案

在 scheme 臂消费点（而非 dispatch 内）补检查：classic 动态臂对 `/^(data|blob):/i` URL 在 fetch 前插 `__zwCspScriptSrcCheck(nonce, url, parser_inserted, creator_trusted)`，阻止走 SPV setTimeout(0) FIFO＋`_faEntry.ready/failed` in-order 排水（或 error 事件）双臂，与 module 臂既有契约（刀sdprop2）同形。判别要点：探针页用 `script-src *`＋filesystem: 单面先证判定链通（Fix A），再补 blob:/data:；全量 run A/B 用 `LC_ALL=C` comm 对 face-set 确认零回退。新增任何 shim 内直解/短路路径时，必须逐臂核对 host 桥上已有的信任边界检查（CSP/混合内容/SRF），不能默认「过桥才有检查」。
