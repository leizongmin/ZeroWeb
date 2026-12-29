// 输入处理方法（键盘、鼠标、IME、自动补全、上下文菜单）
// 从 app.rs 拆分以控制 app.rs 体积

/// 平台主修饰键前缀（macOS: ⌘，其他: Ctrl+），用于菜单快捷键提示。
fn mod_prefix() -> &'static str {
    if cfg!(target_os = "macos") { "⌘" } else { "Ctrl+" }
}

impl BrowserApp {
    /// 处理鼠标滚轮滚动
    pub fn handle_scroll(&mut self, delta: zero_host_runtime::event::MouseScrollDelta, at_x: f64, at_y: f64) {
        // 上下文菜单打开时不滚动
        if self.context_menu.visible {
            return;
        }

        self.mouse_pos = (at_x, at_y);

        // 侧栏区滚轮：路由到侧栏行列表滚动（行区高度不足时生效，见 render_sidebar clamp）。
        let s = self.scale_factor;
        let at_x_f = at_x as f32;
        if self.point_in_sidebar_region(at_x_f, at_y as f32, s) {
            let (delta_x, delta_y) = match delta {
                zero_host_runtime::event::MouseScrollDelta::PixelDelta(x, y) => (-(x as f32), -(y as f32)),
                zero_host_runtime::event::MouseScrollDelta::LineDelta(x, y) => (-(x * 40.0), -(y * 40.0)),
            };
            let _ = delta_x;
            self.sidebar_scroll_y += delta_y;
            self.needs_redraw = true;
            return;
        }

        let tab_id = match self.shell.active_tab_id() {
            Some(id) => id,
            None => return,
        };

        // 仅在 WebView 内容区响应滚轮
        if !self.point_in_page_content(at_x, at_y) {
            return;
        }

        // 提取滚动量（滚轮向下增大 scroll offset，与 Linux/winit 符号相反故取反）
        let (delta_x, delta_y) = match delta {
            zero_host_runtime::event::MouseScrollDelta::PixelDelta(x, y) => (-(x as f32), -(y as f32)),
            zero_host_runtime::event::MouseScrollDelta::LineDelta(x, y) => (-(x * 40.0), -(y * 40.0)),
        };

        // Ctrl+滚轮 → 页面缩放（Chrome 行为）。delta_y < 0（向上滚）放大，> 0 缩小。
        if self.ctrl_pressed || self.cmd_pressed {
            if delta_y < 0.0 {
                self.shell.zoom_in();
            } else if delta_y > 0.0 {
                self.shell.zoom_out();
            }
            self.show_zoom_indicator();
            self.apply_page_zoom_change();
            return;
        }

        // T26：滚轮走平滑滚动动画（ZW_SMOOTH_SCROLL=0 时退回瞬时滚动）。
        self.apply_wheel_scroll_delta(tab_id, delta_x, delta_y);
    }

    /// 处理触摸板/触摸屏平移手势（winit `PanGesture`）
    pub fn handle_pan_gesture(&mut self, delta_x: f32, delta_y: f32, x: f64, y: f64) {
        if self.context_menu.visible {
            return;
        }

        self.mouse_pos = (x, y);
        if !self.point_in_page_content(x, y) {
            return;
        }

        let Some(tab_id) = self.shell.active_tab_id() else {
            return;
        };

        // 与 PixelDelta 滚轮保持同一符号约定
        self.apply_page_scroll_delta(tab_id, -delta_x, -delta_y);
    }

    /// 处理触摸屏单指拖拽滚动
    pub fn handle_touch(&mut self, touch: &zero_host_runtime::event::TouchEvent) {
        use zero_host_runtime::event::TouchPhase;

        self.mouse_pos = (touch.x, touch.y);

        if self.context_menu.visible {
            // 上下文菜单打开时：touch 走 tap 合成路径（点菜单项），
            // 但页面内容滚动不适用。
        }

        match touch.phase {
            TouchPhase::Started => {
                if self.point_in_page_content(touch.x, touch.y) {
                    // 页面内容区：单指滚动 + 长按候选（500ms 不动弹右键菜单）。
                    self.touch_scroll = Some((touch.id, touch.y));
                    self.touch_tap_candidate = None;
                    self.touch_long_press = Some((touch.id, touch.x, touch.y, Instant::now()));
                } else {
                    // chrome UI 区：记录 tap 候选，Ended 时判定。
                    self.touch_tap_candidate = Some((touch.id, touch.x, touch.y));
                    self.touch_long_press = None;
                }
            }
            TouchPhase::Moved => {
                // 页面内容滚动
                if let Some((id, last_y)) = self.touch_scroll {
                    if id == touch.id {
                        let delta_y = (last_y - touch.y) as f32;
                        if delta_y != 0.0
                            && let Some(tab_id) = self.shell.active_tab_id()
                        {
                            self.apply_page_scroll_delta(tab_id, 0.0, delta_y);
                        }
                        if let Some(state) = &mut self.touch_scroll {
                            state.1 = touch.y;
                        }
                    }
                }
                // 长按候选：移动超过阈值则取消（判定为滚动意图）。
                if let Some((id, sx, sy, _)) = self.touch_long_press {
                    if id == touch.id && ((touch.x - sx).abs() > 8.0 || (touch.y - sy).abs() > 8.0) {
                        self.touch_long_press = None;
                    }
                }
                // chrome 区 tap 候选：移动超过阈值则取消（判定为非 tap 意图）。
                if let Some((id, sx, sy)) = self.touch_tap_candidate {
                    if id == touch.id && ((touch.x - sx).abs() > 10.0 || (touch.y - sy).abs() > 10.0) {
                        self.touch_tap_candidate = None;
                    }
                }
            }
            TouchPhase::Ended | TouchPhase::Cancelled => {
                if self.touch_scroll.is_some_and(|(id, _)| id == touch.id) {
                    self.touch_scroll = None;
                }
                // 长按候选在 Ended 时清除（若已触发则在 poll 中清空，此处兜底）。
                if self.touch_long_press.is_some_and(|(id, _, _, _)| id == touch.id) {
                    self.touch_long_press = None;
                }
                // chrome 区 tap 完成：合成左键 press + release。
                if let Some((id, _sx, _sy)) = self.touch_tap_candidate {
                    if id == touch.id {
                        self.touch_tap_candidate = None;
                        self.handle_mouse_click(touch.x, touch.y, true, "Left");
                        self.handle_mouse_click(touch.x, touch.y, false, "Left");
                    }
                }
            }
        }
    }

    /// 触摸/滚轮坐标是否落在 WebView 内容区（物理像素）
    fn point_in_page_content(&self, x: f64, y: f64) -> bool {
        let (content_x, content_y, content_w, content_h) = self.page_content_rect();
        let xf = x as f32;
        let yf = y as f32;
        xf >= content_x && xf < content_x + content_w && yf >= content_y && yf < content_y + content_h
    }

    /// 按物理像素增量更新当前标签页滚动偏移
    fn apply_page_scroll_delta(&mut self, tab_id: zero_browser_shell::TabId, delta_x: f32, delta_y: f32) {
        if delta_x == 0.0 && delta_y == 0.0 {
            return;
        }

        // T26：触摸/键盘/回执等直接操纵接管时丢弃进行中的滚轮动画（直接操纵优先）。
        self.scroll_anim.remove(&tab_id);

        self.ensure_webview(tab_id);

        let layout = self.page_scroll_layout(tab_id);
        let entry = self.scroll.entry(tab_id).or_default();
        entry.x = (entry.x + delta_x).clamp(0.0, layout.max_scroll_x);
        entry.y = (entry.y + delta_y).clamp(0.0, layout.max_scroll_y);
        self.show_scrollbar_overlay();

        // R3293（S0）：派发用户滚动 'scroll' 事件到页面 JS（闭合 R3253 主路径不可达 gap）。
        // infinite scroll / lazy load / sticky nav / parallax 的用户滚动触发依赖。kill-switch
        // `ZW_USER_SCROLL_EVENT=0` 关闭（default-on）。fire-and-forget，无回执不阻塞 UI。
        self.dispatch_user_scroll_for(tab_id, delta_x, delta_y);

        let scroll = self.tab_scroll_state(tab_id);
        self.push_compositor_scroll(tab_id, scroll);

        self.needs_redraw = true;
    }

    /// 滚轮滚动入口（T26）：默认走平滑动画（目标位置 easing 插值，
    /// `tick_smooth_scroll` 帧循环推进）；`ZW_SMOOTH_SCROLL=0` 时退回瞬时滚动。
    /// 触摸/键盘等直接操纵不经此（`apply_page_scroll_delta`）。
    fn apply_wheel_scroll_delta(&mut self, tab_id: zero_browser_shell::TabId, delta_x: f32, delta_y: f32) {
        if delta_x == 0.0 && delta_y == 0.0 {
            return;
        }
        if !page_scroll::smooth_scroll_enabled() {
            self.apply_page_scroll_delta(tab_id, delta_x, delta_y);
            return;
        }
        self.ensure_webview(tab_id);
        let layout = self.page_scroll_layout(tab_id);
        let current = self.tab_scroll_state(tab_id);
        // 连续滚轮在既有动画目标上累积位移，以当前视觉位置为新起点重启动画。
        let target = self
            .scroll_anim
            .get(&tab_id)
            .map(page_scroll::ScrollAnimation::target)
            .unwrap_or(current);
        let to = page_scroll::clamp_scroll(
            TabScrollState {
                x: target.x + delta_x,
                y: target.y + delta_y,
            },
            &layout,
        );
        if (to.x - current.x).abs() < f32::EPSILON && (to.y - current.y).abs() < f32::EPSILON {
            // 已在边界继续同向滚动：无位移，不起动画。
            return;
        }
        self.scroll_anim.insert(
            tab_id,
            page_scroll::ScrollAnimation::new(current, to, Instant::now(), page_scroll::WHEEL_SMOOTH_DURATION),
        );
        self.show_scrollbar_overlay();
        // 页面 JS 滚动语义按滚轮事件粒度派发（与关闭平滑滚动时同频）。
        self.dispatch_user_scroll_for(tab_id, delta_x, delta_y);
        self.needs_redraw = true;
    }

    /// R3293（S0）用户滚动 'scroll' 事件派发（滚轮/触摸/平移/回执共用）：
    /// 附带滚动发生处的视口光标坐标（R3298 S1，相对 WebView 内容区原点）。
    fn dispatch_user_scroll_for(&mut self, tab_id: zero_browser_shell::TabId, delta_x: f32, delta_y: f32) {
        if std::env::var("ZW_USER_SCROLL_EVENT").as_deref() != Ok("0") {
            let (content_x, content_y, _, _) = self.page_content_rect();
            let (mx, my) = self.mouse_pos;
            self.tabs.dispatch_user_scroll(
                tab_id,
                delta_x,
                delta_y,
                (mx as f32 - content_x).max(0.0),
                (my as f32 - content_y).max(0.0),
            );
        }
    }

    fn scrollbar_hit_at(&self, x: f32, y: f32) -> Option<(zero_browser_shell::TabId, page_scroll::ScrollbarHit)> {
        let tab_id = self.shell.active_tab_id()?;
        let (cx, cy, cw, ch) = self.page_content_rect();
        let layout = self.page_scroll_layout(tab_id);
        if !layout.show_vertical && !layout.show_horizontal {
            return None;
        }
        let scroll = self.tab_scroll_state(tab_id);
        let geometry = page_scroll::scrollbar_geometry(&layout, scroll, cx, cy, cw, ch, self.scale_factor);
        page_scroll::hit_test_scrollbar(x, y, &geometry).map(|hit| (tab_id, hit))
    }

    fn start_scrollbar_interaction(
        &mut self,
        tab_id: zero_browser_shell::TabId,
        hit: page_scroll::ScrollbarHit,
        x: f32,
        y: f32,
    ) {
        let (cx, cy, cw, ch) = self.page_content_rect();
        let layout = self.page_scroll_layout(tab_id);
        let scroll = self.tab_scroll_state(tab_id);
        let geometry = page_scroll::scrollbar_geometry(&layout, scroll, cx, cy, cw, ch, self.scale_factor);

        match hit {
            page_scroll::ScrollbarHit::VerticalThumb => {
                let (_, thumb_y, _, _) = geometry.vertical_thumb.expect("vertical thumb");
                let grab_offset = y - thumb_y;
                let new_y = page_scroll::scroll_y_from_pointer(&layout, cy, ch, self.scale_factor, y, grab_offset);
                self.scroll.entry(tab_id).or_default().y = new_y;
                self.scrollbar_drag = Some(ScrollbarDrag {
                    tab_id,
                    axis: page_scroll::ScrollbarAxis::Vertical,
                    grab_offset,
                });
            }
            page_scroll::ScrollbarHit::VerticalTrack => {
                let thumb_h = page_scroll::vertical_thumb_len(
                    &layout,
                    page_scroll::vertical_track_len(&layout, ch, self.scale_factor),
                    self.scale_factor,
                );
                let grab_offset = thumb_h * 0.5;
                let new_y = page_scroll::scroll_y_from_pointer(&layout, cy, ch, self.scale_factor, y, grab_offset);
                self.scroll.entry(tab_id).or_default().y = new_y;
                self.scrollbar_drag = Some(ScrollbarDrag {
                    tab_id,
                    axis: page_scroll::ScrollbarAxis::Vertical,
                    grab_offset,
                });
            }
            page_scroll::ScrollbarHit::HorizontalThumb => {
                let (thumb_x, _, _, _) = geometry.horizontal_thumb.expect("horizontal thumb");
                let grab_offset = x - thumb_x;
                let new_x = page_scroll::scroll_x_from_pointer(&layout, cx, cw, self.scale_factor, x, grab_offset);
                self.scroll.entry(tab_id).or_default().x = new_x;
                self.scrollbar_drag = Some(ScrollbarDrag {
                    tab_id,
                    axis: page_scroll::ScrollbarAxis::Horizontal,
                    grab_offset,
                });
            }
            page_scroll::ScrollbarHit::HorizontalTrack => {
                let thumb_w = page_scroll::horizontal_thumb_len(
                    &layout,
                    page_scroll::horizontal_track_len(&layout, cw, self.scale_factor),
                    self.scale_factor,
                );
                let grab_offset = thumb_w * 0.5;
                let new_x = page_scroll::scroll_x_from_pointer(&layout, cx, cw, self.scale_factor, x, grab_offset);
                self.scroll.entry(tab_id).or_default().x = new_x;
                self.scrollbar_drag = Some(ScrollbarDrag {
                    tab_id,
                    axis: page_scroll::ScrollbarAxis::Horizontal,
                    grab_offset,
                });
            }
        }

        self.page_selection_drag = false;
        self.pointer_selection = None;
        self.content_pointer_drag = None;
        self.needs_redraw = true;
    }

