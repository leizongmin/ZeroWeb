// 浏览器 UI 渲染方法（从 app.rs 通过 include! 引入）
//
// 此文件在编译时被 app.rs include，共享同一个模块作用域。

// --- BrowserApp 渲染 impl ---

/// compositor client 状态是否禁止 Browser 使用 legacy 页面图元。
pub(crate) fn compositor_controls_page(status: crate::compositor_client::CompositorStatus) -> bool {
    matches!(
        status,
        crate::compositor_client::CompositorStatus::Starting
            | crate::compositor_client::CompositorStatus::Healthy
    )
}

/// 合并 chrome 场景与页面图元（保留页面原 draw_order）。
///
/// 页面回退图元携带完整 CSS 绘制顺序：chrome 静态层（视口阴影/背景/边框）先画，
/// 页面操作保持原序并重映射 fills/shadows 索引。无 draw_order（如 compositor
/// 视口位图单图元）时维持原有类型分桶语义。
pub(crate) fn compose_scene_primitives(
    fills: Vec<FillPrimitive>,
    chrome_shadows: Vec<ShadowPrimitive>,
    mut page: RenderPrimitives,
) -> RenderPrimitives {
    let fill_offset = fills.len();
    let shadow_offset = chrome_shadows.len();
    let has_page_draw_order = !page.draw_order.is_empty();
    let page_fills = std::mem::take(&mut page.fills);
    let page_shadows = std::mem::take(&mut page.shadows);
    page.fills = [fills, page_fills].concat();
    page.shadows = [chrome_shadows, page_shadows].concat();
    if has_page_draw_order {
        let mut order = Vec::with_capacity(page.draw_order.len() + fill_offset + shadow_offset);
        for i in 0..shadow_offset {
            order.push(DrawOp::Shadow(i));
        }
        for i in 0..fill_offset {
            order.push(DrawOp::Fill(i));
        }
        for op in std::mem::take(&mut page.draw_order) {
            order.push(match op {
                DrawOp::Fill(i) => DrawOp::Fill(i + fill_offset),
                DrawOp::Shadow(i) => DrawOp::Shadow(i + shadow_offset),
                other => other,
            });
        }
        page.draw_order = order;
    }
    page
}

/// 提取 URL 的主机名用于状态栏加载反馈（如 `http://a.b/c` → `a.b`）；
/// 无法解析出主机时返回 `None`（调用方回退为整个 URL）。
fn url_display_host(url: &str) -> Option<String> {
    url::Url::parse(url).ok().and_then(|parsed| parsed.host_str().map(str::to_string))
}

/// 菜单打开渐入时长（秒）：150ms 内 alpha 从 0 渐到 1，Chrome 同款。
const MENU_FADE_IN_SECONDS: f32 = 0.15;

/// 被拖拽标签行的半透明投影色（视觉拿起）。
const TAB_DRAG_SHADOW: Color = Color {
    r: 0,
    g: 0,
    b: 0,
    a: 70,
};

/// 按 `opacity`（0.0~1.0）收缩颜色 alpha 通道（菜单渐入动画用）；
/// `opacity >= 1.0` 时原样返回，避免无谓的浮点换算。
fn fade_color(color: Color, opacity: f32) -> Color {
    if opacity >= 1.0 {
        color
    } else {
        Color {
            a: ((color.a as f32 * opacity).round().clamp(0.0, 255.0)) as u8,
            ..color
        }
    }
}

/// Records menu frames and animation redraw requests between them when
/// `ZW_MENU_FRAME_TRACE` is set.
fn menu_animation_trace(event: &str, menu_anim_start: Option<Instant>, opacity: f32) {
    static TRACE_PATH: std::sync::OnceLock<Option<std::path::PathBuf>> = std::sync::OnceLock::new();
    let Some(path) = TRACE_PATH.get_or_init(|| std::env::var("ZW_MENU_FRAME_TRACE").ok().map(std::path::PathBuf::from))
    else {
        return;
    };
    let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) else {
        return;
    };
    use std::io::Write as _;
    let elapsed_ms = menu_anim_start
        .map(|start| start.elapsed().as_secs_f32() * 1000.0)
        .unwrap_or(0.0);
    let _ = writeln!(file, "{event} elapsed_ms={elapsed_ms:.2} opacity={opacity:.4}");
}

impl BrowserApp {
    /// 鼠标指针是否落在矩形区域内（物理像素坐标）
    fn pointer_in_rect(&self, x: f32, y: f32, w: f32, h: f32) -> bool {
        let mx = self.mouse_pos.0 as f32;
        let my = self.mouse_pos.1 as f32;
        mx >= x && mx < x + w && my >= y && my < y + h
    }

    /// 构建浏览器 UI 渲染图元（物理像素坐标）。
    ///
    /// 返回 `ChromeScene`：`(fills, glyphs, overlay_fills, overlay_glyphs, chrome_shadows)`。
    /// `overlay_fills` 和 `overlay_glyphs` 在所有 fills/glyphs 之后绘制，
    /// 用于确保上下文菜单等浮层不被其他内容覆盖。
    /// `chrome_shadows` 是浏览器壳层产生的阴影（如页面视口 drop shadow）。
    fn build_scene(&mut self, width: u32, height: u32) -> ChromeScene {
        let s = self.scale_factor;
        let mut fills = Vec::new();
        let mut glyphs = Vec::new();
        let mut overlay_fills = Vec::new();
        let mut overlay_glyphs = Vec::new();
        let mut chrome_shadows: Vec<ShadowPrimitive> = Vec::new();
        let mut overlay_rounded_rects: Vec<RoundedRectPrimitive> = Vec::new();
        let font_size = layout::CHROME_FONT_SIZE * s;

        // 0. 同步加载动画起始时刻：is_loading 从 false→true 时记录，
        //    从 true→false 时清除。用于渲染模拟进度条。
        let is_loading = self.shell.active_tab().is_some_and(|t| t.is_loading());
        if is_loading && self.loading_anim_start.is_none() {
            self.loading_anim_start = Some(Instant::now());
        } else if !is_loading {
            self.loading_anim_start = None;
        }
        // 加载期间持续请求重绘，驱动进度条动画。
        if is_loading {
            self.needs_redraw = true;
        }

        // 0b. 同步菜单渐入动画起始时刻：context_menu.visible 从 false→true 时记录，
        //    从 true→false 时清除（关闭无过渡，立即消失，Chrome 同款）。T28-P37：
        //    时钟起表/清除同步重置已绘制透明度，tick 的完成帧判定只对本次渐入有效。
        if self.context_menu.visible {
            if self.menu_anim_start.is_none() {
                self.menu_anim_start = Some(Instant::now());
                self.menu_anim_drawn_opacity = None;
            }
        } else {
            self.menu_anim_start = None;
            self.menu_anim_drawn_opacity = None;
        }

        // 1. 整体背景
        fills.push(rect_fill(
            0.0,
            0.0,
            width as f32,
            height as f32,
            self.chrome_palette.background,
        ));

        // 2. 侧栏与顶栏背景：同一张 chrome 表面（复用失焦变灰逻辑），Quiet 单表面语义。
        //    收起态顶栏横跨整窗（traffic lights / 导航同排），图标轨从顶栏下方起绘。
        let sidebar_w = self.sidebar_width_for(s);
        let top_bar_h = self.top_bar_height_for(s);
        let chrome_surface = self.chrome_tab_strip_bg();
        let sidebar_bg_y = if self.sidebar_collapsed { top_bar_h } else { 0.0 };
        fills.push(rect_fill(
            0.0,
            sidebar_bg_y,
            sidebar_w,
            (height as f32 - sidebar_bg_y).max(0.0),
            chrome_surface,
        ));
        let top_bar_bg_x = if self.sidebar_collapsed { 0.0 } else { sidebar_w };
        fills.push(rect_fill(
            top_bar_bg_x,
            0.0,
            (width as f32 - top_bar_bg_x).max(0.0),
            top_bar_h,
            chrome_surface,
        ));

        // 3. 侧栏内容（垂直标签行 + 底部「固定」分区 + 「新建标签页」行；带布局缓存）
        self.render_sidebar(&mut fills, &mut glyphs, width, height, font_size, s);

        // 4. 导航按钮（顶栏内、侧栏右侧起绘）
        self.render_nav_buttons(&mut fills, &mut glyphs, font_size, s);

        // 5. 地址栏（布局含侧栏偏移与顶栏行高，见 address_bar_layout）
        self.render_address_bar(&mut fills, &mut glyphs, width, 0.0, font_size, s);

        // 5b. 窗口控制按钮（顶栏右段；Wayland / Windows 自绘标题栏）
        if self.uses_custom_window_controls() {
            self.render_window_controls(&mut fills, &mut glyphs, width, s);
        }

        // 6. 分隔线：顶栏下发丝线 + 侧栏右缘竖向发丝线（收起态顶栏横跨整窗，
        //    横向线从窗口左缘起、竖向线从顶栏下方起）。
        let top_bar_sep_x = if self.sidebar_collapsed { 0.0 } else { sidebar_w };
        fills.push(rect_fill(
            top_bar_sep_x,
            top_bar_h - s,
            (width as f32 - top_bar_sep_x).max(0.0),
            s,
            self.chrome_palette.separator,
        ));
        let sidebar_sep_y = if self.sidebar_collapsed { top_bar_h } else { 0.0 };
        fills.push(rect_fill(
            sidebar_w - s,
            sidebar_sep_y,
            s,
            (height as f32 - sidebar_sep_y).max(0.0),
            self.chrome_palette.separator,
        ));

        // 7. 书签栏（有书签且设置开启时显示；位于顶栏之下、侧栏右侧，x 起点为侧栏宽）
        if self.bookmarks_bar_visible() {
            self.refresh_bookmark_favicons();
            self.render_bookmarks_bar(&mut fills, &mut glyphs, width, sidebar_w, top_bar_h, s);
        }

        let chrome_fill_end = fills.len();
        let chrome_glyph_end = glyphs.len();

        // 9. 页面内容区域（与顶栏/书签栏无缝衔接：page_bg 直接填充到 chrome 边界；
        //    侧栏全高覆盖左缘，gutter 从侧栏右缘起绘）
        let chrome_top = self.chrome_top_y_for(s);
        let frame_bottom_y = self.page_frame_bottom_y_for(width, height);
        let page_gutter_h = frame_bottom_y - chrome_top;
        fills.push(rect_fill(
            sidebar_w,
            chrome_top,
            (width as f32 - sidebar_w).max(0.0),
            page_gutter_h,
            self.chrome_palette.page_bg,
        ));
        let (frame_x, frame_y, frame_w, frame_h) = self.page_frame_rect_for(width, height);
        self.render_page_frame_shadow(&mut chrome_shadows, frame_x, frame_y, frame_w, frame_h);
        self.render_page_frame(&mut fills, frame_x, frame_y, frame_w, frame_h, s);
        let (content_x, content_y, content_w, _) = self.page_content_rect_for(width, height);

        // 10. 加载进度条（模拟 Chrome 风格：快速到 30%，缓慢逼近 85%）
        if let Some(start) = self.loading_anim_start {
            let elapsed = start.elapsed().as_secs_f32();
            // 进度曲线：前 0.3s 快速到 30%，之后向 85% 渐近。
            let progress = if elapsed < 0.3 {
                (elapsed / 0.3) * 0.30
            } else {
                // 指数渐近：0.30 + 0.55 * (1 - exp(-(t-0.3)/2.0))
                0.30 + 0.55 * (1.0 - (-(elapsed - 0.3) / 2.0).exp())
            };
            let bar_w = (content_w * progress).min(content_w);
            fills.push(rect_fill(
                content_x,
                content_y,
                bar_w,
                2.0 * s,
                self.chrome_palette.loading_indicator,
            ));
        }

        // 11. 页面内容（含滚动偏移）
        self.render_page_content(&mut fills, &mut glyphs, width, content_x, content_y, font_size, s);

        // 滚动尚未被 compositor 确认时，页面字形按文档平移绘制，跨上沿的墨迹
        // 会伸进工具栏。overlay 只重放 chrome 条带内的 fills/glyphs，挡住溢出。
        // 确认后的视口位图已按视口裁切，不必重绘。
        if let Some(tab_id) = self.shell.active_tab_id() {
            let scroll = self.tab_scroll_state(tab_id);
            let page_scrolled = scroll.x != 0.0 || scroll.y != 0.0;
            let compositor_scroll_confirmed = self.compositor_scroll_confirmed(tab_id, scroll);
            let use_compositor_viewport = !page_scrolled
                || (crate::compositor_client::scroll_transform_enabled() && compositor_scroll_confirmed);
            if page_scrolled && !use_compositor_viewport {
                overlay_fills.extend(
                    fills[..chrome_fill_end]
                        .iter()
                        .filter(|fill| fill.rect.origin.y + fill.rect.size.height <= chrome_top + 0.5)
                        .cloned(),
                );
                overlay_glyphs.extend_from_slice(&glyphs[..chrome_glyph_end]);
            }
        }

        // 11b. 页面滚动条（overlay，始终显示于溢出时）
        self.render_page_scrollbars(
            &mut overlay_fills,
            &mut overlay_rounded_rects,
            width,
            height,
        );

        // 11c. 装饰层（视口圆角遮罩 / 边框 / 窗口外框）必须先绘制，
        //      随后所有交互浮层（自动补全 / 链接状态栏 / 查找栏 / 下载面板 /
        //      上下文菜单）才不会被这些装饰盖住。装饰仅用于边界视觉，
        //      不参与交互，因此应位于交互浮层之下。
        self.render_page_frame_corner_masks(&mut overlay_fills, width, height, s);
        self.render_page_frame_border(&mut overlay_fills, frame_x, frame_y, frame_w, frame_h, s);
        self.render_custom_window_frame_border(&mut overlay_fills, width, height, s);

        // 12. 查找栏与下载面板在 overlay 层绘制（浮动，不占布局高度）

        // 13. 自动补全下拉（overlay 层：与查找栏同类的页面浮层。
        // 此前画进 fills 层会被追加在其后的页面图元盖住——面板边框与键盘选中
        // 行高亮在真实窗口与截图中均不可见，只剩文字浮在页面背景上）。
        if self.address_bar_focused && !self.autocomplete.suggestions.is_empty() {
            self.render_autocomplete(&mut overlay_fills, &mut overlay_glyphs, width, font_size, s);
        }

        // 14. 链接悬停浮动状态栏（覆盖在页面内容上方，不占布局高度）
        self.render_floating_link_status(&mut fills, &mut glyphs, width, height, s);

        // 15–17. 浮动查找栏、下载面板、上下文菜单（overlay 顶层）
        // 文本选区高亮最先入 overlay（T19：位于查找高亮与查找栏之下，仍在页面内容之上）。
        self.render_selection_highlight_overlay(&mut overlay_fills, width, height);
        // 查找高亮最先入 overlay（位于查找栏之下，仍在页面内容之上）。
        if self.shell.find_state().is_active() {
            self.render_find_highlight_overlay(&mut overlay_fills, width, height);
            self.render_find_bar(&mut overlay_fills, &mut overlay_glyphs, width, height, font_size, s);
        }
        // 18b. 崩溃恢复气泡（T20：Chrome "Restore pages?" 同款，覆盖页面内容）
        if self.session_restore_prompt_visible {
            self.render_session_restore_bubble(&mut overlay_fills, &mut overlay_glyphs, width, height, font_size, s);
        }
        if self.should_show_download_panel() {
            self.render_download_panel(&mut overlay_fills, &mut overlay_glyphs, width, height, font_size, s);
        }
        // 18c. 下载完成 toast（3 秒自动消失，渐入渐出）
        if self.download_toast.is_some() {
            self.render_download_toast(&mut overlay_fills, &mut overlay_glyphs, width, height, s);
        }
        // 18c-bis. 关闭标签撤销 toast（5 秒自动消失，同款渐入渐出）
        if self.closed_tab_toast.is_some() {
            self.render_closed_tab_toast(&mut overlay_fills, &mut overlay_glyphs, width, height, s);
        }
        // 18d. 压缩标签悬停 tooltip（hover 500ms 后显示标题+URL，移开消失）
        if self.tab_tooltip.is_some() {
            self.render_tab_tooltip(&mut overlay_fills, &mut overlay_glyphs, width, height, font_size, s);
        }
        if self.context_menu.visible {
            self.render_context_menu(&mut overlay_fills, &mut overlay_glyphs, s);
        }

        // 18. 缩放百分比浮层（右下角，缩放后 3 秒内显示）
        self.render_zoom_indicator(&mut overlay_fills, &mut overlay_glyphs, width, height, s);

        // 19. 打印预览徽标（右下角，@media print 激活期间持久显示；Ctrl+P 切换。R1994）
        self.render_print_preview_indicator(&mut overlay_fills, &mut overlay_glyphs, width, height, s);

        (fills, glyphs, overlay_fills, overlay_glyphs, chrome_shadows, overlay_rounded_rects)
    }

