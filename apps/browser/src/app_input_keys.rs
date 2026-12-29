// 键盘输入处理（handle_key 及 find/address_bar/global/extract_typed_text 等键处理）。
// 从 app_input.rs 拆分以控制单文件体积，经 `include!` 文本包含进 app.rs 模块作用域，
// 与 app_render_geometry.rs / app_render_address.rs 同模式；方法保留在 `impl BrowserApp { }` 内。

impl BrowserApp {
    /// 处理键盘输入
    pub fn handle_key(&mut self, key: &str, pressed: bool, text: Option<&str>) {
        // 追踪修饰键状态
        match key {
            "Control" => {
                self.ctrl_pressed = pressed;
                return;
            }
            "Meta" | "MetaLeft" | "MetaRight" | "Super" | "SuperLeft" | "SuperRight" => {
                self.cmd_pressed = pressed;
                return;
            }
            "Shift" => {
                self.shift_pressed = pressed;
                return;
            }
            "Alt" | "AltLeft" | "AltRight" => {
                self.alt_pressed = pressed;
                return;
            }
            _ => {}
        }

        // Alt+Left/Right：浏览器后退/前进（不转发给页面，地址栏聚焦时也不拦截）
        // Alt+Home：导航到主页
        if self.alt_pressed && pressed {
            match key {
                "ArrowLeft" => {
                    self.go_back();
                    self.needs_redraw = true;
                    return;
                }
                "ArrowRight" => {
                    self.go_forward();
                    self.needs_redraw = true;
                    return;
                }
                "Home" => {
                    let home = self.shell.settings().home_url.clone();
                    self.navigate_from_ui(&home);
                    return;
                }
                _ => {}
            }
        }

        // F11 全局切换全屏（不依赖修饰键，地址栏聚焦时也生效，参考 Chrome）
        if key == "F11" && pressed {
            self.pending_window_chrome_action = Some(WindowChromeAction::ToggleFullscreen);
            return;
        }

        // F5 刷新，Ctrl+F5 强制刷新（绕过缓存）。
        if key == "F5" && pressed {
            if self.ctrl_pressed || self.cmd_pressed {
                self.refresh_page_bypass_cache();
            } else {
                self.refresh_page();
            }
            return;
        }

        // F3 查找下一个（复用上次查询）。Shift+F3 上一个。
        // 查找栏关闭时自动打开并用 last_find_query 查找。
        if key == "F3" && pressed {
            if !self.shell.find_state().is_active() && !self.last_find_query.is_empty() {
                self.find_input = self.last_find_query.clone();
                self.shell.find_start(&self.last_find_query.clone());
                self.refresh_find_matches();
            } else if self.shell.find_state().is_active() {
                if self.shift_pressed {
                    self.shell.find_previous();
                } else {
                    self.shell.find_next();
                }
                self.scroll_to_current_match();
            }
            self.needs_redraw = true;
            return;
        }

        // dnd-compat M3：Escape 取消页面拖放会话（HTML 规范取消步合成 dragleave +
        // dragend）。守卫与下方“停止加载”一致——菜单/查找栏/地址栏的更高优先级
        // Escape 语义先行；拖放会话存在时活动标签必不处于地址栏焦点（按下即失焦）。
        if key == "Escape"
            && pressed
            && !self.context_menu.visible
            && !self.shell.find_state().is_active()
            && !self.address_bar_focused
        {
            if let Some(tab_id) = self.shell.active_tab_id()
                && self.tabs.cancel_page_drag(tab_id)
            {
                self.needs_redraw = true;
                return;
            }
        }

        // pointerlock-compat M3 s4（§6.6）：Escape 释放页面指针锁（UA 手势释放，
        // spec 默认退出手势；非语料驱动，产品合理性纳入）。同款守卫——菜单/
        // 查找栏/地址栏更高优先级 Escape 语义先行；Exit 相位 → renderer
        // exitPointerLock 语义（§6.5 通道回环关宿主镜像）。
        if key == "Escape"
            && pressed
            && !self.context_menu.visible
            && !self.shell.find_state().is_active()
            && !self.address_bar_focused
        {
            if let Some(tab_id) = self.shell.active_tab_id()
                && self.tabs.page_pointer_lock_active(tab_id)
            {
                self.tabs.dispatch_pointer_lock_exit(tab_id);
                self.needs_redraw = true;
                return;
            }
        }

        // Escape 停止加载：仅当没有其他 Escape 上下文（菜单/查找栏/地址栏）打开，
        // 且当前活动标签正在加载时。优先级最低，放在各早返回之后。
        if key == "Escape"
            && pressed
            && !self.context_menu.visible
            && !self.shell.find_state().is_active()
            && !self.address_bar_focused
        {
            if let Some(tab) = self.shell.active_tab()
                && tab.is_loading()
            {
                self.stop_loading_page();
                return;
            }
        }

        if !self.address_bar_focused
            && !self.shell.find_state().is_active()
            && !self.context_menu.visible
            && self.is_modifier_pressed()
            && !self.alt_pressed
            && !self.shift_pressed
            && key.eq_ignore_ascii_case("a")
            && let Some(tab_id) = self.shell.active_tab_id()
            && !self.tabs.page_pointer_lock_active(tab_id)
        {
            let extend = self.page_selection.get(&tab_id).is_some_and(|selection| !selection.is_collapsed());
            self.tabs.dispatch_select_all_shortcut(tab_id, pressed, self.ctrl_pressed, self.cmd_pressed, extend);
            return;
        }

        // 页面获得输入焦点时，非浏览器快捷键的编辑键也应继续传给页面。此前仅转发
        // 单字符，导致 Backspace、Tab 和 Enter 等表单默认行为永远不会到达渲染端。
        if !self.address_bar_focused
            && !self.shell.find_state().is_active()
            && !self.context_menu.visible
            && !self.ctrl_pressed
            && !self.cmd_pressed
        {
            if let Some(tab_id) = self.shell.active_tab_id() {
                let event = if pressed { "keydown" } else { "keyup" };
                // R3254-M9：滚动键的浏览器默认动作挂到 keydown 回执（页面 keydown handler
                // 的 preventDefault 可阻止滚动，与 Chrome 一致）；文本控件聚焦时由
                // `take_pending_actions` 的 focused_text_input 守卫过滤（Tab/JS focus 场景）。
                let scroll_action = if pressed {
                    self.scroll_delta_for_key(key).map(|delta| {
                        crate::tab_manager::PendingTabAction::ScrollViewport { delta }
                    })
                } else {
                    None
                };
                self.tabs.dispatch_key_event(tab_id, event, key, key, self.shift_pressed, scroll_action);
                if pressed && self.tabs.page_ime_rect(tab_id).is_some() {
                    return;
                }
            }
        }

        // 只处理按键按下事件
        if !pressed {
            return;
        }

        // 上下文菜单打开时，Escape 关闭菜单，其他按键忽略
        if self.context_menu.visible {
            match key {
                "Escape" => {
                    // 子菜单展开时优先收起子菜单，再次 Escape 才关闭整个菜单
                    if self.context_menu.open_sub_menu.is_some() {
                        self.context_menu.open_sub_menu = None;
                        self.context_menu.sub_menu_hovered = None;
                    } else {
                        self.context_menu.close();
                    }
                    self.needs_redraw = true;
                }
                k if key_matches(k, "Up") && self.context_menu.open_sub_menu.is_some() => {
                    // 子菜单内向上
                    let parent = self.context_menu.open_sub_menu.and_then(|i| self.context_menu.items.get(i));
                    if let Some(children) = parent.and_then(|p| p.children()) {
                        let len = children.len();
                        let start = self.context_menu.sub_menu_hovered.unwrap_or(len);
                        let mut next = start;
                        for step in 1..=len {
                            let candidate = (start + len - step) % len;
                            if children.get(candidate).is_some_and(|c| c.enabled() && !c.is_separator()) {
                                next = candidate;
                                break;
                            }
                        }
                        self.context_menu.sub_menu_hovered = Some(next);
                        self.needs_redraw = true;
                    }
                }
                k if key_matches(k, "Down") && self.context_menu.open_sub_menu.is_some() => {
                    // 子菜单内向下
                    let parent = self.context_menu.open_sub_menu.and_then(|i| self.context_menu.items.get(i));
                    if let Some(children) = parent.and_then(|p| p.children()) {
                        let len = children.len();
                        let start = self.context_menu.sub_menu_hovered.map(|i| i + 1).unwrap_or(0);
                        let mut next = self.context_menu.sub_menu_hovered.unwrap_or(0);
                        for step in 0..len {
                            let candidate = (start + step) % len;
                            if children.get(candidate).is_some_and(|c| c.enabled() && !c.is_separator()) {
                                next = candidate;
                                break;
                            }
                        }
                        self.context_menu.sub_menu_hovered = Some(next);
                        self.needs_redraw = true;
                    }
                }
                k if key_matches(k, "Up") && !self.context_menu.items.is_empty() => {
                    let len = self.context_menu.items.len();
                    let start = self.context_menu.hovered_index.unwrap_or(len);
                    let mut next = start;
                    for step in 1..=len {
                        let candidate = (start + len - step) % len;
                        if self.context_menu_menu_item_activatable(candidate) {
                            next = candidate;
                            break;
                        }
                    }
                    self.context_menu.hovered_index = Some(next);
                    self.context_menu.hovered_segment = None;
                    // 移动到 sub_menu 项时展开；移到普通项时收起
                    self.sync_open_sub_menu_with_hover();
                    self.needs_redraw = true;
                }
                k if key_matches(k, "Down") && !self.context_menu.items.is_empty() => {
                    let len = self.context_menu.items.len();
                    let start = self.context_menu.hovered_index.map(|i| i + 1).unwrap_or(0);
                    let mut next = self.context_menu.hovered_index.unwrap_or(0);
                    for step in 0..len {
                        let candidate = (start + step) % len;
                        if self.context_menu_menu_item_activatable(candidate) {
                            next = candidate;
                            break;
                        }
                    }
                    self.context_menu.hovered_index = Some(next);
                    self.context_menu.hovered_segment = None;
                    self.sync_open_sub_menu_with_hover();
                    self.needs_redraw = true;
                }
                k if key_matches(k, "Right") => {
                    // 在 sub_menu 父项上按右键：展开子菜单并选中第一个可激活子项
                    if let Some(idx) = self.context_menu.hovered_index
                        && let Some(item) = self.context_menu.items.get(idx)
                        && item.is_sub_menu()
                    {
                        self.context_menu.open_sub_menu = Some(idx);
                        self.context_menu.sub_menu_hovered = self
                            .context_menu
                            .items
                            .get(idx)
                            .and_then(|p| p.children())
                            .and_then(|chs| chs.iter().position(|c| c.enabled() && !c.is_separator()));
                        self.needs_redraw = true;
                    }
                }
                k if key_matches(k, "Left")
                    // 子菜单展开时按左键：收起，焦点回到父项
                    && self.context_menu.open_sub_menu.is_some() =>
                {
                    self.context_menu.open_sub_menu = None;
                    self.context_menu.sub_menu_hovered = None;
                    self.needs_redraw = true;
                }
                "Enter" => {
                    if self.context_menu.open_sub_menu.is_some() && self.context_menu.sub_menu_hovered.is_some() {
                        self.activate_sub_menu_item();
                    } else if let Some(idx) = self.context_menu.hovered_index
                        && let Some(item) = self.context_menu.items.get(idx)
                        && item.is_sub_menu()
                    {
                        // Enter 在 sub_menu 父项：展开
                        self.context_menu.open_sub_menu = Some(idx);
                        self.context_menu.sub_menu_hovered = item
                            .children()
                            .and_then(|chs| chs.iter().position(|c| c.enabled() && !c.is_separator()));
                        self.needs_redraw = true;
                    } else {
                        self.activate_context_menu_item();
                    }
                }
                _ => {}
            }
            return;
        }

        if self.shell.find_state().is_active() {
            self.handle_find_key(key, text);
        } else if self.address_bar_focused {
            self.handle_address_bar_key(key, text);
        } else {
            self.handle_global_key(key);
        }
    }

