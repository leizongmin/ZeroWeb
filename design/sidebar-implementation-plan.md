# Commit 2 实施蓝图：垂直标签侧栏（D 方案 · Quiet Focus）

> 前置：Commit 1（D 配色 + 新标签页）已落地。本文是侧栏改造的执行契约，
> 按顺序实施，每步保持可编译。设计稿：`design/browser-ui-redesign.html` 方向 D。

## 目标形态

- 左侧栏 212px（逻辑常量 220，含 8px 内边距）全高：标签行列表 + 底部「固定」分区 + 新建标签行
- 顶栏 44px 单行（右侧栏之外）：导航按钮 + 地址药丸 + 下载/主题/菜单 + 窗口控制
- 书签栏维持横向，位于顶栏之下、侧栏右侧（x 偏移 = 侧栏宽）
- 页面区：x 从侧栏右缘起，y 从 chrome_top 起；视口浮层 r10（非最大化）
- 亮暗两主题已由 Commit 1 palette 保证（tab_active_bg == page_bg 的连续感语义）

## 几何契约（物理像素 = 逻辑 × s）

```
SIDEBAR_WIDTH      = 220.0   // 侧栏总宽
SIDEBAR_PAD_H      = 8.0     // 侧栏水平内边距
TAB_ROW_HEIGHT     = 34.0    // 标签行高
TAB_ROW_RADIUS     = 9.0     // 行圆角
TOP_BAR_HEIGHT     = 44.0    // 顶栏高（替代 TAB_STRIP_HEIGHT 40 + ADDRESS_BAR_HEIGHT 50 顶部结构）
chrome_top_y_for() = TOP_BAR_HEIGHT * s + bookmarks_bar_height_for(s)   // 不再使用 TOOLBAR_HEIGHT
sidebar_rect()     = (0, 0, SIDEBAR_WIDTH * s, window_h)
top_bar_rect()     = (SIDEBAR_WIDTH * s, 0, window_w - SIDEBAR_WIDTH * s, TOP_BAR_HEIGHT * s)
page_content_rect  左缘 += SIDEBAR_WIDTH * s
```

新 layout.rs 常量：`SIDEBAR_WIDTH` / `SIDEBAR_PAD_H` / `TAB_ROW_HEIGHT` / `TAB_ROW_RADIUS` /
`TOP_BAR_HEIGHT`。旧 `TAB_STRIP_HEIGHT`/`TAB_BAR_HEIGHT`/`ADDRESS_BAR_HEIGHT`/`TOOLBAR_HEIGHT`
仅剩引用处：windows_titlebar.rs、部分测试——逐处替换，替换完删除无用常量。

## 分步实施（每步可编译）

### S1 几何层（app.rs）
- `chrome_top_y_for` 改用 `TOP_BAR_HEIGHT`。
- 新增 `sidebar_width_for(s) -> f32`、`sidebar_rect_for(w,h,s)`、`top_bar_height_for(s)`。
- `page_frame_rect_for` / `page_content_rect_for` / `page_frame_bottom_y_for`：左缘加侧栏宽；
  确认 `sync_webview_viewport` 与 `page_doc_point` 都消费这两个 rect（唯二几何来源）。
- macOS `MACOS_TRAFFIC_LIGHT_INSET`：traffic lights 移到顶栏左端（顶栏在侧栏右侧起绘，
  inset 保留在顶栏内导航按钮之前）。

### S2 渲染层（app_render.rs + 新 app_render_sidebar.rs）
- `build_scene` 重排：
  1. 全窗填 `background`
  2. 侧栏背景 = `chrome_tab_strip_bg()`（复用失焦变灰逻辑）
  3. 顶栏背景 = 同上（单表面，与侧栏同色）
  4. `render_sidebar`（新，替代 `render_tabs`）
  5. `render_nav_buttons` / `render_address_bar`：y 从 0、x 从侧栏右缘起（行高改 TOP_BAR_HEIGHT）
  6. 分隔线：顶栏下发丝线（`separator`），侧栏右缘竖向发丝线
  7. 书签栏：`render_bookmarks_bar` 加 x 偏移参数（起点 = 侧栏宽）
  8. 其余 overlay 不动（浮动面板定位多依赖右缘/底缘，不受左移影响；逐个核对 autocomplete——
     它以 toolbar_h 为顶，改为 chrome_top 下拉起点同旧值语义=顶栏底）
