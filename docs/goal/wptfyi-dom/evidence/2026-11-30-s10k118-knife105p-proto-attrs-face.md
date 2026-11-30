# s10k118 · 刀105' — Event isTrusted accessor 化 + Document/Element/AbortSignal/DOMTokenList 原型规范面

日期：2026-11-30 · 授权：上轮 CONTINUE「刀105'——Event isTrusted own accessor 化 5 键（写点谱广须槽写点同步）＋Document.prototype 族 ~30＋Element classList setter（PutForwards）/children/attributes instanceof（NamedNodeMap 全局缺席）」

## 刀面清单（落码事实）

| 面 | 位置 | 形 |
|---|---|---|
| isTrusted own accessor（c:false/set:undefined，值面 `_zwTrustedV` 槽） | part01/02/03/05/06 全部 9 个 defineProperty 写点 | getter 读 `this._zwTrustedV === true`；defineProperty 会 throw 且吞同 try 块 `_zwUaDispatch` 标记 → 写点全部迁槽写 |
| Document.contentType 真 getter | part16-interface-proto | 槽读 `__zwContentType`（createDocument/createHTMLDocument 写点同步迁槽，part06 9866/9979），缺省 'text/html' |
| Document fullscreen 族 | part16-interface-proto | fullscreenEnabled/fullscreen get false＋LegacyLenientSetter 形 set no-op；fullscreenElement get null；exitFullscreen override 双臂 `Promise.reject(TypeError)`；onfullscreenchange/onfullscreenerror 槽 `__zwDocOnFsc105/Fse105`；unscopables 四键 |
| ShadowRoot fullscreenElement | part16-interface-proto | 同 Document 形 |
| Element.shadowRoot get null | part16-interface-proto | attachShadow own 面遮原型 |
| Element.classList PutForwards | part03 `_zwMClassListFor` | cl 加 `value` 访问器（get join / set `_zwCLWrite`）＋setPrototypeOf DOMTokenList.prototype；Element.classList set 走 PutForwards `this.classList.value = v` |
| Element.children HC 真链 | part03 doc literal IIFE 31659 | setPrototypeOf(HC.prototype) 后补非枚举 own push/splice/indexOf（HC.prototype 链 Object.prototype，relink 断 Array 链——b1 437F 根因，见下） |
| Element.attributes instanceof NamedNodeMap | part03 `_zwAttributesGet` 25646 | NNMT 全局缺席 → `_k105nnmt` Object.setPrototypeOf(NamedNodeMap.prototype) 后包 Proxy |
| Element.remove brand guard | part03 11913 | 函数体 `nodeType !== 1` throw TypeError（name/length 钉保留） |
| Element.onfsc/onfse | part16-interface-proto | 槽 `__zwElOnFsc105/Fse105`；requestFullscreen override 双臂 Promise.reject |
| AbortSignal.onabort | part16-interface-proto | get null / set 槽 `__zwOnAbort105` |
| DOMTokenList iterable | part16-interface-proto | 五件套（4 enumerable＋@@iterator e:false）＋@@toStringTag |
| NodeList.prototype 供值面 | part06 | `_nl105LenGet`（brand 三印记＋索引计数＋`_zwNlLen105` trap 标记防自环，name 'get length'/length 0）＋desc {get,set:undefined,e:true,c:true}＋iterable 五件套＋@@toStringTag；R198 trap walk `_zwNlLen105 === true` 命中返 null 按真实计数回落（part05:15387） |

## 判读

### b1 电池作废与根因（判读纪律：首射即判前必核全腿）

k105b1（BIN_MD5 `51637b94b36b9bb1d0992dc99bff9595`）solo 2713P/4F 正常（总数 2717=基线 2655+62 恒等），但 dom 437F / tt 20F / san 17F 大回归。

根因链：part03:31669 doc literal `children` 数组 relink 到 HC.prototype 后丢失 Array 链方法（HC.prototype 链经 part05 unchain 到 Object.prototype），`doc.children.push` 不再是函数；part05:3337 `doc.children.push(docEl)` 的 throw 被 try/catch 吞 → detached 文档 documentElement 不入 children → DOMImplementation createDocument 簇 252F wholesale。

修复：relink 后 `Object.defineProperty(_c, 'push'/'splice'/'indexOf', Array.prototype.*)` 非枚举 own 直落；全谱扫其他数组方法消费零残留；createDocumentFragment（32751 plain literal）与 template content getter（27801 fresh array）确认安全无需改。修复后重建 bin `5b011c9de7d037d1a1c355d6f984f0f6`（32.22s）→ k105b2 电池。

### solo 腿（k105b2 复核）

基线（k104'，/tmp/k104b2-solo.log）：2655P/62F。b1 solo：2713P/4F（总数恒等闭合）。

59 REMOVED 家族 census（comm 对基线）：
- Document fullscreen 族 ~13（onfullscreen×4 窗、fullscreenEnabled/fullscreen、exitFullscreen、fullscreenElement×2、Document+xmlDoc 双实例面）
- Element 族 ~14（attributes/children/classList/shadowRoot/onfsc/onfse/requestFullscreen/remove×2）
- Event isTrusted 6（Event/CustomEvent/… new+createEvent 双形）
- NodeList 8（length×2、iterable×2、prototype object×2、item type/arity）
- DOMTokenList iterable×2、AbortSignal onabort×2、ShadowRoot fullscreenElement、Element primary interface 面等
- 余 3F = Stringification 已知挂账族（document.querySelectorAll / document.body.children / fragment）

### dom 腿（k105b2 判读——2 新增 F 全谱定谳为刀内回归，b3 复验）