    fn handle_find_key(&mut self, key: &str, text: Option<&str>) {
        if self.is_modifier_pressed() && matches!(key, "+" | "=" | "-" | "0") {
            self.handle_global_key(key);
            return;
        }

        match key {
            "Enter" => {
                if self.find_input.is_empty() {
                    self.shell.find_close();
                    self.refresh_find_matches();
                } else if self.shell.find_state().total_matches() == 0 {
                    self.shell.find_start(&self.find_input.clone());
                    self.refresh_find_matches();
                } else if self.shift_pressed {
                    // Shift+Enter：上一个匹配（Chrome 行为；Enter/Shift+Enter 首次触发前
                    // 需 current≥1，find_set_matches 已保证首个匹配落地后 current=1）。
                    self.shell.find_previous();
                    self.scroll_to_current_match();
                } else {
                    self.shell.find_next();
                    self.scroll_to_current_match();
                }
                self.needs_redraw = true;
            }
            "Escape" => {
                self.shell.find_close();
                self.find_input.clear();
                self.refresh_find_matches();
                self.needs_redraw = true;
            }
            "Backspace" => {
                self.find_input.pop();
                if self.find_input.is_empty() {
                    self.shell.find_close();
                    self.refresh_find_matches();
                } else {
                    self.shell.find_start(&self.find_input);
                    self.last_find_query = self.find_input.clone();
                    self.refresh_find_matches();
                }
                self.needs_redraw = true;
            }
            _ => {
                if let Some(inserted) = Self::extract_typed_text(key, text) {
                    self.find_input.push_str(&inserted);
                    self.shell.find_start(&self.find_input);
                    self.last_find_query = self.find_input.clone();
                    self.refresh_find_matches();
                    self.needs_redraw = true;
                }
            }
        }
    }

