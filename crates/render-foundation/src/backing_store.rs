//! Backing store 管理（#3 渲染线程化 RFC 的 C1：合成执行层显式化）。
//!
//! 双缓冲帧缓冲：渲染线程写 back buffer → swap → 显示线程读 front buffer。
//! 对应 Ladybird 的 BackingStoreManager（调研报告 §3.4）。

use crate::surface::FrameBuffer;

/// 双缓冲帧缓冲管理器。
#[derive(Debug)]
pub struct BackingStoreManager {
    front: FrameBuffer,
    back: FrameBuffer,
}

impl BackingStoreManager {
    /// 创建指定尺寸的双缓冲。
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            front: FrameBuffer::new(width, height),
            back: FrameBuffer::new(width, height),
        }
    }

    /// 视图尺寸变更时重建（渲染线程持有 back 期间调用方须同步）。
    pub fn resize(&mut self, width: u32, height: u32) {
        if self.front.width != width || self.front.height != height {
            self.front = FrameBuffer::new(width, height);
            self.back = FrameBuffer::new(width, height);
        }
    }

    /// 当前可写的 back buffer（渲染线程独占写入）。
    pub fn back_mut(&mut self) -> &mut FrameBuffer {
        &mut self.back
    }

    /// 当前只读的 front buffer（显示线程读取）。
    pub fn front(&self) -> &FrameBuffer {
        &self.front
    }

    /// front buffer 可变访问（M3-S1c worker patch 贴片——合成期在基线帧之上贴
    /// worker 位图，Get 响应前写入）。
    pub fn front_mut(&mut self) -> &mut FrameBuffer {
        &mut self.front
    }

    /// 交换前后缓冲（渲染完成提交时调用）。
    pub fn swap(&mut self) {
        std::mem::swap(&mut self.front, &mut self.back);
    }

    /// 将 front 像素复制到 back（S3 增量重绘前保留未变化区域）。
    pub fn copy_front_to_back(&mut self) {
        if self.front.data.len() == self.back.data.len() {
            self.back.data.copy_from_slice(&self.front.data);
        }
    }

    /// 刀㊼ blit-scroll：front 内容按 `delta_px`（设备像素，>0 = 内容上移/向下滚动）
    /// 垂直平移拷贝到 back。暴露条带外交由调用方以 dirty-rect 局部重光栅补齐。
    /// 超一屏平移由调用方回退全量重光栅（此处 no-op 保持 back 未定义）。
    pub fn blit_front_to_back_shifted(&mut self, delta_px: i32) {
        if delta_px == 0 || self.front.data.len() != self.back.data.len() {
            return;
        }
        let row = self.back.width as usize * 4;
        if row == 0 {
            return;
        }
        let height = self.front.height as usize;
        let shift = (delta_px.unsigned_abs() as usize).min(height);
        if shift >= height {
            return;
        }
        let (front, back) = (&self.front.data, &mut self.back.data);
        if delta_px > 0 {
            // 内容上移：back[y] = front[y + shift]，y 升序（front 只读，无覆盖冲突）
            for y in 0..(height - shift) {
                let src = (y + shift) * row;
                let dst = y * row;
                back[dst..dst + row].copy_from_slice(&front[src..src + row]);
            }
        } else {
            // 内容下移：back[y + shift] = front[y]，y 降序
            for y in (0..height - shift).rev() {
                let src = y * row;
                let dst = (y + shift) * row;
                back[dst..dst + row].copy_from_slice(&front[src..src + row]);
            }
        }
    }

    /// 尺寸。
    pub fn size(&self) -> (u32, u32) {
        (self.front.width, self.front.height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swap_roundtrip_preserves_frames() {
        let mut bs = BackingStoreManager::new(2, 2);
        // 写 back → swap → front 可见
        bs.back_mut().data.fill(0xAA);
        bs.swap();
        assert_eq!(bs.front().data[0], 0xAA);
        // swap 后再写新 back（原 front）不影响已提交的 front
        bs.back_mut().data.fill(0xBB);
        assert_eq!(bs.front().data[0], 0xAA, "swap 前 front 不应被 back 写入污染");
        bs.swap();
        assert_eq!(bs.front().data[0], 0xBB);
    }

    #[test]
    fn resize_rebuilds_buffers() {
        let mut bs = BackingStoreManager::new(2, 2);
        bs.resize(4, 4);
        assert_eq!(bs.size(), (4, 4));
        assert_eq!(bs.front().data.len(), 4 * 4 * 4);
        bs.resize(4, 4); // 同尺寸不重建
        assert_eq!(bs.size(), (4, 4));
    }
}
