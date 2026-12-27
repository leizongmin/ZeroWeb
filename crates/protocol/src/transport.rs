//! IPC 传输层 — 基于管道的实际进程间通信实现。
//!
//! 使用长度前缀的二进制帧协议，通过 `std::io::{Read, Write}` 实现 IPC 消息传输。
//! 适用于父子进程间的 stdio 管道通信，也可用于 TCP socket。

use std::io::{self, Read, Write};
use std::sync::Arc;

use crate::serialize;
use crate::{IpcChannel, IpcMessage, ProtocolError};

/// 消息帧的最大长度（64 MiB），防止恶意或错误数据导致内存爆炸。
///
/// Compositor 的 UI 上传和 present 回读可能携带整张物理像素位图；高 DPI
/// 窗口已超过旧的 16 MiB 上限。64 MiB 可容纳单张 4K RGBA 帧，同时保持有界分配。
/// media host 内联帧推送以本值为界（media.rs `MediaFrameParams` 契约——超限
/// 报 `MediaError{FrameTooLarge}`，不静默截断）。
pub const MAX_FRAME_SIZE: usize = 64 * 1024 * 1024;

fn validate_frame_size(len: usize) -> Result<(), ProtocolError> {
    if len > MAX_FRAME_SIZE {
        return Err(ProtocolError::Channel(format!(
            "帧过大: {len} 字节（上限 {MAX_FRAME_SIZE}）"
        )));
    }
    Ok(())
}

// ── 基于管道的传输 ──────────────────────────────────────────────

/// 基于管道的 IPC 传输实现。
///
/// 使用 4 字节长度前缀 + bincode 载荷的帧协议。
/// 任何实现了 `Read + Write` 的类型都可以作为底层传输。
pub struct PipeTransport<R: Read, W: Write> {
    reader: R,
    writer: W,
}

impl<R: Read, W: Write> PipeTransport<R, W> {
    /// 创建新的管道传输。
    pub fn new(reader: R, writer: W) -> Self {
        Self { reader, writer }
    }

    /// 发送原始字节帧（4 字节 LE 长度前缀 + 载荷）。
    ///
    /// 修复（perf learnings 2026-12-25 flip IPC 撕裂）：len 前缀与帧体**拼接后
    /// 单次 write_all**——原两次 write_all 之间存在撕裂窗口（compositor-publish
    /// 线程与主线程并发写同一管道时帧头/帧体交错，接收端 bincode 枚举 tag 错
    /// 位 → `tag for enum is not valid` → ipc reader terminated）。单次 write
    /// 在管道写入端仍非跨进程原子，但**消除了进程内多线程写交错窗口**（其余
    /// 写入方须同样走本函数）。
    fn send_frame(&mut self, data: &[u8]) -> Result<(), ProtocolError> {
        validate_frame_size(data.len())?;
        let len = data.len() as u32;
        let mut frame = Vec::with_capacity(4 + data.len());
        frame.extend_from_slice(&len.to_le_bytes());
        frame.extend_from_slice(data);
        self.writer
            .write_all(&frame)
            .map_err(|e| ProtocolError::Channel(format!("写入帧失败: {e}")))?;
        self.writer
            .flush()
            .map_err(|e| ProtocolError::Channel(format!("flush 失败: {e}")))?;
        trace_frame("W", data);
        Ok(())
    }

    /// 接收原始字节帧。
    fn recv_frame(&mut self) -> Result<Vec<u8>, ProtocolError> {
        let mut len_buf = [0u8; 4];
        self.reader
            .read_exact(&mut len_buf)
            .map_err(|e| ProtocolError::Channel(format!("读取帧头失败: {e}")))?;
        let len = u32::from_le_bytes(len_buf) as usize;
        validate_frame_size(len)?;
        let mut data = vec![0u8; len];
        self.reader
            .read_exact(&mut data)
            .map_err(|e| ProtocolError::Channel(format!("读取帧体失败: {e}")))?;
        trace_frame("R", &data);
        Ok(data)
    }
}

/// UnixStream 专用：读超时设置（阻塞 recv 的有界化）。滚动等高频调用在合成器
/// 重光栅负载下曾无限阻塞（真机：recv 永久卡死→滚动冻结），超时后调用方可恢复
/// （不销毁连接，迟到回复按 id 匹配跳过）。
#[cfg(unix)]
impl PipeTransport<std::os::unix::net::UnixStream, std::os::unix::net::UnixStream> {
    /// 设置读超时；`None` 恢复无限阻塞。
    pub fn set_read_timeout(
        &mut self,
        timeout: Option<std::time::Duration>,
    ) -> Result<(), ProtocolError> {
        self.reader
            .set_read_timeout(timeout)
            .map_err(|e| ProtocolError::Channel(format!("设置读超时失败: {e}")))
    }
}