    fn handle_address_bar_key(&mut self, key: &str, text: Option<&str>) {
        // T37：地址栏按键重置光标闪烁相位——编辑/移动光标后短暂常显再闪烁
        // （Chrome 同款；此前复用全局动画相位，输入后光标可能立即隐没）。
        self.address_bar_cursor_phase = Instant::now();
        // T53：地址栏键分发的共享路径——任一到达编辑处理的 keydown（含 Ctrl 组合键）
        // 都终结当前 IME 合成显示（Chrome 行为：硬件 keydown 结束 preedit），否则
        // preedit 文本叠加在全选/粘贴结果上持续残留。
        self.address_bar_ime_preedit.clear();
        let extend = self.shift_pressed;
        if self.is_modifier_pressed() {
            match key {
                "a" | "A" => {
                    self.address_bar.select_all();
                    self.needs_redraw = true;
                    return;
                }
                "c" | "C" => {
                    let _ = self.address_bar.copy_selection();
                    return;
                }
                "x" | "X" => {
                    if self.address_bar.cut_selection() {
                        self.update_autocomplete();
                        self.needs_redraw = true;
                    }
                    return;
                }
                "v" | "V" => {
                    if self.address_bar.paste_from_clipboard() {
                        self.update_autocomplete();
                        self.needs_redraw = true;
                    }
                    return;
                }
                // 文本编辑语义优先：Ctrl+Home/End 与纯 Home/End 同为光标移动
                // （Chrome 地址栏同款；页面无焦点，不透传为文档滚动）。
                k if key_matches(k, "Home") => {
                    self.address_bar.move_home(extend);
                    self.needs_redraw = true;
                    return;
                }
                k if key_matches(k, "End") => {
                    self.address_bar.move_end(extend);
                    self.needs_redraw = true;
                    return;
                }
                _ => {}
            }
            // 其余 Ctrl 组合键透传全局快捷键（Chrome 行为：地址栏聚焦不吞浏览器级
            // 快捷键，如 Ctrl+Shift+B / Ctrl+D / Ctrl+T / Ctrl+W / Ctrl+J / Ctrl+H /
            // Ctrl+R / Ctrl+1~9）。
            self.handle_global_key(key);
            return;
        }

        match key {
            "Enter" => {
                let url = self.address_bar.text().trim().to_string();
                if !url.is_empty() {
                    let nav_url = if let Some(idx) = self.autocomplete.highlight_index() {
                        self.autocomplete
                            .suggestions
                            .get(idx)
                            .map(|s| s.url().to_string())
                            .unwrap_or(url)
                    } else {
                        url
                    };
                    if self.alt_pressed {
                        // Alt+Enter：在后台新标签打开，当前标签不变（任务包 T46；
                        // 活跃标签未切走，地址栏恢复显示当前标签 URL）。入口归一化
                        // 与 navigate_to 同源（无 scheme 补全、相对路径解析）。
                        let nav_url = normalize_url(&resolve_path_relative_url(&nav_url, &self.shell), &self.shell);
                        self.new_tab_background(&nav_url);
                        self.update_address_bar_from_active_tab();
                    } else {
                        self.navigate_from_ui(&nav_url);
                    }
                }
                self.address_bar_focused = false;
                self.address_bar_ime_preedit.clear();
                self.autocomplete.clear();
            }
            "Escape" => {
                self.address_bar_focused = false;
                self.address_bar_ime_preedit.clear();
                self.autocomplete.clear();
                self.update_address_bar_from_active_tab();
            }
            "Backspace" => {
                self.address_bar.delete_backward();
                self.update_autocomplete();
                self.needs_redraw = true;
            }
            "Delete" => {
                self.address_bar.delete_forward();
                self.update_autocomplete();
                self.needs_redraw = true;
            }
            k if key_matches(k, "Left") => {
                self.address_bar.move_left(extend);
                self.needs_redraw = true;
            }
            k if key_matches(k, "Right") => {
                self.address_bar.move_right(extend);
                self.needs_redraw = true;
            }
            "Home" => {
                self.address_bar.move_home(extend);
                self.needs_redraw = true;
            }
            "End" => {
                self.address_bar.move_end(extend);
                self.needs_redraw = true;
            }
            k if key_matches(k, "Down") => {
                if !self.autocomplete.suggestions.is_empty() {
                    self.autocomplete.hovered_index = None;
                    let next = self
                        .autocomplete
                        .selected_index
                        .map(|i| (i + 1).min(self.autocomplete.suggestions.len() - 1))
                        .unwrap_or(0);
                    self.autocomplete.selected_index = Some(next);
                    self.sync_address_bar_to_selection();
                    self.needs_redraw = true;
                }
            }
            k if key_matches(k, "Up") => {
                if !self.autocomplete.suggestions.is_empty() {
                    self.autocomplete.hovered_index = None;
                    match self.autocomplete.selected_index {
                        Some(i) if i > 0 => {
                            self.autocomplete.selected_index = Some(i - 1);
                            self.sync_address_bar_to_selection();
                        }
                        // 回到原始输入：取消高亮并恢复导航前文本（Chrome 行为 b）。
                        Some(_) => {
                            self.autocomplete.selected_index = None;
                            if let Some(text) = self.autocomplete.pre_nav_text.take() {
                                self.address_bar.set_text(text);
                            }
                        }
                        None => {}
                    }
                    self.needs_redraw = true;
                }
            }
            "Tab" => {
                if let Some(sug) = self.autocomplete.suggestions.first() {
                    self.address_bar.set_text(sug.url().to_string());
                    self.autocomplete.clear();
                    self.needs_redraw = true;
                }
            }
            _ => {
                if let Some(inserted) = Self::extract_typed_text(key, text) {
                    self.address_bar.insert_str(&inserted);
                    self.update_autocomplete();
                    self.needs_redraw = true;
                }
            }
        }
    }

