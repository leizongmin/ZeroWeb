# s10k84 · 刀71 证据：css 动画完成态无限重启与错投根治（animationstart/end 生命周期）

日期：2026-11-28　席位：s10k84（主执行体）　刀体 commit：`d451952f0`（rebase 到 `feff02536` 之上）　电池 bin：`6be1d49f157d`

## 目标页（刀前形态）

- `dom/events/EventListener-invoke-legacy.html`：4P/2F——「Listener of animationstart/animationend」standard 事件两连发（unexpected second animationstart/animationend）。
- `dom/css/webkit-animation-start-event.html`／`webkit-animation-iteration-event.html`／`webkit-animation-end-event.html`／`webkit-transition-end-event.html`：4 Timeout。

## 根因链（五面，全部定谳）

1. **占位去重缺失**（animation.rs `start_from_computed_style`）：有限动画完成后旧条件 `!a.finished` 使 finished 条目不参与同名去重→每轮样式 tick 重新 start→animationstart/end 无限重复派发。修复＝占位条目（含 finished）参与同名去重；`animation-name` 列表移除或 cancel 后才重建（css-animations-1 §animations）。
2. **display:none 取消语义**（animation.rs `cancel_display_none`）：旧实现置 finished=true 断「取消后重建」链。修复＝retain 移除运行中条目并上报 cancelled、保留 finished 占位；空 Vec 槽位同步清除（残留使 `get(key)` 误报存在）。
3. **DOM 换代动画钟丢失**（pipeline/mod.rs 结构臂＋`render_after_deferred_batch`）：结构 mutation→`render_html(&snapshot)` 重解析→slotmap 换代旧 NodeId 全灭。handle/form values 有抢救重锚、动画钟没有→幸存元素动画占位按旧 key 成孤儿→新 id 重启→二次派发。修复＝`AnimationClock::export_animations/restore_animations`＋按唯一选择器抢救重锚（与 handle/form-value 抢救同模式），结构臂与 deferred batch 双路接线。
4. **pending 事件错投/丢失**（pipeline＋script_gen＋testharness）：async_test cleanup 的 removeChild 在同批前序脚本内同步搬移 live DOM→同批后续单事件脚本按旧 selector querySelector 错投兄弟元素（probe6 实证：e2 的 end 落 e3、e5 的 end 落空）。修复＝(a) `AnimationEvent/TransitionEvent` 增加 `node_key`（推送时 NodeId ffi），flush 重解析前按 nid 重锚 selector（node_key=0＝renderer cssa 路径原样保留）；(b) 批内原子派发：`script_dispatch_animation_events_batch`/`script_dispatch_transition_events_batch` 单条 execute_script 先统一解析全部目标为对象引用再逐个 dispatchEvent，别名语义（`__zw_dispatch_prefixed_alias`）与 `_zwQueryWrapIdentity` 包装解析逐项保留。
5. **iteration-count 缺项回落**（animation.rs，兄弟执行体 s10k84 并行落）：`style.animation_iteration_count` vec 缺项旧被折为 None（infinite）→简写 `animation: k 1s linear` 永不完成、animationend 永不派发。修复＝缺项回落初始值 1（css-animations-1 §animation-iteration-count），显式 infinite 仍为 None。

## 探针证据链（跑后已删）

- zz-k71-anim-probe6：批内单事件逐脚本派发 V6LOG 全空→暴露 format! 字面括号 bug（`[('{}')]`＝JS 序列表达式求值尾值→EV[i] 数字→querySelector 抛错被 try 吃→零派发；node --check 不报语法错）。修正为 `['{}','{}','{}',{}]` 后 6/6 事件落位。
- K71TMP（pipeline tick 泵）：t=100 `ov_events=[(…, Start, "k", 0.0)]`、t=101.5 `ov_events=[]`＋cached_styles `dur=[1.0] iter=[Some(1.0)]`→排除样式解析、锁「render_html_animated 不写 cached_stylesheets→tick 泵 animated=0 空转」＝回归测试 3 根因（`sync_stylesheets_for_test` 修）。
- 判读事故记档：15:53 复用 0.18s cached 二进制 panic 行号与盘上字节错位（panic@1280 vs 日志@1271）——cached 二进制不绑盘上字节，判读必须以当前字节重编译为准。

## 行为面验证

- invoke-legacy：刀前 4P/2F → 提交域干净二进制（`6be1d49f157d`）**6/6 Pass**，页正常完成。
- webkit 四页：刀前 4T → solo 16/16 Pass（rebase 前字节；提交域由 chain84 dom 腿复核）。
- css-animations 语料（123 cases 恒）：pass 814→828（+14）、fail 460→458（−2）、timeout 12→11（−1），F+T 472→469 严格下降＝计数级零回归。post F/T 集 md5 `b25165d57211` 留 /tmp/k71-cssanim-ft-baseline.txt。限制：基线 transcript `/tmp/css-css-animations-corpus.log` 被 post 跑覆写，行级 comm 不可做。
- 单测：animation＋pipeline_inline 模块 277 全绿（含 3 个刀71 钉测：占位阻重启／cancel 移除语义／换代占位存活）；cargo fmt --all 零 diff。

## 回归钉测（随刀入库）

