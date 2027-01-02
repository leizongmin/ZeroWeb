//! Renderer 非阻塞 IPC fetch — 供 [`AsyncPageLoad`] 并发发起子资源请求。

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};

use zero_page_runtime::{AsyncFetchHost, ResourceFetchMeta};
use zero_protocol::IpcChannel;
use zero_protocol::message::{FetchParams, FetchResponseParams, IpcMessage, IpcMessageKind};
use zero_protocol::transport::PipeTransport;

type IpcOutbound = PipeTransport<std::io::Empty, Box<dyn std::io::Write + Send>>;

enum InflightReply {
    Text(Sender<Result<String, String>>),
    /// 主文档文本响应：HTTP 4xx/5xx 仍携带可解析的错误页正文（浏览器导航语义；
    /// 只有 status=0 代表传输失败）。
    DocumentText(Sender<Result<String, String>>),
    Bytes(Sender<Result<Vec<u8>, String>>),
    StreamBytes {
        tx: Sender<Result<Vec<u8>, String>>,
        body: Vec<u8>,
    },
    Ignore,
}

struct InflightEntry {
    reply: InflightReply,
    request_url: String,
}

/// 已完成的子资源网络时序样本（供 Resource Timing 转发给页面 JS）。
pub struct ResourceTimingSample {
    pub url: String,
    pub resource_type: &'static str,
    pub initiator_type: &'static str,
    pub start_epoch_ms: f64,
    pub end_epoch_ms: f64,
    pub protocol: String,
    pub status: u16,
    pub encoded_body_size: u64,
}

fn epoch_ms_now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
        * 1000.0
}

fn initiator_type_for(resource_type: &str) -> &'static str {
    match resource_type {
        "document" => "navigation",
        "style" | "stylesheet" => "link",
        "script" => "script",
        "image" | "img" => "img",
        "font" => "css",
        "media" => "video",
        "prefetch" => "link",
        _ => "fetch",
    }
}

struct InflightTiming {
    start_epoch_ms: f64,
    resource_type: &'static str,
}

/// 进行中的 IPC fetch（request_id → 完成通道）。
pub struct InflightIpcFetches {
    pending: HashMap<u64, InflightEntry>,
    document_url: Option<String>,
    started: HashMap<u64, InflightTiming>,
    completed_timings: Vec<ResourceTimingSample>,
}

impl InflightIpcFetches {
    /// 创建空表。
    pub fn new() -> Self {
        Self {
            pending: HashMap::new(),
            document_url: None,
            started: HashMap::new(),
            completed_timings: Vec::new(),
        }
    }

    /// 清空（导航取消时丢弃未完成的响应）。
    pub fn clear(&mut self) {
        self.pending.clear();
        self.document_url = None;
        self.started.clear();
        self.completed_timings.clear();
    }

    /// 取出并清空已完成的网络时序样本。
    pub fn take_resource_timings(&mut self) -> Vec<ResourceTimingSample> {
        std::mem::take(&mut self.completed_timings)
    }

