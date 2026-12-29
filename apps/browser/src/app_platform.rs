// 平台相关独立函数（从 app.rs 通过 include! 引入）
//
// 此文件在编译时被 app.rs include，共享同一个模块作用域。

// ── BrowserApp GPU/CPU 渲染 impl ──────────────────────────────────

impl BrowserApp {
    /// 注入 GPU 崩溃守卫（main 在渲染模式决策后调用；测试构造不注入，守卫整体旁路）。
    pub fn set_gpu_crash_guard(&mut self, guard: crate::gpu_crash_guard::GpuCrashGuard) {
        self.gpu_crash_guard = Some(guard);
    }

    /// Browser 场景在 `build_scene` 和 WebView 拼装阶段已转换为物理像素。
    /// GPU 光栅化不得再次应用窗口 DPI，否则高分屏会产生二次缩放。
    pub(crate) fn browser_scene_gpu_scale_factor() -> f32 {
        1.0
    }

    /// Wayland 上是否强制使用 CPU softbuffer present（规避 wgpu swapchain 与 winit CSD 冲突）
    pub fn wayland_forces_cpu_present(&self) -> bool {
        is_wayland() && matches!(self.render_mode, RenderMode::Gpu | RenderMode::Auto)
    }

    /// 初始化 GPU 渲染器（Wayland 上跳过 wgpu 窗口 surface，改走 CPU present）
    pub fn init_gpu(&mut self, window: &std::sync::Arc<winit::window::Window>) {
        // R3254-G5：缓存窗口引用——设备丢失后 render_frame 据此重建 renderer。
        self.gpu_window = Some(std::sync::Arc::clone(window));
        if matches!(self.render_mode, RenderMode::Cpu) || self.wayland_forces_cpu_present() {
            if self.wayland_forces_cpu_present() {
                tracing::warn!(
                    "Wayland: wgpu window surface disabled (focus-switch crash); using CPU softbuffer present"
                );
            }
            return;
        }

        // GPU 崩溃守卫（#342 后续防护）：初始化前落 attempting 标记。缺陷驱动在
        // 枚举/设备创建阶段段错误击穿进程时，Err 降级路径执行不到，残留标记由
        // 下次启动的 startup_adjust 读到并强制 CPU（详见 gpu_crash_guard 模块文档）。
        if let Some(guard) = self.gpu_crash_guard.as_mut() {
            guard.note_gpu_attempt();
        }
        match GpuRenderer::new_for_window(std::sync::Arc::clone(window)) {
            Ok(renderer) => {
                tracing::info!("GPU renderer initialized (format: {:?})", renderer.surface_format());
                if let Some(guard) = self.gpu_crash_guard.as_mut() {
                    guard.note_gpu_init_ok();
                }
                self.gpu_renderer = Some(renderer);
                self.surface_configured = false;
                self.needs_redraw = true;
            }
            Err(e) => {
                // 优雅失败（Err 可捕获）不算崩溃：清掉预记标记，降级行为与既往一致。
                if let Some(guard) = self.gpu_crash_guard.as_mut() {
                    guard.note_gpu_init_err();
                }
                if matches!(self.render_mode, RenderMode::Gpu) {
                    tracing::error!("GPU renderer init failed: {e}");
                } else {
                    tracing::warn!("GPU renderer init failed: {e}; using CPU renderer");
                }
            }
        }
    }

    /// R3254-G5：设备丢失后重建窗口 GPU renderer（下帧 render_frame 调用）。
    fn recreate_gpu_renderer(&mut self) {
        let Some(window) = self.gpu_window.as_ref() else {
            return;
        };
        match GpuRenderer::new_for_window(std::sync::Arc::clone(window)) {
            Ok(renderer) => {
                tracing::info!("GPU renderer recreated after device loss (format: {:?})", renderer.surface_format());
                self.gpu_renderer = Some(renderer);
                self.surface_configured = false;
                self.needs_redraw = true;
            }
            Err(e) => {
                tracing::warn!("GPU renderer recreate failed: {e}; staying on CPU fallback");
            }
        }
    }

    /// 窗口失焦：Wayland 上销毁 GPU 渲染器，避免 swapchain 在失焦后 commit；
    /// 同时复位输入瞬态——失焦期间按住的修饰键其 KeyRelease 会派发给其他窗口，
    /// 永远不会到达本窗口，不复位则切回后普通按键被误当组合键（T53 释放态残留）；
    /// IME 合成态同理清空，防止 preedit 跨失焦残留绘制。
    pub fn on_window_unfocused(&mut self) {
        self.ctrl_pressed = false;
        self.cmd_pressed = false;
        self.shift_pressed = false;
        self.alt_pressed = false;
        self.address_bar_ime_preedit.clear();
        if is_wayland() {
            if self.gpu_renderer.is_some() {
                tracing::debug!("Wayland unfocus: releasing GPU renderer");
                self.gpu_renderer = None;
                self.surface_configured = false;
            }
        } else {
            self.suspend_gpu_present();
        }
        // Keep the active control and its draft so typing can continue after switching back.
        self.window_focused = false;
        self.needs_redraw = false;
        self.gpu_surface_stale = true;
    }

    /// 初始化 CPU 软件渲染 surface
    pub fn init_cpu_surface(
        &mut self,
        window: &std::sync::Arc<winit::window::Window>,
        cpu_surface: &mut Option<
            softbuffer::Surface<std::sync::Arc<winit::window::Window>, std::sync::Arc<winit::window::Window>>,
        >,
    ) {
        if cpu_surface.is_some() {
            return;
        }

        match softbuffer::Context::new(std::sync::Arc::clone(window))
            .and_then(|context| softbuffer::Surface::new(&context, std::sync::Arc::clone(window)))
        {
            Ok(surface) => {
                tracing::info!("CPU renderer initialized");
                *cpu_surface = Some(surface);
                self.surface_configured = false;
                self.needs_redraw = true;
            }
            Err(err) => {
                tracing::error!("CPU renderer init failed: {err}");
            }
        }
    }

    /// 同步 IME 状态（Wayland 失焦时必须关闭，否则 subsurface commit 会导致 compositor 断开）
    pub fn sync_ime_state(&self, window: &winit::window::Window) {
        use winit::dpi::{LogicalPosition, LogicalSize};

        // ZeroUI winit adapter 的 CJK 前提：未调用 set_ime_allowed(true) 时平台不会产生
        // WindowEvent::Ime。页面 renderer 自行决定非文本焦点是否消费事件。
        let needs_ime = needs_ime_enabled(
            self.window_focused,
            self.address_bar_focused,
            self.shell.find_state().is_active(),
            self.shell.active_tab_id().is_some(),
        );
        window.set_ime_allowed(needs_ime);

        if !needs_ime {
            return;
        }

        if self.address_bar_focused {
            // T37：候选窗跟随地址栏文本光标（此前固定 pill 左上角 480 逻辑宽区域，
            // 光标在文本中后段时与合成窗口脱节）。
            let s = self.scale_factor;
            let (_, bar_y, _, bar_h) = self.address_bar_layout();
            let text_x = self.address_bar_text_origin_x();
            let font_size = layout::CHROME_FONT_SIZE * s;
            let before = Self::chars_slice(self.address_bar.text(), 0, self.address_bar.cursor());
            let cursor_px = text_x + self.measure_ui_text_width(before, font_size) - self.address_bar_scroll_x;
            window.set_ime_cursor_area(
                LogicalPosition::new(cursor_px / s, bar_y / s),
                LogicalSize::new(2.0 * s, bar_h / s),
            );
        } else if self.shell.find_state().is_active() {
            let (bar_x, bar_y, bar_w, bar_h) =
                self.find_bar_rect_for(self.physical_size.0, self.physical_size.1);
            let s = self.scale_factor;
            window.set_ime_cursor_area(
                LogicalPosition::new(bar_x / s, bar_y / s),
                LogicalSize::new(bar_w / s, bar_h / s),
            );
        } else {
            // 页面 caret 精确矩形将在 renderer focus 回执接入；在此之前至少把候选窗约束在页面区，
            // 避免沿用地址栏的陈旧位置。
            let tab_id = self.shell.active_tab_id().expect("page IME requires an active tab");
            let scroll = self.tab_scroll_state(tab_id);
            let (content_x, content_y, _, _) = self.page_content_rect();
            let s = self.scale_factor;
            let (x, y, width, height) = self.tabs.page_ime_rect(tab_id).unwrap_or((0.0, 0.0, 1.0, 20.0));
            window.set_ime_cursor_area(
                LogicalPosition::new(content_x / s + x - scroll.x / s, content_y / s + y - scroll.y / s),
                LogicalSize::new(width, height),
            );
        }
    }

    /// 失焦时暂停 GPU swapchain present（非 Wayland，Wayland 直接销毁 renderer）
    pub fn suspend_gpu_present(&mut self) {
        if is_wayland() {
            return;
        }
        if let Some(gpu) = self.gpu_renderer_as_mut() {
            gpu.suspend_present();
        }
    }

    /// 获焦后恢复 GPU swapchain present（非 Wayland）
    pub fn resume_gpu_present(&mut self) {
        if is_wayland() {
            return;
        }
        if let Some(gpu) = self.gpu_renderer_as_mut() {
            gpu.resume_present();
        }
    }

    /// compositor 尚不能直接提交 browser 的 GPU swapchain；有本地 GPU 时必须继续 present。
    ///
    /// present 像素未就绪（首帧/尺寸变化后的 present 往返完成前）时不得跳过本地
    /// 合成——否则窗口在拿到 compositor present 帧之前整帧空白。
    pub(crate) fn should_skip_local_composite_for_owned_present(
        owned_present: bool,
        present_enabled: bool,
        compositor_healthy: bool,
        local_gpu_present_available: bool,
        present_pixels_available: bool,
    ) -> bool {
        owned_present
            && present_enabled
            && compositor_healthy
            && !local_gpu_present_available
            && present_pixels_available
    }

    fn page_needs_local_overlay(&self) -> bool {
        self.shell.find_state().is_active()
            || self.shell.active_tab_id().is_some_and(|tab_id| {
                self.page_selection.get(&tab_id).is_some_and(|selection| !selection.is_collapsed())
            })
    }

    fn skip_local_composite_for_owned_present(&self, width: u32, height: u32) -> bool {
        // The compositor's whole-window frame clears the page area of its UI bitmap.
        if self.page_needs_local_overlay() {
            return false;
        }
        let active_tab = self.shell.active_tab_id();
        if let Some(tab_id) = active_tab {
            let scroll = self.tab_scroll_state(tab_id);
            // Owned-present 没有滚动世代：即使页面 compositor 已重绘，也不能让
            // 旧的整窗 present 覆盖当前滚动视口。滚动期间回到页面 compositor 帧
            // + Browser UI 的本地合成，直至 present 协议携带可验证的 scroll 序号。
            if scroll.x != 0.0 || scroll.y != 0.0 {
                return false;
            }
        }
        let present_ready = active_tab
            .and_then(|tab_id| self.tabs.compositor_present(tab_id))
            .is_some_and(|present| present.width == width && present.height == height);
        Self::should_skip_local_composite_for_owned_present(
            crate::compositor_client::owned_present_enabled(),
            crate::compositor_client::present_enabled(),
            self.compositor_status() == crate::compositor_client::CompositorStatus::Healthy,
            self.gpu_renderer.is_some(),
            present_ready,
        )
    }

