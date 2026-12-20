# 刀k361 · effective registry 独占探针＋ownerDocument 域章＋Streams 构造器转发——adopted mid-stream / B1r / B2 收口蓝图与判读（2026-12-12）

- 刀面：domparsing `stream-html-custom-element.html` 55P/4F → **59P/0F（battery +4P/−4F newF=0）**＋分注 `stream-insertion-logic` Cross-realm streamBeforeHTMLUnsafe ×1（Streams 构造器转发联动，battery +1P/−1F）＝k360 递延 4F（B1r iframe realm WritableStream＋B2 DOMParser ownerDocument＋E×2 adopted mid-stream registry）全收＋分注 1F 联动收口。dom 全腿（domparsing 89 页）、tt 保险腿、wc 回归腿（本轮补跑）与 engine lib 判读见 §3/§4。
- 刀体：三文件 +111/−10（`part02.js` ownerDocument 域章＋`part03.js` CE 派发 effective registry 独占探针＋`part05.js` iframe realm Streams 构造器转发）；shim 拼接体 13,270,211 字节 `node --check` 通过。
- 会话谱系：k361 为 429 死亡轮续收——上轮已完成三迭代（k361a 探针定谳 B1-G4/B2/E1/E2 → k361b B2 收口 56P/3F → k361c E 组收口 59P/0F 全绿 solo）与探针四页，死亡时电池未发射、未提交；本轮续收电池＋判读＋落库。树状态经 mtime 对账＝k361c 已验证字节（part02 21:58:22 / part03 21:52:55 / part05 21:31:18，均早于 k361c bin 锚 21:59）。

## 1. 根因与刀面选择

k360 递延三组，k361a 探针（`evidence/k361-probes/probe1-k361a.log`）定谳：

- **E×2（adopted mid-stream registry）**：`part03` `_ceApplyConn` 派发 walk 的定义查找主表先查——stream 目标 mid-stream 被收养进 iframe 文档后，元素 node document 生效 registry 已是 iframe per-realm registry，但主表命中短路了 scoped 查找：构造经 regK359 落 iframe（k359 物化臂）、连接被主表短路 → main-log 得 `constructed`/`connected` 而 iframeLog 缺 `connected`。spec 「look up a custom element definition」只问元素 node document 的单一生效 registry，无主表回落。
- **B1r（iframe realm WritableStream）**：Streams spec 接口全 `[Exposed=*]`（Window+Worker），`__zwHtmlTagIface` 值集与 `_zwHtmlElementIfaces` 清单均不含 → iframe realm 流构造器全缺，`stream instanceof iframeWin.WritableStream` 断言炸 `undefined`（probe B1-G4）。
- **B2（DOMParser ownerDocument）**：DOMParser 文档流式写入后，`querySelectorAll`/树内文本注释等产物 `ownerDocument` 走 R156 缺省回落主文档——doc 级/元素级查询产物与 mut 树轻量子缺域章。

## 2. 刀体

### part03（CE 派发 effective registry 独占探针）

- `_ceApplyConn` walk 每元素在既有主表查找前先 `__zwCeResolveRegistryOf(node)`：命中**非主非 null 印** registry → 本 walk 只查该 registry（miss 恒 null 不回落主表＝spec 单一 registry 语义），命中置 `_k218Realm`（adoptedCallback 抑制门同 k117f/k200/k359 反查臂）。
- 独占语义覆盖 ns/nh 分支与 plain 分支；`_k361Scoped` 在席时 k200 synthetic 臂、k359 scoped 反查臂、刀㊽ cbi 臂、k117f ownerDocument 臂全部跳过（同一 resolve 结果，不重跑）——每臂零触碰原语义（`_k361Scoped` 不在席时逐字原路径）。
- 零行为面：主实例命中、null 印（主文档、detached 无槽文档、模板 contents owner 域）、resolve miss → `_k361Scoped=null` 既有链逐字原样；`_ceApplyConn` 无注册早退门在前（非 CE 页零成本）。

### part02（ownerDocument 域章）

- doc 级：`_zwParsedDoc` `querySelector`/`querySelectorAll` 产物盖 `_zwOwnerDoc`（`getElementById`/`getElementsByTagName` 委托同获章）——spec 查询产物 node document 即源文档。
- 元素级：`_zwWrapQ` 查询根带 `_zwOwnerDoc` 时子树产物同域；QWrapMap 回落臂同章。
- mut 树：`_zwOwnerDoc` 在席时树内文本/注释轻量产物（ownerDocument prototype getter 恒主文档）盖 own 章（`hasOwnProperty` 守卫，nodeType 3/8 限定）；`_zwMEl` 元素自带描述符链不动，外部 append 产物（createElement 时域已盖章）不动。
- 主文档域（无 `_zwOwnerDoc`）逐字零变化。

### part05（iframe realm Streams 构造器转发）

- realm 装配处转发七名：`ReadableStream`/`WritableStream`/`TransformStream`/`WritableStreamDefaultWriter`/`WritableStreamDefaultController`/`ByteLengthQueuingStrategy`/`CountQueuingStrategy`——`win[X]===undefined && typeof globalThis[X]==='function'` 才转发（幂等；主窗缺席名跳过）。流对象经 `new globalThis.WritableStream` 创建（part15），原型链即主构造器，转发后 per-realm `instanceof` 成立（R181/k117h/k195 同模式）。

## 3. 判读

### dom 腿（domparsing 全腿，k361 bin md5 `064a2216f18e44f8590ea845f1b182f3` @ `05e2ea5d5`，22:39:58 构建）