    fn update_scrollbar_drag(&mut self, x: f32, y: f32) {
        let Some(drag) = self.scrollbar_drag else {
            return;
        };
        let tab_id = drag.tab_id;
        let (cx, cy, cw, ch) = self.page_content_rect();
        let layout = self.page_scroll_layout(tab_id);
        let entry = self.scroll.entry(tab_id).or_default();
        match drag.axis {
            page_scroll::ScrollbarAxis::Vertical => {
                entry.y = page_scroll::scroll_y_from_pointer(&layout, cy, ch, self.scale_factor, y, drag.grab_offset);
            }
            page_scroll::ScrollbarAxis::Horizontal => {
                entry.x = page_scroll::scroll_x_from_pointer(&layout, cx, cw, self.scale_factor, x, drag.grab_offset);
            }
        }
        self.needs_redraw = true;
    }
    fn content_scroll_drag_threshold(&self) -> f64 {
        8.0 * self.scale_factor as f64
    }

    fn update_content_pointer_drag(&mut self, x: f64, y: f64) {
        if self.context_menu.visible || self.content_pointer_drag.is_none() {
            return;
        }

        let threshold = self.content_scroll_drag_threshold();
        let mut start_scrolling = false;
        let mut scroll_delta = 0.0f32;
        let mut clear_selection_for: Option<zero_browser_shell::TabId> = None;

        if let Some(drag) = self.content_pointer_drag.as_mut() {
            if !drag.scrolling {
                let dy = (y - drag.start_y).abs();
                let dx = (x - drag.start_x).abs();
                if drag.allow_scroll && dy >= threshold && dy >= dx {
                    drag.scrolling = true;
                    start_scrolling = true;
                    clear_selection_for = self.shell.active_tab_id();
                }
            }

            if drag.scrolling {
                scroll_delta = (drag.last_y - y) as f32;
                drag.last_y = y;
            }
        }

        if start_scrolling {
            self.page_selection_drag = false;
            self.pointer_selection = None;
            if let Some(tab_id) = clear_selection_for {
                self.page_selection.remove(&tab_id);
            }
        }

        if scroll_delta != 0.0
            && let Some(tab_id) = self.shell.active_tab_id()
        {
            self.apply_page_scroll_delta(tab_id, 0.0, scroll_delta);
        }
    }

    /// 按像素量滚动当前活动标签页（正值向下）。
    fn scroll_active_page_by_px(&mut self, dy: f32) {
        if dy == 0.0 {
            return;
        }
        if let Some(tab_id) = self.shell.active_tab_id() {
            self.apply_page_scroll_delta(tab_id, 0.0, dy);
        }
    }

    /// 按当前内容区高度的比例滚动当前活动标签页（Space/PageDown 用）。
    fn scroll_active_page_by_viewport_ratio(&mut self, ratio: f32) {
        let (_, _, _, ch) = self.page_content_rect();
        self.scroll_active_page_by_px(ch * ratio);
    }

    /// R3254-M9：滚动键的延迟滚动幅度（CSS 像素，正 = 向下）；非滚动键返回 None。
    /// 与 keydown 派发同时注册（挂回执），替代原先的立即滚动。
    fn scroll_delta_for_key(&self, key: &str) -> Option<f32> {
        match key {
            " " | "Space" => {
                let ratio = if self.shift_pressed { -0.85 } else { 0.85 };
                let (_, _, _, ch) = self.page_content_rect();
                Some(ch * ratio)
            }
            "PageDown" => {
                let (_, _, _, ch) = self.page_content_rect();
                Some(ch * 0.85)
            }
            "PageUp" => {
                let (_, _, _, ch) = self.page_content_rect();
                Some(-ch * 0.85)
            }
            // 方向键步长 40 CSS px（含页面 zoom 换算）。
            "ArrowDown" => Some(40.0 * self.page_render_scale()),
            "ArrowUp" => Some(-40.0 * self.page_render_scale()),
            _ => None,
        }
    }

    /// 滚动活动标签页到页面顶部（Home 键）。
    fn scroll_active_page_to_top(&mut self) {
        if let Some(tab_id) = self.shell.active_tab_id() {
            let current = self.tab_scroll_state(tab_id);
            self.apply_page_scroll_delta(tab_id, -current.x, -current.y);
        }
    }

    /// 滚动活动标签页到页面底部（End 键）。
    fn scroll_active_page_to_bottom(&mut self) {
        if let Some(tab_id) = self.shell.active_tab_id() {
            let layout = self.page_scroll_layout(tab_id);
            let current = self.tab_scroll_state(tab_id);
            self.apply_page_scroll_delta(tab_id, layout.max_scroll_x - current.x, layout.max_scroll_y - current.y);
        }
    }

    /// R3254-KP3（keyboard-page-scrolling goal M2 切片 1，2026-09-07）：Ctrl+Home/End
    /// 修饰变体——keydown 派发到页面（可 preventDefault），未取消则回执
    /// `PendingTabAction::ScrollViewport` 滚到文档顶/底。delta 在派发时按当前滚动状态
    /// 计算（Home = 负当前值归零；End = max - 当前）。焦点在文本控件时由
    /// `take_pending_actions` 的 focused_text_input 守卫过滤（与 Space/PageDown 同款）。
    fn dispatch_ctrl_scroll_key(&mut self, key: &str, to_bottom: bool) {
        let Some(tab_id) = self.shell.active_tab_id() else {
            return;
        };
        let delta = if to_bottom {
            let layout = self.page_scroll_layout(tab_id);
            let current = self.tab_scroll_state(tab_id);
            layout.max_scroll_y - current.y
        } else {
            let current = self.tab_scroll_state(tab_id);
            -current.y
        };
        let action = crate::tab_manager::PendingTabAction::ScrollViewport { delta };
        self.tabs
            .dispatch_key_event(tab_id, "keydown", key, key, self.shift_pressed, Some(action));
    }

    /// 循环切换活跃标签（`reverse=true` 向前，否则向后）。
    fn cycle_active_tab(&mut self, reverse: bool) {
        let active_id = match self.shell.active_tab_id() {
            Some(id) => id,
            None => return,
        };
        let ids: Vec<TabId> = self.shell.tabs().map(|t| t.id()).collect();
        if ids.len() < 2 {
            return;
        }
        let current = match ids.iter().position(|&id| id == active_id) {
            Some(i) => i,
            None => return,
        };
        let count = ids.len();
        let next = if reverse {
            (current + count - 1) % count
        } else {
            (current + 1) % count
        };
        let target = ids[next];
        self.shell.switch_tab(target);
        self.shell.set_tab_needs_attention(target, false);
        // 与点击/Ctrl+1~9 切换路径同款同步：活动标签变更回调 + 地址栏跟手，
        // 否则 Ctrl+Tab 后地址栏仍显示前一个标签的 URL（M2 演示流捕获）。
        self.tabs.on_active_tab_changed(self.shell.active_tab_id());
        self.update_address_bar_from_active_tab();
        // zoom 按标签存储——切换后按新活动标签重推 CSS 视口。
        self.sync_webview_viewport();
        self.needs_redraw = true;
    }

    /// 更新自动补全建议
    fn update_autocomplete(&mut self) {
        let query = self.address_bar.text().trim();
        if query.is_empty() {
            self.autocomplete.clear();
            return;
        }
        self.autocomplete.suggestions = self.shell.suggest(query);
        self.autocomplete.hovered_index = None;
        self.autocomplete.selected_index = None;
        self.autocomplete.pre_nav_text = None;
    }

    /// 键盘高亮项文字同步替换地址栏显示（Chrome omnibox 行为 d）。
    ///
    /// 首次进入键盘导航时保存原始输入，供 Arrow Up 退回原输入时恢复；
    /// Search 建议的 `url()` 即查询词，显示与 Enter 导航同源。`set_text`
    /// 将光标置尾，继续输入在建议文本后追加并重算建议列表。
    fn sync_address_bar_to_selection(&mut self) {
        let Some(sug) = self
            .autocomplete
            .selected_index
            .and_then(|idx| self.autocomplete.suggestions.get(idx))
        else {
            return;
        };
        if self.autocomplete.pre_nav_text.is_none() {
            self.autocomplete.pre_nav_text = Some(self.address_bar.text().to_string());
        }
        let url = sug.url().to_string();
        self.address_bar.set_text(url);
    }

    /// M2-S3c：env 注入点击 tick（`ZW_INJECT_CLICKS`，DC-3 命中面触发器）。到点
    /// 即走与真实输入同一的 move + 左键 press/release 路径；未武装/计划耗尽零行为。
    /// 武装期内保持连续帧（needs_redraw），与 tick_smooth_scroll 同款自续机制。
    pub fn tick_click_injector(&mut self) {
        if !self.click_injector.armed() {
            return;
        }
        if let Some((x, y)) = self.click_injector.due(Instant::now()) {
            tracing::info!("click_injector: 注入点击 x={x} y={y}");
            self.handle_mouse_move(x, y);
            self.handle_mouse_click(x, y, true, "Left");
            self.handle_mouse_click(x, y, false, "Left");
            self.needs_redraw = true;
        }
        if self.click_injector.armed() {
            self.needs_redraw = true;
        }
    }

    /// 处理鼠标移动
    pub fn handle_mouse_move(&mut self, x: f64, y: f64) {
        let old_pos = self.mouse_pos;
        self.mouse_pos = (x, y);

        // 上下文菜单悬停检测（含子菜单面板）
        if self.context_menu.visible {
            // 先检测子菜单面板
            if let Some(sub_idx) = self.sub_menu_hit_test(x, y) {
                if self.context_menu.sub_menu_hovered != Some(sub_idx) {
                    self.context_menu.sub_menu_hovered = Some(sub_idx);
                    self.needs_redraw = true;
                }
            } else {
                if self.context_menu.sub_menu_hovered.is_some() {
                    self.context_menu.sub_menu_hovered = None;
                    self.needs_redraw = true;
                }
                // 主菜单 hit-test
                let hovered = self.context_menu_hit_test(x, y);
                // 分段行（Zoom 行）落段随 x 实时更新；非分段行返回 None。
                // 落段变化必须重绘，否则行内扫动时高亮滞留在旧段。
                let segment = hovered.and_then(|i| self.context_menu_segment_at(i, x));
                if segment != self.context_menu.hovered_segment {
                    self.context_menu.hovered_segment = segment;
                    self.needs_redraw = true;
                }
                // 鼠标不在主菜单项上、但有子菜单展开时，判断是否在桥接区
                // （主菜单与子菜单面板之间）。若是则视为"仍在前往子菜单的路上"，
                // 保留当前展开状态，不触发 hover 重算导致子菜单收起。
                let in_bridge = hovered.is_none()
                    && self.context_menu.open_sub_menu.is_some()
                    && self.point_in_sub_menu_bridge(x, y);
                if !in_bridge && hovered != self.context_menu.hovered_index {
                    self.context_menu.hovered_index = hovered;
                    // hover 到 sub_menu 项时自动展开，hover 离开则收起
                    let new_open = hovered.and_then(|i| {
                        let item = self.context_menu.items.get(i)?;
                        if item.is_sub_menu() && item.enabled() {
                            Some(i)
                        } else {
                            None
                        }
                    });
                    if new_open != self.context_menu.open_sub_menu {
                        self.context_menu.open_sub_menu = new_open;
                        self.context_menu.sub_menu_hovered = None;
                    }
                    self.needs_redraw = true;
                } else if !in_bridge && hovered.is_none() && self.context_menu.open_sub_menu.is_some() {
                    // 鼠标移出主菜单且不在桥接区：收起子菜单
                    self.context_menu.open_sub_menu = None;
                    self.context_menu.sub_menu_hovered = None;
                    self.needs_redraw = true;
                }
            }
        }

        // 标签拖拽（垂直侧栏）：左键按住时移动超过阈值即激活拖拽，实时更新 current_y。
        if let Some(drag) = self.tab_drag.as_mut() {
            drag.current_y = y as f32;
            // 阈值 4 物理像素，避免普通点击被误判为拖拽。
            if !drag.active && (drag.current_y - drag.press_y).abs() > 4.0 {
                drag.active = true;
            }
            if drag.active {
                self.needs_redraw = true;
            }
        }

        // 自动补全悬停
        if self.address_bar_focused && !self.autocomplete.suggestions.is_empty() {
            let hovered = self.autocomplete_hit_test(x, y);
            if hovered != self.autocomplete.hovered_index {
                self.autocomplete.hovered_index = hovered;
                if hovered.is_some() {
                    self.autocomplete.selected_index = None;
                }
                self.needs_redraw = true;
            }
        }

        let s = self.scale_factor;
        let y_f = y as f32;
        let chrome_bottom = self.chrome_top_y_for(s);
        if y_f < chrome_bottom || (x as f32) < self.sidebar_width_for(s) {
            self.needs_redraw = true;
        }

        // pointerlock-compat M3 s4（§6.6）：锁定态 chrome 悬停消费整体跳过
        //（tooltip/链接悬停/滚动条悬停——锁定的语义即光标不可达 chrome）。
        let page_locked = self
            .shell
            .active_tab_id()
            .is_some_and(|tab_id| self.tabs.page_pointer_lock_active(tab_id));

        if (old_pos.0 - x).abs() > 1.0 || (old_pos.1 - y).abs() > 1.0 {
            if self.address_bar_drag && self.address_bar_focused && self.left_button_down {
                let s = self.scale_factor;
                let font_size = layout::CHROME_FONT_SIZE * s;
                let text_x = self.address_bar_text_origin_x();
                // T37：拖选换算回全文坐标（+滚动偏移）。
                let rel_x = (x as f32 - text_x + self.address_bar_scroll_x).max(0.0);
                let idx = self
                    .address_bar
                    .x_to_cursor(rel_x, |t| self.measure_ui_text_width(t, font_size));
                self.address_bar.set_cursor(idx, true);
                self.needs_redraw = true;
            }

            let toolbar_h = self.chrome_top_y_for(self.scale_factor);
            if (y as f32) < toolbar_h {
                self.needs_redraw = true;
            }
            if (y as f32) < layout::TOP_BAR_HEIGHT * self.scale_factor {
                self.update_window_control_hover(x, y);
            }
            self.update_tab_bar_drag(x, y);
            if !page_locked {
                self.update_tab_tooltip_hover(x, y);
            }
        }

        // pointerlock-compat M3 s4（§6.6）：锁定态非按压 move 也转发页面
        //（delta 由渲染端镜像算，PointerLockInput{Move}）；与 dnd 转发门并列
        // 邻位。锁定会话不可能武装拖放/选区/滚动条手势（按下已改道）。
        if page_locked
            && let Some(tab_id) = self.shell.active_tab_id()
            && let Some((_, doc_x, doc_y)) = self.page_doc_point(x as f32, y as f32)
        {
            self.tabs.dispatch_pointer_lock_move(tab_id, doc_x, doc_y);
        }

        if self.left_button_down {
            if self.scrollbar_drag.is_some() {
                self.update_scrollbar_drag(x as f32, y as f32);
            } else {
                // dnd-compat M3：武装中的拖放会话把 mousemove 转发给渲染端状态机
                //（drag/dragover/dragleave 由其按目标变化合成）；未武装时零开销。
                if let Some(tab_id) = self.shell.active_tab_id()
                    && self.tabs.page_drag_active(tab_id)
                    && let Some((_, doc_x, doc_y)) = self.page_doc_point(x as f32, y as f32)
                {
                    self.tabs.dispatch_page_mousemove(tab_id, doc_x, doc_y);
                }
                self.update_content_pointer_drag(x, y);
            }
        }

        if self.page_selection_drag
            && self.left_button_down
            && self.scrollbar_drag.is_none()
            && self.content_pointer_drag.as_ref().is_none_or(|d| !d.scrolling)
            && let Some((tab_id, doc_x, doc_y)) = self.page_doc_point(x as f32, y as f32)
            && let Some(glyphs) = self.page_glyphs(tab_id)
            && let Some(idx) = hit_test_caret(glyphs, doc_x, doc_y)
        {
            self.extend_page_pointer_selection(tab_id, idx, x, y, self.content_pointer_drag);
        }

        if !page_locked {
            self.update_hovered_link_at(x, y);
            self.update_scrollbar_hover(x, y);
        }
    }

