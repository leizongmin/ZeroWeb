# 刀90：enumerable 残面统一开放——44 op 规范形＋Node/Event 常量两面＋nodeValue/textContent 全形＋18 op null-this 包壳（s10k103）

日期：2026-11-30 ｜ 前序：刀89-C（3aac8a0e0） ｜ 状态：**五门全绿已验证、已提交**

## 刀位

刀89-A/B/C 收口后 solo 残 593F 的剩余 enumerable 面三族（s10k100 审计＋s10k102 B 档电池实证续刀）：

1. **原型操作（op）残面**：`_defOp` 泛化臂未覆盖的 44 个 op 仍 enumerable:false——idlharness `do_member_operation_asserts` 的 enumerable/configurable/name/length 断言全灭。
2. **常量残面**：Node 18 常量＋Event 4 常量 enumerable:false——WebIDL 常量规范形为 `{[[Writable]]:false, [[Enumerable]]:true, [[Configurable]]:false}`，挂载形不符。
3. **访问器残面**：nodeValue/textContent 访问器缺 enumerable:true＋get/set 具名＋wrong-throw 形（90-C）；18 个 op 缺 null-this/{}-this TypeError 包壳（90-D，翻面后暴露的深层断言层——刀88 教训「enumerable 先短路掩盖后续层」第 3 次应验）。

## 刀面（5 文件，+268/−10）

- **part16-interface-proto.js**（+251）：文件尾追加刀90 段。
  - **90-A** `_k90Ops` 表 44 op（Node 15/Document 12/Element 9/EventTarget 3/Event 4/NodeList item）：读现行 desc，访问器形跳过，`defineProperty(fn,'name'/'length')` 规范化（arity 表含 cloneNode/getRootNode 1→0 等真 arity 订正），再以 `{w:true,e:true,c:true}` 重挂原型位。
  - **90-B** `_k90Consts`（Node 18＋Event 4 字面量表）×接口对象/原型两面 `{w:false,e:true,c:false}`，值取现行 desc.value 回填；`d.configurable===false` 幂等跳过（面守卫须接受 typeof 'function'——接口对象，首版 `!== 'object'` bug 被 node 冒烟抓到）。
  - **90-C** nodeValue/textContent 全形 wrap：`_k90Brand` 守卫（`o==null||o!==Object(o)||o.nodeType==null → throw TypeError('Illegal invocation')`），g/s 包旧 get/set＋`'get/set X'` 具名＋set.length===1＋e:true。
  - **90-D** 18 op null-this 包壳 `_k90Wrap`（Node 6 op＋Element 8 op 用 _k90BrandN〔nodeType 槽〕、Event 4 op 用 _k90BrandE〔instanceof Event〕、EventTarget 2 op 用 _k90BrandT〔`EventTarget.prototype.isPrototypeOf(o)`〕、MutationObserver 2 op 用 _k90BrandM〔instanceof〕）：fn=wrapper 调 guard(this) 后 old.apply；包壳后沿 globalThis 原型链下行（深度 8）找首个 `value===old` 的 own 描述符**同 desc 形重指壳 fn**（window own 面与原型面同源，保 `window.addEventListener === EventTarget.prototype.addEventListener` 恒等断言）。
  - 刀80 头注追加推翻说明（s10k100 审计＋B 档电池实证，enumerable 非钉敏感面）。
- **part03.js**（+8/−2）：`_zwNodeConsts` 挂载 `{value, enumerable:false}` → `enumerable:true`＋注释（WebIDL 常量规范形；w:false c:false 由 defineProperty 缺省承担——R23 钉 4 实得 0 的根因在源头修）。
- **part05.js**（+8/−2）：Event 常量挂载（Event＋Event.prototype 两面）同订正（原 R10 for-in 卫生理由被 s10k100 审计推翻）。
- **part07.rs**（R23 钉）：枚举断言期望 "0"→"4"＋注释订正（WebIDL 常量 [[Enumerable]]:true，r3046 先例形）；值断言不变。
- **part38.rs**（s37 钉）：`__r_et_nonenum` 期望 ""→"addEventListener,removeEventListener,dispatchEvent"＋消息（刀90 规范形开放，NPO named-prop 两断言面不变）。

### 方法身份红线核查

刀90 只改 desc 旗标＋fn.name/fn.length；90-D 包壳换 fn 引用但实例 own 面与原型面双侧解析同源（`this.X !== Iface.prototype.X` 身份比较语义不变），window own 面重指保恒等。

## 判读历程（v1→v4）

