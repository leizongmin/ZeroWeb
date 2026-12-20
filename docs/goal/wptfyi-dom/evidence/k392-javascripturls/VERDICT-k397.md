# 刀k397 VERDICT — sethtml-custom-element-reactions 4F：CEReactions disconnectedCallback 延迟队列（2026-12-15 03:xx r3 定稿）

## 根因定谳链
sethtml-custom-element-reactions.html 断言 2×4 入口（Element/ShadowRoot × setHTML/setHTMLUnsafe）全红：
「被替换子元素的 disconnectedCallback 应在 setHTML 返回前按 [constructed, connected, disconnected] 序触发」。
1. zz-k397-cer-probe 探针定谳：本引擎实测 log `[disconnected, constructed, connected]`（四入口同形）＝k280 移除侧派发（`_zwUnsafeRemovedDisconnect` 在引擎写**前**即时 invoke）导致 disc 前置。
2. spec：setHTML/setHTMLUnsafe 是 [CEReactions]——方法体内 reactions（解析物化 constructed/挂接 connected/移除断开 disconnected）在**方法返回前**按序 invoke；语料注释明示序＝construct/conn 先、disc 后。
3. 刀面＝把移除侧派发改为**写前收集、写链出口派发**（CEReactions 延迟队列）：收集在写前（树视图完整，引擎 bulk 替换后 proxy 视图不可靠——k280 设计动机保住）；flush 在写链尾（即时 reactions 全部落定后）。
4. 对照面：ctrl-removeChild 单点 remove 时 disconnected 即时触发正确（`[disconnected]`）——队列只罩 setHTML 写链外壳，不动 DOM mutation API 即时语义。

## r1/r2/r3 迭代（失败证据保留）
- r1（首刀）：收集 walk 函数命名 `_rdWalkQ397`，但循环调用/递归自引用仍写旧名 `_rdWalkQ` → ReferenceError 被外层 `catch (_e280rd)` 吞 → 收集恒空（诊断 flush:0 实证）→ 刀面零效应（组合态电池 GONE-F 仅 k396 4 脸）。**误诊插曲**：r1 曾据「flush 零派发」推断 `_ceApplyConn` was 门（`!connected && was`）阻断——r3 证伪：收集从未发生，`_ceApplyConn` 路由本身从未被测。
- r2：flush 改走 `__zw_native_ce_notify_connect`（native hook 无记账判定）＋记账补删块——探针仍 `[constructed, connected]`。且发现 `_elKey` 跨域签名形状不定（part09 单参/part01b 双参），错形 key 删除有误清他元素记账风险 → 记账补删块撤销。
- r3（定稿）：诊断仪（`__zwCerDiscDiagOn` 门控，探针页 dump）三递进定位 `wq!ERR _rdWalkQ is not defined` → 循环/递归改 `_rdWalkQ397`＋flush 回退 r1 `_ceApplyConn(el, false)` 路由（记账去重＝k280 原 walk 逐点调用同语义）→ 探针四入口全 `[constructed, connected, disconnected]`＝WPT 期望序 ✓。诊断仪全剥离（拼接体 grep `__zwCerDiscDiag`=0）。

## 刀面（part05.js 四处，锚点 `__zwCerDisc`；拼接体语法门 node --check 37 part PASS）
1. `globalThis.__zwCerDiscArm/Flush` 契约（跨 part/链尾 part 只走 globalThis）：arm 恒重置（异常悬挂残留丢弃兜底）；flush 取 pend 逐元素 `_ceApplyConn(el, false)`（连接态记账去重，与原 walk 逐点调用同语义）。
2. `_zwUnsafeRemovedDisconnect` 入口 pend 收集门：arm 窗内只 push 元素引用不派发（walk 同原递归，函数名/调用名一致 `_rdWalkQ397`）。
3. `_zwSetHtmlUnsafeImpl`（Element 面）：移除侧前 arm；函数尾 flush（runScripts 尾臂 CE 补跑后——k280 旗降语义不动）。异常路径不经 flush＝残留由下次 arm 重置（差异面记档：写前解析抛时旧 disc 丢失，k280 原行为写前已派；语料 TT 审门抛页无 CE log 断言，无脸域）。
4. `__zwSanBridge.unsafePostWrite`（mock 域/ShadowRoot 面）：整包 try/finally 罩 arm/flush（函数体短可全包，异常路径同 flush）。

