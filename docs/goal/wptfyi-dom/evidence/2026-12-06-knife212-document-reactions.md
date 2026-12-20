# 刀k212 · custom-elements/reactions/Document.html 12F 收编（iframe/M-world Document 级 CE 反应漏斗）

日期：2026-12-06 · 语料 pin `31597693` · 执行席 solo 收刀

## 刀面

`custom-elements/reactions/Document.html` 12F 全收（12 个 `test_with_window` 判据全部经 srcdoc iframe 的 `contentDocument` 落 M-world 文档——part03 doc literal＋part05 装饰的非主文档域）：
importNode ×2／adoptNode／execCommand('delete')／title.text／body ×2／open／write ×2／writeln ×2。
电池红利 2 键：`HTMLTitleElement.html` title.text disconnected 1F＋`parser/parser-uses-registry-of-owner-document.html` iframe 域 subtest 1F。

## 根因分解

- **总根因**：Document 级 CE 反应漏斗（importNode/adoptNode/body/title/open/write 族＋execCommand）在 M-world（iframe contentDocument）域上缺臂或缺域一致——克隆/导入/插入各时点的构造与反应派发只对主文档域成立。
- **importNode 接收方域（T2，part06 `_k122bEff`）**：options 缺席的 fallback 域从硬编码主文档改为接收方文档（`this.nodeType===9 ? this : globalThis.document`）；doc literal 委托面以自身为 this 进主 face（`.call(this)` 保 receiver）；window-less 文档默认域为 null → 走查整体跳过（T1 域面豁免）。
- **克隆免构造双站（T1，part06＋part05）**：spec concept-node-clone 保持 custom state——克隆已升级元素不得重跑 ctor。①importNode 走查臂 `_srcUp`：`src instanceof ctor` 为真跳 `_ceRunCtor`，原型经 setPrototypeOf 回落对齐；②cloneNode 时点：R209 内 `doc.createElement` 触发刀117f 升级臂重跑 ctor → 模块级计数窗 `_zwCeCloneSuppress`（part05），已升级源置位窗使刀117f 臂跳过构造，克隆原型由 cloneNode 侧对齐（try/finally 包 createElement）。
- **body 视图 walk 域一致门（T6，part03 k117i）**：plain 臂 entry 主表先手＋k200 synthetic 放行域＝主表 tag 跨域升级 iframe 元素（parser REG 面）。修＝synthetic 分支内 `_k200OdReg.get(tag)` miss 时 `_k200ConnOk = false`——**只拦升级不杀 entry**（首版置 `entry = null` 连带杀已升级实例派发＝connected-callbacks REG）；升级条件与 deref 全加 `entry && entry.ctor` 守卫。spec 依据 look-up-a-custom-element-definition 只查 node document 关联 registry；连接派发不受域门（已升级 CE 跨文档连接即派）。
- **`__zwK212DocStruct` 章门（T7，part05 k117f 回落）**：`_tree` 根/body/docEl/headEl 视图打章，detached `createElement('body')` 无章判 false——detached body appendChild 不误连。
- **armed 会话门（T4，part05）**：`doc.__zwB1KeyFace = { del: _b1Delete, armed: false }` 在 iframe win test_driver IIFE 发布；ETU 构造器 `set_test_context` 或 `applyKeys`（send_keys）置 `armed = true`；execCommand 折叠臂只在 `armed === true` 走键语义 hook，否则落裸折叠删除臂（元素子经 own removeChild CE 断连派发＝T4 断连反应；文本子删尾字符；forwarddelete 对称）。ETU 页键路径字节零触碰。
- **title `.text` IDL（T5，part05）**：getter 子代 Text data 递归串接；setter slice 后逐 removeChild（工厂 removeChild CE 断连承载 disconnected 反应）＋`doc.createTextNode` appendChild；`if (local === 'title')` 条件块落 `_zwIframeCreateElement`。
- **open/write 族（T8-T12，part03，本刀前段已落）**：open wipe 清 `_tree`＋置 `_zwWriteOpenK212` 旗标；write/writeln 隐式 open 走同一旗标；write 构建连接序＝k118 walk 前移（构建即派 connected）。
- **adoptNode adopted 预派发（T3，part03）**：跨文档 adopt 在 adopted(oldDoc,newDoc) 时点预派发 reaction。
- **R365 template 域归一（T2 首断言，part05）**：template 宿主 `_r365EffDoc = el._zwContentsOwnerDoc`（经 `el.content` 惰性建）→ contents doc 无 `_zwCERegistry` → 零升级＋kid ownerDocument=contents doc。

