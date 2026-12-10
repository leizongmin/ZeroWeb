# ZeroWeb 架构总览

第一次进这个仓库，通常会先问三件事：

1. 这个仓库现在到底实现到了哪里
2. 各个 crate 分别负责什么
3. 应该从哪里开始阅读和修改

更正式的需求和约束在 [docs/specs/zero-web-spec-rfc.md](specs/zero-web-spec-rfc.md)，当前实现进度看 [docs/goal/zero-web/master.md](goal/zero-web/master.md)，渲染兼容性的执行进展看 [docs/goal/rendering-compat.md](goal/rendering-compat.md)。

> **注意**
> 这份文档说的是当前结构和目标方向，不代表项目已经到了可日常使用、商用或其他生产可用的程度。真要这么用，风险得自己评估。

## 这个仓库现在想收敛到哪里

- 构建一个可嵌入的 Rust `ZeroWebView` 库
- 构建一个完整浏览器应用
- 在开源协作下保持核心代码与演进节奏可控
- 让主线依赖尽量保持宽松许可证边界
- 用自动化测试、基准和文档约束 AI-first 开发流程

## 工作区分层

整个工作区共 33 个 workspace member：22 个库 crate、8 个应用入口（`apps/`）、2 个测试工具（`tests/`）和 1 个开发工具（`tools/icon-gen`，不随发布产物分发）。下文按「应用与进程入口 / 产品层和 API 层 / 引擎层 / 基础设施层 / 测试基础设施」分组列出。

### 应用与进程入口

| Path | 作用 |
|------|------|
| `apps/browser` | 桌面浏览器应用入口，基于 `browser-shell` + `host-runtime`，页面渲染与脚本固定经 `zero-renderer` IPC（发布二进制不再链接 `webview` / V8 / QuickJS），提供窗口模式与 `--headless` / remote debugging（WebSocket）入口 |
| `apps/renderer` | 独立渲染进程入口（`zero-renderer`），负责多进程 IPC 下的页面渲染与脚本执行，通过 stdin/stdout 管道与浏览器主进程通信 |
| `apps/image-decoder` | 图像解码进程（`zero-image-decoder`，D1）：renderer 对 PNG/JPEG/WebP 固定经此进程解码，以隔离不可信编解码器；SVG 仍由 WebView 的资源加载路径处理 |
| `apps/media-host` | 媒体宿主进程（`zero-media-host`，media-runtime-isolation 方案 C）：独立进程承载解码与媒体时钟——解码内核 `MediaKernel`（纯函数面，host 权威时钟 + 播放控制 + 推送面）、自走时钟事件循环（按内核唤醒截止等待，Idle 推进时钟，无固定节拍轮询）、状态/帧/元数据/错误自发推送事件面；webview 经 `media_proxy` 客户端接入（`media-process` feature 默认关），崩溃双路检测与退避重启（1s/2s/4s，n≤3）由客户端承担 |
| `apps/compositor` | 合成器进程（`zero-compositor`，C2）：Browser 固定经此进程合成——scroll transform bake、sync_token + Viz present、GPU mailbox fence + mmap 零拷贝、dma-buf fd 导出、owned window present surface、Linux landlock/seccomp 沙箱、GPU device-lost 模拟 + CPU 回退；Vulkan 真纹理 dma-buf 导出仍为后续 |
| `apps/webdriver` | WebDriver 服务（`zero-webdriver`）：W3C 协议 36 endpoint（session/导航/超时/元素族/execute sync+async/source/window 族/screenshot；webdriver goal 已收口归档 2026-09-08，screenshot 续作 webdriver-screenshot goal 亦已收口归档 2026-09-09） |
| `apps/webview-demo` | 最小演示程序，用于串起宿主窗口和渲染基础设施（wgpu/CPU 渲染静态文本） |
| `apps/android-browser` | Android 浏览器应用：Kotlin/Jetpack Compose chrome + `zero-android-browser` JNI 桥接层（cdylib，28 JNI 导出面），四进程角色 renderer×8/compositor/image-decoder，decoder/compositor 经 Android socket transport 复用共享 Rust role 循环；可用化 goal 已完成（2026-09-13，DC-1~4 ✅） |

### 产品层和 API 层

