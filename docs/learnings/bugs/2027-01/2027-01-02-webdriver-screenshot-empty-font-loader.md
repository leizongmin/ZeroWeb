---
date: 2027-01-02
modules: apps/webdriver, apps/renderer, zero-paint-convert
---

# WebDriver 截图用空 FontLoader 光栅化，顶层文字全部消失而 iframe 文字仍可见

## 问题

`take_screenshot/iframe.py::test_source_origin` 与 `take_element_screenshot/iframe.py::test_frame_element` 失败：同一段 `background: green` 的页面，iframe 页截图有文字，参考页截图只有纯绿块；元素几何在 iframe 内也因 `window.devicePixelRatio` 缺失算成 `(None, None)`。

## 根因

- `session_screenshot` 用 `FontLoader::new()`（空字体表）调 `render_full_scene`，顶层文字 glyph 无可光栅化字体，整段文字静默不画。iframe 文字由子文档栅格化成图片 payload（`canvas_images`）上屏，绕过字体表，所以呈现「iframe 有字、主文档无字」的假象。
- 修复时还需按 `paint.font_payloads` 重建 `PaintFonts` 并 `remap_glyphs`，否则下载字体 ID 与系统字体表对不上。
- iframe Window shim 的 facade 缺 `devicePixelRatio` getter，`Math.floor(width * window.devicePixelRatio)` 得到 NaN，JSON 序列化成 null。

## 解决

- `session_screenshot` 使用共享平台字体基表（OnceLock 缓存，与 renderer 枚举顺序一致）构造 `PaintFonts`，应用 `paint.font_payloads` 并重映射 glyph 后光栅化。
- iframe `win` 对象补 `devicePixelRatio` getter，沿用主窗值并回退 1。

## 避免方式

- 截图/光栅化路径必须与生产渲染使用同一字体注册模型；不要把空 `FontLoader` 当「系统字体默认值」。
- iframe Window facade 新增依赖型 API 时同步补齐主窗已有基础属性；子文档栅格化路径与主文档不同，需用主文档参考截图做像素级对比。