    /// 若 `msg` 为匹配的 [`FetchResponse`]，完成对应接收端并返回 `true`。
    pub fn try_complete(&mut self, msg: &IpcMessage) -> bool {
        let IpcMessageKind::FetchResponse(FetchResponseParams {
            request_id,
            status_code,
            headers,
            body,
        }) = &msg.kind
        else {
            return false;
        };
        let Some(entry) = self.pending.remove(request_id) else {
            return false;
        };
        let InflightEntry { reply, request_url } = entry;
        {
            let store = zero_net::shared_cookie_store();
            let mut jar = store.lock().expect("shared cookie store lock");
            zero_net::store_set_cookie_headers(&mut jar, &request_url, headers);
        }
        if (200..300).contains(status_code)
            && headers
                .iter()
                .any(|(name, value)| name.eq_ignore_ascii_case("x-zero-resource-type") && value == "document")
            && let Some((_, final_url)) = headers
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case("x-zero-final-url"))
        {
            self.document_url = Some(final_url.clone());
        }
        let protocol = headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("x-zero-protocol"))
            .map(|(_, value)| value.clone())
            .unwrap_or_default();
        if let InflightReply::StreamBytes {
            tx,
            body: mut collected,
        } = reply
        {
            if is_stream_chunk(headers) {
                collected.extend_from_slice(body);
                self.pending.insert(
                    *request_id,
                    InflightEntry {
                        reply: InflightReply::StreamBytes { tx, body: collected },
                        request_url,
                    },
                );
            } else {
                let total = collected.len() + body.len();
                deliver_reply(InflightReply::StreamBytes { tx, body: collected }, *status_code, body);
                self.record_timing(*request_id, request_url, *status_code, protocol, total);
            }
            return true;
        }
        deliver_reply(reply, *status_code, body);
        self.record_timing(*request_id, request_url, *status_code, protocol, body.len());
        true
    }

    fn record_timing(&mut self, request_id: u64, url: String, status: u16, protocol: String, body_len: usize) {
        if let Some(timing) = self.started.remove(&request_id) {
            self.completed_timings.push(ResourceTimingSample {
                url,
                resource_type: timing.resource_type,
                initiator_type: initiator_type_for(timing.resource_type),
                start_epoch_ms: timing.start_epoch_ms,
                end_epoch_ms: epoch_ms_now(),
                protocol,
                status,
                encoded_body_size: body_len as u64,
            });
        }
    }

    /// 取出最近完成的主文档最终 URL。
    pub fn take_document_url(&mut self) -> Option<String> {
        self.document_url.take()
    }

    /// 测试面：在飞请求 id——测试据此注入 FetchResponse，复现「资源完成晚于脚本
    /// 阶段收尾」的迟到序（outbound=sink 吞请求使 fetch 天然挂起）。
    #[cfg(test)]
    pub(crate) fn pending_request_ids(&self) -> Vec<u64> {
        self.pending.keys().copied().collect()
    }
}

fn deliver_reply(reply: InflightReply, status_code: u16, body: &[u8]) {
    match reply {
        InflightReply::Ignore => {}
        InflightReply::DocumentText(tx) => {
            let result = if status_code == 0 {
                Err(fetch_error(status_code, body))
            } else {
                String::from_utf8(body.to_vec()).map_err(|e| e.to_string())
            };
            let _ = tx.send(result);
        }
        InflightReply::Bytes(tx) => {
            let result = if (200..300).contains(&status_code) {
                Ok(body.to_vec())
            } else {
                Err(fetch_error(status_code, body))
            };
            let _ = tx.send(result);
        }
        InflightReply::StreamBytes {
            tx,
            body: mut collected,
        } => {
            let result = if (200..300).contains(&status_code) {
                collected.extend_from_slice(body);
                Ok(collected)
            } else {
                Err(fetch_error(status_code, body))
            };
            let _ = tx.send(result);
        }
        InflightReply::Text(tx) => {
            let result = if (200..300).contains(&status_code) {
                String::from_utf8(body.to_vec()).map_err(|e| e.to_string())
            } else {
                Err(fetch_error(status_code, body))
            };
            let _ = tx.send(result);
        }
    }
}

fn is_stream_chunk(headers: &[(String, String)]) -> bool {
    headers
        .iter()
        .any(|(name, value)| name.eq_ignore_ascii_case("x-zero-stream-chunk") && value == "1")
}

fn fetch_error(status_code: u16, body: &[u8]) -> String {
    if status_code == 0 {
        let msg = String::from_utf8_lossy(body).trim().to_string();
        if msg.is_empty() {
            "网络请求失败（浏览器未能完成 HTTP 抓取）".to_string()
        } else {
            msg
        }
    } else {
        format!("HTTP {status_code}")
    }
}

/// 非阻塞 IPC [`AsyncFetchHost`]：发 `FetchRequest` 后立即返回 `Receiver`。
pub struct IpcAsyncFetchHost<'a> {
    outbound: &'a mut IpcOutbound,
    next_fetch_id: &'a mut u64,
    inflight: &'a mut InflightIpcFetches,
}

impl<'a> IpcAsyncFetchHost<'a> {
    /// 构造 per-tick 借用的 IPC fetch 宿主。
    pub fn new(
        outbound: &'a mut IpcOutbound,
        next_fetch_id: &'a mut u64,
        inflight: &'a mut InflightIpcFetches,
    ) -> Self {
        Self {
            outbound,
            next_fetch_id,
            inflight,
        }
    }