    /// 渲染打印预览面板（DC-12 @media print；R1994 + T61 设置项）。
    ///
    /// `Ctrl+P` 切换打印预览（`toggle_print_preview`）后，`media_type == Print` 期间在
    /// 左下角持久显示面板：标题行（Ctrl+P 退出提示）+ 三组设置行（方向 / 份数 / 页边距）。
    /// 方向整行点击切换，份数/边距行左半 − / 右半 +（命中区渲染时写入
    /// `print_setup_panel_rows`，输入层 `print_setup_panel_hit` 消费）。设置经
    /// `apply_settings` 持久化到 profile（对齐 zoom 持久化模式）。
    /// 镜像 `render_zoom_indicator` 的圆角浮层，但**无 3 秒自动隐藏**（持久态，随 toggle 消失）。
    fn render_print_preview_indicator(
        &mut self,
        fills: &mut Vec<FillPrimitive>,
        glyphs: &mut Vec<GlyphDraw>,
        _width: u32,
        height: u32,
        s: f32,
    ) {
        // 非打印媒体态面板不显示，命中区一并清零（防陈旧矩形吃掉页面点击）。
        self.print_setup_panel_rows = [(0.0, 0.0, 0.0, 0.0); 3];
        self.print_setup_panel_steppers = [(0.0, 0.0); 3];
        if self.font_id.is_none() {
            return;
        }
        // 仅打印媒体类型激活时显示（Screen = 默认，不显示）。
        if self.tabs.media_type() != zero_engine::MediaType::Print {
            return;
        }
        let font_size = layout::CHROME_FONT_SIZE * s;
        let title = "Print Preview — Ctrl+P to exit";
        let (orientation, copies, margin_mm) = self.print_settings();
        let orientation_label = match orientation {
            zero_browser_shell::PrintOrientationPreference::Portrait => "Portrait",
            zero_browser_shell::PrintOrientationPreference::Landscape => "Landscape",
        };
        let rows = [
            title.to_string(),
            format!("Orientation: {orientation_label}"),
            format!("Copies:  - {copies} +"),
            format!("Margin:  - {} mm +", margin_mm as i32),
        ];
        let pad_h = 12.0 * s;
        let pad_v = 8.0 * s;
        let row_h = font_size + 8.0 * s;
        let row_gap = 4.0 * s;
        let row_count = rows.len() as f32;
        let label_w = rows
            .iter()
            .map(|r| self.measure_ui_text_width(r, font_size))
            .fold(0.0f32, f32::max);
        let box_w = label_w + pad_h * 2.0;
        let box_h = row_count * row_h + (row_count - 1.0) * row_gap + pad_v * 2.0;
        let margin = 16.0 * s;
        // 左下角（避开右下角缩放浮层 + 滚动条）。
        let box_x = margin;
        let box_y = height as f32 - box_h - margin;
        let radius = 8.0 * s;
        let border = s.max(1.0);

        push_rounded_rect_fill(fills, box_x, box_y, box_w, box_h, radius, self.chrome_palette.find_bar_border);
        push_rounded_rect_fill(
            fills,
            box_x + border,
            box_y + border,
            box_w - 2.0 * border,
            box_h - 2.0 * border,
            radius - border,
            self.chrome_palette.find_bar_bg,
        );
        for (i, label) in rows.iter().enumerate() {
            let row_x = box_x + pad_h;
            let row_y = box_y + pad_v + i as f32 * (row_h + row_gap);
            if i > 0 {
                // 设置行画可点击按钮底色（悬浮面板背景上再叠一层，提示可交互）。
                push_rounded_rect_fill(
                    fills,
                    row_x - 4.0 * s,
                    row_y - 2.0 * s,
                    box_w - 2.0 * pad_h + 8.0 * s,
                    row_h,
                    4.0 * s,
                    self.chrome_palette.context_menu_hover_bg,
                );
                self.print_setup_panel_rows[i - 1] = (row_x - 4.0 * s, row_y - 2.0 * s, box_w - 2.0 * pad_h + 8.0 * s, row_h);
                // D4：−/+ 字形起点按文本前缀实测（命中区与渲染同源，行宽二分会把
                // 可见 + 判进行宽左半）。行文本前缀与下方 rows 构造严格对应。
                // rows = [标题, 方向, 份数, 边距]：i=2 份数 / i=3 边距写实测位
                //（命中/ui_driver 的行参数 0=方向、1=份数、2=边距，经 i-1 索引）。
                // 前缀边界 = 各自字形起点：minus 在标签后（不含 − 字形本身——
                // R1 教训：含入即越过减字形使减区退化），plus 在值与间隔空格后。
                let (minus_prefix, plus_prefix) = match i {
                    2 => (
                        "Copies:  ".to_string(),
                        format!("Copies:  - {copies} "),
                    ),
                    3 => (
                        "Margin:  ".to_string(),
                        format!("Margin:  - {} mm ", margin_mm as i32),
                    ),
                    _ => (String::new(), String::new()),
                };
                let minus_x = row_x + self.measure_ui_text_width(&minus_prefix, font_size);
                let plus_x = row_x + self.measure_ui_text_width(&plus_prefix, font_size);
                self.print_setup_panel_steppers[i - 1] = (minus_x, plus_x);
            }
            self.draw_ui_text(label, row_x, row_y + (row_h - font_size) / 2.0, font_size, self.chrome_palette.find_bar_text, glyphs);
        }
    }

    /// 渲染缩放百分比浮层。zoom 操作后 3 秒内显示在页面右下角。
    /// 超时自动清除（清除时也请求重绘以移除浮层）。
    fn render_zoom_indicator(
        &mut self,
        fills: &mut Vec<FillPrimitive>,
        glyphs: &mut Vec<GlyphDraw>,
        width: u32,
        height: u32,
        s: f32,
    ) {
        if self.font_id.is_none() {
            return;
        }
        let Some(start) = self.zoom_indicator_start else {
            return;
        };
        // 3 秒后清除。
        if start.elapsed().as_secs_f32() > 3.0 {
            self.zoom_indicator_start = None;
            return;
        }
        // 显示期间持续重绘（用于倒计时消失）。
        self.needs_redraw = true;

        let Some((box_x, box_y, box_w, box_h)) = self.zoom_indicator_rect_for(width, height) else {
            return;
        };
        let radius = 8.0 * s;
        let border = s.max(1.0);

        push_rounded_rect_fill(fills, box_x, box_y, box_w, box_h, radius, self.chrome_palette.find_bar_border);
        push_rounded_rect_fill(
            fills,
            box_x + border,
            box_y + border,
            box_w - 2.0 * border,
            box_h - 2.0 * border,
            (radius - border).max(0.0),
            self.chrome_palette.find_bar_bg,
        );
        if self.font_id.is_some() {
            let zoom = self.shell.zoom();
            // 100% 时不显示（zoom_reset 到 100% 仍短暂提示，便于用户确认复位）。
            let label = if (zoom - 1.0).abs() < 0.001 {
                "100%".to_string()
            } else {
                format!("{:.0}%", (zoom * 100.0).round())
            };
            let font_size = layout::CHROME_FONT_SIZE * s;
            let label_w = self.measure_ui_text_width(&label, font_size);
            let (text_top, _) = self.ui_text_centered_in_height(box_h, font_size);
            self.draw_ui_text(
                &label,
                box_x + (box_w - label_w) * 0.5,
                box_y + text_top,
                font_size,
                self.chrome_palette.find_bar_text,
                glyphs,
            );
        }
    }

