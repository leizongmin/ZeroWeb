# 刀k222：form-associated D 面收编——callback 3 键＋validation anchor 键＝4 键 GONE

刀面 bin `1953daf32c67327be4089caaa18d6074`（/tmp/k222-final.bin，电池 md5 内嵌断言锚定）。
锚：k221-s1 **17760P/273F/10T（F∪T 283 键）**，`/tmp/k221-anchor-ft-sorted.txt`。

## 刀面（part03.js 4 面＋part04.js 1 面）

1. **part04 R5340 臂补 CE 断连派发**（sel 容器 removeChild 的 pending 解析子臂，
   gate `child && sel && !child.__zwHandle && !child.__zwSelector`）：该臂摘除
   innerHTML 产物（无 handle 无 sel）只清挂槽/断链，已连 custom 子的
   disconnectedCallback 与 formAssociatedCallback(null) 零派发。补
   `nodeType === 1`＋`typeof _ceApplyConn === 'function'` 双门
   `_ceApplyConn(child, false)`（同构先例：part04 handle 树 R2994 臂 part03:11622、
   part03 刀㉟ plain 树臂；was 记账门使同态幂等双调安全）。
   https://dom.spec.whatwg.org/#concept-node-remove
2. **part03 `__zwCeFaceDis117` 断连旗标三点**：sweep 循环
   `_zwCeSweepFormOwners117` 对 flag-true 元素 continue 跳过；disconnect walk
   删键处置 true；connect 记账处清 false。动机：登记表 `_ceFaceLiveEls117` 跨测试
   累积（升级尾登记、从不移除），已断连元素在其他根的后续 sweep 中被重解析——
   旧代死对象与断连窗元素经陈旧 overlay 链被判 in-doc → byId 命中未摘 form →
   错位 FACE 派发。时序自洽：head sweep 先于 walk 执行（19863 区），当前 cut
   子树元素在其自身 head sweep 时未打旗标（自然处理、终局 null 由 per-element
   cut=self 派发负责），前代断连元素已被旗标跳过。重连自然清除恢复参扫；
   adoptOnly 不触旗标；ctor 初始 FACE 直派不经 sweep 不受影响。
3. **part03 `_zwCeFormById117` 文档序首个 FORM 语义**：JS 树走查（自身根子树 →
   documentElement，每根内文档序首个 FORM 命中）为主，engine getElementById 降为
   兜底（JS 走查不可达域）。spec form owner 要求「树序中首个 id 匹配的 form
   element」，engine id 索引对重复 id 是 last-set-wins（判别探针实证，见下），
   不能承载此语义。pending 窗行为不变：probe117d 实证该窗 engine 视图 miss、
   本就走查臂命中。
   https://html.spec.whatwg.org/multipage/forms.html#form-owner
4. **part03 anchor 走查跨视图身份桥**（本轮前段）：`_zwCeAnchorSameEl`＋walk 双臂
   ——setValidity anchor 的 shadow-including 走查经 SR hop 落 host 视图身份分裂
   （qSA 产物视图 parentNode 链不含 host 视图 → 合法后代误判 NotFoundError）。

## 探针链定谳（探针页电池前已删净：zz-k222-a2/b1/c1/c2/c3，`grep -c zz-` = 0）

- **c3b→c3c（R5340 修复前→后）**：CAPPRE 双采样定谳「反链正常、remove 清链但不
  派发」——`pd3: OWN:container SLOT(ps=#container,ph=null) pn=container`（槽与
  反链都生效，R304 假设证伪）→ CAPPOST `pd3: OWN:null NOSLOT`（清链不派发）。
  c3c trace `APPLY-DIS root=pd3 ... <= PreDefined._zwMElRemove` 证明新臂生效，
  Disassociation 翻绿。