    fn extract_typed_text(key: &str, text: Option<&str>) -> Option<String> {
        if let Some(raw) = text.filter(|t| !t.is_empty()) {
            let sanitized: String = raw.chars().filter(|c| *c != '\n' && *c != '\r').collect();
            if !sanitized.is_empty() {
                return Some(sanitized);
            }
        }
        if key.len() == 1 {
            return Some(key.to_string());
        }
        None
    }

    fn handle_global_key(&mut self, key: &str) {
        // Ctrl 修饰键快捷键
        if self.is_modifier_pressed() {
            match key {
                "l" | "L" => {
                    self.address_bar_focused = true;
                    // T37：聚焦重置光标闪烁相位，光标立即可见。
                    self.address_bar_cursor_phase = Instant::now();
                    self.address_bar.select_all();
                    self.needs_redraw = true;
                }
                "c" | "C" => {
                    if self.address_bar_focused {
                        let _ = self.address_bar.copy_selection();
                    } else if self.copy_page_selection() {
                        self.needs_redraw = true;
                    }
                }
                "v" | "V" if self.address_bar_focused && self.address_bar.paste_from_clipboard() => {
                    self.update_autocomplete();
                    self.needs_redraw = true;
                }
                "x" | "X" if self.address_bar_focused && self.address_bar.cut_selection() => {
                    self.update_autocomplete();
                    self.needs_redraw = true;
                }
                "a" | "A" if self.address_bar_focused => {
                    self.address_bar.select_all();
                    self.needs_redraw = true;
                }
                "t" | "T" if self.shift_pressed => {
                    // Ctrl+Shift+T：恢复最近关闭的标签（app 侧补齐 renderer 装载）。
                    self.reopen_last_closed_tab();
                }
                "n" | "N" if self.shift_pressed => {
                    // Ctrl+Shift+N：新建无痕标签页，聚焦地址栏。
                    self.new_blank_tab_focused(true);
                }
                "t" | "T" => {
                    // Ctrl+T：新建标签页，聚焦地址栏。
                    self.new_blank_tab_focused(false);
                }
                "w" | "W" if self.shift_pressed => {
                    // Ctrl+Shift+W：关闭整个窗口。
                    self.pending_window_chrome_action = Some(WindowChromeAction::Close);
                }
                "w" | "W" => {
                    self.close_active_tab();
                }
                // Ctrl+1~8 切换到对应索引标签，Ctrl+9 切换到最后标签。
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" => {
                    if let Ok(idx) = key.parse::<usize>() {
                        if self.shell.switch_to_index(idx.saturating_sub(1)) {
                            self.tabs.on_active_tab_changed(self.shell.active_tab_id());
                            self.update_address_bar_from_active_tab();
                            self.needs_redraw = true;
                        }
                    }
                }
                "9" if self.shell.switch_to_last() => {
                    self.tabs.on_active_tab_changed(self.shell.active_tab_id());
                    self.update_address_bar_from_active_tab();
                    self.needs_redraw = true;
                }
                "r" | "R" if self.shift_pressed => {
                    // Ctrl+Shift+R：强制刷新（绕过 HTTP 缓存）。
                    self.refresh_page_bypass_cache();
                }
                "r" | "R" => {
                    self.refresh_page();
                }
                "p" | "P" => {
                    // Ctrl+P：切换打印预览（@media print 重渲染；DC-12 / R1993）。
                    self.toggle_print_preview();
                }
                "f" | "F" => {
                    // Ctrl+F：切换查找栏。已打开则关闭，未打开则打开（空查询激活）。
                    if self.shell.find_state().is_active() {
                        self.find_input.clear();
                        self.shell.find_close();
                    } else {
                        self.find_input.clear();
                        self.shell.find_start("");
                    }
                    self.needs_redraw = true;
                }
                "g" | "G" => {
                    // Ctrl+G：查找下一个（查找栏打开时）。Shift+Ctrl+G 上一个。
                    let find_active = self.shell.find_state().is_active();
                    if find_active && self.shift_pressed {
                        self.shell.find_previous();
                        self.scroll_to_current_match();
                        self.needs_redraw = true;
                    } else if find_active {
                        self.shell.find_next();
                        self.scroll_to_current_match();
                        self.needs_redraw = true;
                    }
                }
                "d" | "D" => {
                    // Chrome 行为：同一页面重复 Ctrl+D 在收藏/取消收藏间切换；
                    // 地址栏星形图标经 is_current_page_bookmarked 同步实心/空心。
                    let was_visible = self.bookmarks_bar_visible();
                    self.shell.toggle_current_bookmark();
                    if self.bookmarks_bar_visible() != was_visible {
                        self.sync_webview_viewport();
                    }
                    self.needs_redraw = true;
                }
                "b" | "B" if self.shift_pressed => {
                    // Ctrl+Shift+B：切换书签栏。与主菜单"切换书签栏"项同一动作
                    // （T7-I10：菜单宣传的快捷键此前未接线）。
                    self.toggle_bookmarks_bar();
                }
                "+" | "=" => {
                    self.shell.zoom_in();
                    self.show_zoom_indicator();
                    self.apply_page_zoom_change();
                }
                "-" => {
                    self.shell.zoom_out();
                    self.show_zoom_indicator();
                    self.apply_page_zoom_change();
                }
                "0" => {
                    self.shell.zoom_reset();
                    self.show_zoom_indicator();
                    self.apply_page_zoom_change();
                }
                "," => {
                    // Ctrl+, 打开设置页面
                    self.open_settings_page();
                }
                "/" => {
                    // Ctrl+/ 打开键盘快捷键帮助页（zero://shortcuts）。
                    self.open_shortcuts_page();
                }
                "h" | "H" => {
                    self.open_history_page();
                }
                "j" | "J" => {
                    self.open_downloads_page();
                }
                k if key_matches(k, "Tab") => {
                    self.cycle_active_tab(self.shift_pressed);
                }
                k if key_matches(k, "PageDown") => {
                    self.cycle_active_tab(false);
                }
                k if key_matches(k, "PageUp") => {
                    self.cycle_active_tab(true);
                }
                // R3254-KP3（keyboard-page-scrolling goal M2 切片 1，2026-09-07）：
                // Ctrl+Home/End 修饰变体 = 文档顶/底滚动（Chromium 语义——keydown 派发到
                // 页面可 preventDefault，未取消则回执滚动）。与纯 Home/End（无修饰快捷键
                // 路径，立即滚动）的差异：Ctrl 变体经 keydown 回执通道——页面可消费/阻断。
                k if key_matches(k, "Home") => {
                    self.dispatch_ctrl_scroll_key(key, false);
                }
                k if key_matches(k, "End") => {
                    self.dispatch_ctrl_scroll_key(key, true);
                }
                _ => {}
            }
            return;
        }