| Crate | 作用 |
|-------|------|
| `crates/webview` | 对外暴露稳定嵌入 API，屏蔽底层渲染细节；承载导航加载、脚本执行、Service Worker、Web Worker、WASM 自动桥接与 `SecurityContext` 安全检查等页面级能力 |
| `crates/browser-shell` | 浏览器产品层 UI-agnostic 数据模型：标签页（含导航历史、拖拽排序）、书签 / 文件夹、历史记录、下载、设置、地址栏自动补全、右键上下文菜单。它不直接画 UI，由 `apps/browser` 渲染 |

### 引擎层

| Crate | 作用 |
|-------|------|
| `crates/dom` | DOM 树、html5ever 集成、节点和文档模型、查询 / 序列化、事件、Shadow DOM、Range / TreeWalker、`FocusManager` |
| `crates/css-parser` | CSS tokenizer、parser、选择器和值解析、@规则（`@media` / `@container` / `@supports` / `@layer`）、`:has()`、calc/min/max/clamp、数学函数与命名颜色 |
| `crates/style-system` | 级联、继承、计算值、DOM 样式匹配、简写展开、`@media` / `@container` 评估、Transform / Transition / Animation、逻辑属性、`var()` 解析 |
| `crates/layout-engine` | 布局整合层（基于 taffy，Block / Flex / Grid / Position），把样式转换成布局树和几何输出，含 inline formatting（text-align / indent / float 排除 / tab-size / word-break 等） |
| `crates/engine` | 渲染主管线，负责串起解析、样式、布局、paint、dirty tracking、compositing；包含 DOM Bridge（V8 polyfill）、资源预加载、CSS 动画 / 过渡运行时 |
| `crates/canvas` | Canvas 2D 绘制能力（路径、变换、drawImage、shadow、Path2D、合成等） |
| `crates/media` | 媒体解码管线（media-playback / media-audio goal 的进程内 crate）：webm/Matroska + mp4 demux、VP9 解码（纯 Rust `rusty_vp9`）、AV1（`decode-av1` feature，系统 libdav1d）、H.264（`decode-h264` feature，OpenH264 + AAC 随期）、YUV→RGBA 帧转换、音频解码（mp3 / ogg-vorbis / opus / AAC）、`open_media` 容器嗅探自路由、播放驱动（`VideoPlayer` + `VideoClock` trait）、音频输出面（`NullSink` 可观测 / `audio-cpal` 真设备）、混音总线与 Web Audio 振荡器合成最小面 |
| `crates/paint-convert` | IPC 图元快照（`PaintSnapshotParams`）→ 渲染图元（`RenderPrimitives`）公共转换层（webdriver-screenshot goal 产物，compositor/browser/webdriver 三端共享的唯一映射实现） |

### 基础设施层

| Crate | 作用 |
|-------|------|
| `crates/render-foundation` | GPU/CPU 渲染、字体栈（fontdue + `freetype-raster` feature default-on：非 Ahem 路径用 FreeType 光栅化，提升与 Chromium 字体度量一致性；R1094 实测全 corpus oracle +232 零回归，是 broad 一致率显著提升的关键）、图片缓存 + GC、裁剪 / scissor、图元基础设施 |
| `crates/host-runtime` | 平台窗口、事件循环、surface 生命周期、输入事件（鼠标 / 键盘 / 触摸 / IME） |
| `crates/net` | HTTP/HTTPS（HTTP/1.1；HTTP/2 依赖 reqwest `http2` feature，当前未启用；**不支持 HTTP/3/QUIC**）、URL、导航历史、Cookie、WebSocket（tungstenite）、HTTP 响应缓存 |
| `crates/security` | 同源策略、CORS、CSP（含 `script-src-attr` / `unsafe-eval` / `wasm-unsafe-eval` / `strict-dynamic` 等完整指令）、HSTS 预加载、混合内容阻止 / 升级、权限模型、站点隔离、COOP/COEP，统一收敛到 `SecurityContext` 门面 |
| `crates/storage` | localStorage、sessionStorage、IndexedDB（KeyRange / Index / Cursor / Transaction）、Cache API、Service Worker 注册表、OPFS（`opfs` 模块：目录树/句柄/写流全语义 + per-origin 持久化底座，storage-opfs goal M1） |
| `crates/protocol` | IPC 消息、bincode 序列化、`PipeTransport` 帧协议、`SharedMemoryChannel`、`RendererHandle` / `ProcessManager`（多渲染进程管理与崩溃检测） |
| `crates/product-version` | 产品版本号（从构建日期推导，随 `zero-product-version` 分发） |
| `crates/runtime-config` | 运行时环境变量配置的唯一入口：集中定义并解析渲染后端、沙箱、compositor 等开关（`ENVIRONMENT_VARIABLES` 权威清单 + 统一解析函数），业务 crate 不直接读环境变量 |
| `crates/psl` | 公共后缀列表（PSL）解析与注册域名（eTLD+1）提取，接入 site-isolation（R3380） |
| `crates/wasm-sandbox` | 受控 WASM 执行环境（wasmi），host function 导入、fuel / 执行限制、错误传播 |
| `crates/script-sandbox` | 页面脚本 / 扩展脚本运行时：V8（`v8` crate，原 rusty_v8）/ QuickJS feature gate，含 Isolate / Context 管理、持久化 Context 复用、Dedicated Worker、ES Modules、错误处理与超时 |
| `crates/page-runtime` | WPT / TabWorker / `zero-renderer` 三条页面路径共享的页面运行时契约（`PageLoadHost` / `AsyncFetchHost` / `BlockingFetchHost` 等），让 in-process（webview）和 IPC（renderer）两种宿主复用同一套分阶段页面加载逻辑 |

