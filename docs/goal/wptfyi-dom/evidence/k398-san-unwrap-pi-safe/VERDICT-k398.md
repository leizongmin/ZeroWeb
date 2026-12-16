# 刀k398 VERDICT — sanitizer 残簇 6F：script-tokenizer 3F（unwrap 陈旧父 literal 回环）＋processing-instructions 3F（safe 面默认保留）（2026-12-16 定稿）

日期：2026-12-16。会话谱系：9adf36c2（刀面＋根因定谳＋A 臂）→ 2f0b70e1（续轮接管，A/B 电池跨会话存活完跑＋B 臂判读收编）。

## 簇一：sanitizer-script-tokenizer 3F — unwrap 提升子陈旧 parentNode 序列化回环

### 根因定谳链
tc2/tc3/tc7（`replaceWithChildrenElements: ["script"|"style"]`，setHTMLUnsafe 面）失败形
`got B expected Text`／`got IMG expected Text`：
1. `_zwSanFilterList` unwrap 就地 splice 臂把 script/style 的子节点提升进父 kids 数组，
   但子节点 `.parentNode` 仍指向**已移除的** script/style（陈旧父）。
2. 字符串面管线（part13 ~1739）：filter → `_zwSanBridge.serialize`（`_zwMSerialize`，
   part03:32690）→ `setHtmlUnsafeImpl` 重解析回环。`_zwMSerialize` 文本臂按
   `parentNode.localName` 查 `_ZW_RAWTEXT_TAGS = {script,style,xmp,iframe,noembed,
   noframes,plaintext}`（part03:32680）→ 命中陈旧 script/style → **literal 直出**
   `<b>bold text</b><img src=x>` → 重解析重 tokenize 成真元素。
3. textarea 对照组（tc4）通过＝textarea ∉ `_ZW_RAWTEXT_TAGS` → 陈旧父也转义 → 同机制自洽。
4. 解析侧本征正确：宿主 `parse_html_fragment_with_scripting*` 走 html5ever
   （`tokenizer_state_for_context_elem` rawtext 态生效，js_dom_bridge.rs:5089 注），script
   内容＝单文本节点。重 tokenize 只发生在我方 serialize→reparse 回环——solo 修后 10/10 绿
   反证解析侧假说。
5. spec：replaceWithChildren 在节点树中原位替换（文本子保持 text node 身份）；材料化策略
   （serialize→reparse）下提升文本的序列化上下文＝新父（非 rawtext），须转义保节点身份。

### 刀面（part13-sanitizer.js）
- `_zwSanFilterList` 加第 5 参 `owner`（kids 数组属主）；unwrap splice 臂提升子经
  `globalThis._zwK91Set(child,'parentNode',owner)` reparent（owner 缺席＝旧行为零扰；
  跨单元供给——part03 local 不可词法见，globalThis 暴露既有先例）。
- 递归臂传 `n`；template contents 臂传 `n.content || n`。
- 五处顶层调用传 builder 容器/body mock（过滤前读首子既有 parentNode；buildBodyTree 面
  直传树对象；fragmentAddedUnsafe 面 handle 域顶层子已被 builder 重挂宿主容器 proxy——
  非 rawtext 名同安全）。

## 簇二：sanitizer-processing-instructions 3F — safe 面默认保留 PI

### 根因定谳链
safe-only/0（`setHTML`/`ShadowRoot.setHTML`/`parseHTML`，`{sanitizer:{}}`）失败形
expected div（无子）vs actual div（带 PI 子）（`assert_subtree_equals` 走期望树
`isEqualNode` 整子树比较，Path 为期望侧祖先链）：
1. `_zwSanPiAllowed` 旧形两名单键均缺席 `return true` 恒保留；safe 面应默认丢弃
   （内置 safe 默认配置 `processingInstructions=[]` 空允许清单语义）。
2. **第二层洞（zz-k398-pi-probe dump 定谳）**：canon `{}` 形把 runtime cfg 物化
   `removeProcessingInstructions=[]` 空表 marker（san-key 面 `setHTML(data,{sanitizer:{}})`
   实证 PI 保留；bare 面 `setHTML(data)` 键缺席走漏底已由初刀修绿）——空表臂
   `!_zwSanListHas([])`＝keep，漏底根本不执行。