    fn issue_fetch(&mut self, url: &str, meta: ResourceFetchMeta, reply: InflightReply) -> Result<(), String> {
        let request_id = *self.next_fetch_id;
        *self.next_fetch_id += 1;
        tracing::info!(
            request_id,
            url,
            kind = meta.resource_type,
            priority = meta.priority,
            "renderer fetch start"
        );
        let msg = IpcMessage {
            id: 0,
            kind: IpcMessageKind::FetchRequest(FetchParams {
                request_id,
                url: url.to_string(),
                method: "GET".into(),
                headers: {
                    let mut headers = vec![
                        ("X-Zero-Resource-Type".into(), meta.resource_type.into()),
                        ("X-Zero-Priority".into(), meta.priority.to_string()),
                    ];
                    if matches!(&reply, InflightReply::StreamBytes { .. }) {
                        headers.push(("X-Zero-Stream-Image".into(), "1".into()));
                    }
                    headers
                },
                body: None,
            }),
        };
        self.outbound.send(msg).map_err(|e| format!("IPC 发送失败: {e}"))?;
        self.inflight.started.insert(
            request_id,
            InflightTiming {
                start_epoch_ms: epoch_ms_now(),
                resource_type: meta.resource_type,
            },
        );
        self.inflight.pending.insert(
            request_id,
            InflightEntry {
                reply,
                request_url: url.to_string(),
            },
        );
        Ok(())
    }

    fn issue_preconnect(&mut self, origin: &str) -> Result<(), String> {
        let request_id = *self.next_fetch_id;
        *self.next_fetch_id += 1;
        tracing::info!(request_id, url = origin, "renderer IPC preconnect request");
        let msg = IpcMessage {
            id: request_id,
            kind: IpcMessageKind::FetchRequest(FetchParams {
                request_id,
                url: origin.to_string(),
                method: "HEAD".into(),
                // Preconnect is an implementation hint, not a page resource request.
                // Do not forward renderer-only metadata to the origin server.
                headers: Vec::new(),
                body: None,
            }),
        };
        self.outbound
            .send(msg)
            .map_err(|e| format!("IPC fetch send failed: {e}"))?;
        self.inflight.pending.insert(
            request_id,
            InflightEntry {
                reply: InflightReply::Ignore,
                request_url: origin.to_string(),
            },
        );
        Ok(())
    }

    fn issue_dns_prefetch(&mut self, origin: &str) -> Result<(), String> {
        let request_id = *self.next_fetch_id;
        *self.next_fetch_id += 1;
        tracing::info!(request_id, url = origin, "renderer IPC DNS prefetch request");
        let msg = IpcMessage {
            id: request_id,
            kind: IpcMessageKind::FetchRequest(FetchParams {
                request_id,
                url: origin.to_string(),
                // Internal browser-process signal; this is never an HTTP method sent to an origin.
                method: "DNS-PREFETCH".into(),
                headers: Vec::new(),
                body: None,
            }),
        };
        self.outbound
            .send(msg)
            .map_err(|e| format!("IPC DNS prefetch send failed: {e}"))?;
        self.inflight.pending.insert(
            request_id,
            InflightEntry {
                reply: InflightReply::Ignore,
                request_url: origin.to_string(),
            },
        );
        Ok(())
    }
}

impl AsyncFetchHost for IpcAsyncFetchHost<'_> {
    fn preconnect(&mut self, origin: &str) {
        let _ = self.issue_preconnect(origin);
    }

    fn dns_prefetch(&mut self, origin: &str) {
        let _ = self.issue_dns_prefetch(origin);
    }

    fn fetch_text_meta(&mut self, url: &str, meta: ResourceFetchMeta) -> Receiver<Result<String, String>> {
        let (tx, rx) = channel();
        let reply = if meta.resource_type == "document" {
            InflightReply::DocumentText(tx)
        } else {
            InflightReply::Text(tx)
        };
        if let Err(e) = self.issue_fetch(url, meta, reply) {
            let (fallback_tx, fallback_rx) = channel();
            let _ = fallback_tx.send(Err(e));
            return fallback_rx;
        }
        rx
    }

    fn fetch_bytes_meta(&mut self, url: &str, meta: ResourceFetchMeta) -> Receiver<Result<Vec<u8>, String>> {
        let (tx, rx) = channel();
        let reply = if meta.resource_type == "image" {
            InflightReply::StreamBytes { tx, body: Vec::new() }
        } else {
            InflightReply::Bytes(tx)
        };
        if let Err(e) = self.issue_fetch(url, meta, reply) {
            let (fallback_tx, fallback_rx) = channel();
            let _ = fallback_tx.send(Err(e));
            return fallback_rx;
        }
        rx
    }
}