    fn update_scrollbar_hover(&mut self, x: f64, y: f64) {
        if self.scrollbar_drag.is_some() {
            return;
        }
        let width = self.physical_size.0;
        let height = self.physical_size.1;
        let hover = self.shell.active_tab_id().and_then(|tab_id| {
            let (cx, cy, cw, ch) = self.page_content_rect_for(width, height);
            let layout = self.page_scroll_layout_for(tab_id, width, height);
            if !layout.show_vertical && !layout.show_horizontal {
                return None;
            }
            let scroll = self.tab_scroll_state(tab_id);
            let geometry = crate::page_scroll::scrollbar_geometry(&layout, scroll, cx, cy, cw, ch, self.scale_factor);
            crate::page_scroll::hit_test_scrollbar(x as f32, y as f32, &geometry)
        });
        if hover != self.scrollbar_hover {
            self.scrollbar_hover = hover;
            self.needs_redraw = true;
        }
    }

    fn find_bar_hit_test(&self, x_f: f32, y_f: f32) -> bool {
        if !self.shell.find_state().is_active() {
            return false;
        }
        let (bar_x, bar_y, bar_w, bar_h) = self.find_bar_rect_for(self.physical_size.0, self.physical_size.1);
        x_f >= bar_x && x_f <= bar_x + bar_w && y_f >= bar_y && y_f <= bar_y + bar_h
    }

    /// 标签拖拽释放：按鼠标 y 计算目标 index 并调用 move_tab 重排序。
    fn finish_tab_drag(&mut self, drag: &TabDragState) {
        // 用当前 tab_layout（稳定槽位，tab_layout 序 = shell 标签序）计算目标 index。
        // 鼠标 y 落在哪个行中点之前，就插入到那个行的位置。
        let mut target_index: Option<usize> = None;
        for (i, &(_id, ry, rh)) in self.tab_layout.iter().enumerate() {
            let mid = ry + rh * 0.5;
            if drag.current_y < mid {
                target_index = Some(i);
                break;
            }
        }
        let target_index = target_index.unwrap_or(self.tab_layout.len().saturating_sub(1));
        self.shell.move_tab(drag.tab_id, target_index);
        self.needs_redraw = true;
    }

    /// 侧栏行悬停 tooltip 候选更新：仅侧栏区、无菜单时计入；悬停目标变化即重置
    /// 延迟计时，移出即隐藏（Chrome tooltip 同语义）。候选条件与旧压缩标签一致：
    /// 标题在行内被截断时才显示完整标题 + URL。
    fn update_tab_tooltip_hover(&mut self, x: f64, y: f64) {
        let s = self.scale_factor;
        let x_f = x as f32;
        let y_f = y as f32;
        let candidate = if self.tab_drag.is_none() && !self.context_menu.visible && x_f < self.sidebar_width_for(s) {
            self.tab_layout
                .iter()
                .find_map(|&(id, ry, rh)| (y_f >= ry && y_f < ry + rh).then_some(id))
                .filter(|&id| self.sidebar_row_title_truncated(id))
        } else {
            None
        };
        match candidate {
            Some(id) => {
                if self.tab_tooltip.as_ref().map(|(cur, _)| *cur) != Some(id) {
                    self.tab_tooltip = Some((id, Instant::now()));
                    self.needs_redraw = true;
                }
            }
            None => {
                if self.tab_tooltip.take().is_some() {
                    self.needs_redraw = true;
                }
            }
        }
    }

    /// 处理鼠标点击（物理像素坐标）
    pub fn handle_mouse_click(&mut self, x: f64, y: f64, pressed: bool, button: &str) {
        self.handle_mouse_click_at(x, y, pressed, button, Instant::now());
    }

