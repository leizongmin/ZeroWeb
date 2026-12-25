---
date: 2026-12-26
modules: engine,webview,wpt-runner
---

# 宿主回调注册窗先于前置探针——shim 守卫判否落终态中毒

## 问题

wptfyi-html dom 腿 `Document-createElementNS.html` 390F ＋ `Document-createElement.html` 98F 单根因：`<iframe src="/common/dummy.xml">` 网络源子帧的 `contentDocument` 恒 fallback 形（`contentType=text/html`、`documentElement.textContent` 空），前置断言全数失败。页面脚本期直调 `__zw_fetch` 却能拿到完整 wire——同一次运行内「不可见又可见」。

## 根因

两层叠加：

1. **注册窗口**：webview 的 `__zw_fetch` 等宿主回调在 `run_page_scripts_impl` 内注册（且依赖 `fetch_handler` 配置），而 prepare 阶段的渲染探针（`__zwCollectIframePaintDocs` 宿主注入单行脚本）**先于**它执行。探针经 `_zwPaintDocOfFrame` → trap get `contentDocument` 触达 `_zwLoadIframeEntry`，此刻 shim 内 `typeof __zw_fetch === 'undefined'`，同步加载臂守卫判否，落 no-src **终态** entry（url 已记账＋空 doc）。entry 一旦终态，后续所有升级臂都不再认领，getter 兜底臂把 fallback 形物化定型。
2. **诊断假象**：runner 的 strict 车道页面脚本走 SCRIPT 直编译，**不带** `__zw_begin_script` wrapper——shim 内嵌 begin 记账抓到的全部记录都来自 prepare 期 executes，会误读成「页面脚本期回调不可见」。页面脚本期的真实可见性要用页内裸 `typeof` 探针（多生命周期点＋直调）取证。

## 解决

守卫判否**不落终态**：no-src 分支对解析形 http(s) 的 src 记 `_zwRetrySrc` 标记（data:/blob:/about:blank/javascript: 语义单列不记）；在读点（getter iframe 臂）与泵点（loadStep 链探针）于回调在场后重跑全量加载路径升级——走既有 `_zwLoadIframeEntry` 即自动获得 retarget 换 entry（WindowProxy 壳随迁＋cache 全槽重映射＋历史继承，reload 同款）。配套 runner 生命周期链首启航（幂等门）＋loadStep 100ms 重试条件，无读面页的 load 事件不悬。

## 避免方式

- shim 侧任何「宿主依赖在场才走」的守卫（`typeof __zw_xxx === 'function'`），判否分支一律不给终态：挂可重试标记，在依赖可见后的首个触碰点升级。
- 新增宿主回调注册若从页面脚本阶段挪进 prepare 之前的宿主流程，先排查 prepare 阶段注入脚本是否会触达相关 shim 面。
- 诊断此类窗口问题时，begin/生命周期钩子记账只能覆盖 prepare 期 executes；页面脚本期取证用页内探针直调。