    /// 获取页面图元（compositor 视口位图，或带完整 draw_order 的文档图元回退）。
    fn get_webview_extra_primitives(&self) -> RenderPrimitives {
        self.get_webview_extra_primitives_for_status(self.compositor_status())
    }

    /// headless GPU 捕获（`render_full_scene_gpu_capture`）专用：允许 gpu_direct
    /// 帧回退绘制 RGBA 影子（捕获渲染器没有 dmabuf 导入纹理）。
    fn get_webview_extra_primitives_for_capture(&self) -> RenderPrimitives {
        self.get_webview_extra_primitives_inner(self.compositor_status(), true)
    }

    fn get_webview_extra_primitives_for_status(
        &self,
        compositor_status: crate::compositor_client::CompositorStatus,
    ) -> RenderPrimitives {
        self.get_webview_extra_primitives_inner(compositor_status, false)
    }

    fn get_webview_extra_primitives_inner(
        &self,
        compositor_status: crate::compositor_client::CompositorStatus,
        allow_gpu_direct_shadow: bool,
    ) -> RenderPrimitives {
        let tab_id = match self.shell.active_tab_id() {
            Some(id) => id,
            None => return RenderPrimitives::new(),
        };

        let layout = self.page_scroll_layout_for(tab_id, self.physical_size.0, self.physical_size.1);
        // 显示偏移统一用本地滚动状态：fills/glyphs 层（render_page_content）与
        // extra 层（本函数）必须同源，否则两层用不同滚动值会同时绘制
        // 「未滚动位图 + 平移图元」产生叠加。
        let scroll = self.tab_scroll_state(tab_id);
        let compositor_scroll_confirmed = self.compositor_scroll_confirmed(tab_id, scroll);
        let page_scrolled = scroll.x != 0.0 || scroll.y != 0.0;
        let use_compositor_viewport = !page_scrolled
            || (crate::compositor_client::scroll_transform_enabled() && compositor_scroll_confirmed);
        let display_scroll = if use_compositor_viewport && crate::compositor_client::scroll_transform_enabled() {
            crate::page_scroll::TabScrollState::default()
        } else {
            scroll
        };
        // 页面图元为 CSS 单位，按 device scale × 页面 zoom 换算物理像素。
        let s = self.page_render_scale();
        let clip_viewport = ViewportClip::new(layout.viewport_x, layout.viewport_y, layout.viewport_w, layout.viewport_h);
        let y_offset = layout.viewport_y - display_scroll.y;
        let x_offset = layout.viewport_x - display_scroll.x;

        // 合成器帧是固定大小的视口位图。滚动尚未得到 compositor 确认时，不能
        // 平移旧帧来伪造新视口；改用已有全文档图元即时绘制（保留原 draw_order，
        // 由 compose_scene_primitives 接入 chrome 场景）。确认后再切回 compositor
        // 帧，避免拉伸/回弹式的假滚动。
        // https://drafts.csswg.org/cssom-view/#scrolling
        if compositor_controls_page(compositor_status)
            && compositor_status == crate::compositor_client::CompositorStatus::Healthy
            && use_compositor_viewport
            && let Some(frame) = self.tabs.compositor_frame(tab_id)
        {
            // 位图按 dsf=render_scale 光栅，物理尺寸已等于内容区——变换 scale 取 1
            // 仅保留平移（沿用 ×s 会在 device scale≠1 时双重缩放）。
            return compositor_frame_primitives(frame, x_offset, y_offset, 1.0, clip_viewport, allow_gpu_direct_shadow);
        }

        if !self
            .tabs
            .snapshot(tab_id)
            .is_some_and(|snapshot| snapshot.should_composite_paint())
        {
            return RenderPrimitives::new();
        }
        let Some(primitives) = self.tabs.last_render(tab_id).map(|render| &render.primitives) else {
            return RenderPrimitives::new();
        };
        let mut transformed = transform_webview_primitives(primitives, x_offset, y_offset, s, Some(clip_viewport));
        let fallback_font_id = self.font_id.unwrap_or_default();
        for glyph in &mut transformed.glyphs {
            let mut font_id = if glyph.font_id.0 == 0 {
                fallback_font_id
            } else {
                glyph.font_id.0
            };
            if let Some(mapped) = self.page_font_imports.get(&font_id) {
                font_id = *mapped;
            }
            glyph.font_id = FontId(font_id);
        }
        transformed
    }

    /// 测试用：按指定 compositor 状态构建页面额外图元。
    #[cfg(test)]
    pub fn compositor_primitives_for_test(
        &self,
        status: crate::compositor_client::CompositorStatus,
    ) -> RenderPrimitives {
        self.get_webview_extra_primitives_for_status(status)
    }

    /// 绘制页面滚动条（内容溢出时）。
    fn render_page_scrollbars(
        &self,
        overlay_fills: &mut Vec<FillPrimitive>,
        overlay_rounded_rects: &mut Vec<RoundedRectPrimitive>,
        width: u32,
        height: u32,
    ) {
        if !self.scrollbar_overlay_visible() {
            return;
        }
        let Some(tab_id) = self.shell.active_tab_id() else {
            return;
        };
        let (cx, cy, cw, ch) = self.page_content_rect_for(width, height);
        let layout = self.page_scroll_layout_for(tab_id, width, height);
        if !layout.show_vertical && !layout.show_horizontal {
            return;
        }
        let scroll = self.tab_scroll_state(tab_id);
        let geometry = crate::page_scroll::scrollbar_geometry(&layout, scroll, cx, cy, cw, ch, self.scale_factor);
        let dragging = self.scrollbar_drag.map(|d| d.axis);
        crate::page_scroll::push_scrollbar_fills(
            &geometry,
            self.chrome_palette.scrollbar_track,
            self.chrome_palette.scrollbar_thumb,
            self.chrome_palette.scrollbar_thumb_hover,
            self.chrome_palette.scrollbar_thumb_active,
            self.scrollbar_hover,
            dragging,
            overlay_fills,
            overlay_rounded_rects,
        );
    }

/// 渲染页面内查找高亮（overlay 层；T15-d）。
    ///
    /// 全部匹配淡黄底、当前匹配橙底 + 描边（Chrome 习惯：半透明标记叠于文字上）。
    /// 用 `find_match_ranges` 缓存的文档坐标包围盒（与 `refresh_find_matches`
    /// 同源），按内容区 + 滚动偏移换算屏幕坐标并裁剪到视口。
    fn render_find_highlight_overlay(
        &mut self,
        overlay_fills: &mut Vec<FillPrimitive>,
        width: u32,
        height: u32,
    ) {
        if self.find_match_ranges.is_empty() {
            return;
        }
        let Some(tab_id) = self.shell.active_tab_id() else {
            return;
        };
        let (cx, cy, cw, ch) = self.page_content_rect_for(width, height);
        let scroll = self.tab_scroll_state(tab_id);
        // CSS 图元 × device scale × 页面 zoom（与 append_webview_primitives 同一换算）。
        let s = self.page_render_scale();
        let content_x_draw = cx - scroll.x;
        let content_y_draw = cy - scroll.y;
        let clip_top = cy;
        let clip_bottom = cy + ch;
        let clip_left = cx;
        let clip_right = cx + cw;
        let current = self.shell.find_state().current_match();
        for (idx, (_range, (x, top, w, h))) in self.find_match_ranges.iter().enumerate() {
            let (fill, is_current) = if Some(idx + 1) == Some(current) {
                (self.chrome_palette.find_current_match_bg, true)
            } else {
                (self.chrome_palette.find_other_match_bg, false)
            };
            // 文档坐标包围盒 → 屏幕矩形，裁剪到页面视口（部分可见时截断）。
            let dx = x * s + content_x_draw;
            let mut dt = top * s + content_y_draw;
            let mut dw = w * s;
            let mut dh = h * s;
            let right = dx + dw;
            let bottom = dt + dh;
            if bottom <= clip_top || dt >= clip_bottom || right <= clip_left || dx >= clip_right {
                continue;
            }
            let clipped_left = dx.max(clip_left);
            let clipped_top = dt.max(clip_top);
            let clipped_right = right.min(clip_right);
            let clipped_bottom = bottom.min(clip_bottom);
            dw = clipped_right - clipped_left;
            dh = clipped_bottom - clipped_top;
            dt = clipped_top;
            let dx = clipped_left;
            if dw <= 0.0 || dh <= 0.0 {
                continue;
            }
            if is_current {
                // 只画四条边，避免描边在文字下方再叠一层填色。
                let left = (dx - 1.0).max(clip_left);
                let top = (dt - 1.0).max(clip_top);
                let right = (clipped_right + 1.0).min(clip_right);
                let bottom = (clipped_bottom + 1.0).min(clip_bottom);
                let border = self.chrome_palette.find_current_match_border;
                for (x, y, w, h) in [
                    (left, top, right - left, dt - top),
                    (left, clipped_bottom, right - left, bottom - clipped_bottom),
                    (left, dt, dx - left, dh),
                    (clipped_right, dt, right - clipped_right, dh),
                ] {
                    if w > 0.0 && h > 0.0 {
                        overlay_fills.push(rect_fill(x, y, w, h, border));
                    }
                }
            }
            overlay_fills.push(rect_fill(dx, dt, dw.max(1.0), dh, fill));
        }
    }

    /// 渲染页面文本选区高亮（overlay 层；T19）。
    ///
    /// 与查找高亮同款 overlay 层渲染：此前画在 chrome fills 层会被页面自身
    /// 背景 fill（append 在其后）与 compositor 位图整面覆盖，拖选/Ctrl+A 后
    /// 高亮不可见（同 T15 前的查找高亮问题）。选区按 glyph 生成半透明蓝底
    /// （`text_selection_bg`，alpha 混合保证文字可读），文档坐标按内容区 +
    /// 滚动偏移换算屏幕坐标并裁剪到页面视口。
    fn render_selection_highlight_overlay(&self, overlay_fills: &mut Vec<FillPrimitive>, width: u32, height: u32) {
        let Some(tab_id) = self.shell.active_tab_id() else {
            return;
        };
        let Some(sel) = self.page_selection.get(&tab_id) else {
            return;
        };
        if sel.is_collapsed() {
            return;
        }
        let Some(primitives) = self.tabs.last_render(tab_id).map(|render| &render.primitives) else {
            return;
        };
        let (cx, cy, cw, ch) = self.page_content_rect_for(width, height);
        let scroll = self.tab_scroll_state(tab_id);
        // CSS 图元 × device scale × 页面 zoom（与 append_webview_primitives 同一换算）。
        let s = self.page_render_scale();
        let content_x_draw = cx - scroll.x;
        let content_y_draw = cy - scroll.y;
        let clip_top = cy;
        let clip_bottom = cy + ch;
        let clip_left = cx;
        let clip_right = cx + cw;
        let std::ops::Range { start, end } = sel.glyph_range(primitives.glyphs.len());
        if start >= end {
            return;
        }
        let glyphs = &primitives.glyphs[start..end];
        let measure = |glyph: &GlyphPrimitive, ch| self.measure_page_glyph_advance(glyph, ch);
        let hit_test = self.selection_hit_test_with_exclusions(tab_id);
        let spans = if let Some(hit_test) = hit_test {
            glyphs
                .split(|glyph| self.glyph_selection_behavior(hit_test, glyph) == zero_engine::hit_test::UserSelection::None)
                .flat_map(|run| crate::page_selection::highlight_spans(run, measure))
                .collect()
        } else {
            crate::page_selection::highlight_spans(glyphs, measure)
        };
        for (left, span_top, span_right, span_bottom) in spans {
            let x = left * s + content_x_draw;
            let top = span_top * s + content_y_draw;
            let right = span_right * s + content_x_draw;
            let bottom = span_bottom * s + content_y_draw;
            if bottom <= clip_top || top >= clip_bottom || right <= clip_left || x >= clip_right {
                continue;
            }
            // 文档坐标包围盒 → 屏幕矩形，裁剪到页面视口（与 render_find_highlight_overlay 同款截断）。
            let dx = x.max(clip_left);
            let dt = top.max(clip_top);
            let dw = (right.min(clip_right) - dx).max(1.0);
            let dh = (bottom.min(clip_bottom) - dt).max(1.0);
            overlay_fills.push(rect_fill(dx, dt, dw, dh, self.chrome_palette.text_selection_bg));
        }
    }