> 另有两个本地 `[patch.crates-io]` 补丁 crate，不是普通业务 crate：`crates/taffy-local`（taffy 0.12 本地补丁，仓库已从 vendored 0.7.7 升级到 0.12.1，本地补丁仍补充 `cached_baselines()` 等访问器）与 `crates/html5ever-local`（html5ever 0.38.0 逐行 vendored，仅 tokenizer 对 EOF 截断处理指令的断面按现行 HTML 规范丢弃节点）。

### 测试基础设施

| Path | 作用 |
|------|------|
| `tests/integration` | 跨 crate 集成测试（DOM Bridge polyfill、多进程架构、安全管线、真实网站兼容性、产品层 smoke、HTML 行为兼容基线 `html_compat.rs` 等） |
| `tests/wpt-runner` | Web Platform Tests / reftest / 兼容性基础设施（按分类通过率报告、Chromium Oracle 像素对比）；reftest harness 会执行测试页 setup 脚本（DOM 变更、`requestAnimationFrame` / `takeScreenshot` / `getBoundingClientRect` 等）后再截图对比，覆盖靠脚本构造内容的用例；`product-smoke --struct-check` 另提供结构性回归门（兄弟盒重叠检测 + `--expect-class` 元素计数 + `--expect-lines` 行数断言），与像素 diff 门互补 |
| `tests/benchmarks` | benchmark 结果产物（不是 workspace member） |

> 另有 `tools/icon-gen`（`zero-icon-gen`），它是开发工具而非业务 crate：从源 SVG 生成 Linux / Windows / macOS 三端图标资产（PNG / ICO / macOS iconset / 运行时窗口 RGBA），不随发布产物分发。

## 从请求到像素的大致链路

现在主线上的数据流，大致可以这么看：

1. `net` 负责 URL、导航和资源获取（含 WebSocket 与响应缓存）。
2. `dom` 基于 `html5ever` 把 HTML 解析为 DOM 树。
3. `css-parser` 解析样式规则。
4. `style-system` 把选择器和规则匹配到 DOM 节点，生成计算样式。
5. `layout-engine` 把计算样式转换为布局树和几何信息。
6. `engine` 把布局结果转换为绘制命令、合成层与脚本桥接。
7. `render-foundation` 把图元输出到 GPU/CPU 渲染后端。
8. `host-runtime` 管理窗口和 surface，把帧显示到平台宿主。
9. `webview` 把这条链路包装成嵌入式 API，供 `apps/browser` 或第三方应用调用。
10. `zero-browser` 固定由 `apps/renderer` 独立进程承担步骤 2–7，经 `protocol` IPC 与浏览器主进程交互，并配合 image-decoder 与 compositor 子进程；`page-runtime` 让 browser IPC 宿主与嵌入式 `ZeroWebView` 的进程内宿主共享同一套页面加载契约。

