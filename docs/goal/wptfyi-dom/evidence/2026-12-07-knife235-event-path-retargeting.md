# 刀 k235：event-path retargeting 域收编——2P/7F+1T+2NotRun → 11P/1F（interest/loseinterest 翻绿）

- 日期：2026-12-07
- 语料：`shadow-dom/reference-target/tentative/event-path.html`（k233 挂账「9F+1T retargeting 域」；电池语境 9F＝含 2 NotRun 页崩残测）
- 刀面：part01.js（k235 helper 块 +131＋消费臂八处）＋part03.js（E7 walk 域＋passDoc/passWin 抑制）＋part04.js（I 案三臂＋focusin/focusout composed）＋part05.js（interest 机器五臂）
- 目标页：**11P/1F**（+9P；余 1F＝F2 composed 判据挂账）

## 红相与判读基线

基线（k233 后 bin）：2P/7F＋1T＋2NotRun——后 2 测 NotRun＝F 案 `targetDiv.firstChild.addEventListener` "Cannot read properties of undefined (reading 'command')" **整页崩**（engine deep JSON 物化的 Text/Comment 叶 proxy 无 `_et_listeners` own 槽）。本轮中点 solo6（bin `1e981f8a`）已达 9P/3F（A/B/C/D/E/G1/G2/H/I 绿），本轮终版 bin `2b24aa34` 达 **11P/1F**。

## 根因谱（三域缺口＋两案独立缺口）

1. **E7 walk sel 域域缺**（part03 dispatch walk 臂）：zwsh 跨界站推 SR 本体站后无 composed/cap 判据——composed:false 事件止于 SR、composed:true 越过 cap 宿主直上 document。修＝跨界站判 `!event.composed || capHit` break（`_r114SelPostRoot=true`）＋passDoc/passWin 虚站抑制（spec path 止于 shadow-including 祖先）。k235 前的扁平化 walk 意外把 focusin 带到 document，掩盖了 composed 缺口。
2. **RT 链递归消费缺**（part01 popover/command 双臂＋part05 interest 臂）：`_zwRtConsumerTarget` 单层消费——多层 RT 链（middleA→innerA→targetDiv）解析中途止于 host。修＝while 递归到恒等（guard 16 层；null 语义逐层保持）。
3. **树作用域 id 解析缺**：声明式 shadow 内 invoker 的 `interestfor=`/`form=`/`popover trigger` idref 指向 shadow 内元素，全局 getElementById 恒 miss。修＝新 helper `_zwK235ScopedGetById`（宿主链逆序逐 SR wrapper 查）＋三消费位接线。
4. **I 案 submit 链双缺口**：①submitter form 属性树作用域解析（同 3）；②`_zwRunFormSubmit` 的 `document.contains(form)` 对 shadow 内 form 恒 false——shim `_zwNodeContains` 父链止于自身 SR，而 engine `__zw_contains` 父链 SR→host 穿界（探针 tdConn=true/false 定谳）。修＝zwsh 地址分支改用 engine 真值；submit 事件 composed:true＋cap 印记＋RT 链 dispatch 目标。
5. **focusin/focusout composed:true**（UI Events §shadow-host 交叉引用）：shadow 内焦点迁移的失焦/获焦序须跨界——interest 机器 enter/leave 依赖 document 级 capture 监听（mouseover/focusin）。修＝part04 两构造点 `{composed:true}`（focus/blur composed:false 不变；spec 链接在注）。e.target 实证＝未 retarget 原站（fiTarget=buttonJ），无需 origTarget 槽。
6. **J delay 合成零规则**：shadow 内 `<style>button{interest-delay:0s}</style>` 不可经 document.styleSheets（`__zw_query_all('style')` 树界外恒零命中，j2probe 定谳），但 `__zw_declarative_shadow_deep(hostSel)` 深 JSON 含本树 style 元素**带 zwsh sel**。首版走深 JSON 文本子树拼接 `_makeStyleSheet(null, rawCss, null)` 证伪——`_makeStyleSheet` 外部模式要求 engine wire 形（`\x1f`/`\x1e` 分隔，`parts.length >= 2` 门），裸 CSS 解析零规则（j3probe `delay=normal normal`）。终版＝逐 style 条目 `_makeStyleSheet(null, __zw_style_rules(entry.sel), null)`（j3probe wire 实证 `button»button { interest-delay: 0s; }`）；template 子树跳过；zwsh 时 sheets 置换（树作用域语义）。

