# s10k141 · 刀121 判读：document 级 qS/qSA pending SIH stale 命中过滤（翻转窗收口）

**日期**：2026-12-02（刀120 收账后续轮；跨流字节回退事故已闭合推送 cb523687a；刀121 初始面 37b83ae32 经 r155 红测定谳后 amend 并入刀121b 分派门收窄＝终态 9cdc574d8 已推送）

## 机制定谳（探针 zz-k121a-qsroute-probe 52 dump）

探针页＝目标页 ElementInternals-setFormValue.html 全量复制＋查询路由插桩：`$` 换 wrapper 记录 `{sel, ctor, selS, hdlS, ownSub, kids, action, form0}` 入 `window.__zzQ`，dump 在 submitPromise 的 iframe.onload 内同步注册动态 test 携带全量数组（add_completion_callback 在 runner 不触发；异步 setTimeout 无执行机会——runner 最后 promise_test resolve 后立即翻页）。

基线（k120 bin）52 dump 分路图谱：**非「第 3 轮起恒 trap」，是第 3/4/5 轮翻转窗、第 6 轮起恢复 plain**，残红恰落窗内。翻转窗特征：iframe selS='iframe'、form selS='form'、ownSub=false、kids=上一代形态（INPUT,MY-CONTROL,INPUT）、form0=2（宿主视图新旧双计）。

根因链：`innerHTML=` 写入以 `DomMutation::SetInnerHtml` 入 journal、apply 在脚本批间落地；窗口内 `with_query_view_doc` 的 `live_ok` 谓词只数 InsertAdjacentHtml（`tail_iah_pending`），R57 重放面同样排除 SIH（R3029 removedNodes 读旧子语义依赖该排除）→ qS/QSA 直读 apply 前旧树：qS 命中**上一代**子树（canonical selector → `_zwQueryWrapIdentity` trap wrap → submit 走 trap 臂读 stale 表），qSA 新旧双计。apply 落地后游标推进、live 树翻新代 → 恢复 plain——翻转窗＝apply 节奏的函数。

## 刀面（8 文件 +358/−9，commit 9cdc574d8＝刀121 初始面 37b83ae32 amend 并入刀121b 分派门收窄）

- `callbacks.rs`：`TAIL_SIH_SCAN` 增量存在性门（`tail_iah_pending` 同构，无 SIH 窗口零扫描快路径）＋ `pending_sih_stale_ids`（服务 doc 内解析每个 pending SIH 目标，现存子树全体元素入 stale 集）＋ `collect_stale_subtree_ids`（子树元素收集，不含容器本体）；`__zw_query_match`/`__zw_query_all` 两回调切 stale 过滤变体。
- `css_wire.rs`：`query_match_selector_doc_cached_sih`——doc 序首个非 stale 命中，sticky canonical 层复用（被剔除旧命中使粘性 memo 自验证失配→重算刷新，d57 身份漂移面不变）。
- `js_dom_bridge.rs`：`query_all_selector_list_doc_cached_sih`——stale 过滤后 doc 序 join('|')。
- 新钉 `part207_k121_query_sih_stale_pins.rs`（基线旧树/重写后新代/qSA 单计/容器与无关子树不过滤/latest-wins 二次写六段）；`part206` FIXME 收窄为嵌套产物回落门 k121b 挂账。

修复语义：命中点 ∈ stale 集即剔除 → host miss → shim pending plain 臂（R51c/R145/R3902b）本地解析视图回退——与页面 innerHTML 本地视图同代同身份（k120 plain face 提交管线直达）。新子不在 host 视图内（本刀不物化 SIH 重放），残余命中只可能来自 SIH 目标子树外的 live 真实元素，canonical 下游可解析性不变。边界保持：定位读通道（`_realTag`/`__zw_get_tag`/`__zw_get_attr`/tagged 批量枚举）不过滤（R3029）；`Remove`/`SetOuterHtml` 不入集（R47；SetOuterHtml 挂账）；apply 落地后窗口空，既有语义逐位恢复（快路径 `stale.is_empty()` 与原通道逐位一致）。

## 探针 A/B（solo，test-guard 包裹 frozen bin）

