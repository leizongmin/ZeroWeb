# k368b 刀收账：img-ctor 3F 根因＝解码失败冒充合法零尺寸＋corpus 资产补齐

**2026-12-14 · ZeroWeb-3 clone，wptfyi-dom 席**。bat368 轮接 img-ctor 3F 候选
（`stream-sanitizer-img-ctor.html` element 类 3 Control 恒红＋child 类 3 Control
被整页 Timeout 截断）。刀号取 **k368b**：k368 已被 12-13 documentElement AAA
刀占用（撞号取 b 后缀消歧惯例）；bat368 为电池/工件编号空间不冲突。

## 1. 勘形链（11 探针，四假象逐级证伪）

探针页 `zz-bat368-imgctor-probe{,2..9}.html`＋`zz-bat368-imgctl-probe{10,11}.html`
（判读后已 sweep 至 /tmp/k367b-work/probes-hold/）：

1. **probe1**（三流式形态 E/A/C 全 `fired=false`）：证伪「element/child 分叉」。
2. **probe2**（DOM API createElement＋innerHTML 对照全 false，`complete=true
   naturalWidth=0`）：证伪「流式特有」——运行期创建同样不触发。
3. **probe3**（getter 先读后事件）：证伪「lazy 编译时点」——content-attr handler
   编译成功仍不执行。
4. **probe4**（同一 img 手动 `dispatchEvent(new Event('error'))` 双形全触发）：
   注册链与派发链完好——lazyFn record 正常执行。分叉收窄到自然派发。
5. **probe5**（handler 先 src 后反序）：仍 false——「src 落定瞬间同步派发、
   handler 未在」假说证伪。
6. **probe6**（同一 img 三通道并存 addEventListener/IDL/content-attr＋独立
   detached content-attr 形）：**全 false**——连 plain addEventListener 都不触发，
   「IDL 通道特有」假说崩塌。
7. **probe7**（parse 期 innerHTML 对照 vs stream 对照）：`ctl=true` 而 stream 三通
   道 false＋`found=no`（stream img 顶层脚本时未入树＝延迟物化）——分叉精确到
   stream 线 settle 面。
8. **probe8**（post-settle 手动派发）：`complete=true naturalWidth=0`＋manual
   fired=true——注册键＝当前键（无域旋转），state 已被某臂 settle。
9. **probe9**（stream 反序单图）：false——时点假说全灭，转 shim 内部取证。
10. **probe10/11**（页内 monkeypatch `__zwImgMakeEvent5277`/`__zwSelectImageSource5277`
    白盒）：全页仅 **一次** `error@interactive`（归 innerHTML 对照图）＋一次
    **`load@interactive` 归 stream 图**（invalid src 却派 load！）＋sweep 对两图各
    4 次选源。**假象收口：stream 图被当 loaded 结算。**

fence「IDL 通道触发」假象一并破案：fence 页 `img.onload=resolve; img.onerror=resolve`
双兜——resolve 的是**误发的 load**，非 error 通道差异。

## 2. 根因（三处合谋，一处修复点）

解析/运行期 mutation 面触发 `__zwImgRunUpdate5277` → fetch 链（part03 ~5620）：
`s288` 注释明示 HTTP 状态不设门（WPT `404-response-with-actual-image-data` 钉
404+真图字节须 load），裁决全权委托 `createImageBitmap(blob)` reject。链条：

1. 404 HTML 体 → blob 分支（part05 `_zwImageBitmapSourceToWire`）字节强标
   `image/png` data URI → host `__zw_canvas_op('0','decodeImageBitmap',…)`。
2. **canvas.rs `decodeImageBitmap` Err 臂返 `"0:0;"`**——合法形态零尺寸 wire，
   冒充解码产物。
3. part05 `bm.width<=0` → reject `InvalidStateError`（与 R56h 合法零尺寸 SVG
   width=0 同型同 message）。
4. **part03 fetch 链 catch 把一切 `InvalidStateError` 判为 R56h 零尺寸合法** →
   `_resourceStates=loaded 0×0`＋`_zwImgDispatch('load')`（readyState loading 时
   入队，settle drain@interactive 派发）。
5. settle sweep 对该图被 `_zwImgPendingSet` 门跳过 → load 是唯一事件；
   `onerror` 永不触发。

catch 臂注释早写明「真解码失败（broken）→ error 事件」——意图在而机制无法区分
两种 InvalidStateError。innerHTML 对照图不经 parse 期 mutation 面，settle sweep
host 快照 miss → broken+error 正确臂，故独绿。

## 3. 修复（三 hunk，判别位方案）

- `crates/engine/src/js_dom_bridge/canvas.rs`：`decodeImageBitmap` Err 臂
  `"0:0;"` → `"!zwdecfail"` 失败标记（Ok 合法零尺寸臂不变——R56h zerosource
  语义保持；`404-response-with-actual-image-data` 语义保持：真图字节 decode Ok）。
