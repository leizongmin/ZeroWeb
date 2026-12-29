// 垂直标签侧栏渲染（render_sidebar：标签行列表 + 底部「固定」分区 + 「新建标签页」行）。
//
// 从 app_render.rs 拆分为独立文件（蓝图 v1 S2），经 `include!` 文本包含进 app.rs
// 模块作用域，与 app_render_address.rs 同模式；方法保留在 `impl BrowserApp { }` 内。
// 视觉基准：design/browser-ui-redesign.html 方向 D——active=raised 卡片（r9），
// hover=墨 5%/纸白 6%，close 仅 hover/active 行显示（渐进披露）。
//
// 纵向拖拽重排（旧横向机制 y 轴化）：拖拽行提起 + 半透明投影、最后绘制于顶层，
// 兄弟行经 tab_drag_paint_offsets 平滑让位；收缩态（图标轨）不启用拖拽
//（FIXME: 后续支持收缩态行拖拽）。

/// 侧栏行模型：普通区在前、「固定」分区在后；分区标题占 cap_h。
struct SidebarRow {
    id: TabId,
    pinned: bool,
    /// 分区内行序（普通区 / pinned 区各自从 0 计）。
    group_index: usize,
    is_active: bool,
    is_loading: bool,
    is_muted: bool,
    is_crashed: bool,
    needs_attention: bool,
    label: String,
    page_url: Option<String>,
    html_hint: Option<&'static str>,
}

fn sidebar_tab_label(tab: &zero_browser_shell::Tab) -> String {
    let label = tab
        .title()
        .filter(|title| !title.trim().is_empty())
        .or(tab.url())
        .unwrap_or("New Tab");
    if tab.is_private() {
        format!("无痕 · {label}")
    } else {
        label.to_string()
    }
}

impl SidebarRow {
    fn from_tab(tab: &zero_browser_shell::Tab, active_id: Option<TabId>) -> Self {
        let label = sidebar_tab_label(tab);
        let pinned = tab.is_pinned();
        Self {
            id: tab.id(),
            pinned,
            group_index: 0,
            is_active: Some(tab.id()) == active_id,
            is_loading: tab.is_loading(),
            is_muted: tab.is_muted(),
            is_crashed: tab.is_crashed(),
            needs_attention: tab.needs_attention(),
            label,
            page_url: tab.url().map(str::to_string),
            html_hint: BrowserApp::tab_html_hint(tab.url()),
        }
    }
}

/// 单行绘制上下文（render_sidebar 每帧构造一次，draw_sidebar_row 消费）。
struct SidebarRowPaintCtx {
    collapsed: bool,
    pad_h: f32,
    row_w: f32,
    row_h: f32,
    /// 缩放因子（圆角/间距随缩放）。
    s: f32,
    icon_size: f32,
    spinner_angle: f32,
    font_size: f32,
    text_top: f32,
    text_left_inset: f32,
}

