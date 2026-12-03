//! 无头浏览器协议 Phase 1-3 — 远程调试服务。
//!
//! 支持 `--headless` 和 `--remote-debugging-port <port>` 启动无窗口实例，
//! 通过 WebSocket 接受自动化命令。
//!
//! Phase 1: 基础会话管理、JSON 消息路由、导航、脚本执行、截图。
//! Phase 2: 浏览上下文管理（创建/树/关闭/重新加载）、script.callFunction、
//!          HTTP 发现端点（/json/version）、事件通知。
//! Phase 3: CDP 最小兼容子集 — /json/version + /json HTTP 发现、
//!          Target/Page/Runtime/Network 基础域命令。
//!
//! 模块布局（M1 拆分，cdp-protocol goal P2）：transport（本文件：accept/auth/消息循环）
//! / protocol（wire 类型）/ session（会话与 renderer IPC）/ security（token/Origin）
//! / discovery（HTTP 发现）/ domains（命令域实现）/ client + tests + gpu_screenshot_tests
//! （测试基础设施与用例）。

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;

use tungstenite::Message;
use tungstenite::accept;

mod client;
mod devtools_serve;
mod discovery;
mod domains;
mod protocol;
mod security;
mod session;

#[cfg(test)]
mod gpu_screenshot_tests;
#[cfg(test)]
mod tests;

#[cfg(test)]
pub use client::{DomSnapshotStats, HeadlessClient};
use protocol::{ClientRequest, ProtocolError, ServerEvent, ServerResponse};
pub use security::HeadlessSecurityConfig;
use session::HeadlessSession;

// ── 连接多路复用状态（M1-S1.5 单线程复用模型）──

/// 单条连接的多路复用状态机。
struct ConnState {
    stream: std::net::TcpStream,
    peer: SocketAddr,
    alive: bool,
    phase: Phase,
}

impl ConnState {
    fn new(stream: std::net::TcpStream, peer: SocketAddr) -> Self {
        Self {
            stream,
            peer,
            alive: true,
            phase: Phase::Peek {
                deadline: std::time::Instant::now() + std::time::Duration::from_secs(5),
            },
        }
    }
}

/// 连接阶段：请求头探测（阻塞窗口）→ WS 会话（非阻塞消息循环）。
/// HTTP GET 在 Peek 阶段同步服务完即关（快进快出，与旧行为一致）。
#[allow(clippy::large_enum_variant)]
enum Phase {
    Peek {
        deadline: std::time::Instant,
    },
    Ws {
        ws: tungstenite::WebSocket<std::net::TcpStream>,
        page_direct: bool,
        authenticated: bool,
        idle_since: std::time::Instant,
        /// 该连接已发 `Network.enable`（Network 域事件路由归属，M2-N2）。
        wants_network: bool,
    },
}

// ── 协议服务器 ──

/// 无头协议服务器。
pub struct HeadlessServer {
    /// 监听地址（绑定后回填实际端口；Arc<Self> 跨线程共享 → 互斥内可变）。
    addr: std::sync::Mutex<SocketAddr>,
    /// 会话 ID 生成器。
    pub(super) next_session_id: Arc<AtomicU64>,
    /// 视口（宽,高，CSS px）——headless 启动参数初始化，
    /// Emulation.setDeviceMetricsOverride 运行时可变（M3 viewport 桥）。
    pub(super) viewport: std::sync::Mutex<(f32, f32)>,
    /// 安全配置（Phase 5）。
    security: HeadlessSecurityConfig,
    /// 已附接的 CDP sessionId 注册表（sessionId → targetId；
    /// Target.attachedToTarget 时登记，detach/close 时移除；
    /// 命令携带未登记 sessionId → `-32001`）。
    attached_sessions: std::sync::Mutex<std::collections::HashMap<String, String>>,
    /// Target.setAutoAttach 的 autoAttach 开关（开启后新 target 自动附接）。
    auto_attach: std::sync::atomic::AtomicBool,
    /// devtools-frontend bundle 目录（`ZW_DEVTOOLS_FRONTEND_DIR`；None = 不 serve，
    /// devtoolsFrontendUrl 维持 `devtools://` 形态）。
    devtools_frontend_dir: Option<std::path::PathBuf>,
    /// DevTools 面板 nodeId → shim `__zwSelector` 映射（`DOM.getDocument` 时重建；
    /// CSS.getComputedStyle/getMatchedStylesForNode 按 nodeId 解析节点用）。
    pub(super) devtools_node_selectors: std::sync::Mutex<std::collections::HashMap<u64, String>>,
    /// 优雅关停请求（CDP `Browser.close` 置位）；复用循环与 SIGINT flag 一并消费，
    /// 命中后退出循环并经 session Drop 回收 renderer 子进程（G4）。
    shutdown_requested: std::sync::atomic::AtomicBool,
    /// CLI 位置参数启动 URL（G5）：会话创建后作为初始 tab 导航加载；
    /// None 维持既有 about:blank 起点。GUI 模式的 CDP 辅助会话恒为 None
    ///（启动 URL 归 GUI 窗口消费，避免同 URL 双加载）。
    startup_url: Option<String>,
}