    /// dma-buf 页面纹理的目标位置（物理像素）。
    ///
    /// 与 fills/glyphs 层及 extra 层同源：compositor 位图以文档原点光栅化，
    /// 目标 = 内容区原点 - 滚动偏移。`scroll_transform_enabled` 时 compositor
    /// 已把滚动烘焙进位图像素（回读 scroll 为 0），无需再偏移；滚动非零时
    /// 位图仅覆盖未滚动视口（平移超出一帧高度即空白），返回 `None` 表示
    /// 不应绘制导入位图（页面内容由 last_render 全文档图元平移路径绘制）。
    fn compositor_import_dst(
        content_x: f32,
        content_y: f32,
        scroll: TabScrollState,
        scroll_transform_enabled: bool,
    ) -> Option<(f32, f32)> {
        let scroll = if scroll_transform_enabled {
            TabScrollState::default()
        } else {
            scroll
        };
        if scroll.x != 0.0 || scroll.y != 0.0 {
            return None;
        }
        Some((content_x - scroll.x, content_y - scroll.y))
    }

    /// Linux：将 tab 上 pending dma-buf 导入 GPU 纹理。
    #[cfg(target_os = "linux")]
    fn apply_compositor_dmabuf_import(&mut self, width: u32, height: u32) {
        use zero_render_foundation::gpu::{ExportedGpuFrame, try_import_linear_dmabuf};

        let Some(tab_id) = self.shell.active_tab_id() else {
            return;
        };
        let Some(dmabuf) = self.tabs.snapshot_mut(tab_id).and_then(|s| s.take_compositor_dmabuf()) else {
            return;
        };
        // 显示偏移与 fills/glyphs 层（render_page_content）及 extra 层
        // （get_webview_extra_primitives）同源：compositor 位图以文档原点
        // 光栅化，目标位置 = 内容区原点 - 滚动偏移。
        let (content_x, content_y, _, _) = self.page_content_rect_for(width, height);
        let scroll = self.tab_scroll_state(tab_id);
        let Some(gpu) = self.gpu_renderer_as_mut() else {
            return;
        };
        let Some((dst_x, dst_y)) = Self::compositor_import_dst(
            content_x,
            content_y,
            scroll,
            crate::compositor_client::scroll_transform_enabled(),
        ) else {
            // 滚动非零：位图仅覆盖未滚动视口（平移超出一帧高度即空白），
            // 页面内容由 last_render 全文档图元平移路径绘制（同 extra 层
            // page_scrolled 回退）——清除过期导入位图，避免「固定首屏 +
            // 滚动内容」双图层叠加。
            gpu.clear_compositor_import();
            return;
        };
        let export = ExportedGpuFrame {
            fd: dmabuf.fd,
            width: dmabuf.width,
            height: dmabuf.height,
            stride: dmabuf.stride,
            drm_fourcc: dmabuf.drm_fourcc,
            drm_modifier: dmabuf.drm_modifier,
            sync_fd: None,
        };
        match try_import_linear_dmabuf(gpu.device(), gpu.queue(), &export) {
            Ok(texture) => {
                gpu.set_compositor_import(texture, dmabuf.width, dmabuf.height, dst_x, dst_y);
            }
            Err(error) => {
                tracing::warn!("compositor dma-buf 导入失败，回退 RGBA: {error}");
                gpu.clear_compositor_import();
            }
        }
    }

    #[cfg(not(target_os = "linux"))]
    fn apply_compositor_dmabuf_import(&mut self, _width: u32, _height: u32) {}

    /// GPU 渲染一帧（使用全量 13 种图元管线）
    pub fn render_frame(&mut self, width: u32, height: u32, present: bool) {
        if !present || !self.window_focused {
            return;
        }
        if !self.sync_page_fonts() { return; }
        self.presented_frames = self.presented_frames.saturating_add(1);
        // R3254-M4：标签切换时清 GPU 图片纹理缓存（旧标签纹理滞留会累积显存）。
        let active_tab = self.shell.active_tab_id();
        if active_tab != self.last_rendered_tab
            && let Some(renderer) = self.gpu_renderer.as_mut()
        {
            renderer.clear_image_texture_cache();
        }
        self.last_rendered_tab = active_tab;
        if self.skip_local_composite_for_owned_present(width, height) {
            self.forward_compositor_chrome_ui(width, height);
            self.maybe_request_compositor_present(width, height);
            return;
        }
        self.apply_compositor_dmabuf_import(width, height);
        let mut gpu = self.gpu_renderer.take();
        // R3254-G5：窗口模式主路径的设备丢失恢复——wgpu 设备丢失（真实）后丢弃
        // renderer 并重建（此前无检测：死设备上提交被静默吞掉，画面永久冻结）。
        // 纹理等 GPU 资源随 renderer drop 释放，缓存自然清空。
        if gpu.as_ref().is_some_and(|r| r.is_device_lost()) {
            tracing::warn!("browser: GPU 设备丢失，丢弃 renderer 并重建");
            self.recreate_gpu_renderer();
            gpu = self.gpu_renderer.take();
        }
        if let Some(ref mut renderer) = gpu {
            if renderer.is_present_suspended() {
                self.gpu_renderer = gpu;
                return;
            }
            let (fills, glyphs, overlay_fills, overlay_glyphs, chrome_shadows, overlay_rounded_rects) = self.build_scene(width, height);

            // 获取页面图元（compositor 位图或带 draw_order 的文档回退图元）
            let page_primitives = self.get_webview_extra_primitives();
            // chrome 静态层在前，页面按原 CSS 绘制顺序合并
            let scene_primitives = compose_scene_primitives(fills, chrome_shadows, page_primitives);

            // 取活跃标签页 webview 的 ImageCache，供渲染器绘制 <img> 图元
            // （goal doc DC-13 P1「图片子资源/ImageCache 未贯通」最后消费 hop）
            // self.shell / self.webviews / self.font_loader / self.glyph_cache 为不相交字段借用
            let image_cache: Option<&mut ImageCache> = match self.shell.active_tab_id() {
                Some(id) => self.tabs.image_cache_mut(id),
                None => None,
            };

            // 使用全量 GPU 渲染管线
            if !renderer.render_full_scene_gpu(
                &scene_primitives,
                &self.font_loader,
                &mut self.glyph_cache,
                image_cache,
                &glyphs,
                &overlay_fills,
                &overlay_glyphs,
                &overlay_rounded_rects,
                Self::browser_scene_gpu_scale_factor(),
            ) {
                // P0-1：GPU 不支持本帧特性（clips/blend_modes/半透明/带模糊阴影/
                // 窗口模式滤镜变换）→ CPU 整帧渲染后上传 blit（慢但对，避免静默画错）。
                // 基线：docs/learnings/bugs/2026-08/2026-08-12-cpu-gpu-path-divergence.md
                let fb = self.render_scene_cpu(
                    width,
                    height,
                    &scene_primitives,
                    &glyphs,
                    &overlay_fills,
                    &overlay_glyphs,
                    &overlay_rounded_rects,
                );
                let texture = renderer.upload_frame(fb.width, fb.height, &fb.data);
                renderer.set_compositor_import(texture, fb.width, fb.height, 0.0, 0.0);
                let empty = zero_render_foundation::primitive::RenderPrimitives::default();
                renderer.render_full_scene_gpu(
                    &empty,
                    &self.font_loader,
                    &mut self.glyph_cache,
                    None,
                    &[],
                    &[],
                    &[],
                    &[],
                    1.0,
                );
                renderer.clear_compositor_import();
            }
            // R3254-M5：GPU 光栅化路径同样每帧回收零引用图片（此前 GPU 路径从不 gc，
            // ImageCache 的 2048 条目/256MB 上限形同虚设）。
            if let Some(id) = active_tab
                && let Some(cache) = self.tabs.image_cache_mut(id)
            {
                cache.gc();
            }
        }
        self.gpu_renderer = gpu;
    }

    /// CPU 软件渲染一帧（`present` 为 false 时跳过）
    pub fn render_cpu(
        &mut self,
        width: u32,
        height: u32,
        cpu_surface: &mut Option<
            softbuffer::Surface<std::sync::Arc<winit::window::Window>, std::sync::Arc<winit::window::Window>>,
        >,
        present: bool,
    ) -> Option<zero_render_foundation::surface::FrameBuffer> {
        if !present {
            return None;
        }
        if !self.sync_page_fonts() { return None; }
        self.presented_frames = self.presented_frames.saturating_add(1);

        if let Some(fb) = self.try_blit_compositor_present(width, height, cpu_surface) {
            self.forward_compositor_chrome_ui(width, height);
            self.maybe_request_compositor_present(width, height);
            return Some(fb);
        }

        if self.skip_local_composite_for_owned_present(width, height) {
            self.forward_compositor_chrome_ui(width, height);
            self.maybe_request_compositor_present(width, height);
            let mut fb = zero_render_foundation::surface::FrameBuffer::new(width, height);
            fb.clear(255, 255, 255, 255);
            if present_rgba_to_softbuffer(cpu_surface, fb.width, fb.height, &fb.data) {
                return Some(fb);
            }
            return None;
        }

        let scene = self.build_scene(width, height);
        let (ref fills, ref glyphs, ref overlay_fills, ref overlay_glyphs, ref chrome_shadows, ref overlay_rounded_rects) = scene;

        // 获取页面图元并按原绘制顺序合并（fills/glyphs 借用原场景，场景随后
        // 整体交给 chrome UI 转发复用，避免滚动帧二次 build_scene（T36））。
        let page_primitives = self.get_webview_extra_primitives();
        let scene_primitives = compose_scene_primitives(fills.clone(), chrome_shadows.clone(), page_primitives);

        // ImageCache 在 render_scene_cpu 内部获取（避免 &mut self 调用前的借用冲突）
        let fb = self.render_scene_cpu(
            width,
            height,
            &scene_primitives,
            glyphs,
            overlay_fills,
            overlay_glyphs,
            overlay_rounded_rects,
        );
        if crate::compositor_client::present_enabled() {
            // T36：复用刚合成的整窗位图提交 UI surface（同场景同光栅器，仅页面区
            // 清零差异），省去第二次 build_scene + 全窗重光栅。
            self.forward_compositor_chrome_ui_from_window(width, height, &fb.data);
        } else {
            // 非默认配置（present 关闭）UI surface 需携带页面内容，走全量光栅旧路径。
            self.forward_compositor_chrome_ui(width, height);
        }
        self.maybe_request_compositor_present(width, height);
        let presented = present_rgba_to_softbuffer(cpu_surface, fb.width, fb.height, &fb.data);
        if presented {
            Some(fb)
        } else {
            None
        }
    }

    /// RFC 4.4-S3：有 compositor present 帧时直接 blit 全窗口位图。
    fn try_blit_compositor_present(
        &mut self,
        width: u32,
        height: u32,
        cpu_surface: &mut Option<
            softbuffer::Surface<std::sync::Arc<winit::window::Window>, std::sync::Arc<winit::window::Window>>,
        >,
    ) -> Option<zero_render_foundation::surface::FrameBuffer> {
        if !crate::compositor_client::present_enabled() || self.page_needs_local_overlay() {
            return None;
        }
        let tab_id = self.shell.active_tab_id()?;
        {
            let scroll = self.tab_scroll_state(tab_id);
            if scroll.x != 0.0 || scroll.y != 0.0 {
                return None;
            }
        }
        let (w, h, pixels) = self.tabs.compositor_present_pixels(tab_id)?;
        if w != width || h != height {
            return None;
        }
        if !present_rgba_to_softbuffer(cpu_surface, w, h, &pixels) {
            return None;
        }
        Some(zero_render_foundation::surface::FrameBuffer {
            width: w,
            height: h,
            data: pixels,
        })
    }

