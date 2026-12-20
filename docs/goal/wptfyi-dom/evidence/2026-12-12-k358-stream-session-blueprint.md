# 刀k358 · 流式解析会话（跨 write 持久 html5ever Parser）蓝图与判读（2026-12-12）

- 时间：2026-12-12 03:30 起（上一 session 429 限流中断后续轮接管；刀体 `crates/dom/src/stream_session.rs` 新模块＋parser/bridge/shim 五文件在途字节经盘点编译绿后先 commit `9f0624ccc` 再续验证）
- 刀面：stream-fragment-context 页 k357 残 23F 中的 C1-C6 族 17F（跨 chunk 解析器连续性 8＝C1 chunk-非-EOF 4＋C2 跨 chunk foster 4、文本合并 4、style 弹栈 sheet 时序 4、quirks 模式 1）；XML 文档 HTML parser 6F 不在本刀。

## 1. 机制（刀体设计）

旧流式写链逐批 `parse_html_fragment*`——每批全新解析＝**批界即 EOF**：跨 chunk 开元素重创建、chunk 界 foster 上下文丢失、文本不合并。k358 会话化：

- `HtmlStreamSession`（zero-dom，`stream_session.rs`）：持 html5ever `Parser<DomBuilder>` 跨 feed 存活——chunk 界仅 tokenizer 输入事件，开元素栈/foster 上下文/文本合并/RAWTEXT/quirks 天然跨批。`create(ctx_ns, ctx_local, scripting, quirks)`（`html5ever::parse_fragment`，scripting 恒 false＝流式底座 inert 语义、执行门在 shim options）；`feed(chunk)` → `DomBuilder::stream_ops_json` 增量 op 流（E/T/C 创建＋`ap` 既有文本增量段＋`to`/`f`/`fid`/`p` 元数据，协议与 k356 deep JSON 同形）；`close()` → `Parser::finish`（EOF 弹栈＋未闭 RAWTEXT 落位）＋DSR 物化＋`document_ops_json` 终轮走查补发。
- bridge（`js_dom_bridge.rs`）：thread_local 会话注册表（cap 64 淘汰兜底）＋四回调 `__zw_html_stream_{create,feed,close,drop}`（callbacks.rs 接线）。
- shim（part15 `_p15Flush` 重写）：`_p15WriteSink` 吸收 chunk 进 buffer，冲刷窗持留收窄至 script-only（执行时序面——`<script` 未闭滞留，整 span 同 feed 才 pop）；会话惰性创建（context 解析同 `_zwFragmentAddedUnsafe`）；逐 op 管线＝锚复校 → foster 解位（`f` 活父校验，流域逃逸静默丢）→ unwrap redirect 链 → 父解析（stash mock 优先/liveMap）→ per-op 消毒判读（part13 `sanOpVerdict` 新面）→ script/template 整装 stash（pop 点物化＝spec 执行点，k354 逐 kid 执行时序保形）→ 物化落位记账。close 收尾＝残余 stash 全量整装＋style sheet 门全量解旗。
- 配套：part04 style sheet 门（`update a style block` 跑点＝`</style>` pop——`__zwP15SheetPending` 旗读双域）；part05 `buildFlatOp`/`streamCtx`/`attachSrView` 三 helper；part13 `sanOpVerdict`（per-op 判读直读＋keep 臂属性就地过滤，unwrap/remove 按判读分流）。

## 2. 探针定谳（zz-k358-probe{,2,3} 三页，`evidence/k358-probes/` 存档；强败 dump 法）

首建 bin `615a92e5eda2` solo：fragment-context 40P/41F（k357 面 58P/23F **回吐 −18P/+18F**）＋insertion-logic 131P/22F（−17/+17）＋sanitizer 294F（−12/+12）＋custom-element 25/34（−4/+4）＋positional 127/15（−5/+5）；DSR 页 24/25（**+5/−5 增益**）、custom-element-sanitizer 102/20、DOMParser-xml 2/11、script-safe 36/0、reentrancy 2/19/1 恒等。两根因（探针直拍 split 判定）：

