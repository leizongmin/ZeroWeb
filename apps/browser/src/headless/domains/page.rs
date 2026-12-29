//! CDP Page 域 — 截图/注入脚本/导航/布局度量/frame 树/隔离 world + 导航事件族 helper。

use std::sync::atomic::Ordering;

use serde_json::Value;
use zero_browser_shell::TabId;
use zero_protocol::message::AutomationValue;
use zero_render_foundation::cpu::render_full_scene;
use zero_render_foundation::font::cache::GlyphCache;
use zero_render_foundation::surface::FrameBuffer;

use crate::headless::HeadlessServer;

use super::remote_object::framebuffer_to_png_base64;
use crate::headless::protocol::{ProtocolError, ServerEvent};
use crate::headless::session::{HeadlessSession, InjectedScript};

/// CDP 预注入脚本 kill-switch：默认 on；`ZW_CDP_PREDOC_SCRIPTS=0` 时 browser 侧不推
/// `PreDocumentScripts` IPC、导航后重放旧行为（renderer 侧同名开关对称忽略登记列表）。
fn pre_document_scripts_enabled() -> bool {
    !matches!(std::env::var("ZW_CDP_PREDOC_SCRIPTS").as_deref(), Ok("0"))
}

/// 导航事件族 iframe 探测脚本（`ExecuteScript` 函数体语义，S9 → 须带 return）。
const NAV_IFRAME_PROBE_SCRIPT: &str = "return String(document.querySelectorAll('iframe').length)";

/// 导航事件族 iframe 探测异步化开关（slice21 eval-wedge 修复）：默认 on——探测求值
/// 有界等待，超界按 0 子帧放弃，不阻塞导航命令；`ZW_CDP_NAV_IFRAME_PROBE_ASYNC=0`
/// 回落旧的无界阻塞探测（kill-switch 回退面，探测结果语义两侧一致）。
fn navigation_iframe_probe_async() -> bool {
    !matches!(std::env::var("ZW_CDP_NAV_IFRAME_PROBE_ASYNC").as_deref(), Ok("0"))
}