    pub(crate) fn handle_mouse_click_at(&mut self, x: f64, y: f64, pressed: bool, button: &str, received_at: Instant) {
        if button == "Left" {
            if pressed {
                self.left_button_down = true;
                // 点击即隐藏 tooltip（Chrome 同语义），避免标签切换/页面导航后残留。
                if self.tab_tooltip.take().is_some() {
                    self.needs_redraw = true;
                }
                // pointerlock-compat M3 s4（§6.6）：锁定态指针键改道页面——chrome
                // 命中面（滚动条/选区武装/scroll-drag）整体跳过（锁定的语义即
                // 光标不可达 chrome；内容区外落点按常规 chrome 处理）。
                if let Some(tab_id) = self.shell.active_tab_id()
                    && self.tabs.page_pointer_lock_active(tab_id)
                    && let Some((_, doc_x, doc_y)) = self.page_doc_point(x as f32, y as f32)
                {
                    self.tabs.dispatch_pointer_lock_button(
                        tab_id,
                        zero_protocol::message::PointerLockInputPhase::Down,
                        doc_x,
                        doc_y,
                    );
                    return;
                }
            } else {
                self.left_button_down = false;
                // pointerlock-compat M3 s4（§6.6）：锁定态键释放改道页面（按下已
                // 改道，桌面手势态无从武装；click/auxclick 由渲染端 Up 组合）。
                if let Some(tab_id) = self.shell.active_tab_id()
                    && self.tabs.page_pointer_lock_active(tab_id)
                    && let Some((_, doc_x, doc_y)) = self.page_doc_point(x as f32, y as f32)
                {
                    self.tabs.dispatch_pointer_lock_button(
                        tab_id,
                        zero_protocol::message::PointerLockInputPhase::Up,
                        doc_x,
                        doc_y,
                    );
                    return;
                }
                if self.context_menu.visible && self.context_menu_suppress_left_up {
                    self.context_menu_suppress_left_up = false;
                    self.scrollbar_drag = None;
                    self.content_pointer_drag = None;
                    self.tab_bar_drag_press = None;
                    self.tab_drag = None;
                    self.address_bar_drag = false;
                    self.page_selection_drag = false;
                    return;
                }
                let was_scrollbar_drag = self.scrollbar_drag.is_some();
                self.scrollbar_drag = None;
                let pointer_drag = self.content_pointer_drag.take();
                let was_scroll_drag = pointer_drag.as_ref().is_some_and(|d| d.scrolling);
                let moved_beyond_click_threshold = pointer_drag.as_ref().is_some_and(|d| {
                    let dx = x - d.start_x;
                    let dy = y - d.start_y;
                    dx.hypot(dy) >= self.content_scroll_drag_threshold()
                });
                if let Some(drag) = pointer_drag.as_ref().filter(|_| !moved_beyond_click_threshold)
                    && let Some(tab_id) = drag.click_candidate
                    && self
                        .page_doc_point(x as f32, y as f32)
                        .is_some_and(|(tab, _, _)| tab == tab_id)
                {
                    // Complete the first click before timing the interval to the second press.
                    self.page_selection_last_click = Some(PageSelectionClick {
                        tab_id,
                        released_at: received_at,
                        position: (drag.start_x, drag.start_y),
                        render_delay: Duration::ZERO,
                    });
                }
                self.tab_bar_drag_press = None;
                self.address_bar_drag = false;
                // 标签拖拽释放：若已激活，按鼠标 y 计算目标 index 重排序。
                if let Some(drag) = self.tab_drag.take() {
                    if drag.active {
                        self.finish_tab_drag(&drag);
                        self.page_selection_drag = false;
                        return;
                    }
                }
                if was_scrollbar_drag || was_scroll_drag {
                    self.page_selection_drag = false;
                    return;
                }
                // dnd-compat M3：拖放会话收尾——dragover 已接受则合成 drop + dragend，
                // 否则 dragleave + dragend；仅已起拖的手势被消费（抑制 click），武装后
                // 未过起拖阈值（链接等默认 draggable 的普通点击）交还点击流。
                let page_point = self.page_doc_point(x as f32, y as f32);
                let drag_end = if let Some((tab_id, doc_x, doc_y)) = page_point {
                    self.tabs.finish_page_drag(tab_id, doc_x, doc_y)
                } else if let Some(tab_id) = self.shell.active_tab_id() {
                    // 释放落在内容区外（浏览器 chrome）：按取消收尾，防止会话滞留。
                    if self.tabs.cancel_page_drag(tab_id) {
                        crate::tab_manager::PageDragEnd::Consumed
                    } else {
                        crate::tab_manager::PageDragEnd::None
                    }
                } else {
                    crate::tab_manager::PageDragEnd::None
                };
                if drag_end == crate::tab_manager::PageDragEnd::Consumed {
                    self.page_selection_drag = false;
                    return;
                }
                if drag_end == crate::tab_manager::PageDragEnd::Click {
                    // 按下时因武装拖放未建 content_pointer_drag，位移在起拖阈值内即普通点击。
                    if let Some((tab_id, doc_x, doc_y)) = page_point {
                        self.tabs
                            .dispatch_page_click(tab_id, doc_x, doc_y, self.ctrl_pressed || self.cmd_pressed);
                    }
                    self.page_selection_drag = false;
                    return;
                }
                if self.page_selection_drag {
                    self.page_selection_drag = false;
                    // 拖拽释放落在地址栏：把选中文本填入地址栏（拖拽填充语义）。
                    if self.address_bar_hit_test(x as f32, y as f32) {
                        if let Some(text) = self.page_selection_text() {
                            self.address_bar.set_text(text.clone());
                            self.address_bar.set_cursor(self.address_bar.text().len(), false);
                            self.address_bar_focused = true;
                            // T37：聚焦重置光标闪烁相位，光标立即可见。
                            self.address_bar_cursor_phase = Instant::now();
                            self.address_bar.select_all();
                            self.update_autocomplete();
                            self.needs_redraw = true;
                        }
                        return;
                    }
                    if let Some((tab_id, doc_x, doc_y)) = page_point {
                        if moved_beyond_click_threshold
                            && let Some(caret) = self
                                .page_glyphs(tab_id)
                                .and_then(|glyphs| hit_test_caret(glyphs, doc_x, doc_y))
                        {
                            // The release carries the final coordinate even if a move was coalesced.
                            self.extend_page_pointer_selection(tab_id, caret, x, y, pointer_drag);
                        }
                        if moved_beyond_click_threshold {
                            self.finish_pointer_selection(tab_id, doc_x, doc_y);
                        } else {
                            // https://w3c.github.io/uievents/#event-type-click
                            // click 由同一次按下/释放及移动阈值决定；文字选区是否折叠不能作为
                            // 激活条件，否则输入框内一次轻微抖动就会吞掉 textarea/button click。
                            // 异步派发 click；若页面未 preventDefault，链接导航会通过
                            // `take_pending_actions` 在下一帧 poll 后执行（仿 Chrome 延迟导航）。
                            self.tabs
                                .dispatch_page_click(tab_id, doc_x, doc_y, self.ctrl_pressed || self.cmd_pressed);
                        }
                    }
                }
                return;
            }
        } else if !pressed {
            return;
        }

        // 右键 → 上下文菜单
        if button == "Right" {
            self.show_context_menu(x, y);
            return;
        }

        // 中键点击：
        // - 点侧栏「新建标签页」行 → 无痕标签页
        // - 点侧栏标签行 → 关闭该标签（Chrome/Firefox 标配交互）
        // - 点书签栏 → 后台新标签打开该书签
        if button == "Middle" {
            let s = self.scale_factor;
            let toolbar_h = self.top_bar_height_for(s);
            let y_f = y as f32;
            let x_f = x as f32;
            if self.point_in_sidebar_region(x_f, y_f, s) {
                // 先检测是否点中「新建标签页」行
                if let Some((nx, ny, nw, nh)) = self.new_tab_row_rect()
                    && x_f >= nx
                    && x_f < nx + nw
                    && y_f >= ny
                    && y_f < ny + nh
                {
                    self.new_blank_tab_focused(true);
                    return;
                }
                // 再检测是否点中某个标签行
                for &(id, row_y, row_h) in &self.tab_layout {
                    if y_f >= row_y && y_f < row_y + row_h {
                        self.close_tab_by_id(id);
                        return;
                    }
                }
            }
            // 书签栏中键 → 后台新标签打开
            if x_f >= self.sidebar_width_for(s) && y_f >= toolbar_h && y_f < self.chrome_top_y_for(s) {
                if let Some((url, _)) = self.bookmark_bar_item_at(x_f, s) {
                    self.new_tab_background(&url);
                    return;
                }
            }
            // 页面区域中键 → 命中链接则后台新标签打开（Chrome/Firefox 标配交互）。
            // page_doc_point 已含内容区边界/查找栏排除/滚动与 zoom 坐标换算；
            // 命中缓存 miss（首帧未绘制）返回 None，静默落到后续通用处理。
            // href 是文档相对路径，与 Ctrl+点击路径同款先按当前文档 URL 解析。
            if let Some((tab_id, doc_x, doc_y)) = self.page_doc_point(x_f, y_f)
                && let Some(href) = self.tabs.hit_test_link(tab_id, doc_x, doc_y)
            {
                let url = resolve_clicked_link_url(
                    &href,
                    self.shell
                        .tabs()
                        .find(|tab| tab.id() == tab_id)
                        .and_then(|tab| tab.url()),
                );
                self.new_tab_background(&url);
                return;
            }
        }

        // 左键点击时处理上下文菜单
        if self.context_menu.visible {
            // 先检测子菜单面板点击
            if let Some(sub_idx) = self.sub_menu_hit_test(x, y) {
                self.context_menu.sub_menu_hovered = Some(sub_idx);
                self.activate_sub_menu_item();
                self.context_menu_suppress_left_up = false;
                return;
            }
            if let Some(idx) = self.context_menu_hit_test(x, y) {
                // 点击 sub_menu 父项：切换展开状态，不触发动作
                if let Some(item) = self.context_menu.items.get(idx)
                    && item.is_sub_menu()
                {
                    let cur = self.context_menu.open_sub_menu;
                    self.context_menu.open_sub_menu = if cur == Some(idx) { None } else { Some(idx) };
                    self.context_menu.hovered_index = Some(idx);
                    self.context_menu.sub_menu_hovered = None;
                    self.context_menu_suppress_left_up = false;
                    self.needs_redraw = true;
                    return;
                }
                self.context_menu.hovered_index = Some(idx);
                self.context_menu.hovered_segment = self.context_menu_segment_at(idx, x);
                self.context_menu_suppress_left_up = false;
                self.activate_context_menu_item();
                return;
            }
            self.context_menu.close();
            self.context_menu_suppress_left_up = false;
            self.needs_redraw = true;
            return;
        }

        let s = self.scale_factor;
        let y_f = y as f32;
        let x_f = x as f32;
        let width = self.physical_size.0 as f32;

        let toolbar_h = self.top_bar_height_for(s);
        let chrome_top = self.chrome_top_y_for(s);
        let nav_btn_w = layout::NAV_BUTTON_WIDTH * s;
        let autocomplete_row_h = layout::AUTOCOMPLETE_ROW_HEIGHT * s;

        // 0. 侧栏折叠/展开按钮（展开态在侧栏头部、收起态在图标轨首行；Chrome 同款）。
        //    先于侧栏行/顶栏命中，按钮命中区与渲染同源。
        let (toggle_x, toggle_y, toggle_w, toggle_h) = self.sidebar_toggle_button_rect();
        if x_f >= toggle_x && x_f < toggle_x + toggle_w && y_f >= toggle_y && y_f < toggle_y + toggle_h {
            self.toggle_sidebar();
            return;
        }

        // 0b. 侧栏区：标签行切换 / close 命中关闭 /「新建标签页」行新建。
        //     展开态占据 x 0..sidebar_w 的全部高度；收起态图标轨位于顶栏下方，
        //     顶栏左段（含 macOS traffic lights）归顶栏分支处理。
        if self.point_in_sidebar_region(x_f, y_f, s) {
            if let Some(id) = self.sidebar_close_hit(x_f, y_f) {
                self.close_tab_by_id(id);
                return;
            }
            if let Some((nx, ny, nw, nh)) = self.new_tab_row_rect()
                && x_f >= nx
                && x_f < nx + nw
                && y_f >= ny
                && y_f < ny + nh
            {
                self.new_blank_tab_focused(false);
                return;
            }
            if let Some(id) = self.tab_hit_test(x_f, y_f) {
                // 双击同一行则关闭（参考 Chrome/Firefox）。
                let now = Instant::now();
                let is_double_click = self.last_tab_click_id == Some(id)
                    && self
                        .last_tab_click_time
                        .is_some_and(|t| now.duration_since(t).as_millis() < 400);
                if is_double_click {
                    self.last_tab_click_time = None;
                    self.last_tab_click_id = None;
                    self.tab_drag = None;
                    self.close_tab_by_id(id);
                    return;
                }
                self.last_tab_click_time = Some(now);
                self.last_tab_click_id = Some(id);
                // 记录标签拖拽候选：active=false，待鼠标移动超过阈值才激活。
                // 释放前若未激活则按普通点击处理。拖标签行不触发窗口拖拽
                //（tab_bar_drag_press 仅空白处按下才置位）。
                // FIXME(ui-redesign 蓝图 v1)：收缩态（图标轨）不启用拖拽，后续支持。
                if !self.sidebar_collapsed
                    && let Some(&(_, row_y, row_h)) = self.tab_layout.iter().find(|&(tid, _, _)| *tid == id)
                {
                    self.tab_drag = Some(TabDragState {
                        tab_id: id,
                        press_y: y_f,
                        row_origin_y: row_y,
                        row_h,
                        current_y: y_f,
                        active: false,
                    });
                }
                if Some(id) != self.shell.active_tab_id() {
                    self.shell.switch_tab(id);
                    self.shell.set_tab_needs_attention(id, false);
                    self.tabs.on_active_tab_changed(self.shell.active_tab_id());
                    self.set_hovered_link_url(None);
                    self.update_address_bar_from_active_tab();
                    // zoom 按标签存储——切换后按新活动标签重推 CSS 视口。
                    self.sync_webview_viewport();
                    self.needs_redraw = true;
                }
                return;
            }
            // 侧栏空白（行间/分区间隙）：可拖动窗口。
            if self.supports_tab_bar_window_drag() && self.is_tab_bar_blank_hit(x_f, y_f, width, s) {
                self.handle_tab_bar_blank_press(x, y);
            }
            return;
        }

        // 1. 自动补全下拉区域点击
        if self.address_bar_focused && !self.autocomplete.suggestions.is_empty() {
            if let Some(idx) = self.autocomplete_hit_test(x, y) {
                let url = self.autocomplete.suggestions.get(idx).map(|s| s.url().to_string());
                if let Some(url) = url {
                    self.navigate_from_ui(&url);
                    self.address_bar_focused = false;
                    self.autocomplete.clear();
                    // T53-1：与页面点击失焦同款——失焦清 IME 合成态，防 preedit
                    // 残留叠加在导航后 URL 上绘制。
                    self.address_bar_ime_preedit.clear();
                    return;
                }
            }
            let autocomplete_top = toolbar_h;
            let autocomplete_height = self
                .autocomplete
                .suggestions
                .len()
                .min(layout::AUTOCOMPLETE_MAX_VISIBLE) as f32
                * autocomplete_row_h;
            if y_f >= autocomplete_top && y_f < autocomplete_top + autocomplete_height {
                return;
            }
            self.autocomplete.clear();
        }

        // 2. 顶栏区点击（展开态侧栏右侧；收起态顶栏横跨整窗）：窗口控制 / 导航 /
        //    地址 / 尾随按钮。
        if y_f < toolbar_h {
            if let Some(action) = self.window_control_hit_test(x_f, y_f, width, s) {
                self.pending_window_chrome_action = Some(action);
                self.needs_redraw = true;
                return;
            }

            let nav_origin = self.nav_buttons_origin_x();
            let nav_end = nav_origin + self.nav_section_span(s);
            if x_f >= nav_origin && x_f < nav_end {
                let button_index = ((x_f - nav_origin) / nav_btn_w) as i32;
                match button_index {
                    0 => self.go_back(),
                    1 => self.go_forward(),
                    2 => {
                        // 加载中点击刷新按钮 → 停止加载（Chrome/Firefox 标配）。
                        if self.shell.active_tab().is_some_and(|t| t.is_loading()) {
                            self.stop_loading_page();
                        } else {
                            self.refresh_page();
                        }
                    }
                    3 => {
                        let home = self.shell.settings().home_url.clone();
                        self.navigate_from_ui(&home);
                    }
                    _ => {}
                }
                return;
            }

            if self.toolbar_download_hit_test(x_f, y_f) {
                self.download_panel_open = !self.download_panel_open;
                self.needs_redraw = true;
                return;
            }

            if self.toolbar_theme_hit_test(x_f, y_f) {
                self.cycle_color_theme();
                return;
            }

            if self.toolbar_menu_hit_test(x_f, y_f) {
                self.show_browser_menu();
                return;
            }

            let (addr_bar_x, _, addr_bar_w, _) = self.address_bar_layout();
            if x_f >= addr_bar_x && x_f <= addr_bar_x + addr_bar_w {
                if self.address_bar_trailing_slot_hit_test(x_f, y_f, 0) {
                    self.shell.toggle_current_bookmark();
                    self.needs_redraw = true;
                    return;
                }
                if self.address_bar_trailing_slot_hit_test(x_f, y_f, 1) {
                    self.show_site_permissions_menu();
                    return;
                }
                // 前导 shield/lock 图标：弹出站点信息面板（Chrome 点击地址栏左侧锁图标同款）。
                // 仅非编辑态响应——编辑态该位置画 ZeroWeb 标识，仍走地址栏光标定位。
                if !self.address_bar_focused && self.address_bar_leading_slot_hit_test(x_f, y_f) {
                    self.show_site_info_menu();
                    return;
                }
                self.handle_address_bar_press(x, y);
                return;
            }

            // 顶栏空白（按钮/地址药丸之外）：可拖动窗口。
            if self.supports_tab_bar_window_drag() && self.is_tab_bar_blank_hit(x_f, y_f, width, s) {
                self.handle_tab_bar_blank_press(x, y);
            }
            return;
        }

        // 3. 书签栏区域点击（侧栏右侧）
        if y_f >= toolbar_h && y_f < chrome_top {
            self.handle_bookmark_bar_click(x_f, y_f, toolbar_h, width, s);
            return;
        }

        // 5. 浮动查找栏点击
        if self.find_bar_hit_test(x_f, y_f) {
            let (bar_x, _bar_y, bar_w, _bar_h) = self.find_bar_rect_for(self.physical_size.0, self.physical_size.1);
            let close_x = bar_x + bar_w - 40.0 * s;
            if x_f >= close_x {
                self.shell.find_close();
                self.find_input.clear();
                self.needs_redraw = true;
                return;
            }
            let prev_x = bar_x + bar_w - 100.0 * s;
            let next_x = bar_x + bar_w - 70.0 * s;
            // 选项切换按钮（区分大小写 / 全字匹配），位于 prev 按钮左侧。
            let case_x = bar_x + bar_w - 160.0 * s;
            let whole_x = bar_x + bar_w - 130.0 * s;
            if x_f >= case_x && x_f < case_x + 28.0 * s {
                self.shell.find_toggle_case_sensitive();
                if !self.find_input.is_empty() {
                    self.shell.find_start(&self.find_input.clone());
                    // 与键入路径同源：选项切换后按新选项重算匹配数/高亮（toggle 会
                    // 先清零计数，不重算会停在 0 且高亮残留旧选项）。
                    self.refresh_find_matches();
                }
                self.needs_redraw = true;
                return;
            }
            if x_f >= whole_x && x_f < whole_x + 28.0 * s {
                self.shell.find_toggle_whole_word();
                if !self.find_input.is_empty() {
                    self.shell.find_start(&self.find_input.clone());
                    self.refresh_find_matches();
                }
                self.needs_redraw = true;
                return;
            }
            if x_f >= prev_x && x_f < prev_x + 28.0 * s {
                self.shell.find_previous();
                self.needs_redraw = true;
                return;
            }
            if x_f >= next_x && x_f < next_x + 28.0 * s {
                self.shell.find_next();
                self.needs_redraw = true;
                return;
            }
            return;
        }

        // 5b. 缩放百分比浮层点击：复位到 100%（Chrome zoom bubble 同款交互；
        //     与 Ctrl+0 同一动作路径，复位后浮层短暂提示 100%）。
        if let Some((bx, by, bw, bh)) = self.zoom_indicator_rect_for(self.physical_size.0, self.physical_size.1)
            && x_f >= bx
            && x_f < bx + bw
            && y_f >= by
            && y_f < by + bh
        {
            self.shell.zoom_reset();
            self.show_zoom_indicator();
            self.apply_page_zoom_change();
            return;
        }

        // 5c. 打印预览设置面板点击（T61）：方向整行切换；份数/边距行按渲染实测的
        //     −/+ 字形位命中（D4）。命中区与渲染同源（render_print_preview_indicator
        //     写入 print_setup_panel_rows/steppers），仅打印预览激活期非零。
        //     悬浮于页面区之上，先于页面内容派发；字形区外的行内点击消费不动作。
        if let Some((row, action)) = self.print_setup_panel_hit(x_f, y_f) {
            if let Some(plus) = action {
                match row {
                    0 => self.cycle_print_orientation(),
                    1 => self.adjust_print_copies(if plus { 1 } else { -1 }),
                    2 => {
                        let step = zero_browser_shell::BrowserSettings::PRINT_MARGIN_STEP_MM;
                        self.adjust_print_margin(if plus { step } else { -step });
                    }
                    _ => {}
                }
            }
            return;
        }

        // 6. 页面内容区域 — 链接点击 / 取消地址栏焦点
        let (content_x, content_y, content_w, content_h) = self.page_content_rect();
        let page_top = content_y;

        // 下载面板行按钮命中（暂停/取消；矩形与渲染同源，先于「Show in folder」）。
        if button == "Left"
            && pressed
            && let Some((download_id, cancel)) = self.download_panel_button_hit_at(x_f, y_f)
        {
            if cancel {
                self.shell.downloads_mut().cancel(download_id);
            } else {
                self.shell.downloads_mut().pause(download_id);
            }
            self.needs_redraw = true;
            return;
        }

        // 下载面板「Show in folder」按钮命中（面板悬浮于页面区右下，先于页面派发）。
        if button == "Left"
            && pressed
            && let Some((bx, by, bw, bh)) =
                self.download_panel_action_rect_for(self.physical_size.0, self.physical_size.1)
            && x_f >= bx
            && x_f < bx + bw
            && y_f >= by
            && y_f < by + bh
        {
            self.show_download_in_folder();
            return;
        }

        // T20：崩溃恢复气泡命中（浮层先于页面派发）。气泡内按钮分发；
        // 气泡外左键按下按 Chrome 行为关闭气泡（不恢复），继续原点击处理。
        if self.session_restore_prompt_visible {
            let bubble = self.session_restore_bubble_rect_for(self.physical_size.0, self.physical_size.1);
            let (bx, by, bw, bh) = bubble;
            let inside = x_f >= bx && x_f < bx + bw && y_f >= by && y_f < by + bh;
            if inside {
                if button == "Left" && pressed {
                    let s = self.scale_factor;
                    let (restore, dismiss) = Self::session_restore_button_rects(bubble, s);
                    if x_f >= restore.0
                        && x_f < restore.0 + restore.2
                        && y_f >= restore.1
                        && y_f < restore.1 + restore.3
                    {
                        self.restore_pending_session();
                    } else if x_f >= dismiss.0
                        && x_f < dismiss.0 + dismiss.2
                        && y_f >= dismiss.1
                        && y_f < dismiss.1 + dismiss.3
                    {
                        self.dismiss_session_restore();
                    }
                }
                return;
            }
            if button == "Left" && pressed {
                self.dismiss_session_restore();
            }
        }

        // 5c. 关闭标签撤销 toast 命中（浮层先于页面派发）。「撤销」动作恢复标签；
        //     toast 其余区域点击仅关闭提示（不落入下方页面）。
        if let Some((bx, by, bw, bh)) = self.closed_tab_toast_rect_for(self.physical_size.0, self.physical_size.1)
            && x_f >= bx
            && x_f < bx + bw
            && y_f >= by
            && y_f < by + bh
        {
            if button == "Left" && pressed {
                if let Some((ux, uy, uw, uh)) =
                    self.closed_tab_toast_undo_rect_for(self.physical_size.0, self.physical_size.1)
                    && x_f >= ux
                    && x_f < ux + uw
                    && y_f >= uy
                    && y_f < uy + uh
                {
                    self.reopen_last_closed_tab();
                } else {
                    self.closed_tab_toast = None;
                    self.needs_redraw = true;
                }
            }
            return;
        }

        if y_f >= content_y
            && y_f < content_y + content_h
            && x_f >= content_x
            && x_f < content_x + content_w
            && y_f >= page_top
        {
            if button == "Left" {
                if let Some((tab_id, hit)) = self.scrollbar_hit_at(x_f, y_f) {
                    self.start_scrollbar_interaction(tab_id, hit, x_f, y_f);
                    return;
                }
                if let Some((tab_id, doc_x, doc_y)) = self.page_doc_point(x_f, y_f) {
                    // dnd-compat M3：命中可拖源时武装拖放会话——抑制 scroll-drag 手势
                    // 与文本选区拖拽，mousemove/up 改走 DragInput 通道。
                    self.pointer_selection_sequence += 1;
                    let gesture = self.pointer_selection_sequence;
                    let position = self.page_pointer_position(tab_id, doc_x, doc_y);
                    let drag_armed = self.tabs.dispatch_page_selection_mousedown(tab_id, position, Some(gesture));
                    if drag_armed {
                        self.pointer_selection = None;
                        self.page_selection_last_click = None;
                        self.page_selection.remove(&tab_id);
                        self.needs_redraw = true;
                    } else {
                        self.start_page_pointer_selection(tab_id, doc_x, doc_y, x, y, received_at);
                    }
                }
            }

            if self.address_bar_focused {
                self.address_bar_focused = false;
                self.autocomplete.clear();
                // T53：失焦同时清 IME 合成态——渲染层不按焦点裁剪 preedit，
                // 残留文本会继续叠加在 URL 上绘制。
                self.address_bar_ime_preedit.clear();
                // Chrome 行为：点击页面使地址栏失焦后恢复显示当前页面 URL，
                // 不保留用户未提交的输入文本。
                self.update_address_bar_from_active_tab();
                self.needs_redraw = true;
            }
        }
    }

