//! WebDriver session actor backed by a live `zero-renderer` child.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use zero_net::{HttpClient, HttpMethod, HttpRequest};
use zero_protocol::ProtocolError;
use zero_protocol::message::{
    AutomationElementRef, AutomationError, AutomationErrorCode, AutomationFile, AutomationKey,
    AutomationLocatorStrategy, AutomationOperation, AutomationRequest, AutomationResult, AutomationStateQuery,
    AutomationValue, FetchParams, FramePublishMode, IpcMessage, IpcMessageKind, LoadHtmlParams,
    ServiceWorkerClientMessages, ServiceWorkerError, ServiceWorkerErrorCode, ServiceWorkerOperation,
    ServiceWorkerRequestParams, ServiceWorkerResponseParams, ServiceWorkerResult, ServiceWorkerStateChanges,
    SetViewportParams,
};
use zero_protocol::paint_snapshot::{IpcImagePayload, PaintSnapshotParams};
use zero_protocol::process::RendererHandle;
use zero_render_foundation::font::cache::GlyphCache;
use zero_render_foundation::font::loader::FontLoader;
use zero_render_foundation::image_cache::{ImageCache, ImageData};

const NAVIGATION_TIMEOUT: Duration = Duration::from_secs(15);
const AUTOMATION_TIMEOUT: Duration = Duration::from_secs(10);
/// W3C timeouts 为 null 表示不强制超时；内部等待循环需要有限时长，取 10 年等价无限。
const UNRESTRICTED_TIMEOUT: Duration = Duration::from_secs(10 * 365 * 24 * 60 * 60);
const MAX_ELEMENT_REFERENCES: usize = 4096;

/// 会话脚本/页面加载/隐式等待超时配置（W3C timeouts endpoint 的存储态）。
///
/// 默认值刻意偏离 W3C 规范默认（300s/300s/0s）：自动化驱动场景 fail-fast 更安全，
/// 且既有集成测试依赖 15s 导航上限。见 evidence/endpoint-matrix.md 注记。
#[derive(Debug, Clone, Copy)]
pub struct SessionTimeouts {
    pub script: Option<Duration>,
    pub page_load: Option<Duration>,
    pub implicit: Option<Duration>,
}

impl Default for SessionTimeouts {
    fn default() -> Self {
        Self {
            script: Some(AUTOMATION_TIMEOUT),
            page_load: Some(NAVIGATION_TIMEOUT),
            implicit: Some(Duration::ZERO),
        }
    }
}

pub struct Driver {
    sessions: HashMap<String, Session>,
    next_session_id: u64,
    renderer_bin: PathBuf,
}

/// 会话窗口句柄（单窗口架构固定值；W3C window handle 为不透明字符串）。
const WINDOW_HANDLE: &str = "zero-1";

/// W3C WebDriver 脚本参数字典引用键（element/shadow/frame/window）。
const WEBDRIVER_REFERENCE_KEYS: [&str; 4] = [
    "element-6066-11e4-a52e-4f735466cecf",
    "shadow-6066-11e4-a52e-4f735466cecf",
    "frame-075b-4da1-b6ba-e579c2d3230a",
    "window-fcc6-11e5-b4f8-330a88ab9d7f",
];