- `render_sidebar`（新文件，include 进 app.rs）：
  - 行模型：`(id, y, h, state)` 记入 `self.tab_layout`（改造为 `(id, y, h)` 纵向三元组，
    消费方见 S3）
  - 行状态：active=raised 卡片（`tab_active_bg`，r9，柔影可省 v1）、hover=`tab_hover_bg`、
    loading spinner（复用 `tab_chrome::push_loading_spinner`）、favicon（复用
    `tab_favicon::render_tab_favicon`）、标题单行截断、muted/crashed 图标（右侧固定槽）、
    attention 圆点（左侧替代 favicon 位）
  - close 按钮：仅 active/hover 行绘制（渐进披露）；命中区与绘制同源（写入独立
    `sidebar_close_rects` 或从 tab_layout 推导，S3 消费）
  - 分区：普通标签区（顶部）、flex spacer、「固定」cap + pinned 行（底部）、
    「新建标签页」行（普通区尾部，加号图标 + 文案）
  - 滚动：`sidebar_scroll_y: f32` 字段，行区高度不足时启用；wheel 在侧栏内路由（S3）；
    切换标签时 active 行自动滚入视口（scroll clamp）
  - 拖拽重排 v1：**先不实现**。保留右键菜单的标签管理；`TabDragState` 相关横向机制
    （tab_drag / advance_tab_drag_yield / tab_drag_paint_offsets / finish_tab_drag）随
    render_tabs 一并删除，源码留档在 commit message。FIXME 标注后续以 y 轴复刻。
  - 溢出 ▾ 下拉：被滚动机制取代 → 删除 `tab_overflow_*` 字段、`render_tab_overflow_dropdown`、
    输入分支与测试（孤立代码，本次修改造成）。
  - 标签 tooltip：保留，矩形来源改为侧栏行（`tab_tooltip_hover` 逻辑同构换轴）。
- 删除 `render_tabs`、`tab_chrome.rs` 的梯形形状函数（`push_inactive_tab_fill`/
  `push_active_tab_fill` 改为 RoundedRectPrimitive；spinner 保留）。

### S3 输入层（app_input.rs）
- `tab_layout` 类型：`(TabId, x, w)` → `(TabId, y, h)`；全部消费方换轴：
  `tab_hit_test`（`y_f` 区间匹配）、中键关闭、`new_tab_button_x` → `new_tab_button_y`。
- `handle_mouse_click` 区域判定：
  - 侧栏区（`x_f < sidebar_w`）：命中行 → 切换；close 命中 → 关闭；「+」行 → 新建
  - 顶栏区（`y_f < TOP_BAR_HEIGHT*s` 且 `x_f >= sidebar_w`）：窗口控制 / 导航 / 地址 /
    trailing 按钮（`address_bar_layout` 的 x 全部加侧栏偏移）
  - 书签栏：`bookmark_bar_item_at` 加偏移
  - 溢出分支删除
- `handle_scroll`：`x_f < sidebar_w` 时路由 sidebar_scroll（含 hover 滚动条可省 v1）。
- 窗口拖拽：`supports_tab_bar_window_drag` 空白区判定改为「侧栏非行区域 + 顶栏非控件区域」；
  `tab_bar_drag_press` 起拖条件同步。
- `handle_mouse_move`：hover 行集合、tooltip、窗口控制 hover 的 y/x 判定换轴。

### S4 平台层
- `windows_titlebar.rs`：`TAB_STRIP_HEIGHT 40.0` → `TOP_BAR_HEIGHT 44.0`（最大化按钮 y 判定；
  x 判定不变——窗口右缘）。
- Linux Wayland 自绘外框、macOS traffic light inset 按 S1。

### S5 测试与冒烟
- `tests.rs`：坐标断言按新几何更新（grep `TAB_STRIP|TOOLBAR_HEIGHT|tab_layout|new_tab_button`）；
  溢出/压缩/拖拽相关用例删除（行为已移除，随代码同 commit）。
- smoke bins（`tab_smoke.rs` / `gui_smoke.rs` / `addressbar_smoke.rs` 等经 ui_driver 点坐标）：
  标签点击坐标改侧栏行坐标。
- `colors.rs` 测试已含 Quiet 契约断言；新增侧栏行几何与 hit-test 单测（同 geometry 契约）。
- 手动冒烟：`make browser` 后核对亮/暗、失焦变灰、多标签滚动、Win11 Snap Layout。

## 风险与顺序依赖

0. 爆炸半径实测（worktree 全仓 grep，2026-12-24）：`tab_overflow` 99 处/8 文件、
   `tab_layout` 65 处/7 文件、`tab_drag` 38 处/7 文件、`tab_tooltip` 34 处/6 文件、
   四个旧尺寸常量合计约 64 处/12 文件。S3 的换轴与 S2 的删除以编译错误为清单逐个消化，
   预计净改动 2000+ 行，属本次改版最大单一改动，建议独立 commit、独立会话执行。

1. `sync_webview_viewport` 必须与 `page_content_rect_for` 同源，否则视口错位——S1 完成后先
   跑一次窗口冒烟再进 S2。
2. overlay 层 autocomplete / find bar / 下载面板的定位引用 toolbar_h 的地方逐一核对。
3. tests.rs 中大量 `(id, x, w)` 解构会在 S3 编译期暴露，逐个换轴而非跳过。
4. 若 S2 拖拽删除后 `TabDragState` 字段仍被其他模块引用，以编译错误为准逐个清理。