/// 无 browser 进程时的测试 stub：未命中 [`StubAsyncFetchHost::responses`] 的 URL 立即
/// Err（默认全 Err），避免 AsyncPageLoad 永久 pending；命中 URL 返回预置结果——供动态
/// 脚本取回成功路径等 runtime 测试注入 Ok 应答。
#[derive(Default)]
pub struct StubAsyncFetchHost {
    /// 预置应答表（URL → Ok(文本)/Err(原因)），未命中走 Err("stub network")。
    pub responses: HashMap<String, Result<String, String>>,
}

impl AsyncFetchHost for StubAsyncFetchHost {
    fn fetch_text_meta(&mut self, url: &str, _: ResourceFetchMeta) -> Receiver<Result<String, String>> {
        let (tx, rx) = channel();
        let _ = tx.send(
            self.responses
                .get(url)
                .cloned()
                .unwrap_or_else(|| Err("stub network".into())),
        );
        rx
    }

    fn fetch_bytes_meta(&mut self, _: &str, _: ResourceFetchMeta) -> Receiver<Result<Vec<u8>, String>> {
        let (tx, rx) = channel();
        let _ = tx.send(Err("stub network".into()));
        rx
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::sync::{Arc, Mutex};

    #[derive(Clone)]
    struct SharedBuf(Arc<Mutex<Vec<u8>>>);
    impl Write for SharedBuf {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn fetch_response_delivers_bytes() {
        let mut inflight = InflightIpcFetches::new();
        let (tx, rx) = channel();
        inflight.pending.insert(
            42,
            InflightEntry {
                reply: InflightReply::Bytes(tx),
                request_url: "https://example.com/".into(),
            },
        );
        let msg = IpcMessage {
            id: 0,
            kind: IpcMessageKind::FetchResponse(FetchResponseParams {
                request_id: 42,
                status_code: 200,
                headers: Vec::new(),
                body: b"ok".to_vec(),
            }),
        };
        assert!(inflight.try_complete(&msg));
        assert_eq!(rx.try_recv().unwrap().unwrap(), b"ok");
        assert!(inflight.pending.is_empty());
    }

    #[test]
    fn streamed_image_chunks_wait_for_final_response() {
        let mut inflight = InflightIpcFetches::new();
        let (tx, rx) = channel();
        inflight.pending.insert(
            42,
            InflightEntry {
                reply: InflightReply::StreamBytes { tx, body: Vec::new() },
                request_url: "https://example.com/img.png".into(),
            },
        );
        let chunk = IpcMessage {
            id: 0,
            kind: IpcMessageKind::FetchResponse(FetchResponseParams {
                request_id: 42,
                status_code: 200,
                headers: vec![("X-Zero-Stream-Chunk".into(), "1".into())],
                body: b"first".to_vec(),
            }),
        };
        assert!(inflight.try_complete(&chunk));
        assert!(rx.try_recv().is_err());
        assert!(matches!(
            inflight.pending.get(&42),
            Some(InflightEntry {
                reply: InflightReply::StreamBytes { .. },
                ..
            })
        ));

        let final_response = IpcMessage {
            id: 0,
            kind: IpcMessageKind::FetchResponse(FetchResponseParams {
                request_id: 42,
                status_code: 200,
                headers: Vec::new(),
                body: b"second".to_vec(),
            }),
        };
        assert!(inflight.try_complete(&final_response));
        assert_eq!(rx.try_recv().unwrap().unwrap(), b"firstsecond");
    }

    #[test]
    fn streamed_image_failure_discards_partial_body_and_allows_retry() {
        let url = "https://example.com/interrupted.png";
        let mut inflight = InflightIpcFetches::new();
        let (failed_tx, failed_rx) = channel();
        inflight.pending.insert(
            42,
            InflightEntry {
                reply: InflightReply::StreamBytes {
                    tx: failed_tx,
                    body: Vec::new(),
                },
                request_url: url.into(),
            },
        );

        let partial = IpcMessage {
            id: 0,
            kind: IpcMessageKind::FetchResponse(FetchResponseParams {
                request_id: 42,
                status_code: 200,
                headers: vec![("X-Zero-Stream-Chunk".into(), "1".into())],
                body: b"partial".to_vec(),
            }),
        };
        assert!(inflight.try_complete(&partial));
        assert!(failed_rx.try_recv().is_err());
        assert!(inflight.pending.contains_key(&42));

        let failure = IpcMessage {
            id: 0,
            kind: IpcMessageKind::FetchResponse(FetchResponseParams {
                request_id: 42,
                status_code: 0,
                headers: Vec::new(),
                body: b"network failure".to_vec(),
            }),
        };
        assert!(inflight.try_complete(&failure));
        assert!(failed_rx.try_recv().unwrap().is_err());
        assert!(!inflight.pending.contains_key(&42));

        let (retry_tx, retry_rx) = channel();
        inflight.pending.insert(
            43,
            InflightEntry {
                reply: InflightReply::StreamBytes {
                    tx: retry_tx,
                    body: Vec::new(),
                },
                request_url: url.into(),
            },
        );
        let retry_chunk = IpcMessage {
            id: 0,
            kind: IpcMessageKind::FetchResponse(FetchResponseParams {
                request_id: 43,
                status_code: 200,
                headers: vec![("X-Zero-Stream-Chunk".into(), "1".into())],
                body: b"complete".to_vec(),
            }),
        };
        assert!(inflight.try_complete(&retry_chunk));
        let retry_final = IpcMessage {
            id: 0,
            kind: IpcMessageKind::FetchResponse(FetchResponseParams {
                request_id: 43,
                status_code: 200,
                headers: Vec::new(),
                body: Vec::new(),
            }),
        };
        assert!(inflight.try_complete(&retry_final));
        assert_eq!(retry_rx.try_recv().unwrap().unwrap(), b"complete");
        assert!(inflight.pending.is_empty());
    }

    #[test]
    fn completed_fetch_records_resource_timing_sample() {
        let mut inflight = InflightIpcFetches::new();
        let (tx, rx) = channel();
        inflight.pending.insert(
            51,
            InflightEntry {
                reply: InflightReply::Text(tx),
                request_url: "https://example.com/app.js".into(),
            },
        );
        inflight.started.insert(
            51,
            InflightTiming {
                start_epoch_ms: 1000.0,
                resource_type: "script",
            },
        );
        let msg = IpcMessage {
            id: 0,
            kind: IpcMessageKind::FetchResponse(FetchResponseParams {
                request_id: 51,
                status_code: 200,
                headers: vec![("X-Zero-Protocol".into(), "h2".into())],
                body: b"console.log(1)".to_vec(),
            }),
        };
        assert!(inflight.try_complete(&msg));
        assert_eq!(rx.try_recv().unwrap().unwrap(), "console.log(1)");
        let samples = inflight.take_resource_timings();
        assert_eq!(samples.len(), 1);
        assert_eq!(samples[0].url, "https://example.com/app.js");
        assert_eq!(samples[0].resource_type, "script");
        assert_eq!(samples[0].initiator_type, "script");
        assert_eq!(samples[0].protocol, "h2");
        assert_eq!(samples[0].status, 200);
        assert_eq!(samples[0].encoded_body_size, 14);
        assert_eq!(samples[0].start_epoch_ms, 1000.0);
        assert!(samples[0].end_epoch_ms >= samples[0].start_epoch_ms);
        assert!(inflight.take_resource_timings().is_empty());
    }

    #[test]
    fn unknown_request_id_is_ignored() {
        let mut inflight = InflightIpcFetches::new();
        let msg = IpcMessage {
            id: 0,
            kind: IpcMessageKind::FetchResponse(FetchResponseParams {
                request_id: 99,
                status_code: 200,
                headers: Vec::new(),
                body: vec![],
            }),
        };
        assert!(!inflight.try_complete(&msg));
    }

    #[test]
    fn fetch_response_delivers_text() {
        let mut inflight = InflightIpcFetches::new();
        let (tx, rx) = channel();
        inflight.pending.insert(
            7,
            InflightEntry {
                reply: InflightReply::Text(tx),
                request_url: "https://example.com/page".into(),
            },
        );
        let msg = IpcMessage {
            id: 0,
            kind: IpcMessageKind::FetchResponse(FetchResponseParams {
                request_id: 7,
                status_code: 200,
                headers: vec![
                    ("X-Zero-Resource-Type".into(), "document".into()),
                    ("X-Zero-Final-URL".into(), "https://final.example/page".into()),
                ],
                body: b"hello".to_vec(),
            }),
        };
        assert!(inflight.try_complete(&msg));
        assert_eq!(rx.try_recv().unwrap().unwrap(), "hello");
        assert_eq!(
            inflight.take_document_url().as_deref(),
            Some("https://final.example/page")
        );
    }

    #[test]
    fn non_document_stamp_does_not_set_document_url() {
        // P11 回归钉：document_url 只能由显式 document 印章的完成更新。无扩展名
        // 子资源/hint（dns-prefetch 合成 204、preconnect）完成后 fetch_proxy 打
        // "other" 印章，try_complete 必须忽略其 X-Zero-Final-URL——修前推断兜底
        // document 使任何根路径 2xx 子资源都可翻转地址栏（juejin 实证）。
        let mut inflight = InflightIpcFetches::new();
        let (_tx, rx) = channel::<Result<Vec<u8>, String>>();
        inflight.pending.insert(
            5,
            InflightEntry {
                reply: InflightReply::Ignore,
                request_url: "https://cdn.example/".into(),
            },
        );
        let msg = IpcMessage {
            id: 0,
            kind: IpcMessageKind::FetchResponse(FetchResponseParams {
                request_id: 5,
                status_code: 204,
                headers: vec![
                    ("X-Zero-Resource-Type".into(), "other".into()),
                    ("X-Zero-Final-URL".into(), "https://cdn.example/".into()),
                ],
                body: Vec::new(),
            }),
        };
        assert!(inflight.try_complete(&msg));
        assert!(rx.try_recv().is_err(), "Ignore 回执不得投递");
        assert_eq!(inflight.take_document_url(), None);
    }

    #[test]
    fn fetch_response_http_error_propagates() {
        let mut inflight = InflightIpcFetches::new();
        let (tx, rx) = channel();
        inflight.pending.insert(
            1,
            InflightEntry {
                reply: InflightReply::Bytes(tx),
                request_url: "https://example.com/missing".into(),
            },
        );
        let msg = IpcMessage {
            id: 0,
            kind: IpcMessageKind::FetchResponse(FetchResponseParams {
                request_id: 1,
                status_code: 404,
                headers: Vec::new(),
                body: b"gone".to_vec(),
            }),
        };
        assert!(inflight.try_complete(&msg));
        assert!(rx.try_recv().unwrap().is_err());
    }

    #[test]
    fn non_fetch_message_is_not_consumed() {
        let mut inflight = InflightIpcFetches::new();
        let msg = IpcMessage {
            id: 0,
            kind: IpcMessageKind::LoadComplete,
        };
        assert!(!inflight.try_complete(&msg));
    }

    #[test]
    fn clear_drops_pending_replies() {
        let mut inflight = InflightIpcFetches::new();
        let (tx, _rx) = channel();
        inflight.pending.insert(
            1,
            InflightEntry {
                reply: InflightReply::Bytes(tx),
                request_url: "https://example.com/".into(),
            },
        );
        inflight.clear();
        assert!(inflight.pending.is_empty());
    }

    #[test]
    fn ipc_async_fetch_host_issues_fetch_request() {
        let buf = SharedBuf(Arc::new(Mutex::new(Vec::new())));
        let mut outbound = PipeTransport::new(std::io::empty(), Box::new(buf.clone()) as Box<dyn Write + Send>);
        let mut next_id = 1_u64;
        let mut inflight = InflightIpcFetches::new();
        let mut host = IpcAsyncFetchHost::new(&mut outbound, &mut next_id, &mut inflight);
        let rx = host.fetch_bytes("https://example.com/a.png");
        assert!(rx.try_recv().is_err());
        assert_eq!(next_id, 2);
        assert_eq!(inflight.pending.len(), 1);
        assert!(!buf.0.lock().unwrap().is_empty());
    }

    #[test]
    fn ipc_image_fetch_requests_browser_streaming() {
        let buf = SharedBuf(Arc::new(Mutex::new(Vec::new())));
        let mut outbound = PipeTransport::new(std::io::empty(), Box::new(buf.clone()) as Box<dyn Write + Send>);
        let mut next_id = 1_u64;
        let mut inflight = InflightIpcFetches::new();
        let mut host = IpcAsyncFetchHost::new(&mut outbound, &mut next_id, &mut inflight);
        let _ = host.fetch_bytes_meta("https://example.com/a.png", ResourceFetchMeta::IMAGE);
        let frame = buf.0.lock().unwrap();
        let request = zero_protocol::deserialize(&frame[4..]).unwrap();
        assert!(matches!(
            request.kind,
            IpcMessageKind::FetchRequest(FetchParams { headers, .. })
                if headers.iter().any(|(name, value)| name == "X-Zero-Stream-Image" && value == "1")
        ));
        assert!(matches!(
            inflight.pending.get(&1),
            Some(InflightEntry {
                reply: InflightReply::StreamBytes { .. },
                ..
            })
        ));
    }

    #[test]
    fn ipc_preconnect_uses_head_and_discards_response() {
        let buf = SharedBuf(Arc::new(Mutex::new(Vec::new())));
        let mut outbound = PipeTransport::new(std::io::empty(), Box::new(buf.clone()) as Box<dyn Write + Send>);
        let mut next_id = 7_u64;
        let mut inflight = InflightIpcFetches::new();
        {
            let mut host = IpcAsyncFetchHost::new(&mut outbound, &mut next_id, &mut inflight);
            host.preconnect("https://cdn.example.test");
        }

        assert_eq!(next_id, 8);
        assert!(matches!(
            inflight.pending.get(&7),
            Some(InflightEntry {
                reply: InflightReply::Ignore,
                ..
            })
        ));
        let frame = buf.0.lock().unwrap();
        let payload_len = u32::from_le_bytes(frame[..4].try_into().unwrap()) as usize;
        assert_eq!(payload_len, frame.len() - 4);
        let request = zero_protocol::deserialize(&frame[4..]).unwrap();
        assert!(matches!(
            request.kind,
            IpcMessageKind::FetchRequest(FetchParams {
                request_id: 7,
                method,
                headers,
                body: None,
                ..
            }) if method == "HEAD" && headers.is_empty()
        ));
        drop(frame);
        let response = IpcMessage {
            id: 0,
            kind: IpcMessageKind::FetchResponse(FetchResponseParams {
                request_id: 7,
                status_code: 204,
                headers: Vec::new(),
                body: Vec::new(),
            }),
        };
        assert!(inflight.try_complete(&response));
        assert!(inflight.pending.is_empty());
    }

    #[test]
    fn ipc_dns_prefetch_uses_internal_method_and_discards_response() {
        let buf = SharedBuf(Arc::new(Mutex::new(Vec::new())));
        let mut outbound = PipeTransport::new(std::io::empty(), Box::new(buf.clone()) as Box<dyn Write + Send>);
        let mut next_id = 9_u64;
        let mut inflight = InflightIpcFetches::new();
        {
            let mut host = IpcAsyncFetchHost::new(&mut outbound, &mut next_id, &mut inflight);
            host.dns_prefetch("https://cdn.example.test");
        }

        let frame = buf.0.lock().unwrap();
        let request = zero_protocol::deserialize(&frame[4..]).unwrap();
        assert!(matches!(
            request.kind,
            IpcMessageKind::FetchRequest(FetchParams {
                request_id: 9,
                method,
                headers,
                body: None,
                ..
            }) if method == "DNS-PREFETCH" && headers.is_empty()
        ));
        drop(frame);
        assert!(matches!(
            inflight.pending.get(&9),
            Some(InflightEntry {
                reply: InflightReply::Ignore,
                ..
            })
        ));
    }

    #[test]
    fn concurrent_ipc_fetches_use_distinct_request_ids() {
        let buf = SharedBuf(Arc::new(Mutex::new(Vec::new())));
        let mut outbound = PipeTransport::new(std::io::empty(), Box::new(buf) as Box<dyn Write + Send>);
        let mut next_id = 10_u64;
        let mut inflight = InflightIpcFetches::new();
        let mut host = IpcAsyncFetchHost::new(&mut outbound, &mut next_id, &mut inflight);
        let _r1 = host.fetch_text("https://example.com/a.css");
        let _r2 = host.fetch_bytes("https://example.com/b.png");
        assert_eq!(inflight.pending.len(), 2);
        assert_eq!(next_id, 12);
    }

    #[test]
    fn stub_async_fetch_host_returns_immediate_error() {
        let mut host = StubAsyncFetchHost::default();
        let rx = host.fetch_text("https://example.com/x");
        assert!(rx.try_recv().unwrap().is_err());
    }
}