- **v1 误杀教训**：solo 尾部 `idl_test setup Fail: TypeError: Illegal invocation` 被当新回归杀批、造两探针页排查——基线 k89c-solo9 对账定谳 **window.js 两变体 setup Fail 是基线既有**（xpath createExpression/createNSResolver 无实现族）；v1 实为 REMOVED=52/ADDED=0 净增益。教训：判读必先 comm 基线 F 集，尾部 Fail≠新败。
- **R23 钉 4 实得 0**：90-B 全空转——常量挂载源缺 configurable → c:false 不可重定义——修源头 part03/part05 挂载 flag，90-B 保留为幂等冗余。
- **s37 钉新红**：part38.rs:343 期望 EventTarget 三方法 enumerable:false——循 r3046/R23 先例订正期望。
- **v3 dom ADDED=1 红线**：90-D 包壳致 window own 面（旧 fn）与原型面（新壳）分裂——`window.addEventListener === EventTarget.prototype.addEventListener` 恒等断言红——加 window own 面重指链修平。
- **v4 终判全绿**。

## v4 五门终判（隔离二进制 md5 `26317452d8a8b2cfe7f31ad8620bbcce`）

| 门 | 结果 | 对基线 |
|---|---|---|
| solo（FILTER=idlharness） | 2076P/593F | k89c-solo9 1892P/777F → **REMOVED=184/ADDED=0**，常量 0 残留 |
| dom 电池腿 | 60,066P/603F | k89c-v9 F 集 comm **REMOVED=184/ADDED=0**（P 漂移＝巨页截断噪声，F comm 权威） |
| san 腿 | 773P/5F | 恒等（0/0） |
| tt 腿 | 2290P/14F | 恒等 |
| ref 腿 | EXIT=0 | 全绿 |
| 钉门（cargo test -p zero-engine --lib，test-guard --compile-first 4G/8G/850s） | **4397P/5F** | 恰基线五红（xpath_r2981/event_r138/t8g_npo/treewalker_r41/wc_m1_ce_reactions） |
| fmt | `cargo fmt --all -- --check` RC=0 | — |

增益构成（solo 184 行分层）：90-A/C 面 52（22 op＋nodeValue/textContent ×2 页）＋90-D null-this 面 40（18 op 包壳）＋常量源头 flag 修 92（Node 18＋Event 4 ×两面×页变体）。

## 并发纪律留档

兄弟轮 k177 css 电池在飞期间共享 target 冻结：v1 重建窗（02:52:48Z）落 `.acceptance/dps/k90-rebuild-window-notice.md` 归因；v3 起**隔离 target**（仓库同级独立目录 `../k90-target`，48G copy＋36s 增量重编译）零共享面，发射器内嵌 BIN_MD5 断言，编译窗通知 `.acceptance/dps/k90-compile-window-notice.md`；收账后隔离 target 已删。

## md5 绑定

| 工件 | md5 |
|---|---|
| 判读二进制（隔离 target） | `26317452d8a8b2cfe7f31ad8620bbcce` |
| part16-interface-proto.js（终版） | `d25abb412847c1c872330341df802b5c` |
| part03.js | `456c4c52fa62acbec43ec47f36002e28` |
| part05.js | `57beb92e7b23c883375d204ebfd92da1` |
| part07.rs | `9843f060ded11e153c3bdc7d4077764f` |
| part38.rs | `1a44905abc960822fd5ff3713ff77ec7` |
| v4 发射时 src freeze | `150f4718`（发射器 /tmp/k90-v4-batt.sh 记录） |
| 共享二进制（兄弟轮加载域，未动） | `a140af5938f1a4a117ba76b07faf54d6` |

## census fold

上轮待写 fold 87,009＋刀90 电池 REMOVED 184＝**87,193**；DC-3 线 94,093，余 **6,900**。

## 排除面留档（刀91+ 挂账）

- **刀91＝readonly attr 11 个**（baseURI/childNodes/firstChild/lastChild/nextSibling/nodeName/nodeType/ownerDocument/parentElement/parentNode/previousSibling）＋NNM length：readonly 规范形 set===undefined 须写点全谱迁移（89-C 先例流程）。
- CharacterData.remove/NodeIterator 3 op（原型缺席）、Element.remove（writable iff）、MutationObserver 已入 90-D。
- exitFullscreen/requestFullscreen（assert_unreached/Promise 族）、PutForwards/Replaceable setter 形（fullscreen*、classList 7 行）。
- customElementRegistry/AbortController.signal/AbortSignal.aborted/reason/Attr.value/isConnected（异型 receiver 层）、Window.event（getter 形）、Document.fullscreen（unscopables）。
- 工厂 own-mount 家族 ~486 行、真 arity gap 88 行（R 系 op arity wrapper，须解身份比较约束）。

## 证据日志

/tmp/k90-v4-solo.log、/tmp/k90-v4-F-{solo,dom,san,tt}.s、/tmp/k90-v4-launch.log、/tmp/k90-pingate2.log；基线 /tmp/k89c-solo9.log、/tmp/k89c-v9-F-dom.s。