impl BrowserApp {
    /// 渲染垂直标签侧栏。
    ///
    /// 分区：普通标签区（顶部）→「新建标签页」行（普通区尾部）→ flex spacer →
    /// 「固定」cap + pinned 行（底部）。行区高度不足时启用 `sidebar_scroll_y`
    /// 滚动，active 行自动滚入视口。写入命中缓存：`tab_layout`（行 y/h），
    /// `sidebar_close_rects`（渐进披露的 close 命中区），`sidebar_new_tab_rect`。
    fn render_sidebar(
        &mut self,
        fills: &mut Vec<FillPrimitive>,
        glyphs: &mut Vec<GlyphDraw>,
        width: u32,
        height: u32,
        font_size: f32,
        s: f32,
    ) {
        let _ = width;
        let sidebar_w = self.sidebar_width_for(s);
        let pad_h = layout::SIDEBAR_PAD_H * s;
        let pad_v = layout::SIDEBAR_PAD_V * s;
        let row_h = layout::TAB_ROW_HEIGHT * s;
        let row_w = (sidebar_w - 2.0 * pad_h).max(0.0);
        let gap = layout::TAB_ROW_GAP * s;
        let cap_h = layout::SIDEBAR_CAP_HEIGHT * s;
        // flex spacer 的最小间隔：内容放得下时「固定」分区贴底，贴底前至少留此间隔。
        let spacer_min = 8.0 * s;
        // 收缩态（图标轨）：行只显示图标，标题/close/状态槽省略。
        let collapsed = self.sidebar_collapsed;
        // 侧栏头部：展开态占窗口顶部、与顶栏同高（容纳 macOS traffic lights 与
        // 折叠按钮）；收起态顶栏横跨整窗，图标轨从顶栏下方起绘，头部同为一栏
        // 为展开按钮留位。标签行从头部下方起排。
        let top_bar_h = self.top_bar_height_for(s);
        let rail_origin_y = if collapsed { top_bar_h } else { 0.0 };
        let rows_top = rail_origin_y + top_bar_h;
        let viewport_h = (height as f32 - rows_top - pad_v).max(0.0);
        let icon_size = layout::TAB_ICON_SIZE * s;
        let spinner_angle = self.chrome_anim_start.elapsed().as_secs_f32() * 3.5;
        let active_id = self.shell.active_tab_id();

        let mut rows: Vec<SidebarRow> = Vec::new();
        let mut pinned_count = 0usize;
        let mut normal_count = 0usize;
        for tab in self.shell.tabs() {
            let pinned = tab.is_pinned();
            let mut row = SidebarRow::from_tab(tab, active_id);
            // 记录各自行序（pinned 标签可出现在标签序任意位置，分区行索引
            // 按分组内序号计，不能用全序 index 减 normal_count）。
            row.group_index = if pinned {
                let idx = pinned_count;
                pinned_count += 1;
                idx
            } else {
                let idx = normal_count;
                normal_count += 1;
                idx
            };
            rows.push(row);
        }
        // 内容总高（内容坐标，未含 pad_v）：普通行 + 「新建标签页」行 + spacer +
        // 「固定」cap + pinned 行。
        let new_tab_h = row_h + gap;
        let pinned_block_h = cap_h + pinned_count as f32 * (row_h + gap);
        let content_h = normal_count as f32 * (row_h + gap) + new_tab_h + spacer_min + pinned_block_h;

        // 滚动 clamp：内容不超高时归零；超高时夹到可滚区间。
        let max_scroll = (content_h - viewport_h).max(0.0);
        self.sidebar_scroll_y = self.sidebar_scroll_y.clamp(0.0, max_scroll);
        // 「固定」分区的内容 y：viewport 放得下时贴底（flex spacer 撑开），
        // 否则紧跟普通区（随内容滚动）。
        let pinned_content_y = if content_h <= viewport_h {
            viewport_h - pinned_block_h
        } else {
            normal_count as f32 * (row_h + gap) + new_tab_h + spacer_min
        };
        // active 行自动滚入视口：内容坐标换算后按行高整行可见约束调整。
        if let Some(active_row) = rows.iter().find(|row| row.is_active) {
            let row_content_y = if active_row.pinned {
                pinned_content_y + cap_h + active_row.group_index as f32 * (row_h + gap)
            } else {
                active_row.group_index as f32 * (row_h + gap)
            };
            if row_content_y < self.sidebar_scroll_y {
                self.sidebar_scroll_y = row_content_y;
            } else if row_content_y + row_h > self.sidebar_scroll_y + viewport_h {
                self.sidebar_scroll_y = (row_content_y + row_h - viewport_h).max(0.0);
            }
            self.sidebar_scroll_y = self.sidebar_scroll_y.clamp(0.0, max_scroll);
        }

        // 让位动画推进：未收敛时保持重绘（拖拽中松开鼠标后兄弟行继续平滑落位）。
        // 先于 tab_layout.clear()：让位目标按上一帧稳定槽位求值（本帧重建同几何）。
        let tab_drag_settled = self.advance_tab_drag_yield();

        self.tab_layout.clear();
        self.sidebar_close_rects.clear();
        self.sidebar_new_tab_rect = None;

        let drag_row = self.tab_drag.filter(|drag| drag.active);
        let drag_id = drag_row.map(|drag| drag.tab_id);

        let (text_top, _) = self.ui_text_centered_in_height(row_h, font_size);
        let text_left_inset = 12.0 * s + icon_size + 8.0 * s;
        let ctx = SidebarRowPaintCtx {
            collapsed,
            pad_h,
            row_w,
            row_h,
            s,
            icon_size,
            spinner_angle,
            font_size,
            text_top,
            text_left_inset,
        };

        // 逐行绘制 + 命中缓存。内容坐标 → 屏幕 y（减滚动偏移，加顶部 pad）。
        // 被拖拽行只写稳定槽位（tab_layout 供释放重排与命中），最后置于顶层绘制。
        let mut drag_row_paint: Option<(&SidebarRow, f32)> = None;
        for row in rows.iter() {
            let content_y = if row.pinned {
                pinned_content_y + cap_h + row.group_index as f32 * (row_h + gap)
            } else {
                row.group_index as f32 * (row_h + gap)
            };
            let row_y = rows_top + content_y - self.sidebar_scroll_y;
            self.tab_layout.push((row.id, row_y, row_h));
            // 滚出可视区的行不绘制（命中区同样随屏幕外坐标失效）。
            if row_y + row_h <= rows_top || row_y >= height as f32 - pad_v {
                continue;
            }
            if Some(row.id) == drag_id {
                drag_row_paint = Some((row, row_y));
                continue;
            }
            // 兄弟行按让位动画位移平滑让出空槽（绘制 y 加当前位移）。
            let paint_y = row_y + self.tab_drag_paint_offsets.get(&row.id).copied().unwrap_or(0.0);
            self.draw_sidebar_row(fills, glyphs, row, &ctx, row_y, paint_y, 0.0, false);
        }
        // 「新建标签页」行：普通区尾部（内容坐标 = 普通行区之后）。
        let new_tab_content_y = normal_count as f32 * (row_h + gap);
        let new_tab_y = rows_top + new_tab_content_y - self.sidebar_scroll_y;
        let new_tab_visible = new_tab_y + row_h > rows_top && new_tab_y < height as f32 - pad_v;
        if new_tab_visible {
            let plus_hover = self.pointer_in_rect(pad_h, new_tab_y, row_w, row_h);
            if plus_hover {
                push_rounded_rect_fill(
                    fills,
                    pad_h,
                    new_tab_y,
                    row_w,
                    row_h,
                    layout::TAB_ROW_RADIUS * s,
                    self.chrome_palette.tab_hover_bg,
                );
            }
            let plus_color = if plus_hover {
                self.chrome_palette.address_bar_text
            } else {
                self.chrome_palette.new_tab_button
            };
            crate::ui_icons::render_icon(
                &mut self.font_loader,
                glyphs,
                crate::ui_icons::Icon::Plus,
                if collapsed {
                    pad_h + row_w * 0.5
                } else {
                    pad_h + 12.0 * s + icon_size * 0.5
                },
                new_tab_y + row_h * 0.5,
                layout::CHROME_ICON_SIZE * s,
                plus_color,
            );
            if !collapsed && self.font_id.is_some() {
                self.draw_ui_text(
                    "新建标签页",
                    pad_h + text_left_inset,
                    new_tab_y + text_top,
                    font_size,
                    self.chrome_palette.page_hint,
                    glyphs,
                );
            }
            self.sidebar_new_tab_rect = Some((pad_h, new_tab_y, row_w, row_h));
        }

        // 「固定」分区 cap + pinned 行（底部）。收缩态：标题换成发丝分隔线。
        if pinned_count > 0 {
            let cap_y = rows_top + pinned_content_y - self.sidebar_scroll_y;
            if cap_y + cap_h > rows_top && cap_y < height as f32 {
                if collapsed {
                    fills.push(rect_fill(
                        pad_h,
                        cap_y + cap_h * 0.5,
                        row_w,
                        s.max(1.0),
                        self.chrome_palette.separator,
                    ));
                } else if self.font_id.is_some() {
                    // 分区标题：小号 muted 字（设计稿 cap 10.5px 字距加宽在 UI 字体
                    // 层近似为原字号）。
                    let cap_font = 10.5 * s;
                    let (cap_top, _) = self.ui_text_centered_in_height(cap_h, cap_font);
                    self.draw_ui_text(
                        "固定",
                        pad_h + 2.0 * s,
                        cap_y + cap_top,
                        cap_font,
                        self.chrome_palette.page_hint,
                        glyphs,
                    );
                }
            }
            // pinned 行已在上方 rows 循环内绘制。
        }

        // 被拖拽的行最后绘制（顶层，盖过兄弟行/「新建标签页」行/「固定」分区）：
        // 投影画在跟随位置右下（贴行底缘），提起的行体叠于其上，y 跟随鼠标。
        if let Some((row, row_y)) = drag_row_paint
            && let Some(drag) = drag_row.filter(|drag| drag.tab_id == row.id)
        {
            let paint_y = row_y + (drag.current_y - drag.press_y);
            self.draw_sidebar_row(fills, glyphs, row, &ctx, row_y, paint_y, 2.0 * s, true);
        }

        // 侧栏折叠/展开按钮（Chrome 同款位置）：展开态在侧栏头部，收起态在图标轨
        // 首行；hover/pressed 圆形底与导航按钮同款。置于拖拽行之后保持头部置顶。
        let (toggle_x, toggle_y, toggle_w, toggle_h) = self.sidebar_toggle_button_rect();
        let toggle_cx = toggle_x + toggle_w * 0.5;
        let toggle_cy = toggle_y + toggle_h * 0.5;
        let toggle_hovered = self.pointer_in_rect(toggle_x, toggle_y, toggle_w, toggle_h);
        let toggle_pressed = toggle_hovered && self.left_button_down;
        if toggle_pressed {
            push_circle_fill(
                fills,
                toggle_cx,
                toggle_cy,
                layout::NAV_BUTTON_HOVER_DIAMETER * s,
                self.chrome_palette.nav_button_pressed,
            );
        } else if toggle_hovered {
            push_circle_fill(
                fills,
                toggle_cx,
                toggle_cy,
                layout::NAV_BUTTON_HOVER_DIAMETER * s,
                self.chrome_palette.tab_hover_bg,
            );
        }
        let toggle_color = if toggle_hovered {
            self.chrome_palette.address_bar_text
        } else {
            self.chrome_palette.nav_button
        };
        let toggle_icon = if collapsed {
            crate::ui_icons::Icon::SidebarExpand
        } else {
            crate::ui_icons::Icon::SidebarCollapse
        };
        crate::ui_icons::render_icon(
            &mut self.font_loader,
            glyphs,
            toggle_icon,
            toggle_cx,
            toggle_cy,
            layout::CHROME_ICON_SIZE * s,
            toggle_color,
        );

        // 让位动画未收敛：续帧维持平滑落位。
        if !tab_drag_settled {
            self.needs_redraw = true;
        }
    }

