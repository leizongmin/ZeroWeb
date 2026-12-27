//! C2 集成测试：spawn zero-compositor 进程，验证帧提交 → 双缓冲 → 确认回执。

use std::process::{ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Mutex;

use zero_protocol::message::{IpcMessage, IpcMessageKind};
use zero_protocol::paint_snapshot::{IpcColor, IpcFill, IpcImage, IpcImagePayload, IpcRect, PaintSnapshotParams};
use zero_protocol::transport::PipeTransport;
use zero_protocol::{IpcChannel, ProcessRole, child_process_args};

static COMPOSITOR_TEST_ENV: Mutex<()> = Mutex::new(());

/// RAII 包装：所有退出路径（含断言 panic）都 kill + wait 子进程；并持有 env 锁避免并行竞态。
struct CompositorProcess {
    child: std::process::Child,
    _env_lock: std::sync::MutexGuard<'static, ()>,
}

impl Drop for CompositorProcess {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn make_frame(viewport_w: u32, viewport_h: u32, color: [u8; 4]) -> PaintSnapshotParams {
    make_frame_with_dirty(viewport_w, viewport_h, color, Vec::new())
}

fn make_frame_with_dirty(
    viewport_w: u32,
    viewport_h: u32,
    color: [u8; 4],
    dirty_rects: Vec<IpcRect>,
) -> PaintSnapshotParams {
    PaintSnapshotParams {
        viewport_width: viewport_w,
        viewport_height: viewport_h,
        document_height: viewport_h as f32,
        fills: vec![IpcFill {
            rect: IpcRect {
                x: 0.0,
                y: 0.0,
                width: viewport_w as f32,
                height: viewport_h as f32,
            },
            color: IpcColor {
                r: color[0],
                g: color[1],
                b: color[2],
                a: color[3],
            },
        }],
        dirty_rects,
        ..Default::default()
    }
}

fn spawn_compositor() -> (PipeTransport<ChildStdout, ChildStdin>, CompositorProcess) {
    // 多数 IPC 用例经 get_frame CPU 读回；关闭 fd 导出避免与 inline/mailbox 路径竞态。
    spawn_compositor_with_env(&[("ZW_COMPOSITOR_GPU_TEXTURE_EXPORT", "0")])
}

/// 全默认 GPU 链路（含 dma-buf fd 导出）。
#[cfg(target_os = "linux")]
fn spawn_compositor_gpu_dmabuf() -> (PipeTransport<ChildStdout, ChildStdin>, CompositorProcess) {
    // `ZW_BROWSER_GPU_DMABUF_IMPORT` 经 `spawn_compositor_with_env` 在持锁内设为 "1"——
    // 该 env 同时驱动**测试进程**内 `resolve_compositor_frame_delivery_fenced` 的 Dmabuf
    // vs Rgba 分支（frame_shm.rs `browser_gpu_dmabuf_import_enabled()`），故须在
    // `COMPOSITOR_TEST_ENV` 锁内改进程 env，避免与本 crate 其它并行测 / frame_shm 测竞态
    // （曾因此 PoisonError 级联致 8 测级联失败——见 R3275 调查）。
    spawn_compositor_with_env(&[
        ("ZW_COMPOSITOR_GPU", "1"),
        ("ZW_COMPOSITOR_GPU_IMAGE", "1"),
        ("ZW_COMPOSITOR_GPU_TEXTURE_EXPORT", "1"),
        ("ZW_BROWSER_GPU_DMABUF_IMPORT", "1"),
        ("ZW_COMPOSITOR_SCROLL_TRANSFORM", "0"),
    ])
}

fn spawn_compositor_with_env(
    extra_env: &[(&str, &str)],
) -> (PipeTransport<ChildStdout, ChildStdin>, CompositorProcess) {
    let env_lock = COMPOSITOR_TEST_ENV.lock().unwrap_or_else(|error| error.into_inner());

    let mut env: Vec<(&str, &str)> = vec![
        ("ZW_COMPOSITOR_GPU", "0"),
        ("ZW_COMPOSITOR_GPU_IMAGE", "0"),
        ("ZW_COMPOSITOR_GPU_TEXTURE_EXPORT", "0"),
        // get_frame 默认走 CPU RGBA 读回——测试进程（Browser 侧）禁用 dma-buf 导入解析，
        // 除非 gpu_dmabuf 专用 helper 经 extra_env 显式覆盖为 "1"。
        ("ZW_BROWSER_GPU_DMABUF_IMPORT", "0"),
    ];
    for (key, value) in extra_env {
        if let Some(slot) = env.iter_mut().find(|(k, _)| *k == *key) {
            *slot = (key, value);
        } else {
            env.push((key, value));
        }
    }

    // `ZW_BROWSER_GPU_DMABUF_IMPORT` 同时驱动**测试进程**（非 compositor 子进程）内
    // `resolve_compositor_frame_delivery_fenced` 的 Dmabuf vs Rgba 分支——它在锁内
    // 同步改进程 env，使子进程 spawn 与后续 get_frame_delivery 解析读到一致值
    // （避免与本 crate 其它并行测 / frame_shm.rs 的 serial 测竞态级联 PoisonError）。
    let import_value = env
        .iter()
        .find(|(k, _)| *k == "ZW_BROWSER_GPU_DMABUF_IMPORT")
        .map(|(_, v)| *v)
        .unwrap_or("0");
    // SAFETY: 测试进程 env，持 `COMPOSITOR_TEST_ENV` 锁期间无竞态。
    unsafe {
        std::env::set_var("ZW_BROWSER_GPU_DMABUF_IMPORT", import_value);
    }

    let bin = env!("CARGO_BIN_EXE_zero-compositor");
    #[allow(clippy::zombie_processes)]
    let mut cmd = Command::new(bin);
    cmd.args(child_process_args(ProcessRole::Compositor, 1))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    for (k, v) in &env {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().expect("spawn compositor");
    let stdout = child.stdout.take().expect("stdout");
    let stdin = child.stdin.take().expect("stdin");
    (
        PipeTransport::new(stdout, stdin),
        CompositorProcess {
            child,
            _env_lock: env_lock,
        },
    )
}

fn submit_frame(
    transport: &mut impl IpcChannel,
    request_id: u64,
    surface_id: u64,
    navigation_epoch: u64,
    frame_id: u64,
    frame: PaintSnapshotParams,
) -> (u64, u64, u64) {
    transport
        .send(IpcMessage {
            id: request_id,
            kind: IpcMessageKind::CompositorFrame {
                surface_id,
                navigation_epoch,
                frame_id,
                paint: Box::new(frame),
            },
        })
        .expect("send frame");

    let resp: IpcMessage = transport.recv().expect("recv result");
    assert_eq!(resp.id, request_id, "回执 id 应与请求一致");
    match resp.kind {
        IpcMessageKind::CompositorFrameResult {
            surface_id,
            navigation_epoch,
            frame_id,
        } => (surface_id, navigation_epoch, frame_id),
        other => panic!("意外消息: {other:?}"),
    }
}

struct FrameData {
    surface_id: u64,
    navigation_epoch: u64,
    frame_id: u64,
    width: u32,
    height: u32,
    rgba: Vec<u8>,
    scroll_x: f32,
    scroll_y: f32,
}

fn get_frame(
    transport: &mut impl IpcChannel,
    request_id: u64,
    surface_id: u64,
    navigation_epoch: u64,
    frame_id: u64,
) -> FrameData {
    transport
        .send(IpcMessage {
            id: request_id,
            kind: IpcMessageKind::GetCompositorFrame {
                surface_id,
                navigation_epoch,
                frame_id,
            },
        })
        .expect("send get frame");
    let resp: IpcMessage = transport.recv().expect("recv frame data");
    assert_eq!(resp.id, request_id, "帧数据 id 应与请求一致");
    match resp.kind {
        IpcMessageKind::CompositorFrameData {
            surface_id,
            navigation_epoch,
            frame_id,
            width,
            height,
            rgba,
            shm_name,
            scroll_x,
            scroll_y,
            gpu_image,
            ..
        } => {
            let rgba = zero_protocol::resolve_compositor_frame_rgba(width, height, rgba, shm_name, gpu_image)
                .expect("resolve compositor frame rgba");
            FrameData {
                surface_id,
                navigation_epoch,
                frame_id,
                width,
                height,
                rgba,
                scroll_x,
                scroll_y,
            }
        }
        other => panic!("意外消息: {other:?}"),
    }
}

/// Browser dma-buf 导入路径：经 `resolve_compositor_frame_delivery_fenced` 解析。
#[cfg(target_os = "linux")]
fn get_frame_delivery(
    transport: &mut impl IpcChannel,
    request_id: u64,
    surface_id: u64,
    navigation_epoch: u64,
    frame_id: u64,
) -> (u32, u32, zero_protocol::CompositorResolvedFrame) {
    transport
        .send(IpcMessage {
            id: request_id,
            kind: IpcMessageKind::GetCompositorFrame {
                surface_id,
                navigation_epoch,
                frame_id,
            },
        })
        .expect("send get frame");
    let resp: IpcMessage = transport.recv().expect("recv frame data");
    assert_eq!(resp.id, request_id, "帧数据 id 应与请求一致");
    match resp.kind {
        IpcMessageKind::CompositorFrameData {
            width,
            height,
            rgba,
            shm_name,
            gpu_image,
            ..
        } => {
            let resolved = zero_protocol::resolve_compositor_frame_delivery_fenced(
                width,
                height,
                rgba,
                shm_name,
                gpu_image,
                Some(frame_id),
            )
            .expect("resolve delivery");
            (width, height, resolved)
        }
        other => panic!("意外消息: {other:?}"),
    }
}

#[test]
fn compositor_accepts_frames_and_confirms() {
    let (mut transport, _comp) = spawn_compositor();

    // 发两帧，验证双缓冲连续确认
    for i in 1..=2u64 {
        let frame = make_frame(640, 480, [255, 0, 0, 255]);
        assert_eq!(submit_frame(&mut transport, i, 7, 3, i, frame), (7, 3, i));
    }

    // 拉取最新帧：纯红 fill 帧 → front 像素应为红色
    let frame = get_frame(&mut transport, 100, 7, 3, 2);
    assert_eq!(frame.surface_id, 7);
    assert_eq!(frame.navigation_epoch, 3);
    assert_eq!(frame.frame_id, 2, "应是最新帧（第 2 帧）");
    assert_eq!((frame.width, frame.height), (640, 480));
    assert_eq!(frame.rgba.len(), (640 * 480 * 4) as usize, "帧像素完整");
    assert_eq!(&frame.rgba[..4], &[255, 0, 0, 255], "首像素应为纯红");
    let last = &frame.rgba[frame.rgba.len() - 4..];
    assert_eq!(last, &[255, 0, 0, 255], "末像素应为纯红");
}

#[test]
fn compositor_retains_image_payload_across_frames() {
    assert_compositor_retains_image_payload(&[]);
}

#[test]
fn compositor_gpu_retains_image_payload_across_frames() {
    assert_compositor_retains_image_payload(&[("ZW_COMPOSITOR_GPU", "1"), ("ZW_COMPOSITOR_GPU_TEXTURE_EXPORT", "0")]);
}

fn assert_compositor_retains_image_payload(extra_env: &[(&str, &str)]) {
    let (mut transport, _comp) = spawn_compositor_with_env(extra_env);
    let image = IpcImage {
        rect: IpcRect {
            x: 0.0,
            y: 0.0,
            width: 8.0,
            height: 8.0,
        },
        image_key: 44,
        clip: None,
    };
    let first = PaintSnapshotParams {
        viewport_width: 8,
        viewport_height: 8,
        document_height: 8.0,
        images: vec![image.clone()],
        image_payloads: vec![IpcImagePayload {
            image_key: 44,
            width: 1,
            height: 1,
            rgba: vec![255, 0, 0, 255],
        }],
        ..Default::default()
    };
    submit_frame(&mut transport, 1, 88, 1, 1, first);
    let first_pixels = get_frame(&mut transport, 2, 88, 1, 1);
    assert_eq!(&first_pixels.rgba[..4], &[255, 0, 0, 255]);

    let second = PaintSnapshotParams {
        viewport_width: 8,
        viewport_height: 8,
        document_height: 8.0,
        images: vec![image],
        ..Default::default()
    };
    submit_frame(&mut transport, 3, 88, 1, 2, second);
    let second_pixels = get_frame(&mut transport, 4, 88, 1, 2);
    assert_eq!(&second_pixels.rgba[..4], &[255, 0, 0, 255]);
}

/// P100-F1（真实合成器进程）：超限页像素经 ImagePayloadBatch 先于帧到达。
/// compositor 发布模式下帧载荷置空、像素拆批先行；surface 尚未由帧创建时批挂起，
/// 同 epoch 帧到达时注入并参与光栅化；epoch 不匹配的批随帧失效丢弃。
#[test]
fn image_batch_before_frame_injects_pixels_and_stale_epoch_drops() {
    let (mut transport, _comp) = spawn_compositor();
    let image = IpcImage {
        rect: IpcRect {
            x: 0.0,
            y: 0.0,
            width: 8.0,
            height: 8.0,
        },
        image_key: 44,
        clip: None,
    };

    // 批先于帧上线：surface 7 尚不存在，批必须挂起而非丢弃。
    transport
        .send(IpcMessage {
            id: 1,
            kind: IpcMessageKind::ImagePayloadBatch {
                surface_id: Some(7),
                navigation_epoch: 1,
                payloads: vec![IpcImagePayload {
                    image_key: 44,
                    width: 1,
                    height: 1,
                    rgba: vec![255, 0, 0, 255],
                }],
            },
        })
        .expect("send image batch");
    let resp: IpcMessage = transport.recv().expect("recv batch ack");
    assert_eq!(resp.id, 1);
    assert!(
        matches!(resp.kind, IpcMessageKind::Ok),
        "批应由 compositor 确认: {resp:?}"
    );

    // 同 epoch 帧到达（载荷为空——m1 拆批语义），光栅化应消费挂起批像素。
    let frame = PaintSnapshotParams {
        viewport_width: 8,
        viewport_height: 8,
        document_height: 8.0,
        images: vec![image.clone()],
        image_payloads: Vec::new(),
        ..Default::default()
    };
    assert_eq!(submit_frame(&mut transport, 2, 7, 1, 1, frame), (7, 1, 1));
    let pixels = get_frame(&mut transport, 3, 7, 1, 1);
    assert_eq!(&pixels.rgba[..4], &[255, 0, 0, 255], "批像素应出现在合成输出");

    // 过期批（epoch 2）对后续 epoch 3 的帧必须失效：图像区不得出现批像素。
    transport
        .send(IpcMessage {
            id: 4,
            kind: IpcMessageKind::ImagePayloadBatch {
                surface_id: Some(7),
                navigation_epoch: 2,
                payloads: vec![IpcImagePayload {
                    image_key: 44,
                    width: 1,
                    height: 1,
                    rgba: vec![0, 255, 0, 255],
                }],
            },
        })
        .expect("send stale image batch");
    let resp: IpcMessage = transport.recv().expect("recv stale batch ack");
    assert_eq!(resp.id, 4);
    assert!(
        matches!(resp.kind, IpcMessageKind::Ok),
        "过期批同样确认后按 epoch 失效: {resp:?}"
    );

    let frame3 = PaintSnapshotParams {
        viewport_width: 8,
        viewport_height: 8,
        document_height: 8.0,
        images: vec![image],
        ..Default::default()
    };
    assert_eq!(submit_frame(&mut transport, 5, 7, 3, 3, frame3), (7, 3, 3));
    let pixels3 = get_frame(&mut transport, 6, 7, 3, 3);
    // epoch 3 切换导航世代清空 image_cache，过期批不得注入——图像区回落到
    // 未解码像素，绝不能出现批里的纯绿。
    assert_ne!(
        &pixels3.rgba[..4],
        &[0, 255, 0, 255],
        "过期批像素不得出现在新 epoch 帧的合成输出"
    );
}

/// S3：部分 dirty 帧经 compositor 进程 copy_front + 区域重绘，区外像素保留。
#[test]
fn compositor_partial_dirty_preserves_pixels_outside_region() {
    let (mut transport, _comp) = spawn_compositor_with_env(&[("ZW_COMPOSITOR_SCROLL_TRANSFORM", "0")]);
    let w = 100u32;
    let h = 80u32;

    assert_eq!(
        submit_frame(&mut transport, 1, 5, 1, 1, make_frame(w, h, [0, 0, 255, 255]),),
        (5, 1, 1)
    );

    assert_eq!(
        submit_frame(
            &mut transport,
            2,
            5,
            1,
            2,
            make_frame_with_dirty(
                w,
                h,
                [255, 0, 0, 255],
                vec![IpcRect {
                    x: 0.0,
                    y: 0.0,
                    width: 40.0,
                    height: 40.0,
                }],
            ),
        ),
        (5, 1, 2)
    );

    let frame = get_frame(&mut transport, 3, 5, 1, 2);
    assert_eq!(&frame.rgba[..4], &[255, 0, 0, 255], "dirty 内应为红");
    let outside = ((40 * w + 60) * 4) as usize;
    assert_eq!(frame.rgba[outside], 0, "dirty 外 R 应保留蓝");
    assert_eq!(frame.rgba[outside + 2], 255, "dirty 外 B 应保留蓝");
}

/// T60/TV-2 接线（真实合成器进程）：IPC 小数脏区端到端重绘——脏区
/// (8.0, 8.0, 20.6, 16.4) 归一为 [7,30)×[7,26)，(29,24) 位于 trunc 边界
/// （[8,28)×[8,24)）之外、归一区域之内，(7,7) 为 1px 墨迹外扩角点，两者都必须
/// 被重绘。CPU 链路经 `rasterize_into_back` 内部归一（该入口另有变异证红单测
/// `partial_dirty_fractional_rect_entry_wiring_repaints_normalized_region`）；
/// lib.rs→GPU 臂的归一接线由 scissor floor/ceil 修复与
/// `gpu_partial_matches_cpu_region_render` 两臂同区域契约纵深覆盖。
#[test]
fn compositor_partial_dirty_fractional_rect_entry_wiring_repaints_normalized_region() {
    let (mut transport, _comp) = spawn_compositor_with_env(&[("ZW_COMPOSITOR_SCROLL_TRANSFORM", "0")]);
    let w = 64u32;
    let h = 64u32;

    assert_eq!(
        submit_frame(&mut transport, 1, 6, 1, 1, make_frame(w, h, [0, 0, 255, 255])),
        (6, 1, 1)
    );
    assert_eq!(
        submit_frame(
            &mut transport,
            2,
            6,
            1,
            2,
            make_frame_with_dirty(
                w,
                h,
                [255, 0, 0, 255],
                vec![IpcRect {
                    x: 8.0,
                    y: 8.0,
                    width: 20.6,
                    height: 16.4,
                }],
            ),
        ),
        (6, 1, 2)
    );

    let frame = get_frame(&mut transport, 3, 6, 1, 2);
    let pixel = |x: u32, y: u32| -> (u8, u8, u8) {
        let off = ((y * w + x) * 4) as usize;
        (frame.rgba[off], frame.rgba[off + 1], frame.rgba[off + 2])
    };
    assert_eq!(pixel(29, 24), (255, 0, 0), "ceil 边像素 (29,24) 应被归一后重绘");
    assert_eq!(pixel(7, 7), (255, 0, 0), "1px 墨迹外扩角点 (7,7) 应被重绘");
    assert_eq!(pixel(5, 5), (0, 0, 255), "归一区域外应保留旧帧蓝");
    assert_eq!(pixel(31, 27), (0, 0, 255), "归一区域外应保留旧帧蓝");
}

/// C3：`ZW_COMPOSITOR_GPU=1` 时 compositor 进程内 GPU 光栅化（不可用时与 CPU 同路径回退）。
#[test]
fn compositor_gpu_path_produces_expected_fill() {
    let (mut transport, _comp) =
        spawn_compositor_with_env(&[("ZW_COMPOSITOR_GPU", "1"), ("ZW_COMPOSITOR_GPU_TEXTURE_EXPORT", "0")]);
    assert_eq!(
        submit_frame(&mut transport, 1, 9, 1, 1, make_frame(64, 64, [255, 0, 0, 255]),),
        (9, 1, 1)
    );
    let frame = get_frame(&mut transport, 2, 9, 1, 1);
    assert_eq!(&frame.rgba[..4], &[255, 0, 0, 255]);
}

/// P2-8（真实合成器进程）：GPU 光栅模式下半透明 fill 由 GPU 直接渲染
/// （顶点 alpha 通道，shader 输出 color.a × 覆盖率）——像素为半透明混合结果
/// （128-alpha 红 over 黑底：0.5×红 → sRGB 编码 R<255，而非不透明 255）。
#[test]
fn compositor_gpu_semitransparent_renders_correctly() {
    let (mut transport, _comp) =
        spawn_compositor_with_env(&[("ZW_COMPOSITOR_GPU", "1"), ("ZW_COMPOSITOR_GPU_TEXTURE_EXPORT", "0")]);
    assert_eq!(
        submit_frame(&mut transport, 1, 9, 2, 1, make_frame(64, 64, [128, 0, 0, 128]),),
        (9, 2, 1)
    );
    let frame = get_frame(&mut transport, 2, 9, 2, 1);
    let center = ((32 * 64 + 32) * 4) as usize;
    assert!(
        (128..255).contains(&frame.rgba[center]),
        "半透明红应被 GPU 半混合渲染（R 在 128..255，非不透明 255），got {}",
        frame.rgba[center]
    );
}

/// P0-1（真实合成器进程）：GPU 光栅模式下带模糊阴影被拒绝 → 回退 CPU →
/// 灰 blur 阴影 over 白底（cpu::render_full_scene 的 framebuffer 为白底）：
/// 中心应为灰（≈128），rect 边缘外有模糊渐变、颜色回归白底（> 中心）。
#[test]
fn compositor_gpu_blur_shadow_falls_back_to_cpu() {
    let (mut transport, _comp) =
        spawn_compositor_with_env(&[("ZW_COMPOSITOR_GPU", "1"), ("ZW_COMPOSITOR_GPU_TEXTURE_EXPORT", "0")]);
    // 无背景 fill + 灰 blur=3 阴影（rect 8..24 × 8..24）
    let mut snapshot = PaintSnapshotParams {
        viewport_width: 64,
        viewport_height: 64,
        document_height: 64.0,
        ..Default::default()
    };
    snapshot.shadows = vec![zero_protocol::paint_snapshot::IpcShadow {
        rect: IpcRect {
            x: 8.0,
            y: 8.0,
            width: 16.0,
            height: 16.0,
        },
        color: IpcColor {
            r: 128,
            g: 128,
            b: 128,
            a: 255,
        },
        offset_x: 0.0,
        offset_y: 0.0,
        blur_radius: 3.0,
        spread_radius: 0.0,
        inset: false,
        clip: None,
        clip_out: None,
    }];
    assert_eq!(submit_frame(&mut transport, 1, 9, 3, 1, snapshot), (9, 3, 1));
    let frame = get_frame(&mut transport, 2, 9, 3, 1);
    // 阴影中心 (16,16)：CPU blur 后灰（≈128 over 白底），完全没画则为白 255
    let center = ((16 * 64 + 16) * 4) as usize;
    assert!(
        (frame.rgba[center] as i32 - 128).abs() <= 15,
        "阴影中心应画灰（≈128），got {}",
        frame.rgba[center]
    );
    // rect 边缘外 2px (26,16)：blur 渐变衰减 → alpha 低 → 颜色回归白底（> 中心）
    let edge_out = ((16 * 64 + 26) * 4) as usize;
    assert!(
        frame.rgba[edge_out] > frame.rgba[center],
        "阴影边缘外应渐变回归白底（模糊衰减），center={} edge={}",
        frame.rgba[center],
        frame.rgba[edge_out]
    );
}

/// 4.3 S1：Linux 默认经 POSIX shm 传输帧像素（`ZW_COMPOSITOR_SHM=0` 回退内联；非 Linux 跳过）。
#[test]
#[cfg(target_os = "linux")]
fn compositor_shm_path_produces_expected_fill() {
    let (mut transport, _comp) = spawn_compositor_with_env(&[("ZW_COMPOSITOR_SHM", "1")]);
    assert_eq!(
        submit_frame(&mut transport, 1, 10, 1, 1, make_frame(32, 32, [0, 128, 255, 255]),),
        (10, 1, 1)
    );
    let frame = get_frame(&mut transport, 2, 10, 1, 1);
    assert_eq!((frame.width, frame.height), (32, 32));
    assert_eq!(&frame.rgba[..4], &[0, 128, 255, 255]);
}

#[test]
fn compositor_isolates_surfaces_rejects_old_frames_resizes_and_releases() {
    let (mut transport, _comp) = spawn_compositor();

    assert_eq!(
        submit_frame(&mut transport, 1, 11, 2, 10, make_frame(2, 2, [255, 0, 0, 255])),
        (11, 2, 10)
    );
    assert_eq!(
        submit_frame(&mut transport, 2, 22, 4, 7, make_frame(3, 1, [0, 255, 0, 255])),
        (22, 4, 7)
    );

    // 新导航允许 frame id 从较小值重新开始，并独立调整该 surface 尺寸。
    assert_eq!(
        submit_frame(&mut transport, 3, 11, 3, 1, make_frame(4, 2, [0, 0, 255, 255])),
        (11, 3, 1)
    );

    // 旧 epoch 和同 epoch 倒序帧均返回当前 front 标识，不覆盖蓝色帧。
    assert_eq!(
        submit_frame(&mut transport, 4, 11, 2, 99, make_frame(1, 1, [255, 255, 0, 255])),
        (11, 3, 1)
    );
    assert_eq!(
        submit_frame(&mut transport, 5, 11, 3, 0, make_frame(1, 1, [255, 255, 0, 255])),
        (11, 3, 1)
    );

    let first = get_frame(&mut transport, 6, 11, 3, 1);
    assert_eq!((first.width, first.height), (4, 2));
    assert_eq!((first.navigation_epoch, first.frame_id), (3, 1));
    assert_eq!(&first.rgba[..4], &[0, 0, 255, 255]);

    let second = get_frame(&mut transport, 7, 22, 4, 7);
    assert_eq!((second.width, second.height), (3, 1));
    assert_eq!((second.navigation_epoch, second.frame_id), (4, 7));
    assert_eq!(&second.rgba[..4], &[0, 255, 0, 255]);

    transport
        .send(IpcMessage {
            id: 8,
            kind: IpcMessageKind::ReleaseCompositorSurface { surface_id: 11 },
        })
        .expect("release surface");
    let release: IpcMessage = transport.recv().expect("recv release result");
    assert_eq!(release.id, 8);
    assert!(matches!(release.kind, IpcMessageKind::Ok));

    let released = get_frame(&mut transport, 9, 11, 3, 1);
    assert_eq!((released.navigation_epoch, released.frame_id), (0, 0));
    assert_eq!((released.width, released.height), (0, 0));
    assert!(released.rgba.is_empty());

    let remaining = get_frame(&mut transport, 10, 22, 4, 7);
    assert_eq!((remaining.width, remaining.height), (3, 1));
    assert_eq!(&remaining.rgba[..4], &[0, 255, 0, 255]);
}

/// RFC 4.2：CompositorSetScroll 更新 surface 元数据并在 GetCompositorFrame 回读。
#[test]
fn compositor_scroll_metadata_round_trips() {
    let (mut transport, _comp) = spawn_compositor_with_env(&[("ZW_COMPOSITOR_SCROLL_TRANSFORM", "0")]);
    let frame = make_frame(32, 24, [128, 64, 32, 255]);
    assert_eq!(submit_frame(&mut transport, 1, 9, 1, 1, frame), (9, 1, 1));

    transport
        .send(IpcMessage {
            id: 2,
            kind: IpcMessageKind::CompositorSetScroll {
                surface_id: 9,
                scroll_x: 12.5,
                scroll_y: 48.0,
            },
        })
        .expect("set scroll");
    let ack: IpcMessage = transport.recv().expect("scroll ack");
    assert!(matches!(ack.kind, IpcMessageKind::Ok));

    let frame = get_frame(&mut transport, 3, 9, 1, 1);
    assert!((frame.scroll_x - 12.5).abs() < f32::EPSILON);
    assert!((frame.scroll_y - 48.0).abs() < f32::EPSILON);
}

/// 文档边界钳制：scroll_y 超出「文档高 - 视口高」被钳到边界（2026-12-26 真机
/// 实报：滚到底仍可继续拖动一整屏空白）。文档高无效（≤视口）时保持原值。
#[test]
fn compositor_scroll_clamps_to_document_bounds() {
    let (mut transport, _comp) = spawn_compositor_with_env(&[("ZW_COMPOSITOR_SCROLL_TRANSFORM", "0")]);
    let frame = PaintSnapshotParams {
        viewport_width: 32,
        viewport_height: 4,
        document_height: 12.0,
        ..make_frame(32, 4, [128, 64, 32, 255])
    };
    assert_eq!(submit_frame(&mut transport, 1, 9, 1, 1, frame), (9, 1, 1));

    // 超出上界：max = 12 - 4 = 8
    transport
        .send(IpcMessage {
            id: 2,
            kind: IpcMessageKind::CompositorSetScroll {
                surface_id: 9,
                scroll_x: 0.0,
                scroll_y: 500.0,
            },
        })
        .expect("set scroll over max");
    let _: IpcMessage = transport.recv().expect("scroll ack");
    let clamped = get_frame(&mut transport, 3, 9, 1, 1);
    assert!(
        (clamped.scroll_y - 8.0).abs() < f32::EPSILON,
        "got {}",
        clamped.scroll_y
    );

    // 超出下界：钳到 0
    transport
        .send(IpcMessage {
            id: 4,
            kind: IpcMessageKind::CompositorSetScroll {
                surface_id: 9,
                scroll_x: 0.0,
                scroll_y: -5.0,
            },
        })
        .expect("set scroll under 0");
    let _: IpcMessage = transport.recv().expect("scroll ack");
    let clamped_low = get_frame(&mut transport, 5, 9, 1, 1);
    assert!(
        (clamped_low.scroll_y - 0.0).abs() < f32::EPSILON,
        "got {}",
        clamped_low.scroll_y
    );
}

/// RFC 4.2-S2：scroll 变换以文档图元重光栅化，不能平移首屏位图。
#[test]
fn compositor_scroll_transform_rasterizes_content_beyond_initial_viewport() {
    // 默认路径必须保留 compositor 侧视口重绘；否则 Browser 会在滚动时退回
    // 本地图元/标题 URL 占位路径。
    let (mut transport, _comp) = spawn_compositor_with_env(&[]);
    let frame = PaintSnapshotParams {
        viewport_width: 2,
        viewport_height: 4,
        document_height: 8.0,
        fills: vec![
            IpcFill {
                rect: IpcRect {
                    x: 0.0,
                    y: 0.0,
                    width: 2.0,
                    height: 4.0,
                },
                color: IpcColor {
                    r: 255,
                    g: 0,
                    b: 0,
                    a: 255,
                },
            },
            IpcFill {
                rect: IpcRect {
                    x: 0.0,
                    y: 4.0,
                    width: 2.0,
                    height: 4.0,
                },
                color: IpcColor {
                    r: 0,
                    g: 0,
                    b: 255,
                    a: 255,
                },
            },
        ],
        ..Default::default()
    };
    assert_eq!(submit_frame(&mut transport, 1, 3, 1, 1, frame), (3, 1, 1));

    transport
        .send(IpcMessage {
            id: 2,
            kind: IpcMessageKind::CompositorSetScroll {
                surface_id: 3,
                scroll_x: 0.0,
                scroll_y: 4.0,
            },
        })
        .expect("set scroll");
    let _: IpcMessage = transport.recv().expect("scroll ack");

    let transformed = get_frame(&mut transport, 3, 3, 1, 1);
    assert!((transformed.scroll_x).abs() < f32::EPSILON);
    assert!((transformed.scroll_y - 4.0).abs() < f32::EPSILON);
    // scroll_y=4：首屏位图完全越界；仍须重光栅化出文档第 4~7 行的蓝色内容。
    assert_eq!(&transformed.rgba[..4], &[0, 0, 255, 255]);
    assert_eq!(&transformed.rgba[28..32], &[0, 0, 255, 255]);
}

/// CompositorSetScroll 使用 CSS px：dsf≠1 时画面平移量仍等于 scroll CSS 值，
/// 不能随 device_scale_factor 缩小（真机 dsf=2.625 时滚到底仍差数屏）。
#[test]
fn compositor_scroll_transform_uses_css_pixels_at_hidpi() {
    let (mut transport, _comp) = spawn_compositor_with_env(&[]);
    let frame = PaintSnapshotParams {
        viewport_width: 2,
        viewport_height: 4,
        device_scale_factor: 2.0,
        document_height: 8.0,
        fills: vec![
            IpcFill {
                rect: IpcRect {
                    x: 0.0,
                    y: 0.0,
                    width: 2.0,
                    height: 4.0,
                },
                color: IpcColor {
                    r: 255,
                    g: 0,
                    b: 0,
                    a: 255,
                },
            },
            IpcFill {
                rect: IpcRect {
                    x: 0.0,
                    y: 4.0,
                    width: 2.0,
                    height: 4.0,
                },
                color: IpcColor {
                    r: 0,
                    g: 0,
                    b: 255,
                    a: 255,
                },
            },
        ],
        ..Default::default()
    };
    assert_eq!(submit_frame(&mut transport, 1, 6, 1, 1, frame), (6, 1, 1));

    transport
        .send(IpcMessage {
            id: 2,
            kind: IpcMessageKind::CompositorSetScroll {
                surface_id: 6,
                scroll_x: 0.0,
                scroll_y: 4.0,
            },
        })
        .expect("set scroll");
    let _: IpcMessage = transport.recv().expect("scroll ack");

    let transformed = get_frame(&mut transport, 3, 6, 1, 1);
    assert_eq!((transformed.width, transformed.height), (4, 8));
    assert!((transformed.scroll_y - 4.0).abs() < f32::EPSILON);
    // scroll_y=4 CSS 后整个视口都是文档 4..8 CSS（蓝色）；若被除以 dsf，
    // 画面只平移 2 CSS，视口上半仍是红色。
    assert_eq!(&transformed.rgba[..4], &[0, 0, 255, 255]);
    assert_eq!(&transformed.rgba[transformed.rgba.len() - 4..], &[0, 0, 255, 255]);
}

/// RFC 4.3-S2：gpu_image mailbox 经 shm 后端传递像素。
#[cfg(target_os = "linux")]
#[test]
fn compositor_gpu_image_mailbox_round_trips() {
    let (mut transport, _comp) =
        spawn_compositor_with_env(&[("ZW_COMPOSITOR_GPU_IMAGE", "1"), ("ZW_COMPOSITOR_GPU", "0")]);
    let frame = make_frame(2, 2, [42, 84, 126, 255]);
    assert_eq!(submit_frame(&mut transport, 1, 5, 1, 1, frame), (5, 1, 1));

    transport
        .send(IpcMessage {
            id: 2,
            kind: IpcMessageKind::GetCompositorFrame {
                surface_id: 5,
                navigation_epoch: 1,
                frame_id: 1,
            },
        })
        .expect("get frame");
    let resp: IpcMessage = transport.recv().expect("frame data");
    match resp.kind {
        IpcMessageKind::CompositorFrameData {
            width,
            height,
            rgba,
            shm_name,
            gpu_image,
            ..
        } => {
            assert!(rgba.is_empty());
            assert!(shm_name.is_none());
            let desc = gpu_image.expect("gpu_image descriptor");
            assert_eq!(desc.width, width);
            assert_eq!(desc.height, height);
            let resolved =
                zero_protocol::resolve_compositor_frame_rgba(width, height, rgba, None, Some(desc)).expect("resolve");
            assert_eq!(resolved.len(), (2 * 2 * 4) as usize);
            assert!(resolved.iter().all(|&b| b == 42 || b == 84 || b == 126 || b == 255));
        }
        other => panic!("unexpected {other:?}"),
    }
}

fn get_ui_frame(transport: &mut impl IpcChannel, request_id: u64, surface_id: u64) -> FrameData {
    transport
        .send(IpcMessage {
            id: request_id,
            kind: IpcMessageKind::GetCompositorUiFrame { surface_id },
        })
        .expect("get ui frame");
    let resp: IpcMessage = transport.recv().expect("ui frame data");
    match resp.kind {
        IpcMessageKind::CompositorFrameData {
            surface_id: sid,
            navigation_epoch,
            frame_id,
            width,
            height,
            rgba,
            shm_name,
            scroll_x,
            scroll_y,
            gpu_image,
            ..
        } => {
            assert_eq!(sid, surface_id);
            assert_eq!(navigation_epoch, 0);
            assert_eq!(frame_id, 0);
            assert!((scroll_x).abs() < f32::EPSILON);
            assert!((scroll_y).abs() < f32::EPSILON);
            let rgba = zero_protocol::resolve_compositor_frame_rgba(width, height, rgba, shm_name, gpu_image)
                .expect("resolve ui frame rgba");
            FrameData {
                surface_id: sid,
                navigation_epoch,
                frame_id,
                width,
                height,
                rgba,
                scroll_x: 0.0,
                scroll_y: 0.0,
            }
        }
        other => panic!("unexpected {other:?}"),
    }
}

/// RFC 4.4-S2：UI 位图提交与回读。
#[test]
fn compositor_ui_frame_round_trips() {
    let (mut transport, _comp) = spawn_compositor();
    let ui_surface = u64::MAX;

    transport
        .send(IpcMessage {
            id: 1,
            kind: IpcMessageKind::CompositorRegisterUiSurface(zero_protocol::CompositorUiSurfaceInfo {
                surface_id: ui_surface,
                width: 2,
                height: 2,
            }),
        })
        .expect("register ui");
    let ack: IpcMessage = transport.recv().expect("register ack");
    assert!(matches!(ack.kind, IpcMessageKind::Ok));

    transport
        .send(IpcMessage {
            id: 2,
            kind: IpcMessageKind::CompositorUiFrame {
                surface_id: ui_surface,
                width: 2,
                height: 2,
                rgba: [255u8, 0, 0, 255].repeat(4),
                shm_name: None,
            },
        })
        .expect("ui frame");
    let ack: IpcMessage = transport.recv().expect("ui frame ack");
    assert!(matches!(ack.kind, IpcMessageKind::Ok));

    let ui = get_ui_frame(&mut transport, 3, ui_surface);
    assert_eq!((ui.width, ui.height), (2, 2));
    assert_eq!(&ui.rgba[..4], &[255, 0, 0, 255]);
}

#[allow(clippy::too_many_arguments)]
fn get_present_frame(
    transport: &mut impl IpcChannel,
    request_id: u64,
    width: u32,
    height: u32,
    page_x: u32,
    page_y: u32,
    page_surface_id: u64,
    ui_surface_id: u64,
) -> FrameData {
    transport
        .send(IpcMessage {
            id: request_id,
            kind: IpcMessageKind::GetCompositorPresentFrame {
                width,
                height,
                page_x,
                page_y,
                page_surface_id,
                ui_surface_id,
            },
        })
        .expect("get present frame");
    let resp: IpcMessage = transport.recv().expect("present frame data");
    match resp.kind {
        IpcMessageKind::CompositorFrameData {
            surface_id,
            navigation_epoch,
            frame_id,
            width,
            height,
            rgba,
            shm_name,
            scroll_x,
            scroll_y,
            gpu_image,
            ..
        } => {
            assert_eq!(surface_id, page_surface_id);
            assert_eq!(navigation_epoch, 0);
            assert_eq!(frame_id, 0);
            assert!((scroll_x).abs() < f32::EPSILON);
            assert!((scroll_y).abs() < f32::EPSILON);
            let rgba = zero_protocol::resolve_compositor_frame_rgba(width, height, rgba, shm_name, gpu_image)
                .expect("resolve present rgba");
            FrameData {
                surface_id,
                navigation_epoch,
                frame_id,
                width,
                height,
                rgba,
                scroll_x: 0.0,
                scroll_y: 0.0,
            }
        }
        other => panic!("unexpected {other:?}"),
    }
}

/// RFC 4.4-S3：compositor 合成 page + UI present 帧。
#[test]
fn compositor_present_composites_page_and_ui() {
    let (mut transport, _comp) = spawn_compositor();
    let page_surface = 42u64;
    let ui_surface = u64::MAX;
    let w = 2u32;
    let h = 2u32;

    assert_eq!(
        submit_frame(
            &mut transport,
            1,
            page_surface,
            1,
            1,
            make_frame(w, h, [0, 0, 255, 255])
        ),
        (page_surface, 1, 1)
    );

    transport
        .send(IpcMessage {
            id: 2,
            kind: IpcMessageKind::CompositorRegisterUiSurface(zero_protocol::CompositorUiSurfaceInfo {
                surface_id: ui_surface,
                width: w,
                height: h,
            }),
        })
        .expect("register ui");
    let ack: IpcMessage = transport.recv().expect("register ack");
    assert!(matches!(ack.kind, IpcMessageKind::Ok));

    transport
        .send(IpcMessage {
            id: 3,
            kind: IpcMessageKind::CompositorUiFrame {
                surface_id: ui_surface,
                width: w,
                height: h,
                rgba: [255u8, 0, 0, 128, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0].to_vec(),
                shm_name: None,
            },
        })
        .expect("ui frame");
    let ack: IpcMessage = transport.recv().expect("ui frame ack");
    assert!(matches!(ack.kind, IpcMessageKind::Ok));

    let present = get_present_frame(&mut transport, 4, w, h, 0, 0, page_surface, ui_surface);
    assert_eq!((present.width, present.height), (w, h));
    // 左上：蓝 page + 50% 红 UI → (128, 0, 127)
    assert_eq!(&present.rgba[..4], &[128, 0, 127, 255]);
    // 右上：纯蓝 page
    assert_eq!(&present.rgba[4..8], &[0, 0, 255, 255]);
}

/// 页面 surface 必须贴到内容区原点，而不是覆盖窗口左上角（侧栏/顶栏下方）。
#[test]
fn compositor_present_places_page_at_content_origin() {
    let (mut transport, _comp) = spawn_compositor();
    let page_surface = 43u64;
    let ui_surface = u64::MAX;

    assert_eq!(
        submit_frame(
            &mut transport,
            1,
            page_surface,
            1,
            1,
            make_frame(2, 2, [0, 0, 255, 255])
        ),
        (page_surface, 1, 1)
    );

    transport
        .send(IpcMessage {
            id: 2,
            kind: IpcMessageKind::CompositorRegisterUiSurface(zero_protocol::CompositorUiSurfaceInfo {
                surface_id: ui_surface,
                width: 4,
                height: 4,
            }),
        })
        .expect("register ui");
    let ack: IpcMessage = transport.recv().expect("register ack");
    assert!(matches!(ack.kind, IpcMessageKind::Ok));

    transport
        .send(IpcMessage {
            id: 3,
            kind: IpcMessageKind::CompositorUiFrame {
                surface_id: ui_surface,
                width: 4,
                height: 4,
                rgba: vec![0u8; 4 * 4 * 4],
                shm_name: None,
            },
        })
        .expect("ui frame");
    let ack: IpcMessage = transport.recv().expect("ui frame ack");
    assert!(matches!(ack.kind, IpcMessageKind::Ok));

    let present = get_present_frame(&mut transport, 4, 4, 4, 1, 2, page_surface, ui_surface);
    let pixel = |x: usize, y: usize| {
        let i = (y * 4 + x) * 4;
        [
            present.rgba[i],
            present.rgba[i + 1],
            present.rgba[i + 2],
            present.rgba[i + 3],
        ]
    };
    assert_eq!(pixel(0, 0), [255, 255, 255, 255], "页面区外应保留白底");
    assert_eq!(pixel(1, 2), [0, 0, 255, 255], "页面位图应落在 content origin");
    assert_eq!(pixel(2, 3), [0, 0, 255, 255]);
}

/// 对照组：`ZW_COMPOSITOR_SCROLL_TRANSFORM=0` 时 present 帧不烘焙，页面像素保持原样。
#[test]
fn compositor_present_scroll_transform_disabled_keeps_pixels() {
    let (mut transport, _comp) = spawn_compositor_with_env(&[("ZW_COMPOSITOR_SCROLL_TRANSFORM", "0")]);
    let page_surface = 44u64;
    let ui_surface = u64::MAX;
    let w = 2u32;
    let h = 2u32;

    let frame = PaintSnapshotParams {
        viewport_width: w,
        viewport_height: h,
        document_height: h as f32,
        fills: vec![IpcFill {
            rect: IpcRect {
                x: 0.0,
                y: 0.0,
                width: w as f32,
                height: h as f32,
            },
            color: IpcColor {
                r: 255,
                g: 0,
                b: 0,
                a: 255,
            },
        }],
        ..Default::default()
    };
    assert_eq!(
        submit_frame(&mut transport, 1, page_surface, 1, 1, frame),
        (page_surface, 1, 1)
    );

    transport
        .send(IpcMessage {
            id: 2,
            kind: IpcMessageKind::CompositorRegisterUiSurface(zero_protocol::CompositorUiSurfaceInfo {
                surface_id: ui_surface,
                width: w,
                height: h,
            }),
        })
        .expect("register ui");
    let ack: IpcMessage = transport.recv().expect("register ack");
    assert!(matches!(ack.kind, IpcMessageKind::Ok));

    transport
        .send(IpcMessage {
            id: 3,
            kind: IpcMessageKind::CompositorUiFrame {
                surface_id: ui_surface,
                width: w,
                height: h,
                rgba: vec![0u8; (w * h * 4) as usize],
                shm_name: None,
            },
        })
        .expect("ui frame");
    let ack: IpcMessage = transport.recv().expect("ui frame ack");
    assert!(matches!(ack.kind, IpcMessageKind::Ok));

    transport
        .send(IpcMessage {
            id: 4,
            kind: IpcMessageKind::CompositorSetScroll {
                surface_id: page_surface,
                scroll_x: 0.0,
                scroll_y: 1.0,
            },
        })
        .expect("set scroll");
    let _: IpcMessage = transport.recv().expect("scroll ack");

    let present = get_present_frame(&mut transport, 5, w, h, 0, 0, page_surface, ui_surface);
    // 未烘焙：全部像素保持提交时的纯红
    assert_eq!(&present.rgba[..4], &[255, 0, 0, 255]);
    assert_eq!(&present.rgba[4..8], &[255, 0, 0, 255]);
    assert_eq!(&present.rgba[8..12], &[255, 0, 0, 255]);
    assert_eq!(&present.rgba[12..16], &[255, 0, 0, 255]);
}

/// RFC 4.5-S2：seccomp 启用时 compositor 帧链路仍可用。
#[test]
fn compositor_seccomp_allows_frame_ipc() {
    let (mut transport, _comp) =
        spawn_compositor_with_env(&[("ZW_COMPOSITOR_SANDBOX", "1"), ("ZW_COMPOSITOR_SECCOMP", "1")]);
    let frame = make_frame(4, 4, [0, 128, 255, 255]);
    assert_eq!(submit_frame(&mut transport, 1, 9, 1, 1, frame), (9, 1, 1));
    let got = get_frame(&mut transport, 2, 9, 1, 1);
    assert_eq!((got.width, got.height), (4, 4));
    assert_eq!(&got.rgba[..4], &[0, 128, 255, 255]);
}

/// RFC 4.5-S3：landlock 启用时 compositor 帧链路仍可用。
#[test]
fn compositor_landlock_allows_frame_ipc() {
    let (mut transport, _comp) =
        spawn_compositor_with_env(&[("ZW_COMPOSITOR_SANDBOX", "1"), ("ZW_COMPOSITOR_LANDLOCK", "1")]);
    let frame = make_frame(4, 4, [255, 0, 255, 255]);
    assert_eq!(submit_frame(&mut transport, 1, 11, 1, 1, frame), (11, 1, 1));
    let got = get_frame(&mut transport, 2, 11, 1, 1);
    assert_eq!((got.width, got.height), (4, 4));
    assert_eq!(&got.rgba[..4], &[255, 0, 255, 255]);
}

/// RFC §五：模拟 GPU 设备丢失后 CPU 路径仍可出帧。
#[test]
fn compositor_gpu_simulated_loss_falls_back_to_cpu() {
    let (mut transport, _comp) =
        spawn_compositor_with_env(&[("ZW_COMPOSITOR_GPU", "1"), ("ZW_COMPOSITOR_GPU_SIMULATE_LOST", "1")]);
    let frame = make_frame(8, 8, [255, 128, 0, 255]);
    assert_eq!(submit_frame(&mut transport, 1, 12, 1, 1, frame), (12, 1, 1));
    let got = get_frame(&mut transport, 2, 12, 1, 1);
    assert_eq!((got.width, got.height), (8, 8));
    assert_eq!(&got.rgba[..4], &[255, 128, 0, 255]);
}

/// RFC 4.4-S4：窗口 surface 登记与 present 权威标记。
#[test]
fn compositor_window_surface_registers_and_present_is_authoritative() {
    let (mut transport, _comp) = spawn_compositor();
    let window_surface = u64::MAX - 1;

    transport
        .send(IpcMessage {
            id: 1,
            kind: IpcMessageKind::CompositorRegisterWindowSurface(zero_protocol::CompositorWindowSurfaceInfo {
                surface_id: window_surface,
                width: 2,
                height: 2,
            }),
        })
        .expect("register window");
    let ack: IpcMessage = transport.recv().expect("register ack");
    assert!(matches!(ack.kind, IpcMessageKind::Ok));

    let page_surface = 7u64;
    let ui_surface = u64::MAX;
    assert_eq!(
        submit_frame(
            &mut transport,
            2,
            page_surface,
            1,
            1,
            make_frame(2, 2, [0, 0, 255, 255])
        ),
        (page_surface, 1, 1)
    );
    transport
        .send(IpcMessage {
            id: 3,
            kind: IpcMessageKind::CompositorRegisterUiSurface(zero_protocol::CompositorUiSurfaceInfo {
                surface_id: ui_surface,
                width: 2,
                height: 2,
            }),
        })
        .expect("register ui");
    let ack: IpcMessage = transport.recv().expect("ui register ack");
    assert!(matches!(ack.kind, IpcMessageKind::Ok));
    transport
        .send(IpcMessage {
            id: 4,
            kind: IpcMessageKind::CompositorUiFrame {
                surface_id: ui_surface,
                width: 2,
                height: 2,
                rgba: [255u8, 0, 0, 64, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0].to_vec(),
                shm_name: None,
            },
        })
        .expect("ui frame");
    let ack: IpcMessage = transport.recv().expect("ui frame ack");
    assert!(matches!(ack.kind, IpcMessageKind::Ok));

    transport
        .send(IpcMessage {
            id: 5,
            kind: IpcMessageKind::GetCompositorPresentFrame {
                width: 2,
                height: 2,
                page_x: 0,
                page_y: 0,
                page_surface_id: page_surface,
                ui_surface_id: ui_surface,
            },
        })
        .expect("present");
    let resp: IpcMessage = transport.recv().expect("present data");
    match resp.kind {
        IpcMessageKind::CompositorFrameData {
            present_authoritative,
            width,
            height,
            rgba,
            shm_name,
            gpu_image,
            ..
        } => {
            assert!(present_authoritative);
            assert_eq!((width, height), (2, 2));
            let pixels = zero_protocol::resolve_compositor_frame_rgba(width, height, rgba, shm_name, gpu_image)
                .expect("resolve");
            assert_eq!(pixels.len(), 16);
        }
        other => panic!("unexpected {other:?}"),
    }
}

/// RFC 4.5-S2：seccomp + GPU 默认链路共存时 compositor 帧链路仍可用。
#[test]
fn compositor_gpu_seccomp_allows_frame_ipc() {
    let (mut transport, _comp) = spawn_compositor_with_env(&[
        ("ZW_COMPOSITOR_SANDBOX", "1"),
        ("ZW_COMPOSITOR_SECCOMP", "1"),
        ("ZW_COMPOSITOR_GPU", "1"),
    ]);
    let frame = make_frame(4, 4, [255, 64, 32, 255]);
    assert_eq!(submit_frame(&mut transport, 1, 15, 1, 1, frame), (15, 1, 1));
    let got = get_frame(&mut transport, 2, 15, 1, 1);
    assert_eq!((got.width, got.height), (4, 4));
    assert_eq!(got.rgba[0], 255);
}

/// RFC 4.3-S5 + P0：Linux 默认 GPU 链路经 dma-buf 交付（Browser 导入路径）。
///
/// `#[serial]` 与 `zero-protocol::frame_shm` 测共享 serial 组——本测改进程全局
/// `ZW_BROWSER_GPU_DMABUF_IMPORT`（驱动本进程 `resolve_compositor_frame_delivery_fenced`），
/// 须与 frame_shm.rs 中改同一 env 的 serial 测互斥，避免跨 binary 并行竞态。
#[test]
#[cfg(target_os = "linux")]
#[serial_test::serial]
fn compositor_gpu_dmabuf_browser_import_round_trips() {
    if zero_render_foundation::gpu::renderer::GpuRenderer::new_headless(1, 1).is_err() {
        return;
    }
    let (mut transport, _comp) = spawn_compositor_gpu_dmabuf();
    // t9：compositor 启动时在后台线程预热 GPU 上下文，就绪前的帧走 CPU 光栅、
    // Get 交付回落 Rgba。轮询提交递增帧直到预热完成、恢复 dma-buf 交付；
    // 断言仍验证同一契约：GPU 就绪后交付必须是 Dmabuf。
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
    let mut frame_id: u64 = 1;
    let (width, height, resolved) = loop {
        frame_id += 1;
        let frame = make_frame(4, 4, [255, 128, 0, 255]);
        assert_eq!(
            submit_frame(&mut transport, frame_id, 14, 1, frame_id, frame),
            (14, 1, frame_id)
        );
        let delivery = get_frame_delivery(&mut transport, frame_id + 1_000_000, 14, 1, frame_id);
        match delivery.2 {
            zero_protocol::CompositorResolvedFrame::Rgba(_) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            _ => break delivery,
        }
    };
    assert_eq!((width, height), (4, 4));
    match resolved {
        zero_protocol::CompositorResolvedFrame::Dmabuf {
            fd,
            stride,
            drm_modifier,
            ..
        } => {
            use zero_render_foundation::gpu::{DRM_FORMAT_ABGR8888, ExportedGpuFrame, map_linear_rgba};
            let export = ExportedGpuFrame {
                fd,
                width,
                height,
                stride,
                drm_fourcc: DRM_FORMAT_ABGR8888,
                drm_modifier,
                sync_fd: None,
            };
            let rgba = map_linear_rgba(&export).expect("map rgba");
            assert_eq!(rgba.len(), 64);
            assert_eq!(rgba[0], 255, "R channel");
            assert!(rgba[1] >= 100, "expected orange G, got {}", rgba[1]);
        }
        zero_protocol::CompositorResolvedFrame::Rgba(_) => {
            panic!("expected dma-buf delivery when ZW_BROWSER_GPU_DMABUF_IMPORT=1");
        }
    }
}

/// RFC 4.3-S5：GPU 纹理 dma-buf fd 导出（memfd 回退）round-trip（CPU 读回路径）。
///
/// t9：compositor 启动时后台预热 GPU 上下文，就绪前的帧走 CPU 光栅、交付回落 GPU
/// mailbox（ShmRgba）。轮询提交递增帧，直到交付描述符变为 DmaBuf（预热收编且最新
/// 帧确由 GPU 光栅化）或 15s 超时；断言仍验证同一契约：memfd 导出经 fd socket
/// round-trip 后像素与帧一致。导出门控要求关闭 scroll transform（默认启用）。
#[test]
fn compositor_gpu_texture_export_dma_buf_round_trips() {
    if zero_render_foundation::gpu::renderer::GpuRenderer::new_headless(1, 1).is_err() {
        return;
    }
    let (mut transport, _comp) = spawn_compositor_with_env(&[
        ("ZW_COMPOSITOR_GPU", "1"),
        ("ZW_COMPOSITOR_GPU_IMAGE", "1"),
        ("ZW_COMPOSITOR_GPU_TEXTURE_EXPORT", "1"),
        // dma-buf 导出门控要求 `!scroll_transform_enabled`——缺这条时交付始终
        // 回落 GPU mailbox，本测声称的导出路径不会被走到。
        ("ZW_COMPOSITOR_SCROLL_TRANSFORM", "0"),
    ]);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
    let mut frame_id: u64 = 1;
    let (width, height, rgba) = loop {
        frame_id += 1;
        let frame = make_frame(4, 4, [255, 128, 0, 255]);
        assert_eq!(
            submit_frame(&mut transport, frame_id, 13, 1, frame_id, frame),
            (13, 1, frame_id)
        );
        transport
            .send(IpcMessage {
                id: frame_id + 1_000_000,
                kind: IpcMessageKind::GetCompositorFrame {
                    surface_id: 13,
                    navigation_epoch: 1,
                    frame_id,
                },
            })
            .expect("send get frame");
        let resp: IpcMessage = transport.recv().expect("recv frame data");
        match resp.kind {
            IpcMessageKind::CompositorFrameData {
                width,
                height,
                rgba,
                shm_name,
                gpu_image,
                ..
            } => {
                let via_dma_buf = gpu_image
                    .as_ref()
                    .is_some_and(|desc| desc.transport == zero_protocol::GpuImageTransport::DmaBuf);
                if !via_dma_buf && std::time::Instant::now() < deadline {
                    std::thread::sleep(std::time::Duration::from_millis(50));
                    continue;
                }
                assert!(
                    via_dma_buf,
                    "expected dma-buf delivery when ZW_COMPOSITOR_GPU_TEXTURE_EXPORT=1"
                );
                let pixels = zero_protocol::resolve_compositor_frame_rgba(width, height, rgba, shm_name, gpu_image)
                    .expect("resolve compositor frame rgba");
                break (width, height, pixels);
            }
            other => panic!("意外消息: {other:?}"),
        }
    };
    assert_eq!((width, height), (4, 4));
    assert_eq!(rgba.len(), 64);
    assert_eq!(rgba[0], 255, "R channel");
    assert!(rgba[1] >= 100, "expected orange G, got {}", rgba[1]);
    assert_eq!(rgba[3], 255, "alpha");
}

/// #6 整链契约：renderer 真实产出格式（FrameModel → PaintSnapshotParams 全字段：
/// viewport/document_height/fills/dirty/navigation_epoch）喂合成器 → 像素回传。
/// 渲染进程 publish 格式由 compositor_publish_tests/paint_export 覆盖，本测验证
/// 合成器消费「与 renderer 打包一致」的完整帧（含 draw_order 与 dirty）。
#[test]
fn compositor_consumes_full_renderer_style_frame() {
    let (mut transport, _comp) = spawn_compositor();
    let mut snapshot = make_frame_with_dirty(
        32,
        32,
        [0, 128, 255, 255],
        vec![IpcRect {
            x: 0.0,
            y: 0.0,
            width: 32.0,
            height: 32.0,
        }],
    );
    snapshot.document_height = 100.0;
    // renderer 打包会附带 draw_order（插入顺序）——全字段帧
    snapshot.draw_order = vec![zero_protocol::paint_snapshot::IpcDrawOp::Fill(0)];
    assert_eq!(submit_frame(&mut transport, 1, 77, 3, 1, snapshot), (77, 3, 1));
    let frame = get_frame(&mut transport, 2, 77, 3, 1);
    assert_eq!((frame.width, frame.height), (32, 32));
    assert_eq!(&frame.rgba[..4], &[0, 128, 255, 255], "全字段帧应正确光栅化");
}

/// T34（真实合成器进程）：GPU 脏区路径须与 fills 同等地位绘制 glyphs——partial
/// dirty 帧覆盖文字时不得整块抹掉。此前 clip 分支向 `render_scene_with_clip_scaled`
/// 传空 glyphs 数组，脏区内文字消失。
///
/// 交付通道以 dma-buf 为准（`ZW_BROWSER_GPU_DMABUF_IMPORT=1`）：compositor 仅在
/// 「最新帧确由 GPU 光栅化」时导出 dma-buf（t9 F1 门控），故轮询到 dma-buf 交付
/// 即排除 CPU 回退假绿（预热完成前的帧走 CPU，glyphs 同样正确）；进程内单测
/// `gpu_raster::tests::gpu_partial_dirty_draws_glyphs` 另行钉住 GPU 函数本身。
#[test]
#[cfg(target_os = "linux")]
#[serial_test::serial]
fn compositor_gpu_partial_dirty_draws_glyphs() {
    if zero_render_foundation::gpu::renderer::GpuRenderer::new_headless(1, 1).is_err() {
        return;
    }
    let (mut transport, _comp) = spawn_compositor_with_env(&[
        ("ZW_COMPOSITOR_GPU", "1"),
        ("ZW_COMPOSITOR_GPU_IMAGE", "1"),
        ("ZW_COMPOSITOR_GPU_TEXTURE_EXPORT", "1"),
        ("ZW_BROWSER_GPU_DMABUF_IMPORT", "1"),
        // is_partial 仅在 scroll transform 关闭时成立（默认开启时恒全量）。
        ("ZW_COMPOSITOR_SCROLL_TRANSFORM", "0"),
    ]);
    let w = 64u32;
    let glyph_rect = IpcRect {
        x: 8.0,
        y: 4.0,
        width: 40.0,
        height: 36.0,
    };

    // 帧 1（黑 'A' 全量）：轮询提交递增帧直到交付变 dma-buf（GPU 预热完成且最新
    // 帧确由 GPU 光栅化），随后用同一帧的映射像素确认字形管线出深色笔画。
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
    let mut frame_id: u64 = 1;
    let first = loop {
        frame_id += 1;
        let frame = frame_with_glyph(IpcColor {
            r: 0,
            g: 0,
            b: 0,
            a: 255,
        });
        assert_eq!(
            submit_frame(&mut transport, frame_id, 21, 1, frame_id, frame),
            (21, 1, frame_id)
        );
        let (gw, gh, resolved) = get_frame_delivery(&mut transport, frame_id + 1_000_000, 21, 1, frame_id);
        match resolved {
            zero_protocol::CompositorResolvedFrame::Rgba(_) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            zero_protocol::CompositorResolvedFrame::Rgba(_) => {
                panic!("15s 内未等到 GPU 光栅化交付（dma-buf），无法验证 GPU 脏区路径");
            }
            zero_protocol::CompositorResolvedFrame::Dmabuf {
                fd,
                stride,
                drm_fourcc: _,
                drm_modifier,
                ..
            } => {
                assert_eq!((gw, gh), (w, 48));
                use zero_render_foundation::gpu::{DRM_FORMAT_ABGR8888, ExportedGpuFrame, map_linear_rgba};
                let export = ExportedGpuFrame {
                    fd,
                    width: gw,
                    height: gh,
                    stride,
                    drm_fourcc: DRM_FORMAT_ABGR8888,
                    drm_modifier,
                    sync_fd: None,
                };
                break map_linear_rgba(&export).expect("map frame-1 rgba");
            }
        }
    };
    assert!(
        count_colored_pixels(&first, w, glyph_rect, |(r, g, b)| r < 100 && g < 100 && b < 100) >= 5,
        "GPU 全量帧字形区应有深色笔画像素"
    );

    // 帧 2：同一内容但 'A' 变红，dirty 只覆盖字形区——脏区 GPU 重绘必须重画 glyphs。
    let frame_id = frame_id + 1;
    assert_eq!(
        submit_frame(
            &mut transport,
            frame_id,
            21,
            1,
            frame_id,
            frame_with_dirty_glyph(
                IpcColor {
                    r: 220,
                    g: 0,
                    b: 0,
                    a: 255
                },
                glyph_rect
            ),
        ),
        (21, 1, frame_id)
    );
    let (_, _, resolved) = get_frame_delivery(&mut transport, frame_id + 1_000_000, 21, 1, frame_id);
    let second = match resolved {
        zero_protocol::CompositorResolvedFrame::Dmabuf {
            fd,
            stride,
            drm_fourcc: _,
            drm_modifier,
            ..
        } => {
            use zero_render_foundation::gpu::{DRM_FORMAT_ABGR8888, ExportedGpuFrame, map_linear_rgba};
            let export = ExportedGpuFrame {
                fd,
                width: w,
                height: 48,
                stride,
                drm_fourcc: DRM_FORMAT_ABGR8888,
                drm_modifier,
                sync_fd: None,
            };
            map_linear_rgba(&export).expect("map frame-2 rgba")
        }
        zero_protocol::CompositorResolvedFrame::Rgba(_) => {
            panic!("脏区帧应延续 GPU 光栅化交付（dma-buf），CPU 回退会使本测无法区分路径");
        }
    };
    let red = count_colored_pixels(&second, w, glyph_rect, |(r, g, b)| r > 180 && g < 80 && b < 80);
    assert!(
        red >= 5,
        "GPU 脏区帧字形区应保留红色笔画像素（bug 时整块被抹白），got {red}"
    );
}

/// 白底 + 单个 'A'（32px @ baseline (16,32)）的全视口帧。
#[cfg(target_os = "linux")]
fn frame_with_glyph(color: IpcColor) -> PaintSnapshotParams {
    let (w, h) = (64u32, 48u32);
    PaintSnapshotParams {
        viewport_width: w,
        viewport_height: h,
        document_height: h as f32,
        fills: vec![IpcFill {
            rect: IpcRect {
                x: 0.0,
                y: 0.0,
                width: w as f32,
                height: h as f32,
            },
            color: IpcColor {
                r: 255,
                g: 255,
                b: 255,
                a: 255,
            },
        }],
        glyphs: vec![zero_protocol::paint_snapshot::IpcGlyph {
            x: 16.0,
            y: 32.0,
            font_size: 32.0,
            glyph_id: 'A' as u32,
            font_glyph_index: None,
            source: None,
            font_id: 0,
            font_variation_id: None,
            color,
            rotation: 0.0,
            synthetic_italic: false,
        }],
        ..Default::default()
    }
}

/// T34 测试辅助：帧内容与 `frame_with_glyph` 一致，另带 partial dirty rect。
#[cfg(target_os = "linux")]
fn frame_with_dirty_glyph(color: IpcColor, dirty: IpcRect) -> PaintSnapshotParams {
    let mut frame = frame_with_glyph(color);
    frame.dirty_rects = vec![dirty];
    frame
}

/// 统计 rect（物理像素坐标）内满足谓词的像素数。
#[cfg(target_os = "linux")]
fn count_colored_pixels(rgba: &[u8], width: u32, rect: IpcRect, pred: fn((u8, u8, u8)) -> bool) -> usize {
    let mut count = 0;
    let x0 = rect.x.max(0.0) as u32;
    let y0 = rect.y.max(0.0) as u32;
    let x1 = (rect.x + rect.width).ceil() as u32;
    let y1 = (rect.y + rect.height).ceil() as u32;
    for y in y0..y1 {
        for x in x0..x1 {
            let off = ((y * width + x) * 4) as usize;
            if off + 3 >= rgba.len() {
                continue;
            }
            if pred((rgba[off], rgba[off + 1], rgba[off + 2])) {
                count += 1;
            }
        }
    }
    count
}

/// R3285：合成器 GPU 初始光栅后，滚动重绘的 RGBA 回读须正确反映文档坐标。
#[test]
fn compositor_gpu_scroll_transform_rasterizes_scrolled_viewport() {
    // 刀㊼（450e9d9f3）起 scroll_transform 路径滚动上限按图元实际底界钳制
    // （内容 ≤ 视口即不可滚），故夹具内容高 64 > 视口 24，滚动 8px 合法。
    let (mut transport, _comp) = spawn_compositor_with_env(&[
        ("ZW_COMPOSITOR_GPU", "1"),
        ("ZW_COMPOSITOR_GPU_TEXTURE_EXPORT", "0"),
        ("ZW_COMPOSITOR_SCROLL_TRANSFORM", "1"),
    ]);
    let frame = PaintSnapshotParams {
        viewport_width: 32,
        viewport_height: 24,
        document_height: 64.0,
        fills: vec![IpcFill {
            rect: IpcRect {
                x: 0.0,
                y: 0.0,
                width: 32.0,
                height: 64.0,
            },
            color: IpcColor {
                r: 128,
                g: 64,
                b: 32,
                a: 255,
            },
        }],
        ..make_frame(32, 24, [128, 64, 32, 255])
    };
    assert_eq!(submit_frame(&mut transport, 1, 9, 4, 1, frame), (9, 4, 1));

    transport
        .send(IpcMessage {
            id: 2,
            kind: IpcMessageKind::CompositorSetScroll {
                surface_id: 9,
                scroll_x: 0.0,
                scroll_y: 8.0,
            },
        })
        .expect("set scroll");
    let ack: IpcMessage = transport.recv().expect("scroll ack");
    assert!(matches!(ack.kind, IpcMessageKind::Ok));

    let frame = get_frame(&mut transport, 3, 9, 4, 1);
    assert_eq!(frame.scroll_y, 8.0, "回读应标记图元已重绘到的文档偏移");
    // 文档第 8px 仍在填充内，滚动后应位于视口顶端。
    let top = 8 * 4;
    assert_eq!(&frame.rgba[top..top + 3], &[128, 64, 32], "滚动后顶部应显示下方内容");
    // 视口底缘（文档 y≈31.5）超出首帧位图（24px），重光栅应取文档填充色，
    // 不能是位图平移留下的透明/黑洞。
    let bottom = (23 * 32 + 16) * 4;
    assert_eq!(&frame.rgba[bottom..bottom + 3], &[128, 64, 32], "底部应按文档图元补绘");
}

/// 刀㊼（450e9d9f3）：scroll_transform 路径滚动上限按图元实际底界——
/// 内容 ≤ 视口时不可滚（旧 document_height 钳制在 doc ≤ 视口时被跳过致无限滚）。
#[test]
fn compositor_scroll_transform_clamps_to_paint_content_bottom() {
    let (mut transport, _comp) = spawn_compositor_with_env(&[("ZW_COMPOSITOR_SCROLL_TRANSFORM", "1")]);
    let frame = make_frame(32, 24, [128, 64, 32, 255]);
    assert_eq!(submit_frame(&mut transport, 1, 9, 4, 1, frame), (9, 4, 1));

    transport
        .send(IpcMessage {
            id: 2,
            kind: IpcMessageKind::CompositorSetScroll {
                surface_id: 9,
                scroll_x: 0.0,
                scroll_y: 8.0,
            },
        })
        .expect("set scroll");
    let _: IpcMessage = transport.recv().expect("scroll ack");

    let frame = get_frame(&mut transport, 3, 9, 4, 1);
    assert_eq!(
        frame.scroll_y, 0.0,
        "内容 ≤ 视口时滚动应被钳回 0，got {}",
        frame.scroll_y
    );
}