    /// 书签栏命中检测：返回点中的书签 (url, title)。复用于左键导航与右键菜单。
    /// x 从侧栏右缘起（书签栏位于侧栏右侧，与 render_bookmarks_bar 同偏移）。
    fn bookmark_bar_item_at(&self, x: f32, s: f32) -> Option<(String, String)> {
        let font_size = 12.0 * s;
        let mut bx = self.sidebar_width_for(s) + layout::BOOKMARKS_BAR_PAD_H * s;
        for bm in self.shell.bookmarks().list_root() {
            let label = bm.title();
            let item_w = label.len() as f32 * font_size * 0.6 + 24.0 * s;
            if x >= bx && x < bx + item_w {
                return Some((bm.url().to_string(), label.to_string()));
            }
            bx += item_w + 8.0 * s;
        }
        None
    }

    /// 处理书签栏点击
    fn handle_bookmark_bar_click(&mut self, x: f32, _y: f32, _bar_y: f32, _width: f32, s: f32) {
        if let Some((url, _)) = self.bookmark_bar_item_at(x, s) {
            // Ctrl/Cmd+点击 → 后台新标签打开（Chrome 行为）。
            if self.ctrl_pressed || self.cmd_pressed {
                self.new_tab_background(&url);
            } else {
                self.navigate_from_ui(&url);
            }
        }
    }

    /// 显示书签上下文菜单（书签栏右键）。
    fn show_bookmark_context_menu(&mut self, url: String, title: String, x: f64, y: f64) {
        let language = UiLanguage::detect_from_env();
        let open_label = match language {
            UiLanguage::ZhCn => "打开",
            UiLanguage::EnUs => "Open",
        };
        let open_new_tab_label = match language {
            UiLanguage::ZhCn => "在新标签页打开",
            UiLanguage::EnUs => "Open in new tab",
        };
        let copy_label = match language {
            UiLanguage::ZhCn => "复制链接",
            UiLanguage::EnUs => "Copy link",
        };
        let delete_label = match language {
            UiLanguage::ZhCn => "删除",
            UiLanguage::EnUs => "Delete",
        };
        let items = vec![
            MenuItem::action("bookmark_open", open_label),
            MenuItem::action("bookmark_open_new_tab", open_new_tab_label),
            MenuItem::action("bookmark_copy_link", copy_label),
            MenuItem::separator(),
            MenuItem::action("bookmark_delete", delete_label),
        ];
        // 贴右/下缘翻转（T6-I2），几何与渲染/命中测试同源。
        let (menu_x, menu_y) = self.flipped_menu_origin(x, y, &items);
        self.context_menu = ContextMenuState {
            visible: true,
            context_type: ContextType::Page,
            items,
            hovered_index: None,
            hovered_segment: None,
            open_sub_menu: None,
            sub_menu_hovered: None,
            x: menu_x,
            y: menu_y,
            source_tab_id: self.shell.active_tab_id(),
            page_doc_x: 0.0,
            page_doc_y: 0.0,
            bookmark_url: Some(url),
            bookmark_title: Some(title),
            image_url: None,
            link_url: None,
            link_text: None,
        };
        // T28-P37 S2：渐入时钟在打开点起表——打开→首帧的调度/光栅延迟不计入 150ms 窗口。
        self.menu_fade_begin();
        self.needs_redraw = true;
    }

    /// 处理 IME 输入（地址栏 / 查找框）
    pub fn handle_ime(&mut self, event: zero_host_runtime::event::ImeEvent) {
        let in_address_bar = self.address_bar_focused;
        let in_find_bar = self.shell.find_state().is_active();
        match event {
            zero_host_runtime::event::ImeEvent::Preedit { text, cursor } => {
                if in_address_bar {
                    self.address_bar_ime_preedit = text;
                    self.needs_redraw = true;
                } else if !in_find_bar && let Some(tab_id) = self.shell.active_tab_id() {
                    self.tabs.dispatch_ime_event(
                        tab_id,
                        zero_protocol::message::ImeEventParams {
                            event_type: zero_protocol::message::ImeEventType::Preedit,
                            text,
                            cursor_start: cursor.map(|range| range.0),
                            cursor_end: cursor.map(|range| range.1),
                        },
                    );
                }
            }
            zero_host_runtime::event::ImeEvent::Commit(text) => {
                if in_address_bar {
                    self.address_bar_ime_preedit.clear();
                }
                // R3254-L4：空文本 Commit 也转发页面（部分 Linux IM 以空 Commit 表示取消合成）——
                // renderer/worker 的空 Commit 分支（compositionend + 清 preedit）此前不可达。
                if in_address_bar {
                    if !text.is_empty() {
                        self.address_bar.insert_str(&text);
                        self.update_autocomplete();
                    }
                } else if in_find_bar {
                    if !text.is_empty() {
                        self.find_input.push_str(&text);
                        self.shell.find_start(&self.find_input);
                    }
                } else if let Some(tab_id) = self.shell.active_tab_id() {
                    // https://w3c.github.io/uievents/#events-composition-input-events
                    self.tabs.dispatch_ime_event(
                        tab_id,
                        zero_protocol::message::ImeEventParams {
                            event_type: zero_protocol::message::ImeEventType::Commit,
                            text,
                            cursor_start: None,
                            cursor_end: None,
                        },
                    );
                }
                self.needs_redraw = true;
            }
            zero_host_runtime::event::ImeEvent::Enabled if !in_address_bar && !in_find_bar => {
                if let Some(tab_id) = self.shell.active_tab_id() {
                    self.tabs.dispatch_ime_event(
                        tab_id,
                        zero_protocol::message::ImeEventParams {
                            event_type: zero_protocol::message::ImeEventType::Enabled,
                            text: String::new(),
                            cursor_start: None,
                            cursor_end: None,
                        },
                    );
                }
            }
            zero_host_runtime::event::ImeEvent::Disabled if !in_address_bar && !in_find_bar => {
                if let Some(tab_id) = self.shell.active_tab_id() {
                    self.tabs.dispatch_ime_event(
                        tab_id,
                        zero_protocol::message::ImeEventParams {
                            event_type: zero_protocol::message::ImeEventType::Disabled,
                            text: String::new(),
                            cursor_start: None,
                            cursor_end: None,
                        },
                    );
                }
            }
            zero_host_runtime::event::ImeEvent::Enabled | zero_host_runtime::event::ImeEvent::Disabled => {}
        }
    }

    pub(crate) fn account_page_selection_render(&mut self, start: Instant) {
        if let Some(click) = self.page_selection_last_click.as_mut() {
            click.account_render(start, start.elapsed());
        }
    }

    fn start_page_pointer_selection(&mut self, tab_id: TabId, doc_x: f32, doc_y: f32, x: f64, y: f64, received_at: Instant) {
        let click = self.page_selection_last_click.take();
        let distance_threshold = 5.0 * f64::from(self.scale_factor);
        let double_click = !(self.shift_pressed || self.ctrl_pressed || self.cmd_pressed)
            && click.is_some_and(|click| click.accepts(tab_id, received_at, (x, y), distance_threshold));
        let hit = self
            .page_glyphs(tab_id)
            .and_then(|glyphs| crate::page_selection::hit_test_glyph(glyphs, doc_x, doc_y));
        let hit_test = self.tabs.snapshot(tab_id).and_then(|snapshot| snapshot.hit_test.as_ref());
        let behavior = hit_test.map_or(zero_engine::hit_test::UserSelection::Text, |hit_test| {
            hit_test.selection_at(doc_x, doc_y)
        });
        let atomic_target = match behavior {
            zero_engine::hit_test::UserSelection::All(owner) => Some((owner, self.atomic_selection(tab_id, owner))),
            _ => None,
        };
        let word_selection = atomic_target.and_then(|(_, selection)| selection).or_else(|| hit.filter(|hit| double_click && hit.on_text).and_then(|hit| {
            let glyphs = self.page_glyphs(tab_id)?;
            crate::page_selection::word_glyph_range(glyphs, hit.glyph, |glyph, ch| {
                self.measure_page_glyph_advance(glyph, ch)
            })
        })).filter(|_| behavior != zero_engine::hit_test::UserSelection::None);
        let on_text = hit.is_some_and(|hit| hit.on_text);
        let click_candidate =
            (on_text && behavior == zero_engine::hit_test::UserSelection::Text
                && word_selection.is_none() && !(self.shift_pressed || self.ctrl_pressed || self.cmd_pressed))
                .then_some(tab_id);
        self.content_pointer_drag = Some(ContentPointerDrag {
            start_x: x,
            start_y: y,
            last_y: y,
            scrolling: false,
            allow_scroll: !on_text,
            word_selection,
            click_candidate,
        });
        self.pointer_selection = self.tabs.snapshot(tab_id).map(|snapshot| PointerSelection {
            gesture: self.pointer_selection_sequence,
            tab_id,
            epoch: snapshot.navigation_epoch,
            origin: (doc_x, doc_y),
            proposed: hit.filter(|_| behavior != zero_engine::hit_test::UserSelection::None).map(|hit| {
                word_selection.unwrap_or_else(|| {
                    if self.shift_pressed && let Some(selection) = self.page_selection.get(&tab_id) {
                        return GlyphSelection { anchor: selection.anchor, focus: hit.caret };
                    }
                    GlyphSelection::collapsed(hit.caret)
                })
            }),
            plain_text_drag: click_candidate.is_some(),
            atomic_target,
            pending_mouseup: None,
            gate: PointerSelectionGate::MouseDown,
        });
        self.page_selection_drag = true;
    }

    fn extend_page_pointer_selection(
        &mut self,
        tab_id: TabId,
        caret: usize,
        x: f64,
        y: f64,
        pointer_drag: Option<ContentPointerDrag>,
    ) {
        let word = pointer_drag.and_then(|drag| {
            drag.word_selection.map(|word| {
                let distance = (x - drag.start_x).hypot(y - drag.start_y);
                if distance < self.content_scroll_drag_threshold() {
                    return word;
                }
                if caret < word.anchor {
                    GlyphSelection {
                        anchor: word.focus,
                        focus: caret,
                    }
                } else {
                    GlyphSelection {
                        anchor: word.anchor,
                        focus: caret.max(word.focus),
                    }
                }
            })
        });
        if let Some(current) = self.pointer_selection.as_ref().filter(|gesture| gesture.tab_id == tab_id)
            .and_then(|gesture| gesture.proposed)
        {
            let mut next = word.unwrap_or(GlyphSelection { anchor: current.anchor, focus: caret });
            if !next.is_collapsed()
                && let Some((_, doc_x, doc_y)) = self.page_doc_point(x as f32, y as f32)
                && let Some(hit_test) = self.tabs.snapshot(tab_id).and_then(|snapshot| snapshot.hit_test.as_ref())
                && let zero_engine::hit_test::UserSelection::All(owner) = hit_test.selection_at(doc_x, doc_y)
            {
                let cached = self.pointer_selection.as_ref().and_then(|gesture| gesture.atomic_target);
                let atomic = cached.filter(|(previous, _)| *previous == owner)
                    .map_or_else(|| self.atomic_selection(tab_id, owner), |(_, selection)| selection);
                if let Some(gesture) = self.pointer_selection.as_mut() {
                    gesture.atomic_target = Some((owner, atomic));
                }
                if let Some(atomic) = atomic {
                    next.focus = if next.focus < next.anchor { atomic.anchor } else { atomic.focus };
                }
            }
            if let Some(gesture) = self.pointer_selection.as_mut() {
                gesture.proposed = Some(next);
            }
            self.update_pointer_selection();
        }
    }

