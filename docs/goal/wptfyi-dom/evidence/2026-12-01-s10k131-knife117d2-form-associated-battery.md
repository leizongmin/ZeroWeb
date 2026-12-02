# s10k131 · 刀117d2 form-associated 期3 电池判读

- 发射：2026-12-01 02:49:17Z（10:49 CST），完成 03:15:21Z（11:15 CST）。发射体 = 429 死亡会话（10:17 前身）遗留冻结 bin，本轮续收判读。
- bin：`/tmp/k117d2-arm.bin` md5 `30cb793717552612b5985c226627a334`（pre-rebase HEAD `233f8b356` + WIP 期3 面，rebase 后提交域字节差 = incoming 刀109 popover hunk，与 WIP hunk 域不相交，k109 腿已自证 +6P/0F）。

## 字节绑定定谳

发射头 `k117d2-run.log` 的 P04 行（`74706244`）与 NOTICE（`37cd5b68`）矛盾。裁决以 bin 内容为准：python 原始字节计数四刀面标记 arm==final 恒等——`_dfOk117` 3／`_zwCeIsFace117` 14／`_zwCeFireResetCallbacks117` 3／`_rstGo117` 6（grep 对 132MB bin 有静默失效前科，一律 python count）。电池执行字节含完整期3+d2 面（含 delegatesFocus 门豁免）。

## 判读方法与基线

F 集逐腿 comm（LC_ALL=C awk `/^Fail /` 提取 + `sort`，multiset 语义）：post = `k117d2-leg-*.log`；base = solo/domparsing/quirks/domxpath/tt/san/ref 用 `k117c-leg-*.log` 同法再生成（tt 腿两日志 size 恒等 361425、ref 恒等 35168），dom/wc 用 `k117c-j-post-{dom,wc}.txt`（08:46 完整提取物；`k117c-leg-{dom,wc}.log` 已被冗余重射截断损毁）。

## 结果

| 腿 | base F | post F | FIXED | REG | P |
|---|---|---|---|---|---|
| wc | 853 | 817 | 36（26 F-face + 10 T-face） | 0 | 17239 |
| dom | 11 | 8 | 3（全 T-face） | 0 | 60075 |
| solo | 7 | 7 | 0 | 0 | 2710 |
| domparsing | 117 | 117 | 0 | 0 | 1428 |
| quirks | 35 | 35 | 0 | 0 | 40 |
| domxpath | 0 | 0 | 0 | 0 | 126 |
| tt | 15 | 15 | 0 | 0 | 2289 |
| san | 5 | 5 | 0 | 0 | 773 |
| ref | 0 | 0 | 0 | 0 | 725/725 reftest ✓ |

grep 对 wc 腿日志静默零输出再犯（`grep -c '^Pass '` rc=1 假零），全腿计数一律 awk。

### wc F-face FIXED 26 清单

ElementInternals-validation ×4／form-reset-callback ×3／form-elements-namedItem ×3／HTMLElement-attachInternals ×3／ElementInternals-setFormValue-nullish-value ×2／ElementInternals-form ×2／form-disabled-callback／form-associated-callback／focusability／fieldset-elements／ElementInternals-setFormValue／ElementInternals-labels／ElementInternals-NotSupportedError 各 ×1。

### d2 双回归兑现（10:17 前身电池 frozen 回归 → 本臂行为学）

- `disabled-delegatesFocus.html`：k117d-wc-F-reg.txt 唯一 REG → 本臂 **Pass**。
- reset 双派发（single-activation got=2 ×11 族）：form-reset-callback 3F 全 FIXED，reset 微任务单点派发（part04 `_rstGo117` Promise.resolve().then）兑现。

### T-face 10 条挂变差族（不计增益）

shadow-dom slotchange／declarative ×2（gethtml 截断噪声家族）／untriaged ×2／reference-target／Document-prototype-currentScript／custom-elements upgrade-error-event／parser-foreign-content／submit-behavior ×2（后者 knife-adjacent 候选，待定向复跑归因）。dom 腿 3 条 T-face = Range-mutations dataChange/replaceData（±150 截断噪声族）+ cross-origin-named-access。

## 验收链

- 钉：part204 k117b/c/d pins 16/16（`k117d2-final-pins.log`，final bin `4cd410c1` = 现树字节；arm/final 刀面标记恒等）。
- fmt：`cargo fmt --all -- --check` 零 diff。
- 引擎单测套（`test-guard --compile-first` 包裹 `cargo test -p zero-engine`）：4476 passed / 5 failed。HEAD 对照归因（`git stash` 四刀文件后复跑同五测，patch 备份 `k117d2-wip-backup-s10k131.patch`，恢复后逐文件 md5 对账 OK）：**WIP 仅引入 1 红** `test_s10k17_mel_region_query_pins`（⑨-c reset 按钮点击后同步断言 onreset，与刀117d spec 形微任务时序冲突）；**其余 4 红 HEAD 既有**（`test_event_proto_methods_native_overlay_r138`／`test_treewalker_api_surface_r41`／`test_window_dialog_methods_r2979`／`wc_m1_ce_reactions_and_adopt`，先前刀位遗留、单测套此前未跑未捕获——挂账独立归因轮，非本刀范围）。
- s10k17 钉现代化（与修复同提交）：⑨-c 拆两段 execute——点击段记录 `__k117ResetSyncLen`＋暴露 form 身份，Late 段借 execute 末尾 microtask checkpoint（v8_runtime.rs:1372）排空后断言 syncLen==0（微任务面）＋按身份计数==1（刀117d 反双派发面）。中间形态教训：`__k18acts` 为 ⑨-c…⑨-f 共享累加器，Late 段首版直接断言 length==1 被后续 face 污染成 3——改按身份计数。
- clippy：`-p zero-engine --all-targets -D warnings` 零告警（EXIT=0）。

## census（s10k120 权威 82,257P 基）

82,487（117c 后）+ 26（F→P 翻面）= **82,513P，距 DC-3 校准线 ≥94,093 余 11,580**。T-face 10 页完成族 P 增益不归本刀账。

## 残面（wc 817F）

label-delegatesFocus 2F（label-for FACE focus delegate click 面，期3 续候选）／submit-behavior ×2 T-face 定向复跑归因／behaviors 6（tentative 挂起）／:state() selector 残 5＋nth-of（Rust selector 独立刀）／attachInternals parser/plain-XML 残／declarative hydrate 1／registries 3；wc 残池 C 簇（reaction 面 ~70F：document.write counter 22＋DOMTokenList 12＋Table 10）为 s10k121 归因序下刀候选。