- 计数 **3070P/337F/7T** vs k360 基线 3071P/341F/7T（`/tmp/k360-work/dom-NEW.log`）。
- **+5P/−5F 真收益，newF=0**：目标页 `stream-html-custom-element` 55P/4F→**59P/0F**（battery 复证 solo 预测）——B2 ownerDocument 域章 ×2（DOMParser 文档域＋iframe 文档域/realm）＋E×2 adopted mid-stream registry（独占探针收口）；外加分注 `stream-insertion-logic` Cross-realm streamBeforeHTMLUnsafe WritableStream realm 断言 ×1（part05 Streams 构造器转发的联动收益）。
- −6P＝`zz-k360-probe.html` 探针页已按 k360 NOTICE 移出语料（记账，非回归）。
- newin Fail ×1＝`stream-sanitizer-img-ctor` `Control check for streamPrependHTMLUnsafe`——**截断抖动非回归**：BASE 中该子测零出现（页级 Timeout 在两轮同席，BASE 页在子测上报前超时，NEW 页多推进一拍让它上报）；同族 control-check（HTMLUnsafe/AppendHTMLUnsafe）两轮同红；页面 P=72↔72 零 Pass 丢失。
- 恒等：T 集 7=7 逐位；其余 F 集逐名恒等（comm 仅上述五 gone 一 newin）。

### tt 保险腿（trusted-types 全腿，同 bin）

**2963P/19F/16T 对 k360 账面逐位恒等**（`comm -3` 空，第六连轮谱承）——part03 独占探针非 CE 页零成本门实证。

### wc 回归腿（web-components 全腿，本轮补跑，同 bin）

**21938P/343F/10T**；T 名册 10=10 逐位恒等。无同窗基线（k359/k360 均未跑 wc），对 12-10 recalib 名册（361 F/T）net −8：GONE 9 名（form-associated delegatesFocus ×3、registries createElement/createElementNS upgrade-candidate ×2、template-as-descendant ×2、Document-prototype-currentScript ×2——均为 k352-k360 刀系列域的真回收）、NEWIN 1 名＝`innerhtml-on-templates/innerhtml.html`「Test loading of HTML document from a file」。该 1 名 **BASE 臂 A/B 定谳非本刀造成**：k361 字节 solo 3P/1F 复现、`git checkout HEAD~1` 三 part 退刀重建后 solo 3P/1F 同形（k360 字节同红）＝存量红（part15 模板物化代际或语料漂移域，挂账 §5），k361 三刀面对 plain iframe 文档零机制触达。

### engine lib（cargo test -p zero-engine --lib，test-guard --compile-first 包裹）

**4640P/39F（52.27s）**，失败名册对 k360 账面 39 名 **逐名恒等**（`comm -3` 仅 k360 文件 `result:` 摘要行格式残影，测试名零差异）＝家基底（k294 账面承），非本刀造成。

### 独立复核（并行推刀席＝原 ae809ab8 席，23:20 补记）

- 同 bin 锚独立重放同款四腿电池链（`/tmp/k361-work/battery.sh`，22:38 发射）：dom **3070P/337F/7T**、tt **2963P/19F/16T**、wc **21938P/343F/10T**、englib **4640P/39F**——与上四节逐数一致，独立第三复演成立。
- img-ctor Prepend control-check newin 增**第三轮数据点**：k359 轮 log（`/tmp/k359-work/dom-NEW.log`，k359 字节＝更早代际）同名子测同红——359/361 两代红、360 轮绿，与「页级 Timeout 前推进拍数抽签」机理三点三角吻合，存量抖动归属加固。
- 操作警示：本席 wc BASE 臂（23:03 发射）与收账席 wc 臂同窗并发全量同语料电池，双写者令 `wc-BASE.log` 计数恰 2×（43876P/686F/20T）且中途截断——该日志弃用，A/B 定谳以收账席 solo 臂为准；并发席在同 clone 跑同语料电池时日志路径须席前缀隔离。两席各自 BASE/restore 序列并发交叠后收敛：本席 restore 复核 worktree clean＋bin `064a2216` 恒等，git 实况无残渣。

## 4. 保险验证

- bin 锚：`target/release/zero-wpt-runner` md5 `064a2216f18e44f8590ea845f1b182f3`（22:39:58 构建 @ HEAD `05e2ea5d5`＝k361 刀体），dom/tt/wc 三腿同 bin；englib 腿同源码 debug 工件。
- fmt/clippy：本轮零 `.rs` 改动（三文件均 `.js`），fmt 门禁不适用；engine lib 全绿谱（39F 家基底）+ 拼接体 13,270,211 字节 `node --check` 通过（终字节复核，与蓝图数吻合）。
- 双执行体协调：续轮检测到死轮遗留 `battery-k361.sh`（gate-wait 挂起，prebuild 已败零工作量）与并行推刀席——前者经 cmdline+cwd 核验后 kill（防 dom/tt 日志路径在飞碰撞），后者已推刀体 commit（git 实况 `origin/main == 05e2ea5d5`）；判读域字节绑定以此 bin 锚为准。

## 5. 挂账（下一刀候选）

- **wc 存量红**：`innerhtml-on-templates/innerhtml.html`「innerHTML of template element … Test loading of HTML document from a file」（testInIFrame 资源文档 template.innerHTML 替换断言）——BASE 臂同红，k358 流式物化底座或更早代际遗留；候选刀面＝part15 `_p15WriteSink`/DSR 对 iframe 资源文档 template 内容替换臂重勘。
- 深链 AAR（html5ever 13.9 多重格式重建）承 k360 §5 原样。
- 跨流挂账承 k360 §5：DSR 43/6＋sanitizer 300/38（BASE 在席，非本刀域）。