- `crates/engine/src/js_dom_shim/part05.js`：createImageBitmap wire 转换后拦截
  `"!zwdecfail"` 前缀 → reject 携 `_zwDecodeFail=true` 的 InvalidStateError；
  wire-null（空体/非图源）reject 同携判别位。异常类型不变（spec source data
  not valid → InvalidStateError），canvas 契约零变化。
- `crates/engine/src/js_dom_shim/part03.js`：fetch 链 catch 收窄
  `e.name==='InvalidStateError' && !e._zwDecodeFail` 才走 R56h loaded 臂；带位
  走 `_imFail()`（broken+error）。

跨 bridge/shim 边界 wire 契约两端同提交同步（架构边界纪律）。fmt 零 diff；
diff 3 文件 +33/−3。

## 4. 验证

### 4.1 直验与目标页

- probe9 复跑（新 bin）：`naturalFired=true`——stream 图自然 error 到达。
- `stream-sanitizer-img-ctor.html` solo：**78P/0F rc=0**（修复前 3F＋整页
  Timeout）——element 3 Control F→P＋child 3 Control 解封 Pass，整页 Timeout
  消失。本页即常驻回归。

### 4.2 dp 全腿对账 bat367 NEW2 基线（页键多重集 comm）

BASE(new2-dp) 3193P/214F/7T → NEW 3200P/228F/6T（含 11 zz 探针页在飞）：
F2P×3＋T2OK×1＋dP+×6 全落 img-ctor 单页；newF 全部＝zz 探针页（设计恒 F
dump 载体，判读后 sweep）；**非 zz 面零漂移**。

### 4.3 img-element 切片三臂 A/B（the-img-element 112 页）

BASE（stash 三 hunk 逆施，bin `915d415c`）677P/27F/3T；NEW 首臂（bin
`3bb3023a`）678P/24F/5T；终臂（fix＋资产补齐）**689P/15F/3T＝+12P/−12F、
newF=0、newT=0、T 多重集恒等（3=3）**。

漂移归因分解：
- **修复直驱**：`nonexistent-image.html` F→P（「Loading an nonexisting image
  should fail; triggering appropriate events」——错误事件语义本刀直证）＋
  `img.complete.html` F→P/F−1（complete 坏图语义复位）。两行在 pre-assets
  NEW vs BASE comm 中已翻转＝纯刀驱动。
- **资产补齐驱动**：decode/* 五页 ×9 F→P＋`natural-size-orientation.html` ×1
  ——green-100x50.png 等缺资产 404 曾被假 load 伪装成 Fail/挂；补齐后真解码。
  `historical-progress-event.window.js` P→T（pre-assets）＝该页 onload 等待
  `/images/rrgg-256x256.png`（语料缺文件）——假 load 曾放行，修复后暴露；补
  rrgg 后复跑 Pass×2。T 多重集终臂与 BASE 恒等。
- 余 15F＝pixel-density/error 404 夹具族在案旧红，两臂同形零扰。

### 4.4 corpus 资产缺口持久化

勘形发现缺资产根源＝fetch 脚本从未引用：goal
`59-wptfyi-html-semantics-complement.sh` 批十九补 5 行 `fetch_raw`（green-100x50/
rrgg-256x256/broken/movie_300_frame_0/threecolors）；`/images/not-found` 上游
404 即夹具语义（update-the-image-data lazy error 面），脚本内注释钉明不拉。
embedded-content 子树 /images/ 引用全清单核对后零余缺。

### 4.5 dom 保险腿

bat367 NEW2 dom 基线 60513P/130F/6T → 本刀 60529P/130F/6T＝**+16P、F 多重集
恒等（130=130）、T 恒等（6=6）、零 P2F/newF/newT**。+16 全落
`Range-mutations-dataChange(+9)/replaceData(+7)` 双页在案截断抖动族（k367
轮同页 ±28/−31 同族先例）＝保险腿 CLEAN。

### 4.6 资产到货 spot

- `usemap-casing`（img＋object 双变体，threecolors.png 到货）：16P/0F rc=0。
- `environment-changes/iframed.sub.html`（broken.png 引用页）：三臂切片均零行
  ＝runner 枚举不生成该 .sub 页（solo 亦零行同形）——非漂移，资产行为 dormant。
- `the-area-element/resources/area-download-click.html`＋
  `the-video-element/video_initially_paused-ref.html`：resources/ref 形态，
  testharness 枚举不覆盖（ref 页属 reftest 通道）。


## 5. 字节绑定

- 修复 bin：`3bb3023a`（dp 腿＋img-ctor solo＋NEW 首臂切片）。
- BASE 臂 bin：`915d415c`（stash 逆施构建）。
- 终臂切片 bin：随 make 重建（同源 fresh rebuild md5 漂移既知族——判读绑定
  行为页级恒等双轨）。
- dp/img-ctor 判读域＝`3bb3023a` 字节；BASE 切片域＝`915d415c` 字节。
