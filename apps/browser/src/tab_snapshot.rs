//! 标签页渲染快照 — UI 线程只读合成，不触碰 WebView 内部状态。

use zero_engine::HitTestCache;
use zero_render_foundation::image_cache::{ImageCache, ImageData, ImageKey};
use zero_render_foundation::primitive::{RenderPrimitives, TextControlBoundary};

/// Browser 进程从 renderer IPC 还原的页面绘制结果。
///
/// 这不是 `WebViewRenderResult` 的别名：Browser 只消费跨进程绘制快照，页面
/// pipeline 及其计时数据只存在于 `zero-renderer` 中。
#[derive(Debug, Clone)]
pub struct PageRenderResult {
    /// 本帧图元。
    pub primitives: RenderPrimitives,
    /// 本帧脏区域；空值表示完整帧。
    pub dirty_rects: Vec<(f32, f32, f32, f32)>,
}

/// Browser 已接收并提交给 compositor 的最新页面帧标识。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CompositorSubmission {
    /// Renderer surface 标识。
    pub surface_id: u64,
    /// 导航世代。
    pub navigation_epoch: u64,
    /// Renderer 帧序号。
    pub frame_id: u64,
}

/// Browser 可显示的最新 compositor RGBA 位图。
///
/// RGBA 字节由同一 [`TabSnapshot`] 的 `image_cache` 持有，`image_key` 指向该缓存，
/// 从 compositor 接收后只发生一次所有权移动。
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CompositorFrame {
    /// Renderer surface 标识。
    pub surface_id: u64,
    /// 导航世代。
    pub navigation_epoch: u64,
    /// Renderer 帧序号。
    pub frame_id: u64,
    /// 位图宽度（像素）。
    pub width: u32,
    /// 位图高度（像素）。
    pub height: u32,
    /// RGBA 位图在当前 Tab 图片缓存中的键。
    pub image_key: ImageKey,
    /// Linux：GPU 直接导入（跳过 image_cache CPU 上传）。
    #[cfg(target_os = "linux")]
    pub gpu_direct: bool,
}

/// Linux compositor dma-buf 待 GPU 导入。
#[cfg(target_os = "linux")]
pub struct CompositorDmabufPending {
    pub fd: std::os::fd::OwnedFd,
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub drm_fourcc: u32,
    pub drm_modifier: u64,
}