这条链路已经能在测试、demo 和浏览器应用里跑起来，并且有大量单元 / 集成测试与 WPT 用例兜底；但离「真实网页 + 完整 JavaScript + 完整浏览器 UI」的成熟度仍有距离。js-dom 专项目标（P1b V8 原生 DOM 绑定）已于 2026-08-31 收官归档（双引擎 native_dom default-on）；媒体线三 goal（2026-09-05）与存储/Service Worker 两 goal（2026-09-06）均已收口整树归档；keyboard/editing 三 goal、webdriver goal（2026-09-08）与 webdriver-screenshot goal（2026-09-09）均已收口归档；M12/M14 首批拆分的 6 个子 goal（storage-opfs / page-wasm / android-browser / webdriver / web-components / event-loop-spec）已全部达成 DONE 并收口（2026-09-08～2026-09-13）；当前主线是渲染兼容性持续收口（上游 WPT reftest corpus default 16,073/17,049 ≈ 94.3%（本树基线口径 stable ~976F，2026-11-27；旧谱系 16,594/~680F 因各 clone wpt-data 分叉经 R5566 定谳不可比））、CDP 协议兼容（cdp-protocol goal 2026-09-16 DONE，Playwright 绿步 33 转守成维持）、桌面浏览器产品化（desktop-browser goal 2026-09-27 M5 收口 DONE 转守成，DC-1~5 ✅）与十四个新立子 goal（devtools 2026-09-17 完成转守成——Chrome DevTools frontend 复用调试面板、web-api-batch2 2026-09-24 M4 收口——Clipboard + Fullscreen、security-hardening 2026-09-25 R11 终判 DONE——CSP 强制接线 + Mixed Content + HSTS + permissions 语义层、desktop-browser 2026-09-27 M5 收口 DONE——真窗口主链路 + 导航/标签/内容工具/数据面、timing-animation-compat 2026-09-28 M4 收口 DONE——计时/动画面基线 23.2%→70.5%、net-api-compat 2026-10-01 M4-S29 收口 Completed——网络 API 面基线 25.8%→79.7%（2026-10-13/14 M5 重入：websockets 376/376 = 100%）、encoding-compat 2026-10-02 M4 收口 Completed——编码面基线 6.1%→99.96%；svg-compat / workers-compat / webgl-compat 三个 WPT 分域 compat goal 已收口归档（2026-10-21/23），navigation-compat M3 收口（2026-10-21，M3 全量 473P/584 案行，DC-3 按获批最小面口径）；2026-10-08 立项的候选 goal 已十二项收口（fileapi 493/499、webmessaging、webstorage 1251/1251、cookies 533/533、performance-api 191/293、console 28/28、touch-events 可执行面 30P、selection 2968/2970、compression 245/318、webcrypto 67,877/70,920（2026-11-10 v3 重跑收口）、page-state 41/41、dnd 437/446），html-semantics Active 推进（守成巡查轮至 s1000，2026-12-11），pointerlock ✅ 2026-10-20 完成归档（执行面 22/22 = 100%）；wptfyi-runtime DC-3 终局收口（2026-11-11——Test262 0→51,928 + encoding/wasm worker 变体面，三目录对基线净增 76,029 越线，goal 已收口归档））。

## 现在做到哪了

粗略说，仓库现在分成三档：