    /// 渲染崩溃恢复气泡（T20；overlay 层，覆盖页面内容）。
    ///
    /// Chrome "Restore pages?" 同款：上次异常退出（`clean_exit=false`）时询问
    /// 是否恢复会话。标题 + 说明 + 「恢复标签」主按钮 + 「关闭」次按钮；
    /// 矩形与按钮几何由 `session_restore_bubble_rect_for` /
    /// `session_restore_button_rects` 提供（与命中测试同源）。
    fn render_session_restore_bubble(
        &mut self,
        fills: &mut Vec<FillPrimitive>,
        glyphs: &mut Vec<GlyphDraw>,
        width: u32,
        height: u32,
        font_size: f32,
        s: f32,
    ) {
        if self.font_id.is_none() {
            return;
        }
        let (bx, by, bw, bh) = self.session_restore_bubble_rect_for(width, height);
        let border = s.max(1.0);
        let radius = layout::FIND_BAR_FLOAT_RADIUS * s;
        let pad = 12.0 * s;
        push_rounded_rect_fill(fills, bx, by, bw, bh, radius, self.chrome_palette.separator);
        push_rounded_rect_fill(
            fills,
            bx + border,
            by + border,
            bw - 2.0 * border,
            bh - 2.0 * border,
            (radius - border).max(0.0),
            self.chrome_palette.autocomplete_bg,
        );
        self.draw_ui_text(
            "恢复标签？",
            bx + pad,
            by + pad,
            font_size,
            self.chrome_palette.tab_text,
            glyphs,
        );
        self.draw_ui_text(
            "ZeroBrowser 未正常关闭，可恢复上次会话的标签页。",
            bx + pad,
            by + pad + font_size + 6.0 * s,
            font_size,
            self.chrome_palette.address_bar_placeholder,
            glyphs,
        );
        let (restore, dismiss) = Self::session_restore_button_rects((bx, by, bw, bh), s);
        let btn_radius = 4.0 * s;
        // 主按钮：页面加载蓝底白字；次按钮：工具栏底 + 常规文字。
        push_rounded_rect_fill(fills, restore.0, restore.1, restore.2, restore.3, btn_radius, self.chrome_palette.loading_indicator);
        push_rounded_rect_fill(fills, dismiss.0, dismiss.1, dismiss.2, dismiss.3, btn_radius, self.chrome_palette.toolbar_bg);
        let btn_text_y = restore.1 + (restore.3 - font_size) / 2.0;
        self.draw_ui_text("恢复标签", restore.0 + 14.0 * s, btn_text_y, font_size, Color::WHITE, glyphs);
        self.draw_ui_text(
            "关闭",
            dismiss.0 + (dismiss.2 - self.measure_ui_text_width("关闭", font_size)) / 2.0,
            btn_text_y,
            font_size,
            self.chrome_palette.tab_text,
            glyphs,
        );
    }

    /// 渲染窗口控制按钮（最小化 / 最大化 / 关闭）
    fn render_window_controls(
        &mut self,
        fills: &mut Vec<FillPrimitive>,
        glyphs: &mut Vec<GlyphDraw>,
        width: u32,
        s: f32,
    ) {
        let btn_w = layout::WINDOW_CONTROL_BTN_WIDTH * s;
        let bar_h = self.top_bar_height_for(s);
        let x0 = self.window_controls_origin_x(width as f32, s);
        let icon = self.chrome_palette.window_control_icon;
        // 窗口图标描边 1px，与 CPU/GPU backend 一致（CPU 的 floor/ceil 取整对 1px 矩形无放大效应）。
        let thickness = 1.0 * s;

        for i in 0..3 {
            let bx = x0 + i as f32 * btn_w;
            let hovered = self.window_control_hover == Some(i);
            let hover_bg = if i == 2 && hovered {
                self.chrome_palette.window_control_close_hover
            } else {
                self.chrome_palette.window_control_hover
            };

            let cx = bx + btn_w / 2.0;
            let cy = bar_h / 2.0;
            let hover_size = layout::WINDOW_CONTROL_HOVER_SIZE * s;
            let hover_x = cx - hover_size * 0.5;
            let hover_y = cy - hover_size * 0.5;
            if hovered {
                push_rounded_rect_fill(
                    fills,
                    hover_x,
                    hover_y,
                    hover_size,
                    hover_size,
                    layout::WINDOW_CONTROL_HOVER_RADIUS * s,
                    hover_bg,
                );
            }
            let icon_bg = if hovered {
                hover_bg
            } else {
                self.chrome_tab_strip_bg()
            };
            let rounded_icon = RoundedSquareStyle {
                thickness,
                radius: 2.0 * s,
                color: icon,
                background: icon_bg,
            };

            match i {
                0 => {
                    let line_w = 10.0 * s;
                    fills.push(rect_fill(
                        cx - line_w / 2.0,
                        cy - thickness / 2.0,
                        line_w,
                        thickness,
                        icon,
                    ));
                }
                1 if self.window_is_maximized => {
                    // 还原态：前框在左下、后框在右上，偏移约 30% 边长。
                    // 后框被前框遮挡左下，只露上+右两条边。
                    // size/off 取整数，避免亚像素导致四条边粗细不一致。
                    let size = 8.0 * s;
                    let off = (size * 0.3).round();
                    let back_left = cx - size / 2.0 + off / 2.0;
                    let back_top = cy - size / 2.0 - off / 2.0;
                    let front_left = cx - size / 2.0 - off / 2.0;
                    let front_top = cy - size / 2.0 + off / 2.0;
                    draw_hollow_rounded_square_top_right_only(
                        fills, back_left, back_top, size, rounded_icon,
                    );
                    draw_hollow_rounded_square(fills, front_left, front_top, size, rounded_icon);
                }
                1 => {
                    let size = 10.0 * s;
                    draw_hollow_rounded_square(fills, cx - size / 2.0, cy - size / 2.0, size, rounded_icon);
                }
                2 => {
                    let close_color = if hovered {
                        Color {
                            r: 255,
                            g: 255,
                            b: 255,
                            a: 255,
                        }
                    } else {
                        icon
                    };
                    crate::ui_icons::render_icon(
                        &mut self.font_loader,
                        glyphs,
                        crate::ui_icons::Icon::Close,
                        cx,
                        cy,
                        12.0 * s,
                        close_color,
                    );
                }
                _ => {}
            }
        }
    }

    /// 渲染导航按钮（矢量图标，不依赖字体符号覆盖）。
    /// 顶栏单行：y 从 0、行高为 TOP_BAR_HEIGHT，x 从导航原点起（展开态侧栏右缘；
    /// 收起态顶栏横跨整窗并在 macOS 让出 traffic lights 占位）。侧栏折叠按钮在
    /// 侧栏头部/图标轨内绘制（render_sidebar），不属于工具栏导航组。
    fn render_nav_buttons(
        &mut self,
        fills: &mut Vec<FillPrimitive>,
        glyphs: &mut Vec<GlyphDraw>,
        _font_size: f32,
        s: f32,
    ) {
        let x = self.nav_buttons_origin_x();
        let btn_w = layout::NAV_BUTTON_WIDTH * s;
        let btn_h = self.top_bar_height_for(s);
        let cy = btn_h / 2.0;

        let nav_icons = [
            crate::ui_icons::Icon::ChevronLeft,
            crate::ui_icons::Icon::ChevronRight,
            // 加载中显示停止（X）图标，点击停止加载。
            if self.shell.active_tab().is_some_and(|t| t.is_loading()) {
                crate::ui_icons::Icon::Close
            } else {
                crate::ui_icons::Icon::Refresh
            },
            crate::ui_icons::Icon::Home,
        ];
        // 启用态判定与历史记账同源：Tab::can_go_back/forward 是唯一算式，
        // smoke 断言面（app_smoke_state）从这里取同一结果（T4-I6）。
        let can_back = self.shell.active_tab().is_some_and(|tab| tab.can_go_back());
        let can_forward = self.shell.active_tab().is_some_and(|tab| tab.can_go_forward());
        let nav_enabled = [can_back, can_forward, true, true];
        let hover_diameter = layout::NAV_BUTTON_HOVER_DIAMETER * s;

        for (i, &icon) in nav_icons.iter().enumerate() {
            let bx = x + btn_w * i as f32;
            let cx = bx + btn_w / 2.0;
            let enabled = nav_enabled[i];
            let hovered = enabled && self.pointer_in_rect(bx, 0.0, btn_w, btn_h);
            let pressed = hovered && self.left_button_down && enabled;
            if pressed {
                push_circle_fill(fills, cx, cy, hover_diameter, self.chrome_palette.nav_button_pressed);
            } else if hovered {
                push_circle_fill(fills, cx, cy, hover_diameter, self.chrome_palette.tab_hover_bg);
            }
            let color = if !enabled {
                self.chrome_palette.nav_button_disabled
            } else if hovered {
                self.chrome_palette.address_bar_text
            } else {
                self.chrome_palette.nav_button
            };
            crate::ui_icons::render_icon(
                &mut self.font_loader,
                glyphs,
                icon,
                cx,
                cy,
                layout::CHROME_ICON_SIZE * s,
                color,
            );
        }
    }


    fn byte_at_char(text: &str, char_idx: usize) -> usize {
        if char_idx == 0 {
            return 0;
        }
        text.char_indices().nth(char_idx).map(|(i, _)| i).unwrap_or(text.len())
    }

    fn chars_slice(text: &str, start: usize, end: usize) -> &str {
        let b0 = Self::byte_at_char(text, start);
        let b1 = Self::byte_at_char(text, end);
        &text[b0..b1]
    }

    /// 渲染书签栏。维持横向布局，x 起点为侧栏宽（垂直标签侧栏占左缘全高）。
    #[allow(clippy::too_many_arguments)]
    fn render_bookmarks_bar(
        &mut self,
        fills: &mut Vec<FillPrimitive>,
        glyphs: &mut Vec<GlyphDraw>,
        width: u32,
        x_offset: f32,
        y: f32,
        s: f32,
    ) {
        if self.font_id.is_none() {
            return;
        }

        let bar_h = layout::BOOKMARKS_BAR_HEIGHT * s;
        let bar_w = (width as f32 - x_offset).max(0.0);
        fills.push(rect_fill(
            x_offset,
            y,
            bar_w,
            bar_h,
            self.chrome_palette.bookmarks_bar_bg,
        ));
        fills.push(rect_fill(
            x_offset,
            y + bar_h - s.max(1.0),
            bar_w,
            s.max(1.0),
            self.chrome_palette.separator,
        ));

        let font_size = layout::BOOKMARKS_BAR_FONT_SIZE * s;
        let icon_size = layout::BOOKMARKS_BAR_ICON_SIZE * s;
        let mut bx = x_offset + layout::BOOKMARKS_BAR_PAD_H * s;
        let item_h = (bar_h - 4.0 * s).max(0.0);
        let item_y = y + (bar_h - item_h) * 0.5;
        let icon_cy = y + bar_h * 0.5;

        let bookmarks = self.shell.bookmarks();
        for bm in bookmarks.list_root() {
            let label = bm.title();
            let label_w = self.measure_ui_text_width(label, font_size);
            let item_w = layout::BOOKMARKS_BAR_ITEM_PAD_H * s * 2.0
                + icon_size
                + layout::BOOKMARKS_BAR_ICON_GAP * s
                + label_w;

            let mx = self.mouse_pos.0 as f32;
            let my = self.mouse_pos.1 as f32;
            if mx >= bx && mx < bx + item_w && my >= y && my < y + bar_h {
                push_rounded_rect_fill(
                    fills,
                    bx,
                    item_y,
                    item_w,
                    item_h,
                    layout::BOOKMARKS_BAR_ITEM_RADIUS * s,
                    self.chrome_palette.bookmarks_bar_hover_bg,
                );
            }

            let icon_cx = bx + layout::BOOKMARKS_BAR_ITEM_PAD_H * s + icon_size * 0.5;
            let bm_url = bm.url();
            let favicon_ch =
                crate::tab_favicon::bookmark_favicon_glyph(&mut self.font_loader, bm_url, icon_size);
            glyphs.push(GlyphDraw {
                ch: favicon_ch,
                font_glyph_index: None,
                x: icon_cx - icon_size * 0.5,
                baseline_y: icon_cy + icon_size * 0.5,
                color: self.chrome_palette.bookmarks_bar_icon,
                font_id: crate::tab_favicon::FAVICON_FONT_ID,
                font_variations: None,
                font_size: icon_size,
                rotation: 0.0,
            });
            let text_x = bx + layout::BOOKMARKS_BAR_ITEM_PAD_H * s + icon_size + layout::BOOKMARKS_BAR_ICON_GAP * s;
            let (text_top, _) = self.ui_text_centered_in_height(bar_h, font_size);
            self.draw_ui_text(
                label,
                text_x,
                y + text_top,
                font_size,
                self.chrome_palette.bookmarks_bar_text,
                glyphs,
            );

            bx += item_w + layout::BOOKMARKS_BAR_ITEM_GAP * s;
            if bx > width as f32 - 40.0 * s {
                break;
            }
        }
    }