    fn resolve_pointer_selection(&mut self, tab_id: TabId, id: u64, selectstart: bool, allowed: bool) {
        let Some(gesture) = self.pointer_selection.as_mut().filter(|gesture| {
            gesture.tab_id == tab_id && gesture.gesture == id
                && self.tabs.snapshot(tab_id).is_some_and(|snapshot| snapshot.navigation_epoch == gesture.epoch)
        }) else {
            return;
        };
        gesture.gate = match (selectstart, allowed) {
            (false, true) => PointerSelectionGate::WaitingForRange,
            (true, true) => PointerSelectionGate::Allowed,
            (_, false) => PointerSelectionGate::Canceled,
        };
        self.update_pointer_selection();
    }

    fn update_pointer_selection(&mut self) {
        let Some(gesture) = self.pointer_selection.as_mut() else { return };
        let tab_id = gesture.tab_id;
        let next = gesture.proposed;
        let has_range = next.is_some_and(|selection| !selection.is_collapsed());
        if gesture.gate == PointerSelectionGate::WaitingForRange
            && has_range
            && self.page_selection.get(&tab_id).is_none_or(GlyphSelection::is_collapsed)
        {
            gesture.gate = PointerSelectionGate::SelectStart;
            self.tabs.dispatch_pointer_selectstart(tab_id, gesture.origin.0, gesture.origin.1, gesture.gesture);
            return;
        }
        if matches!(gesture.gate, PointerSelectionGate::MouseDown | PointerSelectionGate::SelectStart) {
            return;
        }
        if gesture.gate != PointerSelectionGate::Canceled {
            if has_range {
                gesture.gate = PointerSelectionGate::Allowed;
            }
            let previous = if let Some(selection) = next {
                self.page_selection.insert(tab_id, selection)
            } else {
                self.page_selection.remove(&tab_id)
            };
            self.needs_redraw |= previous != next;
        }
        if let Some(position) = gesture.pending_mouseup.take() {
            self.dispatch_committed_drag_mouseup(tab_id, position);
        }
    }

    fn finish_pointer_selection(&mut self, tab_id: TabId, x: f32, y: f32) {
        let position = self.page_pointer_position(tab_id, x, y);
        if let Some(gesture) = self.pointer_selection.as_mut().filter(|gesture| {
            gesture.tab_id == tab_id
                && matches!(gesture.gate, PointerSelectionGate::MouseDown | PointerSelectionGate::SelectStart)
        }) {
            gesture.pending_mouseup = Some(position);
        } else {
            self.dispatch_committed_drag_mouseup(tab_id, position);
        }
    }

    fn dispatch_committed_drag_mouseup(&mut self, tab_id: TabId, position: crate::tab_manager::PagePointerPosition) {
        let anchor = self.pointer_selection.as_ref().filter(|gesture| {
            gesture.tab_id == tab_id
                && gesture.gate == PointerSelectionGate::Allowed
                && gesture.plain_text_drag
                && gesture.atomic_target.is_none()
                && gesture.proposed.is_some_and(|selection| !selection.is_collapsed())
                && self.page_selection.get(&tab_id) == gesture.proposed.as_ref()
                && self.tabs.snapshot(tab_id).is_some_and(|snapshot| snapshot.navigation_epoch == gesture.epoch)
                && self.selection_hit_test_with_exclusions(tab_id).is_none()
        }).map(|gesture| self.page_pointer_position(tab_id, gesture.origin.0, gesture.origin.1).client);
        self.tabs.dispatch_page_selection_mouseup(tab_id, position, anchor);
    }

    fn can_select_all_page(&self, tab_id: TabId, epoch: u64) -> bool {
        self.shell.active_tab_id() == Some(tab_id)
            && !self.address_bar_focused
            && !self.shell.find_state().is_active()
            && !self.tabs.page_focus_in_text_input(tab_id)
            && self.tabs.snapshot(tab_id).is_some_and(|snapshot| snapshot.navigation_epoch == epoch)
    }

    fn select_all_page(&mut self, tab_id: TabId) {
        if let Some(glyphs) = self.page_glyphs(tab_id).filter(|glyphs| !glyphs.is_empty()) {
            self.page_selection.insert(tab_id, GlyphSelection { anchor: 0, focus: glyphs.len() });
            self.needs_redraw = true;
        }
    }

    fn copy_page_selection(&self) -> bool {
        match self.page_selection_text() {
            Some(text) if !text.is_empty() => crate::clipboard::write_text(&text),
            _ => false,
        }
    }

    /// 取当前页面选中的文本（不写入剪贴板）。无选区返回 None。
    fn page_selection_text(&self) -> Option<String> {
        let tab_id = self.shell.active_tab_id()?;
        let sel = self.page_selection.get(&tab_id)?;
        if sel.is_collapsed() {
            return None;
        }
        let glyphs = self.page_glyphs(tab_id)?;
        let paragraphs = std::cell::OnceCell::new();
        let hit_test = self.selection_hit_test_with_exclusions(tab_id);
        let text = GlyphSelection::selected_text_with_paragraphs(
            glyphs,
            sel,
            |glyph, ch| self.measure_page_glyph_advance(glyph, ch),
            |x, y| {
                let paragraphs = paragraphs.get_or_init(|| {
                    let hit_test = self.tabs.snapshot(tab_id)?.hit_test.as_ref()?;
                    Some(hit_test.paragraph_hit_index())
                });
                paragraphs.as_ref()?.at(x, y)
            },
            |glyph| hit_test.is_none_or(|hit_test| self.glyph_selection_behavior(hit_test, glyph) != zero_engine::hit_test::UserSelection::None),
        );
        if text.is_empty() { None } else { Some(text) }
    }

    fn selection_hit_test_with_exclusions(&self, tab_id: TabId) -> Option<&zero_engine::hit_test::HitTestCache> {
        self.tabs.snapshot(tab_id)?.hit_test.as_deref().filter(|cache| cache.has_unselectable_text())
    }

    fn glyph_selection_behavior(
        &self,
        hit_test: &zero_engine::hit_test::HitTestCache,
        glyph: &GlyphPrimitive,
    ) -> zero_engine::hit_test::UserSelection {
        let advance = crate::page_selection::glyph_width(glyph, |glyph, ch| self.measure_page_glyph_advance(glyph, ch));
        hit_test.selection_at(glyph.x + advance * 0.5, glyph.y - glyph.font_size * 0.5)
    }

    fn atomic_selection(&self, tab_id: TabId, owner: u64) -> Option<GlyphSelection> {
        let hit_test = self.tabs.snapshot(tab_id)?.hit_test.as_ref()?;
        let glyphs = self.page_glyphs(tab_id)?;
        let in_group = |glyph: &GlyphPrimitive| {
            self.glyph_selection_behavior(hit_test, glyph) == zero_engine::hit_test::UserSelection::All(owner)
        };
        let anchor = glyphs.iter().position(in_group)?;
        let focus = glyphs.iter().rposition(in_group)? + 1;
        Some(GlyphSelection { anchor, focus })
    }

    /// 用浏览器本地字体 ID 量取页面字形 advance，供复制与查找恢复布局省略的空格。
    fn measure_page_glyph_advance(&self, glyph: &zero_render_foundation::primitive::GlyphPrimitive, ch: char) -> f32 {
        let font_id = self
            .page_font_imports
            .get(&glyph.font_id.0)
            .copied()
            .unwrap_or(glyph.font_id.0);
        self.font_loader.measure_advance(font_id, ch, glyph.font_size)
    }

    fn page_pointer_position(&self, tab_id: TabId, x: f32, y: f32) -> crate::tab_manager::PagePointerPosition {
        let scroll = self.tab_scroll_state(tab_id);
        let scale = self.page_render_scale();
        crate::tab_manager::PagePointerPosition {
            document: [x, y],
            client: [x - scroll.x / scale, y - scroll.y / scale],
        }
    }

    fn page_doc_point(&self, x_f: f32, y_f: f32) -> Option<(TabId, f32, f32)> {
        // CSS 坐标换算含页面 zoom（device scale × zoom）。
        let s = self.page_render_scale();
        let tab_id = self.shell.active_tab_id()?;
        if self.find_bar_hit_test(x_f, y_f) {
            return None;
        }
        let (content_x, content_y, content_w, content_h) = self.page_content_rect();
        let page_top = content_y;
        let content_bottom = content_y + content_h;
        if x_f < content_x || x_f >= content_x + content_w || y_f < page_top || y_f >= content_bottom {
            return None;
        }
        let scroll = self.tab_scroll_state(tab_id);
        Some((
            tab_id,
            (x_f - content_x) / s + scroll.x / s,
            (y_f - page_top + scroll.y) / s,
        ))
    }

    /// 与渲染一致的页面 glyph 列表。
    fn page_glyphs(&self, tab_id: TabId) -> Option<&[zero_render_foundation::primitive::GlyphPrimitive]> {
        Some(&self.tabs.last_render(tab_id)?.primitives.glyphs)
    }

    /// macOS traffic lights 水平占位（物理像素）：仅一体化标题栏且非全屏时生效。
    fn traffic_light_inset_x(&self, s: f32) -> f32 {
        if uses_unified_titlebar() && !self.window_is_fullscreen {
            layout::TRAFFIC_LIGHT_INSET_X_MACOS * s
        } else {
            0.0
        }
    }

    /// 侧栏折叠/展开按钮矩形 `(x, y, w, h)`（物理像素），渲染与命中同源：
    /// - 展开态：侧栏头部（高 = 顶栏高）内，macOS 位于 traffic lights 右侧，
    ///   其他平台/全屏靠侧栏左缘；
    /// - 收起态：顶栏横跨整窗，按钮位于下方图标轨首行、水平居中。
    pub(crate) fn sidebar_toggle_button_rect(&self) -> (f32, f32, f32, f32) {
        let s = self.scale_factor;
        let top_bar_h = self.top_bar_height_for(s);
        let btn_size = layout::NAV_BUTTON_WIDTH * s;
        if self.sidebar_collapsed {
            let sidebar_w = self.sidebar_width_for(s);
            let x = (sidebar_w - btn_size) * 0.5;
            let y = top_bar_h + (top_bar_h - btn_size) * 0.5;
            (x, y, btn_size, btn_size)
        } else {
            let traffic_inset = self.traffic_light_inset_x(s);
            let x = if traffic_inset > 0.0 {
                traffic_inset
            } else {
                layout::SIDEBAR_PAD_H * s
            };
            // macOS 一体化标题栏下与系统 traffic lights 纵向对齐（预留区中线）；
            // 其他平台/全屏无交通灯，在顶栏高度内居中。
            let y = if traffic_inset > 0.0 {
                (layout::SIDEBAR_TOP_INSET_MACOS * s - btn_size) * 0.5
            } else {
                (top_bar_h - btn_size) * 0.5
            };
            (x, y, btn_size, btn_size)
        }
    }

    /// 点击/悬停坐标是否落在侧栏可视区域：展开态全高；收起态为顶栏下方图标轨
    /// （收起态顶栏横跨整窗，左段属于顶栏控件区）。
    pub(crate) fn point_in_sidebar_region(&self, x_f: f32, y_f: f32, s: f32) -> bool {
        x_f < self.sidebar_width_for(s) && (!self.sidebar_collapsed || y_f >= self.top_bar_height_for(s))
    }

    /// 导航按钮区起点 x（物理像素）：展开态为侧栏右缘；收起态顶栏横跨整窗，
    /// macOS 让出 traffic lights 水平占位；再加行首留白。
    pub(crate) fn nav_buttons_origin_x(&self) -> f32 {
        let s = self.scale_factor;
        let base = if self.sidebar_collapsed {
            self.traffic_light_inset_x(s)
        } else {
            self.sidebar_width_for(s)
        };
        base + layout::NAV_SECTION_LEADING_PAD * s
    }

    /// 导航区总跨度（物理像素）：4 按钮（后退/前进/刷新/主页）+ 与地址栏的间隔。
    fn nav_section_span(&self, s: f32) -> f32 {
        (layout::NAV_BUTTON_WIDTH * 4.0 + layout::NAV_SECTION_TRAILING_GAP) * s
    }

    fn address_bar_layout(&self) -> (f32, f32, f32, f32) {
        let s = self.scale_factor;
        let bar_x =
            self.nav_buttons_origin_x() + self.nav_section_span(s) + layout::ADDRESS_BAR_PADDING * s;
        // 自绘窗口控制占据顶栏最右段（无自绘的平台贴右缘），地址药丸与尾随按钮
        // 必须让出该段——44px 单行内不再有独立的标签条行可重叠。
        let controls_w = if self.uses_custom_window_controls() {
            layout::WINDOW_CONTROLS_WIDTH * s
        } else {
            0.0
        };
        let download_w = layout::TOOLBAR_DOWNLOAD_BUTTON_WIDTH * s;
        let theme_w = layout::TOOLBAR_THEME_BUTTON_WIDTH * s;
        let menu_w = layout::TOOLBAR_MENU_BUTTON_WIDTH * s;
        let trailing_reserved = controls_w
            + layout::ADDRESS_BAR_PADDING * s
            + layout::TOOLBAR_TRAILING_GAP * s
            + download_w
            + layout::TOOLBAR_TRAILING_GAP * s
            + theme_w
            + layout::TOOLBAR_TRAILING_GAP * s
            + menu_w;
        let bar_w = (self.physical_size.0 as f32 - bar_x - trailing_reserved).max(0.0);
        // 顶栏单行：药丸在 TOP_BAR_HEIGHT 内垂直居中（设计稿 34px 全圆角胶囊）。
        let pill_h = layout::ADDRESS_BAR_PILL_HEIGHT * s;
        let bar_y = ((layout::TOP_BAR_HEIGHT * s) - pill_h) * 0.5;
        // 窄窗口（工作区小于侧栏+导航+尾随预算）时 bar_w 会被挤成 0，
        // 渲染层按最小可用宽度阈值整体跳过药丸，避免残留孤立图标。
        (bar_x.round(), bar_y.round(), bar_w.round(), pill_h.round())
    }