- **R1 上下文 local 未归一**：真实流路径 `streamCtx` 自 `_realTag(null, handle)` 取 context tag＝**大写**（'TABLE'/'TR'），`html_stream_create` 直传 `LocalName::from` ——html5ever fragment context 插入模式选择按 LocalName 原样匹配（`local_name!("table")` 静态原子），大写不命中 → 恒落 InBody → 表族上下文（tbody/tr/td 创建面 ×24＋tr 位置族 ×6）全灭且 `<td>` 子文本落根（InBody 忽略表族 start tag）。旧批臂有归一（bridge `lowered` 同章）故 k357 绿。option 族 6F 同根（大写 'OPTION' 未命中——option 本身落 InBody 同形，k357 批臂归一后语义同；见 R3 第三形）。修：`html_stream_create` 内 `trim().to_ascii_lowercase()`。
- **R2 close 增量拼接非法 JSON**：`concat_ops` 两臂全拼——pre payload ops 空时产 `{"ops":[,{...}],"pop":[]}`（前导逗号）→ shim `JSON.parse` 抛 → 终轮增量整弃。**尾部字符引用跨 process 丢失形**（option 页 got 尾 `>` 缺失实证）：html5ever tokenizer 对 chunk 末字符引用持 lookahead 至 EOF 才发（D1：feed 发 `a`、close 发 `ap ">"`——tokenzier 语义正确），close 增量因 R2 被弃 → 文本尾段丢失。修：空臂不产分隔逗号（`[A,]`/`[,B]`/`[,]` 三形全杜绝）。
- R3（观察）：DSR 页 +5P/−5F＝会话 close 点整树 `materialize_declarative_shadow_roots` 对跨写形态的物化比旧批臂 per-batch 预变换更保真——增益臂，记账不改。

## 3. 判读（v6→v9 收敛谱，冻结 bin `zwpt-K358v9` md5 `cfce354c055e`）

四轮迭代的 dom 全腿谱（对 k357 冻结日志 `dom-K357.log` 3017P/403F/7T，judge-v3 changed/regression_rows 判定）：

- **v6**（会话底座直换）：3047P/380F/7T——12 REG（displaced-foster ×4＋DSR 页回吐等）暴露三缺口。
- **v7**（foster 逃逸判读 `container.contains` 化＋落位随 target 现位＋transfer 注册＋内联 sr 剥印）：3041P/386F/7T——**0 REG**，displaced-foster ×4 收口（insertion-logic 148P/5F＝k356 持平），DSR 页仍 19/30。
- **v8**（DSR 三门首形）：3059P/368F/7T——0 REG，DSR 37/12（remove-shadow-root ×12＋none-safe ×6 收口；remove-internal ×12 两失败形残留）。
- **v9**（三门收尾，终形）：**3071P/360F/6T＝+54P/−43F/−1T，changed=11 页 regression_rows=0**。DSR 页 **19P/30F→49P/0F 整页归零**；其余变化页与 v8 逐位同值（fragment-context +12、live-document +3、pending-text +1、sanitizer +6、unsafe +1）；unsafe-and-trusted-types-external-scripts-async 1T→0T（整页 Timeout 解封，单向增益记账）；zz 探针 ×4 NEWIN 记账（判读后已 sweep 出语料）。tt 保险腿 2963P/19F/16T 对 k357 **恒等**（v6/v7/v8 三轮同恒等）。

### 3.1 DSR 三门收尾机制（probe8/probe9 定谳，`evidence/k358-probes/probe8-v9.log`/`probe9-v9.log`）

remove-internal ×12 两失败形根因全在判读侧而非数据侧：

- **safe 行 shadowRoot null**＝gate ① `if (st.safe)` 过射——engine close 物化无 safe 门（sr op 照达），语料钉形是「safe＋显式消毒配置面照挂」（remove-internal safe 行 expected SET）。修：`st.safe && !hasSanCfgS` 才拒（`st.processed.sanitizer != null` 判显式配置在席）。
- **unsafe 行 forbidden 残留**＝双重机制叠加：①gate ② `sanAttrSurvives('template',…)` 探测被 template fence/unwrap **专项判读**污染倒置（probe9 实证 rs/ri 配置答案互换——attr 方向问题不得经专项元素判读穿透，k200 同章）→ 换中性 tag `div` 探测；②`sanSrNodesFilter` walkO 递归自引用笔误（`walkW` 未定义）ReferenceError 被外层 `catch` 静默吞掉＝函数整变恒等 no-op（部署字节 `fn.toString()` 页面 dump 对账定谳）→ 笔误修复后 `filter-out` 输出 `attrs:[]` 阳性对照绿。
- 服务路径钉面（probe8 T1）：span 读取走 proxy get trap（own/proto 均无 shadowRoot 属性位）——transfer 注册在案时 trap 直读 `_shadowRoots`（过滤后克隆件）；注册缺席时 trap 回落 `_zwDeclarativeShadowHydrate`＝engine 镜像 **raw** 形（v8 remove-internal 面 SET+raw 的来源）。v9 三门后 attach＋transfer 恒先于读面＝registry 命中恒过滤形。

### 3.2 popEof 协议与 foster 逃逸门（probe6/probe7 定谳，v7 收口）