    /// 渲染页面视口 drop shadow（非最大化时；最大化/全屏时跳过）。
    ///
    /// 在 `render_page_frame` 之前调用，阴影绘制在页面背景之下、chrome 背景之上。
    fn render_page_frame_shadow(&self, shadows: &mut Vec<ShadowPrimitive>, x: f32, y: f32, w: f32, h: f32) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        if self.window_is_maximized || self.window_is_fullscreen {
            return;
        }
        let s = self.scale_factor;
        let blur = layout::PAGE_FRAME_SHADOW_BLUR * s;
        let offset_y = layout::PAGE_FRAME_SHADOW_OFFSET_Y * s;
        let alpha = layout::PAGE_FRAME_SHADOW_ALPHA;
        // 阴影颜色：黑色按 alpha 叠加。亮色/暗色主题都用黑底低不透明度，避免额外配色。
        let color = Color { r: 0, g: 0, b: 0, a: alpha };
        shadows.push(ShadowPrimitive {
            rect: Rect::new(x, y, w, h),
            color,
            offset_x: 0.0,
            offset_y,
            blur_radius: blur,
            spread_radius: 0.0,
            inset: false,
            clip: None,
            clip_out: None,
        });
    }

    /// 渲染页面视口背景（外圈边框色圆角 + 内圈页面底色）
    fn render_page_frame(&self, fills: &mut Vec<FillPrimitive>, x: f32, y: f32, w: f32, h: f32, s: f32) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let radius = self.effective_page_frame_radius();
        let border = self.effective_page_frame_border();
        if radius <= 0.0 && border <= 0.0 {
            fills.push(rect_fill(x, y, w, h, self.chrome_palette.page_bg));
            return;
        }
        let _ = s;
        let inner_r = (radius - border).max(0.0);
        push_rounded_rect_fill(fills, x, y, w, h, radius, self.chrome_palette.separator);
        push_rounded_rect_fill(
            fills,
            x + border,
            y + border,
            w - 2.0 * border,
            h - 2.0 * border,
            inner_r,
            self.chrome_palette.page_bg,
        );
    }

    /// 清掉圆角外溢出的页面像素（内圈用边框色、外圈用 gutter 色）。
    fn render_page_frame_corner_masks(&self, fills: &mut Vec<FillPrimitive>, width: u32, height: u32, s: f32) {
        let outer_r = self.effective_page_frame_radius();
        if outer_r <= 0.0 {
            return;
        }
        let _ = s;
        let (fx, fy, fw, fh) = self.page_frame_rect_for(width, height);
        push_rounded_rect_outside_corner_masks(fills, fx, fy, fw, fh, outer_r, self.chrome_palette.tab_active_bg);

        let (cx, cy, cw, ch) = self.page_content_rect_for(width, height);
        let border = self.effective_page_frame_border();
        let inner_r = (outer_r - border).max(0.0);
        push_rounded_rect_outside_corner_masks(fills, cx, cy, cw, ch, inner_r, self.chrome_palette.separator);
    }

    /// 渲染页面视口灰色描边（在内容之上绘制，避免圆角处被内容污染）
    fn render_page_frame_border(&self, fills: &mut Vec<FillPrimitive>, x: f32, y: f32, w: f32, h: f32, s: f32) {
        let radius = self.effective_page_frame_radius();
        let border = self.effective_page_frame_border();
        if w <= 0.0 || h <= 0.0 || radius <= 0.0 || border <= 0.0 {
            return;
        }
        let _ = s;
        push_rounded_rect_border(fills, x, y, w, h, radius, border, self.chrome_palette.separator);
    }

    /// Wayland 无系统装饰时，为非最大化窗口绘制 1px 外框描边。
    fn render_custom_window_frame_border(&self, fills: &mut Vec<FillPrimitive>, width: u32, height: u32, s: f32) {
        if !self.uses_custom_window_controls() || self.window_is_maximized {
            return;
        }

        let border = layout::WINDOW_FRAME_BORDER * s;
        let w = width as f32;
        let h = height as f32;
        // 使用专用的 window_frame_border 颜色，与 separator 区分，
        // 保证亮/暗色主题下窗口外框都有明确的视觉边界。
        // 注：窗口几何本身为直角（Wayland client-side rounded window 需 compositor 支持），
        // 故自绘描边保持直角，避免与实际窗口形状冲突产生透明缺口。
        let color = self.chrome_palette.window_frame_border;

        fills.push(rect_fill(0.0, 0.0, w, border, color));
        fills.push(rect_fill(0.0, h - border, w, border, color));
        fills.push(rect_fill(0.0, border, border, h - 2.0 * border, color));
        fills.push(rect_fill(w - border, border, border, h - 2.0 * border, color));
    }

    /// 渲染页面内容
    #[allow(clippy::too_many_arguments)]
    fn render_page_content(
        &mut self,
        fills: &mut Vec<FillPrimitive>,
        glyphs: &mut Vec<GlyphDraw>,
        _width: u32,
        content_x: f32,
        page_y: f32,
        font_size: f32,
        s: f32,
    ) {
        let content_y_offset = 0.0;

        let (title, url, is_loading) = match self.shell.active_tab() {
            Some(tab) => (
                tab.title().unwrap_or("").to_string(),
                tab.url().unwrap_or("").to_string(),
                tab.is_loading(),
            ),
            None => return,
        };

        let mut y = page_y + content_y_offset;

        // compositor 页面帧只负责已确认的偏移；尚未确认时必须绘制全文档图元。
        let tab_id = self.shell.active_tab_id().unwrap();
        let scroll = self.tab_scroll_state(tab_id);
        let layout = self.page_scroll_layout(tab_id);
        let has_composite_paint = self.tabs.snapshot(tab_id).is_some_and(|s| s.should_composite_paint());
        let compositor_status = self.compositor_status();
        let compositor_scroll_confirmed = self.compositor_scroll_confirmed(tab_id, scroll);
        let use_compositor_viewport = (scroll.x == 0.0 && scroll.y == 0.0)
            || (crate::compositor_client::scroll_transform_enabled() && compositor_scroll_confirmed);

        if compositor_controls_page(compositor_status)
            && compositor_status == crate::compositor_client::CompositorStatus::Healthy
            && use_compositor_viewport
            && self.tabs.compositor_frame(tab_id).is_some()
        {
            return;
        }
        // 未走 compositor 视口位图时，页面由 get_webview_extra_primitives 返回完整
        // 文档图元（含 draw_order）；这里不再把页面 fills/glyphs 混入 chrome 场景，
        // 否则滚动回退退化为类型分桶，与静态绘制顺序/颜色不一致。
        if has_composite_paint {
            if self.tabs.page_focus_in_text_input(tab_id)
                && let Some((x, y, _width, height)) = self.tabs.page_ime_rect(tab_id)
            {
                fills.push(rect_fill(
                    layout.viewport_x - scroll.x + x,
                    layout.viewport_y - scroll.y + y,
                    1.0,
                    height.max(1.0),
                    self.chrome_palette.address_bar_text,
                ));
            }
            return;
        }

        if !title.is_empty() {
            self.draw_ui_text(
                &title,
                content_x + 20.0 * s,
                y + 20.0 * s,
                24.0 * s,
                self.chrome_palette.page_title,
                glyphs,
            );
            y += 52.0 * s;
        }

        if !url.is_empty() {
            self.draw_ui_text(
                &url,
                content_x + 20.0 * s,
                y,
                12.0 * s,
                self.chrome_palette.page_url,
                glyphs,
            );
            y += 28.0 * s;
        }

        if is_loading {
            self.draw_ui_text(
                "Loading...",
                content_x + 20.0 * s,
                y,
                font_size,
                self.chrome_palette.page_hint,
                glyphs,
            );
        } else if title.is_empty() && url.is_empty() {
            self.draw_ui_text(
                "Welcome to ZeroBrowser — Press L to focus address bar, T for new tab",
                content_x + 20.0 * s,
                y,
                font_size,
                self.chrome_palette.page_hint,
                glyphs,
            );
        }
    }

    /// 渲染浮动查找栏
    fn render_find_bar(
        &mut self,
        fills: &mut Vec<FillPrimitive>,
        glyphs: &mut Vec<GlyphDraw>,
        width: u32,
        height: u32,
        font_size: f32,
        s: f32,
    ) {
        if self.font_id.is_none() {
            return;
        }

        let (bar_x, y, bar_w, bar_h) = self.find_bar_rect_for(width, height);
        let radius = layout::FIND_BAR_FLOAT_RADIUS * s;
        let border = s.max(1.0);

        push_rounded_rect_fill(fills, bar_x, y, bar_w, bar_h, radius, self.chrome_palette.find_bar_border);
        push_rounded_rect_fill(
            fills,
            bar_x + border,
            y + border,
            bar_w - 2.0 * border,
            bar_h - 2.0 * border,
            (radius - border).max(0.0),
            self.chrome_palette.find_bar_bg,
        );

        let display = if self.find_input.is_empty() {
            "Find...".to_string()
        } else {
            self.find_input.clone()
        };
        let text_color = if self.find_input.is_empty() {
            self.chrome_palette.find_match_text
        } else {
            self.chrome_palette.find_bar_text
        };
        self.draw_ui_text(
            &display,
            bar_x + 12.0 * s,
            y + (bar_h - font_size) * 0.5,
            font_size,
            text_color,
            glyphs,
        );

        let find_state = self.shell.find_state();
        // 选项切换按钮（区分大小写 / 全字匹配）位置，位于匹配数与 prev 按钮之间。
        let case_btn_x = bar_x + bar_w - 160.0 * s;
        let whole_btn_x = bar_x + bar_w - 130.0 * s;
        if find_state.total_matches() > 0 {
            // 色阶：当前项用主文本色强调，分隔符与总数用次要色，符合 Chrome 习惯。
            let current_str = find_state.current_match().to_string();
            let rest_str = format!("/{}", find_state.total_matches());
            let match_x = bar_x + bar_w - 200.0 * s;
            let match_y = y + (bar_h - font_size) * 0.5;
            let current_w = self.measure_ui_text_width(&current_str, font_size);
            self.draw_ui_text(&current_str, match_x, match_y, font_size, self.chrome_palette.find_bar_text, glyphs);
            self.draw_ui_text(
                &rest_str,
                match_x + current_w,
                match_y,
                font_size,
                self.chrome_palette.find_match_text,
                glyphs,
            );
            // 循环提示后缀
            if let Some(wrap) = find_state.last_wrap() {
                let suffix = match wrap {
                    FindWrapHint::WrappedToStart => "  ↻",
                    FindWrapHint::WrappedToEnd => "  ↺",
                };
                let rest_w = self.measure_ui_text_width(&rest_str, font_size);
                self.draw_ui_text(
                    suffix,
                    match_x + current_w + rest_w,
                    match_y,
                    font_size,
                    self.chrome_palette.find_match_text,
                    glyphs,
                );
            }
        } else if !self.find_input.is_empty() {
            let no_match_x = bar_x + bar_w - 200.0 * s;
            self.draw_ui_text(
                "No matches",
                no_match_x,
                y + (bar_h - font_size) * 0.5,
                font_size,
                self.chrome_palette.find_match_text,
                glyphs,
            );
        }

        // 选项切换按钮：激活态用主色背景 + 白字，未激活态用次要文字。
        let opt_btn_w = 28.0 * s;
        let opt_font = font_size * 0.82;
        let opt_y = y + (bar_h - opt_font) * 0.5;
        for (bx, label, active) in [
            (case_btn_x, "Aa", find_state.case_sensitive()),
            (whole_btn_x, "W•", find_state.whole_word()),
        ] {
            let hovered = self.pointer_in_rect(bx, y, opt_btn_w, bar_h);
            if active {
                push_rounded_rect_fill(
                    fills,
                    bx + 2.0 * s,
                    y + 3.0 * s,
                    opt_btn_w - 4.0 * s,
                    bar_h - 6.0 * s,
                    4.0 * s,
                    self.chrome_palette.find_active_option_bg,
                );
            } else if hovered {
                push_circle_fill(
                    fills,
                    bx + opt_btn_w / 2.0,
                    y + bar_h / 2.0,
                    layout::NAV_BUTTON_HOVER_DIAMETER * s,
                    self.chrome_palette.tab_hover_bg,
                );
            }
            let color = if active {
                self.chrome_palette.find_active_option_text
            } else if hovered {
                self.chrome_palette.address_bar_text
            } else {
                self.chrome_palette.find_match_text
            };
            let lw = self.measure_ui_text_width(label, opt_font);
            self.draw_ui_text(label, bx + (opt_btn_w - lw) / 2.0, opt_y, opt_font, color, glyphs);
        }

        let btn_y = y + (bar_h - font_size) * 0.5;
        let prev_x = bar_x + bar_w - 100.0 * s;
        let next_x = bar_x + bar_w - 70.0 * s;
        let close_x = bar_x + bar_w - 40.0 * s;
        let btn_w = 24.0 * s;
        let icon_size = 16.0 * s;
        let btn_cy = btn_y + font_size * 0.5;

        for (bx, icon) in [
            (prev_x, crate::ui_icons::Icon::ChevronUp),
            (next_x, crate::ui_icons::Icon::ChevronDown),
            (close_x, crate::ui_icons::Icon::Close),
        ] {
            let icon_cx = bx + btn_w / 2.0;
            let hovered = self.pointer_in_rect(bx, y, btn_w, bar_h);
            if hovered {
                // 图标按钮类统一使用圆形 hover（与导航按钮、地址栏 slot 一致）。
                push_circle_fill(
                    fills,
                    icon_cx,
                    btn_cy,
                    layout::NAV_BUTTON_HOVER_DIAMETER * s,
                    self.chrome_palette.tab_hover_bg,
                );
            }
            let icon_color = if hovered {
                self.chrome_palette.address_bar_text
            } else {
                self.chrome_palette.find_bar_text
            };
            crate::ui_icons::render_icon(
                &mut self.font_loader,
                glyphs,
                icon,
                icon_cx,
                btn_cy,
                icon_size,
                icon_color,
            );
        }
    }

    /// 渲染自动补全下拉
    /// 绘制带匹配高亮的 URL：匹配段用 `autocomplete_text` 深色、其余 `autocomplete_url`
    /// 灰（T36，对照 Chrome omnibox 匹配文字加深）。匹配区间在**截断后**的文本上重找
    /// ——截断点之后的匹配自然不标（首现语义与全长一致）。
    #[allow(clippy::too_many_arguments)]
    fn draw_url_with_match_highlight(
        &self,
        url: &str,
        query: &str,
        x: f32,
        y: f32,
        font_size: f32,
        area_w: f32,
        glyphs: &mut Vec<GlyphDraw>,
    ) {
        let truncated = self.truncate_ui_text(url, area_w, font_size);
        let Some((start, end)) = zero_browser_shell::find_match_range(&truncated, query) else {
            self.draw_ui_text(&truncated, x, y, font_size, self.chrome_palette.autocomplete_url, glyphs);
            return;
        };
        let segments = [
            (&truncated[..start], self.chrome_palette.autocomplete_url),
            (&truncated[start..end], self.chrome_palette.autocomplete_text),
            (&truncated[end..], self.chrome_palette.autocomplete_url),
        ];
        let mut cursor = x;
        for (segment, color) in segments {
            if segment.is_empty() {
                continue;
            }
            self.draw_ui_text(segment, cursor, y, font_size, color, glyphs);
            cursor += self.measure_ui_text_width(segment, font_size);
        }
    }

    fn render_autocomplete(
        &mut self,
        fills: &mut Vec<FillPrimitive>,
        glyphs: &mut Vec<GlyphDraw>,
        _width: u32,
        font_size: f32,
        s: f32,
    ) {
        if self.font_id.is_none() {
            return;
        }

        let (bar_x, _, bar_w, _) = self.address_bar_layout();
        // 下拉顶 = 顶栏底（与旧 toolbar_h 顶同语义：地址行下方展开）。
        let dropdown_y = self.top_bar_height_for(s);

        let visible_count = self
            .autocomplete
            .suggestions
            .len()
            .min(layout::AUTOCOMPLETE_MAX_VISIBLE);
        let row_h = layout::AUTOCOMPLETE_ROW_HEIGHT * s;
        let dropdown_h = visible_count as f32 * row_h;
        let radius = layout::AUTOCOMPLETE_DROPDOWN_RADIUS * s;
        let pad_h = layout::AUTOCOMPLETE_ROW_PAD_H * s;
        let pad_v = layout::AUTOCOMPLETE_ROW_PAD_V * s;
        let title_size = font_size * 0.92;
        let url_size = font_size * 0.78;
        // 匹配高亮以用户原始输入为查询；键盘导航同步后地址栏已是建议文本，
        // 用它自身匹配会把整条 URL 加深（保持与 Chrome 一致的键入段高亮）。
        let match_query = self.autocomplete.pre_nav_text.as_deref().unwrap_or(self.address_bar.text());

        push_rounded_rect_fill(
            fills,
            bar_x,
            dropdown_y,
            bar_w,
            dropdown_h,
            radius,
            self.chrome_palette.separator,
        );
        push_rounded_rect_fill(
            fills,
            bar_x + s.max(1.0),
            dropdown_y + s.max(1.0),
            bar_w - 2.0 * s.max(1.0),
            dropdown_h - 2.0 * s.max(1.0),
            (radius - s.max(1.0)).max(0.0),
            self.chrome_palette.autocomplete_bg,
        );

        for (i, sug) in self.autocomplete.suggestions.iter().take(visible_count).enumerate() {
            let row_y = dropdown_y + i as f32 * row_h;
            let is_hovered = self.autocomplete.hovered_index == Some(i);
            let is_selected = self.autocomplete.hovered_index.is_none() && self.autocomplete.selected_index == Some(i);
            if is_hovered {
                fills.push(rect_fill(
                    bar_x + s.max(1.0),
                    row_y,
                    bar_w - 2.0 * s.max(1.0),
                    row_h,
                    self.chrome_palette.autocomplete_hover_bg,
                ));
            } else if is_selected {
                fills.push(rect_fill(
                    bar_x + s.max(1.0),
                    row_y,
                    bar_w - 2.0 * s.max(1.0),
                    row_h,
                    self.chrome_palette.autocomplete_selected_bg,
                ));
            }

            // 来源标记：图标化（搜索=放大镜，书签=实心星，历史=时钟字符）
            let icon_size = font_size * 0.95;
            let icon_cx = bar_x + pad_h + icon_size * 0.5;
            let icon_cy = row_y + row_h * 0.5;
            let text_x = bar_x + pad_h + icon_size + 10.0 * s;
            let title_area_w = (bar_w - (text_x - bar_x) - pad_h).max(0.0);

            match sug.source() {
                SuggestionSource::Search => {
                    crate::ui_icons::render_icon(
                        &mut self.font_loader,
                        glyphs,
                        crate::ui_icons::Icon::Search,
                        icon_cx,
                        icon_cy,
                        icon_size,
                        self.chrome_palette.autocomplete_url,
                    );
                    // 主标题：搜索词（深色，加粗感由字号体现）
                    let title = sug.title();
                    let truncated = self.truncate_ui_text(title, title_area_w, title_size);
                    self.draw_ui_text(
                        &truncated,
                        text_x,
                        row_y + pad_v,
                        title_size,
                        self.chrome_palette.autocomplete_text,
                        glyphs,
                    );
                    // 副标题："<query> — 在 <Engine> 中搜索"（灰色）
                    let engine_name = self.shell.settings().search_engine.display_name();
                    let hint = format!("{truncated} — {engine_name} 搜索");
                    let truncated_hint = self.truncate_ui_text(&hint, title_area_w, url_size);
                    self.draw_ui_text(
                        &truncated_hint,
                        text_x,
                        row_y + pad_v + title_size + 2.0 * s,
                        url_size,
                        self.chrome_palette.autocomplete_url,
                        glyphs,
                    );
                }
                SuggestionSource::Bookmark => {
                    crate::ui_icons::render_icon(
                        &mut self.font_loader,
                        glyphs,
                        crate::ui_icons::Icon::StarFilled,
                        icon_cx,
                        icon_cy,
                        icon_size,
                        self.chrome_palette.autocomplete_bookmark,
                    );
                    let title = sug.title();
                    let truncated_title = self.truncate_ui_text(title, title_area_w, title_size);
                    self.draw_ui_text(
                        &truncated_title,
                        text_x,
                        row_y + pad_v,
                        title_size,
                        self.chrome_palette.autocomplete_text,
                        glyphs,
                    );
                    let url = sug.url();
                    self.draw_url_with_match_highlight(
                        url,
                        match_query,
                        text_x,
                        row_y + pad_v + title_size + 2.0 * s,
                        url_size,
                        title_area_w,
                        glyphs,
                    );
                }
                SuggestionSource::History => {
                    crate::ui_icons::render_icon(
                        &mut self.font_loader,
                        glyphs,
                        crate::ui_icons::Icon::Clock,
                        icon_cx,
                        icon_cy,
                        icon_size,
                        self.chrome_palette.autocomplete_url,
                    );
                    let title = sug.title();
                    let truncated_title = self.truncate_ui_text(title, title_area_w, title_size);
                    self.draw_ui_text(
                        &truncated_title,
                        text_x,
                        row_y + pad_v,
                        title_size,
                        self.chrome_palette.autocomplete_text,
                        glyphs,
                    );
                    let url = sug.url();
                    self.draw_url_with_match_highlight(
                        url,
                        match_query,
                        text_x,
                        row_y + pad_v + title_size + 2.0 * s,
                        url_size,
                        title_area_w,
                        glyphs,
                    );
                }
            }
        }
    }

    /// Records an animation redraw request after the first unfinished menu frame.
    pub(crate) fn trace_menu_animation_redraw(&self) {
        if let Some(opacity) = self.menu_anim_drawn_opacity
            && opacity < 1.0
        {
            menu_animation_trace("menu_animation_redraw", self.menu_anim_start, opacity);
        }
    }

    /// 渲染右键上下文菜单
    fn render_context_menu(&mut self, fills: &mut Vec<FillPrimitive>, glyphs: &mut Vec<GlyphDraw>, s: f32) {
        if self.font_id.is_none() {
            return;
        }

        // 打开渐入（Chrome 同款）：150ms 内 alpha 渐到 1；渐入期间持续请求重绘
        // 驱动下一帧。关闭无过渡（menu_anim_start 已随 visible=false 清除）。
        let opacity = match self.menu_anim_start {
            Some(start) => (start.elapsed().as_secs_f32() / MENU_FADE_IN_SECONDS).min(1.0),
            None => 1.0,
        };
        menu_animation_trace("menu_frame", self.menu_anim_start, opacity);
        // T28-P37：记录已绘制透明度——tick_menu_fade 据此判定完成帧已上屏并自终止。
        self.menu_anim_drawn_opacity = Some(opacity);
        if opacity < 1.0 {
            self.needs_redraw = true;
        }
        let fade = |color: Color| fade_color(color, opacity);

        let menu_x = self.context_menu.x;
        let menu_y = self.context_menu.y;
        let row_h = layout::CONTEXT_MENU_ROW_HEIGHT * s;
        let menu_w = layout::CONTEXT_MENU_WIDTH * s;
        let menu_h = self.context_menu_total_height();
        let font_size = layout::CHROME_FONT_SIZE * s;
        let radius = layout::CONTEXT_MENU_RADIUS * s;
        let border = s.max(1.0);
        let pad_h = layout::CONTEXT_MENU_PAD_H * s;

        push_rounded_rect_fill(fills, menu_x, menu_y, menu_w, menu_h, radius, fade(self.chrome_palette.context_menu_separator));
        push_rounded_rect_fill(
            fills,
            menu_x + border,
            menu_y + border,
            menu_w - 2.0 * border,
            menu_h - 2.0 * border,
            (radius - border).max(0.0),
            fade(self.chrome_palette.context_menu_bg),
        );

        for (i, item) in self.context_menu.items.iter().enumerate() {
            let row_y = menu_y + self.context_menu_row_y(i);

            if item.is_separator() {
                // separator 占紧凑高度，绘制居中的细线。
                let sep_h = layout::CONTEXT_MENU_SEPARATOR_HEIGHT * s;
                let sep_y = row_y + sep_h / 2.0;
                fills.push(rect_fill(
                    menu_x + pad_h,
                    sep_y,
                    menu_w - 2.0 * pad_h,
                    border,
                    fade(self.chrome_palette.context_menu_separator),
                ));
                continue;
            }

            // 分段行（T7 Zoom 行）：整行等分为段，各段标签居中；仅悬停段高亮，
            // 不渲染快捷键/子菜单箭头。
            if let Some(segments) = item.segments() {
                let seg_w = menu_w / segments.len() as f32;
                for (si, seg) in segments.iter().enumerate() {
                    let seg_x = menu_x + seg_w * si as f32;
                    let seg_hovered =
                        self.context_menu.hovered_index == Some(i)
                            && self.context_menu.hovered_segment == Some(si)
                            && seg.enabled();
                    if seg_hovered {
                        fills.push(rect_fill(
                            seg_x + border,
                            row_y,
                            (seg_w - 2.0 * border).max(0.0),
                            row_h,
                            fade(self.chrome_palette.context_menu_hover_bg),
                        ));
                    }
                    let label_w = self.measure_ui_text_width(seg.label(), font_size);
                    self.draw_ui_text(
                        seg.label(),
                        seg_x + (seg_w - label_w) * 0.5,
                        row_y + (row_h - font_size) * 0.5,
                        font_size,
                        fade(self.chrome_palette.context_menu_text),
                        glyphs,
                    );
                }
                continue;
            }

            let is_hovered = self.context_menu.hovered_index == Some(i);
            let is_disabled = !item.enabled();
            let is_sub_open = self.context_menu.open_sub_menu == Some(i);

            // hover 或子菜单展开时高亮（submenu 父项展开时保持高亮）。
            if (is_hovered || is_sub_open) && !is_disabled {
                fills.push(rect_fill(
                    menu_x + border,
                    row_y,
                    menu_w - 2.0 * border,
                    row_h,
                    fade(self.chrome_palette.context_menu_hover_bg),
                ));
            }

            let text_color = if is_disabled {
                fade(self.chrome_palette.page_hint)
            } else {
                fade(self.chrome_palette.context_menu_text)
            };

            let label = {
                let raw = item.label();
                if !item.is_sub_menu() && item.shortcut().is_some() {
                    let shortcut_w = self.measure_ui_text_width(item.shortcut().unwrap_or(""), font_size);
                    let max_w = menu_w - 2.0 * pad_h - shortcut_w - 8.0 * s;
                    self.truncate_ui_text(raw, max_w, font_size)
                } else {
                    raw.to_string()
                }
            };
            self.draw_ui_text(
                &label,
                menu_x + pad_h,
                row_y + (row_h - font_size) * 0.5,
                font_size,
                text_color,
                glyphs,
            );

            // 快捷键提示（右对齐，子菜单项不显示以免与箭头冲突）。
            if !item.is_sub_menu() {
                if let Some(shortcut) = item.shortcut() {
                    let w = self.measure_ui_text_width(shortcut, font_size);
                    let x = menu_x + menu_w - pad_h - w;
                    self.draw_ui_text(
                        shortcut,
                        x,
                        row_y + (row_h - font_size) * 0.5,
                        font_size,
                        fade(self.chrome_palette.page_hint),
                        glyphs,
                    );
                }
            }

            // 子菜单右侧箭头。
            if item.is_sub_menu() {
                let arrow_cx = menu_x + menu_w - pad_h - 6.0 * s;
                crate::ui_icons::render_icon(
                    &mut self.font_loader,
                    glyphs,
                    crate::ui_icons::Icon::ChevronRight,
                    arrow_cx,
                    row_y + row_h * 0.5,
                    12.0 * s,
                    text_color,
                );
            }
        }

        // 渲染展开的子菜单面板（默认右侧浮层；右侧空间不足时自动翻转到左侧）。
        if let Some(parent_idx) = self.context_menu.open_sub_menu
            && let Some(parent) = self.context_menu.items.get(parent_idx)
            && let Some(children) = parent.children()
            && !children.is_empty()
        {
            let (sub_x, sub_y, sub_w, sub_h) = self.sub_menu_panel_rect(parent_idx);
            push_rounded_rect_fill(fills, sub_x, sub_y, sub_w, sub_h, radius, fade(self.chrome_palette.context_menu_separator));
            push_rounded_rect_fill(
                fills,
                sub_x + border,
                sub_y + border,
                sub_w - 2.0 * border,
                sub_h - 2.0 * border,
                (radius - border).max(0.0),
                fade(self.chrome_palette.context_menu_bg),
            );

            for (ci, child) in children.iter().enumerate() {
                let crow_y = sub_y + self.sub_menu_row_y(parent_idx, ci);
                if child.is_separator() {
                    let sep_h = layout::CONTEXT_MENU_SEPARATOR_HEIGHT * s;
                    let sep_y = crow_y + sep_h / 2.0;
                    fills.push(rect_fill(
                        sub_x + pad_h,
                        sep_y,
                        sub_w - 2.0 * pad_h,
                        border,
                        fade(self.chrome_palette.context_menu_separator),
                    ));
                    continue;
                }
                let c_hovered = self.context_menu.sub_menu_hovered == Some(ci);
                let c_disabled = !child.enabled();
                if c_hovered && !c_disabled {
                    fills.push(rect_fill(
                        sub_x + border,
                        crow_y,
                        sub_w - 2.0 * border,
                        row_h,
                        fade(self.chrome_palette.context_menu_hover_bg),
                    ));
                }
                let c_color = if c_disabled {
                    fade(self.chrome_palette.page_hint)
                } else {
                    fade(self.chrome_palette.context_menu_text)
                };
                self.draw_ui_text(
                    child.label(),
                    sub_x + pad_h,
                    crow_y + (row_h - font_size) * 0.5,
                    font_size,
                    c_color,
                    glyphs,
                );
            }
        }
    }

    /// 渲染链接悬停浮动状态栏（Chrome 风格：左下角胶囊，宽度随内容）。
    ///
    /// 显示内容优先级：悬停链接 URL → 页面加载中时的「正在加载 {域名}…」反馈（加载
    /// 完成即消失，T8）；两者皆无时不渲染。
    fn render_floating_link_status(
        &mut self,
        fills: &mut Vec<FillPrimitive>,
        glyphs: &mut Vec<GlyphDraw>,
        width: u32,
        height: u32,
        s: f32,
    ) {
        let is_loading = self.shell.active_tab().is_some_and(|t| t.is_loading());
        let display: String = if let Some(url) = self.hovered_link_url.as_deref() {
            url.to_string()
        } else if is_loading {
            let Some(url) = self.shell.active_tab().and_then(|t| t.url()) else {
                return;
            };
            let language = UiLanguage::detect_from_env();
            match url_display_host(url) {
                Some(host) => match language {
                    UiLanguage::ZhCn => format!("正在加载 {host}…"),
                    UiLanguage::EnUs => format!("Loading {host}…"),
                },
                None => match language {
                    UiLanguage::ZhCn => format!("正在加载 {url}…"),
                    UiLanguage::EnUs => format!("Loading {url}…"),
                },
            }
        } else {
            return;
        };
        if self.font_id.is_none() {
            return;
        }

        let (cx, cy, cw, ch) = self.page_content_rect_for(width, height);
        if cw <= f32::EPSILON || ch <= f32::EPSILON {
            return;
        }

        let margin = layout::STATUS_BAR_FLOAT_MARGIN * s;
        let pad_h = layout::STATUS_BAR_FLOAT_PAD_H * s;
        let status_h = layout::STATUS_BAR_HEIGHT * s;
        let font_size = 11.0 * s;
        let max_text_w = (cw - 2.0 * margin - 2.0 * pad_h).max(0.0);
        let text = self.truncate_ui_text(&display, max_text_w, font_size);
        let text_w = self.measure_ui_text_width(&text, font_size);
        let pill_w = text_w + 2.0 * pad_h;
        let pill_x = cx + margin;
        let pill_y = cy + ch - status_h - margin;
        let radius = layout::STATUS_BAR_FLOAT_RADIUS * s;
        let border = s;

        push_rounded_rect_fill(
            fills,
            pill_x,
            pill_y,
            pill_w,
            status_h,
            radius,
            self.chrome_palette.separator,
        );
        push_rounded_rect_fill(
            fills,
            pill_x + border,
            pill_y + border,
            (pill_w - 2.0 * border).max(0.0),
            (status_h - 2.0 * border).max(0.0),
            (radius - border).max(0.0),
            self.chrome_palette.tab_active_bg,
        );

        self.draw_ui_text(
            &text,
            pill_x + pad_h,
            pill_y + 3.0 * s,
            font_size,
            self.chrome_palette.status_text,
            glyphs,
        );
    }


    /// 渲染浮动下载面板（右下角）
    fn render_download_panel(
        &mut self,
        fills: &mut Vec<FillPrimitive>,
        glyphs: &mut Vec<GlyphDraw>,
        width: u32,
        height: u32,
        _font_size: f32,
        s: f32,
    ) {
        if self.font_id.is_none() {
            return;
        }

        let (panel_x, panel_y, panel_w, panel_h) = self.download_panel_rect_for(width, height);
        let radius = layout::DOWNLOAD_PANEL_RADIUS * s;
        let border = s.max(1.0);

        push_rounded_rect_fill(fills, panel_x, panel_y, panel_w, panel_h, radius, self.chrome_palette.separator);
        push_rounded_rect_fill(
            fills,
            panel_x + border,
            panel_y + border,
            panel_w - 2.0 * border,
            panel_h - 2.0 * border,
            (radius - border).max(0.0),
            self.chrome_palette.download_bar_bg,
        );

        let downloads = self.shell.downloads();
        let active: Vec<_> = downloads.iter().filter(|d| d.is_active()).collect();
        if !active.is_empty() {
            let font_size = 11.0 * s;
            let title_size = 12.0 * s;

            self.draw_ui_text(
                "Downloading",
                panel_x + 12.0 * s,
                panel_y + 10.0 * s,
                title_size,
                self.chrome_palette.download_bar_text,
                glyphs,
            );

            // 最多 3 行可见，超出折叠为计数行；行/按钮矩形与命中测试同源
            //（download_panel_row_y / download_panel_button_rects）。
            let visible = active.len().min(layout::DOWNLOAD_PANEL_MAX_VISIBLE_ROWS);
            for (index, dl) in active.iter().take(visible).enumerate() {
                let row_y = Self::download_panel_row_y(panel_y, index, s);
                let (pause_x, cancel_x, btn_y, btn_size) =
                    Self::download_panel_button_rects(panel_x, panel_w, row_y, s);

                // 文件名（右侧避开按钮区截断）。
                let name_max_w = pause_x - 8.0 * s - (panel_x + 12.0 * s);
                let name_text = self.truncate_ui_text(dl.filename(), name_max_w, font_size);
                self.draw_ui_text(
                    &name_text,
                    panel_x + 12.0 * s,
                    row_y + 5.0 * s,
                    font_size,
                    self.chrome_palette.download_bar_text,
                    glyphs,
                );

                // 进度条 + 百分比（百分比右对齐到按钮区左侧）。
                let progress = dl.progress();
                let bar_start_x = panel_x + 12.0 * s;
                let bar_right = pause_x - 8.0 * s;
                let pct_text = format!("{:.0}%", progress * 100.0);
                let pct_w = self.measure_ui_text_width(&pct_text, font_size);
                let bar_width = (bar_right - bar_start_x - pct_w - 6.0 * s).max(0.0);
                let bar_top = row_y + 29.0 * s;
                let bar_inner_h = 5.0 * s;
                fills.push(rect_fill(
                    bar_start_x,
                    bar_top,
                    bar_width,
                    bar_inner_h,
                    self.chrome_palette.separator,
                ));
                fills.push(rect_fill(
                    bar_start_x,
                    bar_top,
                    bar_width * progress,
                    bar_inner_h,
                    self.chrome_palette.download_bar_fill,
                ));
                self.draw_ui_text(
                    &pct_text,
                    bar_right - pct_w,
                    bar_top - 4.0 * s,
                    font_size,
                    self.chrome_palette.download_bar_text,
                    glyphs,
                );

                // 暂停/取消按钮（图标；命中矩形见 download_panel_button_hit_at）。
                let btn_cy = btn_y + btn_size * 0.5;
                let icon_size = 16.0 * s;
                crate::ui_icons::render_icon(
                    &mut self.font_loader,
                    glyphs,
                    crate::ui_icons::Icon::Pause,
                    pause_x + btn_size * 0.5,
                    btn_cy,
                    icon_size,
                    self.chrome_palette.download_bar_text,
                );
                crate::ui_icons::render_icon(
                    &mut self.font_loader,
                    glyphs,
                    crate::ui_icons::Icon::Close,
                    cancel_x + btn_size * 0.5,
                    btn_cy,
                    icon_size,
                    self.chrome_palette.download_bar_text,
                );
            }

            // 折叠计数行：超出可见行数的活动下载数。
            let overflow = active.len() - visible;
            if overflow > 0 {
                let more_text = format!("+{overflow} more");
                self.draw_ui_text(
                    &more_text,
                    panel_x + 12.0 * s,
                    panel_y + (layout::DOWNLOAD_PANEL_HEADER_HEIGHT + visible as f32 * layout::DOWNLOAD_PANEL_ROW_HEIGHT) * s
                        + 2.0 * s,
                    font_size,
                    self.chrome_palette.page_hint,
                    glyphs,
                );
            }
        } else if let Some(done) = downloads.iter().filter(|d| d.is_completed()).last() {
            // 无活动下载时展示最近完成项 + 「在文件夹中显示」入口（按钮矩形与
            // download_panel_action_rect_for 同源计算，命中测试据此分发）。
            let title_size = 12.0 * s;
            let font_size = 11.0 * s;
            self.draw_ui_text(
                "Download complete",
                panel_x + 12.0 * s,
                panel_y + 10.0 * s,
                title_size,
                self.chrome_palette.download_bar_text,
                glyphs,
            );
            self.draw_ui_text(
                done.filename(),
                panel_x + 12.0 * s,
                panel_y + 28.0 * s,
                font_size,
                self.chrome_palette.download_bar_text,
                glyphs,
            );
            self.draw_ui_text(
                "Show in folder",
                panel_x + panel_w - 12.0 * s - self.measure_ui_text_width("Show in folder", font_size),
                panel_y + panel_h - 20.0 * s,
                font_size,
                self.chrome_palette.download_bar_text,
                glyphs,
            );
        }
    }

    /// 渲染下载完成 toast（页面内容区底部居中，3 秒自动消失）。
    ///
    /// 复用 T8 菜单渐入的 alpha 曲线：150ms 渐入、末尾 250ms 渐出；显示期间持续
    /// 请求重绘驱动动画与到期消失（zoom_indicator 同机制）。几何与 smoke 断言面
    /// 同源（`download_toast_rect_for`）；下载面板持续显示于右下角，toast 居中不冲突。
    fn render_download_toast(
        &mut self,
        fills: &mut Vec<FillPrimitive>,
        glyphs: &mut Vec<GlyphDraw>,
        width: u32,
        height: u32,
        s: f32,
    ) {
        // 文件名/起始时刻先拷出：显示期间要写 needs_redraw，不能持有 self 借用。
        let Some((filename, start)) = self.download_toast.clone() else {
            return;
        };
        let elapsed = start.elapsed().as_secs_f32();
        if elapsed > layout::DOWNLOAD_TOAST_DURATION_SECS {
            // 到期清除（清除本身也需要一帧把 toast 移出画面）。
            self.download_toast = None;
            self.needs_redraw = true;
            return;
        }
        // 显示期间持续重绘：驱动渐入渐出动画与到期消失帧。
        self.needs_redraw = true;
        let Some((box_x, box_y, box_w, box_h)) = self.download_toast_rect_for(width, height) else {
            return;
        };
        let fade_in = (elapsed / layout::DOWNLOAD_TOAST_FADE_IN_SECS).min(1.0);
        let fade_out = ((layout::DOWNLOAD_TOAST_DURATION_SECS - elapsed) / layout::DOWNLOAD_TOAST_FADE_OUT_SECS).min(1.0);
        let opacity = fade_in.min(fade_out).max(0.0);
        let fade = |color: Color| fade_color(color, opacity);

        let radius = layout::FIND_BAR_FLOAT_RADIUS * s;
        let border = s.max(1.0);
        push_rounded_rect_fill(fills, box_x, box_y, box_w, box_h, radius, fade(self.chrome_palette.separator));
        push_rounded_rect_fill(
            fills,
            box_x + border,
            box_y + border,
            box_w - 2.0 * border,
            box_h - 2.0 * border,
            (radius - border).max(0.0),
            fade(self.chrome_palette.autocomplete_bg),
        );

        let font_size = layout::CHROME_FONT_SIZE * s;
        let pad_h = 14.0 * s;
        let text_max_w = (box_w - pad_h * 2.0).max(0.0);
        let name = self.truncate_ui_text(&filename, text_max_w, font_size);
        self.draw_ui_text(
            &name,
            box_x + pad_h,
            box_y + 6.0 * s,
            font_size,
            fade(self.chrome_palette.tab_text),
            glyphs,
        );
        let status = Self::download_toast_status_label();
        self.draw_ui_text(
            &status,
            box_x + pad_h,
            box_y + 6.0 * s + font_size + 4.0 * s,
            font_size,
            fade(self.chrome_palette.page_hint),
            glyphs,
        );
    }

    /// 渲染关闭标签撤销 toast（页面内容区底部居中，5 秒自动消失）。
    ///
    /// 复用下载完成 toast 的 snackbar 模式与渐入渐出曲线；单行「标签已关闭 — 撤销」，
    /// 「撤销」为动作文案（点击恢复标签，见 `closed_tab_toast_undo_rect_for`）。
    /// 几何与点击命中 / smoke 断言面同源。
    fn render_closed_tab_toast(
        &mut self,
        fills: &mut Vec<FillPrimitive>,
        glyphs: &mut Vec<GlyphDraw>,
        width: u32,
        height: u32,
        s: f32,
    ) {
        let Some(start) = self.closed_tab_toast else {
            return;
        };
        let elapsed = start.elapsed().as_secs_f32();
        if elapsed > layout::CLOSED_TAB_TOAST_DURATION_SECS {
            // 到期清除（清除本身也需要一帧把 toast 移出画面）。
            self.closed_tab_toast = None;
            self.needs_redraw = true;
            return;
        }
        // 显示期间持续重绘：驱动渐入渐出动画与到期消失帧。
        self.needs_redraw = true;
        let Some((box_x, box_y, box_w, box_h)) = self.closed_tab_toast_rect_for(width, height) else {
            return;
        };
        let fade_in = (elapsed / layout::DOWNLOAD_TOAST_FADE_IN_SECS).min(1.0);
        let fade_out = ((layout::CLOSED_TAB_TOAST_DURATION_SECS - elapsed) / layout::DOWNLOAD_TOAST_FADE_OUT_SECS).min(1.0);
        let opacity = fade_in.min(fade_out).max(0.0);
        let fade = |color: Color| fade_color(color, opacity);

        let radius = layout::FIND_BAR_FLOAT_RADIUS * s;
        let border = s.max(1.0);
        push_rounded_rect_fill(fills, box_x, box_y, box_w, box_h, radius, fade(self.chrome_palette.separator));
        push_rounded_rect_fill(
            fills,
            box_x + border,
            box_y + border,
            box_w - 2.0 * border,
            box_h - 2.0 * border,
            (radius - border).max(0.0),
            fade(self.chrome_palette.autocomplete_bg),
        );

        let font_size = layout::CHROME_FONT_SIZE * s;
        let pad_h = 14.0 * s;
        self.draw_ui_text(
            &Self::closed_tab_toast_label(),
            box_x + pad_h,
            box_y + 6.0 * s,
            font_size,
            fade(self.chrome_palette.tab_text),
            glyphs,
        );
        self.draw_ui_text(
            &Self::closed_tab_toast_undo_label(),
            box_x + box_w - pad_h - self.measure_ui_text_width(&Self::closed_tab_toast_undo_label(), font_size),
            box_y + 6.0 * s,
            font_size,
            fade(self.chrome_palette.loading_indicator),
            glyphs,
        );
    }

    /// 渲染压缩标签悬停 tooltip（overlay 层，覆盖页面内容顶部）。
    ///
    /// T20 崩溃恢复气泡同款浮层：hover 压缩标签（宽度 < 100 逻辑像素）500ms 后
    /// 显示完整标题 + URL，移开/点击/标签关闭即消失（`update_tab_tooltip_hover`）。
    /// 延迟等待期间持续请求重绘，保证到期帧能绘出 tooltip。
    fn render_tab_tooltip(
        &mut self,
        fills: &mut Vec<FillPrimitive>,
        glyphs: &mut Vec<GlyphDraw>,
        width: u32,
        height: u32,
        font_size: f32,
        s: f32,
    ) {
        if let Some((_, since)) = self.tab_tooltip
            && since.elapsed().as_millis() < u128::from(layout::TAB_TOOLTIP_DELAY_MS)
        {
            self.needs_redraw = true;
            return;
        }
        let Some((title, url)) = self.tab_tooltip_content() else {
            return;
        };
        let Some((bx, by, bw, bh)) = self.tab_tooltip_rect_for(width, height) else {
            return;
        };
        let border = s.max(1.0);
        let radius = layout::FIND_BAR_FLOAT_RADIUS * s;
        let pad_h = 12.0 * s;
        let text_max_w = (bw - pad_h * 2.0).max(0.0);
        push_rounded_rect_fill(fills, bx, by, bw, bh, radius, self.chrome_palette.separator);
        push_rounded_rect_fill(
            fills,
            bx + border,
            by + border,
            bw - 2.0 * border,
            bh - 2.0 * border,
            (radius - border).max(0.0),
            self.chrome_palette.autocomplete_bg,
        );
        let title = self.truncate_ui_text(&title, text_max_w, font_size);
        self.draw_ui_text(
            &title,
            bx + pad_h,
            by + 6.0 * s,
            font_size,
            self.chrome_palette.tab_text,
            glyphs,
        );
        let url = self.truncate_ui_text(&url, text_max_w, font_size);
        self.draw_ui_text(
            &url,
            bx + pad_h,
            by + 6.0 * s + font_size + 4.0 * s,
            font_size,
            self.chrome_palette.address_bar_placeholder,
            glyphs,
        );
    }
}