/// 标签页在 UI 线程上的只读快照。
#[derive(Default)]
pub struct TabSnapshot {
    /// 最近一次渲染图元。
    pub last_render: Option<PageRenderResult>,
    /// 完整帧的下载字体，供 browser 本地滚动/legacy 回退消费。
    pub font_payloads: Vec<zero_protocol::IpcFontPayload>,
    /// 文本控件 caret 边界交互元数据（compositor 模式也保留）。
    pub text_control_boundaries: Vec<TextControlBoundary>,
    /// 图片子资源缓存（绘制 `<img>` 时消费）。
    pub image_cache: ImageCache,
    /// 文档布局高度（CSS 逻辑像素）。
    pub document_height: Option<f32>,
    /// 已绘制内容的高度估计（CSS 逻辑像素）。
    ///
    /// 布局树可能包含尚未被当前绘制管线输出的定位后代；浏览器用该值限制
    /// 根滚动范围，避免滚进没有任何可呈现图元的空白区域。
    pub painted_content_height: Option<f32>,
    /// 文档内容宽度估计（CSS 逻辑像素，图元下界）。
    ///
    /// 性能门禁优化 S3（2026-08-08）：在快照到达时计算一次并缓存，
    /// 避免 `document_size_physical` 在每次 mousemove/wheel 上对全部图元
    /// 做 O(P) 扫描（旧实现 `primitives_content_width` 每事件扫全量 fills+glyphs+images）。
    pub document_width: Option<f32>,
    /// 是否仍在加载。
    pub loading: bool,
    /// 初始文档资源加载已结束；不同于首帧可交互的 loading=false。
    pub resources_settled: bool,
    /// 页面标题。
    pub title: Option<String>,
    /// Title changed since the last browser poll.
    pub title_dirty: bool,
    /// 当前 URL。
    pub url: Option<String>,
    /// 最近一次渲染使用的 HTML 源码。
    pub html_source: Option<String>,
    /// 主线程命中测试数据（与 `last_render` 同帧）。
    pub hit_test: Option<std::sync::Arc<HitTestCache>>,
    /// 导航世代：每次 `begin_navigation` 递增，用于丢弃 stale ViewPainted。
    pub navigation_epoch: u64,
    /// 当前导航内的 Document 世代。
    pub document_generation: u64,
    /// 已提交给 compositor 的最新页面帧。
    pub compositor_submission: Option<CompositorSubmission>,
    /// compositor 已完成且可显示的最新页面位图。
    pub compositor_frame: Option<CompositorFrame>,
    /// compositor 合成的全窗口 present 位图（RFC 4.4-S3；`ZW_COMPOSITOR_PRESENT=1`）。
    pub compositor_present: Option<CompositorFrame>,
    /// compositor 回读的滚动偏移（RFC 4.2；异步滚动默认开时用于显示）。
    pub compositor_scroll: Option<(f32, f32)>,
    /// M2-S1d：最近采纳 compositor 帧报告的动画活跃标志——为真时帧轮询每 tick
    /// 主动发 Get 采样（renderer 主线程被阻塞期间合成器仍持续出帧）。
    pub compositor_animations_active: bool,
    /// M3-S1c：worker canvas patch 存活标志——Register 中继置位、Destroy 清除，
    /// 为真时帧轮询每 tick 主动发 Get（主线程阻塞期贴片持续呈现的拉取驱动）。
    pub compositor_patches_active: bool,
    /// DC-2/M3：动画 keep-alive 自举探测已覆盖的提交 frame 代。`animations_active`
    /// 的唯一产生源是 Get 响应采样，而常态 Get 的唯一发起方 keep-alive 又以该标志
    /// 为前置（自举死锁），故每个新提交代探测一次 Get 启动采样链。
    pub compositor_anim_probe_frame: Option<u64>,
    /// Linux：待 Browser GPU 导入的 compositor dma-buf。
    #[cfg(target_os = "linux")]
    pub compositor_dmabuf: Option<CompositorDmabufPending>,
}

impl TabSnapshot {
    /// 从 WebView 状态构建快照（仅保留给进程内 worker 测试）。
    #[cfg(any(test, feature = "test-support"))]
    pub fn from_webview(wv: &zero_webview::WebView) -> Self {
        let html = wv.html_content();
        let last_render = wv.last_render().cloned();
        let text_control_boundaries = last_render
            .as_ref()
            .map(|render| render.primitives.text_control_boundaries.clone())
            .unwrap_or_default();
        Self {
            document_width: last_render
                .as_ref()
                .map(|r| crate::page_scroll::primitives_content_width(&r.primitives)),
            painted_content_height: last_render
                .as_ref()
                .map(|r| crate::page_scroll::primitives_content_height(&r.primitives)),
            last_render: last_render.map(|render| PageRenderResult {
                primitives: render.primitives,
                dirty_rects: render.dirty_rects,
            }),
            text_control_boundaries,
            image_cache: wv.snapshot_image_cache(),
            document_height: wv.document_height(),
            loading: wv.is_loading(),
            resources_settled: !wv.is_loading(),
            title: wv.title().map(str::to_string),
            title_dirty: false,
            url: wv.url().map(str::to_string),
            html_source: if html.is_empty() { None } else { Some(html.to_string()) },
            hit_test: wv.build_hit_test_cache(),
            navigation_epoch: 0,
            document_generation: 1,
            font_payloads: Vec::new(),
            compositor_submission: None,
            compositor_frame: None,
            compositor_present: None,
            compositor_scroll: None,
            compositor_animations_active: false,
            compositor_patches_active: false,
            compositor_anim_probe_frame: None,
            #[cfg(target_os = "linux")]
            compositor_dmabuf: None,
        }
    }