    /// 绘制单个侧栏行（背景卡片 + favicon/标题/状态/close + close 命中缓存）。
    ///
    /// `slot_y` 为稳定槽位 y（hover 判定，tab_layout 同源）；`paint_y` 为绘制 y
    /// （含拖拽跟随/让位位移）；`lift` 为拖拽提起量（内容随行体一起上移，投影
    /// 位移复用同值）；`drag_shadow` = 被拖拽行（置顶绘制，提起 + 半透明投影）。
    #[allow(clippy::too_many_arguments)]
    fn draw_sidebar_row(
        &mut self,
        fills: &mut Vec<FillPrimitive>,
        glyphs: &mut Vec<GlyphDraw>,
        row: &SidebarRow,
        ctx: &SidebarRowPaintCtx,
        slot_y: f32,
        paint_y: f32,
        lift: f32,
        drag_shadow: bool,
    ) {
        let collapsed = ctx.collapsed;
        let pad_h = ctx.pad_h;
        let row_w = ctx.row_w;
        let row_h = ctx.row_h;
        let s = ctx.s;
        let body_y = paint_y - lift;
        let is_hovered = !row.is_active && !drag_shadow && self.pointer_in_rect(pad_h, slot_y, row_w, row_h);
        if drag_shadow {
            // 投影画在跟随位置右下（贴行底缘），提起的行体叠于其上（视觉拿起）。
            push_rounded_rect_fill(
                fills,
                pad_h + lift,
                paint_y + lift,
                row_w,
                row_h,
                layout::TAB_ROW_RADIUS * s,
                TAB_DRAG_SHADOW,
            );
            push_rounded_rect_fill(
                fills,
                pad_h,
                body_y,
                row_w,
                row_h,
                layout::TAB_ROW_RADIUS * s,
                self.chrome_palette.tab_active_bg,
            );
        } else if row.is_active {
            // active = raised 卡片：tab_active_bg（与 page_bg 同色，标签连页面）。
            // 柔影可省（蓝图 v1）。
            push_rounded_rect_fill(
                fills,
                pad_h,
                body_y,
                row_w,
                row_h,
                layout::TAB_ROW_RADIUS * s,
                self.chrome_palette.tab_active_bg,
            );
        } else if is_hovered {
            push_rounded_rect_fill(
                fills,
                pad_h,
                body_y,
                row_w,
                row_h,
                layout::TAB_ROW_RADIUS * s,
                self.chrome_palette.tab_hover_bg,
            );
        }

        let row_cy = body_y + row_h * 0.5;
        // 收缩态图标居中（48px 轨：行宽 32px），展开态图标靠左。
        let icon_cx = if collapsed {
            pad_h + row_w * 0.5
        } else {
            pad_h + 12.0 * s + ctx.icon_size * 0.5
        };
        let text_color = if row.is_crashed {
            self.chrome_palette.tab_crashed
        } else if row.is_active {
            self.chrome_palette.tab_text
        } else {
            self.chrome_palette.page_hint
        };

        if row.needs_attention && !row.is_loading {
            // attention 圆点：替代 favicon 位（左侧）。
            push_circle_fill(fills, icon_cx, row_cy, 8.0 * s, self.chrome_palette.tab_attention);
        } else if row.is_loading {
            crate::tab_chrome::push_loading_spinner(
                fills,
                icon_cx,
                row_cy,
                ctx.icon_size,
                ctx.spinner_angle,
                self.chrome_palette.loading_indicator,
            );
        } else if self.font_id.is_some() {
            if collapsed && row.is_crashed {
                // 图标轨无文字可染色：crashed 直接以警示图标替代 favicon。
                crate::ui_icons::render_icon(
                    &mut self.font_loader,
                    glyphs,
                    crate::ui_icons::Icon::AlertTriangle,
                    icon_cx,
                    row_cy,
                    ctx.icon_size,
                    self.chrome_palette.tab_crashed,
                );
            } else {
                let favicon_url = row.page_url.as_deref().or(Some("zero://newtab"));
                crate::tab_favicon::render_tab_favicon(
                    &mut self.font_loader,
                    glyphs,
                    row.id,
                    favicon_url,
                    row.html_hint,
                    icon_cx,
                    row_cy,
                    ctx.icon_size,
                    text_color,
                );
            }
        }

        // 标题单行截断（收缩态不绘制标题，hover tooltip 兜底）。
        if !collapsed && self.font_id.is_some() {
            let text_area_w = row_w - ctx.text_left_inset - 60.0 * s;
            let truncated = self.truncate_ui_text(&row.label, text_area_w.max(0.0), ctx.font_size);
            self.draw_ui_text(
                &truncated,
                pad_h + ctx.text_left_inset,
                body_y + ctx.text_top,
                ctx.font_size,
                text_color,
                glyphs,
            );
        }

        // muted / crashed 状态图标：close 按钮左侧的右侧固定槽（收缩态省略，
        // crashed 已用警示图标替代 favicon，muted 状态走右键菜单查看）。
        if !collapsed {
            if row.is_crashed {
                let st_x = pad_h + row_w - 52.0 * s;
                let st_cx = st_x + 12.0 * s;
                let st_hovered = self.pointer_in_rect(st_x, body_y, 24.0 * s, row_h);
                if st_hovered {
                    push_circle_fill(fills, st_cx, row_cy, 24.0 * s, self.chrome_palette.tab_hover_bg);
                }
                crate::ui_icons::render_icon(
                    &mut self.font_loader,
                    glyphs,
                    crate::ui_icons::Icon::AlertTriangle,
                    st_cx,
                    row_cy,
                    14.0 * s,
                    self.chrome_palette.tab_crashed,
                );
            } else if row.is_muted {
                let st_x = pad_h + row_w - 52.0 * s;
                let st_cx = st_x + 12.0 * s;
                let st_hovered = self.pointer_in_rect(st_x, body_y, 24.0 * s, row_h);
                if st_hovered {
                    push_circle_fill(fills, st_cx, row_cy, 24.0 * s, self.chrome_palette.tab_hover_bg);
                }
                let st_color = if row.is_active {
                    self.chrome_palette.tab_text
                } else {
                    self.chrome_palette.page_hint
                };
                crate::ui_icons::render_icon(
                    &mut self.font_loader,
                    glyphs,
                    crate::ui_icons::Icon::VolumeOff,
                    st_cx,
                    row_cy,
                    14.0 * s,
                    st_color,
                );
            }
        }

        // close 按钮：仅 active/hover 行绘制（渐进披露；拖拽行按 active 底色绘制，
        // 一并显示）；命中区与绘制同源写入 sidebar_close_rects。收缩态行仅图标，
        // 不绘制 close（关闭走中键/右键菜单）。
        if !collapsed && (row.is_active || is_hovered) {
            let close_cx = pad_h + row_w - 16.0 * s;
            let close_hovered = self.pointer_in_rect(pad_h + row_w - 28.0 * s, body_y, 24.0 * s, row_h);
            if close_hovered && !row.is_active {
                push_circle_fill(fills, close_cx, row_cy, 24.0 * s, self.chrome_palette.tab_hover_bg);
            }
            let close_color = if close_hovered {
                self.chrome_palette.address_bar_text
            } else {
                self.chrome_palette.tab_close
            };
            crate::ui_icons::render_icon(
                &mut self.font_loader,
                glyphs,
                crate::ui_icons::Icon::Close,
                close_cx,
                row_cy,
                12.0 * s,
                close_color,
            );
            self.sidebar_close_rects
                .push((row.id, pad_h + row_w - 28.0 * s, body_y, 24.0 * s, row_h));
        }
    }

    /// 侧栏行标题是否被截断（tooltip 候选判定，与 render_sidebar 文本区宽度同源）。
    /// 收缩态恒为 true：图标轨不显示标题，hover 一律弹 tooltip 提示页面。
    pub(crate) fn sidebar_row_title_truncated(&self, tab_id: TabId) -> bool {
        if self.sidebar_collapsed {
            return self.font_id.is_some();
        }
        let Some(tab) = self.shell.tab(tab_id) else {
            return false;
        };
        if self.font_id.is_none() {
            return false;
        }
        let label = sidebar_tab_label(tab);
        let s = self.scale_factor;
        let sidebar_w = self.sidebar_width_for(s);
        let row_w = sidebar_w - 2.0 * layout::SIDEBAR_PAD_H * s;
        let text_left_inset = 12.0 * s + layout::TAB_ICON_SIZE * s + 8.0 * s;
        let text_area_w = row_w - text_left_inset - 60.0 * s;
        self.measure_ui_text_width(&label, layout::CHROME_FONT_SIZE * s) > text_area_w.max(0.0)
    }
}