    fn address_bar_text_origin_x(&self) -> f32 {
        let s = self.scale_factor;
        let (bar_x, _, _, _) = self.address_bar_layout();
        let border = if self.address_bar_focused && self.window_focused {
            (1.5 * s).max(1.0)
        } else {
            s.max(1.0)
        };
        bar_x + border + layout::ADDRESS_BAR_INNER_PAD_H * s + layout::ADDRESS_BAR_LEADING_SLOT_WIDTH * s
    }

    fn toolbar_download_button_rect(&self) -> (f32, f32, f32, f32) {
        let s = self.scale_factor;
        let (theme_x, theme_y, _, theme_h) = self.toolbar_theme_button_rect();
        let btn_w = layout::TOOLBAR_DOWNLOAD_BUTTON_WIDTH * s;
        let btn_x = theme_x - layout::TOOLBAR_TRAILING_GAP * s - btn_w;
        (btn_x, theme_y, btn_w, theme_h)
    }

    fn toolbar_download_hit_test(&self, x_f: f32, y_f: f32) -> bool {
        let (bx, by, bw, bh) = self.toolbar_download_button_rect();
        x_f >= bx && x_f <= bx + bw && y_f >= by && y_f <= by + bh
    }

    fn toolbar_theme_button_rect(&self) -> (f32, f32, f32, f32) {
        let s = self.scale_factor;
        let (menu_x, menu_y, _, menu_h) = self.toolbar_menu_button_rect();
        let btn_w = layout::TOOLBAR_THEME_BUTTON_WIDTH * s;
        let btn_x = menu_x - layout::TOOLBAR_TRAILING_GAP * s - btn_w;
        (btn_x, menu_y, btn_w, menu_h)
    }

    fn toolbar_theme_hit_test(&self, x_f: f32, y_f: f32) -> bool {
        let (bx, by, bw, bh) = self.toolbar_theme_button_rect();
        x_f >= bx && x_f <= bx + bw && y_f >= by && y_f <= by + bh
    }

    #[cfg(test)]
    pub fn toolbar_theme_button_rect_for_test(&self) -> (f32, f32, f32, f32) {
        self.toolbar_theme_button_rect()
    }

    fn toolbar_menu_button_rect(&self) -> (f32, f32, f32, f32) {
        let s = self.scale_factor;
        let btn_w = layout::TOOLBAR_MENU_BUTTON_WIDTH * s;
        // 最右按钮：自绘窗口控制段左侧（无自绘平台贴窗口右内边距）。
        let controls_w = if self.uses_custom_window_controls() {
            layout::WINDOW_CONTROLS_WIDTH * s
        } else {
            0.0
        };
        let btn_x = self.physical_size.0 as f32 - controls_w - layout::ADDRESS_BAR_PADDING * s - btn_w;
        let (_, bar_y, _, bar_h) = self.address_bar_layout();
        (btn_x, bar_y, btn_w, bar_h)
    }

    #[cfg(test)]
    pub fn toolbar_menu_button_rect_for_test(&self) -> (f32, f32, f32, f32) {
        self.toolbar_menu_button_rect()
    }

    #[cfg(test)]
    pub fn toolbar_theme_button_rect_for_test_full(&self) -> (f32, f32, f32, f32) {
        self.toolbar_theme_button_rect()
    }

    #[cfg(test)]
    pub fn toolbar_download_button_rect_for_test(&self) -> (f32, f32, f32, f32) {
        self.toolbar_download_button_rect()
    }

    #[cfg(test)]
    pub fn address_bar_layout_for_test(&self) -> (f32, f32, f32, f32) {
        self.address_bar_layout()
    }

    fn toolbar_menu_hit_test(&self, x_f: f32, y_f: f32) -> bool {
        let (bx, by, bw, bh) = self.toolbar_menu_button_rect();
        x_f >= bx && x_f <= bx + bw && y_f >= by && y_f <= by + bh
    }

    fn address_bar_trailing_slot_hit_test(&self, x_f: f32, y_f: f32, slot_index: u32) -> bool {
        let (slot_x, slot_y, slot_w, slot_h) = self.address_bar_trailing_slot_rect(slot_index);
        x_f >= slot_x && x_f < slot_x + slot_w && y_f >= slot_y && y_f < slot_y + slot_h
    }

    fn address_bar_trailing_slot_rect(&self, slot_index: u32) -> (f32, f32, f32, f32) {
        let s = self.scale_factor;
        let (bar_x, bar_y, bar_w, bar_h) = self.address_bar_layout();
        let border = s.max(1.0);
        let inner_x = bar_x + border;
        let inner_y = bar_y + border;
        let inner_w = bar_w - 2.0 * border;
        let inner_h = bar_h - 2.0 * border;
        let trailing_slots_w = layout::ADDRESS_BAR_TRAILING_SLOTS * s;
        let slots_x = inner_x + inner_w - layout::ADDRESS_BAR_TRAILING_PAD * s - trailing_slots_w;
        let slot_w = layout::ADDRESS_BAR_ACTION_SLOT_WIDTH * s;
        let slot_x = slots_x + slot_index as f32 * slot_w;
        (slot_x, inner_y, slot_w, inner_h)
    }

    /// 地址栏前导 slot（shield/lock 安全状态图标）外框（物理像素）。
    /// 几何与 render_address_bar 的 status_cx 同源：
    /// `inner_x + INNER_PAD_H + LEADING_SLOT_WIDTH/2` 为图标中心。
    fn address_bar_leading_slot_rect(&self) -> (f32, f32, f32, f32) {
        let s = self.scale_factor;
        let (bar_x, bar_y, _bar_w, bar_h) = self.address_bar_layout();
        let border = s.max(1.0);
        let inner_x = bar_x + border;
        let inner_y = bar_y + border;
        let inner_h = bar_h - 2.0 * border;
        let slot_w = layout::ADDRESS_BAR_LEADING_SLOT_WIDTH * s;
        let slot_x = inner_x + layout::ADDRESS_BAR_INNER_PAD_H * s;
        (slot_x, inner_y, slot_w, inner_h)
    }

    fn address_bar_bookmark_hit_test(&self, x_f: f32, y_f: f32) -> bool {
        self.address_bar_trailing_slot_hit_test(x_f, y_f, 0)
    }

    fn show_browser_menu(&mut self) {
        let s = self.scale_factor;
        let (bx, by, bw, bh) = self.toolbar_menu_button_rect();
        let language = UiLanguage::detect_from_env();
        let bookmarks_bar_label = if self.shell.settings().show_bookmarks_bar {
            browser_menu_label(BrowserMenuLabel::HideBookmarksBar, language)
        } else {
            browser_menu_label(BrowserMenuLabel::ShowBookmarksBar, language)
        };

        // 历史子菜单：取最近 8 条历史记录，每条作为可点击项（id 编码为 history:<url>）。
        // 末尾追加"查看全部历史"与"清除历史"动作项。
        let history_children: Vec<MenuItem> = {
            let mut entries: Vec<_> = self.shell.history().iter().take(8).collect();
            entries.reverse(); // 最近访问展示在顶部
            let mut items: Vec<MenuItem> = if entries.is_empty() {
                let empty_label = match language {
                    UiLanguage::ZhCn => "无历史记录",
                    UiLanguage::EnUs => "No history",
                };
                vec![MenuItem::action_disabled("history_empty", empty_label)]
            } else {
                entries
                    .iter()
                    .map(|e| {
                        let title = e.title();
                        let label = if title.is_empty() { e.url() } else { title };
                        MenuItem::action(&format!("history:{}", e.url()), label)
                    })
                    .collect()
            };
            items.push(MenuItem::separator());
            items.push(
                MenuItem::action(
                    "history_view_all",
                    match language {
                        UiLanguage::ZhCn => "查看全部历史",
                        UiLanguage::EnUs => "View all history",
                    },
                )
                .with_shortcut(format!("{}H", mod_prefix())),
            );
            items.push(MenuItem::action(
                "history_clear_all",
                match language {
                    UiLanguage::ZhCn => "清除历史…",
                    UiLanguage::EnUs => "Clear history…",
                },
            ));
            // 最近关闭的标签（id 编码为 closed_tab:<url>）。
            let closed: Vec<_> = self.shell.recently_closed().take(5).collect();
            if !closed.is_empty() {
                items.push(MenuItem::separator());
                let header_label = match language {
                    UiLanguage::ZhCn => "最近关闭的标签",
                    UiLanguage::EnUs => "Recently closed",
                };
                items.push(MenuItem::action_disabled("closed_header", header_label));
                for c in closed {
                    let url = c.url.as_deref().unwrap_or("");
                    if url.is_empty() {
                        continue;
                    }
                    let label = c.title.as_deref().filter(|t| !t.is_empty()).unwrap_or(url);
                    items.push(MenuItem::action(&format!("closed_tab:{url}"), label));
                }
            }
            items
        };

        // 书签子菜单：列出最近添加的书签（id 编码为 bookmark:<url>），
        // 末尾追加"管理书签"与"添加书签"动作项。
        let bookmarks_children: Vec<MenuItem> = {
            let mut bm_entries: Vec<_> = self.shell.bookmarks().iter().take(8).collect();
            bm_entries.reverse();
            let mut items: Vec<MenuItem> = if bm_entries.is_empty() {
                let empty_label = match language {
                    UiLanguage::ZhCn => "无书签",
                    UiLanguage::EnUs => "No bookmarks",
                };
                vec![MenuItem::action_disabled("bookmarks_empty", empty_label)]
            } else {
                bm_entries
                    .iter()
                    .map(|b| {
                        let label = if b.title().is_empty() { b.url() } else { b.title() };
                        MenuItem::action(&format!("bookmark:{}", b.url()), label)
                    })
                    .collect()
            };
            items.push(MenuItem::separator());
            items.push(MenuItem::action(
                "browser_menu_bookmarks",
                match language {
                    UiLanguage::ZhCn => "管理书签",
                    UiLanguage::EnUs => "Manage bookmarks",
                },
            ));
            items.push(
                MenuItem::action(
                    "browser_menu_add_bookmark",
                    match language {
                        UiLanguage::ZhCn => "为此标签页添加书签",
                        UiLanguage::EnUs => "Bookmark this tab",
                    },
                )
                .with_shortcut(format!("{}D", mod_prefix())),
            );
            items
        };

        // 下载子菜单：列出最近下载条目（点击打开下载页），末尾追加动作项。
        let downloads_children: Vec<MenuItem> = {
            let dl_entries: Vec<_> = self.shell.downloads().iter().take(5).collect();
            let (empty_label, clear_label) = match language {
                UiLanguage::ZhCn => ("无下载", "清空已完成下载"),
                UiLanguage::EnUs => ("No downloads", "Clear finished downloads"),
            };
            let mut items: Vec<MenuItem> = if dl_entries.is_empty() {
                vec![MenuItem::action_disabled("downloads_empty", empty_label)]
            } else {
                dl_entries
                    .iter()
                    .map(|d| MenuItem::action("browser_menu_downloads", d.filename()))
                    .collect()
            };
            items.push(MenuItem::separator());
            items.push(
                MenuItem::action(
                    "downloads_view_all",
                    match language {
                        UiLanguage::ZhCn => "查看全部下载",
                        UiLanguage::EnUs => "View all downloads",
                    },
                )
                .with_shortcut(format!("{}J", mod_prefix())),
            );
            items.push(MenuItem::action("downloads_clear_completed", clear_label));
            items
        };

        // T7：Zoom 行（− / 当前百分比 / +），三段等宽可点击；−/+ 与 Ctrl±
        // 同一缩放路径，点击百分比等同 Ctrl+0 复位。
        let zoom_items = vec![
            MenuItem::action("browser_menu_zoom_out", "−"),
            MenuItem::action("browser_menu_zoom_reset", &format!("{:.0}%", self.shell.zoom() * 100.0)),
            MenuItem::action("browser_menu_zoom_in", "+"),
        ];

        let items = vec![
            MenuItem::action(
                "browser_menu_new_tab",
                browser_menu_label(BrowserMenuLabel::NewTab, language),
            )
            .with_shortcut(format!("{}T", mod_prefix())),
            MenuItem::action(
                "browser_menu_new_private_tab",
                browser_menu_label(BrowserMenuLabel::NewPrivateTab, language),
            )
            .with_shortcut(format!("{}Shift+N", mod_prefix())),
            MenuItem::separator(),
            MenuItem::action(
                "browser_menu_reload_all",
                match language {
                    UiLanguage::ZhCn => "重新加载所有标签",
                    UiLanguage::EnUs => "Reload all tabs",
                },
            ),
            MenuItem::sub_menu(
                "browser_menu_history",
                browser_menu_label(BrowserMenuLabel::History, language),
                history_children,
            ),
            MenuItem::sub_menu(
                "browser_menu_downloads",
                browser_menu_label(BrowserMenuLabel::Downloads, language),
                downloads_children,
            ),
            MenuItem::sub_menu(
                "browser_menu_bookmarks",
                browser_menu_label(BrowserMenuLabel::BookmarksManager, language),
                bookmarks_children,
            ),
            MenuItem::separator(),
            MenuItem::action("browser_menu_toggle_bookmarks_bar", bookmarks_bar_label)
                .with_shortcut(format!("{}Shift+B", mod_prefix())),
            MenuItem::separator(),
            MenuItem::segmented("browser_menu_zoom", zoom_items),
            MenuItem::separator(),
            MenuItem::action(
                "browser_menu_about",
                browser_menu_label(BrowserMenuLabel::AboutBrowser, language),
            ),
            MenuItem::separator(),
            MenuItem::action(
                "browser_menu_settings",
                browser_menu_label(BrowserMenuLabel::Settings, language),
            )
            .with_shortcut(format!("{},", mod_prefix())),
        ];
        // 贴右/下缘翻转（T6-I2），几何与渲染/命中测试同源；菜单打开即清除
        // 链接悬停状态栏（T6-I7）。
        let (menu_x, menu_y) = self.flipped_menu_origin(
            (bx + bw - layout::CONTEXT_MENU_WIDTH * s) as f64,
            (by + bh + 4.0 * s) as f64,
            &items,
        );
        self.set_hovered_link_url(None);

        self.context_menu = ContextMenuState {
            visible: true,
            context_type: ContextType::Page,
            items,
            hovered_index: None,
            hovered_segment: None,
            open_sub_menu: None,
            sub_menu_hovered: None,
            x: menu_x,
            y: menu_y,
            source_tab_id: self.shell.active_tab_id(),
            page_doc_x: 0.0,
            page_doc_y: 0.0,
            bookmark_url: None,
            bookmark_title: None,
            image_url: None,
            link_url: None,
            link_text: None,
        };
        self.context_menu_suppress_left_up = true;
        // T28-P37 S2：渐入时钟在打开点起表——打开→首帧的调度/光栅延迟不计入 150ms 窗口。
        self.menu_fade_begin();
        self.needs_redraw = true;
    }

