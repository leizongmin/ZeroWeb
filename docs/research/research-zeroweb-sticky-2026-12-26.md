# ZeroWeb 粘性定位的几何一致性与滚动成本

**2026-12-26 · 预研完成，产品修复与整页验收待实施。** 先查同一段脚本写入滚动后能否立即读到新几何。截图使用脚本结束时的滚动量，即使截图正确，较早的几何读取和点击仍可能出错。历史 67/79 不能作为当前分支成绩。

## 实施入口

本次将第 2 节等处引用的 27 个仓库文件从研究快照 `d5d539b995` 对到 [main a31e87710f](https://github.com/leizongmin/ZeroWeb/commit/a31e87710f51f671b8642ed324c1685b7a29a339)。17 个文件内容相同，10 个有变化。以下是影响实施顺序的复核结果。第 1–6 节的源码行号保留原始版本，实施前按符号核对最新分支。

- [callbacks.rs](https://github.com/leizongmin/ZeroWeb/blob/a31e87710f51f671b8642ed324c1685b7a29a339/crates/engine/src/js_dom_bridge/callbacks.rs#L1836) 仍找不到 `__zw_set_scroll_offsets` 或 `set_runner_scroll_offsets`。[JS 发送端](https://github.com/leizongmin/ZeroWeb/blob/a31e87710f51f671b8642ed324c1685b7a29a339/crates/engine/src/js_dom_shim/part01.js#L5076) 有存在性检查，[Rust 接收端](https://github.com/leizongmin/ZeroWeb/blob/a31e87710f51f671b8642ed324c1685b7a29a339/crates/engine/src/js_dom_bridge/computed_style_cache.rs#L361) 仍在。先在实际运行环境检查注册和调用次数，再决定是否补注册，避免另一路已注册。见[截图与同步读取分开验收的原因](../learnings/bugs/2026-12/2026-12-26-sticky-scroll-snapshot-consistency.md)。
- [sticky.rs](https://github.com/leizongmin/ZeroWeb/blob/a31e87710f51f671b8642ed324c1685b7a29a339/crates/engine/src/paint/painter/sticky.rs#L186) 仅将包含块判断从 `match` 改写成 `!matches!`，轴求解器未变。全量绘制、局部绘制、命中缓存和 renderer 的 rect 桥仍有第 2 节所述分叉。保留既有正常流和表格修复。
- [行内偏移表](https://github.com/leizongmin/ZeroWeb/blob/a31e87710f51f671b8642ed324c1685b7a29a339/crates/layout-engine/src/inline_finalization.rs#L1168) 仍会对通过筛选的 inline 解析 inset。[scrollIntoView](https://github.com/leizongmin/ZeroWeb/blob/a31e87710f51f671b8642ed324c1685b7a29a339/crates/engine/src/js_dom_shim/part04.js#L9181) 的窗口回退仍写 `scrollTo(0, newTop)`。第 3 节两项诊断需分别用实页验证。

### 建议拆分与交接

| 阶段 | 改动范围 | 进入下一阶段前要拿到的证据 |
|---|---|---|
| B0 复现 | 从接手时的干净提交构建，先跑下方夹具和第 5 节基线。另测根滚动和子容器，暂不改求解器 | 记录脚本写入、宿主接收、几何读取、最终截图与实际命中的先后和版本，标出第一处差异 |
| B1 同步与几何 | 先处理 JS 到宿主的同步及回零，再处理无 DOM 变更时的快照读取。保留全量求解，局部绘制无法保证一致时先走全绘。按相同滚动输入生成命中与 API 所需几何 | 同步读、下一帧、插入及重排、导航复用均有回归。逐项核对第 3 节两页和第 4 节五个子测。每个修复随提交带常驻断言 |
| A 去掉整树复制 | 布局保持只读，沿原树解算局部偏移。全量与局部绘制、命中、几何读取共用一份结果 | 与 B1 在同一轨迹逐片段比对，分别统计绘制克隆、命中缓存重建和发布字节 |
| B 增量更新 | 先做全量约束数组，再按滚动容器及祖先依赖更新 | 与 A 比较随机滚动、回零和失效重建。验证无关容器未重算 |
| C 异步合成 | 仅在可同步发布变换、裁剪和输入映射时启用 | 实际显示帧与点击目标一致。另测[合成器尚未确认滚动时的回退绘制](../learnings/bugs/2026-12/2026-12-24-compositor-scroll-fallback-keeps-page-images-and-edge-glyphs.md) |

**并行边界。** 夹具和 WPT 逐项对照可与滚动桥排查同时进行。改 `callbacks.rs`、`computed_style_cache.rs`、shim 或 Painter 前核对其他流的最新改动，尤其保留已有缓存和布局失效逻辑。只补缺失的注册及回归，严禁整文件恢复历史版本。研究供专项参考，沿用 [CSS 目标](../goal/wptfyi-css.md)和[渲染目标](../goal/rendering-compat.md)的排期与计分规则。

### 最小同页复现

把下段保存为独立 HTML，在 Chrome 与 ZeroWeb 分别运行。读取 `window.stickyResult`。以下是预期值，尚未实测。容器边框为 3px，在其内沿量取 client 坐标。初始和回零时 offset 为 (20, 50)，滚动后同步及下一帧为 (95, 150)，此时 client 坐标仍为 (20, 50)。平移后 client 坐标变为 (28, 55)，offset 不变。五条记录都要存在且通过。另取移动前后不重叠的点检查命中，并用真实点击核对显示帧。

```html
<!doctype html><meta charset="utf-8"><title>Sticky paired geometry</title>
<style>
body{margin:0}#s{width:200px;height:200px;position:relative;overflow:scroll;overflow-anchor:none;border:3px solid}
#t{position:sticky;top:50px;left:20px;width:100px;height:100px;background:green;z-index:1}
#pad{width:2000px;height:2000px}
</style><div id="s"><div id="t"></div><div id="pad"></div></div><pre id="out"></pre>
<script>
const s=document.getElementById('s'),t=document.getElementById('t'),rows=[];
function read(phase,x,y,dx=0,dy=0){
 const b=s.getBoundingClientRect(),r=t.getBoundingClientRect(),a=t.getClientRects();
 const l=b.left+3+20+dx,h=b.top+3+50+dy;
 const same=(a,b)=>Math.abs(a-b)<0.05;
 const hit=document.elementFromPoint(l+10,h+10)===t;
 const pass=s.scrollLeft===x&&s.scrollTop===y&&same(l,r.left)&&same(h,r.top)&&
   t.offsetParent===s&&t.offsetLeft===20+x&&t.offsetTop===50+y&&a.length===1&&
   same(a[0].top,h)&&same(a[0].left,l)&&hit;
 rows.push({phase,pass,hit,actual:[s.scrollLeft,s.scrollTop,r.left,r.top,t.offsetLeft,t.offsetTop,a.length]});
}
window.addEventListener('load',()=>{
 read('initial',0,0);s.scrollLeft=75;s.scrollTop=100;read('sync',75,100);
 requestAnimationFrame(()=>{
  read('raf',75,100);t.style.transform='translate(8px,5px)';read('transform',75,100,8,5);
  t.style.transform='none';s.scrollLeft=0;s.scrollTop=0;read('reset',0,0);
  window.stickyResult=rows;document.getElementById('out').textContent=JSON.stringify(rows,null,2);
 });
});
</script>
```

## 1. 基线能证明什么

- [指定提交 5631b036](https://github.com/leizongmin/ZeroWeb/commit/5631b036d4cc8f85c1841005366cd98e72d8c771) 的提交说明记载 sticky 自比 36/79 → 67/79，strict 20 → 58，33 项转绿、2 项转红。按这两个总数推算为 12 项普通失败、9 项普通通过但未达 strict，合计 21 项待核验。没有逐项 JSON，无法给这 21 项分配根因，也无法从 58 反推严格可信和近纯色可疑各几项。css-position 200/260（148 strict）、css-tables 142/181（85 strict）也是历史记录。
- 核验冻结于 [main d5d539b995](https://github.com/leizongmin/ZeroWeb/commit/d5d539b995c5624ef92af4d33149e1b3a399c6ef)。中间快照 faa286ba、64cfead2 与最终冻结点间已核对改动。指定提交与冻结点的 [sticky.rs](https://github.com/leizongmin/ZeroWeb/blob/d5d539b995c5624ef92af4d33149e1b3a399c6ef/crates/engine/src/paint/painter/sticky.rs#L24) 内容相同，Git blob 为 `7d1fa631d4c477502ed72d362ca05a7bf8a441c7`。日期按上海时间。后续提交需重新比对。
- **构建来源有风险。** 指定提交的 [callbacks.rs L1841](https://github.com/leizongmin/ZeroWeb/blob/5631b036d4cc8f85c1841005366cd98e72d8c771/crates/engine/src/js_dom_bridge/callbacks.rs#L1841) 确有同步回调，但 [L3858 附近](https://github.com/leizongmin/ZeroWeb/blob/5631b036d4cc8f85c1841005366cd98e72d8c771/crates/engine/src/js_dom_bridge/callbacks.rs#L3858) 也有逐字符断行。仓库的 [修复记录](https://github.com/leizongmin/ZeroWeb/blob/d5d539b995c5624ef92af4d33149e1b3a399c6ef/docs/learnings/bugs/2026-12/2026-12-26-parallel-stream-corrupted-commit-merge-propagation.md#L7) 说明同一批损坏与整文件恢复。冻结点的 [注册区](https://github.com/leizongmin/ZeroWeb/blob/d5d539b995c5624ef92af4d33149e1b3a399c6ef/crates/engine/src/js_dom_bridge/callbacks.rs#L1836) 从 modal 直接进入 popover，整文件不再含 `__zw_set_scroll_offsets` 或 `set_runner_scroll_offsets`。未在已核对入口发现替代注册。无法据此断定当时跑的二进制对应哪个工作树，也不能将原成绩直接记到当前 main。
- **原研究执行范围。** 只读 GitHub、核对 11 个 WPT 文件 Git blob、Node v24.24.0 隔离执行指定 JS 分支，并用合成输入自检像素差与结果分类脚本。无可启动的本地 Chrome，缺 Rust 构建工具，未运行 ZeroWeb、Chrome 整页、79 项套件或性能测试。下文数值均标明来源或用途。此次入库仅更新文档。

## 2. 实际调用链和分叉

下表路径从仓库根开始。锚点固定在核验版本。

| 路径 | 已核验的调用和数据 | 直接后果 |
|---|---|---|
| 布局 | [converter](https://github.com/leizongmin/ZeroWeb/blob/d5d539b995c5624ef92af4d33149e1b3a399c6ef/crates/layout-engine/src/converter/mod.rs#L349) 保持正常流，[engine](https://github.com/leizongmin/ZeroWeb/blob/d5d539b995c5624ef92af4d33149e1b3a399c6ef/crates/layout-engine/src/engine.rs#L3300) 提取 is_sticky，L3506 同时计入 is_relative。[postprocess](https://github.com/leizongmin/ZeroWeb/blob/d5d539b995c5624ef92af4d33149e1b3a399c6ef/crates/layout-engine/src/engine/postprocess.rs#L5729) 排除 sticky | 保留既有修复。不要重复处理取消 relative 预偏移、table 回流、浮动和定位收集的滚动补偿、td/th/table 的静态 offsetParent 特例 |
| WPT 截图 | [reftest_scripts](https://github.com/leizongmin/ZeroWeb/blob/d5d539b995c5624ef92af4d33149e1b3a399c6ef/tests/wpt-runner/src/reftest/reftest_scripts.rs#L135) 传 None 注册 DOM 回调，执行脚本与 load，L408–423 单独 dump 最终滚动。[reftest](https://github.com/leizongmin/ZeroWeb/blob/d5d539b995c5624ef92af4d33149e1b3a399c6ef/tests/wpt-runner/src/reftest.rs#L701) 的 engine-direct L747 或 WebView L1137 注入 set_scroll_offsets | 截图能收到脚本终值，即使同步读回调缺失。脚本先读 rect 再决定滚动时，最终 dump 无法补救早先的空读 |
| 主绘制 | [pipeline](https://github.com/leizongmin/ZeroWeb/blob/d5d539b995c5624ef92af4d33149e1b3a399c6ef/crates/engine/src/pipeline/mod.rs#L2217) → [Painter::paint](https://github.com/leizongmin/ZeroWeb/blob/d5d539b995c5624ef92af4d33149e1b3a399c6ef/crates/engine/src/paint/painter/mod.rs#L2355) 抽出 html 根记录，过滤 html/body，解析选择器。L2643–2654 has_sticky_box → layout.clone → apply_sticky_offsets → paint_node | 只在这次全量 paint 内移动克隆。原 layout.root 不变。无 sticky 仍可能扫完整树 |
| 预绘制与绘制 | [walk_sticky](https://github.com/leizongmin/ZeroWeb/blob/d5d539b995c5624ef92af4d33149e1b3a399c6ef/crates/engine/src/paint/painter/sticky.rs#L200) 用自然位置与滚动后的祖先原点解局部 dx/dy，写回 x/y，并把已移动原点向下传。[收集与递归](https://github.com/leizongmin/ZeroWeb/blob/d5d539b995c5624ef92af4d33149e1b3a399c6ef/crates/engine/src/paint/painter/mod.rs#L1411) L1413、1520、4230、4858 分别在浮动、定位、根收集和子绘制使用滚动 | 求解时考虑滚动与绘制时减滚动各有用途。把视觉绝对坐标直接写为局部偏移会双扣。fixed 的预遍历重置与 L4225 所记根绘制限制须分测 |
| 局部与预算绘制 | [incremental_paint](https://github.com/leizongmin/ZeroWeb/blob/d5d539b995c5624ef92af4d33149e1b3a399c6ef/crates/engine/src/pipeline/mod.rs#L2436) 传 false，L2540 进 [paint_in_rect](https://github.com/leizongmin/ZeroWeb/blob/d5d539b995c5624ef92af4d33149e1b3a399c6ef/crates/engine/src/paint/painter/mod.rs#L3263)，直接走 paint_node_in_rect。true 分支及 incremental_render 走全量。[预算入口](https://github.com/leizongmin/ZeroWeb/blob/d5d539b995c5624ef92af4d33149e1b3a399c6ef/crates/engine/src/pipeline_budget.rs#L308) 走 paint，所查分支未见 set_scroll_offsets | 局部入口绕过主入口的选择器解析和 sticky 预处理。实际触发比例须打点。不能假定所有增量路径都如此 |
| 产品命中 | [build_hit_test_cache](https://github.com/leizongmin/ZeroWeb/blob/d5d539b995c5624ef92af4d33149e1b3a399c6ef/crates/engine/src/pipeline/mod.rs#L1675) 取 cached_layout.root，[HitTestCache::from_document](https://github.com/leizongmin/ZeroWeb/blob/d5d539b995c5624ef92af4d33149e1b3a399c6ef/crates/engine/src/hit_test.rs#L216) 在失配重建时另 clone，命中时复用 Arc。[renderer](https://github.com/leizongmin/ZeroWeb/blob/d5d539b995c5624ef92af4d33149e1b3a399c6ef/apps/renderer/src/runtime.rs#L1773) 发布 rect、overflow、elementFromPoint，[IPC](https://github.com/leizongmin/ZeroWeb/blob/d5d539b995c5624ef92af4d33149e1b3a399c6ef/apps/renderer/src/paint_export.rs#L727) 导出快照 | 没有消费临时绘制树。[deepest_node_at](https://github.com/leizongmin/ZeroWeb/blob/d5d539b995c5624ef92af4d33149e1b3a399c6ef/crates/engine/src/hit_test.rs#L939) 按深度选候选且注明裁剪欠缺，L1174 读布局 scroll_x/y 也不能替代 Painter 的 map。[DOM 命中](https://github.com/leizongmin/ZeroWeb/blob/d5d539b995c5624ef92af4d33149e1b3a399c6ef/crates/engine/src/element_from_point.rs#L39) 和实际点击都需验证 |
| 同步脚本 | [part05 setter](https://github.com/leizongmin/ZeroWeb/blob/d5d539b995c5624ef92af4d33149e1b3a399c6ef/crates/engine/src/js_dom_shim/part05.js#L942) → [part01](https://github.com/leizongmin/ZeroWeb/blob/d5d539b995c5624ef92af4d33149e1b3a399c6ef/crates/engine/src/js_dom_shim/part01.js#L26892) _zwFireScroll → L5058–5079 dump 与 typeof 守卫。[Rust 接收端](https://github.com/leizongmin/ZeroWeb/blob/d5d539b995c5624ef92af4d33149e1b3a399c6ef/crates/engine/src/js_dom_bridge/computed_style_cache.rs#L361) 仍在，变化会清 HANDLE_RECT_CACHE、GEN_RECT_CACHE、pending rect cache | 当前注册缺口会被守卫静默跳过。恢复后还需测同值、回零、导航及跨用例重置。dump 跳过 @handle 和零项，html 独立导出。全量替换时省略零可行，改增量后必须显式发送回零和删除 |
| 几何读 | [进程内回调](https://github.com/leizongmin/ZeroWeb/blob/d5d539b995c5624ef92af4d33149e1b3a399c6ef/crates/engine/src/js_dom_bridge/callbacks.rs#L1128) 的 selector 臂 L1259–1354 用 pending/状态门再查快照。[renderer rect](https://github.com/leizongmin/ZeroWeb/blob/d5d539b995c5624ef92af4d33149e1b3a399c6ef/crates/engine/src/rect_bridge.rs#L501) 无未处理 mutation 时直读快照，L611 pending 回退可重算。[另一组布局重建](https://github.com/leizongmin/ZeroWeb/blob/d5d539b995c5624ef92af4d33149e1b3a399c6ef/crates/engine/src/js_dom_bridge/computed_style_cache.rs#L4246) 和 L7370 同样可应用偏移 | 仅滚动不一定产生 mutation。清 pending 缓存无法修复快照直读。runner helper L404–422 把 html 放入普通 map，又传 None/None，普通 visible 根在 scroll_paint_delta L688 可被过滤。Arc::make_mut 仅共享时复制 |
| 用户滚动 | [app_input](https://github.com/leizongmin/ZeroWeb/blob/d5d539b995c5624ef92af4d33149e1b3a399c6ef/apps/browser/src/app_input.rs#L165) 更新物理像素滚动状态，派发用户滚动，异步开关开启且有 submission 时调 [set_scroll](https://github.com/leizongmin/ZeroWeb/blob/d5d539b995c5624ef92af4d33149e1b3a399c6ef/apps/browser/src/compositor_client.rs#L1671)，另有平滑滚动入口 | 该分支未直接调用 Painter::paint。旧图元平移期间 sticky 是否跟帧须采样。严禁由全量 paint 有克隆推断每个滚轮帧都克隆 |

**首次复现。** 同一页的子 scroller 和根各做 0 → 100 → 100 → 0，且不写 DOM。在 runner、WebView 和 renderer 分别记录回调类型、宿主接收次数、归一化滚动版本、同步 rect、最终 dump 与显示帧。重复同值允许收到调用，解算版本不应推进。测 selector、已连接 handle、改名后身份与导航复用。单独核对 reftest 在无 snapshot 且无 pending 时是否返回空串。即使重接回调也要修复该读路径。

## 3. 两项疑似误判怎样定位

固定 [上游 WPT 6a30b4b87d](https://github.com/web-platform-tests/wpt/tree/6a30b4b87db0ce41d4d3a42e947081e6acba870d/css/css-position/sticky)。这是独立参照，未取得当轮本地 wpt-data 的版本和逐案日志，不能认定两者逐字相同。

### 3.1 nested-inline 的横向误差如何与纵向钳制分开

[测试页](https://github.com/web-platform-tests/wpt/blob/6a30b4b87db0ce41d4d3a42e947081e6acba870d/css/css-position/sticky/position-sticky-nested-inline.html) 与 [参考页](https://github.com/web-platform-tests/wpt/blob/6a30b4b87db0ce41d4d3a42e947081e6acba870d/css/css-position/sticky/position-sticky-nested-inline-ref.html) 使用 Ahem 25px、行高 1。以每个 scroller 内沿为原点，参考页给出下表。外层 X、内层 XX 的可见墨迹才是这里的目标，外层元素矩形还可能包含内层，不能直接当作一个字宽。

| scrollTop | 外层 X 左上 | 内层 XX 左上 | 外层局部 dy | 内层额外 dy |
|---:|---:|---:|---:|---:|
| 50 | (0,100) | (25,100) | 0 | 0 |
| 125 | (0,50) | (25,60) | 25 | 10 |
| 225 | (0,50) | (25,50) | 125 | 0 |

推导采用自然 y=150、包含块底=300、字高=25。第三组底界 300−225−25=50，内层不能再推至 60。两层水平方向 inset 都是 auto，当前轴函数 L130 必返 0。出现 x 错位时先查自然行内放置、文本归属和定位标记，再查滚动原点。提交的 0.0102 无法直接反推出偏差多少像素。

1. 加临时观测点，记录每个字符的 owner、行号、原始片段 x/y、基线、布局盒、上报矩形、是否由父 IFC 绘字、绝对定位指示块的 CB、最终 glyph 和 clip。用同页 scrollTop=0、去 sticky 保留布局、移除绝对标记三种独立派生诊断页定位首处分歧。原 WPT 文件保持不变。
2. [inline_finalization.rs L1153](https://github.com/leizongmin/ZeroWeb/blob/d5d539b995c5624ef92af4d33149e1b3a399c6ef/crates/layout-engine/src/inline_finalization.rs#L1153) 的构表门排除 absolute/fixed，未限定 Relative，L1175 对通过门的 inline 直接解析 inset。L2398 在水平流默认启用，L2741 把偏移写进存储片段，[text.rs L2372](https://github.com/leizongmin/ZeroWeb/blob/d5d539b995c5624ef92af4d33149e1b3a399c6ef/crates/engine/src/paint/painter/text.rs#L2372) 重跑路径也会读表。若两层进入同一遍历且原值保留，可能出现静态累计 50/110px。此为可证伪的纵向风险，不能解释纯横向差。先用 `ZW_RELPOS_INLINE_SHIFT=0` 单因素对照，验证实际走过该分支。修复时只让 relative 自身贡献静态 inset，保留真实 relative 祖先传递与 inline 分段。
3. [LayoutBox 的上报矩形](https://github.com/leizongmin/ZeroWeb/blob/d5d539b995c5624ef92af4d33149e1b3a399c6ef/crates/layout-engine/src/types/mod.rs#L163) 保存独立 y/h。[hit_test.rs L603](https://github.com/leizongmin/ZeroWeb/blob/d5d539b995c5624ef92af4d33149e1b3a399c6ef/crates/engine/src/hit_test.rs#L603) 与 hit_extent 优先读它，预绘制只改 x/y。即使直接把移动树传给命中，自身 dy 也可能丢失。L615–617 按 NodeId 覆写，且 [part04 L21531](https://github.com/leizongmin/ZeroWeb/blob/d5d539b995c5624ef92af4d33149e1b3a399c6ef/crates/engine/src/js_dom_shim/part04.js#L21531) 正常路径只返单矩形，需增设换行、匿名片段和多片段同节点用例。
4. 上游页在三个 scrollTop 写入后调用 `querySelectorAll('.sticky')`，实际类名为 outerSticky/innerSticky。[辅助脚本](https://github.com/web-platform-tests/wpt/blob/6a30b4b87db0ce41d4d3a42e947081e6acba870d/css/css-position/resources/ref-rectangle.js) 对空列表抛错。隔离执行已确认空数组分支。对照时保留 pageerror，检查写入确已发生、Ahem 已加载、六块可见且无红蓝泄漏。不要把缺少蓝色标记当成几何通过，也不要把这处异常单独归为主因。

### 3.2 on-minimum-scale 要求同画面，允许不同的 scrollX

[测试页](https://github.com/web-platform-tests/wpt/blob/6a30b4b87db0ce41d4d3a42e947081e6acba870d/css/css-position/sticky/position-sticky-on-minimum-scale.html) 末块 sticky right:0，[参考页](https://github.com/web-platform-tests/wpt/blob/6a30b4b87db0ce41d4d3a42e947081e6acba870d/css/css-position/sticky/position-sticky-on-minimum-scale-ref.html) 末块为普通 inline-block，均调用 instant scrollIntoView。按 [CSS Position §3.4.1](https://drafts.csswg.org/css-position-3/#sticky-pos) 的已偏移位置与 [CSSOM View](https://drafts.csswg.org/cssom-view/#determine-the-scroll-into-view-position) 的 inline nearest 推导，在 800×600、DPR 1、无缩放、滚动条不占宽的桌面条件下可得以下预期。

| 页 | 自然 x | 调用前预期可见坐标 x | 预期 scrollX | 末块最终区域 |
|---|---:|---:|---:|---|
| sticky | 1200 | 400 | 0 可成立 | x=[400,800)，y=[0,100) |
| ref | 1200 | 1200 | 800 | 同上 |

400×100 / (800×600) ≈ 0.08333 与提交比例相符，仅支持“半屏色块不同”假设。不能由差异率确定哪一侧错。移动端另报 layout viewport、visualViewport.offsetLeft/width/scale、DPR 与实际 scrollX，禁止硬套桌面数字。

[part04 L9135–9181](https://github.com/leizongmin/ZeroWeb/blob/d5d539b995c5624ef92af4d33149e1b3a399c6ef/crates/engine/src/js_dom_shim/part04.js#L9135) 首先读宿主 rect。空串直接返回，拿到矩形后只处理 block 与 overflow-y，窗口回落固定 scrollTo(0,newTop)。本次 Node 针对此方法仅隔离执行该段，模拟无可滚祖先，输入空串时没有调用，分别输入 400,0,400,100 与 1200,0,400,100 都得到 scrollTo(0,0)。隔离探针使用 `64cfead2bd` 的 part01.js L5058–5079 与 part04.js L9099–9192。两段在 `a31e87710f` 仍相同，探针未模拟完整 DOM 或排版。

判别顺序为脚本期有无真实布局 → 调用前两侧 rect → inline nearest 与实际滚动值 → dump 中 html → 根滚动钳制 → 红色区域。若两侧空读，先补初始可读几何。若 ref 有有效框但 x 不动，再补双轴与从内到外传播，考虑 scroll-margin、scroll-padding、写向、RTL 有符号范围、container 选项及每层滚后重算。若 dump 正确而图错，查根偏移所有权。增加已横滚时仅纵向对齐不归零、target 已可见、target 比视口大、直接 scrollTo 与容器嵌套等对照。

### 3.3 其他待测几何边界

- [Position §3.4](https://drafts.csswg.org/css-position-3/#sticky-pos) 区分 border edge 与 position box，后者涉及 margin 及距包含块边界的限制。现函数直接用 cb_end−size，未显式接收对应 margin。单测正负 margin、CB 余量不足和恰好贴边。
- 超大盒需按 **包含块写向** 调整有效末侧 inset，可为负。现有 L222 读 sticky 自己的 direction，纵轴固定 false，双侧过约束时只处理优先方向。构造 CB 足够大、横向 LTR、port=[0,100]、size=80、左右各 30、pos=60，规范推算有效 right=−10、目标 x=30，当前函数分支返回 dx=0。补反向、vertical-rl、单端 auto、百分比与 calc，Chrome 对照后再改数学。
- fixed 自身可滚、transform/contain 捕获 fixed、根零滚转非零、overflow:hidden 可程序滚与 clip 不可滚、表格 sticky 单元格及其内部普通 sticky、scrollbar gutter、动态插入、字体加载、跨行与多列均应单列。以上是风险清单，不能冒充其余失败名单。

## 4. 先有共享偏移表，再增量求解

**成本模型。** N 为布局盒数，F 为实际片段数，B 为需复制的嵌套载荷，K 为有效 sticky 约束数，D 为受改动影响的约束及依赖闭包，E 为被访问的依赖边，V 为该帧提交或重绘量。O 的单位按遍历条目计，分配字节另报。以下为设计上界或目标，不是计时结果。

| 路线 | 布局或冷启动 | 纯滚动的 sticky 工作 | 主要取舍 |
|---|---|---|---|
| 当前全量预绘制 | 无独立索引 | 存在性最坏 O(N)，命中后复制 O(N+B)、遍历 O(N)，另加溢出子树扫描 | 简单。临时树未发布。布局盒含 Vec 子树、行片段与多种表，不能以 sizeof(LayoutBox)×N 估算全部字节 |
| A 独立局部偏移表 | 布局发布时记录 has_sticky、盒号和片段归属 | 第一阶段沿现有树只读求解 O(N)，无整树复制。无 sticky 时直接跳过 | 易逐盒对账。需改完全部消费者，仍有全树访问 |
| B 约束数组加按滚动容器索引 | 利用已有布局遍历构建局部坐标、静态范围和依赖，目标 O(N+F+K+边数)，溢出聚合单列 | 先按序全量 O(K)，然后按脏集 O(D+E)，再加 V。最坏 D=K | 降低稀疏滚动成本。需要稳定标识、祖先依赖、版本管理和回退 |
| C 合成器属性更新 | 复用 B 的上下文，发布变换、裁剪、绘制范围和输入映射 | 合成滚动更新受影响属性，主线程按需追平。无法复用图元时回 B | 解决旧图元随整页滚走的问题。需证明显示、输入、脚本的时间关系 |

[LayoutBox 声明](https://github.com/leizongmin/ZeroWeb/blob/d5d539b995c5624ef92af4d33149e1b3a399c6ef/crates/layout-engine/src/types/mod.rs#L161) 为派生 Clone，L275 children 是 Vec，L564 inline_layout 含行片段。has_sticky_box 遇首项即停，无 sticky 反而扫到末尾。scroll_paint_delta 对有记录的容器会求一次 extent，walk_sticky L310 对滚动包含块再求，绘制和收集还有独立调用。[extent L884](https://github.com/leizongmin/ZeroWeb/blob/d5d539b995c5624ef92af4d33149e1b3a399c6ef/crates/engine/src/paint/painter/mod.rs#L884) 自身遍历子树且有剪枝。应计实际 visits，避免直接断言必为平方复杂度。先记录预移前后范围差，再以正常流范围及规范需要的溢出作为统一输入，禁止在移动后的克隆上反馈改变同帧钳制。

### 数据、求解与发布

1. **稳定身份。** 布局代内使用 (document_epoch, layout_epoch, box_index, fragment_index)，NodeId 只建反向一对多索引。可让片段共享同一 sticky 约束组，保留各自正常流矩形和归属。无独立盒的纯 inline 也能登记。容器原点、定位提升、裁剪、变换与文字路径都绑定到同一空间。不要对同一 inline 的每个字单独钳制。
2. **静态约束。** 每轴存 scroll_id、正常流 border range、position-box 有效边距、CB range、port、解析 inset 与 auto 位、CB 写向、fixed 归属和祖先依赖。所有范围先转到同一 scroller 内容坐标。最近滚动容器、普通 CB、offsetParent 各有用途。按根到叶排序。若只改变滚动量，用 port+实际滚动量移动约束窗，布局位置保持不变。
3. **分开两种祖先位移。** [Blink PerAxisData::ComputeOffset](https://chromium.googlesource.com/chromium/src/+/refs/heads/main/third_party/blink/renderer/core/page/scrolling/sticky_position_scrolling_constraints.cc#69) 将 sticky 与其 CB 之间的祖先贡献 A 仅作用于盒，将 CB 到滚动容器之间的贡献 C 同时作用于盒和 CB。可按 box=B₀+A+C、cb=C₀+C 求自身 delta。A、C 取同一坐标空间的互斥路径和，不重复算祖先。跨滚动容器的共同平移只影响外层投影。现有递归已隐含部分继承，迁移时以逐盒轨迹核对。
4. **增量。** 每个滚动节点挂约束列表，另存后继索引。按轴规范化实际值，变化才入队，同一版本去重，祖先先于后代。祖先总贡献变化也要传播，即使局部 delta 未变。只在有效输入均相同才剪枝。内外滚动同批按终值统一求解。写后同步读需要立即结算，不可跨可观察读取合并。避免为每帧复制整个密集表，用分块复用、脏页更新或带代际的局部记录，统计发布成本。
5. **失效。** 重排、换行、字体或图片尺寸、表格重排、节点迁移、display/overflow/position/写向与 fixed CB 更改重建受影响约束，未知影响全量重建。只改 inset、viewport 或 zoom 时重算对应依赖，若触发重排先更新布局。只改 transform 且不改变 CB 时更新投影和裁剪。滚动驱动动画若引起布局，不能走纯滚动捷径。导航清空索引与 TLS，版本不匹配丢弃旧帧，禁止叠加旧 delta。
6. **提交。** 共用不可变 LayoutSnapshot 加带版本的 ScrollSnapshot、StickyOffsets 和 clip/transform 引用。发布键含导航、布局、样式/约束、视口及滚动版本，输入携带 presentation frame id。脚本同步读使用最新已提交脚本变更，异步用户输入按实际呈现帧反投影。分别记录二者的序号，不能假设同一时钟。参考 [Chromium cc 属性树](https://chromium.googlesource.com/chromium/src/+/HEAD/cc/trees/property_tree.cc#513) 以这帧变换使用的滚动量驱动 sticky，防止先于画面移动。根平移只允许一个消费者负责，脚本与用户事件同步必须防回送。

### 同一份状态，按 API 投影

| 消费者 | 所需结果与易错点 |
|---|---|
| 全量、局部和合成 | 相对父坐标只施加自身局部 delta 一次。浮动、定位后代、文字、装饰、clip、阴影、剔除与延迟绘制共享同一变换链。提升到其他绘制作用域的后代携带空间引用。局部损伤取新旧可见墨迹并集，覆盖移走后露出的底层。复杂变换或不可保守界定时回退全绘 |
| 命中、指针和 IPC | 父空间先做 clip 测试，按真实绘制逆序和逆变换进入局部空间，尊重 pointer-events、visibility、遮挡、圆角、不可逆矩阵。旧点应失效、新点应命中，越出 scroller 剪裁的子盒不可命中。elementsFromPoint 按顺序去重。若沿用深度优先扫描，重叠时仍可能选错 |
| getClientRects / getBoundingClientRect | 以内容顺序返回各片段 border rect，计入变换、适用的滚动与 sticky，gBCR 按规范取非空并集及空盒特例。不按视口或 overflow 裁剪结果截短。inline 上报 y/h 与子树原点分别处理。已返回 DOMRect 保持快照语义 |
| offsetTop / offsetLeft | 取首盒相对 offsetParent padding edge 的未缩放坐标，忽略 CSS transforms，保留相对定位和 sticky 位移，不能直接用滚动后 client rect 做差。根、body、null 与表格特殊规则独立保留。仅在 API 边界取整 |
| 滚动范围、scrollIntoView | 范围、反向轴、视口和真实滚动值统一归一。目标使用已偏移位置，按层对齐后再观察外层。普通元素与 sticky 元素必须分别验证 |

[CSSOM View 片段与并集](https://drafts.csswg.org/cssom-view/#dom-element-getclientrects) · [offsetTop](https://drafts.csswg.org/cssom-view/#dom-htmlelement-offsettop) · [命中测试](https://drafts.csswg.org/cssom-view/#dom-document-elementfrompoint)

**同页核对两组坐标。** [gBCR 页](https://github.com/web-platform-tests/wpt/blob/6a30b4b87db0ce41d4d3a42e947081e6acba870d/css/css-position/sticky/position-sticky-get-bounding-client-rect.html) 的首项 top 依次应为 50、50、−50、50，另两项在滚动后插入或重排，目标相对 scroller 的 left/top 为 20/50。[offset 页](https://github.com/web-platform-tests/wpt/blob/6a30b4b87db0ce41d4d3a42e947081e6acba870d/css/css-position/sticky/position-sticky-offset-top-left.html) 有 positioned scroller，scrollLeft=75、scrollTop=100 时 offsetLeft/Top 应为 95/150。两页共 5 个 testharness 子测，独立统计。增加一张同一 DOM 同时断言两组读数和 hit 的诊断页，随后加 border、transform 和多行，防止错误相消。


## 5. 正确性验收与版本账本

先把接手时锁定的干净构建作为 B0，补回调和几何后得到 B1，偏移表为 A，增量为 B，合成为 C。性能比较使用几何已等价的 B1/A/B/C。保留 B0 实际表现，不能用损坏源码重建失败的旧提交代替 B0。为每轮存 Git SHA、工作树差异、二进制摘要、feature、JS 引擎、语料清单、所有 ref 和依赖散列、字体、环境变量、窗口参数、用例 ID、子测、错误、两侧 PNG 和结果 JSON。

按[质量门禁](../engineering/quality-gates.md)准备守卫和匹配的 runner。在仓库根目录执行，RUNNER 指向该二进制，WPT 指向冻结的完整 wpt-data，OUT 指向新的证据目录。11 个上游样本文件不足以复现历史 79 项。按[源码、产物与结果绑定门禁](../engineering/wpt-binding-gate.md)保留版本证据。以下 Bash 模板未执行，资源上限按机器调整。

```bash
: "${RUNNER:?}" "${WPT:?}" "${OUT:?}"
mkdir "$OUT" || exit 1
guard=(./target/test-guard --per-proc-mem 4 --total-mem 8 --time-limit 900 --)
for mode in normal strict; do
  status=0
  (
    unset ZERO_REFTEST_STRICT
    if [ "$mode" = strict ]; then export ZERO_REFTEST_STRICT=1; fi
    "${guard[@]}" "$RUNNER" reftest-upstream css/css-position/sticky/ \
      --wpt-data "$WPT" --width 800 --height 600 --jobs 1 --json
  ) >"$OUT/$mode.json" 2>"$OUT/$mode.log" || status=$?
  printf '%s\n' "$status" >"$OUT/$mode.exit"
done
```

- [runner 过滤与聚合](https://github.com/leizongmin/ZeroWeb/blob/d5d539b995c5624ef92af4d33149e1b3a399c6ef/tests/wpt-runner/src/main.rs#L4175) 按 ID 子串过滤，按页合并多参考。记录退出码，失败退出 1 时仍须读取 JSON。空集、超时、无报告或被跳过不得记通过。先确认相同 79 个唯一 ID，再重复单任务与固定并发各 3 轮。若实际版本变更，冻结交集、增删清单及新基线，分别归档。另跑 css/css-position/、css/css-tables/，以及命中、CSSOM View、overflow、writing modes、transforms、relative inline 的定点回归。
- [strict 配置](https://github.com/leizongmin/ZeroWeb/blob/d5d539b995c5624ef92af4d33149e1b3a399c6ef/tests/wpt-runner/src/reftest.rs#L226) 检查变量是否存在，设成 0 仍启用。默认与严格模式分别算像素差。[结果分类](https://github.com/leizongmin/ZeroWeb/blob/d5d539b995c5624ef92af4d33149e1b3a399c6ef/tests/wpt-runner/src/main.rs#L5035) 除 passed 外，布局类要求 diff_ratio ≤0.001 且 max_channel_diff ≤2，再拆 strict_credible 与 strict_suspicious；后者人工审计。[比较器](https://github.com/leizongmin/ZeroWeb/blob/d5d539b995c5624ef92af4d33149e1b3a399c6ef/tests/wpt-runner/src/reftest/reftest_compare.rs#L132) 仅统计通道差超过阈值的像素，最大差独立计算。不得将严格模式进程通过数直接当作可信数。
- 对 12+9 只按重现结果分组。先比较 ZeroWeb test↔ref，再比较 Chrome test↔ref，最后比较两引擎的 test↔test 和 ref↔ref。逐侧核对滚动量、脚本异常与目标区域。保留 [reftest-oracle、layout-dump](https://github.com/leizongmin/ZeroWeb/blob/d5d539b995c5624ef92af4d33149e1b3a399c6ef/tests/wpt-runner/src/main.rs#L438) 两类证据，跨引擎非 Ahem 文字差单列，几何诊断禁止放宽原门槛。REFTEST_DEBUG=1 可看 dump。手工诊断副本与原始结果分目录保存。
- 通过条件为可信通过集合不退、新增可疑项全部有解释、两项指定页有独立几何和参考图证据、5 个脚本子测分别通过、零偏移/插入/回零/多次同帧写读/局部与全量/旧点与新点均一致。无缩放整数样例按精确预期，分数几何建议误差 ≤0.05 CSS px，边界测试在边内外各取 1 CSS px，不在抗锯齿线上命中。加入随机滚动序列反复比对 A 与 B 的每轴偏移、dirty、命中和 DOMRect，回到起点不得漂移。旧克隆只作兼容参照，遇到已知错误由规范与独立浏览器证据裁决。

## 6. 滚动性能实验

### 分开测三个层次

| 层次 | 驱动与样本 | 应记录的指标 |
|---|---|---|
| 求解器 | 固定同一已完成布局、相同绝对滚动序列。单独跑旧 clone+walk、只读遍历、K 全扫、D 增量。再不含 clone 单测旧轴函数供归因 | has_sticky 访问数、clone 次数/分配字节/释放时间、约束构建与求解、extent 访问和缓存命中、D/K、发布复制字节、峰值常驻内存 |
| 主线程 | 首帧、滚动不读、每步读一次、同一步批读 100 次、样式或结构写后读。脚本平滑关闭和开启分别测 | JSON 大小及选择器解析、失效原因、强制布局次数、缓存命中、重建命中树次数、主线程 paint/cull、损伤面积、每帧图元与 IPC 字节 |
| 整机 | 同机同窗口真实滚轮、触控或等价输入、键盘、惯性反转。Chrome 有头与 ZeroWeb 有头，异步合成开关两组。记录 presentation 时间戳 | 输入至呈现 p50/p95/p99、帧间隔分布、错过刷新期限占比、连续掉帧、主/合成线程占用、显示与命中版本偏差。rAF 仅辅助，禁止以静态 reftest 总时长推算滚动帧率 |

### 负载矩阵与可证伪门槛

- 固定 K=0、1、100，N 分别取 1k、10k、100k；固定 N=10k，K 取 1、100、1k。单 sticky 分别置首尾。增加 100 个独立容器仅滚一个、1/4/16 层嵌套、同层大量表头、Ahem 长行与折行、根加子双轴、反向轴、fixed/transform 和长文多图版本。K 相同而片段载荷不同可区分克隆字节与解算成本。
- 同一硬件、CPU 电源策略、release 配置、GPU 后端、窗口、字体、DPR 和刷新率。小步、阈值 ±1、越界回弹、整页跳转、反向与回零都以轨迹文件回放。程序滚动示例预热 240 帧，再采 1,200 帧。至少 10 对交错 AB/BA 运行，冷启动另计。先按轮求分位数，跨轮报告中位数、配对差和 95% bootstrap 区间，噪声大则增加样本。追踪开销另做开关对照。
- **建议结构门。** 无 sticky 不为检测性遍历再扫树，纯滚动没有 sticky 引起的整树 clone、布局重建、完整 hit cache 重建或全表复制。稳定视口与正常流范围下不重复扫 overflow。仅一个容器变化时不重算无依赖容器。比较固定 K 增大 N 的斜率，单列原有绘制和输入扫描成本。不得用每帧搬移全表掩盖解算的局部性。
- **建议性能门，待 B1 校准。** 60Hz/120Hz 的帧预算约 16.67/8.33ms，常规 10k 盒、K≤100 场景用 sticky 求解加发布 p95 ≤预算 5%（约 0.83/0.42ms）作初始目标；稳定前台错过刷新期限低于 1%。无 sticky 总 CPU p95 回退超过 3% 且配对区间排除零则阻断。主场景若不减少分配和主线程时间，不以复杂度预测宣称提速。压力场景单报饱和点。目标机未达整机预算时报告原始值和差值，绝不把建议值当成绩。
- **退出与回退。** A 在相同输入下与 B1 对账，允许单列经规范证明的纠错。B 与 A 必须几何等价，遇到版本冲突或缺依赖时回退到同版本全量约束解算。C 只为能同步变换、裁剪和输入的作用域开启，其他保持主线程更新。通过率、显示或输入任一退化均先停用优化，保留失败轨迹。