## 关键诊断

- **T1 双站定位**：走查臂 `_srcUp` 修后 solo 仍 11/12——构造不在 importNode 走查时点而在 cloneNode 内部（R209 `doc.createElement` → 刀117f 升级臂）；`_zwCeCloneSuppress` 计数窗双落地后才 12/12。
- **域一致门首版杀 entry REG**：电池 2 NEWIN=1 `connected-callbacks.html :: Inserting the shadow host of a custom element into the document of an iframe...`——`entry = null` 连带杀已升级实例派发（k202 adopt 重指 ownerDocument 后主表 entry 是正确派发源）；终形只设 `_k200ConnOk = false` 保 entry，battery 3 该键 Pass、NEWIN=0。
- **全行键 comm**：截断键（页＋`::`）会掩消息级 F 集翻转——`$2,$3` 键首版 comm 假恒等，全行键重提才暴露 parser subtest 翻转与真实 GONE 面。
- **兄弟流负载截断判读**：电池 1/2 连续 reference-target 双 Timeout＋gethtml −560 截断疑系统性；solo imperative-setup 2910P 健康＋发现兄弟流 css-values 电池在飞（ZeroWeb-2 clone）＋gethtml solo 负载下同样截断＝负载伪影定谳（F 集恒等＋k210/k211 历史摆幅 ±650 同族）；电池 3 ref-tgt 恢复印证 wobble。

## 验证

- solo（guard 包裹，每文件单独调用）：`Document.html` **12P/0F**（首轮 11P/1F → 克隆免构造窗后 12/12）；`adopted-callback.html` **71P/0F**；`connected-callbacks.html` 终形电池 **48P/0F**；`parser-uses-registry-of-owner-document.html` **7P/3F**（3F＝window.document/implementation/XMLHttpRequest 前存红恒等）；`upgrading/Node-cloneNode.html` **7P/2F**（前存红恒等零 REG）。
- `cargo fmt --all -- --check`：零 diff。clippy（guard 包裹 `-p zero-engine --all-targets -D warnings`）：rc=0。
- 电池 REG 判读：见下节。

## 电池 REG 判读

基线 `/tmp/k211-battery.log`（k211 收账后 **18470P/363F∪T**）。终判电池 `/tmp/k212-battery3.log`：**17924P/349F∪T**（电池 1/2 为中途迭代形态，含域一致门首版 REG 暴露）。

- **F∪T multiset comm**（LC_ALL=C awk 提取＋全行键 comm）：**GONE=14 恰刀面**（Document.html 12 键＋HTMLTitleElement title.text 1 键＋parser iframe 域 subtest 1 键）、**NEWIN=0 字节级＝零 REG**。
- **ΔP 页级闭合**（全电池仅 4 页漂移）：gethtml 3539→2979（−560＝兄弟流负载截断族）＋ Document +12＋HTMLTitle +1＋parser +1＝**ΔP=−546 恰闭合**。
- 终判：**零 REG**。

## census

92,443 ＋ 14（Document 12＋HTMLTitle 1＋parser 1）→ **92,457**，距 DC-3 线 ≥94,093 差 **1,636**。

## 挂账

- parser 页残 3F（window.document / `document.implementation.createXHTMLDocument()` / XMLHttpRequest 的 parser registry 面＝主文档 parser 域跨文档缺口，前存红非本刀引入）。
- armed 门只在 ETU 页置位；裸 execCommand 键语义在纯 JS 语境不生效（语料无钉面）。
- gethtml/reference-target 巨页负载截断 wobble：兄弟流电池在飞时落位浮动，判读以 F 集恒等＋solo 健康仲裁（在案噪声族）。