/// S316 诊断：双侧逐帧 hex 序列插桩（env `ZW_IPC_TRACE=<file>` 门控，生产零开销）。
/// W = send_frame 写出（写侧视角），R = recv_frame 收到（读侧视角）——对照两序列
/// 定位流插入/丢失点（S315 victim 帧取证的后继，#0 家族确定性复现排查）。
/// 整行先组串再单次 write_all（O_APPEND）——防多进程/多线程 fmt 分片写交错污染日志。
fn trace_frame(dir: &str, data: &[u8]) {
    use std::io::Write as _;
    use std::sync::OnceLock;
    static TRACE_FILE: OnceLock<Option<std::fs::File>> = OnceLock::new();
    // 进程相对时间戳（ms）——wire 调用窗分布分析（load 窗归因）用
    static TRACE_T0: OnceLock<std::time::Instant> = OnceLock::new();
    let t0 = TRACE_T0.get_or_init(std::time::Instant::now);
    let file = TRACE_FILE.get_or_init(|| {
        let path = std::env::var("ZW_IPC_TRACE").ok()?;
        std::fs::OpenOptions::new().create(true).append(true).open(path).ok()
    });
    let Some(file) = file else { return };
    let mut file = file; // &mut via &Option<File> -> need clone-free: use reborrow trick below
    let mut line = format!(
        "{} {} tid={} t={} len={}",
        dir,
        std::process::id(),
        std::thread::current().name().unwrap_or("?"),
        t0.elapsed().as_millis(),
        data.len()
    );
    // 只记录首 48 字节（id/variant/长度前缀区——S315 victim 签名所在），降低追踪开销
    // 以免完全压制竞态窗口（S316 实测全帧 hex 追踪下 0/11 复现）。
    let head = data.len().min(48);
    for b in &data[..head] {
        line.push_str(&format!("{b:02x}"));
    }
    if head < data.len() {
        line.push('\u{2026}');
    }
    line.push('\n');
    let _ = file.write_all(line.as_bytes());
}

/// 判断通道错误消息是否表示 IPC 对端已断开（管道关闭 / Broken pipe）。
pub fn is_disconnected_channel_message(message: &str) -> bool {
    let m = message.to_ascii_lowercase();
    m.contains("failed to fill whole buffer")
        || m.contains("unexpected end of file")
        || m.contains("broken pipe")
        || m.contains("connection reset")
        || m.contains("connection aborted")
        || m.contains("os error 109")
        || m.contains("os error 232")
        || m.contains("os error 54")
        || m.contains("os error 10053")
        || m.contains("os error 10054")
        || m.contains("管道已结束")
        || m.contains("管道正在被关闭")
        || m.contains("ipc 通道已关闭")
        || m.contains("通道已关闭")
}

impl<R: Read, W: Write> IpcChannel for PipeTransport<R, W> {
    fn send(&mut self, msg: IpcMessage) -> Result<(), ProtocolError> {
        let data = serialize::serialize(&msg)?;
        self.send_frame(&data)
    }

    fn recv(&mut self) -> Result<IpcMessage, ProtocolError> {
        let data = self.recv_frame()?;
        serialize::deserialize(&data).map_err(|e| {
            // S78 诊断：帧完整但载荷反序列化失败 = 流内混入异质字节（stdout 污染，
            // S12 同病）。转储帧头文本定位污染源（cap 256B 防大帧刷屏）。
            let cap = data.len().min(256);
            let hex: Vec<String> = data[..cap].iter().map(|b| format!("{b:02x}")).collect();
            eprintln!(
                "[zero-protocol/ipc] frame deserialize failed: {e}; len={} hex={}",
                data.len(),
                hex.join("")
            );
            e
        })
    }

    fn try_recv(&mut self) -> Result<Option<IpcMessage>, ProtocolError> {
        // 管道传输不支持非阻塞读取
        Err(ProtocolError::Channel("PipeTransport 不支持非阻塞接收".into()))
    }

    fn close(&mut self) {
        // 管道在 Drop 时自动关闭
    }
}

/// 从标准 I/O 构建管道传输，用于子进程端。
///
/// 子进程通过 stdin/stdout 与父进程通信。
pub fn stdio_transport() -> Result<PipeTransport<io::Stdin, io::Stdout>, ProtocolError> {
    Ok(PipeTransport::new(io::stdin(), io::stdout()))
}