    /// 导航开始：丢弃上一页绘制结果，避免 compositor 继续显示 stale 帧。
    pub fn begin_navigation(&mut self, url: String) {
        self.navigation_epoch = self.navigation_epoch.wrapping_add(1);
        self.document_generation = 0;
        self.clear_paint();
        self.loading = true;
        self.title = None;
        self.title_dirty = false;
        self.url = Some(url);
    }

    /// 清除 paint 与命中数据（保留 url/title/loading 由调用方设置）。
    pub fn clear_paint(&mut self) {
        self.resources_settled = false;
        self.last_render = None;
        self.font_payloads.clear();
        self.text_control_boundaries.clear();
        self.compositor_submission = None;
        self.compositor_frame = None;
        self.compositor_present = None;
        self.compositor_scroll = None;
        self.compositor_animations_active = false;
        self.compositor_patches_active = false;
        self.compositor_anim_probe_frame = None;
        self.document_height = None;
        self.document_width = None;
        self.hit_test = None;
        self.html_source = None;
        self.image_cache.clear();
    }

    /// 丢掉 compositor 位图条目，保留 renderer 注入的页面 `<img>` 像素。
    ///
    /// 滚动偏移尚未确认时，窗口用 `last_render` 画页面图片。提交 compositor
    /// 帧时若清空整张缓存，回退帧会缺图，停下后再随视口位图恢复。
    fn drop_compositor_bitmaps_from_cache(&mut self) {
        if let Some(present) = self.compositor_present.as_ref() {
            let key = present.image_key.clone();
            self.image_cache.remove(&key);
        }
        if let Some(frame) = self.compositor_frame.as_ref() {
            #[cfg(target_os = "linux")]
            let placeholder = frame.gpu_direct && frame.image_key.0 == u64::MAX;
            #[cfg(not(target_os = "linux"))]
            let placeholder = false;
            if !placeholder {
                let key = frame.image_key.clone();
                self.image_cache.remove(&key);
            }
        }
    }

    /// 清除 compositor 提交和完成位图，保留 legacy 页面快照与页面图片缓存。
    pub fn clear_compositor_state(&mut self) {
        self.drop_compositor_bitmaps_from_cache();
        self.compositor_submission = None;
        self.compositor_frame = None;
        self.compositor_present = None;
        self.compositor_scroll = None;
    }

    /// 是否将 `last_render` 合成到屏幕（loading 期间即使有帧也不绘制 stale 内容）。
    pub fn should_composite_paint(&self) -> bool {
        self.last_render.is_some() && !self.loading
    }

    /// 记录准备提交给 compositor 的 renderer 帧；拒绝错误世代和倒序帧。
    pub fn record_compositor_submission(&mut self, submission: CompositorSubmission) -> bool {
        if submission.navigation_epoch != self.navigation_epoch {
            return false;
        }
        if let Some(current) = self.compositor_submission
            && current.surface_id == submission.surface_id
            && current.navigation_epoch == submission.navigation_epoch
            && current.frame_id >= submission.frame_id
        {
            return false;
        }
        self.compositor_submission = Some(submission);
        true
    }