    /// 向 compositor 提交 Chrome UI 位图（present 时页面区透明）。
    fn forward_compositor_chrome_ui(&mut self, width: u32, height: u32) {
        if !crate::compositor_client::enabled() {
            return;
        }
        if !crate::compositor_client::ui_frames_enabled()
            && !crate::compositor_client::present_enabled()
        {
            return;
        }
        let (fills, glyphs, overlay_fills, overlay_glyphs, chrome_shadows, overlay_rounded_rects) =
            self.build_scene(width, height);
        let mut scene_primitives = zero_render_foundation::primitive::RenderPrimitives::new();
        scene_primitives.fills = fills;
        scene_primitives.shadows = chrome_shadows;
        // T28-P37：菜单可见帧不整窗重光栅——复用上一帧 chrome UI 位图（页面区
        // 清零前），仅对菜单并集包围盒做白底 scratch 区域重放后拷回。region 语义
        // 是「剔除不相交图元」而非裁剪，包围盒内像素与全量光栅逐位一致（机理同
        // render_scene_cpu 的菜单帧拷回）；渐入每帧只重光栅菜单区域，全窗重光栅
        // （软光栅 ~120ms）退出渐入关键路径，Poll 心跳得以连续成帧。
        let menu_bbox = self
            .context_menu
            .visible
            .then(|| self.menu_overlay_bbox(width as f32, height as f32));
        // T28-P37 R1（DF-F2）：菜单打开期存在菜单外 chrome 动画源（加载中：进度
        // 条 + 标签 spinner）时重放只刷新 bbox，bbox 外 chrome 冻结在打开前状态
        // → 跳过 retained 快速路径走全量（有界失效：仅菜单打开且加载中）。
        // 成本披露（RT-F2）：loading∩menu 暂态区间整窗回全量重光栅（~115ms/帧，
        // P37 原症状量级），渐入帧率按设计回退换 bbox 外 chrome 不冻结；加载结束
        // 即恢复 retained 快速路径，非暂态无常驻开销。
        let retained_matches = self
            .ui_chrome_retained
            .as_ref()
            .is_some_and(|fb| fb.width == width && fb.height == height)
            && !(menu_bbox.is_some() && self.chrome_animating_outside_menu());
        let replay = menu_bbox
            .filter(|_| retained_matches)
            .map(|b| {
                let x0 = (b.origin.x.max(0.0).floor() as usize).min(width as usize);
                let x1 = ((b.origin.x + b.size.width).ceil() as usize).min(width as usize);
                let y0 = (b.origin.y.max(0.0).floor() as usize).min(height as usize);
                let y1 = ((b.origin.y + b.size.height).ceil() as usize).min(height as usize);
                (b, x0, x1, y0, y1)
            })
            .filter(|(_, x0, x1, y0, y1)| x1 > x0 && y1 > y0);
        let fb = if let Some((bbox, x0, x1, y0, y1)) = replay {
            let mut scratch = zero_render_foundation::surface::FrameBuffer::new(width, height);
            scratch.clear(255, 255, 255, 255);
            // 重放场景阴影按来源区分剔除（R1 DF-F3）：页面视口投影（blur 6px/
            // alpha 22，rect 跨整页必属相交不含于集）是 skip-only 全幅绘制，软光栅
            // 单次 ~80ms，为区域重放的主成本。其墨迹在页面区内被 alpha 清零
            // （present 路径随后清页面区）、在页面区外仅页顶上缘 ≤3σ 环带存在亚
            // 可见差异（UI 位图不重绘该环带，其余像素承袭保留位图）。实测剔除后
            // 渐入帧 ~35ms → 连续成帧；保留则 ~115ms → 渐入仅 2 帧。含于 bbox 的
            // chrome 阴影保留，拷回行与全量一致。
            let mut replay_scene = scene_primitives.clone();
            Self::retain_menu_replay_shadows(&mut replay_scene, bbox);
            zero_render_foundation::cpu::render_full_scene_region_into(
                &mut scratch,
                &replay_scene,
                &self.font_loader,
                &mut self.glyph_cache,
                None,
                &glyphs,
                &overlay_fills,
                &overlay_glyphs,
                &overlay_rounded_rects,
                Some(bbox),
                1.0,
            );
            let mut retained = self.ui_chrome_retained.take().unwrap();
            let row_bytes = width as usize * 4;
            for y in y0..y1 {
                let start = y * row_bytes + x0 * 4;
                let end = y * row_bytes + x1 * 4;
                retained.data[start..end].copy_from_slice(&scratch.data[start..end]);
            }
            retained
        } else {
            rasterize_full_scene(
                width,
                height,
                1.0,
                &scene_primitives,
                &self.font_loader,
                &mut self.glyph_cache,
                None,
                &glyphs,
                &overlay_fills,
                &overlay_glyphs,
                &overlay_rounded_rects,
            )
        };
        self.ui_chrome_retained = Some(zero_render_foundation::surface::FrameBuffer {
            width,
            height,
            data: fb.data.clone(),
        });
        let mut ui = fb.data;
        if crate::compositor_client::present_enabled() {
            let (cx, cy, cw, ch) = self.page_content_rect_for(width, height);
            Self::clear_rect_alpha_zero(&mut ui, width, height, cx, cy, cw, ch);
        }
        self.forward_ui_frame_if_changed(width, height, ui);
    }

    /// 用浏览器刚本地合成的整窗位图提交 Chrome UI 位图（T36 滚动帧优化）。
    ///
    /// 本地合成帧（`render_scene_cpu` 输出）与 UI 转发的全量光栅同场景、同光栅器、
    /// 同白底，仅「页面区 alpha 清零」一处差异——直接复用该位图，省去滚动帧的
    /// 第二次 `build_scene` + 全窗重光栅（长页面单帧 ~40ms）。页面区清零语义与
    /// [`Self::forward_compositor_chrome_ui`] 完全一致；位图与上一帧逐字节一致时
    /// 跳过 IPC（纯滚动帧 UI 静态：滚动条位于页面区内，本就被清零）。
    fn forward_compositor_chrome_ui_from_window(&mut self, width: u32, height: u32, window_rgba: &[u8]) {
        let mut ui = window_rgba.to_vec();
        let (cx, cy, cw, ch) = self.page_content_rect_for(width, height);
        Self::clear_rect_alpha_zero(&mut ui, width, height, cx, cy, cw, ch);
        self.forward_ui_frame_if_changed(width, height, ui);
    }

    /// UI 位图与上一帧一致时跳过 IPC；否则刷新缓存并提交。
    fn forward_ui_frame_if_changed(&mut self, width: u32, height: u32, ui: Vec<u8>) {
        let cache = self.ui_forward_cache.get_or_insert_with(UiForwardCache::new);
        if cache.width != width || cache.height != height {
            cache.width = width;
            cache.height = height;
            cache.rgba = ui.clone();
        } else if cache.rgba == ui {
            // UI surface 与上一帧逐字节一致，compositor 侧已有同内容位图。
            return;
        } else {
            cache.rgba = ui.clone();
        }
        crate::compositor_client::forward_ui_frame(
            crate::compositor_client::CHROME_UI_SURFACE_ID,
            width,
            height,
            ui,
        );
    }

    fn maybe_request_compositor_present(&self, width: u32, height: u32) {
        if !crate::compositor_client::present_enabled() || self.page_needs_local_overlay() {
            return;
        }
        let Some(tab_id) = self.shell.active_tab_id() else {
            return;
        };
        let Some(frame) = self.tabs.compositor_frame(tab_id) else {
            return;
        };
        let (cx, cy, _, _) = self.page_content_rect_for(width, height);
        let page_x = cx.round().max(0.0) as u32;
        let page_y = cy.round().max(0.0) as u32;
        crate::compositor_client::request_present_frame(
            frame.surface_id,
            crate::compositor_client::CHROME_UI_SURFACE_ID,
            width,
            height,
            page_x,
            page_y,
        );
    }

    fn clear_rect_alpha_zero(
        rgba: &mut [u8],
        fb_width: u32,
        fb_height: u32,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
    ) {
        let ix0 = x.round().max(0.0) as u32;
        let iy0 = y.round().max(0.0) as u32;
        let ix1 = (x + w).round().min(fb_width as f32) as u32;
        let iy1 = (y + h).round().min(fb_height as f32) as u32;
        if ix1 <= ix0 || iy1 <= iy0 {
            return;
        }
        let row = (fb_width * 4) as usize;
        for py in iy0..iy1 {
            for px in ix0..ix1 {
                let i = py as usize * row + px as usize * 4;
                if i + 3 < rgba.len() {
                    rgba[i..i + 4].fill(0);
                }
            }
        }
    }

    /// T28-P37 R1（DF-F3）：菜单包围盒重放的阴影剔除按来源区分。
    ///
    /// 保留 rect 完全含于包围盒的阴影——其全幅墨迹只落 scratch、拷回仅包围盒
    /// 行，包围盒行与全量光栅逐位一致，同时恢复元素 CSS 阴影；剔除与包围盒相
    /// 交但不含于者（源内容不在重放面，墨迹不完整）与不相交者（region 语义本
    /// 就剔除）。页面视口投影（rect 跨整页）恒属剔除集，区域重放的主成本豁免
    /// 不变。边界：rect 贴包围盒边缘时 blur 溢出（3σ）越界部分不随拷回返回——
    /// 包围盒行内墨迹仍与全量逐位一致，越界行承袭保留帧（与页框投影环带同一
    /// 披露口径）。
    fn retain_menu_replay_shadows(
        scene: &mut zero_render_foundation::primitive::RenderPrimitives,
        bbox: zero_render_foundation::geometry::Rect,
    ) {
        use zero_render_foundation::primitive::DrawOp;

        let mut shadow_indices = Vec::with_capacity(scene.shadows.len());
        let mut next_index = 0;
        scene.shadows.retain(|shadow| {
            let contained = bbox.origin.x <= shadow.rect.origin.x
                && bbox.origin.y <= shadow.rect.origin.y
                && shadow.rect.origin.x + shadow.rect.size.width <= bbox.origin.x + bbox.size.width
                && shadow.rect.origin.y + shadow.rect.size.height <= bbox.origin.y + bbox.size.height;
            shadow_indices.push(contained.then_some(next_index));
            next_index += usize::from(contained);
            contained
        });
        // The viewport and page shadows share a vector. Keep each surviving
        // shadow at its original paint position when the vector is compacted.
        scene.draw_order.retain_mut(|op| {
            let DrawOp::Shadow(index) = op else {
                return true;
            };
            let Some(new_index) = shadow_indices.get(*index).copied().flatten() else {
                return false;
            };
            *index = new_index;
            true
        });
    }