    fn show_site_permissions_menu(&mut self) {
        let s = self.scale_factor;
        let (slot_x, slot_y, slot_w, slot_h) = self.address_bar_trailing_slot_rect(1);
        let language = UiLanguage::detect_from_env();

        // 取当前标签页 URL → Origin，查询真实权限状态。
        let current_url: Option<String> = self.shell.active_tab().and_then(|t| t.url()).map(|u| u.to_string());
        let permissions: Vec<(
            zero_security::permission::PermissionName,
            zero_security::permission::PermissionState,
        )> = if let Some(url_str) = current_url.as_deref() {
            match zero_security::origin::Origin::parse(url_str) {
                Ok(origin) => self.permissions.get_all_for_origin(&origin),
                Err(_) => Vec::new(),
            }
        } else {
            Vec::new()
        };

        let items: Vec<MenuItem> = if permissions.is_empty() {
            vec![MenuItem::action_disabled(
                "no_permissions",
                match language {
                    UiLanguage::ZhCn => "此站点尚未请求任何权限",
                    UiLanguage::EnUs => "This site has not requested any permissions",
                },
            )]
        } else {
            permissions
                .iter()
                .map(|(name, state)| {
                    let label = permission_label(name, language);
                    let state_str = match (state, language) {
                        (zero_security::permission::PermissionState::Granted, UiLanguage::ZhCn) => "已允许",
                        (zero_security::permission::PermissionState::Granted, UiLanguage::EnUs) => "Allowed",
                        (zero_security::permission::PermissionState::Denied, UiLanguage::ZhCn) => "已阻止",
                        (zero_security::permission::PermissionState::Denied, UiLanguage::EnUs) => "Blocked",
                        (zero_security::permission::PermissionState::Prompt, UiLanguage::ZhCn) => "每次询问",
                        (zero_security::permission::PermissionState::Prompt, UiLanguage::EnUs) => "Ask",
                    };
                    MenuItem::action_disabled("permission_entry", &format!("{label}：{state_str}"))
                })
                .collect()
        };

        // 贴右/下缘翻转（T6-I2），几何与渲染/命中测试同源。
        let (menu_x, menu_y) = self.flipped_menu_origin(
            (slot_x + slot_w - layout::CONTEXT_MENU_WIDTH * s) as f64,
            (slot_y + slot_h + 4.0 * s) as f64,
            &items,
        );
        self.context_menu = ContextMenuState {
            visible: true,
            context_type: ContextType::Page,
            items,
            hovered_index: None,
            hovered_segment: None,
            open_sub_menu: None,
            sub_menu_hovered: None,
            x: menu_x,
            y: menu_y,
            source_tab_id: self.shell.active_tab_id(),
            page_doc_x: 0.0,
            page_doc_y: 0.0,
            bookmark_url: None,
            bookmark_title: None,
            image_url: None,
            link_url: None,
            link_text: None,
        };
        self.context_menu_suppress_left_up = true;
        // T28-P37 S2：渐入时钟在打开点起表——打开→首帧的调度/光栅延迟不计入 150ms 窗口。
        self.menu_fade_begin();
        self.needs_redraw = true;
    }

    fn address_bar_leading_slot_hit_test(&self, x_f: f32, y_f: f32) -> bool {
        let (slot_x, slot_y, slot_w, slot_h) = self.address_bar_leading_slot_rect();
        x_f >= slot_x && x_f < slot_x + slot_w && y_f >= slot_y && y_f < slot_y + slot_h
    }

    /// 前导 shield/lock 图标的站点信息面板（Chrome 行为基础版）：
    /// 协议/连接类型 + 是否书签 + Cookie 开关状态。均为展示项（action_disabled），
    /// 权限列表走尾随 shield 的 `show_site_permissions_menu`。
    fn show_site_info_menu(&mut self) {
        let s = self.scale_factor;
        let (slot_x, slot_y, _slot_w, slot_h) = self.address_bar_leading_slot_rect();
        let language = UiLanguage::detect_from_env();
        let page_kind = Self::address_bar_page_kind(self.shell.active_tab().and_then(|tab| tab.url()));
        let (protocol_label, bookmark_label, cookie_label) = match language {
            UiLanguage::ZhCn => (
                match page_kind {
                    AddressBarPageKind::Secure => "连接是安全的（HTTPS）",
                    AddressBarPageKind::Insecure => "不安全连接（HTTP）",
                    AddressBarPageKind::Local => "本地文件（file://）",
                    AddressBarPageKind::Internal | AddressBarPageKind::Unknown => "ZeroWeb 内部页面",
                },
                if self.shell.is_current_page_bookmarked() {
                    "已收藏此页"
                } else {
                    "未收藏此页"
                },
                if self.shell.settings().cookies_enabled {
                    "Cookie：已允许"
                } else {
                    "Cookie：已阻止"
                },
            ),
            UiLanguage::EnUs => (
                match page_kind {
                    AddressBarPageKind::Secure => "Connection is secure (HTTPS)",
                    AddressBarPageKind::Insecure => "Connection is not secure (HTTP)",
                    AddressBarPageKind::Local => "Local file (file://)",
                    AddressBarPageKind::Internal | AddressBarPageKind::Unknown => "ZeroWeb internal page",
                },
                if self.shell.is_current_page_bookmarked() {
                    "Bookmarked"
                } else {
                    "Not bookmarked"
                },
                if self.shell.settings().cookies_enabled {
                    "Cookies: allowed"
                } else {
                    "Cookies: blocked"
                },
            ),
        };
        let items = vec![
            MenuItem::action_disabled("site_info_protocol", protocol_label),
            MenuItem::action_disabled("site_info_bookmark", bookmark_label),
            MenuItem::action_disabled("site_info_cookies", cookie_label),
        ];

        // 贴左/下缘翻转（与 show_site_permissions_menu 同一几何策略）。
        let (menu_x, menu_y) = self.flipped_menu_origin(slot_x as f64, (slot_y + slot_h + 4.0 * s) as f64, &items);
        self.context_menu = ContextMenuState {
            visible: true,
            context_type: ContextType::Page,
            items,
            hovered_index: None,
            hovered_segment: None,
            open_sub_menu: None,
            sub_menu_hovered: None,
            x: menu_x,
            y: menu_y,
            source_tab_id: self.shell.active_tab_id(),
            page_doc_x: 0.0,
            page_doc_y: 0.0,
            bookmark_url: None,
            bookmark_title: None,
            image_url: None,
            link_url: None,
            link_text: None,
        };
        self.context_menu_suppress_left_up = true;
        // T28-P37 S2：渐入时钟在打开点起表——打开→首帧的调度/光栅延迟不计入 150ms 窗口。
        self.menu_fade_begin();
        self.needs_redraw = true;
    }

    fn tab_hit_test(&self, x_f: f32, y_f: f32) -> Option<TabId> {
        let s = self.scale_factor;
        if x_f >= self.sidebar_width_for(s) {
            return None;
        }
        // 侧栏行命中：y 区间匹配（tab_layout 存滚动后的屏幕 y/h，绘制与命中同源）。
        for &(id, row_y, row_h) in &self.tab_layout {
            if y_f >= row_y && y_f < row_y + row_h {
                return Some(id);
            }
        }
        None
    }

    fn show_tab_context_menu(&mut self, tab_id: TabId, x: f64, y: f64) {
        let language = UiLanguage::detect_from_env();
        let pinned = self.shell.tab(tab_id).is_some_and(|t| t.is_pinned());
        let muted = self.shell.tab(tab_id).is_some_and(|t| t.is_muted());
        // close_others：仅当多于 1 个标签时可用。
        // close_to_right：仅当目标标签右侧还有其他标签时可用。
        let tab_count = self.shell.tab_count();
        let can_close_others = tab_count > 1;
        // 收集所有 tab id，判断目标是否是最后一个。
        let all_ids: Vec<TabId> = self.shell.tabs().map(|t| t.id()).collect();
        let can_close_to_right = all_ids
            .iter()
            .position(|&id| id == tab_id)
            .is_some_and(|idx| idx + 1 < all_ids.len());
        let pin_label = if pinned {
            tab_menu_label(TabMenuLabel::Unpin, language)
        } else {
            tab_menu_label(TabMenuLabel::Pin, language)
        };
        let mute_label = if muted {
            tab_menu_label(TabMenuLabel::Unmute, language)
        } else {
            tab_menu_label(TabMenuLabel::Mute, language)
        };
        let items = vec![
            MenuItem::action("tab_reload", tab_menu_label(TabMenuLabel::Reload, language))
                .with_shortcut(format!("{}R", mod_prefix())),
            MenuItem::action("tab_pin", pin_label),
            MenuItem::action("tab_mute", mute_label),
            MenuItem::separator(),
            MenuItem::action("tab_duplicate", tab_menu_label(TabMenuLabel::Duplicate, language))
                .with_shortcut(format!("{}Shift+D", mod_prefix())),
            MenuItem::action(
                "tab_copy_url",
                match language {
                    UiLanguage::ZhCn => "复制标签 URL",
                    UiLanguage::EnUs => "Copy tab URL",
                },
            ),
            MenuItem::separator(),
            MenuItem::action("tab_close", tab_menu_label(TabMenuLabel::Close, language))
                .with_shortcut(format!("{}W", mod_prefix())),
            {
                let mut item =
                    MenuItem::action("tab_close_others", tab_menu_label(TabMenuLabel::CloseOthers, language));
                item.set_enabled(can_close_others);
                item
            },
            {
                let mut item = MenuItem::action(
                    "tab_close_to_right",
                    tab_menu_label(TabMenuLabel::CloseToRight, language),
                );
                item.set_enabled(can_close_to_right);
                item
            },
        ];
        // 贴右/下缘翻转（T6-I2），几何与渲染/命中测试同源。
        let (menu_x, menu_y) = self.flipped_menu_origin(x, y, &items);
        self.context_menu = ContextMenuState {
            visible: true,
            context_type: ContextType::Page,
            items,
            hovered_index: None,
            hovered_segment: None,
            open_sub_menu: None,
            sub_menu_hovered: None,
            x: menu_x,
            y: menu_y,
            source_tab_id: Some(tab_id),
            page_doc_x: 0.0,
            page_doc_y: 0.0,
            bookmark_url: None,
            bookmark_title: None,
            image_url: None,
            link_url: None,
            link_text: None,
        };
        // T28-P37 S2：渐入时钟在打开点起表——打开→首帧的调度/光栅延迟不计入 150ms 窗口。
        self.menu_fade_begin();
        self.needs_redraw = true;
    }

    fn address_bar_hit_test(&self, x_f: f32, y_f: f32) -> bool {
        let s = self.scale_factor;
        if y_f >= self.top_bar_height_for(s) {
            return false;
        }
        let (bar_x, _, bar_w, _) = self.address_bar_layout();
        x_f >= bar_x && x_f <= bar_x + bar_w
    }

    fn handle_address_bar_press(&mut self, x: f64, y: f64) {
        let s = self.scale_factor;
        let font_size = layout::CHROME_FONT_SIZE * s;
        let text_x = self.address_bar_text_origin_x();
        // T37：命中换算回全文坐标（+滚动偏移）——超宽文本滚动后点击/拖选定位仍准确。
        let rel_x = (x as f32 - text_x + self.address_bar_scroll_x).max(0.0);
        let measure = |t: &str| self.measure_ui_text_width(t, font_size);
        let idx = self.address_bar.x_to_cursor(rel_x, measure);
        // T37：点击定位/拖选同样重置光标闪烁相位（Chrome 同款）。
        self.address_bar_cursor_phase = Instant::now();
        let extend = self.shift_pressed;
        if let Some((last_t, last_x, last_y)) = self.address_bar_last_click
            && last_t.elapsed() < TAB_BAR_DOUBLE_CLICK_INTERVAL
            && (x - last_x).abs() < 5.0
            && (y - last_y).abs() < 5.0
        {
            self.address_bar.select_word_at(idx);
            self.address_bar_last_click = None;
            self.address_bar_focused = true;
            self.address_bar_drag = false;
            self.needs_redraw = true;
            return;
        }
        self.address_bar_last_click = Some((Instant::now(), x, y));
        // 未聚焦时单击：全选 URL（Chrome 行为）；已聚焦时定位光标（便于二次编辑）。
        if !self.address_bar_focused {
            self.address_bar.select_all();
        } else {
            self.address_bar.set_cursor(idx, extend);
            self.address_bar_drag = true;
        }
        self.address_bar_focused = true;
        self.autocomplete.clear();
        self.needs_redraw = true;
    }
}

/// 权限名称的本地化标签（用于站点权限菜单展示）。
fn permission_label(name: &zero_security::permission::PermissionName, language: UiLanguage) -> &'static str {
    use zero_security::permission::PermissionName::*;
    match (name, language) {
        (Camera, UiLanguage::ZhCn) => "摄像头",
        (Camera, UiLanguage::EnUs) => "Camera",
        (Microphone, UiLanguage::ZhCn) => "麦克风",
        (Microphone, UiLanguage::EnUs) => "Microphone",
        (Geolocation, UiLanguage::ZhCn) => "位置信息",
        (Geolocation, UiLanguage::EnUs) => "Location",
        (Notifications, UiLanguage::ZhCn) => "通知",
        (Notifications, UiLanguage::EnUs) => "Notifications",
        (ClipboardRead, UiLanguage::ZhCn) => "剪贴板读取",
        (ClipboardRead, UiLanguage::EnUs) => "Clipboard read",
        (ClipboardWrite, UiLanguage::ZhCn) => "剪贴板写入",
        (ClipboardWrite, UiLanguage::EnUs) => "Clipboard write",
        (Fullscreen, UiLanguage::ZhCn) => "全屏",
        (Fullscreen, UiLanguage::EnUs) => "Fullscreen",
        (PointerLock, UiLanguage::ZhCn) => "鼠标指针锁定",
        (PointerLock, UiLanguage::EnUs) => "Pointer lock",
        (ScreenCapture, UiLanguage::ZhCn) => "屏幕录制",
        (ScreenCapture, UiLanguage::EnUs) => "Screen capture",
        (BackgroundSync, UiLanguage::ZhCn) => "后台同步",
        (BackgroundSync, UiLanguage::EnUs) => "Background sync",
        (PersistentStorage, UiLanguage::ZhCn) => "持久化存储",
        (PersistentStorage, UiLanguage::EnUs) => "Persistent storage",
    }
}