    /// 接收 compositor 完成位图；只接受当前导航代且不旧于当前显示帧的结果。
    ///
    /// 提交匹配按「同 surface 同 epoch 且不新于已记录提交」判定而非严格等值：
    /// compositor Get 是「拉最新 front」语义，响应帧号可旧于浏览器已记录的最新提交
    /// （持续发布页面 rAF 泵不断推进 recorded submission，严格等值令每次采纳都按
    /// stale 拒收，loading 永不清除——P17c 首帧白屏根因）。跨 epoch 陈旧帧与
    /// 旧于已显示帧的防线保留在后一子句。
    pub fn commit_compositor_frame(
        &mut self,
        submission: CompositorSubmission,
        width: u32,
        height: u32,
        rgba: Vec<u8>,
        scroll_x: f32,
        scroll_y: f32,
    ) -> bool {
        if !self.compositor_submission.is_some_and(|recorded| {
            recorded.surface_id == submission.surface_id
                && recorded.navigation_epoch == submission.navigation_epoch
                && submission.frame_id <= recorded.frame_id
        }) || self.compositor_frame.as_ref().is_some_and(|current| {
            current.surface_id == submission.surface_id
                && (current.navigation_epoch, current.frame_id) > (submission.navigation_epoch, submission.frame_id)
        }) {
            return false;
        }
        let Ok(image) = ImageData::from_rgba(rgba, width, height) else {
            return false;
        };
        self.drop_compositor_bitmaps_from_cache();
        let image_key = self.image_cache.insert_unique(image);
        self.compositor_present = None;
        self.compositor_frame = Some(CompositorFrame {
            surface_id: submission.surface_id,
            navigation_epoch: submission.navigation_epoch,
            frame_id: submission.frame_id,
            width,
            height,
            image_key,
            #[cfg(target_os = "linux")]
            gpu_direct: false,
        });
        self.compositor_scroll = Some((scroll_x, scroll_y));
        true
    }

    /// Linux：接收 compositor dma-buf（GPU 导入路径）。
    ///
    /// `shadow_rgba`：dmabuf 的 CPU 影子副本——headless GPU 捕获渲染器（冒烟/
    /// parity 采集）没有导入纹理，需回退位图绘制；窗口渲染仍走 compositor_import，
    /// 不双绘。`None` 时保留占位键（gpu_direct 帧在捕获场景外不消费位图）。
    #[cfg(target_os = "linux")]
    #[allow(clippy::too_many_arguments)]
    pub fn commit_compositor_dmabuf(
        &mut self,
        submission: CompositorSubmission,
        width: u32,
        height: u32,
        scroll_x: f32,
        scroll_y: f32,
        dmabuf: CompositorDmabufPending,
        shadow_rgba: Option<Vec<u8>>,
    ) -> bool {
        if !self.compositor_submission.is_some_and(|recorded| {
            recorded.surface_id == submission.surface_id
                && recorded.navigation_epoch == submission.navigation_epoch
                && submission.frame_id <= recorded.frame_id
        }) || self.compositor_frame.as_ref().is_some_and(|current| {
            current.surface_id == submission.surface_id
                && (current.navigation_epoch, current.frame_id) >= (submission.navigation_epoch, submission.frame_id)
        }) {
            return false;
        }
        self.drop_compositor_bitmaps_from_cache();
        let image_key = shadow_rgba
            .and_then(|rgba| {
                zero_render_foundation::image_cache::ImageData::from_rgba(rgba, width, height)
                    .ok()
                    .map(|image| self.image_cache.insert_unique(image))
            })
            .unwrap_or_else(|| ImageKey::new(u64::MAX));
        self.compositor_present = None;
        self.compositor_frame = Some(CompositorFrame {
            surface_id: submission.surface_id,
            navigation_epoch: submission.navigation_epoch,
            frame_id: submission.frame_id,
            width,
            height,
            image_key,
            gpu_direct: true,
        });
        self.compositor_dmabuf = Some(dmabuf);
        self.compositor_scroll = Some((scroll_x, scroll_y));
        true
    }

    /// 取走待导入 dma-buf（每帧消费一次）。
    #[cfg(target_os = "linux")]
    pub fn take_compositor_dmabuf(&mut self) -> Option<CompositorDmabufPending> {
        self.compositor_dmabuf.take()
    }