## 判读绑定
- A 臂＝/tmp/k396-san.log（k396 落库后基线 bin 电池原始 log，3356P/64F/6T，含双 zz 探针页——B 同页集不 sweep，unique-key comm 精确）。
- B 臂 bin 冻结＝`f86e70d14cdebbea6f6da17923509096`（03:02:43 构建，mtime==exec 核验；HEAD 936356a74；工作树仅本席 part05 WIP）。
- B 电池＝本席 03:04:16 detached 发射 san 单腿（960s 预算；chain pid 2811199/guard 2811263/runner 2811264；日志 /tmp/k397-san-b.log）。
- 判读提取一律 LC_ALL=C awk（grep 静默零输出 rc=1 陷阱）；预期 GONE-F 恰 sethtml-custom-element-reactions 4 脸＋NEW-F=0＋ΔP+4＋T 6=6。

## 结果（2026-12-16 补跑定谳）

03:04 发射的原 B 电池（bin f86e70d1）日志随 /tmp 清理灭失、判读件未落盘；12-16 续轮在新基线（HEAD 8a60f292d，落后 97 commit 的远端进度已并）双臂重跑定谳。判读域＝zz 剔除后（zz-k396-dup 23 恒 F dump 案＋zz-k397-cer-probe 6 诊断脚手架案——后者含对照探针亦 F＝断言包装未对齐的 dump 载体，非判据）。

| 腿 | A（HEAD 8a60f292d 基线 bin e7b45867） | B（r3 bin 0971beff） | 判定 |
|---|---|---|---|
| san | 3356P/35F/9T（zz 剔除；原始 3356/64/9） | 3360P/31F/9T（原始 3360/60/9） | **GONE-F=4 恰目标页四脸、NEW-F=0、ΔP+4 零残差** |
| dp | 3302P/165F/2T | 3302P/165F/2T | **全恒等**（F 多重集 md5 49d88ec5 双臂同） |
| tt | 2946P/26F/74T | 2946P/26F/74T | **全恒等**（F 多重集 md5 1b1ced5a 双臂同） |

- GONE-F 逐行＝sethtml-custom-element-reactions.html 四入口 disconnectedCallback 断言（Element/ShadowRoot × setHTML/setHTMLUnsafe），与预期预登记形逐字节一致。
- san T 页集双臂恒等（T-SET-IDENTICAL）＝Timeout wobble 环境形非刀因；页集 48=48、dp 86=86、tt 177=177 恒等。
- solo 前置：目标页 8 断言 8P/0F（bin 0971beff）；拼接体语法门 node --check 37 part PASS；`__zwCerDiscDiag` 诊断仪 0 残留。
- 发射域：A/B 链头部 bin/HEAD/dirty 记录（A dirty=1＝evidence 未跟踪目录、B dirty=2＝+part05 WIP）；san 腿 09:29 完跑→dp 09:31→tt 09:39/09:57，串行单席零争抢。

## 挂账
- impl 域异常路径（解析抛/写抛）disc 丢失（k280 原行为写前已派）——语料无此域断言，FIXME(k397) 记档。
- 回调域/流式面不罩：stream-* 移除侧（dp 腿 stream-html-custom-element.html 断言 stream 创建时 disc 同步）不经本队列——行为保持。
- r2 插曲经验：**gate 分支内改名函数须同步全部调用点（含递归自引用）**；外层 catch 吞 ReferenceError 使改名遗漏表现为「静默零效应」而非崩溃——诊断仪门控（`DiagOn` 旗）是此类定位的最低成本手段。