## 附带修复

- `_et_listeners` 槽惰性初始化（part05 EventTarget.prototype.addEventListener generic 臂）：deep JSON 物化叶 proxy 无 own 槽→`undefined['command']` 页崩＝2 NotRun 根因；dispatchEvent 臂 26213 先例同形。
- commandForElement setter 跨树误拒（part04 @20347）：zwsh 地址后代判定覆写——invoker/target 异层 shadow 树误判「跨 shadow 拒」→ 收窄为 shadow-including 后代地址前缀判定（B 案 store 清＋写 '' 激活断链）。

## 验证

- 拼接体 `node --check` rc=0（34 part 序）；bin `2b24aa34593c5046d5b95acc6a73a46f`
- 目标页 solo **11P/1F**（删探针后复跑同结果）；翻绿＝J interest＋J loseinterest（fire 集 [targetDiv, innerJ, middleJ]、source 链正确）；余 F＝"Constructed events given a source don't become composed"（挂账）
- **15 页基线对比零回归**（基线 bin `faf011f5`，逐页 comm Pass/Fail 多重集）：aria-labelledby(0/5)＝commandfor(3/0)＝dom-mutation(2/0)＝gethtml-serialization(3/0)＝interestfor.tentative(3/0)＝label-descendant/for/lifetime(0/0)＝popovertarget(3/0)＝property-reflection-idl-setters(2700/0)＝imperative-setup(2700/0)＝property-reflection(2701/0)＝reference-target-basics(6/0)＝shadowrootreferencetarget-idl-reflection(5/0)＝form(3/7) 全恒等。**判读陷阱记档**：首轮 `form`/`property-reflection` 用 stem 过滤 diff=208/5400 假象＝页名子串把兄弟页与 zz 探针页卷入（基线用 `form.html` 带后缀过滤），换基线精确过滤名后恒等——跨轮 comm 前先核对双侧过滤面（页名变体后缀剥离假对换同族先例）。
- 探针页判读后删净：tentative/ 下 zz-k235-* 共 14 个（bprobe/b2probe/attrprobe/eprobe/fprobe/g2probe/hprobe/h2probe/selprobe/walk2/realcopy/ijprobe/j2probe/j3probe）。
- **判读域字节注记**：验证 bin 由共享工作树构建＝含兄弟席在飞 k233f WIP（part03 `_ceInternalsByConnKey` 前三 hunk＋part04 default-submit-btn walk @17297 hunk＋.rs 三件批流桩），提交域＝hunk 级 staging 仅含本刀 hunks。k233f 域（CE internals registry＋隐式提交按钮走查）与本刀域（retargeting/event-path）不相交；15 页基线对账本身已含 k233f 字节恒等佐证（form 页 3/7 含 ElementInternals-submit-behavior 族红相恒等）。k234 同款先例。

## census

event-path +9（2P→11P）→ **92,600，距 DC-3 校准线 ≥94,093 = 1,493**。

## 挂账

1. F2 "Constructed events given a source don't become composed"＝engine deep 物化面（构造事件 composed 判据跨 deep JSON 物化 Text/Comment 面；js_dom_bridge.rs/script_gen.rs 现为兄弟席在飞文件，避撞面挂账）
2. listener 断言被吞＝runner 集成缺口（监听器异常不中断派发、push 先于 assert——fire 集数组判据有效但单断言假绿机制在案）
3. blur() 直调臂等其他 focusout 构造点未加 composed（本轮最小对齐：仅 focusin/focusout 事件派发路径两构造点）
4. lightDelay light 域 sanity 未重测（createElement＋同 turn appendHead 快照 lag＝R4005 既有缺口，非本刀域）