- **核心内核已有实质实现**: dom、css-parser、style-system、layout-engine、engine、render-foundation、paint-convert、host-runtime、net、security、storage、protocol、canvas、media、wasm-sandbox、script-sandbox、page-runtime、product-version、psl、webview 都有可运行代码和对应测试。
- **产品层骨架已成，持续打磨**: `apps/browser`（桌面入口 + headless / remote debugging）、`browser-shell`（标签页 / 书签 / 历史 / 下载 / 设置 / 上下文菜单等数据模型）、`apps/renderer`（多进程渲染进程入口）、`apps/image-decoder`（D1 图像解码进程）、`apps/compositor`（C2 合成器进程）、`apps/webdriver`（WebDriver 服务 36 endpoint，含 screenshot）已打通，`apps/android-browser`（可用化 goal 已完成 2026-09-13）与桌面产品化（`apps/browser` desktop-browser goal 2026-09-27 M5 收口 DC-1~5 ✅——真窗口主链路 + 导航/标签/内容工具/数据面，四演示流守成门）已落地，但产品形态、稳定性和真实站点兼容性仍在推进。
- **当前主线**: 媒体线三 goal 已完成（2026-09-05 收口归档）——[media-playback](goal/archive/media-playback/master.md)（webm/VP9/AV1/H.264 解码 + fixture-mounted 播放面 + renderer 播放泵事件循环节拍，DC-1~5 ✅）、[media-audio](goal/archive/media-audio/master.md)（cpal 音频输出 + A/V 同步 + AudioContext 最小面 webaudio 50 用例 1418P/0F，DC-1~5 ✅）、[media-elements](goal/archive/media-elements/master.md)（HTMLMediaElement 语义面 WPT 640P/0F/13PF = 98.01%，DC-1~4 ✅）；js-dom 专项目标（P1b V8 原生 DOM 绑定）2026-08-31 收官归档（R383/R384 双引擎 `native_dom` default-on land、kill-switch 删除），归档见 [goal/archive/js-dom/](goal/archive/js-dom/master.md)；storage-cache-api 与 service-workers 两 goal 2026-09-06 收口整树归档（Cache API 真实现 + per-origin 持久化 WPT 449 subtest 全绿；SW 真实生命周期 + fetch 拦截 + Cache 集成三 runner 652 subtest 全绿），见 [goal/archive/](goal/archive/README.md)；keyboard/editing 三 goal 2026-09-08 收口整树归档（selection 套件 45P→2994P = 99.8%、execCommand 真应用 + 真实反射、隐式提交 3/3、键盘激活/导航/滚动默认动作双面接通），webdriver goal 同日收口归档（9→33 endpoint，DC-1~4 ✅），webdriver-screenshot goal 2026-09-09 收口归档（公共转换层 `zero-paint-convert` + GET /session/{id}/screenshot，33→34 endpoint，DC-1~4 ✅），见 [goal/archive/](goal/archive/README.md)；M12/M14 剩余面 2026-09-07 拆分为 6 个子 goal（storage-opfs——已完成归档 [goal/archive/storage-opfs.md](goal/archive/storage-opfs.md) / [page-wasm——已完成归档](goal/archive/page-wasm.md) / [android-browser](goal/archive/android-browser.md) / webdriver——已完成归档 [goal/archive/webdriver.md](goal/archive/webdriver.md) / web-components——已完成归档 [goal/archive/web-components.md](goal/archive/web-components.md) / event-loop-spec——已完成归档 [goal/archive/event-loop-spec.md](goal/archive/event-loop-spec.md)（2026-09-12，IO/RO 基线 + MO host 触发 default-on + per-task checkpoint default-on））；渲染兼容性（WPT/CSSWG reftest 对齐 Chromium Oracle）持续主动实施——上游 WPT reftest corpus **default 16,073/17,049 ≈ 94.3%**（本树基线口径 stable ~976F，2026-11-27——旧谱系 16,594/~680F 因各 clone wpt-data 分叉经 R5566 定谳不可比，R5006–R5471 修复族为旧谱系分段回收），**ruby-overhang 模型 flip default-on（R4422）与 vertical writing modes 线开动（vrl 根盒右缘锚定、sideways-lr 字形取向、正交流 fill 臂、vertical line_height 转置、vertical float、cascade 别名消解等，R4425–R4463）**、ruby-overhang gate 系列推进与 pre-line 强制断行贯通（R4385–R4421）、字体栈与垂直度量重建大族与 content-height 严格翻绿系列（R4365–R4384）、ruby-overhang slice B 收官（R4358–R4363）、display:run-in 深挖大族逐案收敛（R4324–R4344，css-display 56 fail 归因后 basic-004/009 等翻绿）、首个全量 chromium-oracle DC-14 strict 基线（真通过 538/4765 = 11.3%，R4348）、background 简写多层与滚动状态管线脚本化（R4349–R4354）、ruby-overhang 模型专项（R4355–R4357）、inline 子树 flatten walk 系列 default-on 翻转（R4299–R4313）、counter-style 族（R4314–R4321）、S11 style-key 缓存继承态碰撞修复（R4322）、margin-trim 通用化族（R4250–R4255）、`::scroll-marker` / `::scroll-button` 函数伪元素（R4256–R4264）、CSS filter url(#id) 引用 SVG filter 输出链与 CPU 光栅 alpha 保真三切片（R4273–R4284）、multicol-span-all 与 region-distribution 线（R4499–R4524）、边框/裁剪渲染线与 background-clip:text 恒色染色线（R4525–R4553）、垂直 width 族与 corner-shape 延伸、@container style() 廉价子切片、font-size 计算值确定性修复（R4556–R4927）、filter() 图像函数族（background-image / content / 简写槽 + CPU DropShadow 阴影通道，R5021–R5023）、aspect-ratio transferred 与 min-content / fit-content 族（IFC 行盒 float band 模型、叶/空 float AR、grid 内容关键字轨道、flex #10997，R5029–R5051）、css2.1 附录 E 绘制次序与 border-image / 行盒度量族（行内盒背景 z 序、half-leading 允许为负、border-image 角部对角分色，R5052–R5094）、run-in / abspos 行宽与塌穿族（OOF 剪枝、px max-height 钳制、contrast-color()，R5095–R5108）、calc 百分比基准 / U+000B 哨兵旁路 / SVG feDisplacementMap scale 补偿与 CSS filter 函数形式序列化改写 / 段落级 UBA dormant（R5109–R5124）、multicol 嵌套碎片化战役与 svg premult 直通（R5125–R5146）、3D 变换与圆角真几何族（perspective / rotateX / corner-shape / border-radius 弧带 / border-*-radius 侧边简写，R5147–R5181）、border-shape 随形与形角收尾 / SVG transform % / filter region 计算值族（随形 box-shadow 与渐变形状裁剪、形角 % 半径、SVG transform % 参考框、filter region 单位与 calc() 函数值 + 常量链源抑制，R5182–R5199）等系列持续收口（R3936–R5199）；布局依赖值两遍样式解析深域已立案（R4189，等用户点名）；残余缺口为 multicol 碎片化、R109 inline-as-block 等结构性问题（Phase A IFC / R2174 等深方向仍需用户点名授权；R1043 vertical-mode 线已于 2026-09 开动推进，见上）。完整 Web API 与真实网站交互兼容性是后续阶段。详见 [路线图](../ROADMAP.md)。

所以今天的 ZeroWeb 是一个内核已成形、产品层在打磨的浏览器工作区，但还不是一个做完的浏览器产品。

## 写代码时最该记住的约束

编码准则详见 [CLAUDE.md](../CLAUDE.md)。架构层面的关键约束：

- **许可证边界**: 核心路径优先 MIT、Apache-2.0、BSD 等宽松许可证依赖
- **架构边界**: `webview` 是稳定嵌入边界；`engine` 负责管线串联（不混入渲染图元）；`render-foundation` 负责 GPU/CPU 图元输出（不混入布局/样式逻辑）；`protocol` + `apps/renderer` 定义多进程契约
- **测试入口**: 使用 `make test` / `make reftest`（经 `scripts/test-guard.rs` OOM 包裹），不要裸跑 `cargo test`；渲染变更额外跑 `make product-smoke` / `make product-smoke-legacy`
- **诚实度量**: 渲染兼容性以 `make reftest-oracle`（Chromium Oracle 像素对比）为诚实通过率，同源 reftest 存在假通过仅作自一致性参考

## 建议的阅读顺序

第一次进仓库，按这个顺序读，通常最省时间：

1. [README.md](../README.md)
2. 本文档
3. [docs/specs/zero-web-spec-rfc.md](specs/zero-web-spec-rfc.md)
4. [docs/goal/zero-web/master.md](goal/zero-web/master.md)
5. 目标 crate 的 `README.md`
6. 对应 crate 的 `src/lib.rs` 和测试文件

## 比较好的切入点

如果你想开始动手，可以先看这几类事情：

- 扩展现有单元测试和集成测试
- 补充 WPT runner 的覆盖面、修渲染 / 布局兼容性缺口（见 `docs/goal/rendering-compat.md`）
- 打磨 `browser-shell` 产品层与 `apps/browser` 的真实窗口 / GPU 验收
- 推进 `webview` 与真实导航链路、`page-runtime` 契约的衔接
- 修补样式、布局和渲染的兼容性缺口
