---
date: 2026-12-27
modules: apps/android-browser, apps/compositor, crates/protocol, crates/render-foundation
---

# Android 滚动链路：单位语义、recv 有界化、paint 窗口与真机诊断落盘

## 问题

Android 真机滚动四症状连环：新页面从上一页滚动位置显示、首屏顶部被裁、快速滚动后彻底冻结（上下均死）、滚不到底还有一大截、下滑卡死后上滑隔几秒才响应。

## 根因

滚动链路是「Kotlin 手势 → android nativeScroll → compositor SetScroll（裁剪）→ Get（重光栅）→ android_page_frame → Kotlin 拉帧」，四个独立缺陷叠加：

1. **跨导航滚动残留**：compositor surface.scroll_y 在 epoch 换代时不清零，scroll_transform 下新帧按上一页残留偏移裁剪。
2. **单位错配**：Kotlin delta 为设备像素直发，compositor 钳制 `max_y = paint.document_height − viewport_height` 为 CSS px——密度 3.29 下滚动在真实范围 ~28% 即被钳死（「还有一大截」）。
3. **recv 无超时 + 锁跨 IPC**：`compositor_round` 的 recv 无超时且 meta 锁跨越两次阻塞往返——合成器重光栅负载下滚动线程永久阻塞（executor 卡死→增量全堆积→冻结；UI 线程 nativePageScrollY 读同锁被卡→ANR）。
4. **document_height 塌陷**：引擎 flex-wrap 容器高度不含换行内容（welcome 页 paint doc=492 vs 实际多屏磁贴）——doc ≤ 视口时钳制被跳过（无限滚）。

另：**paint 只覆盖已布局窗口**（图元实际底界 ≈ 已渲染部分），合成器无法滚过未渲染内容——morning.work 滚动冻结 ZW-SCROLL 实证 `doc=2440 out=1526` 后画面停滞（页面真实高度更高，剩余内容未进入 paint）。

## 解决

- compositor：epoch 换代清 scroll_x/y + rasterized_*（新文档从顶部开始）。
- android `compositor_scroll`：delta 按 attach 密度折算 CSS px 后累计/下发（滚动链路统一 CSS 语义）；meta 锁只在读改时持有，IPC 前放锁。
- `compositor_round`：`set_read_timeout(5s)` × 3 次有界等待，**按消息 id 匹配跳过迟到回复**（自愈对齐），仅真实断连（`is_disconnected_channel_message`，Broken pipe 族）才销毁传输走重连恢复——超时不再永久死锁。
- Get 回复 `CompositorFrameData.scroll_y`（合成器实际应用值，含钳制）镜像回 meta——超额增量堆积即清，上滑立即响应。
- Get 路径滚动上限按图元实际底界修正（`scroll_transform::paint_content_bottom`，全图元类型 max(y+height)）——不信任可能塌陷的 document_height。
- Kotlin：scrollPage 单线程 executor 异步化 + 增量合并（executor 忙时只保留最新待滚量），UI 线程零阻塞；preview Image TopStart 对齐（帧高于内容 Box 时页首不再被 Center 裁剪）。

## 已知残留（引擎级，另立任务）

- 引擎 flex-wrap 容器高度塌陷（welcome doc=492 vs 实际多屏）——合成器图元底界钳制为兜底，布局层修复待做。
- morning.work 布局截断（doc=2440 ≈ 17/32 篇，真实 ~5000）——疑似布局迭代/元素中断，待布局树二分定位。
- 引擎 window.scrollTo/scrollBy 只更新滚动数值不重渲染（scroll-driver 实测 scrollY=6300 画面不动）——JS 滚动（锚点/scrollTo）不生效；用户手滚动走 compositor 不受影响。
- blit-scroll（front 平移+条带重光栅）有条带错位重影，已改 `ZW_COMPOSITOR_SCROLL_BLIT=1` opt-in，根因待帧转储定位。

## 避免方式

- 跨进程滚动/视口数值链路，在**每个边界显式声明单位**（设备 px / CSS px）并在进入处转换一次；钳制上限与被钳值必须同单位。
- 高频同步 IPC 往返一律有界（超时+有界重试+id 匹配跳过期消息），且「超时」与「断连」分级处理：断连才重建连接，超时可恢复。
- 共享锁（meta/状态镜像）不得跨阻塞 IPC 持有；权威值（如实际应用的滚动量）从执行方回读镜像，不做调用方单侧累积。
- 荣耀真机 logcat 为 HKS 加密不可读——真机诊断一律落盘应用 files 目录（`/data/data/<pkg>/files/`，`adb shell run-as <pkg> cat files/xxx` 可读）；`/data/local/tmp` 对 app UID 不可写（实测空文件）。