- 基线 `/tmp/k121a-probe.log`：Pass=50 Fail=57（52 dump 注入行＋**5 真实子测败**：Non-empty name exists / Null value / Multiple values / empty FormData / Newline \n in name urlencoded；其中 2 子测死在 submit 前无 dump）。
- 刀臂 `/tmp/k121b-probe.log`：Pass=55 Fail=54（54 dump 注入行＋**0 真实子测败**）。
- 翻转窗签名消失：全部 form/iframe/my-control 命中 selS='-'（plain）、ownSub=true，零 trap wrap；qSA 双计消除（form0 恒 1）。
- 观察挂账：个别时刻 form0=0（qSA pending 回落臂偶发弱门——host 过滤后 shim qSA 回落偶 miss；页面结局不受影响——本页 qSA 仅探针仪表。若电池现 P2F 优先查此处）。

## 字节绑定

- 刀臂 bin `/tmp/k121-rel.bin` md5 `247576d1cf78619f03a5bf3cf70a6941`：release 构建 45.85s（build 日志含 `Compiling zero-engine`＝fresh build 非缓存），构建后立即冻结；探针行为学双证（selS 恒 '-'、55P/0F）。
- 基线 bin `/tmp/k120-rel.bin` md5 `ddbb5de131b86c8c0ff055e3a921daa7`＝刀120 验收 bin（无刀121 面）。
- 电池脚本 `/tmp/k121-battery2.sh` md5 `c8420d72ed4ef02eca1d66c5c777c074`（v2 硬化：stdout 重定向＋.part→mv 腿标记＋再入防线）；EXPECT_HEAD=37b83ae32（刀121 初始面）。

## 五腿电池 A/B 判读（wc/dom/domparsing/tt/san 双臂串行，v2 脚本 19:33–20:22 UTC）

判读域：A=基线 k120 bin（`ddbb5de1…`）×B=刀臂 k121 bin（`247576d1…`），五族双腿日志（`k121-leg-{A,B}-{wc,dom,domparsing,tt,san}.log`）。

- **wc**：F 662→660（ΔF=−2），F∪T 多重集 comm only-in-knife=0（零新败）。目标页 ElementInternals-setFormValue.html 53P/2F→55P/0F＝**F2P=2**（SetFormValue 簇最后两红：Multiple values / empty FormData——探针 5 真败的残余 2 项，翻转窗收口后 submit 走 plain face 直达）。腿级 ΔP=−106＝+2（增益）−108（gethtml.html 截断抖动，在案噪声带 ±104–108）算术闭合。
- **dom**：F 8→8 恒等；ΔP=+77＝+109−32（Range-mutations 双页截断抖动，在案 ±150 带内）；B 臂 T+1＝dom/interface-objects.html 整页 Timeout（~13% 基线 wobble，子测行全在案零丢失签名），非回归。
- **domparsing / tt / san**：逐位恒等（P/F/T 三计零差）。
- **总判读**：F2P=2、P2F=0、REG=0。census 82,890+2=82,892P，距 DC-3 线（94,093）余 11,201。

## 提交前全量门与刀121b 修订（r155 红测定谳→分派门收窄）