- `test_start_from_computed_style_finished_placeholder_blocks_restart`：完成后复查不重启、零二次 just_started。
- `test_cancel_display_none_removes_running_keeps_finished`：运行中条目移除并上报、占位保留、槽位清除。
- `test_knife71_animation_placeholder_survives_dom_reparse`：换代后占位重锚存活、零重启派发。

## 双执行体协作记档

兄弟执行体（同 session 并发轮）在飞期间：补写上述 3 钉测（初版 3F）＋iteration-count 回落修复⑤＋`sync_stylesheets_for_test`（修测试 3 泵空转）＋cancel 空 Vec 修复；本席经 /tmp/NOTICE-k71-test2-empty-vec.md 判读注记对齐（test1 漏 drain＝测试 bug、test2 空 Vec＝代码瑕疵、test3 泵空转＝测试 setup 缺口），双方收敛零撞刀（hunk 域不相交）。兄弟席 K71DBG 调试行由本席清理后 fmt 归位。

## 并发席核验记录（16:00-16:06Z，核验方席位）

- **全量 zero-engine lib**：4369 passed / 0 failed（test-guard 限内存墙钟；含 3 刀71 钉测＋本席 iteration 回落修复波及面全核）。首跑单失败 `test_element_local_name_r11`＝**刀66（34c44e921，已推）把非 Element 节点 localName null→undefined 后 part07 钉测未同步**的陈旧断言（与刀71 无关），独立修复提交 `a6c68b55b`（+7/−5，guard 扫描 PASS 0 发现）后全绿。
- **二进制域闭合反证**：净树重建 release runner（37.72s，zero-engine 零重编）md5 `6be1d49f157d`＝15:41 构建＝兄弟席证据锚恒等——15:41 构建已含全部五修复，**15:47 css-animations corpus 跑（828/458/11，F/T md5 `b25165d57211`）就是全修复域终锚**，「corpus 数据为 4 修复域中期锚」的疑虑撤销，无需重跑。
- **并发电池让位**：兄弟席 16:00:34 直接 `make testharness-dom`（3899543，同 bin 同 clone）与后发席 chain84（16:04:01，/tmp/s10k84-chain84.sh）双 runner 并发＝慢页争抢伪影风险，后射者叶先 -9 让位（4 pid 全灭，san 腿 13s 先闭合：773P/5F，F 集 md5 `e8ac48d450e8` 与 chain83 恒等零漂移）。等兄弟席四腿跑完后 solo 重发 chain84 取可判读日志。
- fmt：`cargo fmt --all -- --check` 零 diff（提交域树复验）。

## chain84 电池判读（16:18:35Z 完成，bin `6be1d49f157d` 链尾 md5 恒等闭合）

- san **773P/5F**（F 集 md5 `e8ac48d450e8`＝chain83 恒等）；tt **2290P/14F/18T**（Pass sorted md5 `3f6d0b180a89…`＝chain83 逐位恒等）；ref **725/725**（Layout 521＋Text 204）恒等。
- dom 腿日志污染记档：在飞链 dom（16:00:33 起）与兄弟席让位链 dom（16:04:11 起）并发 O_TRUNC 互写同名日志＝8MB/57,626 行并集不可判读（两席 F/T 预览并集 REMOVED 2／webkit T 仍在＝与 dom2 一致）；**solo 重跑 dom2**（16:18:46–16:27:32，8m46s，发射断言 pid 3939481）为判读锚。
- dom2：P 57,711 / Fail 10 / Timeout 10＝**失败行 22→20（Fail 10＋Timeout 10 恒）**，multiset comm vs chain83 **REMOVED 恰 2（invoke-legacy「Listener of animationstart/animationend」逐行命中）、ADDED 0**；P −13＝截断浮动带（F 构成恒等排除；刀67 P −84 同判先例）。
- **webkit 4T 电池语境残相**：solo FILTER 16/16 翻绿而全语料语境超时（invoke-legacy 电池语境翻绿对照＝非修复失效；solo vs 电池页预算浮动族——动画页泵节奏/预算语境差挂账下刀）；T 集零 census 收益。
- census：+2 → **84,745**，距 DC-3 校准线 ≥94,093＝**9,348**。

## seatB 复跑样本（16:35Z，committed 字节第三数据点）

- 兄弟席按接管条款 solo 复跑 css-animations（bin 重编译 32.92s 后 md5 恒等 `6be1d49f157d`＝确定性构建，head=9f5f13f41）：cases=123 **pass=827 fail=443 timeout=13**（EXIT=0）。日志 `/tmp/s10k84-leg-cssanim-final.log`。
- F/T 集 456 行 md5 `18a266b3475a` vs 本证 469 行 `b25165d57211`：comm −15 Fail／＋2 Timeout。**差量全部集中 event-dispatch.tentative（14 行）＋display-none-dont-cancel.tentative（1 行）两页——恰是复跑页级 Timeout 的两页**＝页超时截断伪象（页超时→剩余子测不显示）非真翻绿；454 行核心集两跑逐行恒等。总子测 1297→1283 差 14 同源截断。
- 定谳：同字节双样本，浮动源＝**动画页泵节奏页级超时（solo 也浮动）**，与 webkit 4T 电池语境残相同族扩大；本证 828/458/11 为两页完成语境代表值，提交信息数字无需订正；两样本 F+T 472→469／456 均严格下降＝零回归双证。挂账族追加成员：css-animations 语料 event-dispatch／display-none-dont-cancel 页级 T 浮动。
