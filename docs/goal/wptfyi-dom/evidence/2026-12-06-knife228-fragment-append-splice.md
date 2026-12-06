# 刀k228：模板 fragment append splice 根修——共享记账臂子反链重指＋fragment 不入树

刀面终 bin `42a066b45bd0dd87aefd998bbe6e24ca`（HEAD 基线 eef627232+k227 落库态；
单文件 `part05.js` 63+/15−；特征串 `_k228` 计数入 bin 判读；concat node --check OK）。
k227 残面清单第 2 项（模板 content fragment append 不 splice＝append 根缺陷）收口。
census 92,538→**92,538**（GONE(knife)=0 严格双轮＝零语料键翻转：根修把 disabled 页
树形修回 spec 形但其判据走 v6 双域身份走查超集臂保持绿，其余语料页无该缺陷形断言面
＝根修刀零增益零回归，距 DC-3 校准线 ≥94,093＝1,555）。

## 根因谱（zz-k228-a 探针四通道钉面，判读后删除）

k227 disabled 页 trail 观察形「div.parentNode 停留 `#document-fragment`、
fragment.parentNode=SR」根修刀。探针四通道（sr.append / appendChild / insertBefore /
prepend，各断言 child.parentNode=目的地＋fragment.parentNode=null＋fragment 清空＋
序）：

- **Channel A**（`shadowRoot.append(template.content.cloneNode(true))`——disabled 页
  同形）：基线红（child parentNode=fragment）。走查链＝`Element.append` get trap
  （part04:14377）→`_appendVariadic`（part05）handle-fragment 臂→`_recordHandleChild`。
- **Channel B**（容器 `appendChild(fragment)`）：基线红在 fragment 链
  （frag.parentNode=容器——WC-M3 切片 8 expando 只盖子）。
- **Channel C**（`insertBefore(fragment, ref)`）：基线绿（t8i 展开臂已修子链＋从不写
  fragment 槽＝既有正确面）。
- **Channel D**（`prepend(fragment)`）：基线红（同 A 型）。

**双写点定谳**：

1. **`_recordHandleChild` flatten 分支**（part05:11383，全通道共享记账）：只搬
   registry 数组（fkids push 进父 arr＋清空 fragment registry），子的
   `_zwNodeParent` 槽仍指装入时的 fragment（克隆期 `_r145F.appendChild` 所写）→
   `_parentNodeFor` R51 槽优先命中 stale 链＝child.parentNode 恒返已清空 fragment。
   且 R91 尾写无条件把 fragment 本体父反链写为容器＝fragment.parentNode 恒返容器、
   isConnected 恒真（spec：fragment 不入树，parentNode 不变）。
2. **R51 汇流点第二写点**（part01:12168 `_mo_notify` childList addedNodes 逐个记父）：
   `_appendVariadic`/`_prependHandleVariadic` 把 **fragment 本体** push 进
   `added` → 调用方 MO notify 的 R51 汇流点把 fragment 父槽重写为容器——即使
   `_recordHandleChild` 修净，此写点复活该链。R51 注记自证的约定
   「fragment flatten 的 addedNodes 已是子节点列表（R47 ceAdded 语义）」被 append/
   prepend 漏斗违反（part04 appendChild trap 遵守＝其 addedNodes=ceAdded 平子）。

## 修复面（part05.js 单文件四处）

- **`_recordHandleChild` flatten 分支**：fkids 逐个（有 `__zwHandle` 者）槽重指
  `{parentSel:null, parentHandle: parentHandle, nextSibling:null}`（与 WC-M3 切片 8/
  t8i 展开臂同形——该两臂各自已修，共享臂收编剩余通道）；R91 尾写加
  `!_fragmentHandles[child.__zwHandle]` 门＝fragment 不再记父（R140 live sync 对
  fragment 的刷新保留）。Channel C 的 t8i 臂从不写本槽＝本分支对齐既有正确面。
- **`_appendVariadic` handle-fragment 臂**：`added` 记**平子**（须先于
  `_recordHandleChild` 取——flatten 读后清空 registry；`_k228fk` slice）。fragment
  出列后 R51 不再重写其父槽；平子入列接通 MO addedNodes/`_ceApplyConn`/k124 adopt
  走查对移动子的消费（旧版三站在 fragment 空壳上空转）。
- **`_appendVariadic` MEl 臂**（nodeType 11 plain fragment）：`added` 记平子
  （`_r4600c` 逐个 push）＝同 R47 约定；空壳 fragment 不入列。
- **`_prependHandleVariadic` fragment 分支**：`added` 记平子（循环逆序→逆序 push，
  尾 `added.reverse()` 恢复参数序）；`_e119p` 槽写收进 else 臂＝fragment 不写父槽。
  R51 经调用方 MO notify（addedNodes=平子）逐子记父。

## 验证

- **探针终判**（bin 42a066b4）：四通道＋followup **5P/0F EXIT=0**（基线 A/B/D 红
  三通道全翻绿；C 恒绿）。判读后删除，发射前 zz-glob=0 门。