全量 `cargo test -p zero-engine --lib`（test-guard 包裹）：4492P/**5F**——k120 在案预存红 4（event_proto_r138/style_proxy_t54/treewalker_r41/window_dialog_r2979，k120 轮 HEAD 对照恒等在案）＋**新面孔 `test_template_clone_checkbox_activation_r155`**（part21.rs，js-dom M4 时代既有钉，k120 轮 bridge 面 1760P/4F 无此红）→ 刀121 引入回归。

**根因**（solo 复跑 `tpl:null|elems:0` 定谳）：r155 harness 在 `mutations` vec **直接埋** `SetInnerHtml{selector:"body"}`（永不 apply）——shim 本地视图空。gEBI 路由 `document.getElementById` → `document.querySelector('[id="tpl"]')` → `__zw_query_match`＝刀121 过滤点；stale 集＝pending SIH 目标（body）现存子树全体元素（含 template#tpl）→ host 命中被剔 → R51c/R145/R3902b 回退臂全扫 shim 侧 `_zwPendingAdded` 本地表＝空 → **null 洞**（活元素不可查询）。

**生产可达性定谳**：plain `SetInnerHtml` 唯一生产方＝shim setter 管道（part04 innerHTML setter 解析碎片登记 `_ihAdded`/`_zwSelPendingParent`；replaceChildren 清空臂 `_appendVariadic` 同理）——**setter SIH 恒配 shim 本地视图**，journal 直接埋入态 unit harness 专属。corpus B 臂回退成功正因 setter 路径本地视图在场；r155 形态过滤后无回退面。

**刀121b 修订**（收窄，严格减行为面）：
- `callbacks.rs`：`__zw_query_match`/`__zw_query_all` **回退原始无过滤注册**（内部调用方——canonical 解析/TreeWalker body 解析/`:invalid` 枚举/style·script·audio 面——全部回到 k121 前语义）；新增变体回调 `__zw_query_match_sih`/`__zw_query_all_sih` 承接过滤（`pending_sih_stale_ids` 不变）。
- shim 分派门：`document.querySelector`（主命中＋s44 复查）与 `document.querySelectorAll` 主路径按旗标 `globalThis.__zwSihLocalView` 分派——旗标 on（setter/replaceChildren 管道已运行）走过滤变体；off（journal 埋入 harness 态）走原回调＝spec 语义（查询面限当下 document tree）。旗标置点＝part04 两处 plain SIH 生产方。
- part207 钉不变（②重写走 setter 即置旗，过滤域照常钉住）；part206/r155 等埋入面回绿。

**单元验证**：三钉 solo（r155 复绿＋query_sih_stale_filter_k121＋form_submit_plain_face_k120）全绿；全量 lib **4493P/4F**＝恰 k120 在案四预存红（零新增）；fmt/clippy 净。修订臂 bin `/tmp/k121b-rel.bin` md5 `f13fbb2a61f9830fb3eeb3733a25dec0`（feature 串 `__zwSihLocalView`×6/`__zw_query_match_sih`×3 vs committed 臂 0/0 字节区分双证）。

## 刀121b 电池（k121 committed 面 vs 修订面，wc＋dom 双腿双臂）

绑定：脚本 `/tmp/k121b-battery3.sh` md5 `a73b7ffc9b4850a8d6669545b7568adf`（battery2 硬化形继承：stdout 重定向＋.part→mv 腿标记＋再入防线）；A＝k121 committed bin `247576d1…`，B＝修订面 bin `f13fbb2a…`（特征串区分双证在案）；20:38:58Z 起跑（兄弟流 ZeroWeb-2 css k229 电池并发在飞＝墙钟敏感页判读注意，wobble 归因须双臂同环境核对）。

**判读（21:12:29Z 完跑，`k121b3-leg-{A,B}-{wc,dom}.log` 四腿）**：

- **wc**：F 660→660、T 10→10 恒等；F∪T 多重集 comm **双向空**（only-in-A=only-in-B=0）。目标页 ElementInternals-setFormValue.html **55P/0F 双臂恒等**（精确字段计数 `$2=="…ElementInternals-setFormValue.html"`；substring 过匹配曾记 57＝误含异页 ElementInternals-setFormValue-nullish-value.html 恰 2 Pass 行，与 battery2 判读 55P/0F 同值无浮动差）——**修订面增益完整保持**。腿级 ΔP=−90＝shadow-dom/declarative/gethtml.html 截断抖动（A 3167→B 3077 精确字段计数，其余 top 页 2910/2910/2910/1975 逐页恒等）精确闭合。
- **dom**：F 8→8、T 3→3 恒等；F∪T 多重集 comm **双向空**（8F＝keypress-crash 1＋idlharness any/window 7；3T＝Range-mutations-dataChange＋replaceData＋**cross-origin-named-access.sub.html**，双臂逐键恒等）。ΔP=+150＝Range-mutations-dataChange 653→763（+110）＋replaceData 646→686（+40）两在案截断抖动页精确闭合（其余 8 个 Range 页逐位恒等）。本轮 interface-objects **未入双臂 T 集**（battery2 dom B 臂单臂 wobble 未复现，~13% 基线率自洽）。

**核验订正注（2026-12-02 21:17Z 核验席，`/tmp/NOTICE-k121b-verifier-corrections-s10k141.txt` 全命令在案）**：本节初版（bcb5786a0 入库）四处测量口径差——目标页 57P（substring 过匹配）/gethtml 3168→3078（差一）/dom 第 3 T 键误记 interface-objects/top 页 2911（差一）——已按精确字段计数订正如上；判读结构（F∪T 双向空、ΔP 归因、REG=0）初版即正确。
- **总判读**：F2P=0、P2F=0、REG=0——分派门收窄在 corpus 上与 committed 刀面逐位恒等（除在案噪声页截断抖动），r155 洞修复与翻转窗增益二者兼得。姊妹流 ZeroWeb-2 css k229 电池并发在飞未现墙钟毒化效应（四腿 F/T 集恒等）。

跨电池账（battery2 刀121 vs k120 基线 ＋ battery3 刀121b vs 刀121）传递闭合：census 82,890+2=82,892P，距 DC-3 线（94,093）余 11,201。battery3 四腿日志与脚本已归档 `k121-logs/`（本地不入库）。