/// Creates a bidirectional protocol transport from an Android-owned socket FD.
///
/// Kotlin must call `ParcelFileDescriptor.detachFd()` before crossing JNI. This
/// function consumes that ownership and closes the descriptor when the returned
/// transport is dropped.
#[cfg(target_os = "android")]
pub fn android_socket_transport_from_fd(
    fd: std::os::unix::io::RawFd,
) -> Result<PipeTransport<std::os::unix::net::UnixStream, std::os::unix::net::UnixStream>, ProtocolError> {
    use std::os::unix::io::FromRawFd;

    if fd < 0 {
        return Err(ProtocolError::Channel(
            "Android socket FD must be non-negative".to_string(),
        ));
    }

    // SAFETY: `detachFd()` transfers sole ownership to native code. The cloned
    // write stream owns a dup; both descriptors are released with the transport.
    let reader = unsafe { std::os::unix::net::UnixStream::from_raw_fd(fd) };
    let writer = reader
        .try_clone()
        .map_err(|error| ProtocolError::Channel(format!("duplicate Android socket FD failed: {error}")))?;
    Ok(PipeTransport::new(reader, writer))
}

// ── 共享内存通道（测试和同进程模拟）──────────────────────────────

/// 共享消息队列（VecDeque 实现 FIFO 语义）。
type SharedQueue = Arc<std::sync::Mutex<std::collections::VecDeque<IpcMessage>>>;

/// 基于 `Arc<Mutex<Vec>>` 的内存 IPC 通道，用于测试和同进程多线程模拟。
pub struct SharedMemoryChannel {
    inbox: SharedQueue,
    peer_inbox: SharedQueue,
}

impl SharedMemoryChannel {
    /// 创建新通道。
    pub fn new(inbox: SharedQueue, peer_inbox: SharedQueue) -> Self {
        Self { inbox, peer_inbox }
    }
}

impl IpcChannel for SharedMemoryChannel {
    fn send(&mut self, msg: IpcMessage) -> Result<(), ProtocolError> {
        self.peer_inbox
            .lock()
            .map_err(|e| ProtocolError::Channel(format!("锁失败: {e}")))?
            .push_back(msg);
        Ok(())
    }

    fn recv(&mut self) -> Result<IpcMessage, ProtocolError> {
        let mut inbox = self
            .inbox
            .lock()
            .map_err(|e| ProtocolError::Channel(format!("锁失败: {e}")))?;
        inbox
            .pop_front()
            .ok_or_else(|| ProtocolError::Channel("没有可用消息".into()))
    }

    fn try_recv(&mut self) -> Result<Option<IpcMessage>, ProtocolError> {
        let mut inbox = self
            .inbox
            .lock()
            .map_err(|e| ProtocolError::Channel(format!("锁失败: {e}")))?;
        Ok(inbox.pop_front())
    }

    fn close(&mut self) {
        if let Ok(mut v) = self.inbox.lock() {
            v.clear();
        }
    }
}

