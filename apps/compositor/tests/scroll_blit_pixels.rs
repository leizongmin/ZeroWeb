//! Blit-scroll 像素等价回归：物理像素对齐的平移 + 暴露条带重光栅必须与全视口
//! 重光栅逐像素一致（含 dsf=2.625 分数 CSS 增量的连续滚动）。
//!
//! 回归背景：滚动单位修复后 blit 仍有三类偏差——未吸附物理网格导致平移取整
//! 与全量渲染取整不一致；dirty region 物理终点 `*scale` 小数被 floor 截断丢
//! 最后一行；条带终点与视口底边错位产生旧色带。本测试钉住这三处。

use std::process::{ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Mutex;
use zero_protocol::message::{IpcMessage, IpcMessageKind};
use zero_protocol::paint_snapshot::{IpcColor, IpcFill, IpcRect, PaintSnapshotParams};
use zero_protocol::transport::PipeTransport;
use zero_protocol::{IpcChannel, ProcessRole, child_process_args};

static ENV_LOCK: Mutex<()> = Mutex::new(());

struct Proc {
    child: std::process::Child,
    _lock: std::sync::MutexGuard<'static, ()>,
}
impl Drop for Proc {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn spawn(env: &[(&str, &str)]) -> (PipeTransport<ChildStdout, ChildStdin>, Proc) {
    let lock = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_zero-compositor"));
    cmd.args(child_process_args(ProcessRole::Compositor, 1))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    cmd.env("ZW_COMPOSITOR_GPU", "0")
        .env("ZW_COMPOSITOR_GPU_IMAGE", "0")
        .env("ZW_COMPOSITOR_GPU_TEXTURE_EXPORT", "0")
        .env("ZW_BROWSER_GPU_DMABUF_IMPORT", "0");
    for (k, v) in env {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().unwrap();
    let stdout = child.stdout.take().unwrap();
    let stdin = child.stdin.take().unwrap();
    (PipeTransport::new(stdout, stdin), Proc { child, _lock: lock })
}

fn frame() -> PaintSnapshotParams {
    let mut fills = Vec::new();
    for i in 0..20 {
        fills.push(IpcFill {
            rect: IpcRect {
                x: 0.0,
                y: i as f32 * 4.3,
                width: 20.0,
                height: 4.3,
            },
            color: IpcColor {
                r: (i * 11) as u8,
                g: (40 + i * 7) as u8,
                b: (200 - i * 5) as u8,
                a: 255,
            },
        });
    }
    PaintSnapshotParams {
        viewport_width: 20,
        viewport_height: 20,
        device_scale_factor: 2.625,
        document_height: 86.0,
        fills,
        ..Default::default()
    }
}

struct Frame {
    w: u32,
    h: u32,
    rgba: Vec<u8>,
    scroll_y: f32,
}

fn run(blit: bool) -> Vec<Frame> {
    let (mut t, _p) = spawn(&[
        ("ZW_COMPOSITOR_SCROLL_TRANSFORM", "1"),
        ("ZW_COMPOSITOR_SCROLL_BLIT", if blit { "1" } else { "0" }),
    ]);
    t.send(IpcMessage {
        id: 1,
        kind: IpcMessageKind::CompositorFrame {
            surface_id: 7,
            navigation_epoch: 1,
            frame_id: 1,
            paint: Box::new(frame()),
        },
    })
    .unwrap();
    let r: IpcMessage = t.recv().unwrap();
    assert!(matches!(r.kind, IpcMessageKind::CompositorFrameResult { .. }));
    let mut out = Vec::new();
    for (idx, target) in [0.0f32, 3.3, 9.7, 18.5, 31.2, 47.9, 55.0].into_iter().enumerate() {
        if idx > 0 {
            t.send(IpcMessage {
                id: 100 + idx as u64,
                kind: IpcMessageKind::CompositorSetScroll {
                    surface_id: 7,
                    scroll_x: 0.0,
                    scroll_y: target,
                },
            })
            .unwrap();
            let ack: IpcMessage = t.recv().unwrap();
            assert!(matches!(ack.kind, IpcMessageKind::Ok));
        }
        t.send(IpcMessage {
            id: 200 + idx as u64,
            kind: IpcMessageKind::GetCompositorFrame {
                surface_id: 7,
                navigation_epoch: 1,
                frame_id: 1,
            },
        })
        .unwrap();
        let resp: IpcMessage = t.recv().unwrap();
        match resp.kind {
            IpcMessageKind::CompositorFrameData {
                width,
                height,
                rgba,
                scroll_y,
                ..
            } => out.push(Frame {
                w: width,
                h: height,
                rgba,
                scroll_y,
            }),
            other => panic!("unexpected {other:?}"),
        }
    }
    out
}

#[test]
fn blit_matches_full_render_under_fractional_hidpi_scroll() {
    let reference = run(false);
    let blit = run(true);
    for (i, (r, b)) in reference.iter().zip(&blit).enumerate() {
        assert_eq!((r.w, r.h), (b.w, b.h), "frame {i} dims");
        assert!(
            (r.scroll_y - b.scroll_y).abs() < 1e-4,
            "frame {i} scroll ref={} blit={}",
            r.scroll_y,
            b.scroll_y
        );
        if r.rgba != b.rgba {
            let mut diff = 0usize;
            let mut first = None;
            for (k, (a, c)) in r.rgba.chunks(4).zip(b.rgba.chunks(4)).enumerate() {
                if a != c {
                    diff += 1;
                    if first.is_none() {
                        let px = k as u32;
                        first = Some((px % r.w, px / r.w, a.to_vec(), c.to_vec()));
                    }
                }
            }
            panic!(
                "frame {i} (scroll={}) differs: {diff} pixels, first={first:?}",
                r.scroll_y
            );
        }
    }
}