    /// 光栅化场景（性能门禁优化 S1，2026-08-08）。
    ///
    /// 纯滚动帧走 **translate-blit**：平移保留帧缓冲的内容像素 + 只重绘新露出的
    /// 条带（`render_full_scene_region_into`，不清全帧）；任何其他状态变更
    /// （新快照 / 缩放 / 窗口尺寸 / 选区 / 滚动条拖拽 / 亚像素滚动 / 水平滚动）
    /// 走全量渲染并刷新保留帧。T28-P37：菜单可见帧同样走保留路径——条带照常
    /// 重绘后，菜单并集包围盒 scratch 白底重放并拷回，半透明渐入菜单每帧恰好
    /// 合成一次（替换而非叠加），旧菜单像素被不透明重放覆盖。
    /// kill-switch：`ZERO_SCROLL_BLIT=0` 回退全量。
    #[allow(clippy::too_many_arguments)] // 光栅化全参数（渲染路径同款）
    fn render_scene_cpu(
        &mut self,
        width: u32,
        height: u32,
        scene_primitives: &zero_render_foundation::primitive::RenderPrimitives,
        glyphs: &[GlyphDraw],
        overlay_fills: &[FillPrimitive],
        overlay_glyphs: &[GlyphDraw],
        overlay_rounded_rects: &[RoundedRectPrimitive],
    ) -> zero_render_foundation::surface::FrameBuffer {
        let tab_id = self.shell.active_tab_id();
        let scroll = if crate::compositor_client::scroll_transform_enabled() {
            // 页面像素由 compositor 重绘；CPU 保留帧不得再平移旧视口位图。
            page_scroll::TabScrollState::default()
        } else {
            tab_id.map(|id| self.tab_scroll_state(id)).unwrap_or_default()
        };
        let epoch = (
            tab_id.map(|id| self.tabs.snapshot_seq(id)).unwrap_or(0),
            width,
            height,
            self.scale_factor,
        );
        // 先取全部 &self 读取（页面内容矩形 / 选区 / 拖拽状态），再进入 &mut 借用区
        let page_rect = tab_id.map(|_| self.page_content_rect_for(width, height));
        let selection_active = tab_id.is_some_and(|id| {
            self.page_selection
                .get(&id)
                .is_some_and(|sel| !sel.is_collapsed())
        });
        let compositor_status = self.compositor_status();
        let page_has_content = tab_id.is_some_and(|id| {
            if compositor_controls_page(compositor_status) {
                compositor_status == crate::compositor_client::CompositorStatus::Healthy
                    && self.tabs.compositor_frame(id).is_some()
            } else {
                self.tabs.last_render(id).is_some()
            }
        });

        let blit_enabled = zero_runtime_config::enabled_unless_zero("ZERO_SCROLL_BLIT");
        let dy = (scroll.y - self.fb_cache_scroll.1).round() as i32;
        let same_fraction = (scroll.y - scroll.y.floor()) == (self.fb_cache_scroll.1 - self.fb_cache_scroll.1.floor());
        // 页面内容与上一帧完全一致（无新快照、滚动未变、无选区/浮层/拖拽）→ 保留
        // 页面区像素，只重绘 chrome 条带（S1b，2026-08-08）：加载期间的动画帧
        //（spinner/进度条转动）每帧全量光栅 → 仅重绘页面区外的 chrome，动画流畅。
        let can_reuse = blit_enabled
            && self.retained_fb.is_some()
            && epoch == self.fb_cache_epoch
            && page_has_content
            && scroll.x == self.fb_cache_scroll.0
            && scroll.y == self.fb_cache_scroll.1
            && !selection_active
            && !self.page_selection_drag
            && self.scrollbar_drag.is_none()
            && self.touch_scroll.is_none()
            && !self.shell.find_state().is_active()
            // T28-P37 S3：菜单可见帧不再整体禁用保留路径——条带照常重绘后由菜单
            // 并集包围盒的 scratch 重放拷回保证渐入菜单恰好合成一次；平移 blit
            // （can_blit）仍排除菜单（部分高度 overlay 平移后残留）。
            // T28-P37 R1（DF-F4）：保留帧含菜单墨迹而菜单现已关闭 → 关闭沿失效
            // 一帧，全量光栅回存干净帧（否则含墨迹帧自我复制，静页面残像驻留）。
            && (self.context_menu.visible || !self.retained_fb_menu_ink)
            // T28-P37 R1（DF-F2）：菜单打开期存在菜单外 chrome 动画源（加载中）
            // 时保留路径只重绘条带+菜单包围盒，条带外的进度条会冻结 → 走全量。
            // 成本披露（RT-F2）：loading∩menu 暂态区间回全量光栅（~115ms/帧级，
            // P37 原症状量级），加载结束即恢复条带+bbox 重放快速路径。
            && !(self.context_menu.visible && self.chrome_animating_outside_menu());
        let can_blit = blit_enabled
            && self.retained_fb.is_some()
            && epoch == self.fb_cache_epoch
            && page_has_content
            && scroll.x == self.fb_cache_scroll.0
            && same_fraction
            && dy != 0
            && page_rect.is_some_and(|(_, _, _, ch)| (dy.abs() as f32) < ch)
            && !selection_active
            && !self.page_selection_drag
            && self.scrollbar_drag.is_none()
            && self.touch_scroll.is_none()
            // 部分高度 overlay（查找栏 / 上下文菜单）在平移后会留下残影——
            // 全高滚动条自愈（overlay 每帧重画全覆盖），部分区域 overlay 需禁 blit
            && !self.shell.find_state().is_active()
            && !self.context_menu.visible
            // T28-P37 R1（DF-F4）：同关闭沿失效——含菜单墨迹的保留帧不得作平移
            // 基底（残像随内容搬移）。
            && !self.retained_fb_menu_ink;

        // 活跃标签页 webview 的 ImageCache（绘制 <img> 图元消费）——所有 &self 读取
        // 完成后、渲染调用前获取（self.tabs 与 font_loader/glyph_cache/retained_fb
        // 为不相交字段借用，可共存）。T28-P37：菜单并集包围盒同属渲染前的 &self
        // 读取（can_reuse 菜单帧的区域重放范围）。
        let menu_bbox = self
            .context_menu
            .visible
            .then(|| self.menu_overlay_bbox(width as f32, height as f32));
        // T28-P37 R2：渐入泵帧判定同为渲染前的 &self 读取（方法整体借 self，
        // 须在 image_cache_mut 之前完成）。
        let menu_fade_pumping = self.menu_fade_pumping();
        let mut image_cache: Option<&mut ImageCache> = match tab_id {
            Some(id) => self.tabs.image_cache_mut(id),
            None => None,
        };

        let fb = if can_blit {
            let (cx, cy, cw, ch) = page_rect.unwrap();
            let mut fb = self.retained_fb.take().unwrap();
            let ix0 = cx.round() as usize;
            let ix1 = (cx + cw).round() as usize;
            let iy0 = cy.round() as usize;
            let iy1 = (cy + ch).round() as usize;
            let row_bytes = width as usize * 4;
            let span = ix1.saturating_sub(ix0) * 4;
            let ady = dy.unsigned_abs() as usize;
            if dy > 0 {
                // 内容上移（滚动向下）：行 y ← 行 y+ady
                for y in iy0..iy1.saturating_sub(ady) {
                    let src = (y + ady) * row_bytes + ix0 * 4;
                    let dst = y * row_bytes + ix0 * 4;
                    fb.data.copy_within(src..src + span, dst);
                }
            } else {
                // 内容下移（滚动向上）：自下而上复制避免覆盖
                for y in (iy0.saturating_add(ady)..iy1).rev() {
                    let src = (y - ady) * row_bytes + ix0 * 4;
                    let dst = y * row_bytes + ix0 * 4;
                    fb.data.copy_within(src..src + span, dst);
                }
            }
            // 只重绘新露出的条带。region 语义是「剔除不相交图元」而非裁剪——
            // 穿过条带的高图元会完整绘制并污染条带外像素，故渲染到 scratch 帧缓冲
            // 后仅把条带行拷回保留帧（scratch 内越界绘制无害）。
            let strip_top = if dy > 0 { iy1.saturating_sub(ady) } else { iy0 };
            let strip_bottom = strip_top + ady;
            let strip = zero_render_foundation::geometry::Rect::new(
                ix0 as f32,
                strip_top as f32,
                (ix1 - ix0) as f32,
                ady as f32,
            );
            let mut scratch = zero_render_foundation::surface::FrameBuffer::new(width, height);
            scratch.clear(255, 255, 255, 255);
            zero_render_foundation::cpu::render_full_scene_region_into(
                &mut scratch,
                scene_primitives,
                &self.font_loader,
                &mut self.glyph_cache,
                image_cache,
                glyphs,
                overlay_fills,
                overlay_glyphs,
                overlay_rounded_rects,
                Some(strip),
                1.0,
            );
            for y in strip_top..strip_bottom {
                let row = y * row_bytes;
                fb.data[row..row + row_bytes]
                    .copy_from_slice(&scratch.data[row..row + row_bytes]);
            }
            fb
        } else if can_reuse {
            // S1b：页面区保留，重绘页面区外的 chrome 条带（顶部 + 底部）。
            // T28-P37 R1（DF-F1）：条带渲染进 scratch 后仅拷回条带行——region 语义
            // 是「剔除不相交图元」而非裁剪，页面视口投影（skip-only 全幅）直绘
            // 保留帧会把整页墨迹写进页面区，回存后逐帧复利变暗（0.914^N）；
            // scratch 内越界墨迹随拷回范围丢弃，条带行与全量光栅逐位一致。
            // 与 can_blit 条带、S3 菜单包围盒拷回同一机理。
            let (_cx, cy, _cw, ch) = page_rect.unwrap();
            let mut fb = self.retained_fb.take().unwrap();
            let row_bytes = width as usize * 4;
            let mut scratch = zero_render_foundation::surface::FrameBuffer::new(width, height);
            scratch.clear(255, 255, 255, 255);
            // T28-P37 R2：渐入泵帧（渐入时钟已起表且完成帧未上屏）跳过条带重放——
            // can_reuse 守卫已排除新快照/滚动/选区/拖拽/查找栏/loading 动画（DF-F2），
            // 泵帧间唯一场景变化是菜单包围盒内的 alpha（菜单渐变在 render_context_menu
            // 内逐帧计算，不进条带图元），bbox 重放本就逐帧全画；条带重放是泵帧剩余
            // 主成本，跳过后渐入帧 ~40ms 一帧，Poll 16ms 心跳在 150ms 窗口内连续成帧。
            // 成本披露：跳过窗内（≤150ms + 兜底 4×）落在 chrome 条带的无关变化
            // （如悬停高亮、缩放浮层）延迟到渐入完成帧后的首个非跳过帧补画——自愈
            // 且限于渐入窗，与 DF-F2 的 loading∩menu 回全量同类取舍。
            let top_strip = zero_render_foundation::geometry::Rect::new(
                0.0,
                0.0,
                width as f32,
                cy,
            );
            // 拷贝界取 floor/ceil：region 边界行可能含 AA 半覆盖，交给原保留像素，
            // 与直绘时代的行范围一致（scale=1 时 floor(cy)==cy，无差异）。
            let top_rows = (cy.floor() as usize).min(height as usize);
            if top_strip.size.height > 0.0 && !menu_fade_pumping {
                zero_render_foundation::cpu::render_full_scene_region_into(
                    &mut scratch,
                    scene_primitives,
                    &self.font_loader,
                    &mut self.glyph_cache,
                    image_cache.as_deref_mut(),
                    glyphs,
                    overlay_fills,
                    overlay_glyphs,
                    overlay_rounded_rects,
                    Some(top_strip),
                    1.0,
                );
                for y in 0..top_rows {
                    let row = y * row_bytes;
                    fb.data[row..row + row_bytes]
                        .copy_from_slice(&scratch.data[row..row + row_bytes]);
                }
            }
            let bottom_top = cy + ch;
            let bottom_h = (height as f32 - bottom_top).max(0.0);
            if bottom_h > 0.0 && !menu_fade_pumping {
                zero_render_foundation::cpu::render_full_scene_region_into(
                    &mut scratch,
                    scene_primitives,
                    &self.font_loader,
                    &mut self.glyph_cache,
                    image_cache.as_deref_mut(),
                    glyphs,
                    overlay_fills,
                    overlay_glyphs,
                    overlay_rounded_rects,
                    Some(zero_render_foundation::geometry::Rect::new(
                        0.0,
                        bottom_top,
                        width as f32,
                        bottom_h,
                    )),
                    1.0,
                );
                let bottom_first = (bottom_top.ceil() as usize).min(height as usize);
                for y in bottom_first..height as usize {
                    let row = y * row_bytes;
                    fb.data[row..row + row_bytes]
                        .copy_from_slice(&scratch.data[row..row + row_bytes]);
                }
            }
            // T28-P37 S3：菜单可见帧补一步菜单并集包围盒重放——scratch 白底干净
            // 重放全场景（region=bbox，完整 overlay）后仅把包围盒矩形拷回。半透明
            // 渐入菜单由此每帧恰好合成一次（替换而非叠加）；保留帧里的旧菜单像素
            // 被不透明重放覆盖；穿过包围盒的底层半透明图元（页面视口阴影等）不
            // 污染区外像素——region 语义是「剔除不相交图元」而非裁剪，直绘会污染
            // 区外，与 can_blit 的 scratch+行拷回同一机理。菜单关闭时跳过，条带
            // 行为与既有逐位一致。
            if let Some(bbox) = menu_bbox.filter(|b| b.size.width > 0.0 && b.size.height > 0.0) {
                let mut scratch = zero_render_foundation::surface::FrameBuffer::new(width, height);
                scratch.clear(255, 255, 255, 255);
                // 重放场景阴影按来源区分剔除（R1 DF-F3）——页面视口投影（rect 跨
                // 整页，必与 bbox 相交不含于）skip-only 全幅绘制是区域重放主成本
                // （软光栅 ~80ms），其墨迹在页面区内被随后绘制的不透明页面内容
                // 覆盖，页顶上缘 ≤3σ 环带外无差异；含于 bbox 的元素 CSS 阴影保留，
                // 包围盒行与全量光栅逐位一致。
                let mut replay_scene = scene_primitives.clone();
                Self::retain_menu_replay_shadows(&mut replay_scene, bbox);
                zero_render_foundation::cpu::render_full_scene_region_into(
                    &mut scratch,
                    &replay_scene,
                    &self.font_loader,
                    &mut self.glyph_cache,
                    image_cache.as_deref_mut(),
                    glyphs,
                    overlay_fills,
                    overlay_glyphs,
                    overlay_rounded_rects,
                    Some(bbox),
                    1.0,
                );
                let row_bytes = width as usize * 4;
                let x0 = (bbox.origin.x.max(0.0).floor() as usize).min(width as usize);
                let x1 = ((bbox.origin.x + bbox.size.width).ceil() as usize).min(width as usize);
                let y0 = (bbox.origin.y.max(0.0).floor() as usize).min(height as usize);
                let y1 = ((bbox.origin.y + bbox.size.height).ceil() as usize).min(height as usize);
                for y in y0..y1 {
                    let start = y * row_bytes + x0 * 4;
                    let end = y * row_bytes + x1 * 4;
                    fb.data[start..end].copy_from_slice(&scratch.data[start..end]);
                }
            }
            fb
        } else {
            let fb = rasterize_full_scene(
                width,
                height,
                1.0,
                scene_primitives,
                &self.font_loader,
                &mut self.glyph_cache,
                image_cache,
                glyphs,
                overlay_fills,
                overlay_glyphs,
                overlay_rounded_rects,
            );
            // Selection overlays are painted anew while active. Cache only clean page pixels.
            self.retained_fb = (!selection_active).then(|| fb.clone());
            self.fb_cache_scroll = (scroll.x, scroll.y);
            self.fb_cache_epoch = epoch;
            // T28-P37 R1（DF-F4）：菜单可见帧的全量光栅含菜单墨迹——记录之，供
            // 关闭沿失效判据消费。
            self.retained_fb_menu_ink = self.context_menu.visible;
            fb
        };

        // T28-P37 S3：保留路径帧（can_blit/can_reuse）同样回存保留帧缓冲——此前
        // can_reuse 分支 take 后不回存，保留帧一次性消费，下一帧被迫全量光栅，
        // 菜单渐入期呈现「全量↔保留」交替，150ms 窗口只出 2 帧（实测帧间隔
        // ~148ms）。回存后渐入期每帧都是条带 + 包围盒重放的廉价帧，Poll 心跳
        // 16ms 连续成帧。
        if can_blit || can_reuse {
            self.retained_fb = Some(fb.clone());
            self.fb_cache_scroll = (scroll.x, scroll.y);
            self.fb_cache_epoch = epoch;
            // T28-P37 R1（DF-F4）：记录回存帧是否含菜单墨迹（菜单可见期回存，
            // bbox 重放已把菜单墨迹写入保留帧）——关闭沿由 can_reuse/can_blit
            // 的失效判据消费，强制一次全量光栅回存干净帧。
            self.retained_fb_menu_ink = self.context_menu.visible;
        }
        fb
    }