/// 创建一对通过共享内存连接的 IPC 通道。
///
/// 返回 `(client, server)`，client 发送的消息 server 可接收，反之亦然。
/// 适用于测试和同进程内的多线程通信模拟。
pub fn shared_channel_pair() -> (SharedMemoryChannel, SharedMemoryChannel) {
    let a_inbox: SharedQueue = Arc::new(std::sync::Mutex::new(std::collections::VecDeque::new()));
    let b_inbox: SharedQueue = Arc::new(std::sync::Mutex::new(std::collections::VecDeque::new()));

    let a = SharedMemoryChannel::new(a_inbox.clone(), b_inbox.clone());
    let b = SharedMemoryChannel::new(b_inbox, a_inbox);

    (a, b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::IpcMessageKind;

    /// 测试帧协议的基本序列化/反序列化。
    #[test]
    fn test_frame_roundtrip() {
        let msg = IpcMessage {
            id: 42,
            kind: IpcMessageKind::Heartbeat,
        };

        let serialized = serialize::serialize(&msg).unwrap();
        let mut pipe = Vec::new();

        // 写入帧
        let len = serialized.len() as u32;
        pipe.write_all(&len.to_le_bytes()).unwrap();
        pipe.write_all(&serialized).unwrap();

        // 读回帧
        let mut reader = &pipe[..];
        let mut len_buf = [0u8; 4];
        reader.read_exact(&mut len_buf).unwrap();
        let read_len = u32::from_le_bytes(len_buf) as usize;
        let mut data = vec![0u8; read_len];
        reader.read_exact(&mut data).unwrap();

        let decoded: IpcMessage = serialize::deserialize(&data).unwrap();
        assert_eq!(decoded.id, 42);
        assert!(matches!(decoded.kind, IpcMessageKind::Heartbeat));
    }

    /// 测试 PipeTransport 读写往返。
    #[test]
    fn test_pipe_transport_roundtrip() {
        let msg = IpcMessage {
            id: 1,
            kind: IpcMessageKind::Ok,
        };

        let serialized = serialize::serialize(&msg).unwrap();
        let mut write_buf = Vec::new();
        let len = serialized.len() as u32;
        write_buf.write_all(&len.to_le_bytes()).unwrap();
        write_buf.write_all(&serialized).unwrap();

        let mut transport = PipeTransport::new(&write_buf[..], io::empty());
        let received = transport.recv().unwrap();
        assert_eq!(received.id, 1);
        assert!(matches!(received.kind, IpcMessageKind::Ok));
    }

    /// 测试 PipeTransport 发送。
    #[test]
    fn test_pipe_transport_send() {
        let mut output = Vec::new();
        {
            let mut transport = PipeTransport::new(io::empty(), &mut output);
            transport
                .send(IpcMessage {
                    id: 99,
                    kind: IpcMessageKind::Heartbeat,
                })
                .unwrap();
        }
        // 验证输出不为空（4 字节头 + 载荷）
        assert!(output.len() > 4);
        let len = u32::from_le_bytes(output[..4].try_into().unwrap()) as usize;
        assert_eq!(output.len(), 4 + len);
    }

    /// 指针锁定两消息序列化往返（pointerlock-compat M3 s3 契约面——协议漂移门）。
    #[test]
    fn test_pointer_lock_messages_roundtrip() {
        let input = IpcMessage {
            id: 1,
            kind: IpcMessageKind::PointerLockInput(super::super::message::PointerLockInputParams {
                phase: super::super::message::PointerLockInputPhase::Move,
                x: 12.5,
                y: -3.25,
            }),
        };
        let decoded: IpcMessage = serialize::deserialize(&serialize::serialize(&input).unwrap()).unwrap();
        assert_eq!(decoded.id, 1);
        match decoded.kind {
            IpcMessageKind::PointerLockInput(params) => {
                assert_eq!(params.phase, super::super::message::PointerLockInputPhase::Move);
                assert_eq!(params.x, 12.5);
                assert_eq!(params.y, -3.25);
            }
            other => panic!("unexpected kind: {other:?}"),
        }
        let changed = IpcMessage {
            id: 2,
            kind: IpcMessageKind::PointerLockChanged(super::super::message::PointerLockChangedParams { locked: true }),
        };
        let decoded: IpcMessage = serialize::deserialize(&serialize::serialize(&changed).unwrap()).unwrap();
        match decoded.kind {
            IpcMessageKind::PointerLockChanged(params) => assert!(params.locked),
            other => panic!("unexpected kind: {other:?}"),
        }
        // s4：UA 手势释放相位（桌面 Esc → renderer exitPointerLock 语义）。
        let exit = IpcMessage {
            id: 3,
            kind: IpcMessageKind::PointerLockInput(super::super::message::PointerLockInputParams {
                phase: super::super::message::PointerLockInputPhase::Exit,
                x: 0.0,
                y: 0.0,
            }),
        };
        let decoded: IpcMessage = serialize::deserialize(&serialize::serialize(&exit).unwrap()).unwrap();
        match decoded.kind {
            IpcMessageKind::PointerLockInput(params) => {
                assert_eq!(params.phase, super::super::message::PointerLockInputPhase::Exit);
            }
            other => panic!("unexpected kind: {other:?}"),
        }
    }

    /// 测试共享内存通道对双向通信。
    #[test]
    fn test_shared_channel_pair_bidirectional() {
        let (mut a, mut b) = shared_channel_pair();

        let msg_a = IpcMessage {
            id: 10,
            kind: IpcMessageKind::Heartbeat,
        };
        a.send(msg_a).unwrap();

        let received = b.recv().unwrap();
        assert_eq!(received.id, 10);
        assert!(matches!(received.kind, IpcMessageKind::Heartbeat));

        // 反向
        let msg_b = IpcMessage {
            id: 20,
            kind: IpcMessageKind::Ok,
        };
        b.send(msg_b).unwrap();

        let received = a.recv().unwrap();
        assert_eq!(received.id, 20);
        assert!(matches!(received.kind, IpcMessageKind::Ok));
    }

    /// 测试共享通道 try_recv 在无消息时返回 None。
    #[test]
    fn test_shared_channel_try_recv_empty() {
        let (mut a, _b) = shared_channel_pair();
        let result = a.try_recv().unwrap();
        assert!(result.is_none());
    }

    /// 测试共享通道 recv 在无消息时返回错误。
    #[test]
    fn test_shared_channel_recv_empty_error() {
        let (mut a, _b) = shared_channel_pair();
        assert!(a.recv().is_err());
    }

    /// 测试帧大小超过限制时报错。
    #[test]
    fn test_frame_too_large() {
        let mut huge_buf = Vec::new();
        let huge_len: u32 = (MAX_FRAME_SIZE + 1) as u32;
        huge_buf.write_all(&huge_len.to_le_bytes()).unwrap();
        huge_buf.extend_from_slice(&[0u8; 64]); // 不需要真的分配 16MB+

        let mut transport = PipeTransport::new(&huge_buf[..], io::empty());
        let result = transport.recv();
        assert!(result.is_err());
        if let Err(ProtocolError::Channel(msg)) = result {
            assert!(msg.contains("帧过大"), "实际消息: {msg}");
        } else {
            panic!("期望 Channel 错误");
        }
    }

    #[test]
    fn compositor_ui_frame_above_legacy_limit_is_accepted() {
        const OBSERVED_COMPOSITOR_FRAME_SIZE: usize = 21_797_029;

        let payload = vec![0; OBSERVED_COMPOSITOR_FRAME_SIZE];
        let mut transport = PipeTransport::new(io::empty(), io::sink());
        transport.send_frame(&payload).unwrap();
        validate_frame_size(MAX_FRAME_SIZE).unwrap();
        assert!(validate_frame_size(MAX_FRAME_SIZE + 1).is_err());
    }

    /// 测试通道关闭后清空 inbox。
    #[test]
    fn test_close_clears_inbox() {
        let (mut a, mut b) = shared_channel_pair();
        b.send(IpcMessage {
            id: 1,
            kind: IpcMessageKind::Ok,
        })
        .unwrap();
        assert!(a.try_recv().unwrap().is_some());
        a.close();
        assert!(a.try_recv().unwrap().is_none());
    }

    /// 测试多消息发送（栈序 LIFO）。
    #[test]
    fn test_message_ordering() {
        let (mut a, mut b) = shared_channel_pair();
        for i in 0..5 {
            a.send(IpcMessage {
                id: i,
                kind: IpcMessageKind::Heartbeat,
            })
            .unwrap();
        }
        // VecDeque push_back/pop_front → FIFO
        for i in 0..5 {
            let msg = b.recv().unwrap();
            assert_eq!(msg.id, i);
        }
    }

    /// 测试 PipeTransport try_recv 返回不支持错误。
    #[test]
    fn test_pipe_try_recv_unsupported() {
        let mut transport = PipeTransport::new(io::empty(), Vec::new());
        let result = transport.try_recv();
        assert!(result.is_err());
        if let Err(ProtocolError::Channel(msg)) = result {
            assert!(msg.contains("不支持非阻塞"));
        }
    }

    #[test]
    fn disconnected_channel_message_detection() {
        assert!(is_disconnected_channel_message(
            "flush 失败: 管道正在被关闭。 (os error 232)"
        ));
        assert!(is_disconnected_channel_message(
            "写入帧体失败: 管道已结束。 (os error 109)"
        ));
        assert!(!is_disconnected_channel_message("帧过大: 999 字节"));
    }

    /// P100：图片批上限必须低于 transport 帧上限——单批消息（载荷 ≤ 批上限加
    /// 信封开销）才能通过 validate_frame_size；常量漂移会让生产端拆出的每一批
    /// 都在消费端被整帧拒绝，回到图片永久空白。
    #[allow(clippy::assertions_on_constants)] // 跨常量不变式钉版：两侧任一漂移即失败
    #[test]
    fn paint_batch_cap_below_transport_frame_limit() {
        assert!(
            crate::paint_snapshot::MAX_PAINT_IMAGE_BATCH_BYTES < MAX_FRAME_SIZE,
            "MAX_PAINT_IMAGE_BATCH_BYTES ({}) 必须小于帧上限 {MAX_FRAME_SIZE}",
            crate::paint_snapshot::MAX_PAINT_IMAGE_BATCH_BYTES
        );
    }
}
