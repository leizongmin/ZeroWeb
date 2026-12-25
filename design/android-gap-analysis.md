# Android 端差距分析：真机问题根因 × 主流移动浏览器对齐清单

> 2026-12-25 · 基于真机实拍（arm64 debug APK）与源码定位。配套设计稿：
> design/browser-ui-redesign-android.html（视觉层已对齐，本文件只覆盖**行为与架构**差距）。

## 一、真机两个问题的根因

### 1.「仅支持有效的 HTTP(S) 地址」——输入管线缺失

- 位置：`apps/android-browser/rust/src/facade.rs:71 navigate()`——裸 URL 白名单校验，非 http/https 一律拒绝。
- 桌面端的对应能力在 `apps/browser/src/app_platform.rs:1653 normalize_url()`（scheme 启发式：补 `https://`、`localhost`、`zero://` 识别、裸词搜索引擎兜底按 settings.search_engine）+ `app.rs navigate_to` 全链。**Android 不依赖桌面 browser crate，这套输入管线在 facade 层不存在。**
- 主流浏览器行为（Chrome/Edge/夸克）：地址栏输入任意内容 → 合法 URL 补 scheme 导航 / 其余按默认搜索引擎搜索。Android 现状 = 只接受完整 http(s) URL，搜索词与裸域名全部报错。

### 2. 新标签页空白、无 welcome——两层缺失叠加

- **加载通路缺失**：welcome.html 属桌面 `apps/browser` crate（generate_welcome_html），Android facade 无 loadHtml/内部页注入函数——新标签页只建空渲染目标。
- **渲染通路缺失**：本机常规构建为 renderer-less（`nativeRendererLinked()=false`，android-renderer feature 需 WSL 六项前置 env 或 CI 交叉编译通路）——没有 renderer 就没有页面帧，**任何网页（包括 welcome）都无法显示**。模拟器截图里视口空白即此因。

## 二、与主流移动浏览器（Chrome/Edge/Safari/夸克）的行为对齐清单

### ❌ 缺失（P0——浏览器基本可用性）

| # | 能力 | 主流行为 | Android 现状 | 根因层 |
|---|---|---|---|---|
| 1 | **页面渲染** | 一切的前提 | renderer-less，无帧 | Rust 接线（renderer feature / CI 通路） |
| 2 | **地址栏输入管线** | 任意输入 → URL 或搜索 | 仅 http(s) 白名单 | facade 缺 normalize_url + 搜索兜底 |
| 3 | **搜索集成** | 地址栏即搜索框（引擎可选） | 无搜索概念 | 同上（settings.search_engine 已有，未暴露） |
| 4 | **新标签页/NTP** | 问候 + 搜索 + 快捷/最近 | 空白 | facade 无内部页注入（welcome.html 已有，可复用） |
| 5 | **页面交互** | 链接点击/表单/滚动/缩放 | 无帧即无交互 | 同 1 |

### ⚠️ 部分/待完善（P1）

| # | 能力 | 主流行为 | Android 现状 |
|---|---|---|---|
| 6 | 前进状态 | 无前进历史时按钮禁用 | 桥无 `canGoForward`，菜单项恒可点 |
| 7 | 下拉刷新 | 视口在页首时触发 | 与预览帧拖拽手势竞争，仅空视口可触发（需 native 暴露滚动位置） |
| 8 | 页面暗色 | prefers-color-scheme 随系统 | `set_prefers_color_scheme` 接口存在但 host 未接线 |
| 9 | 设置页 | 常驻设置项（引擎/主题/隐私…） | 桥无 settings 读写接口，页面只有版本/状态 |
| 10 | 页内查找 | ⋮ 菜单「页面内查找」+ 高亮 | 无查找 UI（桌面有 F3 全套，未移植） |
| 11 | 关闭撤销 | 撤销不落历史 | 已实现撤销，但恢复走新建（会落历史）|
| 12 | 加载进度 | 地址栏进度条随真实加载 | Kotlin 瞬态模拟（不定态指示条），无真实进度事件 |

### ✅ 已对齐（本轮 UI 重构交付）

底部条三区纯图标（主页/计数卡/⋮）、标签概览双列卡片 + FAB + 搜索过滤 + 关闭撤销 snackbar、⋮ bottom sheet、双语 strings、48dp 触摸目标、contentDescription、暗色 chrome 同权重、 Quiet 色板与桌面同源、FR-007 返回层次。

### RFC 明确排除（不算差距）

平板双栏、标签分组、无痕模式、桌面模式 UA。

## 三、根因分层与建议路线

```
P0（浏览器可用性——不做则 app 无法当浏览器用）
  ├─ R1 renderer 接线：android-renderer feature（WSL 六项 env 或 CI 交叉编译）
  └─ R2 facade 输入管线：移植 normalize_url + settings.search_engine 兜底（engine 已在 browser-shell，可直用）
P1（体验对齐）
  ├─ R3 welcome/NTP 注入（依赖 R1；welcome.html 移动端样式已就绪）
  ├─ R4 canGoForward/canGoBack + prefers-color-scheme 接线（桥小增量）
  └─ R5 页内查找 UI（新组件，逻辑桌面有参照）
P2（锦上添花）
  ├─ R6 真实加载进度事件、撤销不落历史
  └─ R7 下拉刷新手势门控（依赖 native 滚动位置暴露）
```

关键认知：**R1 是总闸**——渲染通路上线后，2/4/5 大部分"空白"类问题随之消失；R2 是纯 Rust 逻辑移植（normalize_url 在 app_platform.rs，Android facade 可直接复用算法或抽到共享 crate）；R4/R5 均为小增量。

## 四、本轮已确认的能力边界

- 本机已具备：JDK 21、Android SDK（platform-36/build-tools 35/emulator/playstore 镜像）、NDK r27、cargo-ndk、rustup android targets、WHPX 加速模拟器（66s 开机）——后续迭代可直接编译验证与真机/模拟器截图。
- welcome.html 已含移动端断言（≤600px）与 411px 视口回归测试，R1 完成后移动端 welcome 即可直接显示。