    /// 测试用：按生产 `render_cpu` 的装配顺序（sync_page_fonts → build_scene →
    /// webview extras 合并 → [`Self::render_scene_cpu`]）驱动一帧，返回本地合成
    /// 位图。与 [`Self::render_full_scene_with_webview_for_test`]（纯全量）不同，
    /// 本入口走生产 render_scene_cpu 决策树（can_blit / can_reuse / 全量 + 菜单
    /// 包围盒重放 + 回存），供 T28-P37 R1 生产路径红绿钉逐帧驱动。
    #[cfg(test)]
    pub fn render_cpu_frame_for_test(
        &mut self,
        width: u32,
        height: u32,
    ) -> zero_render_foundation::surface::FrameBuffer {
        assert!(self.sync_page_fonts(), "invalid test page font resources");
        let scene = self.build_scene(width, height);
        let (ref fills, ref glyphs, ref overlay_fills, ref overlay_glyphs, ref chrome_shadows, ref overlay_rounded_rects) =
            scene;
        let page_primitives = self.get_webview_extra_primitives();
        let scene_primitives = compose_scene_primitives(fills.clone(), chrome_shadows.clone(), page_primitives);
        self.render_scene_cpu(
            width,
            height,
            &scene_primitives,
            glyphs,
            overlay_fills,
            overlay_glyphs,
            overlay_rounded_rects,
        )
    }

    /// 测试用：驱动生产 chrome UI 转发一帧（T28-P37 R1 DF-F2 红绿钉）。
    #[cfg(test)]
    pub fn forward_chrome_ui_for_test(&mut self, width: u32, height: u32) {
        self.forward_compositor_chrome_ui(width, height);
    }

    /// 测试用：与 `render_cpu` 相同的场景装配（chrome + WebView 图元 + 活跃标签页
    /// WebView 的 ImageCache），但返回 FrameBuffer 而非 present 到 softbuffer 表面。
    ///
    /// 用于验证浏览器渲染路径消费 webview ImageCache 绘制 `<img>` 图元
    /// （goal doc DC-13 P1「图片子资源/ImageCache 未贯通」最后消费 hop）。
    #[cfg(test)]
    pub fn render_full_scene_with_webview_for_test(
        &mut self,
        width: u32,
        height: u32,
    ) -> zero_render_foundation::surface::FrameBuffer {
        assert!(self.sync_page_fonts(), "invalid test page font resources");
        let (fills, glyphs, overlay_fills, overlay_glyphs, chrome_shadows, overlay_rounded_rects) = self.build_scene(width, height);
        let page_primitives = self.get_webview_extra_primitives();
        let scene_primitives = compose_scene_primitives(fills, chrome_shadows, page_primitives);

        // 与 render_cpu / render_frame 完全一致的 ImageCache 装配（不相交字段借用）
        let image_cache: Option<&mut ImageCache> = match self.shell.active_tab_id() {
            Some(id) => self.tabs.image_cache_mut(id),
            None => None,
        };

        rasterize_full_scene(
            width,
            height,
            1.0,
            &scene_primitives,
            &self.font_loader,
            &mut self.glyph_cache,
            image_cache,
            &glyphs,
            &overlay_fills,
            &overlay_glyphs,
            &overlay_rounded_rects,
        )
    }

    /// 测试用：同一场景的全量光栅与 can_reuse 菜单帧组合（既有条带直绘 + 菜单
    /// 并集包围盒 scratch 白底重放后拷回）各出一张帧。供 T28-P37 S3 像素等价
    /// 断言：包围盒内与全量逐位一致（半透明渐入菜单恰好合成一次，无叠加/残像），
    /// 包围盒外仅存既有条带直绘的页面视口阴影重复合成差（先于本任务存在）。
    #[cfg(test)]
    pub fn menu_reuse_equivalence_pair_for_test(
        &mut self,
        width: u32,
        height: u32,
    ) -> (
        zero_render_foundation::surface::FrameBuffer,
        zero_render_foundation::surface::FrameBuffer,
    ) {
        assert!(self.sync_page_fonts(), "invalid test page font resources");
        let (fills, glyphs, overlay_fills, overlay_glyphs, chrome_shadows, overlay_rounded_rects) =
            self.build_scene(width, height);
        let page_primitives = self.get_webview_extra_primitives();
        let scene_primitives = compose_scene_primitives(fills, chrome_shadows, page_primitives);

        let image_cache: Option<&mut ImageCache> = match self.shell.active_tab_id() {
            Some(id) => self.tabs.image_cache_mut(id),
            None => None,
        };
        let full = rasterize_full_scene(
            width,
            height,
            1.0,
            &scene_primitives,
            &self.font_loader,
            &mut self.glyph_cache,
            image_cache,
            &glyphs,
            &overlay_fills,
            &overlay_glyphs,
            &overlay_rounded_rects,
        );

        // can_reuse 组合：保留帧（= 全量）之上条带直绘（既有 S1b 方式，整层
        // overlay）+ 菜单并集包围盒 scratch 重放拷回——与 render_scene_cpu 的
        // can_reuse 分支同一组合方式。
        let mut fb = full.clone();
        let (_cx, cy, _cw, ch) = self.page_content_rect_for(width, height);
        let top_strip = Rect::new(0.0, 0.0, width as f32, cy);
        if top_strip.size.height > 0.0 {
            let image_cache: Option<&mut ImageCache> = match self.shell.active_tab_id() {
                Some(id) => self.tabs.image_cache_mut(id),
                None => None,
            };
            zero_render_foundation::cpu::render_full_scene_region_into(
                &mut fb,
                &scene_primitives,
                &self.font_loader,
                &mut self.glyph_cache,
                image_cache,
                &glyphs,
                &overlay_fills,
                &overlay_glyphs,
                &overlay_rounded_rects,
                Some(top_strip),
                1.0,
            );
        }
        let bottom_top = cy + ch;
        let bottom_h = (height as f32 - bottom_top).max(0.0);
        if bottom_h > 0.0 {
            let image_cache: Option<&mut ImageCache> = match self.shell.active_tab_id() {
                Some(id) => self.tabs.image_cache_mut(id),
                None => None,
            };
            zero_render_foundation::cpu::render_full_scene_region_into(
                &mut fb,
                &scene_primitives,
                &self.font_loader,
                &mut self.glyph_cache,
                image_cache,
                &glyphs,
                &overlay_fills,
                &overlay_glyphs,
                &overlay_rounded_rects,
                Some(Rect::new(0.0, bottom_top, width as f32, bottom_h)),
                1.0,
            );
        }
        let menu_bbox = self
            .context_menu
            .visible
            .then(|| self.menu_overlay_bbox(width as f32, height as f32));
        if let Some(bbox) = menu_bbox.filter(|b| b.size.width > 0.0 && b.size.height > 0.0) {
            let mut scratch = zero_render_foundation::surface::FrameBuffer::new(width, height);
            scratch.clear(255, 255, 255, 255);
            // 与生产 render_scene_cpu 的重放同款：剔除投影（skip-only 全幅绘制，
            // 页面区内被不透明页面内容覆盖，见生产处注释）。
            let mut replay_scene = scene_primitives.clone();
            replay_scene.shadows = Vec::new();
            let image_cache: Option<&mut ImageCache> = match self.shell.active_tab_id() {
                Some(id) => self.tabs.image_cache_mut(id),
                None => None,
            };
            zero_render_foundation::cpu::render_full_scene_region_into(
                &mut scratch,
                &replay_scene,
                &self.font_loader,
                &mut self.glyph_cache,
                image_cache,
                &glyphs,
                &overlay_fills,
                &overlay_glyphs,
                &overlay_rounded_rects,
                Some(bbox),
                1.0,
            );
            let row_bytes = width as usize * 4;
            let x0 = (bbox.origin.x.max(0.0).floor() as usize).min(width as usize);
            let x1 = ((bbox.origin.x + bbox.size.width).ceil() as usize).min(width as usize);
            let y0 = (bbox.origin.y.max(0.0).floor() as usize).min(height as usize);
            let y1 = ((bbox.origin.y + bbox.size.height).ceil() as usize).min(height as usize);
            for y in y0..y1 {
                let start = y * row_bytes + x0 * 4;
                let end = y * row_bytes + x1 * 4;
                fb.data[start..end].copy_from_slice(&scratch.data[start..end]);
            }
        }
        (full, fb)
    }