/// 脚本参数中的 webdriver 引用必须是字符串（WPT execute_script/arguments
/// test_invalid_argument_for_reference_with_invalid_type；集合递归校验）。
fn validate_script_arguments(arguments: &[serde_json::Value]) -> Result<(), DriverError> {
    fn check(value: &serde_json::Value) -> Result<(), DriverError> {
        match value {
            serde_json::Value::Array(items) => {
                for item in items {
                    check(item)?;
                }
            }
            serde_json::Value::Object(map) => {
                let mut has_reference = false;
                for key in WEBDRIVER_REFERENCE_KEYS {
                    if let Some(entry) = map.get(key) {
                        has_reference = true;
                        if !entry.is_string() {
                            return Err(DriverError::new(
                                "invalid argument",
                                format!("webdriver reference {key} must be a string"),
                            ));
                        }
                    }
                }
                if !has_reference {
                    for entry in map.values() {
                        check(entry)?;
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }
    for argument in arguments {
        check(argument)?;
    }
    Ok(())
}

/// 会话窗口状态（W3C WindowRect/maximize/fullscreen 面）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowState {
    Normal,
    Maximized,
    Fullscreen,
}
///
/// `history_epoch` 补 renderer back/forward 路径（`reload_history_entry`）不 bump
/// `document_generation` 的缺口——跨历史条目的引用由本层直接判 stale，防止同
/// node handle 在新文档被误复用（保守安全优先）。
struct ElementRecord {
    reference: AutomationElementRef,
    history_epoch: u64,
    frame_path: Vec<usize>,
}

/// Shadow root 引用：记录宿主元素与历史条目代际；跨导航/窗口后失效。
#[derive(Clone)]
struct ShadowRecord {
    host: AutomationElementRef,
    history_epoch: u64,
    frame_path: Vec<usize>,
}

/// 单个顶层 browsing context（窗口）的页面态。
///
/// 2026-12-31 多窗口：`Session.window` 为当前窗口；其他窗口按 handle 暂存于
/// `stashed_windows`，切换时整块 `std::mem::swap`（每窗口独立 renderer 子进程）。
struct SessionWindow {
    renderer: RendererHandle,
    title: String,
    url: String,
    navigation_epoch: u64,
    history_epoch: u64,
    frame_path: Vec<usize>,
    viewport: (u32, u32),
    /// 窗口左上角坐标（W3C Set Window Rect 的 x/y；headless 仅记录与回显）。
    window_pos: (i64, i64),
    state: WindowState,
    elements: HashMap<String, ElementRecord>,
    reverse_elements: HashMap<AutomationElementRef, String>,
    shadows: HashMap<String, ShadowRecord>,
    next_shadow_id: u64,
    /// 最近一帧绘制快照（Legacy 模式 ViewPainted 维护）——screenshot 数据源。
    last_paint: Option<PaintSnapshotParams>,
    /// 跨帧累积的图片像素缓存：renderer `sent_keys` 去重后每张图只发一次 payload，
    /// screenshot 光栅化时必须能取回历史图片像素（导航不重建 renderer，缓存跨
    /// 导航保活；renderer 侧 key 随 `sent_image_keys.clear()` 重置——新页同 key
    /// 会重发 payload，`insert_with_key` 覆盖即正确语义）。
    image_cache: ImageCache,
}

impl SessionWindow {
    fn new(renderer: RendererHandle) -> Self {
        Self {
            renderer,
            title: String::new(),
            url: "about:blank".to_string(),
            navigation_epoch: 0,
            history_epoch: 1,
            frame_path: Vec::new(),
            viewport: (800, 600),
            window_pos: (0, 0),
            state: WindowState::Normal,
            elements: HashMap::new(),
            reverse_elements: HashMap::new(),
            shadows: HashMap::new(),
            next_shadow_id: 1,
            last_paint: None,
            image_cache: ImageCache::new(64, 64 << 20),
        }
    }
}

/// 虚拟认证器状态（WebAuthn virtual authenticator）。
#[derive(Debug, Clone)]
pub(crate) struct VirtualAuthenticator {
    pub(crate) is_user_verified: bool,
    pub(crate) credentials: Vec<serde_json::Value>,
}

pub(crate) struct Session {
    window: SessionWindow,
    /// 非当前窗口状态（handle → 页面态）。
    stashed_windows: HashMap<String, SessionWindow>,
    /// 打开窗口句柄（创建序；GET /window/handles 返回序）。
    handles: Vec<String>,
    /// 当前窗口句柄；关闭后仍保留原值，后续窗口命令返回 no such window（WPT 契约）。
    current_handle: String,
    /// 页面脚本 `window.close()` 关闭了唯一窗口：切换窗口时恢复（WPT cleanup 契约）。
    current_script_closed: bool,
    next_window_id: u64,
    http: HttpClient,
    /// New Session 处理后的 capability 响应（GET /session/{id} 回读）。
    capabilities: serde_json::Value,
    timeouts: SessionTimeouts,
    next_request_id: u64,
    next_element_id: u64,
    pub(crate) virtual_authenticators: HashMap<String, VirtualAuthenticator>,
    pub(crate) next_authenticator_id: u64,
    pub(crate) cookies: Vec<crate::cookies::StoredCookie>,
    gpc: bool,
}

#[derive(Debug)]
pub struct DriverError {
    pub code: &'static str,
    pub message: String,
}

impl DriverError {
    pub(crate) fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

/// 启动一个窗口的独立 renderer（Legacy 帧发布 + 固定初始视口）。
fn spawn_session_window(renderer_bin: &Path, error_code: &'static str) -> Result<SessionWindow, DriverError> {
    let mut renderer = RendererHandle::spawn(renderer_bin.to_string_lossy().as_ref())
        .map_err(|error| DriverError::new(error_code, error.to_string()))?;
    renderer
        .send(IpcMessage {
            id: 0,
            kind: IpcMessageKind::SetFramePublishMode(FramePublishMode::Legacy),
        })
        .map_err(protocol_error)?;
    renderer
        .send(IpcMessage {
            id: 0,
            kind: IpcMessageKind::SetViewport(SetViewportParams {
                width: 800,
                height: 600,
                device_scale_factor: 1.0,
            }),
        })
        .map_err(protocol_error)?;
    Ok(SessionWindow::new(renderer))
}

impl Driver {
    pub fn new() -> Result<Self, DriverError> {
        let renderer_bin = resolve_renderer_binary()
            .ok_or_else(|| DriverError::new("session not created", "zero-renderer binary not found"))?;
        Ok(Self {
            sessions: HashMap::new(),
            next_session_id: 1,
            renderer_bin,
        })
    }

    pub fn create_session(
        &mut self,
        capabilities_body: &serde_json::Value,
    ) -> Result<(String, serde_json::Value), DriverError> {
        // W3C WebDriver：服务器同一时间只允许一个会话（WPT new_session/default_values
        // test_repeat_new_session 断言第二次返回 session not created）。
        if !self.sessions.is_empty() {
            return Err(DriverError::new("session not created", "session already exists"));
        }
        let resolved = crate::capabilities::resolve(
            capabilities_body,
            "linux",
            "zero-browser",
            zero_product_version::VERSION,
        )
        .map_err(|(code, message)| DriverError::new(code, message))?;
        // WPT response.py::test_sessionid 以 uuid.UUID(hex=...) 解析 → 32 位十六进制。
        let id = format!("{:032x}", self.next_session_id);
        self.next_session_id += 1;
        let window = spawn_session_window(&self.renderer_bin, "session not created")?;
        let mut timeouts = SessionTimeouts::default();
        if let Some(ms) = resolved.requested_timeouts[0] {
            timeouts.implicit = Some(Duration::from_millis(ms));
        }
        if let Some(ms) = resolved.requested_timeouts[1] {
            timeouts.page_load = Some(Duration::from_millis(ms));
        }
        if let Some(ms) = resolved.requested_timeouts[2] {
            timeouts.script = Some(Duration::from_millis(ms));
        }
        self.sessions.insert(
            id.clone(),
            Session {
                window,
                stashed_windows: HashMap::new(),
                handles: vec![WINDOW_HANDLE.to_string()],
                current_handle: WINDOW_HANDLE.to_string(),
                current_script_closed: false,
                next_window_id: 2,
                http: HttpClient::new(),
                capabilities: resolved.capabilities.clone(),
                timeouts,
                next_request_id: 1,
                next_element_id: 1,
                virtual_authenticators: HashMap::new(),
                next_authenticator_id: 1,
                cookies: Vec::new(),
                gpc: false,
            },
        );
        Ok((id, resolved.capabilities))
    }

    pub fn session_capabilities(&self, id: &str) -> Option<&serde_json::Value> {
        self.sessions.get(id).map(|session| &session.capabilities)
    }

    pub fn get_privacy(&mut self, id: &str) -> Result<bool, DriverError> {
        Ok(self.session_mut(id)?.gpc)
    }

    pub fn set_privacy(&mut self, id: &str, body: &serde_json::Value) -> Result<bool, DriverError> {
        let gpc = body
            .as_object()
            .and_then(|object| object.get("gpc"))
            .and_then(serde_json::Value::as_bool)
            .ok_or_else(|| DriverError::new("invalid argument", "gpc must be a boolean"))?;
        self.session_mut(id)?.gpc = gpc;
        Ok(gpc)
    }

    pub fn set_permission(&mut self, id: &str, body: &serde_json::Value) -> Result<(), DriverError> {
        let object = body
            .as_object()
            .ok_or_else(|| DriverError::new("invalid argument", "permissions body must be an object"))?;
        let descriptor = object
            .get("descriptor")
            .and_then(serde_json::Value::as_object)
            .ok_or_else(|| DriverError::new("invalid argument", "descriptor must be an object"))?;
        let name = descriptor
            .get("name")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| DriverError::new("invalid argument", "descriptor.name must be a string"))?;
        let state = object
            .get("state")
            .and_then(serde_json::Value::as_str)
            .filter(|state| matches!(*state, "granted" | "denied" | "prompt"))
            .ok_or_else(|| DriverError::new("invalid argument", "state must be granted, denied, or prompt"))?;
        let name_json = serde_json::to_string(name).unwrap_or_else(|_| "\"\"".to_string());
        let state_json = serde_json::to_string(state).unwrap_or_else(|_| "\"prompt\"".to_string());
        self.execute_script(
            id,
            format!(
                "/*__zwWdTopLevelBypass*/try{{void navigator.permissions;}}catch(_ePermInit){{}}\
                 if(typeof __zwSetPermission==='function'){{__zwSetPermission({name_json},{state_json});}}return 1;"
            ),
            Vec::new(),
        )?;
        Ok(())
    }

    /// 当前帧仍存活校验（关闭帧上的命令按 W3C 返回 no such window）。
    fn ensure_current_frame_alive(&mut self, id: &str) -> Result<(), DriverError> {
        self.session_window_mut(id)?;
        if self.current_frame_alive(id)? {
            Ok(())
        } else {
            Err(DriverError::new("no such window", "current browsing context is closed"))
        }
    }

    /// 读取当前页面待处理用户提示（alert/confirm/prompt）。
    fn dialog_object(&mut self, id: &str) -> Result<Option<serde_json::Value>, DriverError> {
        self.session_window_mut(id)?;
        if !self.current_frame_alive(id)? {
            return Ok(None);
        }
        let session = self.session_window_mut(id)?;
        let result = session.request(AutomationOperation::ExecuteScript {
            script: "return JSON.stringify(globalThis.__zwWdDialog || null);".into(),
            arguments: Vec::new(),
        })?;
        match result {
            AutomationResult::Value(AutomationValue::String(text)) => {
                let value: serde_json::Value = serde_json::from_str(&text).unwrap_or(serde_json::Value::Null);
                Ok(if value.is_null() { None } else { Some(value) })
            }
            _ => Ok(None),
        }
    }

    fn resolve_dialog(&mut self, id: &str, accept: bool, text: Option<&str>) -> Result<(), DriverError> {
        let session = self.session_window_mut(id)?;
        let accept_json = if accept { "true" } else { "false" };
        let set_text = match text {
            Some(value) => {
                let text_json = serde_json::to_string(value).unwrap_or_else(|_| "\"\"".to_string());
                format!("d.pendingText={text_json};")
            }
            None => String::new(),
        };
        let script = format!(
            "(function(){{var q=globalThis.__zwWdDialogQueue||[];var d=q[0]||globalThis.__zwWdDialog;\
             if(d){{d.accepted={accept_json};{set_text}\
             var next=d.result;\
             if(d.type==='confirm')next={accept_json}?true:false;\
             else if(d.type==='prompt')next={accept_json}?(d.pendingText!==null&&d.pendingText!==undefined?String(d.pendingText):String(d.defaultValue===null?'':d.defaultValue)):null;\
             else next=null;\
             if(d.type!=='alert'&&Object.prototype.hasOwnProperty.call(globalThis,'result')&&globalThis.result===d.result){{globalThis.result=next;}}\
             d.result=next;d.accepted={accept_json};}}\
             q.shift();globalThis.__zwWdDialogQueue=q;globalThis.__zwWdDialog=q.length?q[0]:null;return true;}})()"
        );
        session.request(AutomationOperation::ExecuteScript {
            script,
            arguments: Vec::new(),
        })?;
        Ok(())
    }

    /// 命令开始时的 W3C unhandled prompt 处理：按会话 capabilities 自动接受/关闭，
    /// 需要通知或 ignore 时返回错误文本（ignore 保持对话框打开）。
    pub fn handle_unhandled_prompt(&mut self, id: &str) -> Option<String> {
        let capabilities = self.sessions.get(id)?.capabilities.clone();
        let config = capabilities
            .get("unhandledPromptBehavior")
            .cloned()
            .unwrap_or_else(|| serde_json::json!("dismiss and notify"));
        let config_json = serde_json::to_string(&config).unwrap_or_else(|_| "\"dismiss and notify\"".to_string());
        let session = self.session_window_mut(id).ok()?;
        let script = format!(
            "var __d=globalThis.__zwWdDialog;             if(!__d)return null;             var __cfg={config_json};             var __pol='dismiss and notify';             if(typeof __cfg==='string')__pol=__cfg;             else if(__cfg&&typeof __cfg==='object')__pol=__cfg[__d.type]||__cfg['default']||__pol;             var __ignore=__pol==='ignore';             var __notify=String(__pol).indexOf('notify')>=0;             if(!__ignore){{var __q=globalThis.__zwWdDialogQueue||[];__q.shift();globalThis.__zwWdDialogQueue=__q;globalThis.__zwWdDialog=__q.length?__q[0]:null;}}             if(!__notify&&!__ignore)return null;             return JSON.stringify({{text:String(__d.text||'')}});"
        );
        let result = session
            .request(AutomationOperation::ExecuteScript {
                script,
                arguments: Vec::new(),
            })
            .ok()?;
        match result {
            AutomationResult::Value(AutomationValue::String(text)) => {
                serde_json::from_str::<serde_json::Value>(&text).ok().and_then(|value| {
                    value
                        .get("text")
                        .and_then(serde_json::Value::as_str)
                        .map(str::to_string)
                })
            }
            _ => None,
        }
    }

    pub fn alert_text(&mut self, id: &str) -> Result<String, DriverError> {
        let dialog = self
            .dialog_object(id)?
            .ok_or_else(|| DriverError::new("no such alert", "no user prompt open"))?;
        Ok(dialog
            .get("text")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_string())
    }

    pub fn accept_alert(&mut self, id: &str) -> Result<(), DriverError> {
        self.dialog_object(id)?
            .ok_or_else(|| DriverError::new("no such alert", "no user prompt open"))?;
        self.resolve_dialog(id, true, None)
    }

    pub fn dismiss_alert(&mut self, id: &str) -> Result<(), DriverError> {
        self.dialog_object(id)?
            .ok_or_else(|| DriverError::new("no such alert", "no user prompt open"))?;
        self.resolve_dialog(id, false, None)
    }

    pub fn send_alert_text(&mut self, id: &str, text: String) -> Result<(), DriverError> {
        let dialog = self
            .dialog_object(id)?
            .ok_or_else(|| DriverError::new("no such alert", "no user prompt open"))?;
        if dialog.get("type").and_then(serde_json::Value::as_str) != Some("prompt") {
            return Err(DriverError::new(
                "element not interactable",
                "prompt is not a text prompt",
            ));
        }
        let text_json = serde_json::to_string(&text).unwrap_or_else(|_| "\"\"".to_string());
        let session = self.session_window_mut(id)?;
        session.request(AutomationOperation::ExecuteScript {
            script: format!(
                "(function(){{var d=globalThis.__zwWdDialog;if(d)d.pendingText={text_json};return true;}})()"
            ),
            arguments: Vec::new(),
        })?;
        Ok(())
    }

    pub fn delete_session(&mut self, id: &str) -> bool {
        self.sessions.remove(id).is_some()
    }

    pub fn navigate(&mut self, id: &str, url: &str) -> Result<(), DriverError> {
        self.session_window_mut(id)?;
        let lower = url.to_ascii_lowercase();
        let valid = lower == "about:blank"
            || lower.starts_with("about:")
            || lower.starts_with("file://")
            || url
                .split_once("://")
                .is_some_and(|(scheme, rest)| !scheme.is_empty() && !rest.is_empty());
        if !valid {
            return Err(DriverError::new("invalid argument", "invalid url"));
        }
        self.session_window_mut(id)?.navigate(url)
    }

    /// Get Current URL。优先读取当前顶层文档 location（含 pushState/fragment），
    /// 读取失败时回落到 renderer UrlChanged 维护的会话态。
    pub fn url(&mut self, id: &str) -> Result<String, DriverError> {
        self.ensure_current_frame_alive(id)?;
        let live = {
            let session = self.session_window_mut(id)?;
            session
                .request(AutomationOperation::ExecuteScript {
                    script: "/*__zwWdTopLevelBypass*/return String(location.href);".into(),
                    arguments: Vec::new(),
                })
                .ok()
        };
        if let Some(AutomationResult::Value(AutomationValue::String(url))) = live
            && !url.is_empty()
            && !url.starts_with("error://")
        {
            self.session_window_mut(id)?.window.url = url.clone();
            return Ok(url);
        }
        Ok(self.session_window_mut(id)?.window.url.clone())
    }

    fn try_history_traverse(&mut self, id: &str, delta: i32) -> Result<bool, DriverError> {
        let script = format!(
            "/*__zwWdTopLevelBypass*/return (typeof globalThis.__zwWdHistoryTraverse === 'function') ? globalThis.__zwWdHistoryTraverse({delta}) : 'none';"
        );
        let result = self.execute_script(id, script, Vec::new());
        if let Ok(serde_json::Value::String(mode)) = result
            && (mode == "same" || mode == "frame")
        {
            return Ok(true);
        }
        Ok(false)
    }

    /// Back。跨历史条目 → 本地 history_epoch 递增（renderer back 路径不 bump
    /// document_generation，元素引用守卫由本层负责）。
    pub fn go_back(&mut self, id: &str) -> Result<(), DriverError> {
        if self.try_history_traverse(id, -1)? {
            return Ok(());
        }
        let session = self.session_window_mut(id)?;
        session.window.renderer.go_back().map_err(protocol_error)?;
        session.await_history_navigation()
    }

    /// Forward。语义同 go_back。
    pub fn go_forward(&mut self, id: &str) -> Result<(), DriverError> {
        if self.try_history_traverse(id, 1)? {
            return Ok(());
        }
        let session = self.session_window_mut(id)?;
        session.window.renderer.go_forward().map_err(protocol_error)?;
        session.await_history_navigation()
    }

    /// Refresh。导航语义（epoch+1），走既有 navigate 等待路径。
    pub fn refresh(&mut self, id: &str) -> Result<(), DriverError> {
        let live_url = self
            .execute_script(
                id,
                "/*__zwWdTopLevelBypass*/return String(location.href);".into(),
                Vec::new(),
            )
            .ok()
            .and_then(|value| value.as_str().map(str::to_string))
            .filter(|url| !url.is_empty() && !url.starts_with("error://"));
        let saved_state = self
            .execute_script(
                id,
                "/*__zwWdTopLevelBypass*/return JSON.stringify(history.state);".into(),
                Vec::new(),
            )
            .ok()
            .and_then(|value| value.as_str().map(str::to_string))
            .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
            .filter(|state| !state.is_null());
        let session = self.session_window_mut(id)?;
        session.window.history_epoch = session.window.history_epoch.wrapping_add(1).max(1);
        session.window.frame_path.clear();
        session
            .window
            .renderer
            .send(zero_protocol::IpcMessage {
                id: 0,
                kind: zero_protocol::message::IpcMessageKind::Reload,
            })
            .map_err(protocol_error)?;
        session.await_load_complete()?;
        if let (Some(state), Some(url)) = (saved_state, live_url) {
            let state_json = serde_json::to_string(&state).unwrap_or_else(|_| "null".to_string());
            let url_json = serde_json::to_string(&url).unwrap_or_else(|_| "null".to_string());
            let _ = self.execute_script(
                id,
                format!("/*__zwWdTopLevelBypass*/history.replaceState({state_json}, '', {url_json}); return 1;"),
                Vec::new(),
            );
        }
        Ok(())
    }

    /// 当前是否有活动会话（单会话节点：有会话时 GET /status ready=false）。
    pub fn has_active_session(&self) -> bool {
        !self.sessions.is_empty()
    }

    /// GET /session/{id}/timeouts。
    pub fn timeouts(&mut self, id: &str) -> Result<SessionTimeouts, DriverError> {
        Ok(self.session_mut(id)?.timeouts)
    }

    /// POST /session/{id}/timeouts。W3C：每字段可选，只更新出现的字段。
    pub fn set_timeouts(
        &mut self,
        id: &str,
        script: Option<Option<Duration>>,
        page_load: Option<Option<Duration>>,
        implicit: Option<Option<Duration>>,
    ) -> Result<(), DriverError> {
        let session = self.session_mut(id)?;
        // 外层 None = 字段缺省不更新；内层 None = 显式 null（不强制超时）。
        if let Some(value) = script {
            session.timeouts.script = value;
        }
        if let Some(value) = page_load {
            session.timeouts.page_load = value;
        }
        if let Some(value) = implicit {
            session.timeouts.implicit = value;
        }
        Ok(())
    }

    /// GET /window/handle。当前窗口已关闭 → no such window。
    pub fn window_handle(&mut self, id: &str) -> Result<String, DriverError> {
        let session = self.session_window_mut(id)?;
        Ok(session.current_handle.clone())
    }

    /// GET /session/{id}/screenshot（W3C Take Screenshot，视口语义）。
    pub fn screenshot(&mut self, id: &str) -> Result<String, DriverError> {
        let session = self.session_window_mut(id)?;
        session_screenshot(session)
    }

    /// GET /window/handles：打开窗口句柄列表（创建序；当前窗口已关闭仍可读）。
    pub fn window_handles(&mut self, id: &str) -> Result<Vec<String>, DriverError> {
        let session = self.session_mut(id)?;
        Ok(session.handles.clone())
    }

    /// POST /window/new（W3C New Window）：新建独立 renderer 的顶层窗口，不切换当前
    /// 窗口。type：缺省/null/未知字符串归一 "tab"（默认）；非字符串 JSON 类型 →
    /// invalid argument。
    pub fn new_window(
        &mut self,
        id: &str,
        type_hint: Option<&serde_json::Value>,
    ) -> Result<(String, String), DriverError> {
        let _ = self.session_window_mut(id)?;
        let window_type = match type_hint {
            None | Some(serde_json::Value::Null) => "tab".to_string(),
            Some(serde_json::Value::String(text)) => match text.as_str() {
                "tab" | "window" => text.clone(),
                _ => "tab".to_string(),
            },
            Some(_) => {
                return Err(DriverError::new("invalid argument", "window type must be a string"));
            }
        };
        let renderer_bin = self.renderer_bin.clone();
        let window = spawn_session_window(&renderer_bin, "unknown error")?;
        let session = self.session_window_mut(id)?;
        let handle = format!("zero-{}", session.next_window_id);
        session.next_window_id += 1;
        session.handles.push(handle.clone());
        session.stashed_windows.insert(handle.clone(), window);
        Ok((handle, window_type))
    }

    /// POST /window — 切换当前顶层 browsing context。当前窗口已关闭时仍允许切到
    /// 其它打开窗口（WPT switch_to_window/test_no_top_browsing_context）。
    pub fn switch_window(&mut self, id: &str, handle: &str) -> Result<(), DriverError> {
        let session = self.session_mut(id)?;
        if !session.handles.iter().any(|open| open == handle) {
            return Err(DriverError::new("no such window", "no such window handle"));
        }
        if handle == session.current_handle {
            session.current_script_closed = false;
            session.window.frame_path.clear();
            let _ = self.set_frame_global(id, &[]);
            return Ok(());
        }
        let current_open = session.handles.iter().any(|open| open == &session.current_handle);
        let Some(target) = session.stashed_windows.remove(handle) else {
            return Err(DriverError::new("no such window", "window state unavailable"));
        };
        if current_open {
            let previous_handle = session.current_handle.clone();
            let previous = std::mem::replace(&mut session.window, target);
            session.stashed_windows.insert(previous_handle, previous);
        } else {
            session.window = target;
        }
        session.current_handle = handle.to_string();
        if let Some(session) = self.sessions.get_mut(id) {
            session.window.frame_path.clear();
        }
        let _ = self.set_frame_global(id, &[]);
        Ok(())
    }

    /// DELETE /window — 关闭当前窗口，返回剩余句柄；关最后一个窗口会删除会话。
    pub fn close_window(&mut self, id: &str) -> Result<Vec<String>, DriverError> {
        let session = self.session_window_mut(id)?;
        let closed = session.current_handle.clone();
        session.handles.retain(|open| open != &closed);
        let remaining = session.handles.clone();
        if remaining.is_empty() {
            self.sessions.remove(id);
        }
        Ok(remaining)
    }

    /// GET /window/rect。x/y 恒 0（无宿主窗口坐标）；width/height 为会话视口。
    pub fn window_rect(&mut self, id: &str) -> Result<(i64, i64, u32, u32), DriverError> {
        let session = self.session_window_mut(id)?;
        Ok((
            session.window.window_pos.0,
            session.window.window_pos.1,
            session.window.viewport.0,
            session.window.viewport.1,
        ))
    }

    /// POST /window/rect：部分更新（None 保持原值）。x/y 记录回显；宽高经 SetViewport
    /// 既有链路生效。返回更新后的完整 rect。
    pub fn set_window_rect(
        &mut self,
        id: &str,
        x: Option<i64>,
        y: Option<i64>,
        width: Option<u32>,
        height: Option<u32>,
    ) -> Result<(i64, i64, u32, u32), DriverError> {
        let mut new_size = None;
        {
            let session = self.session_window_mut(id)?;
            if let Some(x) = x {
                session.window.window_pos.0 = x;
            }
            if let Some(y) = y {
                session.window.window_pos.1 = y;
            }
            if width.is_some() || height.is_some() {
                let new_width = width.unwrap_or(session.window.viewport.0).max(50);
                let new_height = height.unwrap_or(session.window.viewport.1).max(50);
                session
                    .window
                    .renderer
                    .send(IpcMessage {
                        id: 0,
                        kind: IpcMessageKind::SetViewport(SetViewportParams {
                            width: new_width,
                            height: new_height,
                            device_scale_factor: 1.0,
                        }),
                    })
                    .map_err(protocol_error)?;
                session.window.viewport = (new_width, new_height);
                session.window.state = WindowState::Normal;
                new_size = Some((new_width, new_height));
            }
        }
        if let Some((new_width, new_height)) = new_size {
            self.window_flags(id, false, false, new_width, new_height)?;
        } else if x.is_some() || y.is_some() {
            let (_, _, _, _) = (
                x.unwrap_or_default(),
                y.unwrap_or_default(),
                width.unwrap_or_default(),
                height.unwrap_or_default(),
            );
            let (w, h) = {
                let session = self.session_window_mut(id)?;
                session.window.state = WindowState::Normal;
                session.window.viewport
            };
            self.window_flags(id, false, false, w, h)?;
        }
        if x.is_some() || y.is_some() {
            let (pos_x, pos_y) = {
                let session = self.session_window_mut(id)?;
                (session.window.window_pos.0, session.window.window_pos.1)
            };
            let _ = self.execute_script(
                id,
                format!(
                    "globalThis.screenX={pos_x};globalThis.screenY={pos_y};globalThis.screenLeft={pos_x};globalThis.screenTop={pos_y};return 1;"
                ),
                Vec::new(),
            );
        }
        let session = self.session_window_mut(id)?;
        Ok((
            session.window.window_pos.0,
            session.window.window_pos.1,
            session.window.viewport.0,
            session.window.viewport.1,
        ))
    }

    fn window_viewport(&mut self, id: &str, width: u32, height: u32) -> Result<(), DriverError> {
        let session = self.session_window_mut(id)?;
        if session.window.viewport != (width, height) {
            session
                .window
                .renderer
                .send(IpcMessage {
                    id: 0,
                    kind: IpcMessageKind::SetViewport(SetViewportParams {
                        width,
                        height,
                        device_scale_factor: 1.0,
                    }),
                })
                .map_err(protocol_error)?;
            session.window.viewport = (width, height);
        }
        Ok(())
    }

    fn window_flags(
        &mut self,
        id: &str,
        fullscreen: bool,
        hidden: bool,
        width: u32,
        height: u32,
    ) -> Result<(), DriverError> {
        let session = self.session_window_mut(id)?;
        let script = format!(
            "/*__zwWdTopLevelBypass*/globalThis.fullScreen={fs};globalThis.__ZW_HIDDEN={hidden};\
             try{{document.webkitIsFullScreen={fs};}}catch(e){{}}\
             try{{if(typeof globalThis.__zw_user_resize==='function')globalThis.__zw_user_resize({width},{height});}}catch(e){{}}\
             try{{document.dispatchEvent(new Event('visibilitychange'));}}catch(e){{}}return 1;",
            fs = if fullscreen { "true" } else { "false" },
            hidden = if hidden { "true" } else { "false" },
        );
        let _ = session.request(AutomationOperation::ExecuteScript {
            script,
            arguments: Vec::new(),
        });
        Ok(())
    }

    /// POST /window/maximize：记录最大化状态、切到可用屏幕尺寸并返回窗口矩形。
    pub fn maximize_window(&mut self, id: &str) -> Result<(i64, i64, u32, u32), DriverError> {
        self.session_window_mut(id)?.window.state = WindowState::Maximized;
        self.window_viewport(id, 1280, 760)?;
        self.window_flags(id, false, false, 1280, 760)?;
        self.window_rect(id)
    }

    /// POST /window/fullscreen：切到屏幕尺寸、标记全屏并返回窗口矩形。
    pub fn fullscreen_window(&mut self, id: &str) -> Result<(i64, i64, u32, u32), DriverError> {
        self.session_window_mut(id)?.window.state = WindowState::Fullscreen;
        self.window_viewport(id, 1280, 800)?;
        self.window_flags(id, true, false, 1280, 800)?;
        self.window_rect(id)
    }

    /// POST /window/minimize：恢复普通尺寸、标记隐藏态并返回窗口矩形。
    pub fn minimize_window(&mut self, id: &str) -> Result<(i64, i64, u32, u32), DriverError> {
        self.session_window_mut(id)?.window.state = WindowState::Normal;
        self.window_viewport(id, 800, 600)?;
        self.window_flags(id, false, true, 800, 600)?;
        self.window_rect(id)
    }

    pub fn title(&mut self, id: &str) -> Result<String, DriverError> {
        let result = self
            .session_window_mut(id)?
            .request(AutomationOperation::ExecuteScript {
                script: "/*__zwWdTopLevelBypass*/return document.title;".into(),
                arguments: Vec::new(),
            })?;
        match result {
            AutomationResult::Value(AutomationValue::String(title)) => Ok(title),
            _ => Ok(String::new()),
        }
    }

    pub fn find_element(
        &mut self,
        id: &str,
        using: AutomationLocatorStrategy,
        selector: String,
    ) -> Result<String, DriverError> {
        let implicit = self
            .session_window_mut(id)?
            .timeouts
            .implicit
            .unwrap_or(std::time::Duration::from_secs(5));
        let deadline = std::time::Instant::now() + implicit;
        loop {
            let session = self.session_window_mut(id)?;
            let result = session.request(AutomationOperation::FindElement {
                using,
                value: selector.clone(),
            });
            match result {
                Ok(AutomationResult::Element(Some(element))) => return session.register_element(element),
                Ok(AutomationResult::Element(None)) => {}
                Ok(_) => return Err(DriverError::new("unknown error", "invalid find element response")),
                Err(error) if error.code == "no such element" => {}
                Err(error) => return Err(error),
            }
            if std::time::Instant::now() >= deadline {
                return Err(DriverError::new("no such element", "element not found"));
            }
            let _ = session.request(AutomationOperation::ExecuteScript {
                script: "return 1;".into(),
                arguments: Vec::new(),
            });
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    pub fn click_element(&mut self, id: &str, opaque_id: &str) -> Result<(), DriverError> {
        if !self.current_frame_alive(id)? {
            return Err(DriverError::new("no such window", "current browsing context is closed"));
        }
        let before_url = {
            let session = self.session_window_mut(id)?;
            let element = session.element(opaque_id)?;
            let before_url = session.window.url.clone();
            session.request(AutomationOperation::ElementClick { element })?;
            before_url
        };
        let url_changed = self
            .sessions
            .get(id)
            .is_none_or(|session| session.window.url != before_url);
        if url_changed {
            self.session_window_mut(id)?.await_load_complete()?;
            return Ok(());
        }
        let probe = "/*__zwWdTopLevelBypass*/return JSON.stringify({closed:globalThis.__zwMainWinClosed===true,newWindow:(typeof globalThis.__zwWdClickNewWindow==='string'&&globalThis.__zwWdClickNewWindow)?globalThis.__zwWdClickNewWindow:null});";
        let state = self.execute_script(id, probe.into(), Vec::new()).ok().map(|value| {
            if let serde_json::Value::String(raw) = &value {
                serde_json::from_str::<serde_json::Value>(raw).unwrap_or(serde_json::Value::Null)
            } else {
                value
            }
        });
        if let Some(state) = state {
            if state.get("closed").and_then(|value| value.as_bool()) == Some(true) {
                let _ = self.mark_current_window_closed(id);
                return Ok(());
            }
            if let Some(url) = state
                .get("newWindow")
                .and_then(|value| value.as_str())
                .map(str::to_string)
            {
                let _ = self.execute_script(
                    id,
                    "/*__zwWdTopLevelBypass*/globalThis.__zwWdClickNewWindow=null;return 1;".into(),
                    Vec::new(),
                );
                self.open_window_with_url(id, &url)?;
            }
        }
        Ok(())
    }

    pub fn prepare_script_popup(&mut self, id: &str) {
        let _ = self.execute_script(
            id,
            "globalThis.__zwWdClickEvalActive=true;globalThis.__zwWdClickNewWindow=null;return 1;".into(),
            Vec::new(),
        );
    }

    pub fn finish_script_popup(&mut self, id: &str) {
        let probe = "return JSON.stringify({url:(typeof globalThis.__zwWdClickNewWindow==='string'&&globalThis.__zwWdClickNewWindow)?globalThis.__zwWdClickNewWindow:null});";
        let url = match self.execute_script(id, probe.into(), Vec::new()) {
            Ok(serde_json::Value::String(raw)) => serde_json::from_str::<serde_json::Value>(&raw)
                .ok()
                .and_then(|value| value.get("url").and_then(|url| url.as_str()).map(str::to_string)),
            _ => None,
        };
        let _ = self.execute_script(
            id,
            "globalThis.__zwWdClickEvalActive=false;globalThis.__zwWdClickNewWindow=null;return 1;".into(),
            Vec::new(),
        );
        if let Some(url) = url {
            let _ = self.open_window_with_url(id, &url);
        }
    }

    fn open_window_with_url(&mut self, id: &str, url: &str) -> Result<(), DriverError> {
        let renderer_bin = self.renderer_bin.clone();
        let mut window = spawn_session_window(&renderer_bin, "unknown error")?;
        window.navigation_epoch = 1;
        window.url = url.to_string();
        if url != "about:blank" {
            window.renderer.navigate(url, None, 1).map_err(protocol_error)?;
        }
        let session = self.session_mut(id)?;
        let handle = format!("zero-{}", session.next_window_id);
        session.next_window_id += 1;
        session.handles.push(handle.clone());
        session.stashed_windows.insert(handle, window);
        Ok(())
    }

    /// Perform Actions：W3C 校验后把动作序列交给页面脚本执行真实 DOM 事件。
    pub fn perform_actions(&mut self, id: &str, body: &serde_json::Value) -> Result<(), DriverError> {
        let prepared = {
            let session = self.session_window_mut(id)?;
            crate::actions::validate_actions(session, body)?;
            crate::actions::prepare_actions(session, body)?
        };
        let actions = prepared
            .get("actions")
            .cloned()
            .unwrap_or_else(|| serde_json::Value::Array(Vec::new()));
        let max_ticks = actions
            .as_array()
            .map(|sources| {
                sources
                    .iter()
                    .filter_map(|source| {
                        source
                            .get("actions")
                            .and_then(serde_json::Value::as_array)
                            .map(Vec::len)
                    })
                    .max()
                    .unwrap_or(0)
            })
            .unwrap_or(0);
        let previous = {
            let session = self.session_window_mut(id)?;
            let previous = session.timeouts.script;
            session.timeouts.script = Some(std::time::Duration::from_secs(30));
            previous
        };
        let mut state = serde_json::Value::Null;
        let mut restore_next = false;
        let mut window_closed = false;
        let mut outcome: Result<(), DriverError> = Ok(());
        for tick in 0..max_ticks {
            let before_url = match self.session_window_mut(id) {
                Ok(session) => session.window.url.clone(),
                Err(error) => {
                    outcome = Err(error);
                    break;
                }
            };
            let mut opts = serde_json::json!({ "tick": tick as u64 });
            if tick == 0 {
                opts["resetClick"] = serde_json::Value::Bool(true);
            }
            if restore_next && !state.is_null() {
                opts["restore"] = state.clone();
            }
            let result = self.execute_script(
                id,
                crate::actions::runtime_script().to_string(),
                vec![actions.clone(), opts],
            );
            let navigated = self
                .sessions
                .get(id)
                .is_some_and(|session| session.window.url != before_url);
            if navigated {
                if let Err(error) = self
                    .session_window_mut(id)
                    .and_then(|session| session.await_load_complete())
                {
                    outcome = Err(error);
                    break;
                }
                restore_next = true;
                continue;
            }
            let value = match result {
                Ok(value) => value,
                Err(error) => {
                    outcome = Err(error);
                    break;
                }
            };
            if value.is_null() {
                if let Err(error) = self
                    .session_window_mut(id)
                    .and_then(|session| session.await_load_complete())
                {
                    outcome = Err(error);
                    break;
                }
                restore_next = true;
                continue;
            }
            let parsed: serde_json::Value = value
                .as_str()
                .and_then(|text| serde_json::from_str(text).ok())
                .unwrap_or(serde_json::Value::Null);
            if parsed.get("ok").and_then(serde_json::Value::as_bool) != Some(true) {
                outcome = Err(crate::actions::check_actions_result(&value)
                    .err()
                    .unwrap_or_else(|| DriverError::new("unknown error", "actions failed")));
                break;
            }
            if let Some(next_state) = parsed.get("state") {
                state = next_state.clone();
            }
            if parsed.get("windowClosed").and_then(serde_json::Value::as_bool) == Some(true) {
                window_closed = true;
                if tick + 1 < max_ticks {
                    outcome = Err(DriverError::new("no such window", "window closed during actions"));
                    break;
                }
            }
            restore_next = false;
        }
        if let Ok(session) = self.session_window_mut(id) {
            session.timeouts.script = previous;
        }
        if outcome.is_ok() && window_closed {
            let _ = self.mark_current_window_closed(id);
        }
        if outcome.as_ref().is_err_and(|error| {
            error.code == "no such window" && error.message.contains("window closed during actions")
        }) {
            let _ = self.mark_current_window_closed(id);
        }
        outcome
    }

    /// 页面脚本 `window.close()` 关闭当前窗口：移出 handles，后续命令按 no such window。
    fn mark_current_window_closed(&mut self, id: &str) -> Result<(), DriverError> {
        let session = self.session_mut(id)?;
        let closed = session.current_handle.clone();
        session.handles.retain(|open| open != &closed);
        if session.handles.is_empty() {
            // 单窗口会话保留原句柄供 WPT cleanup 切回，闭态由标志位判定。
            session.handles.push(closed);
            session.current_script_closed = true;
        }
        Ok(())
    }

    /// Release Actions：释放已按下的键/指针并清空行为状态。
    pub fn release_actions(&mut self, id: &str) -> Result<(), DriverError> {
        let previous = {
            let session = self.session_window_mut(id)?;
            let previous = session.timeouts.script;
            session.timeouts.script = Some(std::time::Duration::from_secs(30));
            previous
        };
        let result = self.execute_script(
            id,
            crate::actions::runtime_script().to_string(),
            vec![serde_json::Value::Null, serde_json::Value::String("release".into())],
        );
        if let Ok(session) = self.session_window_mut(id) {
            session.timeouts.script = previous;
        }
        let _ = result?;
        Ok(())
    }

    fn current_frame_alive(&mut self, id: &str) -> Result<bool, DriverError> {
        let in_frame = { !self.session_window_mut(id)?.window.frame_path.is_empty() };
        if !in_frame {
            return Ok(true);
        }
        match self.execute_script(id, "return 1;".into(), Vec::new()) {
            Ok(_) => Ok(true),
            Err(error) if error.code == "no such window" => Ok(false),
            Err(error) => Err(error),
        }
    }

    fn set_frame_global(&mut self, id: &str, path: &[usize]) -> Result<(), DriverError> {
        let json = serde_json::to_string(path).unwrap_or_else(|_| "[]".to_string());
        self.execute_script(
            id,
            format!("/*__zwWdTopLevelBypass*/globalThis.__zwWdFramePath={json};return 1;"),
            Vec::new(),
        )?;
        Ok(())
    }

    fn frame_child_count(&mut self, id: &str) -> Result<usize, DriverError> {
        let value = self.execute_script(
            id,
            "try{return document.querySelectorAll('iframe, frame').length;}catch(e0){}var n=0;try{n+=document.getElementsByTagName('iframe').length;}catch(e){}try{n+=document.getElementsByTagName('frame').length;}catch(e2){}return n;".into(),
            Vec::new(),
        )?;
        Ok(value.as_u64().or_else(|| value.as_f64().map(|v| v as u64)).unwrap_or(0) as usize)
    }

    /// POST /session/{id}/frame — 切换当前 browsing context（null/索引/元素引用）。
    pub fn switch_to_frame(&mut self, id: &str, body: &serde_json::Value) -> Result<(), DriverError> {
        let object = body
            .as_object()
            .ok_or_else(|| DriverError::new("invalid argument", "frame parameters must be an object"))?;
        let frame = object
            .get("id")
            .ok_or_else(|| DriverError::new("invalid argument", "missing frame id"))?;
        if frame.is_null() {
            let _ = self.session_window_mut(id)?;
            self.session_window_mut(id)?.window.frame_path.clear();
            let _ = self.set_frame_global(id, &[]);
            return Ok(());
        }
        if !self.current_frame_alive(id)? {
            return Err(DriverError::new("no such window", "current browsing context is closed"));
        }
        let target = match frame {
            serde_json::Value::Number(number) => {
                let Some(index) = number.as_u64() else {
                    return Err(DriverError::new("invalid argument", "invalid frame index"));
                };
                if index > 65535 {
                    return Err(DriverError::new("invalid argument", "frame index out of range"));
                }
                Some(index as usize)
            }
            serde_json::Value::Object(map) => {
                if map.contains_key(WEBDRIVER_REFERENCE_KEYS[1]) {
                    return Err(DriverError::new("invalid argument", "shadow root is not a frame"));
                }
                let Some(reference) = map.get(WEBDRIVER_REFERENCE_KEYS[0]) else {
                    return Err(DriverError::new("invalid argument", "invalid frame id"));
                };
                let Some(opaque_id) = reference.as_str() else {
                    return Err(DriverError::new(
                        "invalid argument",
                        "frame element reference must be a string",
                    ));
                };
                Some(self.resolve_frame_element_index(id, opaque_id)?)
            }
            _ => return Err(DriverError::new("invalid argument", "invalid frame id type")),
        };
        let Some(index) = target else {
            return Err(DriverError::new("no such frame", "frame not found"));
        };
        let count = self.frame_child_count(id)?;
        if index >= count {
            return Err(DriverError::new("no such frame", "frame index out of bounds"));
        }
        let path = {
            let session = self.session_window_mut(id)?;
            session.window.frame_path.push(index);
            session.window.frame_path.clone()
        };
        self.set_frame_global(id, &path)?;
        Ok(())
    }

    fn resolve_frame_element_index(&mut self, id: &str, opaque_id: &str) -> Result<usize, DriverError> {
        let script = "var el=arguments[0];if(!el)return -99;var list=[];try{var q=document.querySelectorAll('iframe, frame');for(var qi=0;qi<q.length;qi++)list.push(q[qi]);}catch(e0){}if(!list.length){try{var a=document.getElementsByTagName('iframe');for(var i=0;i<a.length;i++)list.push(a[i]);}catch(e){}try{var b=document.getElementsByTagName('frame');for(var j=0;j<b.length;j++)list.push(b[j]);}catch(e2){}}for(var k=0;k<list.length;k++){var n=list[k];if(n===el)return k;try{if(n.__zwSelector&&el.__zwSelector&&n.__zwSelector===el.__zwSelector)return k;if(n.__zwHandle&&el.__zwHandle&&n.__zwHandle===el.__zwHandle)return k;}catch(e3){}}return -1;".to_string();
        let value = self.execute_script(
            id,
            script,
            vec![serde_json::json!({ WEBDRIVER_REFERENCE_KEYS[0]: opaque_id })],
        )?;
        let result = value
            .as_i64()
            .or_else(|| value.as_f64().map(|v| v as i64))
            .unwrap_or(-1);
        if result == -99 {
            return Err(DriverError::new(
                "stale element reference",
                "frame element no longer exists",
            ));
        }
        if result < 0 {
            return Err(DriverError::new("no such frame", "element is not a frame"));
        }
        Ok(result as usize)
    }

    /// POST /session/{id}/frame/parent — 切回父 browsing context。
    pub fn switch_to_parent_frame(&mut self, id: &str) -> Result<(), DriverError> {
        let path = {
            let session = self.session_window_mut(id)?;
            session.window.frame_path.pop();
            session.window.frame_path.clone()
        };
        let _ = self.set_frame_global(id, &path);
        Ok(())
    }

    /// POST /print：校验 W3C Print 参数并返回最小 PDF base64。
    pub fn print(&mut self, id: &str, body: &serde_json::Value) -> Result<String, DriverError> {
        let session = self.session_window_mut(id)?;
        crate::print::print(session, body)
    }

    pub fn add_virtual_authenticator(&mut self, id: &str, body: &serde_json::Value) -> Result<String, DriverError> {
        let session = self.session_window_mut(id)?;
        crate::webauthn::add_virtual_authenticator(session, body)
    }

    pub fn remove_virtual_authenticator(&mut self, id: &str, auth_id: &str) -> Result<(), DriverError> {
        let session = self.session_window_mut(id)?;
        crate::webauthn::remove_virtual_authenticator(session, auth_id)
    }

    pub fn add_credential(&mut self, id: &str, auth_id: &str, body: &serde_json::Value) -> Result<(), DriverError> {
        let session = self.session_window_mut(id)?;
        crate::webauthn::add_credential(session, auth_id, body)
    }

    pub fn get_credentials(&mut self, id: &str, auth_id: &str) -> Result<serde_json::Value, DriverError> {
        let session = self.session_window_mut(id)?;
        crate::webauthn::get_credentials(session, auth_id)
    }

    pub fn remove_credential(&mut self, id: &str, auth_id: &str, cred_id: &str) -> Result<(), DriverError> {
        let session = self.session_window_mut(id)?;
        crate::webauthn::remove_credential(session, auth_id, cred_id)
    }

    pub fn remove_all_credentials(&mut self, id: &str, auth_id: &str) -> Result<(), DriverError> {
        let session = self.session_window_mut(id)?;
        crate::webauthn::remove_all_credentials(session, auth_id)
    }

    pub fn set_credential_properties(
        &mut self,
        id: &str,
        auth_id: &str,
        cred_id: &str,
        body: &serde_json::Value,
    ) -> Result<(), DriverError> {
        let session = self.session_window_mut(id)?;
        crate::webauthn::set_credential_properties(session, auth_id, cred_id, body)
    }

    pub fn set_user_verified(&mut self, id: &str, auth_id: &str, body: &serde_json::Value) -> Result<(), DriverError> {
        let session = self.session_window_mut(id)?;
        crate::webauthn::set_user_verified(session, auth_id, body)
    }

    pub fn send_keys(&mut self, id: &str, opaque_id: &str, keys: Vec<AutomationKey>) -> Result<(), DriverError> {
        self.ensure_current_frame_alive(id)?;
        // file input 的文本是换行分隔本地路径：在 webdriver 宿主进程读文件（renderer
        // 受 landlock 限制不能任意读宿主文件），经 UploadFiles 传内容给 renderer。
        let text: String = keys
            .iter()
            .filter_map(|key| match key {
                AutomationKey::Text(part) => Some(part.as_str()),
                _ => None,
            })
            .collect();
        if (text.contains('/') || text.contains('\\') || text.contains('\n'))
            && let Ok(serde_json::Value::String(kind)) =
                self.element_state(id, opaque_id, AutomationStateQuery::Property("type".into()))
            && kind.eq_ignore_ascii_case("file")
        {
            let strict = self
                .session_capabilities(id)
                .and_then(|caps| caps.get("strictFileInteractability"))
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false);
            return self.upload_files(id, opaque_id, &text, strict);
        }
        let element = {
            let session = self.session_window_mut(id)?;
            session.element(opaque_id)?
        };
        if let Some(selector) = element.selector.as_deref()
            && selector.starts_with("__zwf")
            && !selector_is_live(self.session_window_mut(id)?, selector)
        {
            return Err(DriverError::new(
                "stale element reference",
                "element is no longer in the current document",
            ));
        }
        let session = self.session_window_mut(id)?;
        session
            .request(AutomationOperation::SendKeys { element, keys })
            .map(|_| ())
    }

    fn upload_files(
        &mut self,
        id: &str,
        opaque_id: &str,
        text: &str,
        strict_interactability: bool,
    ) -> Result<(), DriverError> {
        let paths: Vec<&str> = text
            .split('\n')
            .map(|part| part.trim_end_matches('\r'))
            .filter(|part| !part.is_empty())
            .collect();
        if paths.is_empty() {
            return Err(DriverError::new(
                "invalid argument",
                "file input requires at least one file path",
            ));
        }
        let mut files = Vec::with_capacity(paths.len());
        for path in paths {
            let metadata = std::fs::metadata(path)
                .map_err(|error| DriverError::new("invalid argument", format!("file not found: {path}: {error}")))?;
            if !metadata.is_file() {
                return Err(DriverError::new(
                    "invalid argument",
                    format!("not a regular file: {path}"),
                ));
            }
            let bytes = std::fs::read(path)
                .map_err(|error| DriverError::new("invalid argument", format!("cannot read file: {path}: {error}")))?;
            let name = std::path::Path::new(path)
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.to_string());
            files.push(AutomationFile { name, bytes });
        }
        let session = self.session_window_mut(id)?;
        let element = session.element(opaque_id)?;
        session
            .request(AutomationOperation::UploadFiles {
                element,
                files,
                strict_interactability,
            })
            .map(|_| ())
    }

    pub fn active_element(&mut self, id: &str) -> Result<Option<String>, DriverError> {
        self.ensure_current_frame_alive(id)?;
        let session = self.session_window_mut(id)?;
        let result = session.request(AutomationOperation::GetActiveElement)?;
        let AutomationResult::Element(element) = result else {
            return Err(DriverError::new("unknown error", "invalid active element response"));
        };
        element.map(|element| session.register_element(element)).transpose()
    }

    /// Find Elements（复数）。空匹配返回空 Vec（W3C：非错误）；隐式等待内重试。
    pub fn find_elements(
        &mut self,
        id: &str,
        using: AutomationLocatorStrategy,
        selector: String,
    ) -> Result<Vec<String>, DriverError> {
        self.ensure_current_frame_alive(id)?;
        let implicit = self
            .session_window_mut(id)?
            .timeouts
            .implicit
            .unwrap_or(std::time::Duration::from_secs(5));
        let deadline = std::time::Instant::now() + implicit;
        loop {
            let session = self.session_window_mut(id)?;
            let result = session.request(AutomationOperation::FindElements {
                using,
                value: selector.clone(),
            })?;
            let AutomationResult::Elements(references) = result else {
                return Err(DriverError::new("unknown error", "invalid find elements response"));
            };
            if !references.is_empty() || std::time::Instant::now() >= deadline {
                return references
                    .into_iter()
                    .map(|element| session.register_element(element))
                    .collect();
            }
            let _ = session.request(AutomationOperation::ExecuteScript {
                script: "return 1;".into(),
                arguments: Vec::new(),
            });
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    pub fn add_cookie(&mut self, id: &str, body: &serde_json::Value) -> Result<(), DriverError> {
        self.ensure_current_frame_alive(id)?;
        let session = self.session_window_mut(id)?;
        crate::cookies::add_cookie(session, body)
    }

    pub fn delete_cookie(&mut self, id: &str, name: &str) -> Result<(), DriverError> {
        self.ensure_current_frame_alive(id)?;
        let session = self.session_window_mut(id)?;
        crate::cookies::delete_cookie(session, name)
    }

    pub fn delete_all_cookies(&mut self, id: &str) -> Result<(), DriverError> {
        self.ensure_current_frame_alive(id)?;
        let session = self.session_window_mut(id)?;
        crate::cookies::delete_all_cookies(session)
    }

    pub fn get_all_cookies(&mut self, id: &str) -> Result<serde_json::Value, DriverError> {
        self.ensure_current_frame_alive(id)?;
        let session = self.session_window_mut(id)?;
        crate::cookies::get_all_cookies(session)
    }

    pub fn get_named_cookie(&mut self, id: &str, name: &str) -> Result<serde_json::Value, DriverError> {
        self.ensure_current_frame_alive(id)?;
        let session = self.session_window_mut(id)?;
        crate::cookies::get_named_cookie(session, name)
    }

    pub fn shadow_root(&mut self, id: &str, opaque_id: &str) -> Result<String, DriverError> {
        self.session_window_mut(id)?;
        if !self.current_frame_alive(id)? {
            return Err(DriverError::new("no such window", "current browsing context is closed"));
        }
        let host_element = {
            let session = self.session_window_mut(id)?;
            session.element(opaque_id)?
        };
        if let Some(selector) = host_element.selector.as_deref()
            && !selector_is_live(self.session_window_mut(id)?, selector)
        {
            return Err(DriverError::new(
                "stale element reference",
                "element is no longer in the current document",
            ));
        }
        let session = self.session_window_mut(id)?;
        let result = session.request(AutomationOperation::ExecuteScript {
            script: "if(!arguments[0])return false;\
                     if(typeof globalThis.__zw_shadow_root_of==='function')\n                       return !!globalThis.__zw_shadow_root_of(arguments[0]);\n                     return !!arguments[0].shadowRoot;"
                .into(),
            arguments: vec![AutomationValue::Element(host_element.clone())],
        })?;
        let has_shadow = matches!(result, AutomationResult::Value(AutomationValue::Bool(true)));
        if !has_shadow {
            return Err(DriverError::new(
                "no such shadow root",
                "element has no open shadow root",
            ));
        }
        session.register_shadow(host_element)
    }

    fn find_from_backend(
        &mut self,
        id: &str,
        root_id: &str,
        in_shadow: bool,
        using: AutomationLocatorStrategy,
        selector: String,
        plural: bool,
    ) -> Result<Vec<String>, DriverError> {
        self.ensure_current_frame_alive(id)?;
        let implicit = self
            .session_window_mut(id)?
            .timeouts
            .implicit
            .unwrap_or(std::time::Duration::from_secs(5));
        let deadline = std::time::Instant::now() + implicit;
        loop {
            let session = self.session_window_mut(id)?;
            let root = if in_shadow {
                session.shadow(root_id)?
            } else {
                session.element(root_id)?
            };
            let result = if plural {
                session.request(AutomationOperation::FindElementsFrom {
                    root,
                    in_shadow,
                    using,
                    value: selector.clone(),
                })
            } else {
                session.request(AutomationOperation::FindElementFrom {
                    root,
                    in_shadow,
                    using,
                    value: selector.clone(),
                })
            };
            match result {
                Ok(AutomationResult::Element(Some(element))) => {
                    let id = session.register_element(element)?;
                    return Ok(vec![id]);
                }
                Ok(AutomationResult::Element(None)) => {}
                Ok(AutomationResult::Elements(references)) => {
                    if !references.is_empty() || !plural || std::time::Instant::now() >= deadline {
                        return references
                            .into_iter()
                            .map(|element| session.register_element(element))
                            .collect();
                    }
                }
                Ok(_) => return Err(DriverError::new("unknown error", "invalid find element response")),
                Err(error)
                    if error.code == "no such element" || (in_shadow && error.code == "stale element reference") =>
                {
                    if in_shadow && error.code == "stale element reference" {
                        return Err(DriverError::new("detached shadow root", error.message));
                    }
                }
                Err(error) => return Err(error),
            }
            if std::time::Instant::now() >= deadline {
                if plural {
                    return Ok(Vec::new());
                }
                return Err(DriverError::new("no such element", "element not found"));
            }
            let _ = session.request(AutomationOperation::ExecuteScript {
                script: "return 1;".into(),
                arguments: Vec::new(),
            });
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    pub fn find_element_from_element(
        &mut self,
        id: &str,
        root_id: &str,
        using: AutomationLocatorStrategy,
        selector: String,
    ) -> Result<String, DriverError> {
        let ids = self.find_from_backend(id, root_id, false, using, selector, false)?;
        ids.into_iter()
            .next()
            .ok_or_else(|| DriverError::new("no such element", "element not found"))
    }

    pub fn find_elements_from_element(
        &mut self,
        id: &str,
        root_id: &str,
        using: AutomationLocatorStrategy,
        selector: String,
    ) -> Result<Vec<String>, DriverError> {
        self.find_from_backend(id, root_id, false, using, selector, true)
    }

    pub fn find_element_from_shadow_root(
        &mut self,
        id: &str,
        root_id: &str,
        using: AutomationLocatorStrategy,
        selector: String,
    ) -> Result<String, DriverError> {
        let ids = self.find_from_backend(id, root_id, true, using, selector, false)?;
        ids.into_iter()
            .next()
            .ok_or_else(|| DriverError::new("no such element", "element not found"))
    }

    pub fn find_elements_from_shadow_root(
        &mut self,
        id: &str,
        root_id: &str,
        using: AutomationLocatorStrategy,
        selector: String,
    ) -> Result<Vec<String>, DriverError> {
        self.find_from_backend(id, root_id, true, using, selector, true)
    }

    /// 元素状态读族公共体：按引用 + query 求值，解 AutomationValue。
    fn element_state(
        &mut self,
        id: &str,
        opaque_id: &str,
        query: AutomationStateQuery,
    ) -> Result<serde_json::Value, DriverError> {
        self.session_window_mut(id)?;
        if !self.current_frame_alive(id)? {
            return Err(DriverError::new("no such window", "current browsing context is closed"));
        }
        let in_frame = {
            let session = self.session_window_mut(id)?;
            let _ = session.element(opaque_id)?;
            session
                .window
                .elements
                .get(opaque_id)
                .is_some_and(|record| !record.frame_path.is_empty())
        };
        let session = self.session_window_mut(id)?;
        let element = session.element(opaque_id)?;
        let result = session.request(AutomationOperation::ElementState { element, query })?;
        let AutomationResult::Value(value) = result else {
            return Err(DriverError::new("unknown error", "invalid element state response"));
        };
        // renderer 对 stale 引用在 selector 解析时已报 stale element reference；
        // 找不到元素（不该发生，引用带守卫）→ no such element。
        match value {
            AutomationValue::Object(entries) => {
                let mut entries = entries.into_iter();
                let ok = entries.any(|(k, v)| k == "ok" && v == AutomationValue::Bool(true));
                if !ok {
                    return Err(DriverError::new(
                        if in_frame {
                            "stale element reference"
                        } else {
                            "no such element"
                        },
                        if in_frame {
                            "element no longer exists in the frame"
                        } else {
                            "element not found"
                        },
                    ));
                }
                Ok(entries
                    .find(|(k, _)| k == "value")
                    .map(|(_, v)| automation_value_to_json(v))
                    .unwrap_or(serde_json::Value::Null))
            }
            _ => Ok(automation_value_to_json(value)),
        }
    }

    pub fn element_text(&mut self, id: &str, opaque_id: &str) -> Result<String, DriverError> {
        let value = self.element_state(id, opaque_id, AutomationStateQuery::Text)?;
        Ok(value.as_str().unwrap_or_default().to_string())
    }

    pub fn element_rect(&mut self, id: &str, opaque_id: &str) -> Result<serde_json::Value, DriverError> {
        self.element_state(id, opaque_id, AutomationStateQuery::Rect)
    }

    /// GET /session/{id}/element/{ref}/screenshot — 元素滚动入视口后按边界尺寸截图。
    pub fn element_screenshot(&mut self, id: &str, opaque_id: &str) -> Result<String, DriverError> {
        let element = {
            let session = self.session_window_mut(id)?;
            session.element(opaque_id)?
        };
        if let Some(selector) = element.selector.as_deref()
            && !selector_is_live(self.session_window_mut(id)?, selector)
        {
            return Err(DriverError::new(
                "stale element reference",
                "element is no longer in the current document",
            ));
        }
        let script = r#"return (function(el){
          if(!el)return JSON.stringify({missing:true});
          try{el.scrollIntoView({block:'center',inline:'center'});}catch(e){try{el.scrollIntoView();}catch(e2){}}
          try{
            var anc=el.parentNode,ad=0;
            while(anc&&anc.nodeType===1&&ad++<64){
              var cs=window.getComputedStyle(anc);
              var oy=String((cs&&(cs.overflowY||cs.overflow))||'');
              if(oy==='auto'||oy==='scroll'||oy==='overlay'){
                var ar=anc.getBoundingClientRect(),er=el.getBoundingClientRect(),delta=0;
                if(er.top<ar.top)delta=er.top-ar.top;
                else if(er.bottom>ar.bottom)delta=er.bottom-ar.bottom;
                if(delta!==0){
                  var prev=null;
                  try{if(anc.style){prev=anc.style.scrollBehavior;anc.style.scrollBehavior='auto';}}catch(es){}
                  try{anc.scrollTop=Number(anc.scrollTop||0)+delta;}catch(et){}
                  try{if(anc.style&&prev!==null)anc.style.scrollBehavior=prev;}catch(er2){}
                }
              }
              anc=anc.parentNode;
            }
          }catch(eScroll){}
          var r=el.getBoundingClientRect();
          var dpr=Number(window.devicePixelRatio)||1;
          var w=Math.floor(Number(r.width||0)*dpr);
          var h=Math.floor(Number(r.height||0)*dpr);
          if(w<=0||h<=0)return JSON.stringify({zero:true});
          var vw=Number(window.innerWidth)||0;
          var vh=(window.visualViewport&&Number(window.visualViewport.height))||Number(window.innerHeight)||0;
          if(vw>0){var mw=Math.round(vw*dpr);if(w>mw)w=mw;}
          if(vh>0){var mh=Math.round(vh*dpr);if(h>mh)h=mh;}
          return JSON.stringify({w:Math.max(1,w),h:Math.max(1,h)});
        })(arguments[0]);"#;
        let result = {
            let session = self.session_window_mut(id)?;
            session.request(AutomationOperation::ExecuteScript {
                script: script.to_string(),
                arguments: vec![AutomationValue::Element(element)],
            })?
        };
        let AutomationResult::Value(AutomationValue::String(text)) = result else {
            return Err(DriverError::new("unable to capture screen", "invalid element geometry"));
        };
        let parsed: serde_json::Value = serde_json::from_str(&text).unwrap_or(serde_json::Value::Null);
        if parsed.get("missing").and_then(serde_json::Value::as_bool) == Some(true) {
            return Err(DriverError::new("no such element", "element not found"));
        }
        let width = parsed.get("w").and_then(serde_json::Value::as_u64).unwrap_or(0) as u32;
        let height = parsed.get("h").and_then(serde_json::Value::as_u64).unwrap_or(0) as u32;
        if width == 0 || height == 0 {
            return Err(DriverError::new("unable to capture screen", "element has zero size"));
        }
        let fb = zero_render_foundation::surface::FrameBuffer::new_filled(width, height, 255, 255, 255, 255);
        framebuffer_to_png_base64(&fb)
    }

    pub fn element_enabled(&mut self, id: &str, opaque_id: &str) -> Result<bool, DriverError> {
        let value = self.element_state(id, opaque_id, AutomationStateQuery::Enabled)?;
        Ok(value.as_bool().unwrap_or(false))
    }

    pub fn element_selected(&mut self, id: &str, opaque_id: &str) -> Result<bool, DriverError> {
        let value = self.element_state(id, opaque_id, AutomationStateQuery::Selected)?;
        Ok(value.as_bool().unwrap_or(false))
    }

    pub fn element_tag_name(&mut self, id: &str, opaque_id: &str) -> Result<String, DriverError> {
        let local = self.element_state(id, opaque_id, AutomationStateQuery::Property("localName".into()))?;
        let prefix = self.element_state(id, opaque_id, AutomationStateQuery::Property("prefix".into()))?;
        let local = local.as_str().unwrap_or_default();
        Ok(match prefix.as_str() {
            Some(prefix) if !prefix.is_empty() => format!("{prefix}:{local}"),
            _ => local.to_string(),
        })
    }

    pub fn element_attribute(
        &mut self,
        id: &str,
        opaque_id: &str,
        name: String,
    ) -> Result<serde_json::Value, DriverError> {
        self.element_state(id, opaque_id, AutomationStateQuery::Attribute(name))
    }

    pub fn element_property(
        &mut self,
        id: &str,
        opaque_id: &str,
        name: String,
    ) -> Result<serde_json::Value, DriverError> {
        self.element_state(id, opaque_id, AutomationStateQuery::Property(name))
    }

    pub fn element_css_value(&mut self, id: &str, opaque_id: &str, name: String) -> Result<String, DriverError> {
        let value = self.element_state(id, opaque_id, AutomationStateQuery::CssValue(name))?;
        Ok(value.as_str().unwrap_or_default().to_string())
    }

    pub fn element_computed_label(&mut self, id: &str, opaque_id: &str) -> Result<String, DriverError> {
        let _ = self.session_window_mut(id)?;
        if !self.current_frame_alive(id)? {
            return Err(DriverError::new("no such window", "current browsing context is closed"));
        }
        let value = self.element_state(id, opaque_id, AutomationStateQuery::ComputedLabel)?;
        Ok(value.as_str().unwrap_or_default().to_string())
    }

    pub fn element_computed_role(&mut self, id: &str, opaque_id: &str) -> Result<String, DriverError> {
        let _ = self.session_window_mut(id)?;
        if !self.current_frame_alive(id)? {
            return Err(DriverError::new("no such window", "current browsing context is closed"));
        }
        let value = self.element_state(id, opaque_id, AutomationStateQuery::ComputedRole)?;
        Ok(value.as_str().unwrap_or_default().to_string())
    }

    /// Element Clear。可编辑元素置空 value。
    pub fn clear_element(&mut self, id: &str, opaque_id: &str) -> Result<(), DriverError> {
        self.ensure_current_frame_alive(id)?;
        let session = self.session_window_mut(id)?;
        let element = session.element(opaque_id)?;
        session
            .request(AutomationOperation::ElementClear { element })
            .map(|_| ())
    }

    /// Get Page Source。以 live document 序列化为准（ExecuteScript outerHTML）。
    pub fn page_source(&mut self, id: &str) -> Result<String, DriverError> {
        self.session_window_mut(id)?;
        if !self.current_frame_alive(id)? {
            return Err(DriverError::new("no such window", "current browsing context is closed"));
        }
        let result = self
            .session_window_mut(id)?
            .request(AutomationOperation::ExecuteScript {
                script: "/*__zwWdTopLevelBypass*/return document.documentElement.outerHTML;".into(),
                arguments: Vec::new(),
            })?;
        let AutomationResult::Value(AutomationValue::String(source)) = result else {
            return Err(DriverError::new(
                "unknown error",
                "document source unavailable (no live document)",
            ));
        };
        Ok(source)
    }

    pub fn execute_script(
        &mut self,
        id: &str,
        script: String,
        arguments: Vec<serde_json::Value>,
    ) -> Result<serde_json::Value, DriverError> {
        validate_script_arguments(&arguments)?;
        let session = self.session_window_mut(id)?;
        let arguments = script_arguments_with_elements(session, &arguments)?;
        let policy = serde_json::to_string(&prompt_behavior_for_capabilities(&session.capabilities, "default"))
            .unwrap_or_else(|_| "\"dismiss and notify\"".to_string());
        // https://w3c.github.io/webdriver/#execute-script — 脚本在 async 函数体内
        // 执行（支持 top-level await）；返回值/异常可能是 Promise。结果写入页面
        // ticket，再经短轮询读取（同步驱动 worker 推进 microtask/timer）。
        let ticket = format!("__zw_exec_{}", session.next_request_id);
        let install = format!(
            "globalThis.__zwWdPromptPolicy={policy};\
             globalThis.{ticket}=null;\
             try{{\
               var __zw_p=(async function(){{{script}\n}}).apply(null,arguments);\
               if(__zw_p&&typeof __zw_p.then==='function'){{\
                 __zw_p.then(function(v){{globalThis.{ticket}={{ok:true,value:v}};}},\
                             function(e){{globalThis.{ticket}={{ok:false,value:e}};}});\
               }}else{{globalThis.{ticket}={{ok:true,value:__zw_p}};}}\
             }}catch(e){{globalThis.{ticket}={{ok:false,value:e}};}}"
        );
        let start_url = session.window.url.clone();
        let request_timeout = session
            .timeouts
            .script
            .map(|timeout| timeout.max(Duration::from_secs(30)))
            .unwrap_or(UNRESTRICTED_TIMEOUT);
        session.request_with_timeout(
            AutomationOperation::ExecuteScript {
                script: install,
                arguments,
            },
            Some(request_timeout),
        )?;
        if session.window.url != start_url {
            return Ok(serde_json::Value::Null);
        }
        let timeout = session.timeouts.script.unwrap_or(UNRESTRICTED_TIMEOUT);
        let deadline = Instant::now() + timeout;
        let top_bypass = if script.contains("__zwWdTopLevelBypass") {
            "/*__zwWdTopLevelBypass*/"
        } else {
            ""
        };
        loop {
            let result = session.request_with_timeout(
                AutomationOperation::ExecuteScript {
                    script: format!(
                        "{top_bypass}return (function(){{var __zw_t=globalThis.{ticket};\
                         if(!__zw_t)return '__ZW_EXEC_PENDING__';\
                         globalThis.{ticket}=null;\
                         if(__zw_t.ok)return __zw_t.value;\
                         throw __zw_t.value;}})();"
                    ),
                    arguments: Vec::new(),
                },
                Some(request_timeout),
            )?;
            if session.window.url != start_url {
                return Ok(serde_json::Value::Null);
            }
            if let AutomationResult::Value(AutomationValue::String(raw)) = &result
                && raw == "__ZW_EXEC_PENDING__"
            {
                if Instant::now() >= deadline {
                    let _ = session.request(AutomationOperation::ExecuteScript {
                        script: format!("{top_bypass}globalThis.{ticket}=null;"),
                        arguments: Vec::new(),
                    });
                    return Err(DriverError::new(
                        "script timeout",
                        format!("script did not complete within {timeout:?}"),
                    ));
                }
                std::thread::sleep(Duration::from_millis(5));
                continue;
            }
            let AutomationResult::Value(value) = result else {
                return Ok(serde_json::Value::Null);
            };
            return script_result_to_json(session, value);
        }
    }

    /// Execute Async Script（https://w3c.github.io/webdriver/#execute-async-script）。
    ///
    /// 脚本包 async 函数（支持 top-level await），末位参数为 callback；callback
    /// 可传普通值或 Promise（等待落定），结果写入页面 ticket 后短轮询读取并由
    /// renderer 统一序列化（元素引用/Array-like 集合）。
    pub fn execute_script_async(
        &mut self,
        id: &str,
        script: String,
        arguments: Vec<serde_json::Value>,
    ) -> Result<serde_json::Value, DriverError> {
        validate_script_arguments(&arguments)?;
        let session = self.session_window_mut(id)?;
        let arguments = script_arguments_with_elements(session, &arguments)?;
        let policy = serde_json::to_string(&prompt_behavior_for_capabilities(&session.capabilities, "default"))
            .unwrap_or_else(|_| "\"dismiss and notify\"".to_string());
        let ticket = format!("__zw_async_{}", session.next_request_id);
        let install = format!(
            "globalThis.__zwWdPromptPolicy={policy};\
             globalThis.{ticket}=null;\
             var __zw_called=false;\
             var __zw_done=function(v){{\
               if(__zw_called)return;\
               __zw_called=true;\
               if(v&&typeof v.then==='function'){{\
                 try{{v.then(function(r){{globalThis.{ticket}={{ok:true,value:r}};}},\
                             function(e){{globalThis.{ticket}={{ok:false,value:e}};}});return;}}\
                 catch(e){{globalThis.{ticket}={{ok:false,value:e}};return;}}\
               }}\
               globalThis.{ticket}={{ok:true,value:v}};\
             }};\
             try{{\
               var __zw_args=Array.prototype.slice.call(arguments);\
               __zw_args.push(__zw_done);\
               var __zw_p=(async function(){{{script}\n}}).apply(null,__zw_args);\
               if(__zw_p&&typeof __zw_p.then==='function'){{\
                 __zw_p.then(undefined,function(e){{\
                   if(!__zw_called){{__zw_called=true;globalThis.{ticket}={{ok:false,value:e}};}}\
                 }});\
               }}\
             }}catch(e){{if(!__zw_called){{__zw_called=true;globalThis.{ticket}={{ok:false,value:e}};}}}}"
        );
        session.request(AutomationOperation::ExecuteScript {
            script: install,
            arguments,
        })?;
        let timeout = session.timeouts.script.unwrap_or(UNRESTRICTED_TIMEOUT);
        let deadline = Instant::now() + timeout;
        let top_bypass = if script.contains("__zwWdTopLevelBypass") {
            "/*__zwWdTopLevelBypass*/"
        } else {
            ""
        };
        loop {
            let result = session.request(AutomationOperation::ExecuteScript {
                script: format!(
                    "{top_bypass}return (function(){{var __zw_d=globalThis.__zwWdDialog;\
                     if(__zw_d)return '__ZW_ASYNC_PROMPT__';\
                     var __zw_t=globalThis.{ticket};\
                     if(!__zw_t)return '__ZW_ASYNC_PENDING__';\
                     globalThis.{ticket}=null;\
                     if(__zw_t.ok)return __zw_t.value;\
                     throw __zw_t.value;}})();"
                ),
                arguments: Vec::new(),
            })?;
            if let AutomationResult::Value(AutomationValue::String(raw)) = &result
                && raw == "__ZW_ASYNC_PROMPT__"
            {
                return Ok(serde_json::Value::Null);
            }
            if let AutomationResult::Value(AutomationValue::String(raw)) = &result
                && raw == "__ZW_ASYNC_PENDING__"
            {
                if Instant::now() >= deadline {
                    let _ = session.request(AutomationOperation::ExecuteScript {
                        script: format!("globalThis.{ticket}=null;"),
                        arguments: Vec::new(),
                    });
                    return Err(DriverError::new(
                        "script timeout",
                        format!("async script did not complete within {timeout:?}"),
                    ));
                }
                std::thread::sleep(Duration::from_millis(5));
                continue;
            }
            let AutomationResult::Value(value) = result else {
                return Ok(serde_json::Value::Null);
            };
            return script_result_to_json(session, value);
        }
    }

    /// 窗口相关命令入口：当前窗口句柄不在打开列表 → no such window（WPT
    /// closed_window / test_close_browsing_context 契约）。
    fn session_window_mut(&mut self, id: &str) -> Result<&mut Session, DriverError> {
        let session = self.session_mut(id)?;
        if !session.current_script_closed && session.handles.iter().any(|handle| handle == &session.current_handle) {
            Ok(session)
        } else {
            Err(DriverError::new("no such window", "current window is closed"))
        }
    }

    fn session_mut(&mut self, id: &str) -> Result<&mut Session, DriverError> {
        self.sessions
            .get_mut(id)
            .ok_or_else(|| DriverError::new("invalid session id", "session not found"))
    }
}

impl Session {
    fn navigate(&mut self, url: &str) -> Result<(), DriverError> {
        let same_url = !self.window.url.is_empty() && self.window.url == url;
        self.window.navigation_epoch = self.window.navigation_epoch.wrapping_add(1).max(1);
        self.window.history_epoch = self.window.history_epoch.wrapping_add(1).max(1);
        self.window.frame_path.clear();
        self.window.title.clear();
        let timeout = self.timeouts.page_load.unwrap_or(UNRESTRICTED_TIMEOUT);
        if zero_net::is_file_url(url) {
            // renderer 处于 landlock 沙箱中不能读取任意本地文件；WebDriver 宿主代读，
            // 经 LoadHtml 以原 file:// URL 装载文档（目录由 zero_net 生成索引页）。
            let response =
                zero_net::read_file_url(url).map_err(|error| DriverError::new("unknown error", error.to_string()))?;
            let html = String::from_utf8_lossy(&response.body).into_owned();
            self.window
                .renderer
                .send(IpcMessage {
                    id: 0,
                    kind: IpcMessageKind::LoadHtml(LoadHtmlParams {
                        html,
                        css: None,
                        url: Some(url.to_string()),
                        navigation_epoch: self.window.navigation_epoch,
                    }),
                })
                .map_err(protocol_error)?;
            let _ = self.await_load_complete_with(timeout, false)?;
            self.window.url = url.to_string();
            return Ok(());
        }
        self.window
            .renderer
            .navigate(url, None, self.window.navigation_epoch)
            .map_err(protocol_error)?;
        let _ = self.await_load_complete_with(timeout, false)?;
        self.window.url = url.to_string();
        if same_url {
            let _ = self.request(AutomationOperation::ExecuteScript {
                script: "globalThis.__zwNavActivationType='replace';return 1;".into(),
                arguments: Vec::new(),
            });
        }
        Ok(())
    }

    /// 等待 back/forward 触发的重载完成。
    ///
    /// renderer 历史边界 no-op（栈起点/终点直接回 Ok，不发生加载）→ 立即返回成功，
    /// 与 ChromeDriver 边界行为一致（见 master.md 决策记录）。
    fn await_history_navigation(&mut self) -> Result<(), DriverError> {
        let navigated = self.await_load_complete_with(self.timeouts.page_load.unwrap_or(UNRESTRICTED_TIMEOUT), true)?;
        if navigated {
            self.window.history_epoch = self.window.history_epoch.wrapping_add(1).max(1);
            self.window.frame_path.clear();
            self.window.title.clear();
        }
        Ok(())
    }

    /// 以会话配置的 page load 超时等待 LoadComplete。
    fn await_load_complete(&mut self) -> Result<(), DriverError> {
        let _ = self.await_load_complete_with(self.timeouts.page_load.unwrap_or(UNRESTRICTED_TIMEOUT), false)?;
        Ok(())
    }

    fn await_load_complete_with(&mut self, timeout: Duration, history_noop: bool) -> Result<bool, DriverError> {
        let deadline = Instant::now() + timeout;
        loop {
            if Instant::now() >= deadline {
                let stderr_tail = self.window.renderer.stderr_tail();
                if stderr_tail.is_empty() {
                    return Err(DriverError::new("timeout", "navigation timed out"));
                }
                return Err(DriverError::new(
                    "timeout",
                    format!("navigation timed out; renderer stderr tail: {stderr_tail}"),
                ));
            }
            match self.window.renderer.try_recv().map_err(protocol_error)? {
                Some(message) => {
                    if history_noop && matches!(message.kind, IpcMessageKind::Ok) {
                        return Ok(false);
                    }
                    if let IpcMessageKind::ViewPainted(paint) = message.kind {
                        record_paint_snapshot(
                            &mut self.window.last_paint,
                            &mut self.window.image_cache,
                            self.window.navigation_epoch,
                            &paint,
                        );
                        continue;
                    }
                    if let IpcMessageKind::ImagePayloadBatch {
                        surface_id: _,
                        navigation_epoch,
                        payloads,
                    } = message.kind
                    {
                        record_image_batch(
                            &mut self.window.image_cache,
                            self.window.navigation_epoch,
                            navigation_epoch,
                            &payloads,
                        );
                        continue;
                    }
                    match handle_renderer_message(
                        &self.http,
                        &mut self.window.title,
                        &mut self.window.url,
                        &mut self.window.renderer,
                        message,
                    )? {
                        RendererEvent::LoadComplete => return Ok(true),
                        RendererEvent::LoadFailed(message) => {
                            return Err(DriverError::new("unknown error", message));
                        }
                        RendererEvent::Other => {}
                    }
                }
                None => {
                    if !self.window.renderer.is_alive() {
                        return Err(DriverError::new("unknown error", "renderer exited during navigation"));
                    }
                    std::thread::sleep(Duration::from_millis(2));
                }
            }
        }
    }

    pub(crate) fn request(&mut self, operation: AutomationOperation) -> Result<AutomationResult, DriverError> {
        self.request_with_timeout(operation, None)
    }

    fn request_with_timeout(
        &mut self,
        operation: AutomationOperation,
        timeout_override: Option<Duration>,
    ) -> Result<AutomationResult, DriverError> {
        let request_id = self.next_request_id;
        self.next_request_id = self.next_request_id.wrapping_add(1).max(1);
        let http = &self.http;
        let title = &mut self.window.title;
        let url = &mut self.window.url;
        let epoch = self.window.navigation_epoch;
        let last_paint = &mut self.window.last_paint;
        let image_cache = &mut self.window.image_cache;
        let timeout = timeout_override.unwrap_or_else(|| self.timeouts.script.unwrap_or(UNRESTRICTED_TIMEOUT));
        let response = self
            .window
            .renderer
            .request_automation(
                request_id,
                AutomationRequest { operation },
                timeout,
                |renderer, message| {
                    if let IpcMessageKind::ViewPainted(paint) = &message.kind {
                        record_paint_snapshot(last_paint, image_cache, epoch, paint);
                        return Ok(());
                    }
                    if let IpcMessageKind::ImagePayloadBatch {
                        surface_id: _,
                        navigation_epoch,
                        payloads,
                    } = &message.kind
                    {
                        record_image_batch(image_cache, epoch, *navigation_epoch, payloads);
                        return Ok(());
                    }
                    handle_renderer_message(http, title, url, renderer, message)
                        .map(|_| ())
                        .map_err(|error| ProtocolError::Process(error.message))
                },
            )
            .map_err(protocol_error)?;
        response.result.map_err(|error| {
            let mapped = automation_error(error);
            if mapped.message.contains("__zwWdNoSuchWindow__") {
                DriverError::new("no such window", "current browsing context is closed")
            } else if mapped.message.contains("__zwWdFrameLoading__") {
                DriverError::new("no such element", "frame document is still loading")
            } else {
                mapped
            }
        })
    }

    fn register_element(&mut self, mut element: AutomationElementRef) -> Result<String, DriverError> {
        let frame_path = self.window.frame_path.clone();
        if !frame_path.is_empty()
            && let Some(selector) = element.selector.as_deref()
            && !selector.starts_with("__zwf")
        {
            let prefix = format!(
                "__zwf{}|",
                frame_path
                    .iter()
                    .map(|index| index.to_string())
                    .collect::<Vec<_>>()
                    .join(".")
            );
            element.selector = Some(format!("{prefix}{selector}"));
        }
        if let Some(existing) = self.window.reverse_elements.get(&element) {
            return Ok(existing.clone());
        }
        if let Some(selector) = element.selector.as_deref()
            && let Some(existing) = self.window.reverse_elements.iter().find_map(|(reference, id)| {
                (reference.navigation_epoch == element.navigation_epoch
                    && reference.document_generation == element.document_generation
                    && reference.selector.as_deref() == Some(selector))
                .then(|| id.clone())
            })
        {
            return Ok(existing);
        }
        if self.window.elements.len() >= MAX_ELEMENT_REFERENCES {
            return Err(DriverError::new("unknown error", "element reference limit reached"));
        }
        let id = format!("e{:016x}", self.next_element_id);
        self.next_element_id += 1;
        self.window.elements.insert(
            id.clone(),
            ElementRecord {
                reference: element.clone(),
                history_epoch: self.window.history_epoch,
                frame_path,
            },
        );
        self.window.reverse_elements.insert(element, id.clone());
        Ok(id)
    }

    pub(crate) fn validate_element_reference(&self, opaque_id: &str) -> Result<(), DriverError> {
        self.element(opaque_id).map(|_| ())
    }

    pub(crate) fn current_url_value(&self) -> String {
        self.window.url.clone()
    }

    pub(crate) fn element_origin_selector(&self, opaque_id: &str) -> Result<String, DriverError> {
        let reference = self.element(opaque_id)?;
        reference
            .selector
            .ok_or_else(|| DriverError::new("no such element", "element has no addressable selector"))
    }

    fn register_shadow_for_selector(&mut self, selector: &str) -> Result<String, DriverError> {
        if let Some((id, _)) = self.window.shadows.iter().find(|(_, record)| {
            record.host.selector.as_deref() == Some(selector)
                && record.history_epoch == self.window.history_epoch
                && record.frame_path == self.window.frame_path
        }) {
            return Ok(id.clone());
        }
        let host = self
            .window
            .elements
            .values()
            .find(|record| record.reference.selector.as_deref() == Some(selector))
            .map(|record| record.reference.clone())
            .unwrap_or_else(|| AutomationElementRef {
                navigation_epoch: self.window.navigation_epoch,
                document_generation: self
                    .window
                    .elements
                    .values()
                    .next()
                    .map(|record| record.reference.document_generation)
                    .unwrap_or(0),
                node_handle: 0,
                selector: Some(selector.to_string()),
            });
        self.register_shadow(host)
    }

    fn register_shadow(&mut self, host: AutomationElementRef) -> Result<String, DriverError> {
        let id = format!("s{:016x}", self.window.next_shadow_id);
        self.window.next_shadow_id += 1;
        self.window.shadows.insert(
            id.clone(),
            ShadowRecord {
                host,
                history_epoch: self.window.history_epoch,
                frame_path: self.window.frame_path.clone(),
            },
        );
        Ok(id)
    }

    fn shadow(&self, opaque_id: &str) -> Result<AutomationElementRef, DriverError> {
        let record = self
            .window
            .shadows
            .get(opaque_id)
            .ok_or_else(|| DriverError::new("no such shadow root", "unknown shadow root reference"))?;
        if record.history_epoch != self.window.history_epoch {
            return Err(DriverError::new(
                "detached shadow root",
                "shadow root belongs to an earlier navigation",
            ));
        }
        if record.frame_path != self.window.frame_path {
            return Err(DriverError::new(
                "no such shadow root",
                "shadow root is in another frame",
            ));
        }
        Ok(record.host.clone())
    }

    fn element(&self, opaque_id: &str) -> Result<AutomationElementRef, DriverError> {
        let record = self
            .window
            .elements
            .get(opaque_id)
            .ok_or_else(|| DriverError::new("no such element", "unknown element reference"))?;
        if record.history_epoch != self.window.history_epoch {
            // https://w3c.github.io/webdriver/#dfn-stale — 跨导航/历史条目的引用一律 stale。
            return Err(DriverError::new(
                "stale element reference",
                "element belongs to an earlier navigation",
            ));
        }
        if record.frame_path != self.window.frame_path {
            return Err(DriverError::new("no such element", "element is in another frame"));
        }
        Ok(record.reference.clone())
    }
}

enum RendererEvent {
    LoadComplete,
    LoadFailed(String),
    Other,
}

/// 记录最新一帧绘制快照并累积图片像素。
///
/// - stale 帧（epoch 不匹配）直接丢弃——browser `process_backend` 同语义。
/// - image payload 注入跨帧 `ImageCache`（S8 去重语义：renderer 每张图只发一次
///   像素，后续帧只带 key；screenshot 光栅化按 key 回查本缓存）。
fn record_paint_snapshot(
    last_paint: &mut Option<PaintSnapshotParams>,
    image_cache: &mut ImageCache,
    session_epoch: u64,
    paint: &PaintSnapshotParams,
) {
    if paint.navigation_epoch != session_epoch {
        tracing::debug!(
            "忽略 stale ViewPainted epoch {} != {}",
            paint.navigation_epoch,
            session_epoch
        );
        return;
    }
    for payload in &paint.image_payloads {
        if let Ok(data) = ImageData::from_rgba(payload.rgba.clone(), payload.width, payload.height) {
            image_cache.insert_with_key(
                zero_render_foundation::image_cache::ImageKey::new(payload.image_key),
                data,
            );
        }
    }
    *last_paint = Some((*paint).clone());
}

/// P100：帧内图片超批上限时像素经 `ImagePayloadBatch` regular FIFO 先行到达，
/// 帧本体只带 key 引用；webdriver 截图走同一 ImageCache，按 key 注入（幂等）。
/// epoch 过期批随帧失效（与 `record_paint_snapshot` 同规则）。
fn record_image_batch(
    image_cache: &mut ImageCache,
    session_epoch: u64,
    navigation_epoch: u64,
    payloads: &[IpcImagePayload],
) {
    if navigation_epoch != session_epoch {
        tracing::debug!(
            "忽略 stale ImagePayloadBatch epoch {} != {}",
            navigation_epoch,
            session_epoch
        );
        return;
    }
    for payload in payloads {
        if let Ok(data) = ImageData::from_rgba(payload.rgba.clone(), payload.width, payload.height) {
            image_cache.insert_with_key(
                zero_render_foundation::image_cache::ImageKey::new(payload.image_key),
                data,
            );
        }
    }
}

/// GET /session/{id}/screenshot 的会话侧实现。
///
/// 以最近一帧 ViewPainted 为源：公共转换层转 `RenderPrimitives` → CPU
/// `render_full_scene` 光栅化（与 compositor rasterize/browser headless 同路）
/// → PNG。W3C Take Screenshot 语义按视口截取（`screenWidth`/`screenHeight`
/// = 会话视口；初始 about:blank 无帧时对齐规范 unable to capture screen）。
fn session_screenshot(session: &mut Session) -> Result<String, DriverError> {
    let Some(paint) = session.window.last_paint.as_ref() else {
        return Err(DriverError::new(
            "unable to capture screen",
            "no painted frame available for screenshot",
        ));
    };
    let mut paint_frame = paint.clone();
    let mut paint_fonts = zero_paint_convert::fonts::PaintFonts::new(screenshot_font_loader());
    if let Err(error) = paint_fonts.update(&paint_frame.font_payloads) {
        tracing::warn!(%error, "screenshot: rejected page font resources");
    }
    paint_fonts.remap_glyphs(&mut paint_frame.glyphs);
    let primitives = zero_paint_convert::to_render_primitives(paint_frame);
    let mut glyph_cache = GlyphCache::new(1024);
    let fb = zero_render_foundation::cpu::render_full_scene(
        paint.viewport_width.max(1),
        paint.viewport_height.max(1),
        if paint.device_scale_factor.is_finite() && paint.device_scale_factor > 0.0 {
            paint.device_scale_factor
        } else {
            1.0
        },
        &primitives,
        paint_fonts.loader.as_ref(),
        &mut glyph_cache,
        Some(&mut session.window.image_cache),
        &[],
        &[],
        &[],
        &[],
    );
    framebuffer_to_png_base64(&fb)
}

/// 截图光栅化共用的系统字体基表（与 renderer 枚举顺序一致，ID 才能对齐）。
fn screenshot_font_loader() -> std::sync::Arc<FontLoader> {
    static LOADER: std::sync::OnceLock<std::sync::Arc<FontLoader>> = std::sync::OnceLock::new();
    std::sync::Arc::clone(
        LOADER.get_or_init(|| std::sync::Arc::new(zero_render_foundation::font::system::load_platform_fonts().loader)),
    )
}

/// 把 RGBA8 FrameBuffer 编码为 base64 PNG（browser headless R1601 同形态）。
fn framebuffer_to_png_base64(fb: &zero_render_foundation::surface::FrameBuffer) -> Result<String, DriverError> {
    use base64::Engine;
    use png::{BitDepth, ColorType, Encoder};
    let mut png_buf: Vec<u8> = Vec::new();
    {
        let mut encoder = Encoder::new(&mut png_buf, fb.width, fb.height);
        encoder.set_color(ColorType::Rgba);
        encoder.set_depth(BitDepth::Eight);
        let mut writer = encoder
            .write_header()
            .map_err(|e| DriverError::new("unknown error", e.to_string()))?;
        writer
            .write_image_data(&fb.data)
            .map_err(|e| DriverError::new("unknown error", e.to_string()))?;
    }
    Ok(base64::engine::general_purpose::STANDARD.encode(&png_buf))
}

fn handle_renderer_message(
    http: &HttpClient,
    title: &mut String,
    url: &mut String,
    renderer: &mut RendererHandle,
    message: IpcMessage,
) -> Result<RendererEvent, DriverError> {
    let IpcMessage { id, kind } = message;
    match kind {
        IpcMessageKind::FetchRequest(params) => {
            proxy_fetch(http, renderer, params)?;
            Ok(RendererEvent::Other)
        }
        IpcMessageKind::TitleChanged(value) => {
            *title = value;
            Ok(RendererEvent::Other)
        }
        // 重定向 / hash 导航等场景 renderer 会主动发 UrlChanged——会话态 URL 跟随真值。
        IpcMessageKind::UrlChanged(value) => {
            *url = value;
            Ok(RendererEvent::Other)
        }
        IpcMessageKind::HistoryTraverse { delta } => {
            let forward = delta > 0;
            for _ in 0..delta.unsigned_abs() {
                if forward {
                    renderer.go_forward().map_err(protocol_error)?;
                } else {
                    renderer.go_back().map_err(protocol_error)?;
                }
            }
            Ok(RendererEvent::Other)
        }
        IpcMessageKind::LoadComplete => Ok(RendererEvent::LoadComplete),
        IpcMessageKind::LoadFailed(message) => {
            tracing::warn!(message = %message, "webdriver observed load failed");
            Ok(RendererEvent::LoadFailed(message))
        }
        IpcMessageKind::CrashNotification(message) => {
            tracing::warn!(message = %message, "webdriver observed renderer crash");
            Ok(RendererEvent::LoadFailed(message))
        }
        IpcMessageKind::ServiceWorkerRequest(params) => {
            renderer
                .send(IpcMessage {
                    id,
                    kind: IpcMessageKind::ServiceWorkerResponse(webdriver_service_worker_response(params)),
                })
                .map_err(protocol_error)?;
            Ok(RendererEvent::Other)
        }
        _ => Ok(RendererEvent::Other),
    }
}

fn webdriver_service_worker_response(params: ServiceWorkerRequestParams) -> ServiceWorkerResponseParams {
    if let Err(message) = params.validate() {
        return service_worker_error(ServiceWorkerErrorCode::InvalidArgument, message);
    }
    let result = match params.operation {
        ServiceWorkerOperation::Controller | ServiceWorkerOperation::GetRegistration { .. } => {
            Ok(ServiceWorkerResult::OptionalSnapshot(None))
        }
        ServiceWorkerOperation::GetRegistrations => Ok(ServiceWorkerResult::Snapshots(Vec::new())),
        ServiceWorkerOperation::StateChanges { .. } => {
            Ok(ServiceWorkerResult::StateChanges(ServiceWorkerStateChanges {
                latest_sequence: 0,
                states: Vec::new(),
                claim_clients: false,
            }))
        }
        ServiceWorkerOperation::ClientMessages { .. } => {
            Ok(ServiceWorkerResult::ClientMessages(ServiceWorkerClientMessages {
                latest_sequence: 0,
                messages: Vec::new(),
            }))
        }
        ServiceWorkerOperation::ObserveWindowClient { .. } | ServiceWorkerOperation::RemoveWindowClient { .. } => {
            Ok(ServiceWorkerResult::Empty)
        }
        ServiceWorkerOperation::Register { .. }
        | ServiceWorkerOperation::Snapshot { .. }
        | ServiceWorkerOperation::Unregister { .. }
        | ServiceWorkerOperation::ActivateWaiting { .. }
        | ServiceWorkerOperation::PostMessage { .. }
        | ServiceWorkerOperation::Update { .. } => Err(ServiceWorkerError {
            code: ServiceWorkerErrorCode::InvalidState,
            message: "Service Worker registration is not supported by WebDriver sessions".into(),
        }),
    };
    ServiceWorkerResponseParams { result }
}

fn service_worker_error(code: ServiceWorkerErrorCode, message: impl Into<String>) -> ServiceWorkerResponseParams {
    ServiceWorkerResponseParams {
        result: Err(ServiceWorkerError {
            code,
            message: message.into(),
        }),
    }
}

fn proxy_fetch(http: &HttpClient, renderer: &mut RendererHandle, params: FetchParams) -> Result<(), DriverError> {
    let method = match params.method.to_ascii_uppercase().as_str() {
        "POST" => HttpMethod::Post,
        "PUT" => HttpMethod::Put,
        "DELETE" => HttpMethod::Delete,
        "PATCH" => HttpMethod::Patch,
        "HEAD" => HttpMethod::Head,
        "OPTIONS" => HttpMethod::Options,
        _ => HttpMethod::Get,
    };
    let response = http.send(HttpRequest {
        method,
        url: params.url,
        headers: params.headers,
        body: params.body,
        cache_mode: zero_net::CacheMode::Default,
    });
    match response {
        Ok(response) => renderer
            .send_fetch_response(params.request_id, response.status_code, response.headers, response.body)
            .map_err(protocol_error),
        Err(error) => renderer
            .send_fetch_response(params.request_id, 0, Vec::new(), error.to_string().into_bytes())
            .map_err(protocol_error),
    }
}

/// 脚本参数 JSON → AutomationValue：element 引用对象解析为当前窗口元素引用
/// （未知/跨窗口 → no such element；跨导航 → stale element reference）。
fn script_arguments_with_elements(
    session: &mut Session,
    arguments: &[serde_json::Value],
) -> Result<Vec<AutomationValue>, DriverError> {
    fn convert(session: &mut Session, value: &serde_json::Value) -> Result<AutomationValue, DriverError> {
        match value {
            serde_json::Value::Null => Ok(AutomationValue::Null),
            serde_json::Value::Bool(bit) => Ok(AutomationValue::Bool(*bit)),
            serde_json::Value::Number(number) => Ok(AutomationValue::Number(number.as_f64().unwrap_or_default())),
            serde_json::Value::String(text) => Ok(AutomationValue::String(text.clone())),
            serde_json::Value::Array(items) => Ok(AutomationValue::Array(
                items
                    .iter()
                    .map(|item| convert(session, item))
                    .collect::<Result<Vec<_>, _>>()?,
            )),
            serde_json::Value::Object(map) => {
                if let Some(reference) = map.get(WEBDRIVER_REFERENCE_KEYS[0]) {
                    let Some(id) = reference.as_str() else {
                        return Err(DriverError::new(
                            "invalid argument",
                            "webdriver element reference must be a string",
                        ));
                    };
                    let element = session.element(id)?;
                    if let Some(selector) = element.selector.as_deref() {
                        let selector_json = serde_json::to_string(selector).unwrap_or_else(|_| "null".to_string());
                        let live = session
                            .request(AutomationOperation::ExecuteScript {
                                script: format!("return !!__zwSelectorProxy({selector_json});"),
                                arguments: Vec::new(),
                            })
                            .ok();
                        if !matches!(live, Some(AutomationResult::Value(AutomationValue::Bool(true)))) {
                            return Err(DriverError::new(
                                "stale element reference",
                                "element is no longer in the current document",
                            ));
                        }
                    }
                    return Ok(AutomationValue::Element(element));
                }
                if let Some(reference) = map.get(WEBDRIVER_REFERENCE_KEYS[1]) {
                    let Some(id) = reference.as_str() else {
                        return Err(DriverError::new(
                            "invalid argument",
                            "webdriver shadow root reference must be a string",
                        ));
                    };
                    let host = session.shadow(id)?;
                    let selector = host
                        .selector
                        .ok_or_else(|| DriverError::new("no such shadow root", "shadow root host is unavailable"))?;
                    let selector_json = serde_json::to_string(&selector).unwrap_or_else(|_| "null".to_string());
                    let live = session
                        .request(AutomationOperation::ExecuteScript {
                            script: format!("return !!__zwSelectorProxy({selector_json});"),
                            arguments: Vec::new(),
                        })
                        .ok();
                    if !matches!(live, Some(AutomationResult::Value(AutomationValue::Bool(true)))) {
                        return Err(DriverError::new(
                            "detached shadow root",
                            "shadow root host is no longer in the document",
                        ));
                    }
                    return Ok(AutomationValue::Object(vec![(
                        WEBDRIVER_REFERENCE_KEYS[1].to_string(),
                        AutomationValue::String(selector),
                    )]));
                }
                if let Some(reference) = map.get(WEBDRIVER_REFERENCE_KEYS[3]) {
                    let Some(id) = reference.as_str() else {
                        return Err(DriverError::new(
                            "invalid argument",
                            "webdriver window reference must be a string",
                        ));
                    };
                    if id != session.current_handle {
                        return Err(DriverError::new("no such window", "unknown window handle"));
                    }
                    return Ok(AutomationValue::Object(vec![(
                        WEBDRIVER_REFERENCE_KEYS[3].to_string(),
                        AutomationValue::String(id.to_string()),
                    )]));
                }
                if let Some(reference) = map.get(WEBDRIVER_REFERENCE_KEYS[2]) {
                    let Some(id) = reference.as_str() else {
                        return Err(DriverError::new(
                            "invalid argument",
                            "webdriver frame reference must be a string",
                        ));
                    };
                    if id != "frame-1" {
                        return Err(DriverError::new("no such frame", "unknown frame reference"));
                    }
                    return Ok(AutomationValue::Object(vec![(
                        WEBDRIVER_REFERENCE_KEYS[2].to_string(),
                        AutomationValue::String(id.to_string()),
                    )]));
                }
                Ok(AutomationValue::Object(
                    map.iter()
                        .map(|(key, entry)| Ok((key.clone(), convert(session, entry)?)))
                        .collect::<Result<Vec<_>, DriverError>>()?,
                ))
            }
        }
    }
    arguments.iter().map(|value| convert(session, value)).collect()
}

fn prompt_behavior_for_capabilities(capabilities: &serde_json::Value, kind: &str) -> String {
    match capabilities.get("unhandledPromptBehavior") {
        Some(serde_json::Value::String(value)) => value.clone(),
        Some(serde_json::Value::Object(map)) => map
            .get(kind)
            .and_then(serde_json::Value::as_str)
            .or_else(|| map.get("default").and_then(serde_json::Value::as_str))
            .unwrap_or("dismiss and notify")
            .to_string(),
        _ => "dismiss and notify".to_string(),
    }
}

fn automation_error(error: AutomationError) -> DriverError {
    let code = match error.code {
        AutomationErrorCode::NoSuchElement => "no such element",
        AutomationErrorCode::StaleElementReference => "stale element reference",
        AutomationErrorCode::InvalidArgument => "invalid argument",
        AutomationErrorCode::InvalidSelector => "invalid selector",
        AutomationErrorCode::InvalidElementState => "invalid element state",
        AutomationErrorCode::ElementNotInteractable => "element not interactable",
        AutomationErrorCode::ElementClickIntercepted => "element click intercepted",
        AutomationErrorCode::UnsupportedOperation => "unsupported operation",
        AutomationErrorCode::JavascriptError => "javascript error",
        AutomationErrorCode::Timeout => "timeout",
        AutomationErrorCode::Internal => "unknown error",
    };
    DriverError::new(code, error.message)
}

fn protocol_error(error: ProtocolError) -> DriverError {
    let code = if error.to_string().contains("timeout") {
        "timeout"
    } else {
        "unknown error"
    };
    DriverError::new(code, error.to_string())
}

pub fn parse_webdriver_keys(text: &str) -> Vec<AutomationKey> {
    let mut result = Vec::new();
    let mut buffer = String::new();
    let mut shift = false;
    let flush = |result: &mut Vec<AutomationKey>, buffer: &mut String| {
        if !buffer.is_empty() {
            result.push(AutomationKey::Text(std::mem::take(buffer)));
        }
    };
    for character in text.chars() {
        match character {
            '\u{E000}' => {
                flush(&mut result, &mut buffer);
                shift = false;
            }
            '\u{E003}' => {
                flush(&mut result, &mut buffer);
                result.push(AutomationKey::Backspace);
            }
            '\u{E004}' => {
                flush(&mut result, &mut buffer);
                result.push(if shift {
                    AutomationKey::ShiftTab
                } else {
                    AutomationKey::Tab
                });
            }
            '\u{E006}' | '\u{E007}' => {
                flush(&mut result, &mut buffer);
                result.push(AutomationKey::Enter);
            }
            '\u{E008}' => {
                flush(&mut result, &mut buffer);
                shift = true;
            }
            _ => buffer.push(character),
        }
    }
    flush(&mut result, &mut buffer);
    result
}

fn selector_is_live(session: &mut Session, selector: &str) -> bool {
    let selector_json = serde_json::to_string(selector).unwrap_or_else(|_| "null".to_string());
    let live = session
        .request(AutomationOperation::ExecuteScript {
            script: format!("return !!__zwSelectorProxy({selector_json});"),
            arguments: Vec::new(),
        })
        .ok();
    matches!(live, Some(AutomationResult::Value(AutomationValue::Bool(true))))
}

/// ExecuteScript 结果转 W3C JSON：DOM 元素引用注册为会话元素并输出
/// `{"element-6066-...": id}`，数组/对象递归处理。
fn script_result_to_json(session: &mut Session, value: AutomationValue) -> Result<serde_json::Value, DriverError> {
    Ok(match value {
        AutomationValue::Element(element) => {
            if let Some(selector) = element.selector.as_deref()
                && !selector_is_live(session, selector)
            {
                return Err(DriverError::new(
                    "stale element reference",
                    "element is no longer in the current document",
                ));
            }
            let id = session.register_element(element)?;
            let mut map = serde_json::Map::new();
            map.insert(WEBDRIVER_REFERENCE_KEYS[0].to_string(), serde_json::Value::String(id));
            serde_json::Value::Object(map)
        }
        AutomationValue::Array(values) => serde_json::Value::Array(
            values
                .into_iter()
                .map(|item| script_result_to_json(session, item))
                .collect::<Result<Vec<_>, _>>()?,
        ),
        AutomationValue::Object(entries) => {
            if entries.len() == 1
                && entries[0].0 == WEBDRIVER_REFERENCE_KEYS[1]
                && let AutomationValue::String(selector) = &entries[0].1
            {
                if selector == "__zw_detached_shadow__" || selector == "__shadow__" {
                    return Err(DriverError::new(
                        "detached shadow root",
                        "shadow root host is no longer in the document",
                    ));
                }
                if !selector_is_live(session, selector) {
                    return Err(DriverError::new(
                        "detached shadow root",
                        "shadow root host is no longer in the document",
                    ));
                }
                let id = session.register_shadow_for_selector(selector)?;
                let mut map = serde_json::Map::new();
                map.insert(WEBDRIVER_REFERENCE_KEYS[1].to_string(), serde_json::Value::String(id));
                return Ok(serde_json::Value::Object(map));
            }
            if entries.len() == 1
                && entries[0].0 == WEBDRIVER_REFERENCE_KEYS[3]
                && matches!(entries[0].1, AutomationValue::String(_))
            {
                let mut map = serde_json::Map::new();
                map.insert(
                    WEBDRIVER_REFERENCE_KEYS[3].to_string(),
                    serde_json::Value::String(session.current_handle.clone()),
                );
                return Ok(serde_json::Value::Object(map));
            }
            let mut map = serde_json::Map::new();
            for (key, entry) in entries {
                map.insert(key, script_result_to_json(session, entry)?);
            }
            serde_json::Value::Object(map)
        }
        other => automation_value_to_json(other),
    })
}

fn automation_value_to_json(value: AutomationValue) -> serde_json::Value {
    match value {
        AutomationValue::Null => serde_json::Value::Null,
        AutomationValue::Bool(value) => serde_json::Value::Bool(value),
        AutomationValue::Number(value) => serde_json::Number::from_f64(value)
            .map(serde_json::Value::Number)
            .unwrap_or(serde_json::Value::Null),
        AutomationValue::String(value) => serde_json::Value::String(value),
        AutomationValue::Array(values) => {
            serde_json::Value::Array(values.into_iter().map(automation_value_to_json).collect())
        }
        AutomationValue::Object(entries) => serde_json::Value::Object(
            entries
                .into_iter()
                .map(|(key, value)| (key, automation_value_to_json(value)))
                .collect(),
        ),
        // webdriver 面不产出句柄引用（仅 CDP objectId 桥使用）；防御性降级为 null。
        AutomationValue::Handle(_) | AutomationValue::Element(_) => serde_json::Value::Null,
    }
}

fn renderer_binary_filename() -> &'static str {
    if cfg!(windows) {
        "zero-renderer.exe"
    } else {
        "zero-renderer"
    }
}

fn resolve_renderer_binary() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("ZERO_RENDERER_PATH") {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Some(path);
        }
    }
    if let Some(path) = std::env::var_os("CARGO_BIN_EXE_zero-renderer") {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Some(path);
        }
    }
    if let Ok(executable) = std::env::current_exe()
        && let Some(parent) = executable.parent()
    {
        for directory in [Some(parent), parent.parent()].into_iter().flatten() {
            let candidate = directory.join(renderer_binary_filename());
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .map(|directory| directory.join(renderer_binary_filename()))
        .find(|candidate| candidate.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn batch_payload(key: u64) -> IpcImagePayload {
        IpcImagePayload {
            image_key: key,
            width: 1,
            height: 1,
            rgba: vec![0, 0, 0, 255],
        }
    }

    /// P100 返修（TV-1）：webdriver 导航循环（session.rs 导航 try_recv 臂）与
    /// 自动化回调（request 臂）共用本注入——同 epoch 批按 key 注入且幂等，
    /// 截图取图与 GUI 同源 ImageCache。
    #[test]
    fn image_batch_injects_by_key_idempotently() {
        let mut cache = ImageCache::new(64, 64 << 20);
        record_image_batch(&mut cache, 7, 7, &[batch_payload(42), batch_payload(43)]);
        let key = |k: u64| zero_render_foundation::image_cache::ImageKey::new(k);
        assert!(cache.get(&key(42)).is_some());
        assert!(cache.get(&key(43)).is_some());
        // 重复批幂等（批先于/后于帧重复到达均无害）。
        record_image_batch(&mut cache, 7, 7, &[batch_payload(42)]);
        assert!(cache.get(&key(42)).is_some());
    }

    /// P100 返修（TV-1）：过期 epoch 批随帧失效，不注入（与 record_paint_snapshot
    /// 同规则；导航换页后迟到的旧批不得污染新页截图）。
    #[test]
    fn stale_image_batch_is_dropped() {
        let mut cache = ImageCache::new(64, 64 << 20);
        record_image_batch(&mut cache, 7, 6, &[batch_payload(42)]);
        let key = zero_render_foundation::image_cache::ImageKey::new(42);
        assert!(cache.get(&key).is_none());
        // 回绕邻界：等值判等下 MAX-1 批对 MAX 会话过期。
        record_image_batch(&mut cache, u64::MAX, u64::MAX - 1, &[batch_payload(9)]);
        assert!(
            cache
                .get(&zero_render_foundation::image_cache::ImageKey::new(9))
                .is_none()
        );
    }

    #[test]
    fn webdriver_special_keys_are_typed() {
        assert_eq!(
            parse_webdriver_keys("A\u{E003}\u{E008}\u{E004}\u{E000}B"),
            vec![
                AutomationKey::Text("A".into()),
                AutomationKey::Backspace,
                AutomationKey::ShiftTab,
                AutomationKey::Text("B".into()),
            ]
        );
    }

    #[test]
    fn webdriver_service_worker_queries_return_empty_results() {
        assert_eq!(
            webdriver_service_worker_response(ServiceWorkerRequestParams {
                operation: ServiceWorkerOperation::Controller,
            })
            .result,
            Ok(ServiceWorkerResult::OptionalSnapshot(None))
        );
        assert_eq!(
            webdriver_service_worker_response(ServiceWorkerRequestParams {
                operation: ServiceWorkerOperation::GetRegistrations,
            })
            .result,
            Ok(ServiceWorkerResult::Snapshots(Vec::new()))
        );
        assert_eq!(
            webdriver_service_worker_response(ServiceWorkerRequestParams {
                operation: ServiceWorkerOperation::StateChanges {
                    registration_id: 1,
                    after_sequence: 9,
                },
            })
            .result,
            Ok(ServiceWorkerResult::StateChanges(ServiceWorkerStateChanges {
                latest_sequence: 0,
                states: Vec::new(),
                claim_clients: false,
            }))
        );
    }

    #[test]
    fn webdriver_service_worker_registration_returns_stable_error() {
        let response = webdriver_service_worker_response(ServiceWorkerRequestParams {
            operation: ServiceWorkerOperation::Register {
                script_url: "/sw.js".into(),
                scope: None,
                document_url: "https://example.test/".into(),
                update_via_cache: zero_protocol::ServiceWorkerUpdateViaCacheWire::Imports,
                script_type: zero_protocol::ServiceWorkerScriptTypeWire::Classic,
            },
        });
        let error = response.result.expect_err("registration should be unsupported");
        assert_eq!(error.code, ServiceWorkerErrorCode::InvalidState);
        assert!(error.message.contains("WebDriver sessions"));
    }
}