3. 修形＝空表臂 safe 感知：非空表命中照删；safe＋空表→丢弃（spec 默认）；unsafe＋空表→
   保留（corpus unsafe-only/3 `{}` 期望保留，既有语义不动）。agnostic 组显式名单臂不动。

### 刀面（part13-sanitizer.js）
- `_zwSanPiAllowed(n, cfg, safe)` 加 safe 参：漏底 `return !safe`；空表臂
  `return !(safe && empty)`。
- 两站同改：runtime filter nodeType===7 臂＋`sanOpVerdict` 流式判读面（同款门纪律）。

## 消费面审计（innerhtml-four-arm 纪律）
- `_zwSanPiAllowed` 调用点全卷：仅 filter 臂＋sanOpVerdict 两站，均 safe 感知；get/
  getConfiguration canon 钉面（L638-643）不动（canon 输出 rpi=[] 与语料 get() 期望一致）。
- part15/part04 无 `removeProcessingInstructions` 直接消费点。
- `sanSrNodesFilter`（DSR op 面）：op 形深条目（{k:'E'}），无 PI 节点型、无 serialize
  回环——双刀构造性不可达。
- reparent 非默认路径中性：非 rawtext 陈旧父与 owner 的转义结果相同；noscript 条件臂读
  文本自身 `__zwTreeScripting` 印记不受 reparent 影响；直装面（buildBodyTree→kids）无
  serialize 回环、后续 innerHTML 读面序列化同口径。

## 验证
- 拼接体语法门：node --check 37 parts PASS ×3（初刀/PI 二刀/终形）。
- solo（bin 802b3dd3）：sanitizer-script-tokenizer **10P/0F**（旧 7P/3F）；
  sanitizer-processing-instructions **63P/0F**（旧 60P/3F）。
- zz-k398-pi-probe 双形 dump：setHTML-bare `[<div></div>]`（初刀后）、setHTML-san-key
  `[<div><?target data?></div>]`（初刀后终刀前）→ 空表臂定谳依据；诊断脚手架不进判据
  （电池双 sweep 剔除）。
- 电池（bin 冻结：A=dc891f01 净 HEAD 848a49bf2 / B=802b3dd3 刀面；同窗串行）：

| 腿 | A（基线，10:28-10:44） | B（k398，10:46-11:04） | 判定 |
|---|---|---|---|
| san | 3360P/31F/9T（zz 剔除；raw 3360/61/9＝zzF 30＝k396-dup 23＋k397-cer 6＋k398-pi-probe 1） | 3368P/23F/9T（raw 3368/53/9） | **GONE-F=8、NEW-F=0、ΔP+8 零残差** |
| dp | 3304P/163F/2T | 3304P/163F/2T | **全恒等**（comm 双向空＝F 多重集恒等） |
| tt | 2946P/26F/74T | 2946P/26F/74T | **全恒等**（comm 双向空＝F 多重集恒等） |

- GONE-F 逐行（8＝预期 6＋同机制红利 2）：processing-instructions safe-only/0 三脸
  （setHTML/ShadowRoot.setHTML/parseHTML）＋script-tokenizer tc2/tc3/tc7（预期预登记形）＋
  **红利：sethtml-tree-construction tc111（`<plaintext>` unwrap，plaintext ∈ rawtext 族）＋
  sethtmlunsafe-toplevel-template-script tc5（template 顶层 script unwrap）**——两红利页同属
  陈旧父 literal 回环机制域，reparent 刀面自然覆盖。B 臂四页 Fail/Timeout 全零复核。
- san T=9=9、页集 49=49；dp 86=86、tt 177=177；dp/tt comm 双向空＋计数相等＝多重集恒等，
  零域外溢（PI/unwrap 刀面构造性限于 sanitizer 语料）。

- A 臂算术闭合：san 非剔 F=31/P=3360 与 k397 落库态（VERDICT-k397 B 臂 3360P/31F/9T）
  逐位一致＝基线干净承；dp +2P/−2F、tt 恒等 vs k397 记载＝对端流 k339 fragment 修复
  （1be83c180）域内增益并入本基线（engine html5lib 域，非 san 面）。