impl HeadlessServer {
    /// CDP Page.captureScreenshot — `{"data": "<base64 png>"}` 形状（区别于 BiDi 对象形）；
    /// 支持 clip 裁剪（原始 fb 行级裁剪）。format 仅支持 png（jpeg 编码器未接入）。
    pub(super) fn cmd_page_capture_screenshot(
        &self,
        session: &mut HeadlessSession,
        params: Value,
    ) -> Result<Value, ProtocolError> {
        if let Some(format) = params.get("format").and_then(|v| v.as_str()) {
            if format != "png" {
                return Err(ProtocolError {
                    code: -32601,
                    message: format!("captureScreenshot format '{format}' not implemented (png only)"),
                });
            }
        }
        let fb = self.render_page_framebuffer(session)?;
        let fb = match params.get("clip") {
            Some(clip) => {
                let fx = clip.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0).max(0.0) as u32;
                let fy = clip.get("y").and_then(|v| v.as_f64()).unwrap_or(0.0).max(0.0) as u32;
                let fw = clip.get("width").and_then(|v| v.as_f64()).unwrap_or(0.0).max(0.0) as u32;
                let fh = clip.get("height").and_then(|v| v.as_f64()).unwrap_or(0.0).max(0.0) as u32;
                if fw == 0 || fh == 0 || fx + fw > fb.width || fy + fh > fb.height {
                    return Err(ProtocolError {
                        code: -32602,
                        message: format!(
                            "clip out of bounds: frame {}x{}, clip {}x{} at ({fx},{fy})",
                            fb.width, fb.height, fw, fh
                        ),
                    });
                }
                let mut cropped = Vec::with_capacity((fw * fh * 4) as usize);
                for row in fy..fy + fh {
                    let start = ((row * fb.width) + fx) as usize * 4;
                    cropped.extend_from_slice(&fb.data[start..start + (fw as usize) * 4]);
                }
                FrameBuffer {
                    data: cropped,
                    width: fw,
                    height: fh,
                }
            }
            None => fb,
        };
        Ok(serde_json::json!({ "data": framebuffer_to_png_base64(&fb) }))
    }

    /// Page.addScriptToEvaluateOnNewDocument — 登记并在**当前文档**立即执行；
    /// 后续新文档由 renderer 在页面脚本执行前执行（`PreDocumentScripts` IPC，Chromium
    /// 语义——文档创建时求值）。`ZW_CDP_PREDOC_SCRIPTS=0` 时回落旧行为：导航完成后
    /// browser 侧重放（readyState=complete，时序与 Chromium 相反）。
    pub(super) fn cmd_page_add_script_to_evaluate_on_new_document(
        &self,
        session: &mut HeadlessSession,
        params: Value,
    ) -> Result<Value, ProtocolError> {
        let source = params.get("source").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let world_name = params.get("worldName").and_then(|v| v.as_str()).map(str::to_string);
        let n = self.next_session_id.fetch_add(1, Ordering::SeqCst);
        let identifier = format!("zw-script-{n}");
        // 当前文档立即执行（Chromium 对已加载文档同样生效）；失败不阻塞注册
        let _ = session.execute_script_typed(&source);
        session.injected_scripts.push(InjectedScript {
            identifier: identifier.clone(),
            source,
            world_name,
        });
        // 新文档预注入：推送全量登记列表（renderer 整体替换后逐文档执行）。
        if pre_document_scripts_enabled() {
            let _ = session.send_pre_document_scripts();
        }
        Ok(serde_json::json!({ "identifier": identifier }))
    }

    /// CDP Page.navigate — {frameId, loaderId} 形状；成功后补发导航事件族
    ///（Chromium 时序：frameStartedLoading → frameNavigated → executionContextsCleared
    /// → 新文档 context → domContentEventFired → loadEventFired → frameStoppedLoading），
    /// 并重放 addScriptToEvaluateOnNewDocument 注入脚本。
    pub(super) fn cmd_page_navigate(
        &self,
        session: &mut HeadlessSession,
        cdp_session: Option<&str>,
        params: Value,
        events: &mut Vec<ServerEvent>,
    ) -> Result<Value, ProtocolError> {
        let url = params.get("url").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let frame_id = self.session_frame_id(session, cdp_session);
        let loader_id = format!("zw-loader-{}", self.next_session_id.fetch_add(1, Ordering::SeqCst));

        let nav_params = serde_json::json!({ "url": url });
        let result = self.cmd_navigate(session, nav_params);
        let (success, error_text) = match result {
            Ok(val) => (val.get("success").and_then(|v| v.as_bool()).unwrap_or(false), None),
            Err(err) => (false, Some(err.message)),
        };
        if !success {
            return Ok(serde_json::json!({
                "frameId": frame_id,
                "loaderId": loader_id,
                "errorText": error_text.unwrap_or_else(|| "net::ERR_FAILED".into()),
            }));
        }

        self.emit_navigation_event_family(session, cdp_session, &frame_id, &loader_id, &url, events);
        Ok(serde_json::json!({ "frameId": frame_id, "loaderId": loader_id }))
    }

    /// CDP Page.getNavigationHistory — shell Tab 真实导航历史（PW goBack/goForward 的
    /// 选择半边：`entries[currentIndex±delta]` 选条目）。条目 id 即历史索引（
    /// [`Self::cmd_page_navigate_to_history_entry`] 按同一规则还原目标索引）；title
    /// 未取得时回退 URL（CDP 形状 title 必带）。此前为单条目 currentIndex=0 桩——
    /// goBack 恒取不到上一条目返回 false（t4 遗留 D 阶段诚实失败）。
    pub(super) fn cmd_page_get_navigation_history(
        &self,
        session: &mut HeadlessSession,
    ) -> Result<Value, ProtocolError> {
        let tab = session.shell.active_tab().ok_or_else(|| ProtocolError {
            code: -32000,
            message: "No active tab".into(),
        })?;
        let entries: Vec<Value> = tab
            .navigation_history()
            .iter()
            .enumerate()
            .map(|(index, entry)| {
                serde_json::json!({
                    "id": index as i64,
                    "url": entry.url(),
                    "title": entry.title().unwrap_or_else(|| entry.url()),
                })
            })
            .collect();
        Ok(serde_json::json!({
            "currentIndex": tab.history_index() as i64,
            "entries": entries,
        }))
    }

    /// CDP Page.navigateToHistoryEntry — shell 历史 Jump + renderer 载入 + 导航事件族
    ///（PW goBack/goForward 的执行半边）。entryId 为 getNavigationHistory 的条目 id
    ///（= 历史索引，非负）；负值与越界同报 -32602（t5 返修 D1：不静默钳 0 跳首条目，
    /// Chrome 同为报错语义）。shell 先跳转再载入：commit 世代登记 client_initiated=true 且
    /// shell 已同 URL → 回声跳过（不产生重复历史条目）；HTTP 重定向按 replace 语义
    /// 取代当前条目（apply_navigation_commit）。事件族复用
    /// [`Self::emit_navigation_event_family`]——page.url()（frameNavigated）与 PW
    /// waitForNavigation 依赖面。
    pub(super) fn cmd_page_navigate_to_history_entry(
        &self,
        session: &mut HeadlessSession,
        cdp_session: Option<&str>,
        params: Value,
        events: &mut Vec<ServerEvent>,
    ) -> Result<Value, ProtocolError> {
        let entry_id = params
            .get("entryId")
            .and_then(|v| v.as_i64())
            .ok_or_else(|| ProtocolError {
                code: -32602,
                message: "Missing 'entryId' parameter".into(),
            })?;
        // t5 返修 D1：负数 entryId 同正数越界报 -32602——getNavigationHistory 只产
        // 非负 id，max(0) 折叠会把负值静默跳到首条目（Chrome 报错不静默）。
        if entry_id < 0 {
            return Err(ProtocolError {
                code: -32602,
                message: format!("history entry {entry_id} not found"),
            });
        }
        let index = entry_id as usize;
        let url = session
            .shell
            .active_tab()
            .and_then(|tab| tab.navigation_history().get(index))
            .map(|entry| entry.url().to_string())
            .ok_or_else(|| ProtocolError {
                code: -32602,
                message: format!("history entry {entry_id} not found"),
            })?;
        if !session.shell.jump_history(index) {
            return Err(ProtocolError {
                code: -32602,
                message: format!("history entry {entry_id} not found"),
            });
        }
        // 发布构建由 renderer 载入目标 URL；单元测试保留内存 WebView fixture
        //（cmd_navigate 同形：历史面已跳转，载入失败不改历史语义）。
        #[cfg(test)]
        let render_result = session.webview.fetch_url(&url).map(|_| ());
        #[cfg(not(test))]
        let render_result = session.navigate_renderer(&url);
        let title = if render_result.is_ok() {
            url.clone()
        } else {
            "Error loading page".to_string()
        };
        session.shell.on_page_loaded(&title);
        let frame_id = self.session_frame_id(session, cdp_session);
        let loader_id = format!("zw-loader-{}", self.next_session_id.fetch_add(1, Ordering::SeqCst));
        self.emit_navigation_event_family(session, cdp_session, &frame_id, &loader_id, &url, events);
        Ok(serde_json::json!({}))
    }

    /// Page.getLayoutMetrics — 视口映射（启动参数初始化，Emulation 运行时可变）。
    pub(super) fn cmd_page_get_layout_metrics(&self) -> Value {
        let (vw, vh) = self.viewport_size();
        let w = vw as i64;
        let h = vh as i64;
        serde_json::json!({
            "layoutViewport": { "pageX": 0, "pageY": 0, "clientWidth": w, "clientHeight": h },
            "visualViewport": {
                "offsetX": 0, "offsetY": 0, "pageX": 0, "pageY": 0,
                "clientWidth": w, "clientHeight": h, "scale": 1, "zoom": 1,
            },
            "contentSize": { "x": 0, "y": 0, "width": w, "height": h },
            "cssLayoutViewport": { "pageX": 0, "pageY": 0, "clientWidth": w, "clientHeight": h },
            "cssVisualViewport": {
                "offsetX": 0, "offsetY": 0, "pageX": 0, "pageY": 0,
                "clientWidth": w, "clientHeight": h, "scale": 1, "zoom": 1,
            },
            "cssContentSize": { "x": 0, "y": 0, "width": w, "height": h },
        })
    }

    /// Page.getFrameTree — 主 frame 树。childFrames 来自会话子帧元数据记录
    ///（frameAttached 探测面；url 停留 about:blank——无子帧文档加载）。
    /// frame id 取 `zeroweb-frame-<TabId>`，后续 Page.frameNavigated 等事件须对齐同 id。
    /// 请求来自某个附接会话时，frame 归属该会话的 target（而非全局活跃 tab）。
    pub(super) fn cmd_page_get_frame_tree(
        &self,
        session: &mut HeadlessSession,
        cdp_session: Option<&str>,
    ) -> Result<Value, ProtocolError> {
        let tab_info = self
            .session_tab(session, cdp_session)
            .map(|tab| (tab.id(), tab.url().unwrap_or("about:blank").to_string()))
            .ok_or_else(|| ProtocolError {
                code: -32000,
                message: "No active tab".into(),
            })?;
        let main_frame_id = Self::frame_id_for_tab(tab_info.0);
        let frame = serde_json::json!({
            "id": main_frame_id,
            "loaderId": "",
            "url": tab_info.1,
            "mimeType": "text/html",
        });
        let child_frames: Vec<Value> = session
            .active_child_frames
            .get(&main_frame_id)
            .into_iter()
            .flatten()
            .map(|id| {
                serde_json::json!({
                    "frame": { "id": id, "loaderId": "", "url": "about:blank", "mimeType": "text/html" },
                })
            })
            .collect();
        Ok(serde_json::json!({ "frameTree": { "frame": frame, "childFrames": child_frames } }))
    }

    /// Page.createIsolatedWorld — 隔离执行 world（ZeroWeb 单引擎，world 仅记账不隔离）。
    /// 返回新 executionContextId；事件侧以 worldName 供 Playwright 识别 utility world。
    pub(super) fn cmd_page_create_isolated_world(
        &self,
        session: &mut HeadlessSession,
        cdp_session: Option<&str>,
        params: &Value,
        events: &mut Vec<ServerEvent>,
    ) -> Result<Value, ProtocolError> {
        let n = self.next_session_id.fetch_add(1, Ordering::SeqCst);
        let context_id = n as i64;
        let world_name = params.get("worldName").and_then(|v| v.as_str()).unwrap_or("");
        let frame_id = self.session_frame_id(session, cdp_session);
        events.push(ServerEvent {
            method: "Runtime.executionContextCreated".into(),
            params: serde_json::json!({
                "context": {
                    "id": context_id,
                    "origin": "://",
                    "name": world_name,
                    "auxData": {
                        "frameId": frame_id,
                        "isDefault": false,
                    }
                }
            }),
            session_id: None,
        });
        Ok(serde_json::json!({ "executionContextId": context_id }))
    }

    /// 渲染当前页面帧（GPU 开关路径 → CPU 兜底），供 BiDi 与 CDP 截图共用。
    pub(super) fn render_page_framebuffer(&self, session: &mut HeadlessSession) -> Result<FrameBuffer, ProtocolError> {
        #[cfg(test)]
        let result = session.webview.render();
        #[cfg(not(test))]
        let result = session.snapshot.last_render.clone().ok_or_else(|| ProtocolError {
            code: -32000,
            message: "No renderer frame available".into(),
        })?;

        // session 侧注册表（系统基表 + 本帧下载字体，ID 已按帧重写）；
        // 空表会导致全部字形光栅化失败（截图无文字）。
        let font_loader = session.paint_fonts.loader.clone();
        let mut glyph_cache = GlyphCache::new(1024);
        // R1600：用 render_full_scene 渲染**全部 13 种图元**（旧 render_scene_to_framebuffer 仅
        // 渲染 fills+glyphs，静默丢弃 gradients/shadows/images/strokes/paths/transforms/clips/
        // filters/blend_modes 11 种）。headless 截图须反映真实 ZeroBrowser 渲染管线才能用于
        // DC-13 line 315（welcome headless 截图 vs chromium oracle）等像素对比；image_cache
        // 传入以渲染 `<img>` 子资源。
        // R3282（#4）：`ZW_HEADLESS_GPU_SCREENSHOT=1` 时用 GPU 无头渲染（性能开关；
        // 默认 CPU——DC-13 oracle 对比基线稳定）。GPU 支持子集与 CPU 逐像素一致
        //（parity/reftest 验证），未实现特性返回 false 自动回退 CPU。
        let fb = if std::env::var("ZW_HEADLESS_GPU_SCREENSHOT").as_deref() == Ok("1") {
            let (vw, vh) = self.viewport_size();
            let w = vw as u32;
            let h = vh as u32;
            // R3254-G5：设备丢失（真实）后丢弃 renderer——保留带标志的实例会
            // 永不重建、截图永久回退 CPU。
            if session.gpu_renderer.as_ref().is_some_and(|g| g.is_device_lost()) {
                session.gpu_renderer = None;
            }
            if session.gpu_renderer.is_none() {
                session.gpu_renderer = zero_render_foundation::gpu::renderer::GpuRenderer::new_headless(w, h).ok();
            }
            let gpu_ok = session.gpu_renderer.as_mut().is_some_and(|g| {
                !g.is_device_lost()
                    && g.render_full_scene_gpu(
                        &result.primitives,
                        &font_loader,
                        &mut glyph_cache,
                        #[cfg(test)]
                        Some(session.webview.image_cache()),
                        #[cfg(not(test))]
                        Some(&mut session.snapshot.image_cache),
                        &[],
                        &[],
                        &[],
                        &[],
                        1.0,
                    )
            });
            if gpu_ok {
                let pixels = session
                    .gpu_renderer
                    .as_ref()
                    .unwrap()
                    .read_pixels()
                    .expect("GPU read_pixels");
                let mut fb = zero_render_foundation::surface::FrameBuffer::new(w, h);
                fb.data.copy_from_slice(&pixels);
                fb
            } else {
                render_full_scene(
                    w,
                    h,
                    1.0,
                    &result.primitives,
                    &font_loader,
                    &mut glyph_cache,
                    #[cfg(test)]
                    Some(session.webview.image_cache()),
                    #[cfg(not(test))]
                    Some(&mut session.snapshot.image_cache),
                    &[],
                    &[],
                    &[],
                    &[],
                )
            }
        } else {
            let (vw, vh) = self.viewport_size();
            render_full_scene(
                vw as u32,
                vh as u32,
                1.0,
                &result.primitives,
                &font_loader,
                &mut glyph_cache,
                #[cfg(test)]
                Some(session.webview.image_cache()),
                #[cfg(not(test))]
                Some(&mut session.snapshot.image_cache),
                &[],
                &[],
                &[],
                &[],
            )
        };
        Ok(fb)
    }

    /// 重放已登记的注入脚本（导航成功后调用；单条失败不阻断其余）。
    ///
    /// 仅在 kill-switch `ZW_CDP_PREDOC_SCRIPTS=0` 时被调用（见
    /// `emit_navigation_event_family`）——预注入走 renderer `PreDocumentScripts`
    /// 路径后，导航完成时机的重放已被取代（时序与 Chromium 相反且会二次执行）。
    pub(in crate::headless) fn replay_injected_scripts(&self, session: &mut HeadlessSession) {
        let sources: Vec<String> = session
            .injected_scripts
            .iter()
            .map(|script| script.source.clone())
            .collect();
        for source in sources {
            let _ = session.execute_script_typed(&source);
        }
    }

    /// 主 world 执行上下文事件（Runtime.enable 与导航后新文档共用）。
    pub(super) fn push_main_world_context_event(
        &self,
        session: &mut HeadlessSession,
        cdp_session: Option<&str>,
        events: &mut Vec<ServerEvent>,
    ) {
        let frame_id = self.session_frame_id(session, cdp_session);
        events.push(ServerEvent {
            method: "Runtime.executionContextCreated".into(),
            params: serde_json::json!({
                "context": {
                    "id": 1,
                    "origin": "://",
                    "name": "main",
                    "auxData": {
                        "frameId": frame_id,
                        "isDefault": true,
                    }
                }
            }),
            session_id: None,
        });
    }

    pub(super) fn cdp_timestamp_now() -> f64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as f64
    }

    /// 导航成功后的事件族（Chromium 时序：frameStartedLoading → frameNavigated →
    /// executionContextsCleared → 新文档 context → domContent → load → frameStoppedLoading），
    /// 含注入脚本重放。pub(super) 供单测直测事件序列。
    pub(in crate::headless) fn emit_navigation_event_family(
        &self,
        session: &mut HeadlessSession,
        cdp_session: Option<&str>,
        frame_id: &str,
        loader_id: &str,
        url: &str,
        events: &mut Vec<ServerEvent>,
    ) {
        let ts = Self::cdp_timestamp_now();
        // 文档换代：本页上一文档的子帧全部 detach（Chromium 语义——旧文档销毁其嵌套
        // browsing context；ZeroWeb 子帧为纯元数据面，见下方 attach 探测注记）。
        // 记录按主帧分组：只 detach 本页（frame_id）的记录，不跨 target 串扰。
        let stale_frames = session.active_child_frames.remove(frame_id).unwrap_or_default();
        for child_id in &stale_frames {
            events.push(ServerEvent {
                method: "Page.frameDetached".into(),
                params: serde_json::json!({ "frameId": child_id, "reason": "frameRemoved" }),
                session_id: None,
            });
        }
        let frame_event = |method: &str| ServerEvent {
            method: method.into(),
            params: serde_json::json!({ "frameId": frame_id }),
            session_id: None,
        };
        events.push(frame_event("Page.frameStartedLoading"));
        events.push(ServerEvent {
            method: "Page.frameNavigated".into(),
            params: serde_json::json!({
                "frame": {
                    "id": frame_id,
                    "loaderId": loader_id,
                    "url": url,
                    "mimeType": "text/html",
                }
            }),
            session_id: None,
        });
        events.push(ServerEvent {
            method: "Runtime.executionContextsCleared".into(),
            params: serde_json::json!({}),
            session_id: None,
        });
        // 预注入走 renderer PreDocumentScripts（页面脚本前执行）后，导航完成时机的
        // 重放已被取代——重复执行会破坏非幂等插桩；kill-switch 关闭时保留旧行为
        //（readyState=complete 重放，零回归回退面）。
        if !pre_document_scripts_enabled() {
            self.replay_injected_scripts(session);
        }
        self.push_main_world_context_event(session, cdp_session, events);
        // 新文档后重发 world 级 context（如 Playwright utility world——title/evaluate
        // 管线在 utilityContext() 上等待，缺事件会永久挂起，2026-09-12 实测）
        let frame_id_str = frame_id.to_string();
        let worlds: Vec<String> = session
            .injected_scripts
            .iter()
            .filter_map(|script| script.world_name.clone())
            .collect();
        for world_name in worlds {
            let n = self.next_session_id.fetch_add(1, Ordering::SeqCst);
            events.push(ServerEvent {
                method: "Runtime.executionContextCreated".into(),
                params: serde_json::json!({
                    "context": {
                        "id": n as i64,
                        "origin": "://",
                        "name": world_name,
                        "auxData": {
                            "frameId": frame_id_str,
                            "isDefault": false,
                        }
                    }
                }),
                session_id: None,
            });
        }
        // 子帧元数据探测：新文档的 iframe 元素逐一 attach（DOM 解析期间的 frameAttached
        // 时序近似）。仅元数据面——ZeroWeb 引擎无子帧文档加载/渲染/JS realm（跨渲染
        // 流域，见 master.md 维持挂起），frame url 停留 about:blank、无子帧
        // frameNavigated。ExecuteScript 为函数体语义（S9）→ 脚本须带 return。
        // 探测失败（renderer 不可达/非 String 返回）按 0 处理不阻塞导航事件族。
        //
        // slice21 eval-wedge 根因修复：探测求值**不得**阻塞导航命令——renderer 单 JS
        // worker 忙于页面脚本臂时该求值排在其后，命令处理冻结单线程复用循环，冻结期
        // 间所有连接的命令/事件停摆（导航后跨连接 evaluate 全数饿死）。默认走有界等待
        // 探测（probe_iframes_deferred，超界按 0 子帧放弃）；kill-switch
        // `ZW_CDP_NAV_IFRAME_PROBE_ASYNC=0` 回落旧的无界阻塞探测（逐字节旧行为面）。
        let iframe_count = if navigation_iframe_probe_async() {
            if let Some((epoch, count)) = session.parsed_iframe_count
                && epoch == session.navigation_epoch
            {
                count
            } else {
                session.probe_iframes_deferred(NAV_IFRAME_PROBE_SCRIPT, std::time::Duration::from_millis(250))
            }
        } else {
            session
                .execute_script_typed(NAV_IFRAME_PROBE_SCRIPT)
                .ok()
                .and_then(|value| match value {
                    AutomationValue::String(text) => text.parse::<u32>().ok(),
                    _ => None,
                })
                .unwrap_or(0)
        };
        for _ in 0..iframe_count {
            let n = session.next_frame_seq;
            session.next_frame_seq = session.next_frame_seq.wrapping_add(1).max(1);
            let child_id = format!("zeroweb-frame-{n}");
            session
                .active_child_frames
                .entry(frame_id.to_string())
                .or_default()
                .push(child_id.clone());
            events.push(ServerEvent {
                method: "Page.frameAttached".into(),
                params: serde_json::json!({ "frameId": child_id, "parentFrameId": frame_id }),
                session_id: None,
            });
        }
        events.push(ServerEvent {
            method: "Page.lifecycleEvent".into(),
            params: serde_json::json!({ "frameId": frame_id, "name": "DOMContentLoaded", "timestamp": ts }),
            session_id: None,
        });
        events.push(ServerEvent {
            method: "Page.domContentEventFired".into(),
            params: serde_json::json!({ "timestamp": ts }),
            session_id: None,
        });
        // DCL 先返语义：navigate 已在 DomContentLoaded 返回（load_event_pending=true）
        // 时，load 尚未落定——load 生命周期族与 frameStoppedLoading 由 renderer
        // LoadComplete 到达时经 pending_network_events 延迟补发（Chromium 时序：
        // frameStoppedLoading 与 load 同帧落定）。
        if !session.load_event_pending {
            events.push(ServerEvent {
                method: "Page.lifecycleEvent".into(),
                params: serde_json::json!({ "frameId": frame_id, "name": "load", "timestamp": ts }),
                session_id: None,
            });
            events.push(ServerEvent {
                method: "Page.loadEventFired".into(),
                params: serde_json::json!({ "timestamp": ts }),
                session_id: None,
            });
            events.push(frame_event("Page.frameStoppedLoading"));
        }
    }

    /// 主 frame id 与 targetId 同值（CDP 契约：page target 的根 frame 复用 targetId，
    /// Playwright 按 targetId 索引主 frame 会话，帧 id 另起命名会报 Frame detached）。
    pub(super) fn frame_id_for_tab(tab_id: TabId) -> String {
        format!("zeroweb-tab-{}", tab_id.0)
    }

    /// 解析请求归属的标签页：附接会话 → 其 target 的标签页；浏览器级 → 活跃标签页。
    pub(super) fn session_tab<'a>(
        &self,
        session: &'a mut HeadlessSession,
        cdp_session: Option<&str>,
    ) -> Option<&'a zero_browser_shell::Tab> {
        let want = cdp_session
            .and_then(|sid| self.session_target(sid))
            .and_then(|tid| Self::parse_target_id(&tid));
        session
            .shell
            .tabs()
            .find(|tab| Some(tab.id()) == want)
            .or_else(|| session.shell.active_tab())
    }

    /// 请求归属的 frame id（Runtime.executionContextCreated 的 auxData 用）。
    pub(super) fn session_frame_id(&self, session: &mut HeadlessSession, cdp_session: Option<&str>) -> String {
        self.session_tab(session, cdp_session)
            .map(|tab| Self::frame_id_for_tab(tab.id()))
            .unwrap_or_else(|| "zeroweb-tab-0".into())
    }
}