基线（k104'，/tmp/k104b2-leg-dom.log）72F → b2 16F（58 REMOVED）。tt 2289P/15F、san 773P/5F 与基线计数恒等；ref exit 0（521/521＋204/204）。BIN_MD5 `5b011c9de7d037d1a1c355d6f984f0f6` 全程未漂。

2 ADDED（comm 对基线）双回归定谳：

1. **Event-dispatch-redispatch「First mouseup should be trusted」got false**——根因：runner 走 V8Sandbox native bindings 通道（ZW_NATIVE_DOM 先装，`_defineEventSubclass` guard `if (globalThis[name]) return` 让位），宿主 mouseup = V8 FunctionTemplate 产物 own **data** isTrusted:false（c:true，probe `ownDesc = data v=false c=true` 实证）。刀105' 写点迁 `_zwTrustedV` 槽后，槽写只达 shim `_makeEvent` own accessor（c:false）读面，native 产物公开面 unreadable（slot 变 expando）。基线 defineProperty {value:true, w:true, c:true} 直写公开面故过。修复（刀105'b）：13 个 trusted 写点（part01:2189/part02:7112/part03:22493/part05:19409 guard/part06 九处）槽写＋`Object.defineProperty(ev,'isTrusted',{value:true,w,c,e})` 双形——shim accessor 面此形必 throw 静默（槽写已承真），native data 面（c:true）defineProperty 替值承真；untrust guard 同步双形（条件 `slot===true || isTrusted===true`，写槽 false＋defineProperty false 兜底）。
2. **Event-dispatch-single-activation-behavior 整页 throw「Illegal invocation at Array.value ← Array.from」**——根因：part03 doc literal children（31659）与 `_zwDescChildrenGet`（25038）relink 到 HC.prototype 后，`Array.from(e.children)`/`for-of` 落 HC.prototype @@iterator，其 brand check `!this.__zwHC`（实例印记，本数组无）即 throw（part05:~111507 concat 面实证）。push/splice/indexOf 已补但 @@iterator 漏。修复：两站 own `Symbol.iterator` 直落 `Array.prototype[Symbol.iterator]`（本数组即活存储，索引迭代语义同 HC live 面；非枚举防 for-in/Object.keys 进）。

probe zz-k105it（已删）：修复后 `mouseup.isTrusted = true`＋`ownDesc = data v=true`；两页复跑 redispatch 4P/0F、single-activation 132P/0F。

### b3 全腿复验（终判读）

BIN_MD5 `f299e90330df9b8480e5967063c472dc`（刀105'b 双修复后重建 35.36s），发射器内嵌断言未漂。

| 腿 | b3 | 基线（k104'） | 判读 |
|---|---|---|---|
| solo（idlharness） | 2713P/4F | 2655P/62F | 总数 2717 恒等闭合；F 集 full-line comm：**R=59/A=1**（A＝any.js unscopables worker 仿真 artifact，定谳接受） |
| dom | 60200P/14F | 72F | **A=0/R=58**（对 b2 恰 −2＝redispatch＋single-activation 两回归修复页，余 F 零漂移；P 总数截断落位浮动，F 集权威） |
| tt | 2289P/15F | 2289P/15F | 恒等 ✓ |
| san | 773P/5F | 773P/5F | 恒等 ✓ |
| ref | exit 0，Layout 521/521＋Text 204/204 | 同 | 恒等 ✓ |

净结果：solo R=59/A=1（A 已定谳）＋dom R=58/A=0。knife104（上游并行，part01b atob/btoa）与本刀文件域不相交，rebase 干净。

### HEAD 复验定锚（rebase 后）

pull --rebase 并入上游 css 刀k185 `deb4dc584`（sizing composition % 通道——layout-engine `postprocess.rs`＋part194-197 pins，js_dom_shim 零相交但 zero-wpt-runner 链接 layout-engine → bin 域变）。rebase 干净无冲突，提交号重放 d35a747c1→`0e8d3072b`（fix）/ 725b0968b→`7b07857e3`（docs 收账）。

HEAD 复验 bin `1e367a469d3396287409c2ef410242ba`：
- solo 2713P/4F——输出对 b3 **字节恒等**（md5 `a8d6c5984d04b311722755477cab18ab`，runner idlharness 输出零时变内容 → 确定性域面 rebase 零扰动，比计数恒等更强的闭合判）；复跑 1.0s real 实证腿速（solo/ref 腿亚秒级，电池 18min 由 dom 预算截断腿主导）。
- reftest exit 0，Layout 521/521＋Text 204/204——两次独立复跑恒等（log md5 差＝逐案计时行）。

事故记：HEAD 重建首射 rustc ThinLTO SIGSEGV（zero-layout-engine lib，LLVM FunctionImportGlobalProcessing 栈内崩）——编译器瞬态崩溃非码因（本刀仅 .js shim），`RUST_MIN_STACK=33554432` 重试 37.72s 过。

### any.js unscopables 1 ADDED 定谳（接受）

idlharness.any.js `global=worker` 只 fetch ['dom']；刀85 三键（prepend/append/replaceChildren）与 dom.idl Unscopable 行恰合基线过；本刀加 fullscreen 四键使 window（dom+fullscreen idl 面）全过而 any.js 红「unexpected property」。真 worker 无 Document（上游跳过该测试），本仓 runner 同窗仿真 worker 才跑 Document 测试——仿真 artifact。决策：保 fullscreen 键（真浏览器 window 语义），接受 A=1。

## 净结果

solo R=59/A=1（any.js unscopables worker 仿真 artifact，定谳接受）。dom 腿 b2 面 R=58，2 ADDED 刀内回归已修（刀105'b），b3 全腿复验定谳。