- **k227 钉面零漂**：label-delegatesFocus **2P/0F**、disabled-delegatesFocus
  **1P/0F**（v6 双域身份走查为超集臂，根修后仍绿＝双保险不回退）、
  form-disabled-callback **10P/0F**、ElementInternals-setFormValue **57P/0F**、
  focus-within-shadow **1P/0F**。
- **fragment 族钉面**（testharness-dom）：Node-appendChild **11P/0F**、
  Node-insertBefore **40P/0F**、Node-childNodes **6P/0F**、ParentNode-append
  **25P/0F**、ParentNode-prepend **22P/0F**、Node-replaceChild **29P/0F**、
  Node-isConnected **4P/0F**、Node-contains **1482P/0F**、Range-insertNode
  **1840P/0F**（后三全量套绿）。
- **非候选定谳**：retargeting-focus-events/test-001 solo 4F 键＝k227 锚同键恒等、
  Node-cloneNode 2F 键同恒等（根修不触达＝该两页红根因另刀）。
- **电池双轮**（launcher `/tmp/k228-battery-launch.sh` flock 单例＋逐轮 bin md5
  内嵌断言 `42a066b4`＋发射前 zz-grep=0 门，TIME_LIMIT=1800；锚 k227-v6-s1/s2
  267 键）：s1 13:29:26Z 发射 pid 3431383/腿 3431470，13:38:21Z BATTERY-DONE
  （RC=2 有 Fail 常态码）＝**17748P/257F/10T·267 键**；s2 13:38:21Z 发射、
  13:47:49Z BATTERY-DONE EXIT=0＝**17161P/257F/10T·267 键**。两轮对 k227-v6-s1
  键集 comm **零差**；s1↔s2 comm -3 **0 行**（本轮连 wobble 漂移都无，比 k227
  双轮更稳）；对 k227-v6-s2 恰 GONE=1/NEWIN=1＝property-reflection.html
  Timeout 键↔`.labels` Fail 键互换＝k227 已裁定的时敏 wobble 页，非刀因。
  **GONE(knife)=0／NEWIN(knife)=0 严格双轮**＝63+/15− 共享记账面零语料回归；
  T 10=10 稳；P 浮动 −205/−472＝gethtml 截断带（k223-k227 同带）不入判读。
  disabled-delegatesFocus 电池 Pass 维持（v6 超集臂保绿＋本刀树形根修双保险）。

## 残面清单（k229 候选兼核）

1. 前置引擎面未核：`_prependHandleVariadic` 对 engine 侧走通用
   `__zw_insert_before_handle_handle(handle, fragHandle, ref)`（非专用
   AppendFragmentChildren 变体）——engine insert-before 对 fragment handle 的展平
   语义未取证（JS 面已一致，宿主树序按 fetch 脚本子集现绿；无语料钉面不动）。
2. MO removedRecords 面：flatten 时 fragment 自身的 childList removed record
   （part04 trap R334 已发；append/prepend 漏斗不发）——无语料钉面，挂账。
3. k227 残面①（UA 指针 click target=label 本体不经 R4004 激活转发）与
   FIXME(composed retarget)、Arm 1 空 shadow FIXME 不变。

## 核验席独立复核（k228 落库后，verifier 席）

字节绑定：commit `ce49df746` 的 part05.js blob `5d607204` ＝ 工作树现文件恒等；
核验席自 HEAD 显式重建 release bin（54.68s），md5 `342c18a1`（与写者电池 bin
`42a066b4` 不同＝同源重建漂移常态，字节绑定以 blob 恒等＋特征串为准）；bin 内
特征串 python 字节计数 `_k228fk` 4／`__k227fwd` 0（k227 trail 剥离净）／`_k227sr` 15／
`_fzLbl` 13——k228 刀体在、k227 面完好。现树 concat 34 parts 212,391 行
node --check OK（核验席自拼非写者产物复用）。

行为复核（核验席自建探针 `zz-k228v-verify`，判读后删除）：四测 **4P/0F EXIT=0**——
A flatten 子反链重指（disabled 页同形 parentNode===sr）、B append fragment 不入树
（detached 宿主 isConnected=false spec 形＋connected 宿主变体 shadow 边界穿越
isConnected=true＋kid.parentNode===sr）、C insertBefore 展开序 [I,U,B]、k227 恢复
（eventFired/focusin@form/R4600 走查 srae=DIV/document.activeElement=host/
focusout 级联）。首轮 1F 为核验探针自身断言错（detached 宿主影子树按 spec
shadow-including root 语义 isConnected 应 false，Chromium 同形），修正后全绿——
非产品缺陷。k227 钉面：disabled **1P/0F**、label **2P/0F**；fragment 族钉面
Node-appendChild 11P／Node-insertBefore 40P／Node-childNodes 6P／
Node-replaceChild 29P／ParentNode-append 25P／ParentNode-prepend 22P／
MutationObserver-childList 38P，全 0F 且 P 计数与写者宣称逐一恒等。

电池键级三向 comm 复核（写者双轮产物独立对账）：k228-s1 vs k227-v6-s1 锚 0 行、
k228-s2 vs 锚 0 行、s1↔s2 0 行，267=267=267 键——**GONE(knife)=0／NEWIN(knife)=0
严格双轮**独立复证。探针页清理后工作树净（仅 gitignored evidence/）。核验席对
part05 刀面零字节改动。