- **popEof 分册**（close payload `popEof` 键）：EOF 弹栈＝词法未闭元素标记，close 残余执行门按册 noExec（未闭 script 停滞不入树＝spec 形）；SVG/foreign 截断 script（html5ever FIXME#118 `open_elems.truncate` 不产 sink.pop）不入册＝照常执行（probe7 T3 PASS）——SVG script ×2 REG 修复。
- **foster 逃逸判读**：`target.parentNode === container` 过射（嵌套 target section>table 本即合法 foster 位——span f=table 未过门即整子树丢，script 恢复面连带死）；改 `container.contains(foster)`＋落位随 target 现位（target 父内 target 前插，跨层 `container.insertBefore` NotFoundError 静默丢修复）。钉面＝insertion-logic「children ... are dropped ... when the table it was foster parented before is moved」。

残面：fragment-context 11F（C 族余量）、custom-element 30F、sanitizer 26F 等挂下刀；tt 腿 19F/16T 为 k352 以来恒等基线非本刀面。

## 附：工件

- 探针页＋日志：`docs/goal/wptfyi-dom/evidence/k358-probes/`（probe1-4 首建轮＋probe6/7 popEof-foster 轮＋probe8/9 DSR 服务路径轮；本地存档，语料已 sweep）
- 判读日志：`/tmp/k358-work/`（v6→v9 summary/dom/tt 日志、solo8/solo9-*.log、tree-frozen-k358v9.md5）
- 判读器：`/tmp/k358-work/judge-v3.py`（对 k357 冻结日志逐页 P/F/T＋regression_rows）

## 4. 收官字节绑定与终验（2026-12-12 06:20-06:55 续轮席收口）

- **v9 判读日志双写者碰撞处置**（`/tmp/k358-work/NOTICE-K358-v9-legs.txt`）：续轮席 legs 链与孪生席 run-k358-v9.sh（06:07:53）撞号同写 dom-K358v9.log（396 乱行＝VOID）；孪生 tt 腿独占 tt-K358v9.log 干净。**权威判读＝v9b 单写者重跑**（bin 同为 cfce354c055e）：dom **3070P/349F/7T changed=7 regression_rows=0**（+53P/−54F；img-ctor −1F 属已知 wobble 带）、T 集与 k357 恒等；tt 2963P/19F/16T changed_pages=0 逐位恒等。§3 的 v9 数（3071P/360F/6T changed=11）为孪生日志 06:11:21 pristine 读数，含 zz 探针 NEWIN ×4（判读后已 sweep），作对照锚。
- **b07f1b7f 僵尸重试轮**（06:26-06:30+08，429 重试成功后复死于 06:30:43）：v9b 判读确认绿后对 stream_session.rs（4 处）＋parser.rs（7 处）施 **12 处行为中立 clippy lint 修复**（let-chains／match guards／map 函数点／as_deref／字符串字面量 to_string／`#[allow(too_many_arguments)]`／mut 移除）＋`cargo fmt --all`，并实测 zero-dom clippy 绿＋**942 单测绿**；随后探得 zero-engine 残 1 clippy 错，复查中死于 429。其字节变更被并发暂存竞态吞入本席提交 `6b52bd5eb`（rebase 后 `8656d034d`）——本次未扫描到的写入者字节入库，经 transcript 考古定谳（Edit 全 12 处逐条核对＝行为中立）。
- **续轮席收口补刀 `7b8cfd1a9`**：bridge 会话淘汰臂 collapsible-if 链化（zero-engine 残错，k358 自有码域）＋xhr route Content-Length `needless_as_bytes` 直 len（**对端 xhre-sprn2 落地面代修**，本流仅解门禁）；zero-dom／zero-engine／zero-wpt-runner clippy `--all-targets -D warnings` 全绿＋fmt 零 diff。
- **R 腿终字节复验**（`run-k358R.sh`，bin `zwpt-K358R` md5 `dd698328e796` @ HEAD `7b8cfd1a9`，rebase 组合树含对端 k293/xhre-sprn2）：字节绑定门＝刀面 7 文件工作树≡HEAD；**12 solo 逐页与 v9 恒等**（fragment-context 70/11、insertion-logic 148/5、sanitizer 312/26、custom-element 29/30、DSR 49/0、positional 132/10 等）＝lint 修复行为中立直证；dom 腿 **3070P/350F/7T changed=6 全刀面增益 +53P/−53F regression_rows=0**（img-ctor 页本窗无变化——wobble 带 ±1F）；tt 腿 **changed_pages=0 逐位恒等**。
- 工件：`/tmp/k358-work/`（kR-summary.log、judge-dom-R.txt、judge-tt-R.txt、soloR-*.log、tree-frozen-k358R.md5、run-k358R.sh、NOTICE-K358-takeover.txt）。