    /// 接收 compositor 全窗口 present 位图；须与当前 page surface 匹配。
    pub fn commit_compositor_present_frame(
        &mut self,
        page_surface_id: u64,
        width: u32,
        height: u32,
        rgba: Vec<u8>,
    ) -> bool {
        let Some(page) = self.compositor_frame.as_ref() else {
            return false;
        };
        if page.surface_id != page_surface_id {
            return false;
        }
        let Ok(image) = ImageData::from_rgba(rgba, width, height) else {
            return false;
        };
        if let Some(previous) = self.compositor_present.take() {
            self.image_cache.remove(&previous.image_key);
        }
        let image_key = self.image_cache.insert_unique(image);
        self.compositor_present = Some(CompositorFrame {
            surface_id: page_surface_id,
            navigation_epoch: page.navigation_epoch,
            frame_id: page.frame_id,
            width,
            height,
            image_key,
            #[cfg(target_os = "linux")]
            gpu_direct: false,
        });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zero_render_foundation::color::Color;
    use zero_render_foundation::geometry::Rect;
    use zero_render_foundation::image_cache::{ImageData, ImageKey};
    use zero_render_foundation::primitive::{FillPrimitive, RenderPrimitives};

    fn blue_render() -> PageRenderResult {
        PageRenderResult {
            primitives: RenderPrimitives {
                fills: vec![FillPrimitive {
                    rect: Rect::new(0.0, 0.0, 10.0, 10.0),
                    color: Color::rgb(0, 0, 255),
                }],
                ..RenderPrimitives::new()
            },
            dirty_rects: Vec::new(),
        }
    }

    #[test]
    fn begin_navigation_clears_paint_and_sets_loading() {
        let mut snap = TabSnapshot {
            last_render: Some(blue_render()),
            resources_settled: true,
            font_payloads: vec![zero_protocol::IpcFontPayload {
                font_id: 42,
                face_index: 0,
                data: vec![1],
            }],
            loading: false,
            url: Some("https://old.example".into()),
            ..Default::default()
        };

        snap.begin_navigation("https://new.example".into());
        assert_eq!(snap.navigation_epoch, 1);

        assert!(snap.last_render.is_none());
        assert!(!snap.resources_settled);
        assert!(snap.font_payloads.is_empty());
        assert!(snap.loading);
        assert!(!snap.should_composite_paint());
        assert_eq!(snap.url.as_deref(), Some("https://new.example"));
    }

    #[test]
    fn should_composite_paint_false_while_loading_even_with_frame() {
        let snap = TabSnapshot {
            last_render: Some(blue_render()),
            loading: true,
            ..Default::default()
        };
        assert!(!snap.should_composite_paint());
    }

    #[test]
    fn clear_paint_removes_render_but_not_url() {
        let mut snap = TabSnapshot {
            last_render: Some(blue_render()),
            url: Some("https://example.com".into()),
            ..Default::default()
        };
        snap.clear_paint();
        assert!(snap.last_render.is_none());
        assert_eq!(snap.url.as_deref(), Some("https://example.com"));
        // DC-2/M3：导航清 paint 时自举探测标记一并复位，新页面从首提交重新探测。
        snap.compositor_anim_probe_frame = Some(9);
        snap.clear_paint();
        assert_eq!(snap.compositor_anim_probe_frame, None);
    }

    #[test]
    fn compositor_frame_accepts_lagging_then_latest_and_rejects_older_than_shown() {
        // P17c：compositor Get 是「拉最新 front」语义，响应帧号可旧于已记录提交
        // （持续发布页面 recorded submission 随 IPC 前进，严格等值令每次采纳按
        // stale 拒收、loading 永不清除——首帧白屏根因）。当前代滞后帧须采纳；
        // 旧于已显示帧（回退）与跨代帧仍拒收。
        let mut snap = TabSnapshot {
            navigation_epoch: 3,
            ..Default::default()
        };
        let first = CompositorSubmission {
            surface_id: 41,
            navigation_epoch: 3,
            frame_id: 7,
        };
        let latest = CompositorSubmission { frame_id: 8, ..first };
        let foreign_epoch = CompositorSubmission {
            navigation_epoch: 2,
            ..first
        };
        assert!(snap.record_compositor_submission(first));
        assert!(snap.record_compositor_submission(latest));
        // 滞后响应（Get(7) 数据到达时已记录 8）：当前代采纳——P17c 主钉。
        assert!(snap.commit_compositor_frame(first, 1, 1, vec![255, 0, 0, 255], 0.0, 0.0));
        assert!(snap.commit_compositor_frame(latest, 1, 1, vec![0, 0, 255, 255], 0.0, 0.0));
        // 已显示 8 后再提交 7：旧于当前显示帧，拒收（防回退）。
        assert!(!snap.commit_compositor_frame(first, 1, 1, vec![255, 0, 0, 255], 0.0, 0.0));
        // 跨导航代：拒收（陈旧帧防线上屏）。
        assert!(!snap.commit_compositor_frame(foreign_epoch, 1, 1, vec![255, 0, 0, 255], 0.0, 0.0));

        let frame = snap.compositor_frame.as_ref().unwrap();
        assert_eq!((frame.surface_id, frame.navigation_epoch, frame.frame_id), (41, 3, 8));
        assert_eq!(snap.image_cache.get(&frame.image_key).unwrap().pixels, [0, 0, 255, 255]);
    }

    #[test]
    fn compositor_frame_accepts_refreshed_pixels_for_the_same_submission() {
        let mut snap = TabSnapshot {
            navigation_epoch: 3,
            ..Default::default()
        };
        let submission = CompositorSubmission {
            surface_id: 41,
            navigation_epoch: 3,
            frame_id: 8,
        };
        assert!(snap.record_compositor_submission(submission));
        assert!(snap.commit_compositor_frame(submission, 1, 1, vec![255, 0, 0, 255], 0.0, 0.0));

        // 滚动不生成新的 renderer 帧；合成器重绘后须能替换相同 submission 的位图。
        assert!(snap.commit_compositor_frame(submission, 1, 1, vec![0, 0, 255, 255], 0.0, 0.0));
        let frame = snap.compositor_frame.as_ref().unwrap();
        assert_eq!(snap.image_cache.get(&frame.image_key).unwrap().pixels, [0, 0, 255, 255]);
    }

    #[test]
    fn compositor_present_replacement_keeps_pixel_memory_bounded() {
        const PAGE_WIDTH: u32 = 1280;
        const PAGE_HEIGHT: u32 = 720;
        const PRESENT_WIDTH: u32 = 1920;
        const PRESENT_HEIGHT: u32 = 1080;
        const REPLACEMENTS: u8 = 8;

        let mut snap = TabSnapshot {
            navigation_epoch: 3,
            ..Default::default()
        };
        let submission = CompositorSubmission {
            surface_id: 41,
            navigation_epoch: 3,
            frame_id: 8,
        };
        assert!(snap.record_compositor_submission(submission));
        assert!(snap.commit_compositor_frame(
            submission,
            PAGE_WIDTH,
            PAGE_HEIGHT,
            vec![0; PAGE_WIDTH as usize * PAGE_HEIGHT as usize * 4],
            0.0,
            0.0,
        ));

        for pixel in 0..REPLACEMENTS {
            assert!(snap.commit_compositor_present_frame(
                submission.surface_id,
                PRESENT_WIDTH,
                PRESENT_HEIGHT,
                vec![pixel; PRESENT_WIDTH as usize * PRESENT_HEIGHT as usize * 4],
            ));
        }

        let retained_limit =
            (PAGE_WIDTH as usize * PAGE_HEIGHT as usize + PRESENT_WIDTH as usize * PRESENT_HEIGHT as usize) * 4;
        assert_eq!(snap.image_cache.len(), 2, "只应保留页面帧和最新 present 帧");
        assert_eq!(snap.image_cache.total_bytes(), retained_limit);
        let present = snap.compositor_present.as_ref().unwrap();
        assert_eq!(
            snap.image_cache.get(&present.image_key).unwrap().pixels[0],
            REPLACEMENTS - 1
        );
    }

    #[test]
    fn compositor_frames_are_isolated_per_tab_snapshot() {
        let mut first = TabSnapshot {
            navigation_epoch: 1,
            ..Default::default()
        };
        let mut second = TabSnapshot {
            navigation_epoch: 1,
            ..Default::default()
        };
        let first_key = CompositorSubmission {
            surface_id: 10,
            navigation_epoch: 1,
            frame_id: 1,
        };
        let second_key = CompositorSubmission {
            surface_id: 20,
            navigation_epoch: 1,
            frame_id: 1,
        };
        assert!(first.record_compositor_submission(first_key));
        assert!(second.record_compositor_submission(second_key));
        assert!(first.commit_compositor_frame(first_key, 1, 1, vec![255, 0, 0, 255], 0.0, 0.0));
        assert!(second.commit_compositor_frame(second_key, 1, 1, vec![0, 255, 0, 255], 0.0, 0.0));

        assert_eq!(first.compositor_frame.as_ref().unwrap().surface_id, 10);
        assert_eq!(second.compositor_frame.as_ref().unwrap().surface_id, 20);
        let first_frame = first.compositor_frame.as_ref().unwrap();
        let second_frame = second.compositor_frame.as_ref().unwrap();
        assert_eq!(first.image_cache.get(&first_frame.image_key).unwrap().pixels[0], 255);
        assert_eq!(second.image_cache.get(&second_frame.image_key).unwrap().pixels[1], 255);
    }

    #[test]
    fn compositor_state_clear_preserves_legacy_render() {
        let mut snap = TabSnapshot {
            navigation_epoch: 1,
            last_render: Some(blue_render()),
            ..Default::default()
        };
        let submission = CompositorSubmission {
            surface_id: 8,
            navigation_epoch: 1,
            frame_id: 2,
        };
        assert!(snap.record_compositor_submission(submission));
        assert!(snap.commit_compositor_frame(submission, 1, 1, vec![1, 2, 3, 4], 0.0, 0.0));

        snap.clear_compositor_state();

        assert!(snap.compositor_submission.is_none());
        assert!(snap.compositor_frame.is_none());
        assert!(snap.last_render.is_some());
    }

    /// 滚动回退要画 `last_render` 里的 `<img>`。提交 compositor 视口位图时
    /// 不能把页面图片缓存一起清掉，否则 morning.work 的 RSS 图标会在滚动中消失。
    #[test]
    fn compositor_commit_keeps_page_images_for_scroll_fallback() {
        let mut snap = TabSnapshot {
            navigation_epoch: 3,
            ..Default::default()
        };
        // 页面 `<img>` 用 `simple_hash(src)`，可能等于 compositor 顺序键起点 0。
        let page_key = ImageKey::new(0);
        let page_image = ImageData::from_rgba(vec![9, 8, 7, 255], 1, 1).expect("page image");
        snap.image_cache.insert_with_key(page_key.clone(), page_image);

        let submission = CompositorSubmission {
            surface_id: 41,
            navigation_epoch: 3,
            frame_id: 8,
        };
        assert!(snap.record_compositor_submission(submission));
        assert!(snap.commit_compositor_frame(submission, 1, 1, vec![0, 0, 255, 255], 0.0, 0.0));
        assert_eq!(
            snap.image_cache.get(&page_key).map(|image| image.pixels.clone()),
            Some(vec![9, 8, 7, 255]),
            "page image pixels must survive compositor viewport commit"
        );
        let first_frame_key = snap.compositor_frame.as_ref().unwrap().image_key.clone();
        assert_ne!(first_frame_key, page_key);

        assert!(snap.commit_compositor_frame(submission, 1, 1, vec![255, 0, 0, 255], 80.0, 0.0));
        assert!(
            snap.image_cache.get(&page_key).is_some(),
            "replacing the compositor bitmap must not drop page images"
        );
        assert!(
            snap.image_cache.get(&first_frame_key).is_none(),
            "the previous compositor bitmap should be released"
        );
        let frame = snap.compositor_frame.as_ref().unwrap();
        assert_eq!(snap.image_cache.get(&frame.image_key).unwrap().pixels, [255, 0, 0, 255]);

        snap.clear_compositor_state();
        assert!(
            snap.image_cache.get(&page_key).is_some(),
            "leaving compositor mode must keep page images for last_render fallback"
        );
    }

    /// present 位图也走顺序键。若撞上页面 `simple_hash(src)`，会盖掉 `<img>`。
    #[test]
    fn compositor_present_keeps_page_images_when_sequential_key_collides() {
        let mut snap = TabSnapshot {
            navigation_epoch: 3,
            ..Default::default()
        };
        let page_key = ImageKey::new(0);
        snap.image_cache.insert_with_key(
            page_key.clone(),
            ImageData::from_rgba(vec![9, 8, 7, 255], 1, 1).expect("page image"),
        );
        let submission = CompositorSubmission {
            surface_id: 41,
            navigation_epoch: 3,
            frame_id: 8,
        };
        assert!(snap.record_compositor_submission(submission));
        assert!(snap.commit_compositor_frame(submission, 1, 1, vec![0, 0, 255, 255], 0.0, 0.0));
        assert!(snap.commit_compositor_present_frame(submission.surface_id, 1, 1, vec![1, 2, 3, 255]));
        assert_eq!(
            snap.image_cache.get(&page_key).map(|image| image.pixels.clone()),
            Some(vec![9, 8, 7, 255]),
            "present bitmap must not overwrite page image pixels"
        );
        let present = snap.compositor_present.as_ref().unwrap();
        assert_ne!(present.image_key, page_key);
        assert_eq!(snap.image_cache.get(&present.image_key).unwrap().pixels, [1, 2, 3, 255]);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn commit_compositor_dmabuf_accepts_latest_submission() {
        use std::os::fd::{FromRawFd, IntoRawFd};

        let mut snap = TabSnapshot {
            navigation_epoch: 3,
            ..Default::default()
        };
        let first = CompositorSubmission {
            surface_id: 41,
            navigation_epoch: 3,
            frame_id: 7,
        };
        let latest = CompositorSubmission { frame_id: 8, ..first };
        assert!(snap.record_compositor_submission(first));
        assert!(snap.record_compositor_submission(latest));

        let null_fd = std::fs::File::open("/dev/null").expect("open /dev/null");
        let raw_fd = null_fd.into_raw_fd();
        assert!(snap.commit_compositor_dmabuf(
            latest,
            2,
            2,
            0.0,
            0.0,
            CompositorDmabufPending {
                fd: unsafe { std::os::fd::OwnedFd::from_raw_fd(raw_fd) },
                width: 2,
                height: 2,
                stride: 8,
                drm_fourcc: 0x3432_4241,
                drm_modifier: 0,
            },
            // 影子路径：gpu_direct 帧的位图 key 指向缓存中的 RGBA 副本。
            Some(vec![255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 0, 255]),
        ));

        let frame = snap.compositor_frame.as_ref().unwrap();
        assert!(frame.gpu_direct);
        assert!(
            snap.image_cache.get(&frame.image_key).is_some(),
            "影子 RGBA 应以帧位图键入缓存（捕获路径回退绘制）"
        );
        assert_eq!((frame.surface_id, frame.navigation_epoch, frame.frame_id), (41, 3, 8));
        assert!(snap.compositor_dmabuf.is_some());
        assert!(snap.take_compositor_dmabuf().is_some());
    }
}