    /// ui_driver 流程包含 Step::Shot → 首个捕获必现离屏渲染器创建（实测 103-210ms，
    /// T77 仪拍），且首个 shot 位于 claim 冻结窗内。ui_driver 模式下窗口 Resized 时
    /// 调用本方法把创建成本预提升到窗外；shot 路径按尺寸命中复用，失败时 shot 处重试。
    pub fn prewarm_capture_renderer(&mut self) {
        let (width, height) = self.physical_size;
        if width == 0 || height == 0 {
            return;
        }
        // T77 双审查 DF1：设备丢失后丢弃缓存渲染器，走下方重建分支自愈
        // （复用前不检测则死设备永久驻留；窗口主路径同款先例 R3281 #3）。
        if self.capture_gpu_renderer.as_ref().is_some_and(GpuRenderer::is_device_lost) {
            tracing::warn!("browser: capture GPU 设备丢失，丢弃离屏渲染器待重建");
            self.capture_gpu_renderer = None;
        }
        if self.capture_gpu_renderer.is_some() && self.capture_gpu_size == (width, height) {
            return;
        }
        match GpuRenderer::new_headless(width, height) {
            Ok(renderer) => {
                tracing::info!("GPU capture renderer prewarmed ({width}x{height})");
                self.capture_gpu_renderer = Some(renderer);
                self.capture_gpu_size = (width, height);
            }
            Err(error) => {
                tracing::warn!("GPU capture renderer prewarm failed: {error}; will retry on shot");
            }
        }
    }

    /// 对当前生产场景执行严格 GPU 离屏渲染并读回。
    ///
    /// 用于真实窗口 smoke：窗口 swapchain 先正常 present，再用相同多进程
    /// renderer/compositor/browser 场景做可断言的 GPU readback。失败不回退 CPU。
    /// 离屏渲染器按尺寸持久复用（[Self::prewarm_capture_renderer] 可预创建）——
    /// 每次新建 wgpu 上下文实测 103-210ms（T77 仪拍）。
    pub fn render_full_scene_gpu_capture(
        &mut self,
        width: u32,
        height: u32,
    ) -> Result<zero_render_foundation::surface::FrameBuffer, String> {
        if !self.sync_page_fonts() { return Err("invalid page font resources".into()); }
        let (fills, glyphs, overlay_fills, overlay_glyphs, chrome_shadows, overlay_rounded_rects) =
            self.build_scene(width, height);
        let page_primitives = self.get_webview_extra_primitives_for_capture();
        let scene_primitives = compose_scene_primitives(fills, chrome_shadows, page_primitives);

        // T77 双审查 DF1：设备丢失后丢弃缓存渲染器并按尺寸重建（此前丢失后
        // readback 永久 Err；窗口主路径同款恢复先例 R3281 #3）。
        if self.capture_gpu_renderer.as_ref().is_some_and(GpuRenderer::is_device_lost) {
            tracing::warn!("browser: capture GPU 设备丢失，丢弃离屏渲染器待重建");
            self.capture_gpu_renderer = None;
        }
        if self.capture_gpu_renderer.is_none() || self.capture_gpu_size != (width, height) {
            let renderer = GpuRenderer::new_headless(width, height)
                .map_err(|error| format!("GPU capture init failed: {error}"))?;
            self.capture_gpu_renderer = Some(renderer);
            self.capture_gpu_size = (width, height);
        }
        let renderer = self
            .capture_gpu_renderer
            .as_mut()
            .expect("capture renderer initialized above");
        let image_cache: Option<&mut ImageCache> = match self.shell.active_tab_id() {
            Some(id) => self.tabs.image_cache_mut(id),
            None => None,
        };
        if !renderer.render_full_scene_gpu(
            &scene_primitives,
            &self.font_loader,
            &mut self.glyph_cache,
            image_cache,
            &glyphs,
            &overlay_fills,
            &overlay_glyphs,
            &overlay_rounded_rects,
            Self::browser_scene_gpu_scale_factor(),
        ) {
            return Err("GPU capture rejected unsupported scene; CPU fallback is not accepted".to_string());
        }
        let pixels = renderer
            .read_pixels()
            .ok_or_else(|| "GPU capture readback failed".to_string())?;
        Ok(zero_render_foundation::surface::FrameBuffer {
            width,
            height,
            data: pixels,
        })
    }

    /// R3254：GPU 等价的完整合成帧渲染（headless wgpu）——与
    /// [`Self::render_full_scene_with_webview_for_test`] 同一场景（chrome + webview
    /// 图元 + ImageCache 装配），经 headless GpuRenderer 渲染后 read_pixels 读回。
    /// GPU 初始化失败或场景超出 GPU 支持面时按生产契约回退 CPU 整帧。
    /// 供 CPU/GPU 双参数矩阵测试：两通道输入相同 → 输出像素应一致。
    #[cfg(test)]
    pub fn render_full_scene_with_webview_gpu_for_test(
        &mut self,
        width: u32,
        height: u32,
    ) -> zero_render_foundation::surface::FrameBuffer {
        match self.render_full_scene_gpu_capture(width, height) {
            Ok(frame) => frame,
            Err(error) => {
                tracing::warn!("GPU 合成测试通道不可用（{error}）——回退 CPU");
                self.render_full_scene_with_webview_for_test(width, height)
            }
        }
    }
}

fn needs_ime_enabled(window_focused: bool, address_bar: bool, find_bar: bool, page_active: bool) -> bool {
    window_focused && (address_bar || find_bar || page_active)
}

#[cfg(test)]
mod ime_tests {
    use super::needs_ime_enabled;

    #[test]
    fn active_page_enables_platform_ime() {
        assert!(needs_ime_enabled(true, false, false, true));
        assert!(!needs_ime_enabled(false, false, false, true));
        assert!(!needs_ime_enabled(true, false, false, false));
    }
}

#[cfg(test)]
mod compositor_import_dst_tests {
    use super::BrowserApp;

    fn dst(scroll_y: f32, transform: bool) -> Option<(f32, f32)> {
        BrowserApp::compositor_import_dst(
            1.0,
            91.0,
            crate::page_scroll::TabScrollState { x: 0.0, y: scroll_y },
            transform,
        )
    }

    #[test]
    fn unview_scrolled_returns_content_origin() {
        // 未滚动：目标 = 内容区原点（scale=1 时 1024x768 窗口的 chrome 下沿）
        assert_eq!(dst(0.0, false), Some((1.0, 91.0)));
    }

    #[test]
    fn scrolled_without_transform_returns_none() {
        // 滚动非零（scroll_transform 关闭）：位图仅覆盖未滚动视口，
        // 平移会露白——不绘制导入位图，回落 last_render 图元平移路径
        assert_eq!(dst(42.0, false), None);
    }

    #[test]
    fn scroll_transform_bakes_scroll_returns_content_origin() {
        // scroll_transform 开启：compositor 已把滚动烘焙进位图像素，
        // 回读 scroll 为 0——即使本地滚动非零也按内容区原点绘制
        assert_eq!(dst(42.0, true), Some((1.0, 91.0)));
    }
}

// ── 平台独立函数 ──────────────────────────────────