impl HeadlessServer {
    /// 创建无头协议服务器。
    pub fn new(port: u16, viewport_width: f32, viewport_height: f32, startup_url: Option<String>) -> Self {
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        Self {
            addr: std::sync::Mutex::new(addr),
            next_session_id: Arc::new(AtomicU64::new(1)),
            viewport: std::sync::Mutex::new((viewport_width, viewport_height)),
            security: HeadlessSecurityConfig::default(),
            attached_sessions: std::sync::Mutex::new(std::collections::HashMap::new()),
            auto_attach: std::sync::atomic::AtomicBool::new(false),
            devtools_frontend_dir: zero_runtime_config::optional_path("ZW_DEVTOOLS_FRONTEND_DIR"),
            devtools_node_selectors: std::sync::Mutex::new(std::collections::HashMap::new()),
            shutdown_requested: std::sync::atomic::AtomicBool::new(false),
            startup_url,
        }
    }

    /// devtools frontend bundle 是否已 provision（决定 `/json` 的
    /// devtoolsFrontendUrl 形态与 `/devtools/` serve 面是否可用）。
    pub(super) fn devtools_serve_enabled(&self) -> bool {
        self.devtools_frontend_dir.is_some()
    }

    /// 分配新的 CDP sessionId（不透明字符串，客户端按原样回传）。
    pub(super) fn next_cdp_session(&self) -> String {
        let n = self.next_session_id.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        format!("zeroweb-session-{n}")
    }

    /// 登记 CDP sessionId 与其 target 的关联（Target 域附接时调用）。
    pub(super) fn attach_session(&self, session_id: &str, target_id: &str) {
        self.attached_sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(session_id.to_string(), target_id.to_string());
    }

    /// 移除 sessionId 附接登记，返回是否存在过。
    pub(super) fn detach_session(&self, session_id: &str) -> bool {
        self.attached_sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(session_id)
            .is_some()
    }

    /// 查询 sessionId 是否已附接。
    pub(super) fn session_attached(&self, session_id: &str) -> bool {
        self.attached_sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains_key(session_id)
    }

    /// 查询 sessionId 附接的 targetId。
    pub(super) fn session_target(&self, session_id: &str) -> Option<String> {
        self.attached_sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(session_id)
            .cloned()
    }

    /// 移除某 target 的全部附接登记（closeTarget 时）。
    pub(super) fn detach_sessions_for_target(&self, target_id: &str) -> Vec<String> {
        let mut registry = self.attached_sessions.lock().unwrap_or_else(|e| e.into_inner());
        let removed: Vec<String> = registry
            .iter()
            .filter(|(_, tid)| tid.as_str() == target_id)
            .map(|(sid, _)| sid.clone())
            .collect();
        for sid in &removed {
            registry.remove(sid);
        }
        removed
    }

    /// 读写 autoAttach 开关。
    pub(super) fn set_auto_attach(&self, enabled: bool) {
        self.auto_attach.store(enabled, std::sync::atomic::Ordering::SeqCst);
    }