- 判读域字节绑定：B bin 802b3dd3 构建于 fa182dfda（对端 k383⑬ layout 刀）落库前＝
  exec 字节域恰为「A 引擎＋part13 刀」，链头 HEAD=08af0e082（发射时点仓态）仅为留痕，
  判读按腿 bin 字节定（leg-exec-byte-domain 纪律）。
- 并行执行体考古（重放风暴）：A 臂 10:44 完跑后，前压缩会话遗留 relay 循环在 10:44:17
  与 10:45-46 两度拉起链 B 实例（双写者灌 /tmp/k398-b-*.log）后循环死亡；最后实例
  267019（10:46:01，ppid=/init 孤儿）收编adopted——其 `>` 截断（10:46:01）丢弃前毒化
  内容后单写者（fuser 单一 test-guard 267039 持有）＋正确冻结 bin；relay/watcher 残存
  循环 pgrep 全零＝respawner 已死。

## 备注
- 电池链脚本 banner 沿用 k397 模板字样（sed 生成），归因以 /tmp/k398-{a,b}-* 路径与
  链头 bin/HEAD/dirty 记录绑定。
- 判读域 zz 剔除沿用（zz-k396-dup 23 恒 F＋zz-k397-cer-probe 6 脚手架＋zz-k398-pi-probe）。

## 消费面审计（行为面多臂齐改纪律）
- `_zwSanPiAllowed` 调用点全卷：runtime filter nodeType===7 臂＋`sanOpVerdict` 流式判读面两站均 safe 感知；get/getConfiguration canon 钉面（L638-643）不动（canon 输出 rpi=[] 与语料 get() 期望一致）。
- part15/part04 无 `removeProcessingInstructions` 直接消费点；`sanSrNodesFilter`（DSR op 面）op 形深条目无 PI 节点型、无 serialize 回环＝双刀构造性不可达。
- reparent 非默认路径中性：非 rawtext 陈旧父与 owner 转义同形；noscript 条件臂读文本自身 `__zwTreeScripting` 印记不受影响；直装面（buildBodyTree→kids）无回环、后续 innerHTML 读面序列化同口径。

## zz-k398-pi-probe 探针定谳叙事（诊断脚手架不入判据，电池双 sweep 剔除）
- 初刀（漏底 `return !safe`）后 dump：setHTML-bare `[<div></div>]`（键缺席臂生效）vs setHTML-san-key `[<div><?target data?></div>]`（PI 保留）→ 揭出 canon `{}` 物化 runtime `removeProcessingInstructions=[]` 空表 marker 的第二层洞（空表臂 `!ListHas([])`＝keep，漏底不执行）→ 空表臂 safe 感知二刀定谳。语料刀前刀后失败形逐字节同（Path 期望侧祖先链）排除我刀引入新形。

## 并行执行体考古（relay 风暴与本席清场）
- A 臂 10:44 完跑后：前会话遗留 ab-relay（死于会话级联零发射）＋ab-relay2（flock 10:44:10 发 262905）＋无锁 b-launcher（10:44:17 发 263519，`>` 截断 chain.out）→ 双链并跑双写者灌 /tmp/k398-b-*.log（孪生席 garble 形）。
- 本席按孪生席协议双树全杀（262905/263519/251029/260173 -9，fuser 写者清零核验）后 10:46:01 单发重跑 267019（单写者、bin-b 802b3dd3 正确冻结绑定）——B 臂三腿数据全出自该单例。
- 判读工件双亡防线：judge fset/gonef 独立落盘 /tmp/k398-j-*；本目录收编 gonef 与双臂 fset。

## 挂账承接与下一步
- 挂账：AAA 12F 挂档、tree-construction 5F（tc111 出清）、declarative-shadow-root 2F、散 1F×5、svg-animate 1F、namespace-selector 面 5F、stream-* 577F；impl 域异常路径 disc 丢失 FIXME(k397) 记档。
- 下一步候选：namespace-selector 5F 或 tree-construction 5F 或 declarative-shadow-root 2F 或 stream-* 577F。