        // R3254-M9：键盘页面滚动已改为「keydown 回执驱动」——滚动键的 delta 在
        // keydown 派发时注册为 `PendingTabAction::ScrollViewport`，页面 preventDefault
        // 则回执 default_allowed=false、不滚；焦点在文本控件时由 focused_text_input 守卫过滤。
        // 因此这里不再有滚动块（原 Space/PageDown/Arrow 立即滚动逻辑已删除）。

        // 无修饰键的全局快捷键（保留兼容无 Ctrl 的单键模式）
        match key {
            "l" => {
                self.address_bar_focused = true;
                // T37：聚焦重置光标闪烁相位，光标立即可见。
                self.address_bar_cursor_phase = Instant::now();
                self.needs_redraw = true;
            }
            "t" => {
                self.new_blank_tab_focused(false);
            }
            "w" => {
                self.close_active_tab();
            }
            "r" => {
                self.refresh_page();
            }
            k if key_matches(k, "Left") => {
                self.go_back();
            }
            k if key_matches(k, "Right") => {
                self.go_forward();
            }
            "Home" => {
                // 纯 Home 键滚动到页面顶部（Chrome/标准行为）。
                self.scroll_active_page_to_top();
            }
            "End" => {
                self.scroll_active_page_to_bottom();
            }
            "f" => {
                self.find_input.clear();
                self.shell.find_close();
                self.needs_redraw = true;
            }
            "+" | "=" => {
                self.shell.zoom_in();
                self.show_zoom_indicator();
                self.apply_page_zoom_change();
            }
            "-" => {
                self.shell.zoom_out();
                self.show_zoom_indicator();
                self.apply_page_zoom_change();
            }
            "0" => {
                self.shell.zoom_reset();
                self.show_zoom_indicator();
                self.apply_page_zoom_change();
            }
            "n" => {
                self.shell.find_next();
                self.scroll_to_current_match();
                self.find_input = self.shell.find_state().query().to_string();
                self.needs_redraw = true;
            }
            _ => {}
        }
    }
}
