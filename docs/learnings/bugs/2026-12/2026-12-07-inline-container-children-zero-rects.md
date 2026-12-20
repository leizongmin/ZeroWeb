---
date: 2026-12-07
modules: layout-engine,engine,rect
---

# inline 容器内连续 inline 兄弟子元素无独立盒——gBCR/命中环全零，rect 读陷阱

## 问题

刀k216（menu Actions pointer，evidence/2026-12-07-knife216-menu-actions-pointer.md）勘界 drag-click-event 未迁移根因时定谳：**inline 容器的 inline 子元素拿不到独立布局盒**——gBCR 恒 0×0@(0,0)，runner 命中环（按 rect>0 枚举）跳过 → 指针落点解析退化为视口原点。

矩阵铁证（探针 zz-k216-matrix*/，跑后已删）：

- `<span><span>A</span><span>B</span></span>`（inline 容器＋**连续** inline 兄弟 ≥2）→ **全零**；标准标签（span/em/b）与未知标签（foo）同形，与 menuitem 无关。
- `<p><span>A</span><span>B</span></p>`（block 容器）→ 双真。
- inline 容器**单项**子元素 → 真。
- 兄弟之间隔一个非 inline 元素（如 menu 页 submenu 包裹）→ 真。
- 时序无关（rAF 后复读同形）。

## 根因

inline 容器与子元素共享一个 inline 排行盒：盒身份只落在最外层 inline 上，连续子兄弟不生成各自 fragment 盒（或 rect 桥无法把连续兄弟映射回独立盒）。单项时「共享盒＝该子元素盒」巧合为真；多兄弟时子元素全落空。block 容器为子元素建立块级行，各子元素独立成盒。

## 影响

- 页面 gBCR（shim `HTMLElement.getBoundingClientRect`）与 runner 侧 rect 读（`resolve_pointer_target` origin 解析 `_zwR213`）同源同坑。
- 命中测试按 rect>0 过滤 → 零盒元素不可命中（指针交互/elementFromPoint 面）。
- 暴露条件苛刻（连续 inline 兄弟＋inline 容器）＝语料 85k 绿下仍潜伏；menu 族（menulist/menuitem UA 缺省全 inline）是天然雷区。

## 避免方式

- 需要 per-element rect/命中面的结构（自定义元素族、菜单 item、可点击 inline 标签组）不要依赖 inline 容器内连续兄弟的盒——外层用 block 容器，或每项之间隔 block 级包裹，或走 UA `display:block` 注入（刀217 候选面：menulist/menuitem 垂直布局）。
- 调试「命中测试落 body/坐标退化 (1,1)」类问题时，先打印目标 gBCR 排除零盒面，再查时序/新鲜度（k215 通道）——零盒是布局域，新鲜度是快照域，修法不同。
- runner origin 解析（元素中心＋偏移）遇零盒元素坐标会静默退到裸 offset——Actions 链用元素 origin 时若目标盒依赖运行时态（popover 开关），先核该元素有独立盒。