    pub(super) fn auto_attach_enabled(&self) -> bool {
        self.auto_attach.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// 当前视口（宽,高）。
    pub(super) fn viewport_size(&self) -> (f32, f32) {
        *self.viewport.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// 更新视口（Emulation.setDeviceMetricsOverride）。
    pub(super) fn set_viewport_size(&self, width: f32, height: f32) {
        *self.viewport.lock().unwrap_or_else(|e| e.into_inner()) = (width, height);
    }

    /// 设置安全配置。
    pub fn with_security(mut self, config: HeadlessSecurityConfig) -> Self {
        self.security = config;
        self
    }

    /// 返回实际监听地址（绑定后才知道端口 0 时的实际端口）。
    pub fn addr(&self) -> SocketAddr {
        *self.addr.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// 启动无头协议服务器，阻塞运行直到 SIGINT 或 `Browser.close` 优雅退出。
    ///
    /// 支持 HTTP 发现请求（/json/version、/json）和 WebSocket 协议连接。
    /// 连接模型（devtools goal M1-S1.5）：**单线程 socket 多路复用**——DevTools
    /// frontend 在 WS 建立后还会经同一端口 lazy-load 面板模块（`import()` 动态导入），
    /// 单连接串行 accept 循环会让该 HTTP 请求在 backlog 饿死（实测：Network 面板空白）。
    /// 全部连接非阻塞 + 轮询推进（3ms tick），`HeadlessSession` 保持主线程独占
    ///（其内部含 `Rc` 非 `Send`，不跨线程；命令语义天然串行，零锁）。
    pub fn run(self: Arc<Self>) -> Result<(), String> {
        let bind_addr = *self.addr.lock().unwrap_or_else(|e| e.into_inner());
        let listener =
            std::net::TcpListener::bind(bind_addr).map_err(|e| format!("Failed to bind {}: {}", bind_addr, e))?;
        listener
            .set_nonblocking(true)
            .map_err(|e| format!("Failed to set listener nonblocking: {e}"))?;

        let actual = listener
            .local_addr()
            .map_err(|e| format!("Failed to get local addr: {e}"))?;
        *self.addr.lock().unwrap_or_else(|e| e.into_inner()) = actual;

        tracing::info!("Headless protocol server listening on ws://{}", actual);

        // CDP 语义：target 生命周期跨客户端连接持续（同一 renderer 服务所有连接，
        // HTTP 发现枚举与 WS 会话共享同一浏览器状态）。
        let (viewport_width, viewport_height) = self.viewport_size();
        let mut session = HeadlessSession::new(viewport_width, viewport_height);

        // G5：消费 CLI 位置参数 <url> 作为初始 tab（此前恒 about:blank，M1 记档
        // 缺口）。与 CDP browsingContext.navigate 同一管线（shell 导航 + renderer
        // 拉取 + wait_for_load）；scheme 启发式与 GUI 地址栏同一 normalize_url。
        // 启动导航失败不阻断 server：保持可附接调试，错误由页面错误面呈现。
        if let Some(raw_url) = self.startup_url.as_deref() {
            let url = crate::app::normalize_url(raw_url, &session.shell);
            tracing::info!("Headless startup navigation: {url}");
            session.shell.navigate(&url);
            #[cfg(test)]
            let render_result = session.webview.fetch_url(&url).map(|_| ());
            #[cfg(not(test))]
            let render_result = session.navigate_renderer(&url);
            if let Err(error) = &render_result {
                tracing::warn!("Headless startup navigation failed: {error}");
            }
            let title = if render_result.is_ok() {
                url.clone()
            } else {
                "Error loading page".to_string()
            };
            session.shell.on_page_loaded(&title);
        }

        let mut conns: Vec<ConnState> = Vec::new();
        // T79 内存归因仪拍：C1 判据窗（M4 驱动）正是 headless 形制，browser 进程
        // 增量劈分在此采样（GUI 窗环不挂，需求面只在 headless 自动化）。
        let mut mem_trace = crate::mem_trace::BrowserMemTrace::new();
        loop {
            // G4：优雅关停——SIGINT flag（Ctrl+C / `kill -INT`，shutdown_signal
            // 全局置位）或 CDP `Browser.close` 任一命中即退出复用循环。`session`
            // 随作用域 Drop 经 `RendererHandle::drop` 回收 renderer 子进程；
            // 不落 session.json：headless target 是自动化临时面，写 clean_exit=true
            // 反会吞掉 GUI 侧待恢复的崩溃提示（会话语义仍归 GUI 生命周期管）。
            if crate::shutdown_signal::is_set() || self.shutdown_requested.load(std::sync::atomic::Ordering::SeqCst) {
                tracing::info!("Headless server shutting down (SIGINT or Browser.close)");
                break;
            }
            mem_trace.maybe_flush();

            // 1. 接受新连接（非阻塞，一次收干）
            while let Ok((stream, peer)) = listener.accept() {
                tracing::info!("Connection from {peer}");
                // 非阻塞 accept 起步：Peek 阶段不得阻塞复用循环（Chromium 预连接
                // 常常静默挂着——阻塞 peek 会冻住整个 mux，实测饿死后续加载）
                let _ = stream.set_nonblocking(true);
                let _ = stream.set_nodelay(true);
                conns.push(ConnState::new(stream, peer));
            }

            // 2. 推进每条连接一步；Network 域事件广播到所有已 Network.enable 的连接
            let mut network_events: Vec<ServerEvent> = Vec::new();
            let tick_start = std::time::Instant::now();
            for conn in &mut conns {
                let step_start = std::time::Instant::now();
                self.advance_connection(conn, &mut session, &mut network_events);
                let cost = step_start.elapsed();
                if cost > std::time::Duration::from_millis(50) {
                    eprintln!("[mux-debug] slow conn step {}ms peer {}", cost.as_millis(), conn.peer);
                }
            }
            let tick_cost = tick_start.elapsed();
            if tick_cost > std::time::Duration::from_millis(100) {
                eprintln!(
                    "[mux-debug] slow tick {}ms conns={}",
                    tick_cost.as_millis(),
                    conns.len()
                );
            }

            // T93：renderer 事件泵提升到 tick 级无条件执行。此前泵只活在活连接
            // WS 读 WouldBlock 分支（S12 只修「命令间歇期」），CDP 客户端断开
            //（read error/Close → `conn.alive=false` → retain 移除）或空闲断开
            // 后零连接，session 无人消费 renderer 侧 FetchResponse/ipc 消息，
            // 载入推进停摆、`finish_page_load`（nav complete + DOMContentLoaded/
            // load lifecycle 派发）永不执行（T92 diag3 单变量实锤：close 后
            // sink 冻结、35s 不闭合）。tick 级泵使 session 推进不再依赖任何活
            // 连接；Network.* 事件并入下方订阅广播（零订阅者自然丢弃，订阅制
            // 语义不变），console/异常事件按单会话语义推给首个已认证 WS 连接
            //（无连接则丢弃——客户端未就绪语义不变）。活连接 WouldBlock 分支
            // 的即时推送保留（低延迟面）；两处 drain 均为排空语义，不重复投递。
            for event in self.drain_renderer_events(&mut session) {
                if event.method.starts_with("Network.") {
                    network_events.push(event);
                    continue;
                }
                let target = conns.iter_mut().find(|conn| {
                    matches!(
                        conn.phase,
                        Phase::Ws {
                            authenticated: true,
                            ..
                        }
                    )
                });
                if let Some(conn) = target
                    && let Phase::Ws { ws, .. } = &mut conn.phase
                    && let Ok(event_json) = serde_json::to_string(&event)
                {
                    let _ = ws.write(Message::Text(event_json.into()));
                    let _ = ws.flush();
                }
            }

            if !network_events.is_empty() {
                for event in network_events.drain(..) {
                    if let Ok(event_json) = serde_json::to_string(&event) {
                        for conn in &mut conns {
                            if let Phase::Ws { ws, wants_network, .. } = &mut conn.phase {
                                if *wants_network {
                                    let _ = ws.write(Message::Text(event_json.clone().into()));
                                    let _ = ws.flush();
                                }
                            }
                        }
                    }
                }
            }
            conns.retain(|conn| conn.alive);
            // t-g2b R5：死连接的延迟求值登记/就绪响应清退——无连接可回写，滞留即泄漏。
            #[cfg(not(test))]
            {
                let alive_peers: std::collections::HashSet<std::net::SocketAddr> =
                    conns.iter().map(|c| c.peer).collect();
                session.pending_evals.retain(|p| alive_peers.contains(&p.peer));
                session.ready_evals.retain(|(p, _)| alive_peers.contains(p));
            }

            std::thread::sleep(std::time::Duration::from_millis(3));
        }

        // 循环退出即优雅关停完成：连接随 `conns` Drop 关闭，renderer 经
        // `session` Drop 回收（G4）。
        Ok(())
    }

    /// 推进单条连接一个非阻塞步骤。Network 域事件不直接写本连接，而是汇入
    /// `network_events` 由主循环广播到所有已 `Network.enable` 的连接（M2-N2：
    /// 事件归属按订阅，不按 drain 先后）。
    fn advance_connection(
        &self,
        conn: &mut ConnState,
        session: &mut HeadlessSession,
        network_events: &mut Vec<ServerEvent>,
    ) {
        match &mut conn.phase {
            // ── 阻塞窗口收满请求头（5s 超时）→ 分类 ──
            Phase::Peek { deadline } => {
                let mut buf = [0u8; 4096];
                match conn.stream.peek(&mut buf) {
                    Ok(0) => {
                        conn.alive = false;
                    }
                    Ok(n) => {
                        let data = &buf[..n];
                        // P-B5：请求头收满（`\r\n\r\n` 终止符到达）才分类进阻塞服务窗口。
                        // 分类只看前缀（"GET " / "Upgrade: websocket"），部分请求会把
                        // 仍在传输途中的连接切进阻塞 read——aborted 的 keep-alive 轮询
                        // 连接永不补发剩余字节时，该阻塞 read 无超时地冻住整个 mux
                        // （含已建立 WS 的收发；2026-10-02 navmatrix 首连 wedge 实测：
                        // 后续 HTTP 全部无人读取、WS 响应停发、客户端永久挂起）。
                        // 终止符已在内核缓冲时，阻塞 read/WS 握手读立即完成。
                        let head_complete = data.windows(4).any(|w| w == b"\r\n\r\n");
                        if !head_complete {
                            if std::time::Instant::now() <= *deadline {
                                // 头未满且未超期：留在非阻塞 Peek，下一 tick 重试。
                            } else {
                                // t2-pb1 F3（首轮缺陷审查 2026-10-02）：超期且头仍未收满——
                                // 对端静默的半截请求永不完整，丢弃连接而非按前缀分类。
                                // 此前 deadline 分支按前缀分类：半截 "GET " 进无超时阻塞
                                // read、半截 WS 升级进阻塞握手——wedge 仅从即刻推迟到 5s，
                                // 与 P-B5 要修的单线程 mux 冻结同型（含已建立 WS 的收发停摆）。
                                conn.alive = false;
                            }
                        } else if Self::is_http_get_request(data) {
                            // HTTP 快进快出：请求头已在内核缓冲，回阻塞模式同步读完
                            let _ = conn.stream.set_nonblocking(false);
                            conn.alive = false;
                            let host = Self::extract_host_header(data);
                            if !self.security.verify_host(host.as_deref()) {
                                // DNS rebinding 防护：Host 非 IP 字面量/localhost 一律 403。
                                Self::reject_http_host(&mut conn.stream, conn.peer);
                                return;
                            }
                            let origin = Self::extract_origin_header(data);
                            if !self.security.verify_origin(origin.as_deref()) {
                                tracing::warn!("HTTP request from disallowed origin: {origin:?} from {}", conn.peer);
                                return;
                            }
                            self.handle_http_discovery(&conn.stream, session);
                        } else if Self::is_ws_upgrade(data) {
                            let host = Self::extract_host_header(data);
                            if !self.security.verify_host(host.as_deref()) {
                                // 同上：WS 升级同样过 DNS rebinding 防护。
                                tracing::warn!("WebSocket from non-local Host header rejected from {}", conn.peer);
                                conn.alive = false;
                                return;
                            }
                            let origin = Self::extract_origin_header(data);
                            if !self.security.verify_origin(origin.as_deref()) {
                                tracing::warn!("WebSocket from disallowed origin: {origin:?} from {}", conn.peer);
                                conn.alive = false;
                                return;
                            }
                            let page_direct = discovery::extract_request_path(data)
                                .is_some_and(|p| p.starts_with(devtools_serve::PAGE_WS_PREFIX));
                            if page_direct {
                                tracing::info!("DevTools frontend page-direct connection from {}", conn.peer);
                            }
                            // ①a CDP 强制 token：升级 URL `?auth_token=` 认证（标准客户端
                            // 经发现端点发布的 webSocketDebuggerUrl 交付）。
                            let upgrade_authed = self
                                .security
                                .verify_upgrade_query(discovery::extract_request_query(data).as_deref());
                            let _ = conn.stream.set_nonblocking(false);
                            match accept(conn.stream.try_clone().expect("peek stream clone")) {
                                Ok(ws) => {
                                    conn.stream.set_nonblocking(true).ok();
                                    conn.phase = Phase::Ws {
                                        ws,
                                        page_direct,
                                        authenticated: self.security.auth_token.is_none() || upgrade_authed,
                                        idle_since: std::time::Instant::now(),
                                        wants_network: false,
                                    };
                                }
                                Err(e) => {
                                    tracing::error!("WebSocket handshake failed: {e}");
                                    conn.alive = false;
                                }
                            }
                        } else if std::time::Instant::now() > *deadline {
                            // 非 HTTP 非 WS 流量：等满 5s 再丢弃（保持旧超时语义）
                            tracing::warn!("Unrecognized connection from {}", conn.peer);
                            conn.alive = false;
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        if std::time::Instant::now() > *deadline {
                            tracing::warn!("Peek timed out for {}", conn.peer);
                            conn.alive = false;
                        }
                    }
                    Err(e) => {
                        tracing::warn!("Peek failed for {}: {e}", conn.peer);
                        conn.alive = false;
                    }
                }
            }
            // ── WS 会话：非阻塞读 → 命令处理 → 应答 ──
            Phase::Ws {
                ws,
                page_direct,
                authenticated,
                idle_since,
                wants_network,
            } => {
                match ws.read() {
                    Ok(Message::Text(text)) => {
                        *idle_since = std::time::Instant::now();
                        // Network 域事件订阅登记（M2-N2）：按命令面更新连接订阅态
                        let req_opt = serde_json::from_str::<ClientRequest>(&text).ok();
                        if let Some(req) = &req_opt {
                            match req.method.as_str() {
                                "Network.enable" => *wants_network = true,
                                "Network.disable" => *wants_network = false,
                                _ => {}
                            }
                        }
                        if !*authenticated && !self.authenticate_first_message(&text) {
                            *authenticated = self.security.auth_token.is_none();
                            if !*authenticated {
                                let err = ServerResponse {
                                    id: 0,
                                    result: None,
                                    error: Some(ProtocolError {
                                        code: -32001,
                                        message: "Authentication required".into(),
                                    }),
                                    session_id: None,
                                };
                                if let Ok(json) = serde_json::to_string(&err) {
                                    let _ = ws.write(Message::Text(json.into()));
                                    let _ = ws.flush();
                                }
                                return;
                            }
                        }
                        // t-g2b R5：Runtime.evaluate 异步化——提交进 renderer 后本条
                        // 消息不再走同步 dispatch（响应在完成匹配后经 flush_ready_evals
                        // 回写）。p64 死亡链②：单条长求值的 renderer 往返阻塞单线程
                        // 复用循环，期间其他连接的命令/事件/截图全部停摆。提交失败/
                        // 非 evaluate/会话未附接回落同步路径（错误形状不变）。
                        let deferred = self.try_defer_runtime_evaluate(session, req_opt.as_ref(), conn.peer);
                        if !deferred {
                            let (response, events) = self.handle_message_with_events_mode(session, &text, *page_direct);
                            for event in events {
                                // Network 域事件 → 主循环广播（订阅制）；其余 → 本连接
                                if event.method.starts_with("Network.") {
                                    network_events.push(event);
                                    continue;
                                }
                                if let Ok(event_json) = serde_json::to_string(&event)
                                    && let Err(e) = ws.write(Message::Text(event_json.into()))
                                {
                                    tracing::error!("Event push error: {e}");
                                    conn.alive = false;
                                    return;
                                }
                            }
                            let response_json = serde_json::to_string(&response).unwrap_or_else(|e| {
                                format!(
                                    "{{\"id\":0,\"error\":{{\"code\":-32700,\"message\":\"JSON serialize: {e}\"}}}}"
                                )
                            });
                            if let Err(e) = ws.write(Message::Text(response_json.into())) {
                                tracing::error!("WebSocket write error: {e}");
                                conn.alive = false;
                                return;
                            }
                            // tungstenite write() 对可入缓冲的小消息不保证落盘（should_flush=false），
                            // 命令响应必须显式 flush，否则客户端收不到任何回包。
                            if let Err(e) = ws.flush() {
                                tracing::error!("WebSocket flush error: {e}");
                                conn.alive = false;
                            }
                        }
                        // t-g2b R5：就绪延迟响应回写 + 过期扫除（提交后每 tick 持续泵）。
                        self.flush_ready_evals(session, ws, &conn.peer, &mut conn.alive);
                    }
                    Ok(Message::Close(_)) => {
                        tracing::info!("Client disconnected");
                        conn.alive = false;
                    }
                    Ok(Message::Ping(data)) => {
                        *idle_since = std::time::Instant::now();
                        let _ = ws.write(Message::Pong(data));
                        // tungstenite write() 对可入缓冲的小消息不保证落盘，必须显式 flush
                        let _ = ws.flush();
                    }
                    Ok(_) => {}
                    Err(tungstenite::Error::Io(ref e))
                        if e.kind() == std::io::ErrorKind::WouldBlock || e.kind() == std::io::ErrorKind::TimedOut =>
                    {
                        // 轮询超时：drain renderer 通道（fetch 代理/console 转发）。Network
                        // 域事件广播（订阅制），其余即时推给本连接（S12 实测根因）。
                        for event in self.drain_renderer_events(session) {
                            if event.method.starts_with("Network.") {
                                network_events.push(event);
                                continue;
                            }
                            if let Ok(event_json) = serde_json::to_string(&event) {
                                let _ = ws.write(Message::Text(event_json.into()));
                                let _ = ws.flush();
                            }
                        }
                        // t-g2b R5：空闲 tick 同样泵延迟求值完成面（回写 + 过期扫除）。
                        self.flush_ready_evals(session, ws, &conn.peer, &mut conn.alive);
                        if idle_since.elapsed() > Self::WS_IDLE_DEADLINE {
                            tracing::info!("WebSocket idle deadline ({}s)", Self::WS_IDLE_DEADLINE.as_secs());
                            conn.alive = false;
                        }
                    }
                    Err(e) => {
                        tracing::error!("WebSocket read error: {e}");
                        conn.alive = false;
                    }
                }
            }
        }
    }

    /// 首个消息 token 认证（Phase 5 语义保持）。
    fn authenticate_first_message(&self, raw: &str) -> bool {
        match serde_json::from_str::<ClientRequest>(raw) {
            Ok(req) => {
                let token = req.params.get("token").and_then(|v| v.as_str());
                self.security.verify_token(token)
            }
            Err(_) => false,
        }
    }

    /// Host 校验失败的 HTTP 发现请求：回 403 后关闭（尽力写，写失败直接丢弃连接）。
    fn reject_http_host(stream: &mut std::net::TcpStream, peer: SocketAddr) {
        tracing::warn!("HTTP discovery from non-local Host header rejected from {peer}");
        let response = "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
        let _ = std::io::Write::write_all(stream, response.as_bytes());
        let _ = std::io::Write::flush(stream);
    }

    /// WS idle 兜底断开阈值（与旧 600s read timeout 语义一致）。
    const WS_IDLE_DEADLINE: std::time::Duration = std::time::Duration::from_secs(600);

    /// S12：CDP 空闲期 drain renderer 通道——fetch 代理（`FetchRequest`/`FetchResponse`）
    /// 与 console 转发（`ConsoleLog`）是 renderer → session 单向消息；CDP 命令间歇期
    /// session 无人消费，renderer 侧 `ipc_fetch` 阻塞等待会饿死（network.events 实测：
    /// 点击 handler 的 fetch 挂起 → PW click 10s 超时）。返回本函数起始时刻（供空闲
    /// deadline 记账——真实消息处理会重置调用方的 idle_since）。
    fn drain_renderer_events(&self, session: &mut HeadlessSession) -> Vec<ServerEvent> {
        let mut events: Vec<ServerEvent> = Vec::new();
        #[cfg(not(test))]
        session.drain_fetch_completions();
        while let Some(message) = session.try_recv_renderer() {
            let _ = session.handle_renderer_message(message);
        }
        // 排空产生的 CDP 事件（console/network）即时推送——单会话模型：盖章到首个
        // 已附接的页面 session（未附接则丢弃，客户端未就绪）。
        let page_session = self
            .attached_sessions
            .lock()
            .ok()
            .and_then(|map| map.keys().next().cloned());
        for (level, _text, args_json) in session.pending_console_events.drain(..) {
            let args = serde_json::from_str::<serde_json::Value>(&args_json)
                .ok()
                .and_then(|v| v.as_array().cloned())
                .unwrap_or_default();
            let cdp_type = match level.as_str() {
                "warn" => "warning",
                "debug" | "trace" => "debug",
                other => other,
            };
            events.push(ServerEvent {
                method: "Runtime.consoleAPICalled".into(),
                params: serde_json::json!({
                    "type": cdp_type,
                    "args": args.iter().map(console_value_to_remote_object).collect::<Vec<_>>(),
                    "executionContextId": 1,
                    "timestamp": std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_millis() as u64,
                }),
                session_id: page_session.clone(),
            });
        }
        for err in session.pending_script_errors.drain(..) {
            events.push(ServerEvent {
                method: "Runtime.exceptionThrown".into(),
                params: serde_json::json!({
                    "timestamp": std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_millis() as u64,
                    "exceptionDetails": {
                        "text": err.text,
                        "url": err.source,
                        "lineNumber": err.line_number,
                        "columnNumber": err.column_number,
                        "exception": {
                            "type": "object",
                            "subtype": "error",
                            "description": err.text,
                        },
                    },
                }),
                session_id: page_session.clone(),
            });
        }
        for (method, params) in session.pending_network_events.drain(..) {
            events.push(ServerEvent {
                method,
                params,
                session_id: page_session.clone(),
            });
        }
        events
    }

    /// t-g2b R5：Runtime.evaluate 异步化提交判定——evaluate 且带 expression 且会话
    /// 已附接（校验同 handle_message_with_events_mode 的防串话拒绝）时提交进 renderer
    /// 并登记在途；其余形态（参数缺失/会话未附接/发送失败）返回 false 回落同步路径。
    #[cfg(not(test))]
    fn try_defer_runtime_evaluate(
        &self,
        session: &mut HeadlessSession,
        req: Option<&ClientRequest>,
        peer: std::net::SocketAddr,
    ) -> bool {
        let Some(req) = req else { return false };
        if req.method != "Runtime.evaluate" {
            return false;
        }
        let Some(expression) = req.params.get("expression").and_then(|v| v.as_str()) else {
            return false;
        };
        // 会话校验同同步路径：未附接的 sessionId 走同步拒绝（错误形状不变）。
        if !req.session_id.as_ref().is_none_or(|sid| self.session_attached(sid)) {
            return false;
        }
        let return_by_value = req
            .params
            .get("returnByValue")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let group = req
            .params
            .get("objectGroup")
            .and_then(|v| v.as_str())
            .map(str::to_string);
        session.defer_runtime_evaluate(req.id, req.session_id.clone(), peer, expression, group, return_by_value)
    }

    /// t-g2b R5：测试构建无 renderer 通道——恒走同步路径。
    #[cfg(test)]
    fn try_defer_runtime_evaluate(
        &self,
        _session: &mut HeadlessSession,
        _req: Option<&ClientRequest>,
        _peer: std::net::SocketAddr,
    ) -> bool {
        false
    }

    /// t-g2b R5：延迟求值就绪响应回写 + 过期扫除。逐连接步进调用：peer 匹配的响应
    /// 写本连接（显式 flush，同命令响应惯例），异连接条目留队待其连接步进；deadline
    /// 过界的在途求值按 automation request timeout 即时错误应答（同
    /// automation_request 等待窗语义），不悬挂客户端。
    #[cfg(not(test))]
    fn flush_ready_evals(
        &self,
        session: &mut HeadlessSession,
        ws: &mut tungstenite::WebSocket<std::net::TcpStream>,
        peer: &std::net::SocketAddr,
        alive: &mut bool,
    ) {
        // 过期扫除：deadline 过 → timeout 错误响应入就绪队列（peer 路由同正常完成）。
        let now = std::time::Instant::now();
        let mut i = 0;
        while i < session.pending_evals.len() {
            if now >= session.pending_evals[i].deadline {
                let pending = session.pending_evals.remove(i);
                let response = ServerResponse {
                    id: pending.cdp_id,
                    result: None,
                    error: Some(ProtocolError {
                        code: -32000,
                        message: "automation request timeout".into(),
                    }),
                    session_id: pending.cdp_session_id,
                };
                session.ready_evals.push((pending.peer, response));
            } else {
                i += 1;
            }
        }
        let mut keep: Vec<(std::net::SocketAddr, ServerResponse)> = Vec::new();
        for (item_peer, response) in session.ready_evals.drain(..) {
            if &item_peer == peer {
                match serde_json::to_string(&response) {
                    Ok(json) => {
                        if let Err(e) = ws.write(Message::Text(json.into())) {
                            tracing::error!("Deferred evaluate write error: {e}");
                            *alive = false;
                        } else if let Err(e) = ws.flush() {
                            tracing::error!("Deferred evaluate flush error: {e}");
                            *alive = false;
                        }
                    }
                    Err(e) => tracing::error!("Deferred evaluate serialize: {e}"),
                }
            } else {
                keep.push((item_peer, response));
            }
        }
        session.ready_evals = keep;
    }

    /// t-g2b R5：测试构建无在途登记面——no-op。
    #[cfg(test)]
    fn flush_ready_evals(
        &self,
        _session: &mut HeadlessSession,
        _ws: &mut tungstenite::WebSocket<std::net::TcpStream>,
        _peer: &std::net::SocketAddr,
        _alive: &mut bool,
    ) {
    }

    /// 处理单条客户端消息（向后兼容，不含事件）。
    #[allow(dead_code)]
    fn handle_message(&self, session: &mut HeadlessSession, raw: &str) -> ServerResponse {
        let (response, _) = self.handle_message_with_events(session, raw);
        response
    }

    /// 处理单条客户端消息，返回响应和事件通知列表（浏览器级连接形态）。
    fn handle_message_with_events(
        &self,
        session: &mut HeadlessSession,
        raw: &str,
    ) -> (ServerResponse, Vec<ServerEvent>) {
        self.handle_message_with_events_mode(session, raw, false)
    }

    /// 处理单条客户端消息（带连接形态）：`page_direct` = per-page ws 直连
    /// （DevTools frontend；Target.getTargetInfo 无参查询据此返回页面而非 browser）。
    ///
    /// CDP 扁平协议会话路由：请求携带 `sessionId` 时须为已附接会话（否则 `-32001`），
    /// 响应原样回显该 `sessionId`；缺省 = 浏览器级命令，路由到全局会话。
    fn handle_message_with_events_mode(
        &self,
        session: &mut HeadlessSession,
        raw: &str,
        page_direct: bool,
    ) -> (ServerResponse, Vec<ServerEvent>) {
        let req: ClientRequest = match serde_json::from_str(raw) {
            Ok(r) => r,
            Err(e) => {
                return (
                    ServerResponse {
                        id: 0,
                        result: None,
                        error: Some(ProtocolError {
                            code: -32700,
                            message: format!("Parse error: {e}"),
                        }),
                        session_id: None,
                    },
                    Vec::new(),
                );
            }
        };

        let id = req.id;
        // 会话校验（未附接的 sessionId 直接拒绝，防串话）
        if let Some(ref sid) = req.session_id {
            if !self.session_attached(sid) {
                return (
                    ServerResponse {
                        id,
                        result: None,
                        error: Some(ProtocolError {
                            code: -32001,
                            message: format!("Session not found: {sid}"),
                        }),
                        session_id: req.session_id,
                    },
                    Vec::new(),
                );
            }
        }
        let (result, mut events) =
            self.dispatch_with_events_for(session, req.session_id.as_deref(), &req.method, req.params, page_direct);

        // 事件路由：session 级事件盖章请求的 sessionId（客户端据此投递到 child
        // session——不带会被当作浏览器级事件丢弃）；Target 域的宣告事件本身是
        // 浏览器级（新会话 id 在 params 里），保持不带。
        if let Some(sid) = req.session_id.as_deref() {
            for event in &mut events {
                if !matches!(
                    event.method.as_str(),
                    "Target.attachedToTarget" | "Target.detachedFromTarget" | "Target.targetDestroyed"
                ) {
                    event.session_id = Some(sid.to_string());
                }
            }
        }
        // Console 事件排空（S11：renderer ConsoleLog → `Runtime.consoleAPICalled`，
        // value-only remoteObject args；归当前命令会话盖章发送）。
        // S16 时序契约：console 事件先于 page lifecycle 重发——PW setContent 的
        // console tag 到达时 `_onClearLifecycle()` 清生命周期，load 族须在其后送达。
        for (level, _text, args_json) in session.pending_console_events.drain(..) {
            let args = serde_json::from_str::<serde_json::Value>(&args_json)
                .ok()
                .and_then(|v| v.as_array().cloned())
                .unwrap_or_default();
            let cdp_type = match level.as_str() {
                "warn" => "warning",
                "debug" | "trace" => "debug",
                other => other,
            };
            events.push(ServerEvent {
                method: "Runtime.consoleAPICalled".into(),
                params: serde_json::json!({
                    "type": cdp_type,
                    "args": args.iter().map(console_value_to_remote_object).collect::<Vec<_>>(),
                    // 主 world 上下文 id（S4 契约：executionContextCreated 恒 id=1）。
                    "executionContextId": 1,
                    "timestamp": std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_millis() as u64,
                }),
                session_id: req.session_id.clone(),
            });
        }
        // Network/Page 域事件排空（proxy_fetch 生命周期产出 + document.write 落定的
        // load 生命周期重发，归当前命令会话盖章发送）
        for (method, params) in session.pending_network_events.drain(..) {
            events.push(ServerEvent {
                method,
                params,
                session_id: req.session_id.clone(),
            });
        }

        let response = match result {
            Ok(value) => ServerResponse {
                id,
                result: Some(value),
                error: None,
                session_id: req.session_id,
            },
            Err(err) => {
                // S78 诊断：-32000 Channel 类错误通常意味着 renderer 子进程已死或
                // IPC 通道断裂——renderer 的 stderr 临终输出只进内部 tail 缓冲，
                // 在错误路径透出（热路径零开销），否则死因排障不可见。
                if err.code == -32000 {
                    let tail = session.renderer_stderr_tail();
                    if !tail.is_empty() {
                        tracing::error!("renderer stderr tail on channel error: {tail}");
                    }
                }
                ServerResponse {
                    id,
                    result: None,
                    error: Some(err),
                    session_id: req.session_id,
                }
            }
        };

        (response, events)
    }
}

/// S11：console 逐参值 → value-only CDP remoteObject（`__zw_undefined__` 标记 →
/// `{type:"undefined"}`；对象/数组保结构内联 value——headless 单机无句柄需求）。
fn console_value_to_remote_object(value: &serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::Null => serde_json::json!({ "type": "object", "subtype": "null", "value": null }),
        serde_json::Value::Bool(v) => serde_json::json!({ "type": "boolean", "value": v }),
        serde_json::Value::Number(v) => serde_json::json!({ "type": "number", "value": v }),
        serde_json::Value::String(s) if s == "__zw_undefined__" => serde_json::json!({ "type": "undefined" }),
        serde_json::Value::String(s) => serde_json::json!({ "type": "string", "value": s }),
        serde_json::Value::Array(items) => serde_json::json!({
            "type": "object", "subtype": "array",
            "value": items.iter().map(console_value_to_remote_object).collect::<Vec<_>>(),
        }),
        serde_json::Value::Object(entries) => {
            // t8h（console 桥 Error 保真）：shim `_zwSerializeConsoleValue` 把 Error 展开为
            // {name, message, stack} 三 string 键的平面——此处识别该形态并产出 CDP error
            // 语义（subtype+description，Chromium 的 error RemoteObject 带同名与堆栈首行），
            // 客户端（playwright text()/DevTools）可读错误内容而非 `[object Object]`。
            // `value` 字段 = description 字符串（Chromium 原生无 value，靠 objectId 走
            // renderPreview→description；我们无堆句柄，playwright 侧
            // `JSHandle._preview = objectId ? renderPreview : String(ro.value)`——无 objectId
            // 时 text() 就是 String(value)，故 value 必须承载展示文本，省略或为对象则渲染成
            // "undefined"/`[object Object]`）。
            // 误判面：普通对象恰好同名三 string 键 → 判 error，text() 可读（显示其 stack），
            // 但 `value` 从对象载荷被替换为展示串——该对象失去 wire 级可检视性（设计接受）。
            let err_tuple = match (
                entries.get("name").and_then(|v| v.as_str()),
                entries.get("message").and_then(|v| v.as_str()),
                entries.get("stack").and_then(|v| v.as_str()),
            ) {
                (Some(name), Some(message), Some(stack)) if entries.len() == 3 => Some((name, message, stack)),
                _ => None,
            };
            if let Some((name, message, stack)) = err_tuple {
                let description = if stack.is_empty() {
                    format!("{name}: {message}")
                } else {
                    stack.to_string()
                };
                return serde_json::json!({
                    "type": "object",
                    "subtype": "error",
                    "description": description,
                    "value": description,
                });
            }
            serde_json::json!({
                "type": "object",
                "value": entries
                    .iter()
                    .map(|(k, v)| (k.clone(), console_value_to_remote_object(v)))
                    .collect::<serde_json::Map<String, serde_json::Value>>(),
            })
        }
    }
}

// ── 测试 ──

/// R3254-F10：GPU 截图 env 开关测试（gpu_screenshot_tests）与 dc13 oracle（tests）互斥——
/// `ZW_HEADLESS_GPU_SCREENSHOT` 是进程级 env，并行设置会污染其他截图测试（dc13 误走
/// GPU 截图 → llvmpipe 崩溃）。两个测试模块共用（mod tests 与 mod gpu_screenshot_tests
/// 同层，经 super:: 引用）。
#[cfg(test)]
static GPU_SCREENSHOT_ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