/// 当前进程是否运行在 Wayland 上
pub fn is_wayland() -> bool {
    #[cfg(target_os = "linux")]
    {
        match std::env::var("WINIT_UNIX_BACKEND").as_deref() {
            // 显式指定 winit 后端时以其为准——WSLg 等环境 WAYLAND_DISPLAY 常驻，
            // 强制 x11（调试/冒烟/parity）时误判为 Wayland 会禁用 GPU 窗口渲染
            //（parity 生产门禁与 gpu-dmabuf 冒烟都要求 GPU 呈现路径）。
            Ok("x11") => false,
            Ok("wayland") => true,
            _ => std::env::var("WAYLAND_DISPLAY").is_ok(),
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

/// macOS 一体化标题栏模式
pub fn uses_unified_titlebar() -> bool {
    #[cfg(target_os = "macos")]
    {
        true
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

/// 将 RGBA 像素提交到 softbuffer 表面
pub(crate) fn present_rgba_to_softbuffer(
    cpu_surface: &mut Option<
        softbuffer::Surface<std::sync::Arc<winit::window::Window>, std::sync::Arc<winit::window::Window>>,
    >,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> bool {
    use std::num::NonZeroU32;

    let Some(surface) = cpu_surface.as_mut() else {
        return false;
    };

    let sw = match NonZeroU32::new(width.max(1)) {
        Some(w) => w,
        None => return false,
    };
    let sh = match NonZeroU32::new(height.max(1)) {
        Some(h) => h,
        None => return false,
    };

    if let Err(err) = surface.resize(sw, sh) {
        tracing::error!("CPU surface resize failed: {err}");
        return false;
    }

    let mut buffer = match surface.buffer_mut() {
        Ok(b) => b,
        Err(err) => {
            tracing::error!("CPU surface buffer failed: {err}");
            return false;
        }
    };

    for (dst, chunk) in buffer.iter_mut().zip(rgba.as_chunks::<4>().0.iter()) {
        *dst = ((chunk[0] as u32) << 16) | ((chunk[1] as u32) << 8) | chunk[2] as u32;
    }

    if let Err(err) = buffer.present() {
        tracing::error!("CPU surface present failed: {err}");
        return false;
    }
    true
}

/// 将以 `/` 开头的根相对路径解析到当前标签页 URL（无可用 base 时原样返回）。
pub fn resolve_path_relative_url(input: &str, shell: &BrowserShell) -> String {
    let input = input.trim();
    if !input.starts_with('/') || input.starts_with("//") {
        return input.to_string();
    }
    let Some(base) = shell.active_tab().and_then(|tab| {
        let url = tab.url()?;
        if url.starts_with("zero://") {
            None
        } else {
            Some(url)
        }
    }) else {
        return input.to_string();
    };
    zero_engine::resolve_document_url(base, input)
}

/// Resolve a link clicked within a document against that document's URL.
///
/// This deliberately differs from address-bar normalization: a relative value
/// such as `guide/intro.html` is a document-relative link, not a host name.
/// fragment-only 链接（`href="#anchor"`）按 HTML 链接语义解析为「base + fragment」
/// 的同文档绝对 URL，不得落入 `normalize_url` 的搜索兜底。
pub fn resolve_clicked_link_url(input: &str, document_url: Option<&str>) -> String {
    let input = input.trim();
    let Some(base) = document_url else {
        return input.to_string();
    };
    // fragment-only 引用：同文档导航，新 fragment 取代 base 既有 fragment，空 fragment
    // 移除 fragment（https://url.spec.whatwg.org/#dom-url-fragment）。
    if let Some(fragment) = input.strip_prefix('#') {
        return match url::Url::parse(base) {
            Ok(mut parsed) => {
                parsed.set_fragment((!fragment.is_empty()).then_some(fragment));
                parsed.to_string()
            }
            Err(_) => input.to_string(),
        };
    }
    if base.starts_with("zero://") {
        return input.to_string();
    }
    zero_engine::resolve_document_url(base, input)
}

/// 拆分无 scheme 输入的 authority 段与其余部分（path/query/fragment）。
fn split_authority(input: &str) -> (&str, &str) {
    match input.find(['/', '?', '#']) {
        Some(i) => (&input[..i], &input[i..]),
        None => (input, ""),
    }
}

/// 提取 authority 段中的主机名：剥离数字端口与 IPv6 方括号。
/// `127.0.0.1:8080` → `127.0.0.1`、`[::1]:8080` → `::1`；端口非数字时原样返回。
fn authority_host(authority: &str) -> &str {
    if let Some(rest) = authority.strip_prefix('[') {
        return match rest.split_once(']') {
            Some((host, _)) => host,
            None => authority,
        };
    }
    match authority.rsplit_once(':') {
        Some((host, port)) if port.parse::<u16>().is_ok() => host,
        _ => authority,
    }
}

/// authority 段是否含空白字符。空白不可能是合法 host 的一部分
///（https://url.spec.whatwg.org/#host-writing），含空白的「词 :数字」输入
///（如 `meeting at 10:30`、`尺寸 16:9`）应维持搜索回退而非拼成 URL。
fn authority_has_whitespace(authority: &str) -> bool {
    authority.chars().any(char::is_whitespace)
}

/// authority 以 `[` 开头时的 IPv6 方括号形态校验：必须有 `]`，且 `]` 后只允许为空
/// 或 `:数字端口`。`[::1]`、`[::1]:8080` 合法；`[::1junk`（无 `]`）与
/// `[::1]junk`、`[::1]:abc`（`]` 后带残渣）不是合法 URL authority。
fn bracketed_authority_wellformed(authority: &str) -> bool {
    let Some(rest) = authority.strip_prefix('[') else {
        return false;
    };
    match rest.split_once(']') {
        Some((_, tail)) => {
            tail.is_empty() || tail.strip_prefix(':').is_some_and(|port| port.parse::<u16>().is_ok())
        }
        None => false,
    }
}

/// authority 段是否为 `host:port` 且端口为数字（1-65535，u16 可解析）。
/// 这是 URL 而非搜索词的强信号。
fn authority_has_numeric_port(authority: &str) -> bool {
    if let Some(rest) = authority.strip_prefix('[') {
        return match rest.split_once(']') {
            Some((_, tail)) => tail.strip_prefix(':').is_some_and(|port| port.parse::<u16>().is_ok()),
            None => false,
        };
    }
    authority
        .rsplit_once(':')
        .is_some_and(|(_, port)| port.parse::<u16>().is_ok())
}

/// 主机是否为回环/本机/私网地址（无 scheme 输入时应用 `http://` 而非 https 升级）。
///
/// 覆盖 localhost、`*.localhost`（RFC 6761 §6.3：localhost 恒为回环）、127.0.0.0/8、
/// ::1 与 RFC 1918 私网段（10/8、172.16/12、192.168/16）——本地/内网服务通常无
/// TLS，对齐 Chrome 地址栏对本机主机的 https 升级豁免。
fn host_is_local_or_private(host: &str) -> bool {
    let lower = host.to_ascii_lowercase();
    if lower == "localhost" || lower.ends_with(".localhost") {
        return true;
    }
    match host.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(v4)) => v4.is_loopback() || v4.is_private(),
        Ok(std::net::IpAddr::V6(v6)) => v6.is_loopback(),
        Err(_) => false,
    }
}

/// 提取 URL 的按站点缩放持久化键（origin 序列化，Chrome per-site zoom 语义）。
///
/// http/https 用 `scheme://host[:port]`（默认端口省略）；file: 无 host 概念，
/// 按整体 scheme 桶记（Chromium 对 file: 的站点缩放同为 scheme 级）；其余
/// scheme（zero:// 内部页等）无站点语义，返回 `None` 不参与持久化。
pub fn zoom_origin_key(url: &str) -> Option<String> {
    let parsed = url::Url::parse(url).ok()?;
    match parsed.scheme() {
        "http" | "https" => Some(parsed.origin().ascii_serialization()),
        "file" => Some("file://".to_string()),
        _ => None,
    }
}

/// URL 规范化 — 支持 URL 和搜索引擎回退。
///
/// 无 scheme 输入的 scheme 启发式（对齐 Chrome 地址栏，https://url.spec.whatwg.org/）：
/// - 回环/本机/私网主机（localhost、`*.localhost`、127.0.0.0/8、::1、10/8、172.16/12、
///   192.168/16）用 `http://`——本地/内网服务通常无 TLS，https 升级必然失败；
/// - 公网域名维持 `https://` 升级；
/// - `host:port`（端口为数字）是 URL 而非搜索词的强信号；
/// - authority 含空白（多词搜索查询）或方括号 IPv6 形态残缺/带残渣时维持搜索回退；
/// - 其余输入维持搜索引擎回退。
pub fn normalize_url(input: &str, shell: &BrowserShell) -> String {
    if input.starts_with("http://")
        || input.starts_with("https://")
        || input.starts_with("ftp://")
        || input.starts_with("file://")
        || input.starts_with("data:")
        || input.starts_with("zero://")
    {
        return input.to_string();
    }
    // view-source:<url> 原样透传：导航入口拆出内层 URL 后再经本函数规范化
    if input.starts_with("view-source:") {
        return input.to_string();
    }

    let (authority, rest) = split_authority(input);
    // authority 含空白时不可能是合法 host（https://url.spec.whatwg.org/#host-writing），
    // 含空格的冒号查询（如 `meeting at 10:30`、`尺寸 16:9`）维持搜索回退
    if authority_has_whitespace(authority) {
        return shell.settings().search(input);
    }
    // 方括号 IPv6 authority 残缺或带残渣（`[::1junk`、`[::1]junk`、`[::1]:abc`）
    // 不是合法 URL authority（https://url.spec.whatwg.org/#host-writing），维持搜索回退
    if authority.starts_with('[') && !bracketed_authority_wellformed(authority) {
        return shell.settings().search(input);
    }
    // 裸 IPv6（如 ::1）：仅回环识别为 URL，且主机须加方括号才是合法 URL
    //（https://url.spec.whatwg.org/#host-writing）；其余维持搜索回退
    if !authority.starts_with('[')
        && let Ok(v6) = authority.parse::<std::net::Ipv6Addr>()
    {
        if v6.is_loopback() {
            return format!("http://[{authority}]{rest}");
        }
        return shell.settings().search(input);
    }

    if host_is_local_or_private(authority_host(authority)) {
        return format!("http://{authority}{rest}");
    }
    if input.contains('.') && !input.contains(' ') {
        return format!("https://{input}");
    }
    // host:port（数字端口）是 URL 强信号；主机类别无法判断时维持 https 升级
    if authority_has_numeric_port(authority) {
        return format!("https://{input}");
    }
    shell.settings().search(input)
}

/// 加载系统字体（主字体 + CJK/Emoji 回退链）
pub fn load_system_fonts(font_loader: &mut FontLoader) -> Option<u32> {
    let platform = zero_render_foundation::font::system::load_platform_fonts();
    *font_loader = platform.loader;
    platform.primary_id
}

/// 进程级共享的系统字体 base 集（生产与测试同路径）。
///
/// `BrowserApp::new` 与每个 TabWorker 线程各自 `load_system_fonts`（含 19MB CJK
/// fallback 解析 ~0.5-2.9s）；每进程首个调用解析一次，其余 `duplicate()` 复用
/// （Arc 共享字体数据，见 FontLoader::duplicate）——多标签页免重复解析与重复
/// 内存（~40-60MB/份）。`duplicate` 保持 font_id 序号与字体顺序一致 → 各调用方
/// 内容与独立加载等价。`&self` 只读 + fontdue 无内部可变性 → 并发（多线程 +
/// worker 线程）安全。
///
/// 限制：进程生命周期内系统字体文件视为稳定（真实浏览器启动时扫描字体一次，
/// 与 chromium 行为一致；运行中系统字体变更不感知）。
pub(crate) fn shared_system_fonts() -> (FontLoader, Option<u32>) {
    static CACHED: std::sync::OnceLock<(FontLoader, Option<u32>)> = std::sync::OnceLock::new();
    let cached = CACHED.get_or_init(|| {
        let mut loader = FontLoader::new();
        let id = load_system_fonts(&mut loader);
        (loader, id)
    });
    (cached.0.duplicate(), cached.1)
}

/// 环境变量 `ZERO_BROWSER_COLOR_SCHEME` 覆盖（`dark` / `light`）。
pub fn color_scheme_from_env() -> Option<PrefersColorSchemeValue> {
    let val = zero_runtime_config::optional_string("ZERO_BROWSER_COLOR_SCHEME")?;
    if val.eq_ignore_ascii_case("dark") {
        Some(PrefersColorSchemeValue::Dark)
    } else if val.eq_ignore_ascii_case("light") {
        Some(PrefersColorSchemeValue::Light)
    } else {
        tracing::debug!("Ignoring unrecognized ZERO_BROWSER_COLOR_SCHEME={val:?}, expected dark or light");
        None
    }
}

/// 解析 `gsettings get org.gnome.desktop.interface color-scheme` 输出。
fn parse_gnome_color_scheme_stdout(stdout: &str) -> Option<PrefersColorSchemeValue> {
    let value = stdout.trim();
    if value.contains("prefer-dark") {
        return Some(PrefersColorSchemeValue::Dark);
    }
    if value.contains("prefer-light") || value.contains("'default'") || value.contains("'light'") {
        return Some(PrefersColorSchemeValue::Light);
    }
    None
}

fn detect_linux_gnome_color_scheme() -> Option<PrefersColorSchemeValue> {
    let output = std::process::Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "color-scheme"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    parse_gnome_color_scheme_stdout(&String::from_utf8_lossy(&output.stdout))
}

/// 检测系统深色/浅色模式（Linux 优先 gsettings，可用 `ZERO_BROWSER_COLOR_SCHEME` 覆盖）。
///
/// 仅在明确识别为深色时返回 [`PrefersColorSchemeValue::Dark`]，无法识别时默认亮色。
pub fn detect_system_color_scheme() -> PrefersColorSchemeValue {
    if let Some(scheme) = color_scheme_from_env() {
        return scheme;
    }

    if let Some(scheme) = detect_linux_gnome_color_scheme() {
        return scheme;
    }

    tracing::debug!("System color scheme unrecognized, defaulting to light");
    PrefersColorSchemeValue::Light
}

/// 根据用户主题偏好、窗口主题与系统探测结果解析实际配色方案。
pub fn resolve_effective_color_scheme(
    preference: zero_browser_shell::ColorThemePreference,
    window_theme: Option<winit::window::Theme>,
    detected: PrefersColorSchemeValue,
) -> PrefersColorSchemeValue {
    if let Some(scheme) = color_scheme_from_env() {
        return scheme;
    }
    match preference {
        zero_browser_shell::ColorThemePreference::Light => PrefersColorSchemeValue::Light,
        zero_browser_shell::ColorThemePreference::Dark => PrefersColorSchemeValue::Dark,
        zero_browser_shell::ColorThemePreference::Auto => window_theme
            .map(|theme| match theme {
                winit::window::Theme::Dark => PrefersColorSchemeValue::Dark,
                winit::window::Theme::Light => PrefersColorSchemeValue::Light,
            })
            .unwrap_or(detected),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serial_test::serial;
    use zero_render_foundation::font::loader::FontLoader;

    #[test]
    fn clicked_relative_link_resolves_against_file_document_url() {
        assert_eq!(
            resolve_clicked_link_url(
                "docs/intro.html",
                Some("file:///C:/site/website/index.html"),
            ),
            "file:///C:/site/website/docs/intro.html"
        );
    }

    #[test]
    fn clicked_relative_link_resolves_against_http_document_url() {
        assert_eq!(
            resolve_clicked_link_url("next.html", Some("https://example.com/guide/index.html")),
            "https://example.com/guide/next.html"
        );
    }

    #[test]
    fn clicked_fragment_only_link_resolves_to_same_document_url() {
        // HTML 链接语义：fragment-only = 同文档导航，解析为「base + 新 fragment」，
        // 不得落入 normalize_url 的搜索兜底。
        assert_eq!(
            resolve_clicked_link_url("#compatibility", Some("https://example.com/en-US/docs/Web")),
            "https://example.com/en-US/docs/Web#compatibility"
        );
    }

    #[test]
    fn clicked_fragment_link_replaces_existing_fragment() {
        // WHATWG URL：新 fragment 取代 base 既有 fragment。
        assert_eq!(
            resolve_clicked_link_url("#intro", Some("https://example.com/page.html#other")),
            "https://example.com/page.html#intro"
        );
    }

    #[test]
    fn clicked_relative_link_with_fragment_resolves_against_base() {
        assert_eq!(
            resolve_clicked_link_url(
                "other.html#frag",
                Some("https://example.com/dir/page.html"),
            ),
            "https://example.com/dir/other.html#frag"
        );
    }

    #[test]
    fn load_system_fonts_loads_primary() {
        let mut loader = FontLoader::new();
        assert!(
            load_system_fonts(&mut loader).is_some(),
            "expected at least one Chrome UI font on this platform"
        );
    }

    #[test]
    fn parse_gnome_color_scheme_prefers_dark() {
        assert_eq!(
            parse_gnome_color_scheme_stdout("'prefer-dark'\n"),
            Some(PrefersColorSchemeValue::Dark)
        );
    }

    #[test]
    fn parse_gnome_color_scheme_prefers_light_and_default() {
        assert_eq!(
            parse_gnome_color_scheme_stdout("'prefer-light'\n"),
            Some(PrefersColorSchemeValue::Light)
        );
        assert_eq!(
            parse_gnome_color_scheme_stdout("'default'\n"),
            Some(PrefersColorSchemeValue::Light)
        );
    }

    #[test]
    fn parse_gnome_color_scheme_unrecognized_returns_none() {
        assert_eq!(parse_gnome_color_scheme_stdout(""), None);
        assert_eq!(parse_gnome_color_scheme_stdout("invalid\n"), None);
    }

    #[test]
    fn resolve_effective_color_scheme_respects_preference() {
        use zero_browser_shell::ColorThemePreference;

        assert_eq!(
            resolve_effective_color_scheme(
                ColorThemePreference::Light,
                Some(winit::window::Theme::Dark),
                PrefersColorSchemeValue::Dark,
            ),
            PrefersColorSchemeValue::Light,
        );
        assert_eq!(
            resolve_effective_color_scheme(
                ColorThemePreference::Auto,
                None,
                PrefersColorSchemeValue::Light,
            ),
            PrefersColorSchemeValue::Light,
        );
    }

    /// 验证浏览器渲染路径消费活跃标签页 WebView 的 ImageCache 绘制 `<img>` 图元
    /// （goal doc DC-13 P1「图片子资源/ImageCache 未贯通」最后消费 hop）。
    ///
    /// 差异法：基线（ImageCache 为空）→ 图片颜色应为 0；填充缓存（键与 engine 生成的
    /// `simple_hash(src)` 一致）后 → 图片颜色应出现 > 0。证明 webview ImageCache 经
    /// 浏览器 render 路径传入渲染器并被消费。
    #[test]
    #[serial]
    fn render_path_consumes_webview_image_cache() {
        use zero_engine::RenderPipeline;
        use zero_render_foundation::image_cache::ImageData;

        let mut app = BrowserApp::new(RenderMode::Cpu);
        app.tabs.disable_multiprocess_for_test();
        app.new_tab(None);
        let tab_id = app.shell.active_tab_id().expect("active tab");

        let src = "r215-wiring.png";
        let html = format!(
            "<img src=\"{src}\" style=\"display:block;width:40px;height:40px\">"
        );

        // 同步 engine 渲染，避免并行测试下 worker 时序干扰；仍走 browser render 路径验证 ImageCache。
        let mut pipeline = RenderPipeline::new(800.0, 600.0);
        let result = pipeline.render_html(&html, "");
        let image_key = result
            .primitives()
            .images
            .first()
            .expect("engine should emit image primitive for <img>")
            .image_key
            .clone();

        app.tabs.ensure_tab(tab_id);
        if let Some(snap) = app.tabs.snapshot_mut(tab_id) {
            snap.last_render = Some(crate::tab_snapshot::PageRenderResult {
                primitives: result.primitives().clone(),
                dirty_rects: result.display_list.dirty_rects.clone(),
            });
            snap.loading = false;
            snap.document_height = pipeline.document_height();
        }

        // 区别于 chrome UI 与白色背景的鲜明颜色
        let (pr, pg, pb, pa) = (220u8, 30, 180, 255);
        let pixels = [pr, pg, pb, pa].repeat(40 * 40);
        let img = ImageData::from_rgba(pixels, 40, 40).unwrap();

        // 基线：ImageCache 为空 → 缓存 miss → 图片不被绘制 → 该颜色计数为 0
        let fb0 = app.render_full_scene_with_webview_for_test(800, 600);
        let count0 = count_color(&fb0, pr, pg, pb, pa);
        assert_eq!(count0, 0, "baseline: image color must be absent when cache empty");

        let count1 = {
            app.tabs
                .image_cache_mut(tab_id)
                .expect("tab snapshot")
                .insert_with_key(image_key, img);
            let fb1 = app.render_full_scene_with_webview_for_test(800, 600);
            count_color(&fb1, pr, pg, pb, pa)
        };
        assert!(
            count1 > 0,
            "after populating cache, image color must be drawn (got 0 pixels)"
        );
    }

    /// 右键菜单打开时，页面文字不得绘制在菜单背景之上（`render_full_scene` ui_glyphs / overlay 顺序）。
    #[ignore = "macOS CI flaky (context menu rendering timing)"]
    #[test]
    fn context_menu_covers_page_glyphs_in_full_scene() {
        use zero_engine::RenderPipeline;

        let mut app = BrowserApp::new(RenderMode::Cpu);
        app.physical_size = (1280, 900);
        app.scale_factor = 1.0;

        let tab_id = app.shell.active_tab_id().expect("active tab");

        let (cx, cy, cw, ch) = app.page_content_rect();
        let mut pipeline = RenderPipeline::new(cw, ch);
        let result = pipeline.render_html(
            "<html><body style='margin:0;background:#fff;padding-top:40px'><p style='font-size:20px;line-height:24px;color:#000;margin:0'>\
             Black page text under context menu overlay regression padding\
             Black page text under context menu overlay regression padding\
             </p></body></html>",
            "",
        );
        assert!(
            !result.primitives().glyphs.is_empty(),
            "engine should emit page text glyphs for overlap regression"
        );

        app.inject_tab_render_for_test(
            tab_id,
            crate::tab_snapshot::PageRenderResult {
                primitives: result.primitives().clone(),
                dirty_rects: result.display_list.dirty_rects.clone(),
            },
            pipeline.document_height().unwrap_or(ch),
        );
        let engine_glyph_count = app
            .tabs
            .last_render(tab_id)
            .map(|r| r.primitives.glyphs.len())
            .unwrap_or(0);
        assert!(
            engine_glyph_count > 100,
            "injected snapshot should carry page glyphs (got {engine_glyph_count})"
        );

        let menu_x = cx + 24.0;
        let menu_y = cy + 24.0;
        let menu_w = 200_u32;
        let menu_h = 224_u32;

        let fb_plain = app.render_full_scene_with_webview_for_test(1280, 900);
        let black_before = count_rect_pixels(&fb_plain, menu_x, menu_y, menu_w, menu_h, is_near_black);
        assert!(
            black_before > 80,
            "page should render black glyphs under future menu rect (got {black_before}, engine_glyphs={engine_glyph_count})"
        );

        app.show_context_menu_for_test(menu_x, menu_y);
        assert!(app.build_scene_for_test(1280, 900).2.iter().any(|f| {
            f.color == app.chrome_palette().context_menu_bg
        }));

        let fb_menu = app.render_full_scene_with_webview_for_test(1280, 900);
        let black_after = count_rect_pixels(&fb_menu, menu_x, menu_y, menu_w, menu_h, is_near_black);
        let white_after = count_rect_pixels(&fb_menu, menu_x, menu_y, menu_w, menu_h, is_near_white);

        assert!(
            black_after < black_before / 3,
            "menu overlay should hide most page text (before={black_before}, after={black_after})"
        );
        assert!(
            white_after > black_before / 2,
            "menu background should dominate overlap region (white={white_after}, page_black={black_before})"
        );
    }

    fn count_rect_pixels(
        fb: &zero_render_foundation::surface::FrameBuffer,
        x0: f32,
        y0: f32,
        w: u32,
        h: u32,
        pred: fn(u8, u8, u8) -> bool,
    ) -> usize {
        let x_start = x0.round().max(0.0) as u32;
        let y_start = y0.round().max(0.0) as u32;
        let x_end = (x_start + w).min(fb.width);
        let y_end = (y_start + h).min(fb.height);
        (y_start..y_end)
            .flat_map(|y| (x_start..x_end).map(move |x| (x, y)))
            .filter(|(x, y)| {
                let p = fb.get_pixel(*x, *y);
                pred(p[0], p[1], p[2])
            })
            .count()
    }

    fn is_near_black(r: u8, g: u8, b: u8) -> bool {
        r < 48 && g < 48 && b < 48
    }

    fn is_near_white(r: u8, g: u8, b: u8) -> bool {
        r > 240 && g > 240 && b > 240
    }

    /// 统计 FrameBuffer 中精确匹配某 RGBA 颜色的像素数。
    fn count_color(
        fb: &zero_render_foundation::surface::FrameBuffer,
        r: u8,
        g: u8,
        b: u8,
        a: u8,
    ) -> usize {
        (0..fb.height)
            .flat_map(|y| (0..fb.width).map(move |x| (x, y)))
            .filter(|(x, y)| {
                let p = fb.get_pixel(*x, *y);
                p[0] == r && p[1] == g && p[2] == b && p[3] == a
            })
            .count()
    }
}

#[cfg(test)]
mod menu_fade_pump_tests {
    use super::*;

    /// T28-P37 R2（TV3 返修）：渐入泵帧判据边界组合——首帧未上屏不在泵窗、
    /// drawn 达 1.0 即出窗、渐入中关菜单立即出窗，与 tick_menu_fade 终止一致。
    #[test]
    fn menu_fade_pumping_predicate_boundary_combinations() {
        let mut app = BrowserApp::new(RenderMode::Cpu);
        assert!(!app.menu_fade_pumping(), "菜单未开不在泵窗");
        app.context_menu.visible = true;
        assert!(!app.menu_fade_pumping(), "起表前条带照常重放");
        app.menu_anim_start = Some(Instant::now());
        assert!(!app.menu_fade_pumping(), "首帧未上屏（drawn=None）不在泵窗");
        app.menu_anim_drawn_opacity = Some(0.0);
        assert!(app.menu_fade_pumping(), "首帧已上屏进入泵窗");
        app.menu_anim_drawn_opacity = Some(0.5);
        assert!(app.menu_fade_pumping(), "渐入中持续泵帧");
        app.menu_anim_drawn_opacity = Some(1.0);
        assert!(!app.menu_fade_pumping(), "完成帧上屏即出窗，条带恢复");
        app.menu_anim_drawn_opacity = Some(0.5);
        app.context_menu.visible = false;
        assert!(!app.menu_fade_pumping(), "渐入中关菜单立即出窗");
        app.context_menu.visible = true;
        app.menu_anim_start = None;
        assert!(!app.menu_fade_pumping(), "时钟未起表不在泵窗");
    }
}