- **c1d（Updating-id 判别）**：`C1 gEBI(target)===f0: true`（单 id 时 engine
  正常）；`C2 setAttr form3 id=target 后 pd1.form: =f2`（重复 id 解析到后设者
  ＝last-set-wins 实证）。定谳＝engine id 索引语义缺失，刀面 3 在 shim
  form-owner 解析点按 spec 语义自持。
- **c3e（三刀面齐后探针页）**：5 测全 Pass（Associate by parser / Parsed,
  connected, then upgraded / Disassociation / Updating "form" / Updating "id"），
  dump 探针 test 故意 Fail 不计。
- **solo 终态（final bin 双页）**：form-associated-callback.html **5P/0F/0T
  rc=0**；ElementInternals-validation.html **12P/2F**（`"anchor" argument`
  GONE；残 2F＝owner form checkValidity CE 臂＋:valid :invalid CE 臂＝k221
  候选图第 4 项原样，k223 域）。

## 电池判读（launcher 单例 flock＋bin md5 内嵌断言＋TIME_LIMIT=1800 双轮；锚 k221-s1）

**s1 = 17440P/269F/11T（280 键）；s2 = 17807P/269F/10T（279 键）。**
launcher `/tmp/k222-battery-launch.sh`（07:20:02Z–07:38:49Z EXIT=0，双轮 BIN-MD5
断言恒等 1953daf3）；提取式双侧同形（状态前缀保留，LC_ALL=C awk）——首版剥前缀
提取撞全量假 churn 一次自纠在案。

对 k221-s1 锚 comm：

- **GONE=4 与发射前预测精确一致（s1/s2 双轮同键集，零 surprise）**：
  ElementInternals-validation `"anchor" argument of setValidity()`（anchor 身份桥）
  ＋form-associated-callback Disassociation（R5340 臂）＋Updating "form" content
  attribute（断连旗标）＋Updating "id" attribute of form element（byId 文档序首
  FORM 语义）。form-associated 族残面键集 s1≡s2 恒等无一变化。
- **NEWIN=0**：s1 唯一 NEWIN＝
  `Timeout shadow-dom/reference-target/tentative/property-reflection-imperative-setup.html`
  整页 Timeout；s2 同页跑满 2700P 复位——k221 s1≢s2 同族两页同形（wallclock-contention
  整页 wobble 在册；发射窗内 ZeroWeb-2 异 clone css 流语料腿并发负载），真子测零丢失
  （该页锚态全过隐形）。s2 对锚 NEWIN 集为空。
- **ΔP 双轮精确闭合**：
  - s1 对锚 −320 = +4（GONE 翻绿）−11（imperative-setup 整页 Timeout 截断 2700→2689）
    −313（gethtml 巨页截断深度 3384→3071）✓
  - s2 对锚 +47 = +4（GONE 翻绿）＋43（gethtml 深度 3384→3427）✓
  - gethtml 深度三轮 3384/3071/3427 巨幅摆动＝在册巨页截断噪声不记账。
- **census 记账 +4**（92,518 → **92,522**；DC-3 ≥94,093 余 1,571）：仅 GONE 4 键
  稳定翻绿，截断深度摆动不记账。

## 残面移交 k223（沿用 k221 §k222 候选图残项）

- formDisabledCallback 状态机 8F（`:disabled`/`:enabled` FACE 臂＋有效态派发机
  ＋FormData/submit 排除）。
- owner form checkValidity CE 臂＋:valid :invalid CE 臂 2F（本轮 solo 复证在案）。
- delegatesFocus focus 委托链 2F。
- target-element GC 1F（时敏族在册，低优）。
- pending 窗连接时 FACE 首派缺口（无语料钉；R5340 补的是断连面，连接面 insert
  臂不达 plain fragment apply 的首派缺口仍在）。
- engine id 索引重复 id tree-order-first 语义缺失（全局 getElementById 域，
  本刀仅在 form-owner 解析点 shim 自持；label for= 路 `_zwPlainGetById117` 同型
  暴露未动）。
