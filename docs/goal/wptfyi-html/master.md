# HTML、XHTML 与 DOM 接口控制面

**当前状态（2026-12-03，刀136 收口）**：face **122,421**（读数持 11-29 cron 快照 `fb18de57a`＋刀106~刀136 腿面累加，最新刀136 +54；验收线 ≥148,391 余 25,970；口径＝DC-3 只按 `html/` 记账）。**本轮刀136 收口**：通道族 IDL 形面 50F 双页同翻（MessageEvent 13＋MessagePort 8＋MessageChannel 2＋BroadcastChannel 2×2 页）＋messageevent-constructor 页 +4 红利，两迭代——k123 HostBlock 黑名单族全走源面（part05），k130 让价翻案（MessagePort 非构造收回）：①**MessageEvent 13F＝k81 Event 同型降级**：五 readonly attr（data/origin/lastEventId/source/ports）构造器 own 物化→内部槽 `_zwMe*`（non-enumerable）＋原型 accessor（品牌门＋'get X' 名牌＋readonly 无 set——interface: attribute 断言＋assert_inherits 双根因）＋具名 initMessageEvent（length 1＋品牌门＋type 必参＋重置 `_zwEvD` 三态与五槽）；`_zwMakeMessageEvent` `ev.data=` 改槽直置（readonly accessor 上线后赋值静默丢；without-ports/010 钉 undefined 语义靠槽缺省保）。②**MessagePort 8F**：existence new-throw 翻案＝`_k129NoNew` 表＋`MessagePort: 1`（页 new 恒抛；**内部分配五处全在 wrap 外**——part05 中继 pagePort/workerPort＋MessageChannel ctor p1/p2＝闭包本名解析不落全局 wrapper、part02 SW 路＝`_k130OrigCtor.MessagePort` 旁路〔k130 登记表旁路先例，注册前回落全局槽〕）＋postMessage length 2→1（minOverloadLength）＋postMessage/start/close 具名化＋三品牌门＋onmessage 重裹（品牌门保 addEventListener+start 语义＋get/set 名牌——裸原型读恒抛断言）＋onclose/onmessageerror 缺席补形（EventHandler accessor 对，setter 落槽不注册 listener——本 shim 无 close/messageerror 派发路径，k135 EventSource 同款双派发护栏）。③**MessageChannel 2F**：port1/port2 own 物化→内部槽 `_zwPort1/_zwPort2`＋原型 readonly accessor（品牌门＋'get port1/port2' 名牌）。④**BroadcastChannel 2F**：postMessage/close 品牌门（元数据 k123 非 HostBlock 族已修，唯品牌门不补）。**iter1→iter2**：全量腿 A/B dP=+56 暴露唯一新红＝Passing null for ports to initMessageEvent（旧形 op 缺席时「调用 undefined」TypeError 假满足 assert_throws_js，op 落地后 null ports 静默落 [] 现形）→ports 改 `_zwConvertTransferSequence` 序列转换（null/非序列 TypeError）→iter2 干净。＝全量腿对刀135 **刀面 +54**（worker idl 页 773→798〔F 32→7＝SetPrototypeOf 6＋Worker ctor 1〕＋exclude 页 1423→1448〔F 205→180〕＋messageevent-constructor 页 +4〔initMessageEvent operation/Default event values/default parameter values/ports FrozenArray 同页翻绿〕；探针 BORN +9−k135 探针 GONE −6 另账；零新生红零 dTO）。englib 门两轮 **4529P/5F 开工绝对基线恒等**；定向腿 5961→**6011**（+50 恰 worker idl 25＋exclude 25 全预判，iter2 复核恒等）；零 .rs 改动 fmt 零义务；探针 9/9 绿两轮用后即删（MessageChannel/BroadcastChannel roundtrip 全绿＝**k124 通道护栏零扰实证**——源面品牌门/metadata 与宿主形挂载分界）。**方法沉淀**：shim 语法哨兵装配序＝js_dom_bridge.rs include_str! 次序（part01c/01d 在 part06 后）——sort -V 数字序拼接假红 Unexpected token。**残面**：worker idl 页余 7F＝[[SetPrototypeOf]] 6F（引擎域贵）＋Worker.prototype.constructor 恒等 1F（R3089 共享 realm 互斥）；exclude 页余 180F＝Location own 反向面 30F＋BarProp 16F＋余散面；MessagePort.onclose/onmessageerror 仅 accessor 形（无派发路径）；k123 EventSource readyState 遮蔽残记账；MessageChannel/MessageEvent 槽化改实例 own 键面（Object.keys/泛型 clone 面——零 pin 覆盖，A/B 恒等面监控零外溢）。**通道腿面 83,459P**（A/B 83,411→83,468 含探针净 +3，删探针后常驻）。**下刀候选**：① **Location own 反向面 30F**（引擎 location Proxy defineProperty trap 拒新属性＋ancestorOrigins [SameObject] 空 DOMStringList 白名单）② open-features BarProp 16F ③ include 页 Window/Document own location 6F ④ Navigator languages 页面冻结 +1 ⑤ SetPrototypeOf 6F（引擎域贵评估）⑥ exclude 残 180F 续切 ⑦ cron 快照核对 materialize ⑧ DC-3 对账（≥148,391）。案卷：evidence/2026-12-03-knife136-channel-family-idl.md。

**当前状态（2026-12-03，刀135 收口）**：face **122,367**（读数持 11-29 cron 快照 `fb18de57a`＋刀106~刀135 腿面累加，最新刀135 +51；验收线 ≥148,391 余 26,024；口径＝DC-3 只按 `html/` 记账）。**本轮刀135 收口**：worker idl 同型散面 36F＋exclude 页共享原型回声 15F（原型全局唯一，源面修一处双页同翻；两迭代）——刀134 残 68F 非通道族散面全采：WorkerLocation 11（9 attr getter＋toString 全经品牌门＋toStringTag＋'get X' 名牌循环〔引擎字面量 getter 名推断缺位兜底〕）＋Origin 6（from 名牌〔k123 Host 形 static 有槽即跳〕＋isSameOrigin/isSameSite 品牌门＋0 参 TypeError＋toStringTag）＋EventSource 5（close 品牌门＋toStringTag＋handler 三名 own→原型 accessor——**setter 落 `_zwOn*` 槽不注册 listener**：`_dispatch` 对 handler 与 `_listeners` 各派一次，落 listener 即双派发）＋ImageBitmap close 品牌 1＋createImageBitmap 4（wrong-this/two-few 改 `Promise.reject`——Promise-returning op 同步 throw 翻 assert_unreached）＋DWGS toStringTag 双挂（guard 臂＋幂等规范化臂；类串伪象根源＝EventTarget.prototype 自带 'EventTarget' 标记遮蔽缺标记接口）＋Worker 9（postMessage length 1＋terminate/postMessage 名牌〔引擎匿名赋值不推断 name〕＋onmessage/onerror/onmessageerror 品牌 accessor 三件＋**iter2 补 postMessage/terminate this 品牌门**——iter1 元数据断言翻绿后 op 测试推进到 wrong-this 臂全红暴露；`terminate.call(null)` 旧形还把 `_terminated` 写上 global＝sloppy 装箱实证）＋WorkerNavigator 2（languages 冻结副本＋toStringTag）。**k123 mounter 架构勘谳**（本刀最大信息增量，part18-exclude-idl.js 实读）：Host 形 op 只做 k126 metadata 修形不补品牌门；Worker/MessagePort/MessageChannel/MessageEvent/SharedWorker 在 HostBlock 黑名单（k124 通道护栏）连 metadata 都不承接＝Worker 页 op 元数据须源面直挂；part18 双世界运行（worker 页 attr 面已绿实证）；readyState route accessor（缺省常量 0 无 set）遮蔽 shim own 槽＝sloppy 赋值静默丢弃（EventSource close 的 readyState 值面残记账，idl 断言面无此脸）。＝全量腿对刀134 **刀面 +51**（worker idl 页 737→773〔F 68→32〕＋exclude 页 1408→1423〔F 220→205〕；探针页 BORN +6 另账；Document|Window 109/189 与 HTML.+ 3656/240 逐位恒等零外溢；零新生红零 dTO 零 GONE）。iter1→iter2：全量腿 A/B dP=+51 暴露 Worker op wrong-this 残红 3 面→补两品牌门→定向腿 5910→5955→**5961**（+6 恰三脸×2 页全预判）。englib 门两轮 **4529P/5F 开工绝对基线恒等**；零 .rs 改动 fmt 零义务；探针首版注释自绊通道 skip 谓词（k134 教训三演：禁词清单写进注释被 `html_syntax_case_skipped` 扫中页不发现）；A/B 脚本 sed 派生路径串核对无塌缩（k104/k115 判例）。**残面**：worker idl 页余 32F 全挂账＝通道族 25F（MessageEvent 13/MessagePort 8/MessageChannel 2/BroadcastChannel 2，双页各 25F 共 50F 须 runner 通道联合设计）＋[[SetPrototypeOf]] 6F（引擎域贵）＋Worker.prototype.constructor 恒等 1F（R3089 共享 realm 互斥）；EventSource readyState 遮蔽残记账；window navigator.languages 冻结 +1（Navigator 面）。**通道腿面 83,405P**（A/B 83,354→83,411 含探针 +6，删探针后常驻）。**下刀候选**：① **通道族 runner 联合设计 50F**（MessagePort/MessageChannel/MessageEvent/BroadcastChannel 双页同翻——onmessage getter 品牌＋postMessage length/品牌＋start/close 名牌＋port1/port2＋MessageEvent 构造字典面）② **Location own 反向面 30F**（引擎 location Proxy defineProperty trap 拒新属性＋ancestorOrigins [SameObject] 空 DOMStringList 白名单）③ open-features BarProp 16F ④ include 页 Window/Document own location 6F ⑤ Navigator languages 页面冻结 +1 ⑥ exclude 残 205F 续切 ⑦ cron 快照核对 materialize ⑧ DC-3 对账（≥148,391）。案卷：evidence/2026-12-03-knife135-worker-idl-scatter.md。

**当前状态（2026-12-03，刀134 收口）**：face **122,316**（读数持 11-29 cron 快照 `fb18de57a`＋刀106~刀134 腿面累加，最新刀134 +56；验收线 ≥148,391 余 26,075；口径＝DC-3 只按 `html/` 记账）。**本轮刀134 收口**：WGS.prototype 24 名挂载＋wctx own 10 名删除＋**receiver-keyed 槽解析**（[Global] 判定分叉〔刀133 定谳〕承：WGS 仅 [Exposed=Worker] 非 global——成员归 interface.prototype、self must inherit 禁 own、readonly 无 set、[Replaceable] origin set 必须、op＝data 槽 {w,e,c}＋length=minOverloadLength＋name=成员名＋{} 恒抛＋this=null 同引用自动跳过＋too-few minLength===0 只 cb〔clearTimeout/clearInterval/importScripts 挂载即绿〕/minLength≥1 需 0 参 TypeError）＝①WGS.prototype 挂载块（readonly attr 四名＋crossOriginIsolated＋origin Replaceable accessor 对＋handler 五名槽表＋onerror 特例存 main._internalOnError＋op 11 名 name/length 两件套——消息形 `Failed to execute 'X' on 'WorkerGlobalScope': 1 argument required, but only 0 present.`）②**核心发现：闭包捕获形 misroute**——首版成员闭包捕获 mount 时 worker 实例被 englib 嵌套 worker 测试 1 新红抓破，runner 探针石锤（c1 自标 myTag、c2 后建重挂、c1 回调 bare `self.myTag` 取到 d1 的标记）：同页先后多 worker 下老 worker 回调 bare self 经原型 getter 全被劫持到最新构造者 wctx＝中继弹回 pending；修复＝per-wctx 非枚举槽 `_k134Loc/_k134Nav/_k134Org/_k134Main/_k134Imp/_k134H`＋`_k134Recv(this)` 解析（成员状态 receiver 取、闭包仅兜底装箱 this 形；定时器字符串形态 with 编译同改）——**闭合 k132 R3089 族「嵌套 worker misroute 窗」的 WGS 成员半边**（DWGS own 成员无此窗）③影子前导链聚合设计撤回（二分实证非根因后回退 own-only k131 形——V8 with 查链 spec 强制裸读经原型链命中挂载成员，receiver 即 wctx 与槽解析同源；影子集维持 own 全集超集纪律）。＝全量腿对刀133 **刀面 +56**（worker idl 页 681→737〔attr existence 12＋op existence 10＋too-few 10＋inherit-type 24 逐项全预判〕；零新生红零 dTO 零 GONE/BORN 页、mover 唯一页与刀面全同）。englib 门 iter1 4528P/6F（嵌套红）→receiver-keyed iter2 **4529P/5F 开工绝对基线恒等**→注释收口 iter3 恒等复核；零 .rs 改动 fmt 零义务；探针两版 10/10 绿用后即删（方法教训：通道 skip 谓词 `source.contains("new Worker(")` 扫探针原文含注释，两度自绊）。**残面**：worker idl 页余 68F＝通道族（MessageEvent 13/MessagePort 8/Worker 7/MessageChannel 2/BroadcastChannel 2 ~25F HostBlock 黑名单须 runner 通道联合设计另刀）＋WorkerLocation 10/Origin 5/EventSource 4/ImageBitmap 1/(other) 5 散面＋[[SetPrototypeOf]] 6F（引擎域贵）＋DWGS onmessage 深面 2F；R3089 余窗仅 Worker.prototype.constructor 恒等 1F。**通道腿面 83,354P**。**下刀候选**：② Location own 反向面 16F（引擎 location Proxy defineProperty trap 拒新属性）③ exclude 残 ownDef-inherit 互斥三件＋too-few 37F 试点 ④ Document/Window 190F＋HTML.+ 残 240F ⑤ 通道族 runner 通道联合设计 ~25F ⑥ cron 快照核对 materialize ⑦ DC-3 对账（≥148,391）。案卷：evidence/2026-12-03-knife134-wgs-proto-receiver-keyed.md。

**当前状态（2026-12-03，刀133 收口）**：face **122,260**（读数持 11-29 cron 快照 `fb18de57a`＋刀106~刀133 腿面累加，最新刀133 +31；验收线 ≥148,391 余 26,131；口径＝DC-3 只按 `html/` 记账）。**本轮刀133 收口**：DWGS [Global] self own 形＋WorkerNavigator 原型形——**[Global] 判定分叉定谳**（语料 html.idl 实证：WorkerGlobalScope 仅 [Exposed=Worker] 非 global〔成员归 interface.prototype、self must inherit 禁 own〕vs DedicatedWorkerGlobalScope [Global=(Worker,DedicatedWorker)]〔成员归 self own＋原型不得有＋accessor getter 形＋get.call(undefined)===self[name] 恒等＋wrong-this {} 恒抛〕；刀132 只修接口对象形面、成员挂载位置错位是 DWGS/WN 红全根因）＝①wctx 四 op 具名化＋this 品牌校验臂（放行 undefined/null/globalThis 装箱/wctx/DWGS 实例、拒 {}——global 分支 get.call(undefined) 恒等断言要求 undefined 放行）＋postMessage length 1＋rAF/cAF 0 参 TypeError ②wctx.name accessor 对（[Replaceable] set 必须 function）＋onmessage accessor 补校验/name＋onmessageerror 新 own accessor ③WN.prototype 摘 productSub/vendor/vendorSub（NavigatorID [Exposed=Window] worker 侧不含）＋语料 10 名 getter 品牌校验＋'get X' name＋readonly 去 set（spec desc.set===undefined 形）＝全量腿对刀132 **刀面 +31**（worker idl 页 653→681 +28〔28 测逐项全预判〕＋navigator.any.worker +3〔productSub/vendor/vendorSub 摘除同码臂直接连带〕；零新生红零 dTO 零 GONE/BORN 页）。englib 门 iter1 4528P/6F（＋part61 钉 ro throw 形红）→钉改值保持形（readonly accessor 无 set 后 sloppy 赋值静默——spec 两形态均只读，k127 T66/T72 钉面合法更新先例）→iter2 **4529P/5F 开工绝对基线恒等**；探针三版 5/5 绿用后即删（前两版红＝探针自身断言错）；预挂账 008.worker.js −1 未发生（workers/ 目录不在本通道）。**断言链钉死（刀134 复用）**：global op/attr＝self own data/accessor 形＋length=minOverloadLength＋fn name＝成员名/'get X'/'set X'＋get.length 0/set.length 1＋{} throw＋undefined 放行；非 global attr＝原型 accessor＋wrong-this throw＋readonly 无 set。**残面**：**刀134 WGS.prototype 24 名挂载＋wctx own 24 名删除＋影子前导全链名 gather**（WGS 60F 主矿＝12 attr＋12 op existence＋own 遮蔽 ~31F；删 own 后裸标识符解析须沿原型链聚合——影子集变化面须 A/B 逐页核对）＋[[SetPrototypeOf]] 6F（JS 普通对象不可锁原型，引擎域贵挂账）＋MessageEvent/MessagePort/Worker/BroadcastChannel 通道族 30F（HostBlock 黑名单，须与 runner 通道联合设计）＋WorkerLocation 10F/Origin 5F/EventSource 4F 散面。**通道腿面 83,298P**。**下刀候选**：① **刀134 WGS.prototype 成员挂载＋影子链 gather ~55F** ② Location own 反向面 16F（引擎 location Proxy defineProperty trap 拒新属性）③ exclude 段残 ownDef-inherit 互斥三件＋too-few 37F 试点 ④ Document/Window 190F＋HTML.+ 段 240F ⑤ cron 快照核对 materialize ⑥ DC-3 对账（≥148,391）。案卷：evidence/2026-12-03-knife133-dwgs-global-wn-proto-shape.md。

**当前状态（2026-12-03，刀132 收口）**：face **122,229**（读数持 11-29 cron 快照 `fb18de57a`＋刀106~刀132 腿面累加，最新刀132 +16；验收线 ≥148,391 余 26,162；口径＝DC-3 只按 `html/` 记账）。**本轮刀132 收口**：worker 五族接口对象形面两迭代——iter1 链修＋槽冻结＋裸调恒抛＋length/name（WGS/DWGS/Worker `setPrototypeOf` 父接口对象链〔idlharness 1518-1526＝父接口对象本尊〕＋五族 `.prototype` 槽 {w:false,e:false,c:false}＋WL/WN 裸调 throw＋Worker 匿名 wrapper length=1＋WL length=0＋Worker name defineProperty——**匿名 wrapper 引擎不推断成员赋值函数名** name='' 探针定谳，「赋值键推断」假设翻车）＝worker idl 页 +12；iter2 无 [Constructor] 四族 [[Construct]] 恒抛（闭包品牌参 `_zwK132IfaceBrand`——内部分配通道 wctx.location/navigator 带参放行、页面 new 恒抛；WGS/DWGS 零内部分配直恒抛＋WN length=0 防品牌形参翻 length 断言）＝+4；合计刀面 **+16**（worker idl 页 637→653/805；零新生红零 dTO、mover 唯一页零外溢、write/url 家族逐位恒等）。englib 门两轮 4529P/5F 与开工绝对基线恒等（r138/t54/r41/r2979/wc_m1 逐名核对）；探针两版四轮用后即删（iter1 name 红→补臂 3/3 绿；iter2 v1 探针自身外部 `new WL` 无品牌自炸两红——探针即外部代码，码面封 new 后探针断言面须同步升级——v2 改只读 self.location/navigator 内部分配面 3/3 绿）。**批量 vs 单页分叉吸收裁决（刀131 前哨收口）**：iter2 批量 653P/152F＝定向腿 653P 恒等——分叉整体吸收，不再需要 bisect（机制＝guard 外幂等规范化对共享 realm 前序页旧形就地补链/冻结＋五族面全量重挂）；第三测 DWGS onmessage enumerable 红消息已推进到 attribute 深层断言，归成员断言深面桶。**残面**：Worker.prototype.constructor 恒等 1F（共享 realm 下 wrapper.prototype 复用 window 世界共享原型，与 window 世界互斥——R3089 已知限制长期挂账）＋DWGS onmessage/onmessageerror 2F（成员面）＋worker idl 页余 152F＝成员断言深面桶（k131 other 159F 同源）。**通道腿面 83,267P**。**下刀候选**：① **worker idl 成员断言深面 ~152F**（WorkerGlobalScope/DWGS/WorkerNavigator/MessageEvent/WorkerLocation 成员挂载与类型面，按接口聚类切刀）② Location own 反向面 16F（引擎 location Proxy defineProperty trap 拒新属性——ancestorOrigins 真语义须引擎白名单侧供 [SameObject] 空 DOMStringList）③ exclude 残 ownDef-inherit 互斥三件＋too-few 37F 试点 ④ Document/Window 190F＋HTML.+ 残 240F ⑤ cron 快照核对 materialize ⑥ DC-3 对账（≥148,391）。案卷：evidence/2026-12-03-knife132-worker-iface-object-shape.md。

**当前状态（2026-12-03，刀131 收口）**：face **122,213**（读数持 11-29 cron 快照 `fb18de57a`＋刀106~刀131 腿面累加，最新刀131 +41；验收线 ≥148,391 余 26,178；口径＝DC-3 只按 `html/` 记账）。**本轮刀131 收口**：worker 世界全局槽形翻面——wctx 78 名接口槽 defineProperty `{w:true,e:false,c:true}`（WebIDL 全局接口对象槽形；全局属性/操作 self/navigator/location/onmessage/setTimeout/fetch/btoa/atob/structuredClone/createImageBitmap/crossOriginIsolated 保 e:true 反形不翻面）＋`self.Object` 镜像（wctx 非真全局内建落真实 globalThis → idlharness 根接口原型链断言走 class-string 死分支，9F 根因）＋DOMStringList/ImageBitmapRenderingContext 补镜像（[Exposed=(Window,DedicatedWorker)] 双世界形）＋OffscreenCanvasRenderingContext2D 懒 getter 拆值槽（「should not have a getter」1F）＋`wctx.onmessage` enumerable:true＋WGS/DWGS/WorkerLocation 原型 constructor e:false＋worker 脚本影子前导 for-in → `getOwnPropertyNames(self)`（翻面后 for-in 不再枚举接口槽；onerror 入排除防 handler 丢失）＝全量腿对刀130 **腿面 +41**（worker idl 页 596→637/805；iface_obj 形面 50F 中 41 转化——17 iface existence＋9 class-string＋DOMStringList/IBMRC 各 9 全额＋OCRC2D；零新生红零 GONE）＋innertext +9＝dom 流修复（704e01af4/dae214bc1/4fbdf5b01 已入史）账，刀面只计 +41。englib 门 4529P/5F 与开工绝对基线恒等（212F 碰头波已被 dom 流清零）；structured-clone 148/152 双腿逐位恒等；探针 zz-probe-k131 双页用后即删。**碰头账（run-rules 9）**：两个外部 `claude -p` 会话武装 `/tmp/k131-chain.sh` 测量链消费本流 k131 二进制（build2 05:09），未改源码，产物（定向 DP=5810/全量腿 JSON/A-B 报告）借道互核一致，A/B 以原始 JSON 自算复核；提交前 pull --rebase 吸收其 master 收账。**批量 vs 单页分叉（刀132 方法论前哨）**：同二进制 worker idl 页批量 637P/168F vs 单页 640P/165F——差 3 测（WGS/DWGS constructor enumerable＋DWGS onmessage enumerable）批量未生效单页生效；worker 变体页＝window 包装页 `new Worker`（IIFE 影子共享 realm），前序页残留状态嫌疑，html/dom 子集 255 页批量复现跑**不复现**（05:46，640P/165F＝单页口径绿）——污染源收缩到 html/syntax 前缀或进程级长跑效应，刀132 首步 bisect（全量腿为唯一已知复现环境）；外部会话已自收口（rebase 后远端 main＝f4fc7afb3 含本刀 ca5f5d653＋其 23 名冗余块回滚，回滚行为中性：23 名 ⊆ 78 名 sweep）；磁盘二进制含已回滚块，下轮测量前须重建 runner；**刀132 验证链以批量口径为准，单页绿不作数**。**通道腿面 83,258P**。**下刀候选**：① **刀132 worker 五族接口对象形面 ~13F**（等待窗探针定谳配方：接口对象 [[Prototype]] 链 setPrototypeOf×3（idlharness 1518-1526 断言=父接口对象非 prototype object）＋.prototype 槽 {w,e,c} 全 false×5＋WL/WN 裸调 throw 臂×2＋Worker.prototype.constructor 恒等（k129 wrap 写手待定谳）＋DWGS onmessage/onmessageerror 附属 2F；配方草案 /tmp/k132-draft-notes.md——WL/WN 系 part05 闭包局部 window 世界走 k123 stub 零扰已核）② **批量分叉根因**（子集跑若复现→bisect 污染页）③ Location own 反向面 16F ④ exclude 残 ownDef-inherit 互斥三件＋too-few 37F 试点 ⑤ Document/Window 190F＋HTML.+ 残 240F ⑥ cron 快照核对 materialize ⑦ DC-3 对账（≥148,391）。案卷：evidence/2026-12-03-knife131-worker-global-slot-shape.md。

**当前状态（2026-12-03，刀130 收口）**：face **122,172**（读数持 11-29 cron 快照 `fb18de57a`＋刀106~刀130 腿面累加，最新刀130 +9；验收线 ≥148,391 余 26,219；口径＝DC-3 只按 `html/` 记账）。**本轮刀130 收口**：spec 非构造接口 no-new 名单九名＋原始 ctor 登记表——`_k129NoNew` construct 臂 throw 替代委托（HTMLUnknownElement/HTMLFormControlsCollection/RadioNodeList/CanvasGradient/CanvasPattern/BeforeUnloadEvent/PluginArray/MimeTypeArray/Plugin：bare-call 已抛后次级「must not be constructible」接棒翻绿）＋`_k130OrigCtor` 非 enumerable 原始 ctor 登记表（createEvent beforeunloadevent 行＋part01 k70 beforeunload 派发臂经全局槽解 ctor 必中 wrapper，内部 `new` 通道走原 ctor——TextEvent `_zwTextEventCtorRef` 同款先例；r14 createEvent alias 定向腿实证翻绿）＋HTMLElement 收编 wrap 回滚（k130 定向腿实证：wrap 换全局槽后 68 元素 ctor 链恒等断言 `getPrototypeOf(ctor)===全局槽父名` 全 P2F＝HTML.+ −68，按上轮预注册「净面负 mover 回滚该名」判据回滚——裸调/new-throw 两断言与 ctor 链重定第二 pass 挂账让价）＝全量腿对刀129 **腿面 +9**（exclude 1401→1408 +7＋HTML.+ 3654→3656 +2）刀面 mover 2 全正零负、write 3382/3408・url 1865/1901 逐位恒等零外溢。**s10k152 碰头账（跨流）**：pull 吸收 dom 流 `273f2b7c6` 查询键域重定义＋`666440eba` part94 迁移后 englib 门 4524P/5F→4320P/**212F**（showModal not a function／查询返 null 级联，含 dom 流自带新钉 gebi_fastpath_selection_k127 自红）——stash 对照实证失败集与 k130 改动逐位恒等＝零刀面差，按 run-rules 9 碰头不硬解：门禁改差分口径（对 HEAD 失败集恒等），飞书已通知 dom 流；腿效应 innertext −9（getter 204→199＋dynamic-getter 7→3）stash 后 HEAD 复跑逐位复现＝全额归因 s10k152，全量腿净 dP=0＝k130 +9−s10k152 −9 对冲，face 只计刀面 +9。englib 门 4320P/212F 失败集对 HEAD 逐位恒等（r14 翻绿；基线 5F 在列）；探针 zz-probe-k130 全绿用后即删；stale 全量腿（上轮 429 遗留 v2 shim CE 破形）cmdline 归属核对后终止未采数。**通道腿面 83,201P（净读数，innertext 对冲不动账）**。**下刀候选**：① **worker 页 iface_obj 23F**（21 全局槽 enumerable＋2 缺对象——worker 世界全局槽疑 c:false 致 k123 enumerable 修掷弃，须 worker 探针定谳）② **Location own 反向面 16F**（引擎 location Proxy defineProperty trap 拒新属性——ancestorOrigins 真语义须引擎白名单侧供 [SameObject] 空 DOMStringList）③ exclude 残 ownDef-inherit 互斥三件＋too-few 37F 试点 ④ Document/Window 190F＋HTML.+ 残 240F ⑤ 指针管线 click 默认动作（R5234/Rust 域贵）⑥ popover visibility 面 ~370F（跨流移交）⑦ headingoffset 簇 ~138F ⑧ open-features ~100F ⑨ innertext 残 ~92F（−9 归 s10k152 修复面，dom 流账）；setHTMLUnsafe；fullscreen/audio/video/scroll（最贵）；cron 快照核对 materialize（刀群净含刀110~130＋恢复面）；s10k152 修复后恢复 englib 绝对基线口径→DC-3 对账（≥148,391）。证据：[刀130 收账案卷](evidence/2026-12-03-knife130-no-new-orig-ctor-registry.md)（本地不入库）。

**当前状态（2026-12-03，刀129 收口）**：face **122,163**（读数持 11-29 cron 快照 `fb18de57a`＋刀106~刀129 腿面累加，最新刀129 +85；验收线 ≥148,391 余 26,228；口径＝DC-3 只按 `html/` 记账）。**本轮刀129 收口**：接口对象裸调包装臂（全委托形）——WebIDL 接口构造器 [[Call]] 恒抛，宿主形 ctor 全委托包装（裸调 new.target undefined 恒抛 TypeError；construct 沿 new.target 委托 Reflect.construct 保页 new 行为零差＋class extends 子类原型/字段双保）＋own 静态逐槽搬移（接口常量＋Symbol.hasInstance 品牌检查——engine 实例走 ctor 自有 hasInstance 判牌，引擎内原型与槽原型不恒同实证）＋TrackEvent 链修拆臂（接口对象链半臂解锁，原型槽半臂维持排除）＋表外独立 wrap 名单 68 HTML.+ 元素 ctor＝全量腿对刀128 腿面 **+85**（exclude 1382→1401 +19＋HTML.+ 3589→3654 +65＋messageevent-constructor +1）mover 3 全正零负、write/url 逐位恒等零外溢，englib 门 iter1 8 新红（常量丢/子类破/品牌失）→statics＋new.target 修复 iter2 **4524P/5F 失败集基线恒等**＝通道腿面 **83,201P**。**下刀候选**：① **刀130 no-new 名单 13F**（spec 非构造接口 wrapped 后次级「must not be constructible」断言：HTMLElement/HTMLUnknownElement/HTMLFormControlsCollection/RadioNodeList/CanvasGradient/CanvasPattern/DataTransferItem/NavigationDestination/BeforeUnloadEvent/PluginArray/MimeTypeArray/Plugin/MessagePort——construct 臂 throw 替代委托）② **worker 页 iface_obj 23F**（21 全局槽 enumerable＋2 缺对象——worker 世界全局槽疑 c:false 致 k123 enumerable 修掷弃，须 worker 探针定谳）③ **Location own 反向面 16F**（引擎 location Proxy defineProperty trap 拒新属性——ancestorOrigins 真语义须引擎白名单侧供 [SameObject] 空 DOMStringList）④ exclude 残 ownDef-inherit 互斥三件＋too-few 37F 试点 ⑤ Document/Window 190F＋HTML.+ 残 242F ⑥ 指针管线 click 默认动作（R5234/Rust 域贵）⑦ popover visibility 面 ~370F（跨流移交）⑧ headingoffset 簇 ~138F ⑨ open-features ~100F ⑩ innertext ~101F；setHTMLUnsafe；fullscreen/audio/video/scroll（最贵）；~12-03 cron 快照核对 materialize（刀群净含刀110~129＋恢复面）→DC-3 对账（≥148,391）。证据：[刀129 收账案卷](evidence/2026-12-03-knife129-bare-call-wrapper-arm.md)（本地不入库）。

**当前状态（2026-12-03 凌晨，刀128 收口）**：face **122,078**（读数持 11-29 cron 快照 `fb18de57a`＋刀106~刀128 腿面累加，最新刀128 +87；验收线 ≥148,391 余 26,313；口径＝DC-3 只按 `html/` 记账）。**本轮刀128 收口**：宿主形 prototype 槽冻结＋原型 constructor 形修正＋window.external 单例供体——v3「宿主 ctor prototype 槽一律不写」按 zz-probe-k128 全 47 失败接口实证破除（装载后 microtask data 槽 gOPD 读＋保值冻结恒等 ident=same 成员全存活，仅差异才动；TrackEvent 沿 `_k126ChainBlock` 跳过——part01b 惰性 prototype 槽重指形）＝ctor_prop 事件族 enumerable:true 翻正＋proto_obj 双世界翻转＋external 供体（`Object.create(External.prototype)`＋@@toStringTag；location.ancestorOrigins 核实引擎 location Proxy defineProperty trap 拒新属性不可达，挂账引擎白名单侧另刀）＝全量腿对刀127 腿面 **+87**（exclude 1309→1382 +73＋any.worker +13＋Document|Window +1）mover 3 全正零负、write/url 逐位恒等零外溢，englib 门 **4524P/5F 失败集基线逐位恒等**＝通道腿面 **83,116P**。**下刀候选**：① **exclude 残 ~232F 续采**（iface_obj 26F〔bare-call/new-throw 语义＋全局槽形＋class string，需 host ctor 包装臂〕＋too-few 37F 逐接口试点＋ownDef-inherit 互斥三件＋余长尾）② **Location own 反向面 16F**（引擎 location Proxy defineProperty trap 拒新属性——ancestorOrigins 真语义须引擎白名单侧供 [SameObject] 空 DOMStringList）③ **worker 面 209F**（WorkerGlobalScope 63＋DWGS 21＋WorkerNavigator 19＋WorkerLocation 14 不在表内——realm 判形＋表扩展＋self 原型链接构深水区；通道族 HostBlock 共享面另评估）④ Document/Window 190F＋HTML.+ 残 307F ⑤ 指针管线 click 默认动作（R5234/Rust 域贵）⑥ popover visibility 面 ~370F（跨流移交）⑦ headingoffset 簇 ~138F ⑧ open-features ~100F ⑨ innertext ~101F ⑩ dir-assorted ~80F；setHTMLUnsafe；fullscreen/audio/video/scroll（最贵）；~12-03 cron 快照核对 materialize（刀群净含刀110~128＋恢复面）→DC-3 对账（≥148,391）。证据：[刀128 收账案卷](evidence/2026-12-03-knife128-proto-slot-freeze-ctor-enum-external-donor.md)（本地不入库）。

**当前状态（2026-12-03 凌晨）**：face **121,991**（读数持 11-29 cron 快照 `fb18de57a`＋刀106 +270＋刀107 +9＋刀108 +26＋刀109 +6＋刀110 +117＋刀111 腿面 +1198＋刀112 腿面 +730＋刀113 腿面 +55＋刀114 腿面 +137＋刀115 腿面 +540＋刀116 腿面 +7＋刀117 腿面 +27＋刀118 腿面 +148＋刀119 腿面 +22＋刀120 腿面 +1708＋刀121 腿面 +3382＋刀122 腿面 +2418＋刀123 腿面 +496＋刀124 腿面 +342＋刀125 腿面 +89＋刀126 腿面 +46＋刀127 腿面 +27；验收线 ≥148,391 余 26,400；口径＝DC-3 只按 `html/` 记账）。**本轮刀127 收口**：exclude 单例供体 own-影蔽转换（assert_inherits 禁 own——navigator 全 cv 数据 prop＋history 属性 ca accessor＋op 真 fn 影蔽原型 route accessor，zz-probe-k127 探针实证；删 own 槽露原型成员＝活读 delegate／常量后备表／op delegate 三形，window 世界门 worker 不扰）＝全量腿对刀126 腿面 **+27**（exclude 1282→1309：History 9F 含 go too-few 红利＋Navigator 18F）mover 1 全正零新负、write/url 逐位恒等零外溢，englib 门 **4524P/5F 失败集基线逐位恒等**（T66/T72 own 键面钉合法更新为转换后余面）＝通道腿面 **83,029P**。**下刀候选**：① **exclude 残 319F 续采**（prototype object 形 97F〔RadioNodeList/SubmitEvent constructor descriptor 等〕＋too-few 37F 逐接口试点＋Location own 反向面 16F〔[LegacyUnforgeable] 须 own〕＋单例供体创建面 window.external/ancestorOrigins 6F＋ownDef-inherit 互斥三件＋余长尾）② **worker 面 222F**（WorkerGlobalScope 63＋DWGS 21＋WorkerNavigator 19＋WorkerLocation 14 不在表内——realm 判形＋表扩展＋self 原型链接构深水区；通道族 HostBlock 共享面另评估）③ Document/Window 190F＋HTML.+ 残 307F ④ 指针管线 click 默认动作（R5234/Rust 域贵）⑤ popover visibility 面 ~370F（跨流移交）⑥ headingoffset 簇 ~138F ⑦ open-features ~100F ⑧ innertext ~101F ⑨ dir-assorted ~80F ⑩ setHTMLUnsafe；fullscreen/audio/video/scroll（最贵）；~12-03 cron 快照核对 materialize（刀群净含刀110~127＋恢复面）→DC-3 对账（≥148,391）。证据：[刀127 收账案卷](evidence/2026-12-02-knife127-singleton-donor-own-shadow.md)（本地不入库）。

**2026-12-03（凌晨）· 刀127 收口＝exclude 单例供体 own-影蔽转换＝exclude 页 1282→1309（+27）·腿面 +27**：码面 3 文件 +131/−3（part18 转换环＋T66/T72 钉更新）。① **定刀**：k126 腿 346F 断言分类——proper type 110＋primary interface 102 同根因＝引擎/先行 part 落在单例实例上的 own 成员影蔽原型 accessor（assert_inherits 禁 own，先验「非 own＋链上可达」后验类型）；zz-probe-k127 两轮探针实证（首轮误读＝runner 二进制未重建伪象，memory 陷阱复证）。② **落码**：part18 新转换环——属性 own accessor 换活读 delegate（捕获 get/set 直呼＋route 品牌三支语义，history.length/state pushState 活语义保持 part04 钉面）；own 数据入 `_k127Backing` 后备表原型换后备读（userAgent 真 UA 保留不落 route 缺省）；op own fn 删位露原型 fn、route stub 才换真 fn delegate（品牌校验保留——裸原型调用 Illegal invocation 不丢失，iter1 探针缺臂实证后补回；req 不收紧 k124 纪律，history.go too-few 由原型真 fn 意外翻绿）；window 世界门（worker navigator WorkerNavigator own 形 readonly-throw 钉面 part61 自洽勿扰）；仅表内成员、可配置 own。③ **钉更新**：T66/T72 navigator own 键面 `userAgent,appName,appVersion` → `doNotTrack,deviceMemory,connection`（转换后余面；T66 原型链/品牌/toString 面不变）——钉原意守原型链接面，own 键面为切片快照读数，本刀同方向合法改面。④ **验证**：englib iter3 4524P/5F 基线集逐位恒等（iter1 7F＝＋t66/t72 预期改面）；定向腿 exclude +27 余页恒；全量腿对刀126 leg 83,002→83,029＝dP=+27/dT=0，mover 1 全正零新负（History 9F 含 too-few 红利＋Navigator 18F——plugins/mimeTypes 翻绿、userActivation/languages 残红＝typed instance 值类型面）、write/url 逐位恒等零外溢、idlharness 四页 5589；wall ~26m；fmt 零 diff；guard PASS（0 发现）；`297f07912`。**通道腿面 83,029P**。证据：[刀127 收账案卷](evidence/2026-12-02-knife127-singleton-donor-own-shadow.md)（本地不入库）。

**2026-12-02（深夜）· 刀126 收口＝exclude 既有形 op 元数据修形＋宿主形链修＝exclude 页 1241→1282（+41）·腿面 +46**：码面 1 文件 +52/−1（part18）。① **op 元数据修形**（kind===0 isHost 臂）：既有形 op fn `name`/`length`（ES2015+ 均 configurable）defineProperty 直改——不包装不收紧 req 零行为差（too-few 行为面 25F 保持挂账另案试点）；stub wrapper 路径保留。② **宿主形链修**（新独立环）：仅错链才动（getPrototypeOf !== pp 才 setPrototypeOf，正链不触碰）——接口对象←→父接口对象、原型←→父原型双形；只动 [[Prototype]] 指针不触成员槽，HostBlock 拦成员挂载对链修不适用。③ **TrackEvent 例外定谳**（iter1 englib 6F＝基线＋m3xii 新红，pin ⑤ `ev.track !== null` false）：part01b 惰性原型替换形（`instanceof globalThis.Event` 守卫＋prototype 槽重指安装 track accessor）被链修预满足守卫→新原型永不安装→track 恒 null；BISECT-TEMP 单接口回退实证后转正 `_k126ChainBlock`＝{TrackEvent}；全仓其余 `.prototype =` 赋值均装载期一次性（part01:10955/part05:8037/part03:11526），part05:20541+ instanceof 为 accessor 品牌判拒非重链守卫。④ **验证**：englib iter2 4524P/5F 基线集逐位恒等；定向腿 exclude +41/worker +5/DocWin·HTML.+ 恒；全量腿对刀125 leg 82,956→83,002＝dP=+46/dT=0，mover 2 全正零新负、write/url 逐位恒等零外溢、idlharness 四页 5516→5562；**产出低于面估注**：面估 +53＋32 按定向环境 F 计，全量环境多断言测试需全断言齐活＋k123 基线全量链断言面远大于定向（857 vs 1241 起点差），+46 为真账；fmt 零 diff；guard PASS（0 发现）；`a9ec54abb`。**通道腿面 83,002P**。证据：[刀126 收账案卷](evidence/2026-12-02-knife126-op-meta-chain-repair.md)（本地不入库）。

**2026-12-02（夜）· 刀125 收口＝exclude 既有形 accessor re-wrap 选择性开放＝供体黑名单 empirical 收敛＝exclude 页 1155→1241（+86）·腿面净 +89**：码面 1 文件 +14/−6（part18）。① **give-back 归因先行**：directed2（刀124 初版 WIP 17:58 面）×刀124 全量腿逐测试 diff＝90F 全 attribute 面（op 零 give-back＝op 臂自洽跳过免费维持）——SVGElement on* 76＋BroadcastChannel 2＋Plugin 4＋MimeTypeArray/PluginArray/Storage/Origin/ShadowRoot 各 1＋MediaError 2＋PopStateEvent 1。② **落码**：re-wrap 臂 `if (isHost) return` → `if (isHost && _k123RewrapBlock[iName]) return`＋黑名单表（empirical：iter1 全开放→englib 6F 恰添 ShadowRoot r366 一件＝唯一供体冲突；iter2 阻断→4524P/5F 基线恒等。两轮收敛替代白名单枚举，供体面真相＝SVGElement on* 引擎实例全挂品牌链）。③ **ownDef-inherit 互斥定谳**（3 测试挂账）：`assert_inherits` 禁 own 属性 vs 只读 accessor 吞构造赋值须 own 槽兜底——两全形＝隐藏槽 accessor（ctor 写内部槽＋原型 getter 品牌内判读），per-member 管道贵暂不入。④ **验证**：englib 门如上（P +1＝pull 吸收 registries 流 `006a59745` 新增 engine 测试，失败集口径不变）；定向腿 exclude +86/worker +3/HTML.+·DocWin 恒（runner 热启 4s＝语料全跳＋构建先行非异常）；全量腿 A/B 对 k123 基线 82,525→82,956（dP=+431/dT=−1＝GONE 探针页 1 测试出账）mover 3 零新负、write/url/innerHTML family 逐位恒等零外溢、idlharness 四页 5084→5516；fmt 零 diff；guard PASS（0 发现）；`a683bee8c`。**通道腿面 82,956P**。证据：[刀125 收账案卷](evidence/2026-12-02-knife125-rewrap-selective.md)（本地不入库）。

**2026-12-02（晚）· 刀124 收口＝exclude 既有 ctor 原型开放宿主形挂载＋引擎构造面 own 槽兜底＝exclude 页 857→1155（+298）·全量腿 dP=+342**：码面 5 文件 +153/−14（上轮 429 断点 WIP 接刀收敛）。① **机制**（part18）：`_k123EnsureProto` 宿主开放臂——gOPD 只认既有引擎 ctor `prototype` **data 槽**（不调 getter；accessor 槽触发宿主构造器原型重初始化禁区不动、prototype 槽本身仍一律不写 v3 禁区）；`_k123HostProto`/`_k123IsStub` 形态标记＋链后修 stub 守卫；宿主形三件＝kind0 op 已有形自洽不重裹（req 收紧破真调用风险）、kind3 常量锁形覆盖（{Writable:false,Enumerable:true,Configurable:false} 接口对象与原型两处值透传差异才动）、accessor re-wrap isHost 早退（wrong-this 重裹以 instanceof 判品牌杀引擎内部供体＝englib 60F 实证）；`_k123HostBlock` 通道族黑名单全世界生效（MessagePort/MessageChannel/MessageEvent/Worker/SharedWorker——宿主原型成员挂载截断 runner↔worker 通道，.any.worker 全页 Timeout tests:0 三向实证：初版无门/world 探测门两种皆挂；微任务排空期不可探测世界，勿改回 world 门）。② **引擎构造面 own 槽兜底**（part05/part01b）：`_zwOwnDef` 助手（赋值未生效〔读回≠v 或读抛〕改 own 数据属性强落实例槽；idlharness readonly 断言在原型对象走不触实例，实例读面与 k123 前逐位一致）×12 面——`_zwSubclassPropSet` 非只读分支、SubmitEvent submitter、FormDataEvent formData、PromiseRejectionEvent promise/reason（**局部值捕获**：赋值被吞后 `this.x` 读回走 route 缺省＝二度写坏，ImageBitmap/PromiseRejectionEvent 两度踩）、ImageData colorSpace/pixelFormat、ImageBitmap width/height（bw/bh 捕获＋close 归零 own 落）、DataTransfer effectAllowed/dropEffect、DataTransferItem kind/type、StorageEvent url、TextTrack kind、MediaError code/message、`_zwSyncListHolder` length own 先立（TextTrackList/CueList readonly length 挂载后增量同步与收缩清理失准）；EventSource [[Call]] 守卫（k123 TrackEvent 同款）；t66 钉面 2→25（23 Navigator IDL 成员 Enumerable:true＋刀99 两 protocol handler）。③ **wc_m1 假回归定谳＋englib 门基线修订**：k124b englib 门红 `wc_m1_ce_clone_initial_attr` → stash WIP 探针定谳 **k123 HEAD 同样红**（clone 臂 ctor stack `_ceUpgradeElIfRegistered ← Proxy._r126FuseMemo` 两态同形）→ 归因 `0b68c48ed`（registries 流刀123 DSR）part04 克隆臂 eager 升级使 c446329b9 旧 pin（`clone[]` 延迟升级时序）过期；刀123 收账「englib 4F {r138,t54,r41,r2979}」记录产自 pull `0b68c48ed` 前中间树（**k112 轮 stale-tree 陷阱二演，已入 memory**）。本轮门基线＝开工 HEAD 实测 4524P/5F（探针在列）；修完 4523P/5F 失败集逐位恒等（探针删后 P−1）。pin 修复归 registries 流，不入本刀。④ **oscpu 权衡定谳**：挂载＝exclude +2（attribute＋proper-type inherit）换 navigator.any.js `assert_false('oscpu' in navigator)` −1＝净 +1 保留（`in` 与 assert_inherits 同走原型链二面不可兼得）；成员级跳过表实现后回退＝腿证据绑定出货版。⑤ **验证**：shim 语法哨绿 11,464,776B（腿面构建 11,464,500B＋276B 纯注释差＝行为零差）；englib 门如上；全量腿 A/B **82,525→82,867P（dP=+342/dT=0）**mover 3、GONE 1 页＝zz-probe-k123.html（k123 探针页 0/1 出账非回归）、write 3382/3408·url 1865/1901·innerHTML 0/0 逐位恒等零外溢、idlharness 四页合计 5084→5427（+343）；fmt 零 diff；guard PASS（0 发现）；`749005e65`。**通道腿面 82,867P**。证据：[刀124 收账案卷](evidence/2026-12-02-knife124-exclude-host-proto.md)（本地不入库）。

**2026-12-02（晨七）· 刀123 收口＝idlharness exclude 界面族成员表＋路由挂载＋B2 身份链接＋TrackEvent [[Call]] 守卫＝exclude 页 466→857（F2P=+391）·全量腿 dP=+496 零负向**：码面 6 文件 +731/−3（part18-exclude-idl.js 新增 45,498 B＝`_k123Idl` 表 82 目标接口＋祖先闭包 13 份 idl 解析（k122 范式，Entry `[name,kind,req,extra]`）＋`_k123IdlParent`＋`_k123IdlCtorLen`（接口对象 length＝ctor minOverloadLength）＋`_k123IdlCtorNew`（ctor 声明分可 new/Illegal 两形）＋`_k123IdlUnsc`（@@unscopables 值对象 null 原型）＋`_k123Adopt` B2 认领表（History/Navigation）＋自包含 IIFE 四臂挂载器 A/E/D/链后修（v4 整体 queueMicrotask 推迟）；bridge.rs 注册＋机制注释（B2 配方、生成器 /tmp/k123-gen.py v1 及认领臂为手写段重跑需保留）；part01b TrackEvent [[Call]] 守卫；part03 ValidityState 两工厂＋part04 played＋part06 seekable 两返回惰性工厂链接）。**上轮 429 中断遗留 WIP 接刀**：三查（/tmp done 标记盘点勿重跑已完成关卡）＋三波动归因——主战果 exclude +386/worker +103 保住，但 **HTML.+ −36/Document-Window −2 回归**＝part18 新建 4 接口对象（ValidityState/TimeRanges/History/Navigation）激活 idlharness `assert_type_is` `type in self` instanceof 强断言（idlharness.js:1104-1113）、引擎 plain-object 真实例 proto 不匹配翻 proper-type（其余 11 接口抽查早有既有接口对象＋实例链接无需处理）；**TrackEvent constructor 翻红**＝throw-金丝雀定谳 part18 ctor 链后修使 existence 测试（k122 因原型链断言提前失败从未走到 [[Call]] 检查）首次推进到 idlharness.js:1540 无 new 调用→part01b 无 call 形守卫→惰性补链被触发换 prototype＝plain 赋值 constructor（**enumerable:true**）污染后续断言。**B2 四件套修复**：①part01b [[Call]] 守卫（call 形 throw TypeError 不触发惰性补链）②part18 认领臂（stub 建成后 `setPrototypeOf(g, proto)`，守卫 `getPrototypeOf===Object.prototype` 防重复认领，仅自建 stub 认领）③惰性工厂链接 ×5（返回前 setPrototypeOf 链 stub 原型）④own 成员全供给（history 8/8、navigation 16/16、ValidityState 11/11、TimeRanges 3/3——stub 原型成员被 own 全影蔽读路径零劫持）。验证：定向腿 exclude **857P/771F**（pre-fix +5 新过零新翻）·HTML.+ 3589P（36 回归全归还超 k122 基线 +1）·Document-Window 108P 与 k122 逐位一致·worker 530P 保 +103；探针页三版迭代（诊断→金丝雀→验证）后删除；全量腿 A/B＝**82,029→82,525P（dP=+496/dT=+1）**dT=探针 BORN 0/1 已删、mover 4 全正零负零 GONE、write/url family 逐位恒等；englib 4523P/4F 失败集基线恒等；fmt 零 diff；pre-commit-guard PASS（0 发现）；`435435282`（rebase 吸收远端后 push `e469646f1`）。坑账 6 条（WIP 接刀先盘点 done 标记／旧探针证据有时效性／新建接口对象前先盘点引擎真实例供给／改善性修复揭开下游潜伏 bug 断言序推演／金丝雀次生失败勿当真／探针 face() helper 笔误）见案卷。**通道腿面 82,525P**。证据：[刀123 收账案卷](evidence/2026-12-02-knife123-idlharness-exclude-face.md)（本地不入库）。

**2026-12-02（晨）· 刀118 收口＝structuredClone worker 世界暴露＝`_zwWorkerInterfaces` 镜像补 10 列（structuredClone/Response/OffscreenCanvas/ImageBitmap/createImageBitmap/String/Number/BigInt/SharedArrayBuffer/crossOriginIsolated）＝structured-clone.any.worker 电池 0/152→148/152、k118 腿 A/B dP=+148/dT=+0 唯一 mover 全预判**（上轮 429 中断遗留 WIP 单文件接刀，本轮三查＋定向两跑＋全量腿收账）。根因＝电池首行 `resolve(self.structuredClone(obj,{transfer}))` 152F 单一 TypeError——part02 `||` 守卫挂 shim 词法主 globalThis，worker 世界 wctx 影子（刀105 判例 own property 判定）须显式镜像；镜像守卫对未定义名天然跳过。验证：语法哨绿 11,260,054B（接轮 concat cmp 逐字节恒等＋autostash 窗后复核）；定向腿二跑 worker 148/152 与 window 148/152 逐 F 恒等（残 4F×2 世界＝MessagePort ×3＋ReadableStream ×1 克隆/转移载体基建，留档不修）。**通道腿面 74,499P**。证据：[刀118 案卷](evidence/2026-12-02-knife118-structured-clone-worker-exposure.md)（本地不入库）。

**2026-12-02（晨二）· 刀119 收口＝createImageBitmap crop/resize 零值同步 RangeError 拒绝＝resolve-in-task 两变体 +22（window 4→18/34、worker 3→11/13）、k119 腿 A/B dP=+22/dT=−1 恰刀面零负**。根因＝spec 步骤 1-2 零值 RangeError 须在 promise 构造处返回先于任务排队；旧校验 R3254-C1 在 `Promise.resolve(source).then()` 内＝首微任务后才拒，reject_sync 探针单微任务窗口判 false。落码 part05.js 单文件（+13/−6）：构造处同步拒绝两臂（sw/sh 零值＋opts.resize 零值，WebIDL 字典 undefined 同缺席语义）＋then 内零值死分支移除（非有限/负值处理原位不动）。验证：定向腿两变体 +22 全预判（残面＝img/svg 源工厂失败 12＋video/Blob/ImageBitmap resolve 解码基建，非本刀面）；englib **4493P/4F** 失败集恒等＝零回归；语料回归面扫描＝仅 resolves-in-task 一页用零值/resize 零分支（grep 实证）。**通道腿面 74,521P**。证据：[刀119 案卷](evidence/2026-12-02-knife119-createimagebitmap-sync-reject.md)（本地不入库）。

**2026-12-02（晨三）· 刀120 诊断轮（零码面）＝html5lib_url url-flavor 族三层根因链探针定谳**：k118 腿失败分布盘点 `html/syntax/parsing/html5lib_url.html?file=*` 家族 578 子测试＝**363F 同消息 `Illegal invocation`**（55 页）＋**38 页 Timeout**（completion 未达）＋~57 真断言差异＋157P——同族逐页 0/9 形态。探针（zz-probe-k120.html v1→v4，用后即删；v1 被套件 skip 门拦＝`source.contains("<iframe")` 字面量门，v2 起字符串拼接 createElement 绕过）复刻 url-flavor 管线（Blob→createObjectURL→iframe.src→onload serializeTree）定谳三层：① **`doc.normalize()` TypeError Illegal invocation**＝serializeTree 首行即崩，363F 单一直接根因（part16 IDL 路由 receiver 身份门拒 iframe 世界 contentDocument 包装器，part16-idl-proto.js 抛点族）② **blob-URL iframe 文档内容空装**＝documentElement/body/head 存在但 body.childNodes=0/innerHTML=''（导航解析装配缺内容面）③ **childNodes 包装器断链**＝同节点 documentElement 直读面可用（proto 主世界形链）而 childNodes[0] 面 getAttribute RangeError 递归自旋＋attributes undefined 非 iterable＋childNen=0（桥包装器注册/缓存分叉）。innerHTML-flavor 同页大多绿（foreign-fragment 49/66）＝主世界链完好，三面全在 iframe 世界文档桥接。修面配方与碰头注记见案卷。证据：[刀120 诊断案卷](evidence/2026-12-02-knife120-html5lib-url-flavor-diagnosis.md)（本地不入库）。

**2026-12-02（晨四）· 刀120 修复收口＝html5lib url-flavor 族文档级深 JSON（429 中断 WIP 接刀＋定向腿三轮迭代）**：码面 4 文件（bridge `parse_html_document_deep_json` html5ever 全文档解析→文档级条目＋callbacks `__zw_parse_html_document_deep`＋part01 data/blob 印章臂按 `_zwDataHtml43` 传 fullDoc＋part05 fullDoc 臂＝DOCTYPE 三元组条目/深树构建/attrs 富化/doc 级 PI swap（nodeType 7 重裁＋剥尾 '?' 只属 Comment 面＋data 首侧剥除）/template contents 搬移（HTML ns 门＋IIFE 捕获）/normalize/doc 级 getter 覆写；回调缺席解析异常全 try 包裹回落既有路径；part03 共享 R123 臂零触碰＝零外溢设计）。定向腿五轮 157→1640→1858→1844（trailing trim 回退轮）→**1865P/36F**。全量腿 A/B＝**dP=+1708/dT=+1323 恰 family 净增**（157/688→1865/2011，170 页恒等），52 movers 全正零负零 GONE/BORN；url 族 363F Illegal invocation 清零＋38 超时页解禁＝满跑形态（tests16 191/191、tests1 110/112、template 111/112、processing-instructions 111/118），url-only 1865/1901＝36 残面全预判归类（foreign-fragment 17F 既有 main-world 面＝k119 同页同值、EOF bogus comment 7F 挂账宿主 tokenizer EOF 信号、scripted 4F 解析期脚本执行贵面挂账、tests_innerHTML_1/tests4/plain-text-unsafe 5F 既有片段解析缺口）。englib 4502P/4F 失败集 {r138,t54,r41,r2979} 与刀112~119 基线逐项恒等零回归＝通道腿面 **76,229P**。三轮教训：PI 判别须重裁 builder 已转面（nodeType 7 重组判别）；data 只剥首侧空白（`<?t d > ?>` 钉 data `d `）；PI 重组面不剥尾 '?'（真数据）；template 搬移只动 HTML ns；k119 腿 0/9 形态＝budget 截断伪象（k111 P 恒判例）。**刀121 诊断（腿等待窗读码，零码面）＝write/write_single 110 页 0/1 TO 根因定谳**：part03 `close()` no-op（33896）不派 iframe 元素 load（对照导航路径 part01:5447 `frame.dispatchEvent(__zwMakeTrustedEvent('load'))`）→runner `iframe.onload` 永不跑→t.done 永不调→页预算杀合成 Timeout；配方＝open/write 记流槽 `_zwWriteStreamAll`＋close() 时 `_zwMakeIframeDoc(stream, fullDoc=true)` 全量重建复用刀120 视图链＋entry.doc 换新＋k3 fallback 臂同款重章＋`_zwFrameEl`（part01 两 dispatch 位各加一行）trusted load；逐字符流半截 token 面由 close 全量重建天然修复；残面＝script-on 12 案嵌套 write Phase B 挂账。证据：[刀120 修复案卷](evidence/2026-12-02-knife120-html5lib-url-flavor-doc-deep-tree.md)·[刀121 诊断案卷](evidence/2026-12-02-knife121-write-flavor-close-noop-diagnosis.md)（本地不入库）。

**2026-12-02（晨五）· 刀121 修复收口＝write/write_single 味道 close() 收口全量重建（上轮诊断同日实施）**：码面 2 文件 +74/−1（part01 两处 dispatch 位 `entry._zwFrameEl` 反查桩＋part03 write 流槽累积/open 清槽/close iframe-context 臂＝`_zwMakeIframeDoc(stream, fullDoc=true)` 复用刀120 视图链＋k3 fallback 同款重章（win 链/URL/SW clientId/CE registry/frame flags）＋44b 流内 script 通道＋`_zwFrameEl` trusted load；detached 文档零触碰全臂 try 包裹）。定向腿 FILTER=html5lib_write（子串命中两味道 110 页一腿全覆盖）4 分钟跑完＝挂死消除，**3382P/22F/4TO**（k120 基线 0/1 合成 TO ×110 零真实结果）；残面全预判＝processing-instructions/tests1 EOF 族（url 同源挂账＝宿主 tokenizer EOF 信号）＋script-on 嵌套 document.write ×8F（Phase B 壁＝close 重建视图冻结后 script 回写落 `_zwWriteStreamAll` 流槽不可见＋递归 write 形态页级 TO）。全量腿 A/B＝**dP=+3382/dT=+3298 恰 write family**（0/110→3382/3408）104 movers 全正零负零 GONE/BORN＝url family 1865/1901 逐位恒等零外溢＝通道腿面 **79,611P**（腿墙钟 77→24 min＝write 页不再烧页预算）。englib 4507P/4F 失败集恒等零回归。**刀122 侦察（腿等待窗）＝k120 腿 F 集中盘点**：idlharness 族 ~4455F（include=HTML.+ 2725/3896＋exclude 1162＋worker 378＋Document/Window 190）＝占全腿非遗视 65% 最大矿脉；与刀113/114 的 interfaces.html（useParser 438 案）非同页，F 形态（own_property 缺失/行为断言/常量表）待探针定谳后按接口聚类切刀序。证据：[刀121 修复案卷](evidence/2026-12-02-knife121-write-flavor-close-rebuild.md)·[刀122 侦察案卷](evidence/2026-12-02-k121-scout-idlharness-vein.md)（本地不入库）。

**2026-12-02（晨六）· 刀122 收口＝idlharness HTML 界面族成员表＋路由挂载＝include=HTML.+ 1171→3589（F2P=2418）·全量腿 dP=+2418/dT=0 零负向**：码面 2 文件 +462（part17-html-idl.js 新增 33,620 B＝`_k122HtmlIdl` 表 75 接口 752 成员（attr 649/op 90/const 13，extra 位 LenientThis/Promise/static/类型化缺省类别）＋父链表＋六臂 IIFE 挂载器；bridge.rs 注册）。迭代三版：v4 修复上轮 429 遗留生成器缺陷（非 mixin 自有成员追加/readonly 正则组号/TYPE_KEYWORDS 伪 op 守卫）定向腿即 +2417 但 englib 暴露 2 个 k117e 钉测回归；探针页定谳根因＝**重裹丢 `__zwK80Route` 标记→R98 set trap 对 CE 元素劫持→委托回环落 own 槽零 attributeChanged**；v5 传播/打标修复（钉测 ok）＋删 k122-C 手工 draggable 段（表已含，dropzone 不在语料 idl）；终轮 dT=-2 病灶＝variadic `assign((Element or Text)... nodes)` 带名形被 endswith('...') 漏判 req=1→零实参 cleanup 抛 TypeError→shim testharness 清理队列滞死→页 Timeout，v6 `'...' in a'` 修复后 dT=0 且恰多 +1（`.length===0` op length 面）。验证链：语法哨绿→release 重建（strings 嵌入面预检）→englib 4508P/4F 失败集＝基线恒等→定向腿 3588/308 保住→全量腿 A/B mover 唯一零负向＝write/url family 逐位恒等→fmt 零 diff（本人文件）→pre-commit-guard PASS→`c1ee7bea5`。残面与坑账（runner FILTER 是位置参数／--json 双层 list／失败集须 `^test .+ FAILED` grep／兄弟仓 ZeroWeb 并流构建 ps 归属核对）见案卷。**通道腿面 82,029P**。证据：[刀122 收账案卷](evidence/2026-12-02-knife122-idlharness-html-idl-face.md)（本地不入库）。

**2026-12-02（凌晨二续）· 刀117 收口＝Popover hint 簇语义三件套（spec 双列表栈模型＋light dismiss 两腿化＋裸 popover 属性空值 default Auto；上轮 429 中断遗留 WIP 四文件接刀，本轮三查＋验证收账）**：`k116 74,327P/81,691T → k117 腿 74,351P/81,689T raw＝dP=+24/dT=−2，mover 13 全 popovers 域全正 negative=0`——GONE 探针 −3（k116 遗留 zz-k116-probe 已删）＋**内容 +27**＝types-with-hints 2→7/7 满仓、stacking 0/6→4/6（+4）、hint-hierarchy 1→4/5、light-dismiss-hint 4→7/10、open-in-beforetoggle 1→4/5、disabled-button 0→3/3 满仓、command-edge-cases 4→6/11、input-text 0→1/1 满仓、invoker-reset 0→1/1、anchor-nesting 0→1/1、basic 65→66（裸属性空值 Auto 化侧胜）；dT=−2 全解释（GONE −3＋invoking +1 页预算伪象 P 恒 1400＝k111 判例）。落码（上轮已落本轮核验零新增）：part01 spec 双列表栈模型——`_zwPvMode` opened-in-popover-mode 册＋`_zwPvHintStackParent`＋`_zwPvHiding`＋`_zwPopoverLdDown` 四册＋`_zwPvStackList`/`_zwPvTopmostAncestor`/`_zwPvHideStackUntil`（含追加隐藏相）/`_zwPvCleanupMode`/`_zwPvLdEndpoint` 五 helper，showPopover combinedPopovers 祖先＋hint 降级（ancestor mode=hint 且 eff=auto→hint，opened mode 与内容属性解耦）＋Hint 栈 walk 恒跑/Auto 栈仅 eff=auto（Hint 先于 Auto），hidePopover fireEvents 第 4 参＋栈 walk 前置＋双 re-validity＋mode 出册尾步；light dismiss 两腿化（down 记 endpoint 槽 non-primary 不记、up sameTarget 判定后 hide-until、endpointIsHint→Auto 栈以 hint stack parent 收口；pass 前置于 dialog 枚举早退＝无 dialog 页 light dismiss 死路修复；remove-target/contextmenu 钉面保持）；`_zwReadPopover` 空串→auto（spec enumerated 空 value default）；part04 属性移除静默隐两处 mode 出册＋part06 pointer down/up 透传 button＋part09.rs r3071 期望 ''→auto。验证：语法哨绿 **11,244,393B**；englib **4491P/4F** 失败集与刀112~116 基线恒等＝零回归；popovers 定向腿 78 页修复前 3316P→修复后 3317P。残面 4F＝hint-hierarchy weirdness5 声明式 invoker clickOn 降级案＋light-dismiss-hint mixed ×3（全 clickOn 指针管线贵面）。**跨流移交清单（dom 流账）不变**。**skip 面 37F 不变**（scroll 16/audio 8/fullscreen 7/video 6）。证据：[刀117 案卷](evidence/2026-12-02-knife117-popover-hint-stack-model.md)（本地不入库）。

**2026-12-02（凌晨二）· 跨流事故修复＝css 流 `034a5e2e2`（k215）旧工作树快照回写退版 8 文件恢复（恢复提交 `41e699962`，含本轮补恢复的本 master k116 收账段）**：① **事故**＝pull --rebase（--autostash）并入 css 流 k221 后码面核对发现 popover-active-document 0/1 回退（k116 是 1/1）；追因＝css 流 k215 提交基于 01:10 前旧快照，误删兄弟流内容：part16-interface-proto.js −42 行（**刀116 Popover 三方法 M-world windowless 块**＝回退直接根因）＋part03.js −113/part05.js −19/part09.rs −83（刀113~115 与 dom 流 s10k139 共享段）＋四文档删除（dom 流 s10k139 刀119 案卷 78 行／learning wpt-ab-profile-mismatch 21 行／dom master.md 收账段 −2 行／**本 master k116 状态段与收账块回退到刀115 era face 113,279**——后者在首轮恢复清单遗漏，收账本轮补恢复）。② **修复**＝从 ba43c1302（刀116 收账树）checkout 恢复 4 码＋3 文档、本 master 从 322eacb56 恢复；k215 全部 layout-engine/table.rs 合法新增不动；恢复先于刀117 码面提交分账（`41e699962` restore → `afeec3c1a` fix）。③ **验证**＝englib 4490P（回退树）→**4491P/4F**（+1P＝回退丢失钉测归位）失败集恒等；popovers 定向腿 active-document 归位 1/1；全量腿 A/B active-document 双侧恒＝恢复面零扰（回退从未物化进任何腿/快照，face 账不需调整）。④ **碰头记账**：css 流后续轮须 pull --rebase 同步本修复；根因模式（旧工作树快照全树覆盖共享面）＝run-rules 第 16 条禁区实例，飞书已通知。证据：[刀117 案卷 §〇](evidence/2026-12-02-knife117-popover-hint-stack-model.md)（本地不入库）＋`git show 034a5e2e2 --stat`。




**2026-12-02（凌晨）· 刀116＝Popover API M-world 原型臂＋matches(':popover-open') plain 臂（上轮 429 中断遗留 WIP 两文件接刀，码面零新增＝纯验证收账轮）＝popover-active-document 0/1→1/1、k116 腿内容 dP=+7/dT=+0 零负 mover**：① **研判**（承刀115 交接候选②）＝语料 `html/semantics/popovers/popover-active-document.html` 单测两断言：`document.implementation.createHTMLDocument()` 产物 M-world 元素 `showPopover()` 须 InvalidStateError（基线 undefined→TypeError）——R3071 三方法挂 part04 trap `(key,sel,handle)` 身份、shim 无通用 MEl→trap 桥（`__zwIsMEl` 消费面仅 adoptNode/serialize/in517w 局部臂）；`matches(':popover-open')` 须 false（基线 plain 臂 `__zw_selector_valid` 表外拒臂误抛 SyntaxError）。路 (a) 外文档臂 accessor vs 路 (b) MEl 状态机大刀——取 (a)，live M-world 不伪装支持。② **落码**（上轮 WIP 本轮核验，+50 行纯 .js）＝同状态段两件：part16 三方法 HTMLElement.prototype accessor（isLive 同刀115 predicate、wrong-global `globalThis.DOMException ||` 前缀＝k104/k110 家族同防、enumerable:false house 惯例、FIXME(M-world) 留桥）；part03 matches 前置特判。③ **验证**＝语法哨绿 11,224,536B 且与发射前 concat **cmp 逐字节恒等**（`git pull --rebase --autostash` 前后双核＝运行二进制嵌入面与工作树一致性）；定向腿 popover-active-document **1/1**；idlharness 四腿 A/B **+6P 双 mover 全正**（HTML.+ 1166→1171、(Document|Window) 107→108）；宽滤径 popover 80 页 **3293P/3789T**（残面 57 页 496F 皆既有簇：basic 184 visibility／all-elements 110／top-layer 族 46／hint 簇 15／light-dismiss-ordering／focus 族）；上轮遗留探针页 zz-k116-probe.html 全量腿中 **3/3 全绿**（createHTMLDocument 世界拓扑＋DOMParser getElementById ownerDocument 缺省回主文档诊断面＝k114 namespaceURI 缺省同形 isLive 判真，非本刀面入档不修）后**删除**；engine lib（test-guard --compile-first，-p zero-engine --lib --release）**4487P/4F** 失败集与刀112~115 基线恒等＝零回归（4485→4487 +2P＝并行流入树记账）。④ **k116 全量腿 A/B**（12-01 23:25:26 发射→12-02 01:00:29 完跑 wall 1h35m03s，test-guard 13,200s 帽，runner 二进制 23:18 构建＝同字节 concat）：`74,317→74,327P（+10 raw，dT=+2 raw）`pages old 1224/new 1225（+probe）——内容 **+7**（本体 +1＋idlharness +6）＋探针 NEW +3（收账前已删不入 face）＝**mover 全正 negative=0**；dT=+2＝探针 +3−invoking −1（1400/1402→1400/1401＝页预算伪象非 Pass 2→1 合成 Timeout 形、P 恒 1400，k111 同页判例在案）。通道腿面 **74,324P**（raw 74,327−探针 3）。⑤ **过程坑入档**＝崩溃接轮三查（WIP diff 完整性→语法哨重跑→concat cmp 逐字节核；autostash 窗后再核）＋探针页遗留污染全量腿（会话中断窗「用后即删」纪律失效——收账时 NEW 页必查 `zz-` 前缀并从 face 剔除）。⑥ **下刀交接**＝候选① hint 簇语义刀（栈规则三族实测入档）＋候选② popover visibility 面 ~370F **跨流移交渲染流**（UA sheet display:none-when-closed＋`:popover-open` CSS 门＝style-system s372 defer 注记 lib.rs:2604＋selector 引擎 Free 域拒臂，碰头纪律先记后动）。证据：[刀116 案卷](evidence/2026-12-02-knife116-popover-active-document.md)（本地不入库）。

**2026-12-01（深夜续）· 刀115＝GlobalEventHandlers on* 原型放置面（三原型 accessor）＋window/Document 补缺 13/15 名＋body/frameset windowless 语义＝event-handler-all-global-events 108F→0F 满仓＋windowless-body 224F→0F 满仓、k115 腿 A/B dP=+540/dT=+0 零负 mover**：① **研判**＝刀114 下刀候选③接刀（k114 桥链是 windowless-body 前置＝DOMParser createElement('body') 走快照世界）；四失败面＝all-global-events 108F（placement 四位置 own 断言 window/HTMLElement.prototype/SVGElement.prototype/Document.prototype＋`name in Element.prototype` 反断言＋default-null 四实例读 null，基线 75 placement＋21 default-null＋6 compiled＋4 exec＋2 other）、windowless-body 224F（DOMParser 文档 body/frameset 24 shadowed 名 Return null/Ignore setting＋70 notShadowed 名元素存储面）、body/frameset/window 六页残 23+23+21+6+6F（pagereveal/pageswap＝WindowEventHandlers 第 17/18 成员，R107/M2-P2 旧表与 window 级定义均缺）、s288 冲突（`_ZW_NON_ELEMENT_ON` 含 loadstart/progress 与现行 GEH mixin 语料冲突）。② **落码**（part01 两处＋part03 一处＋part04 一处＋part06 三处＋part16 一块 +133 行，纯 .js）＝同状态段①-⑤。③ **回归战役三轮**：首轮 forEach 下标伪名（既有 `.forEach(_defineWinOnHandler)` 把数组下标当第 2 参、propOverride=真值下标落 `on1`/`on2` 伪名，只有下标 0 存活、window 全族 handler 注册报废——探针 gOPN(/^on/) 仅 8 个定位；修复＝两 helper 第 2 参 string-only 类型门）；二轮 r107 Rust 钉红（`_zwDefBodyOn` 无 own 防护把 part03 R107 六名 enumerable data prop 换非枚举 accessor→for-in 恒 miss；首修 skip 防护又把 windowless-body 打回 12F＝M-world windowless body 六名落回 data prop set 不忽略失效——终修＝**去防护＋enumerable:true 就地升级**，Rust 枚举钉＋WPT windowless 语义双绿）；三轮 webkit 残 8F 双键错位（基线既有 4 compiled＋4 exec，顺手收口＝内容属性名小写 IDL 形与注册键 camelCase 两套键域，attr 派生＋R134 重编译双换算）。④ **验证**＝语法哨绿 11,201,655B；定向腿 all-global **375/375 满仓**＋windowless **236/236 满仓**＋`event-handler-` 全滤径 30 页 1432 subs **72F→44F**（残 44F 与基线逐页同名恒等＝lexical-scopes 5/non-content-idl 6/onmove 2/processing 5/removal 1/sourcetext 5/spec-example 9/ordering 3/synthetic-error 族 7 等）；idlharness 四腿 P2F=0（include=HTML.+ F2P +105）；interfaces.html 438/438 持平；historical 五页恒等；engine lib **4485P/4F** 失败集与刀112/113/114 基线恒等＝零回归；M-world 探针（innerHTML firstChild 产物）赋值→派发/读回/attr 编译/addEventListener 四面绿＝part16 accessor 不破坏 M-world 链。⑤ **k115 全量腿 A/B**（21:30:57 发射→23:04:40 完跑 wall 1h33m43s，test-guard 13,200s 帽）：`73,777→74,317P（+540，dT=+0）`pages 1224 恒 new/gone=0，mover 12 页全正零负零 T-mover＝family 九页 +433（windowless +224/all-global +108/body-window +23/frameset-window +23/body-alt +21/frameset-alt +21/window +6/window-frameset +6/onresize +1）＋idlharness +105＋focus-01/02 侧胜 +2（window onfocus/onblur placement 补缺波及）＝sum 540 精确闭合；首轮 A/B 报告 dP=0 系生成脚本 `sed 's/k113/k114/g; s/k114-full-leg/k115-full-leg/g'` 链式改名双塌缩自比较（k104 同族坑复发），硬编码两路径重跑定谳。通道腿面 **74,317P**。⑥ **机制沉淀候 learnings**＝同状态段三定律。⑦ **下刀交接**＝候选② popover-active-document 0/1 研判完成（R3071 trap 身份无 MEl→trap 桥；路 (a) 外文档臂 InvalidStateError accessor vs 路 (b) MEl 适配器大刀——建议 (a)）。证据：[刀115 案卷](evidence/2026-12-01-knife115-event-handler-proto-placement.md)（本地不入库）。

**2026-12-01（晚续）· 刀114＝快照元素接口链嫁接＝per-interface bridge＋数据槽遮蔽＋namespaceURI slot 缺省（part02 七处＋part03 两处＋part06 三处，纯 .js）＝interfaces.html useParser 137F 全翻、k114 腿 A/B dP=+137/dT=+0 恰一 mover 满仓**：① **研判**＝刀113 下刀候选①切片2 接刀；interfaces.html useParser 变体 137F 五断言（assert_class_string＋instanceof window[i]/HTMLElement/Element/Node）全灭＝快照产物 `_zwParseEl` 薄包装 proto 恒旧、toString 落 `[object Object]`；嫁接域只覆盖快照世界五构造点（s244 form owner／`_zwWrapQ`×2／doc querySelector/All），wrapper 世界 R158/R164 构造点零波及；识别印章 `__zwIsParseEl` 挂 bridge、part06 adoptNode t8q 三处＋part03 R158/R164 缓存两处 `instanceof _zwParseEl` 判据补旁路。② **落码**：bridge `Object.create(globalThis[tif].prototype)`＋`_zwParseEl.prototype` 自有成员全量复制＋toStringTag＋数据槽遮蔽（链上 part16 readonly accessor 使快照平赋值静默 no-op，undefined 初值保旧读形）＋namespaceURI slot-backed（无印章默认 HTML ns）＋接口名三级链与刀113 同源。③ **回归战役**：首轮 englib 9F（基线 4F＋新 5F）——XML 四钉（k114/k116）＝R186 根印章 `root.namespaceURI=ns` 平赋值撞 accessor 静默 no-op（探针定谳 ns:undefined）→数据槽遮蔽全翻；DOMPurify r3019＝`instanceof Element` 翻真走 `_checkValidNamespace`（fixtures/dompurify.js:961）、`ALLOWED_NAMESPACES[undefined]` 假致根 body 恒 `_forceRemove`（removed="BODY,IFRAME"）→namespaceURI HTML ns 缺省翻绿；终态 **4485P/4F** 失败集与基线恒等＝零回归。④ **验证**＝语法哨绿 11,181,933B；定向腿 **438/438 满仓 rc=0**；k114 全量腿 A/B（19:04 发射 wall 1h34m46s）：`73,640→73,777P（+137，dT=+0）`pages 1224 恒 new/gone=0 negative=0，mover 恰 1 页全正＝刀面全量独占零外溢定谳。通道腿面 **73,777P**。⑤ **机制沉淀候 learnings**＝薄包装原型链嫁接三定律（同状态段）。证据：[刀114 案卷](evidence/2026-12-01-knife114-parseel-iface-chain.md)（本地不入库）。

**2026-12-01（晚）· 刀110＝popover light-dismiss＋togglePopover 全步序＋DOMException globalThis 身份落库＝popover 簇 +117P 收口、k110 腿 A/B dP=+131/dT=+29（刀净 +117＋环境侧 +14 已隔离归因）**：① **研判**＝刀109 定向残 imperative-invokers 5F 全级联于 light-dismiss 缺失（R3071 时代 defer）；HTML spec popover.html（12-01 拉取）show popover 算法全步序精读：reentrancy 守卫（showing/hiding 计数→InvalidStateError）＋check validity（无属性→**NotSupportedError** 非 R3071 旧形；断连→InvalidStateError；显隐态不匹配→**布尔 false 静默 return**）＋beforetoggle 后/hide-stack-until 后双 re-validity（事件处理器内断连/摘属性→重抛）＋auto 型 topmost popover ancestor（showing auto 列表 inclusive flat-tree 祖先×source 双索引取 max 含自）→其后反序 hide（fireEvents=true 吞错）＝`_zwHidePopover` 对 hidden 已静默 no-op（R5233）故 cleanup 面零雷；togglePopover 五臂（force 直读、终态布尔返回、no-op 臂仍走 validity 抛面）；DOMException **wrong-global 家族**（刀104 btoa 同族）＝shim 闭包裸名落 polyfill、native 叠加下 `e.constructor === self.DOMException` 恒 false——popover 全系 11 抛点（part01 九＋part04 两）改 `globalThis.DOMException || DOMException` 前缀后身份案逐案翻绿。② **落码五件**（part01 两处＋part04 一处＋part09.rs 期望，见状态段）③ **验证**＝语法哨绿＋定向五腿（imperative-invokers 10/10 满仓 +5、togglePopover 3/3 满仓 +3、hide-other +1、basic +4 身份族、open-in-beforetoggle +1 hiding-count 案）＋宽滤径 85 页 A/B `1320→1437P（+117）` 零负 mover＋command 通道抽查零扰动＋engine lib 4472P/4F 失败集恒等。④ **k110 全量腿 A/B**（09:12 发射 wall 1h34m40s）：`71,526→71,657P（+131，dT=+29）`pages 1224 恒 new/gone=0；mover 10 页分解＝刀面 +117 全预判＋**环境侧 +14 归因闭环（本轮方法论新增：stash 旧 shim 单页隔离对照）**——idlharness excl +9 与键盘页 +5P/+29T 经旧 shim 复跑逐字复现（excl 页断言级 diff 恰同 9 翻转）定谳非刀面；根因＝`wpt-data/resources/WebIDLParser.js` 脱落-恢复（fetch_raw `-s` 语义 10:52 缺档实证、08:53 后 wpt-data 唯一变动文件），k109 腿基线被缺档压低（EI/CS 接口对象断言 24 案尽墨→457）、恢复后 466；键盘页 TO 翻完跑属环境/负载侧（零 popover 涉及）。face 只计 +117。⑤ 过程坑入档：runner 滤径不匹配 query 串（`exclude=` 零匹配）→三变体须 `idlharness` 滤径整跑；make FILTER 含括号须内嵌引号透传（make→shell 层炸 SyntaxError）；裸跑 runner 无 `--json` 出文本行（`Fail <path> :: <name>`）须剥 `:: ` 前缀按尾段对断言名；`find wpt-data -newermt` 对环境侧翻面定因是关键工具。⑥ 飞书已通知（收口记账＋+14 环境侧归因＋下刀定谳）。证据：[刀110 案卷](evidence/2026-12-01-knife110-popover-light-dismiss.md)（本地不入库）。

**2026-12-01（深夜）· 刀111＝popoverTargetElement/Action 反射 spec 全形＋声明式激活 handle 域双形态落库＝invoking-attribute +1196P 收口、k111 腿 A/B dP=+1198/dT=+0 全预判命中**：① **研判**＝刀110 下刀候选①接刀；k110 腿失败面五族精确计数（x700/x300/x100/x96/x2）×机制逐一对账——x700＝IDL-target setter 旧 lenient 形 store-only 不写属性（语料钉 getAttribute === ''）；x300＝popoverTargetAction getter 无 handle 分支（createElement invoker sel 通道恒空 → 恒 'toggle'）；x100＝setter null/undefined 归一 'toggle'（语料钉 verbatim）；x96＝`_zwPopoverTargetActivate` 全链 sel-only（runtime 元素激活整体 no-op，attr-target×toggle 态行动作×12 supported×2 popover）；x2＝指针管线（不动）；HTML live spec common-dom-interfaces §2.6.1「Reflecting content attributes in IDL attributes」T? 反射全文定谳＝**显式 attr-element 弱引用 store＋setter 写空串**＋getter 连通门（目标须 invoker shadow-including 祖先链后代）＋attribute change steps 清 store；本地钉面 popovertarget-reflection.html 0/1 与活 spec 逐条吻合＝双向印证；hint 页 0/700 独立刀。② **落码六件**（part04 四处＋part01 两处，纯 .js）：getter 连通门（目标链 Map 集合×invoker 链上行跨 shadow host）、setter spec 步序形、action getter handle 分支、action setter verbatim 双值区分、setAttribute/removeAttribute 汇流钩（R5009 片 e ARIA 同款）、`_zwPopoverTargetActivate` 双形态（反解＋handle 链上行＋handle attr 读＋k109 source proxy 适配）。③ **验证**＝语法哨绿 11,088,264B；定向腿 invoking 主页 204→1300（undefined 归并残 x100 即修）→**1400/1402**；宽滤径 popover A/B 85 页 `1437→2635P（+1198）` 零负 mover；engine lib **4472P/4F** 失败集与刀110 收口态逐项恒等（r3072/r3073 旧钉面 walk-through 全兼容，零 .rs 改）。④ **k111 全量腿 A/B**（11:55 发射 wall 1h34m40s 与 k110 持平）：`71,657→72,855P（+1198，dT=+0）`pages 1224 恒 new/gone=0，mover 3 页全正（invoking +1196、reflection +1 满仓、basic +1 侧胜）。⑤ 过程坑入档：定向首跑 1401 伪象＝页级时间预算耗尽（1400 全序列测试 ~4× 工作量、内联对排队未跑记合成 Timeout）——面包屑探针隔离复刻干净失败不挂定谳时序伪象非挂死，宽跑同页 1402 完跑；runner 滤径跑忘 `--json` 复发（上轮同坑）。⑥ 飞书已通知（收口记账＋下刀定谳）。证据：[刀111 案卷](evidence/2026-12-01-knife111-popover-invoking-attribute.md)（本地不入库）。

**2026-12-01（傍晚）· 刀113＝interfaces.html toStringTag 系统面切片1＝PCEN 未知 tag 回落 HTMLUnknownElement＋HTMLMarqueeElement/bgsound/rb/rtc 表行＋HTMLTrackElement 链重接＋canvas own toStringTag（part03 六处＋part05 一处，纯 .js）＝interfaces 257→301/438（+44）、k113 腿 A/B dP=+55/dT=+0 零负 mover**：① **研判**＝刀112 下刀候选②接刀；interfaces.html 181F 探针多轮定谳四机制——useParser 137F（parser 产物 `_zwParseEl` 薄包装类无 tag 合成/instanceof 全链灭，切片2 独立大刀）、createElement/useNS 未知 tag 回落 41F（合成臂旧形 `_tagIf||'HTMLElement'` 对表外名应落 Unknown，spec 元素接口表外→Unknown、potentially-custom-element 才 HTMLElement）、canvas createElement 1F（part06 canvas 臂分岔 standalone 工厂，proxy 合成臂不可达）、marquee 2F；track 2F＝prototype 链断独立面顺手修复；P2F 风险仅 rb/rtc/basefont（词表期望 HTMLElement，PCEN 收紧后须表行显式钉）。② **落码七件**（见状态段①-⑦）：合成臂三态全形＋PCEN 桥＋三表行改/钉＋track 链重接＋canvas own toStringTag；raw tag 三级取值链解决 `_realTag` 恒大写抹平 'foo-bar'/'foo-BAR' PCEN 分叉（useNS 面期望分叉钉面）。③ **验证**＝语法哨绿 11,169,480B；探针 v7 12/12；定向腿 **301/438（F2P=44，P2F=0）**残 137F 全 useParser；engine lib **4484P/4F** 失败集与刀112 基线恒等＝零回归（+1 对账时点差如实记）。④ **k113 全量腿 A/B**（16:34 发射 wall 1h34m42s 与刀群持平）：`+55/+0`、pages 1224 恒、new/gone=0、mover 2 页全正（interfaces +44 本体＋idlharness +11 侧胜）＝零副作用定谳。通道腿面 **73,640P**。⑤ **排查插曲沉 learnings**＝stale 二进制双伪象（`-p zero-engine` 不重建 zero-wpt-runner 消费方，旧码存活＋新码沉默拼出假象；`strings` 预检嵌入新鲜度入流程）。证据：[刀113 案卷](evidence/2026-12-01-knife113-interfaces-tostringtag.md)（本地不入库）。

**2026-12-01（深夜续）· 刀112＝popover 属性 hint 关键字识别＝invoking-attribute-hint 0/700→700/700 满仓、k112 腿 A/B dP=+730/dT=+0**：① **研判**＝刀111 下刀候选①接刀，回归面核清在前：`_zwReadPopover`（part01.js:863）旧映射 absent→null／'auto'→'auto'／else→'manual'，'hint' 吞进 manual——hint 页首断言 `popover.popover==='hint'` 读 'manual' 连锁翻红 700 生成测试（与主页共用 `runPopoverInvokerTests(["hint"])` 断言同构）；**无存量 hint→manual IDL 钉面**（basic 页 line 89 钉 'invalid'→'manual' 不变、line 95-96 仅钉 setter verbatim、line 175 validTypes 钦定 hint 合法）；`_zwReadPopover` 全部 10 调用方（part01×6/part04×3/part06×1）只做 null 检查或 `==='auto'` 等值＝'hint' 流转与 'manual' 全同；`_zwShowPopover` 的 `==='auto'` 门天然排除 hint 于 light-dismiss 栈外；spec 出处 html/popover.html#the-popover-attribute（missing→no popover／invalid default→manual／auto·hint·manual 三关键字 ci）。② **落码一件**（part01.js，+6/-3 行）：末行三态映射 `=== 'auto' ? 'auto' : === 'hint' ? 'hint' : 'manual'`＋函数头注释补锚点。③ **验证**＝语法哨绿（拼接 11,139,734B，发现刀111 案卷 11,088,264B 系旧统计口径、非代码范围差异，改记双口径）；release 构建绿 1m23s；定向腿 hint 滤径 5 页 711/742＝目标页 700/700 满仓＋残 4 页零扰动；宽滤径 popover A/B 85 页 `2635→3335P（+700）` 唯一 mover 零负；engine lib **4483P/4F 三连跑恒等**（同树×2＋stash 隔离 HEAD×1）＝零回归，失败集相对刀111 记录漂移定谳非本刀（k117e 修 wc_m1 +11P、k200 破 t54——刀111 englib 日志产自 pull k117e/k200 前中间树）。④ **k112 全量腿 A/B**（14:01 发射 wall 1h34m47s 与 k111 持平）：`72,855→73,585P（+730，dT=+0）` pages 1224 恒 new/gone=0，mover 2 页全正（invoking-attribute-hint +700 满仓、idlharness `include=HTML+` +30＝1020→1050 侧胜）。⑤ 新卡点入账：**t54 零回退钉 vs k200 width 白名单冲突**（style-system 域，solo 确定性复现）。证据：[刀112 案卷](evidence/2026-12-01-knife112-popover-hint-keyword.md)（本地不入库）。

**2026-12-01（午后）· 刀108＝R114 跨 shadow AT_TARGET 站语义＋ToggleEvent/InterestEvent IDL 形收口＝T2 撤案面兑现、k108 腿 A/B dP=+26（内容件 +32＋噪声带 −8/+2）**：① **研判**＝刀107 T2 撤案面＋刀106 IDL 复用面；DOM spec §2.9 原文精读定谳四案（path 构造 Otherwise 臂 host 站 sat=host；bubble 相位逐站门＝`adjStation` 标记等价；capture 相位无 bubbles 门；clearTargets 不含 source——HTML spec getter retarget 推导与 corpus T2 after-null 冲突，corpus 为权威→manual×跨 shadow 清 null）；探针定谳物化声明式 shadow 走 sel 分支（无 root 站无 retarget）；toggleevent-interface 19F＋interestevent-interface 10F＝`_defineEventSubclass` 完美复用面；研判剔除候选四（headingoffset/:dir 案→渲染流、disabled-events→指针管线、on* 原型挂载/toStringTag→独立刀）。② **落码两件**（part03 五处＋part05 四处）：件 A＝sel 分支逐站 shadow-host 检测＋`_r114SelCrossed` 旗＋bubble 逐站门＋forward/虚站门显式 bubbles 前缀＋finally 清源（readonly 形写 backing）；件 B＝requireType 第 4 参＋ToggleEvent readonly/converter＋CommandEvent 补参＋InterestEvent 注册。③ **过程坑**＝sel 补码后探针零变化→`grep -c _r114SelCrossed` 二进制＝0 定谳构建早于编辑（include_str 静态嵌入），重建后即生效；探针自身期望误写（target 站无 listener 入期望）删除、语料为权威；runner cwd 必须仓根。④ **验证**＝语法哨绿 11,020,128B；定向腿五滤径 +33P 零回归（719P/37F——37F 全 skip 面恒等；39/39；10/10；popover-toggle-source 与 event-dispatch-shadow 恒等）；engine lib 4450P/4F——失败集漂移（xpath 出集/window_dialog 入集）stash 逐测 probe 定谳 dom 流所致、相对 HEAD 恒等；全量腿 A/B（wall ~1h40m）`71,494→71,520P（+26，dT=+6）`——内容件 +32＋页序耦合噪声带（open-features −8 双页、about-blank/DOMParser +2，stash 旧 shim 同滤径对照恒等实证非刀面）。⑤ fmt 零 diff、pre-commit-guard 委派 PASS。通道腿面 **71,520P**。证据：[刀108 案卷](evidence/2026-12-01-knife108-retarget-stations-eventidl.md)（本地不入库）。
**2026-12-01（午后二）· 刀109＝popovertarget 激活 source 通道＋showPopover/togglePopover options.source 落库＝popover 簇 +6P 收口、k109 腿 A/B dP=+6/dT=+0 全预判命中**：① **研判**＝从刀108 下刀候选③接刀（k107 遗留 popover-toggle-source 5F 恒等）；语料全读＋runner 失败序列逐案推演定谳 5F 全级联于两根因：showPopover(options) 的 ShowPopoverOptions.source 未接（part04 绑定零参透传）＋popovertarget 按钮激活不写 invoker source store（刀107 只接通 command 按钮通道）——t3/t7「newState got closed」＝残留态级联（前测 FAIL 中断 popover 留 open，方向翻转）非独立根因；WebIDL 形修正＝ShowPopoverOptions.source 为 **non-nullable Element**（null 转换抛 TypeError「Failed to read the 'source' property from 'ShowPopoverOptions'」，首版 `!= null` 放行为误判、宽滤径 imperative-invokers null 案暴露即修）。② **落码四件**（part01 两处＋part04 两处）：`_zwShowPopover` 第 4 参 explicitSource（非 null 优先、store 仍 take 防泄漏）；R3072 popovertarget 激活写 store（key＝popover proxy canonical `_elKey` 形、source＝retarget helper、catch 兜底清）；showPopover/togglePopover options 绑定（dict.source 校验＋boolean 直通 force FIXME）。③ **验证**＝shim 语法哨绿 11,042,452B（32 part include_str 顺序拼接）；release 构建 47.67s/39.42s/39.05s 三轮绿；定向腿 popover-toggle-source **7/7 满仓**（k108 基线 2P/5F +5）＋imperative-invokers **4P/6F→5P/5F**（+1 null 案）；宽滤径 popover A/B（87 页 vs k108 全腿同页集）mover 恰两页全刀面、85 页逐测试恒等零回归（gone 两页＝query 变体滤径收录差异非回归）；engine lib **4460P/4F** 失败集 {window_dialog_r2979, event_proto_r138, treewalker_r41, wc_m1} 与刀108 收口态逐项恒等（+6T＝dom 流入树新测试记账）＝零回归；cargo fmt 零 diff（纯 .js）。④ **k109 全量腿 A/B**（07:19Z 发射 wall 1h34m）：`k108 71,520P/81,660T → 71,526P/81,660T（dP=+6，dT=+0）`mover 恰两页全预判命中、pages 1224 恒、new/gone=0、零负 mover＝k108 噪声带页全恒等＝零副作用定谳。通道腿面 **71,526P**。**过程坑入档**：裸 `grep -c` 对 release 二进制串零输出（binary 检测静默）须 `grep -a`／`strings` 核符号；shim 语法哨拼接必须按 js_dom_bridge.rs include_str 真实顺序（part01→part01b→part02→…→part16-interface-proto 共 32），glob 字母序拼接出假语法错。⑤ 飞书已通知（收口记账＋下刀定谳）。证据：[刀109 案卷](evidence/2026-12-01-knife109-popover-invoker-source.md)（本地不入库）。
**2026-12-01（凌晨四时）· 刀107＝invoker source retargeting＋popover ToggleEvent source＋step-up/step-down＋IDL store 兜底落库（`b525df262`）＝retargeting 簇 +8P 收口、k107 腿 A/B dP=+9/dT=+0 零负移**：① **研判**＝k106 定向 47F 中 retargeting 簇 6F＋input-number 4F；四页语料全读＋DOM Standard §2.9 拉取：T2 两案断言 bubbles:false composed 事件祖先站 bubble listener fire＝需跨 shadow AT_TARGET 派发语义撤案；event-dispatch-shadow 工厂树 invokee 无 id→commandfor attr 写 ''→激活链 `if (!id) return` 断（首 assert event null）；三页 `source === host` 断言＝retarget(invoker, target) 缺通道；`_makeToggleEvent` 第 5 参已备但 show/hide 未传。② **落码四件**（part01 单文件九处）：retarget helper（root 双形探测＋shadow-including 祖先链＋.host 跳转）＋CommandEvent source 构造期套用；popover 源 store＋take-at-entry 接线 `_makeToggleEvent` 第 5 参；激活目标解析 attr 优先 IDL store 兜底；step-up/step-down 关键字＋INPUT 收窄＋委托步进算法。③ **验证**＝shim 语法哨（include_str 顺序）绿、定向腿 717P/39F、全量腿 A/B `71,485→71,494P（+9，dT=+0，零负移）`mover 五页、engine lib 4446P/4F 失败集恒等、fmt 零 diff、pre-commit-guard 委派 PASS、rebase dom 流刀113' 干净合并＋合并树复检绿。通道腿面 **71,494P**。证据：[刀107 案卷](evidence/2026-12-01-knife107-command-source-retarget.md)（本地不入库）。
**2026-12-01（凌晨）· 刀106＝command/commandfor 激活语义全链＋CommandEvent IDL＋canvas standalone 桥落库（`b4c3126e6`）＝command 簇 17 页 +272P 满仓级、k106 腿 A/B dP=+270/dT=+0**：① **研判**＝k105 全腿 JSON 逐页实测 command 簇 440P/316F：custom 半各 54F＝无元素门致 CommandEvent 误发；dispatch 矩阵语料 11 页逐页全读重钉（dialog 关键字仅 dialog 目标、popover 关键字任意 HTML 目标拒 SVG、跨型 dialog 含 popover 关键字派发、details invalid 页 hide 列非法双臂 no-op）。② **落码三件**：part01 `_zwInvokerCommandActivate` 全链重写（四门＋auto 直发＋custom 即 return＋关键字收窄分发＋CommandEvent 印记＋returnValue value 属性 has 门）；part04 command limited-to-known-values IDL 双向＋commandForElement spec 形（TypeError／ShadowRoot root 双向核对／attr 写 element.id）；part05 `_zwSubclassPropSet` readonly 第 5 元＋CommandEvent 注册＋standalone canvas click/rect 桥。③ **首跑三坑即修**：canvas click 缺失（standalone 对象无 proxy trap）→委托桥；二跑暴露 rect 缺失（clickOn helper Actions 需落点）→补桥；returnValue 8 案假红（`__zw_get_attr_lw` 缺属性返空串非 null，存在判定改 has 门）。④ **r4400 语义冲突定谳**＝engine lib stash 对照暴露新红：details hide「关」＋bogus「回落 auto」期望与 on-details-invalid 语料（hide 列非法双臂 no-op）直接抵触——2026-10-22 旧语义过期，按语料重钉 R3 两臂＋R4 事件索引；重钉后单测绿、全量 engine lib 4440P/4F 与 stash 基线失败集逐项恒等（零回归）。⑤ **验证**＝定向腿二跑 709P/47F（47F 全计划内 skip 面）；全量腿 A/B（wall ~1h33m）`71,215→71,485P（+270，dT=+0）`mover 全表＝簇内 17 页 +272P＋域内溢出 +1/−2；setHTMLUnsafe-xml −2 定谳＝前页污染掩蔽假绿失去（基线隔离跑同红、k104/k105 连续两腿读数稳定＝非抖动；MEl 家族独立解析缺口记下刀候选）；恢复树三文件对腿时拼接件逐字节恒等＋定向腿终旗 709P/47F 逐数一致；shim 语法哨绿（含 rebase 后合并树）；cargo fmt 零 diff；pre-commit-guard 委派 PASS（0 findings/0 advisories）；rebase 窗口 dom 流三码刀异 part 干净合并。通道腿面 **71,485P**。证据：[刀106 案卷](evidence/2026-11-30-knife106-command-commandfor.md)（本地不入库）。
**2026-11-30（午后三）· 刀105＝Origin 接口落码＋worker 镜像＋origin/api 页锚端口化落库（`4b1f12f03`）＝origin 簇 8 页面 16 臂满仓、k105 腿 A/B 零负 mover**：① **研判**＝刀104 案卷 §七 交接：origin-from-*/origin-comparison/file-scheme 全簇 ~291F＝`Origin` 接口整缺（ReferenceError）；测试面五类读定（new fresh opaque／from 多分派/invalidInputs 9 形/globalThis 环境臂/超链元素 5 形态×href 读取链）；engine URL parse `.origin` 通道（url crate spec-correct）现成，'null' 即 opaque。② **落码三件**：part02.js Origin 类（分派序 Origin 拷贝→URL→string→全局对象→元素→TypeError；isSameOrigin tuple 三元组等值、opaque 仅同 nonce；isSameSite schemeful＋registrable 末 2 label——PSL 未接默认规则，语料 .example TLD 即满足，IPv4/'[' IPv6 精确取原值）；part05 `_zwWorkerInterfaces` 加 'Origin'；testharness.rs 页锚谓词 `origin_api_case_uses_http_page`（→http://wpt.test:8000）。③ **首跑双败即修**：worker 臂 `Origin.from(globalThis)` invalid-input TypeError＝worker 页 bare globalThis 为 wctx 影子（runner/引擎 `Object.defineProperty(self,'globalThis')` spec 语义 globalThis===self）≠ shim 词法主全局→全局对象臂放宽 `input.globalThis===input`＋origin 读 `input.location.origin`（WorkerLocation origin getter 双通道）；window 臂 isSameOrigin(ORIGIN) 恒 false＝页锚 https://wpt.test vs ORIGIN http://wpt.test:8000 上游真环境同源/runner 撕裂→页锚端口化（net-api M2-S3b 同款先例）。④ **验证**＝Node 实码块提取复刻 165/165（serializations 三表＋invalidInputs＋拷贝语义＋comparison 矩阵＋5 元素形态×4 组＋file:＋worker 影子臂）；定向腿二跑 **317P/0F 全绿**；engine lib 修复树 4430P/4F 与 stash 基线同名集恒等（零回归；4423→4430 +7T＝同 commit 环境计数漂移记账，配对比较恒等）；shim 25 part 语法哨绿；cargo fmt 零 diff；pre-commit-guard 隔离委派 PASS（0 findings/0 advisories）。⑤ **k105 全量腿 A/B**（wall ~1h45m）：`70,884P/81,638T→71,215P/81,654T（dP=+331，dT=+16）`——origin 簇 16 臂满仓 +317P＋idlharness 域内正溢出 +14P（any.worker 417→427、https?exclude 452→456＝接口入册成员面解锁，同域正向）；dT=+16 全解释＝origin-from ×2 页 0/1 截断解除 9/9 满页；new/gone=0、零负 mover＝零副作用定谳。通道腿面 **71,215P**。证据：[刀105 案卷](evidence/2026-11-30-knife105-origin-from.md)（本地不入库）。
**2026-11-30（午后二）· 刀104＝atob/btoa forgiving-base64 严格化＋DOMException globalThis 通道落库（`1c3ea7d92`）＝base64.any ×2 页 310→380/380 满仓、k104 腿 A/B 双 mover 全预判命中**：① **研判**＝k102 全腿候选三簇（atob 140／Origin.from ~291／command-commandfor ~370）取最便宜：单文件单点（part01b 两函数），spec 全钉于 base64.json 80 向量（56 必抛＋24 精确字节）。② **根因两件**：atob 旧实现 `\s+` 剥空白＋尾部 `=+` 全剥＋未知字符按 0 解码——无长度 mod 4 校验、无字母表校验、`\v`/Unicode 空白误剥（63F/页）；btoa `new DOMException(...)` 词法裸名落 part01b 闭包 polyfill 构造器，native 叠加路径下 `assert_throws_dom` 终检 `e.constructor === self.DOMException` 恒 false（7F/页，testharness.js:2443，R126/R384 同族）。③ **修复**＝atob 五步 forgiving-base64（`[\t\n\f\r ]` 剥离→末尾恰 1-2 '=' 且 4 倍数才去→mod 4==1 抛→字母表外含残留 '=' 抛→末位量子多余位丢弃）＋`_zwB64DomException`（globalThis 优先）双函数共用。④ **回归面核查**＝shim 内 4 处 atob 调用（SRI/base64url/data:/SVG）全 try/catch 包裹＝严格化只改垃圾输入行为（旧解垃圾字节→新抛→catch→null）；Rust 侧零钉面（grep 实证）。⑤ **验证**＝Node 独立复刻 base64.json 80/80＋IDL 14/14＋roundtrip 258 输入零错；定向腿 `make testharness-html-syntax FILTER=webappapis/atob` **760/760 满仓**；engine lib 修复后 4423P/4F 与 stash 基线**同名集恒等**（零回归；t8g_npo_iframe 已被上游修复出集＝已知集组成漂移记账）；shim 拼接序语法哨绿；pre-commit-guard 隔离委派 PASS（0 findings）。⑥ **k104 全量腿 A/B**（wall ~1h34m）：`70,744→70,884P（+140，dT=+0）`双 mover 全预判命中（两页各 +70 满仓）、moved_T/new/gone=0 零副作用。通道腿面 **70,884P**。过程坑两笔入档：watcher 对失败尝试的 kill -0 立即假触发（脏行无害）；A/B 脚本 sed+python 双遍改名塌缩两 load 行（NameError，修复重跑）。证据：[刀104 案卷](evidence/2026-11-30-knife104-atob-forgiving-base64.md)（本地不入库）。
**2026-11-30（午后一）· 刀102＝template contents owner document 归一落库（`29e75c8ab`）＝template-owner-document.html 0→222/223＋outertext-setter 波及案顺带收复 38→43/43、k102 腿 A/B 双 mover 全预判命中**：① **研判**＝k101 全腿 884 页 11,121F 非挂账最大簇单根因型（223 全红），测试核心＝身份断言 `div.ownerDocument === template.content.ownerDocument`（HTML5_ELEMENTS 循环 ×2＋手写＋iframe）。② **根因链**＝M-world content getter 已产 per-srcDoc 裸 owner doc（`_zwTplOwnerDocFor` 缓存），但解析子建的 contents 子 R167 accessor 缺省回落宿主文档→身份断裂；三轮探针（zz-probe-tpl-own*.html 用后即删）逐层定谳：真实 build 路径＝`_zwMBuildBodyTree` **深树快臂**（`_zwMBuildDeepTreeNode`，首版印章装慢臂没达）→getter 首读种子（R167/R173 根章落定后 `_zwOwnerTree` 文档）≠build 期种子（accessor 回落主文档）＝**双裸文档 identity:false**→factory body.appendChild 通用臂 R191/R368 adopt 走查**同文档 append 也重指 contents**（defineProperty getter 覆数据印＝loop 案剥印根因）。③ **修复四件套**（见状态段）④ **验证**：定向 0→222/223（4 手写案 3 翻＋3 iframe 案全翻＋loop 216 全翻；残 1＝head.innerHTML 查询 null 另案）；template/ 子树电池 42→264P 逐页零漂移；**engine lib 第一版 s10k17 新红归因**＝part04 印章使 contents `<a>` clone 保留 contents-owner 域、href 基 URL 解析错域（真实浏览器由 pre-insert adopt 步回主文档域）→ **plain 世界 adoption 补齐**（`_zwK102AdoptInto` 三 mutation 面）后 stash 重采 4422P/5F 同失败集恒等；shim 语法哨绿。⑤ **k102 全量腿 A/B**（wall ~1h35m）：`70,517→70,744P（+227，dT=+0）` 双 mover 全预判命中＝目标页 +222＋**outertext-setter 38→43/43 全收复（+5，刀95 波及案被 adopt 走查守卫顺带修复——dom 流移交账清销）**、moved_T/new/gone=0 零副作用。通道腿面 **70,744P**。证据：[刀102 案卷](evidence/2026-11-30-knife102-template-contents-owner-doc.md)（本地不入库）。
**2026-11-30（午前八）· 刀101＝轻量 shadow own textContent/nodeValue 遮蔽落库（`7c4dbd01b`）＝getter.html Shadow DOM ×2 翻绿 202→204/276、k101 腿 A/B movers 全预判命中**：① **根因五级定谳**（探针页 zz-probe-shadow.html v4 强制输出＋二进制行文本，用后即删）：静态 gEBI host 不复现、`innerHTML` 解析子 100% 复现 → 40 帧栈捕获循环单元 `set textContent(184369) | Reflect.set | fn(181916:50) | _zwTtAccBypass | w.set(181916:13)` **零 trap 帧**＝plain 接收者自环非 trap 让位失效 → 二进制行文本定真身（184369＝刀90-C 品牌包装 setter、181916＝part14 Node.prototype.textContent setter、181830＝bypass 旗包装体）→ trap 排除（R521 SCRIPT 门／R98 CE 门／通用写臂全程无原型走查＝trap 代理路径必然收敛）→ 双 wrapper 世界定谳＝解析子是 `_zwMEl` plain 工厂元素（R3031），own `attachShadow` 走 part05:3898 R179 轻量工厂返 plain shadow（R194 `setPrototypeOf(ShadowRoot.prototype)`、own 只遮 innerHTML）→ plain 赋值撞原型链品牌 accessor → part14 setter `__zwTtAccBypass` 旗下 `Reflect.set(this=plain,…)` 再解析同一 accessor＝无限递归（RangeError）；**bug 早于刀100，getter.html TO 截断期两案没跑到、页解禁才现形**。② **修复**＝两工厂 shadow 补 own `textContent` accessor（`_zwTextContentGet/Set` 直落 M-world 通用读写；TT sink 门 tagName undefined 零命中经 `_zwTtGetPropertyType` 表查实读核对）＋own `nodeValue` writable null（spec 非 Text/PI/Comment 的 Node getter null / setter no-op 同语义断链）＝R366 own innerHTML 先例同形（part01-06 同 IIFE 作用域提升可见）。③ **验证**（test-guard 包裹；基线＝stash 后同环境重采防漂移）：探针 `attach:ok | srTC:ok | srTC:ok` 零异常；getter.html **202→204/276 恰 +2** 无其他位移；家族电池预修 1296P/1404T → 修复 1298P/1404T（+2 全 getter）；engine lib **4413P/6F**（5F＝k100 已知同名集；1F 新红见⑤，stash 复红实证非本刀）；shim 拼接序 `node --check` 哨绿。④ **k101 全量腿回收 A/B**（06:29Z→08:04Z wall 1h35m，watcher 自动判读）：`k100 70,520P/81,638T → k101 70,517P/81,638T（dP=-3，dT=+0）`，**moved_P(T-equal)=2 全预判命中**（getter +2 本体／outertext-setter -5 跨流波及）、moved_T=0/new/gone=0＝零截断零页解禁＝刀101 零副作用定谳。通道腿面 **70,517P**。⑤ **跨流移交（本流观测归 dom 流账）**：outertext-setter 合并族 5 案 43→38＝dom 刀95 `f0a40e11b` _zwSameNode mask 配对（contains/cDP 自含族修复）rebase 落树波及——二分链 ee1a6303a 43/43 → 2219544f9 38/5F → **f0a40e11b 单刀 38/5F**、双态稳定复现；机制待 dom 流核实（其残挂账「normalize sibling 断链」同域），碰头纪律本流不动码；engine lib `r228_detached_chardata_interval_surround` 新红（R260 live-range 折叠 `r231:2,3`≠`2,2`，无修复态复红＝刀95-98 落树嫌疑）。⑥ **电池基线勘误**：k100 档案电池 1301/1404（03:59Z 采）与本环境 1296/1404 的 -5 差＝刀95 落树波及非环境抖动（单页 3 连跑稳定复现定谳）。证据：[刀101 案卷](evidence/2026-11-30-knife101-shadow-own-members.md)（本地不入库）。
**2026-11-30（午前七）· 刀100＝R51 反链缺失回退臂＋[SecureContext] 门落库＝getter.html SVG 挂起解锁 83/87→202/276（+119P/+189T）、secure_context -2 归因收口**：① **刀99 腿回收 A/B 定谳**（/tmp/k99-leg-ab-report.txt）：`k94 69,971P/81,449T → k99 70,401P/81,449T（dP=+430，dT=+0）` T 相等门全绿＝movers 全清单可解释（protocol.https +242 本体、家族 +186 刀95/96、IDL +4 刀99 接口成员）、唯一意外 secure_context 2/2→0/2。② **secure_context -2 归因闭环**：runner 恒 `https://wpt.test`＝`isSecureContext === true` 全局成立，「Non-secure 前提」断言（`assert_false('registerProtocolHandler' in navigator)` 两案）不可达而刀99 无条件暴露→页红；Chrome 同环境同红＝FIXME(corpus-env) 记账；修＝part02.js 暴露块加 `[SecureContext]` 块守卫门（`isSecureContext === true && typeof …registerProtocolHandler !== 'function'`）——runner 门休眠 protocol.https 242/244 定向恒同、嵌入方 http 页面按 spec 隐藏；**踩坑入档**＝part02 该处 shim 顶层作用域 `return` 非法（part02a 有 IIFE 包裹故其 return 合法），SyntaxError 全页崩，须块守卫非早退。③ **getter.html SVG 挂起根因双级钉死**（marker 探针链：临时页 zz-probe-svg-hang.html v5 `assert_true(false, state)` 强制输出 `__zk100` marker，用后即删）：一级＝innerHTML 同 turn 解析子带 R368 handle 章（`child.__zwHandle` 存在）但 `_zwNodeParent` 反链只在 appendChild/removeChild 记账路径写入、解析路径不写→part04.js:9329 R51 移动语义块 `if (_r51OldLink)` 整段跳过→旧 sel 父视图不 retract→页面 `while (container.firstChild) svgContainer.appendChild(container.firstChild)` 永旋（页 TO，k94/k99 腿 T=87 截断 83P＝挂起吃 189 案）；二级＝回退臂首版读 `child.parentNode` 已被 R84（handle 新父 parentNode 重定义，trap 内先于 R51）重指新父——marker `fb:#svgContainer`（应 `#container`）实证。④ **修复两处落码**：trap 入口（R177 WebIDL 校验后、R84/R181 重定义前）旧父快照 `var _r51FbP = null; try { _r51FbP = child.parentNode || null; } catch …`（成本一次 getter 调用、记录路径零消费）；R51 块 `else` 回退臂——旧父带 sel/handle 身份时按记录路径同款四件（`_zwPendBucket`+`_zwOcSpliceMaint` bucket retract、`_zwNotifyIteratorsRemove`、`__zwAdjustRangesForRemove`、`_mo_notify` removed record＋`_zwLiveNLSync`；父链缓存由 sink 入口 `_zwParentLinkBump` 作废）＋wire 侧不另发 remove（新父 host `__zw_append_child` 内部 adopt 即完成 wire reparent，记录路径同构）。marker 终态 `fb:#container|kids:1|idx:0 contKids=0 svgKids=1`＝retract 生效。⑤ **验证账目**（全 test-guard 包裹）：getter.html 定向 **202/276 完整跑完**（干净构建复现）；家族电池 **1301/1404**（+119P/+189T 全来自 getter.html；dynamic-getter 7/7、multicol 1/1、innertext-setter 97/126、outertext-setter 43/43 逐一与 k99 恒同＝零家族回归）；protocol.https 242/244＋secure_context 0/2 恒同（门休眠两侧实证）；engine lib **4410P/5F**（+6P、5F 恰为已知同名集＝零新红）；shim 拼接序 `node --check` 语法哨入档（本轮拦两处 marker 行误带收尾 `}` 花括号配平级联错）。⑥ **k100 全量腿回收 A/B 定谳**（pid 2333704 04:05Z→05:38Z wall 1h33m，watcher 自动判读）：`k99 70,401P/81,449T → k100 70,520P/81,638T（dP=+119，dT=+189）`，**moved_P(T-equal)=0**＝全语料 1224 页零意外动页＝刀100 零副作用定谳；唯一 mover getter.html 83/87→202/276（+119P/+189T 页解禁，T 增量＝页从 TO 变完成非截断噪声，T-movers 段单列判读）。通道腿面 70,520P。⑦ 门哨旁证：face `64155431e` 探针首现 HEALTHY 但全页复演 subs 4,676 塌缩 5 页 FAIL 同族＝批五十一不发（详见案卷 §八，归 dom 流账）。证据：[刀100 案卷](evidence/2026-11-30-knife100-r51-fallback-securecontext.md)（本地不入库）。
**2026-11-30（午前六）· 机制闭环轮＝5 降页四修移交包（零码面）**：刀99 腿在飞全程零重跑零构建，读码＋blame 闭环四簇：① the-end（-2）＝`testharness.rs:10414` runner 尾 `load.target = document` 平赋值被刀89-C Event.target readonly 升级（set:undefined）静默丢——d47a4aec9 判 batch50 前既有、旧 setter 通路曾工作；dispatch 印记通道四处仍活（part03 读 `_zwTargetOverride`）＝预写丢则 getter null＝'got null' 全合；**刀89-B prefix 判例同模式 runner 侧实例**（迁移 grep 漏 .rs 内嵌 JS）。② nameditem（-1）＝刀85-E 包装器（Illegal-constructor guard）换 `globalThis.Document`＋重指 `prototype.constructor`，而 part03:13447 HTMLDocument 别名 pre-wrap 捕获旧本体→`document.constructor === HTMLDocument` 身份断（全量消息定谳：expected＝带源 Document 函数、got＝包装器）。③ details/command（-19）＝窗口内 invoke 激活新工作（基础臂GAIN 反证）暴露 invoker 路径缺 defaultPrevented 门＝vacuous pass 翻真失败。④ disabled-checkbox（-1）＝testdriver pointer Actions 打击面经 k178 盒注入首次落 input、激活路径缺 disabled 守卫＝同 vacuous 翻面形。四修配方入案卷 §7（钩子行/别名行/取消门/守卫），主落 dom 流面待认领；runner 1 行随①配对。证据：[案卷 §7 机制闭环](evidence/2026-11-30-knife94-full-leg-ab.md)（本地不入库）。
**2026-11-30（午前五）· 宽网定谳轮＝刀94 全量腿 A/B＋5 降页归因（零码面）**：k94 腿（07:58-09:33，f86647c11 二进制）对 batch50 CI 基线（dispatch HEAD `a0fd40e9f`）逐页 A/B＝**+2,535**（67,436→69,971P；升页主力＝idlharness.any.worker +417、atob +310、interfaces +257、innertext-with-white-spaces 12 变体、outerHTML +112）。**5 降页 -23 全部 HEAD 复现＝稳态回归**：command/commandfor details 簇 -19（preventDefault 臂失守、基础臂反升＝行为序变化）、the-end load/pageshow target 判 null、nameditem `String(Document)` 露 `_makeDetachedDocument` shim 源（应 native 形）、disabled-checkbox click 改状态。归因窗口 a0fd40e9f..HEAD 155 commits：与刀94-99 面无涉；嫌疑＝IDL 形面刀群（enumerable/readonly/规范形动接口对象面）＋07a10b632 换父重挂（自述组树漏承；part03/05/16）。delta_T -168＝并发负载截尾噪声（html5lib_write 族 TCNT 负向 254 页），A/B 按页内 T 相等性排除。刀99 全量腿已发射（2041951，09:37，ETA 13:37）＝下轮 A/B 定谳刀99 零副作用。证据：[A/B＋降页归因案卷](evidence/2026-11-30-knife94-full-leg-ab.md)（本地不入库）。
**2026-11-30（午前四）· 协议处理器刀＝刀99 registerProtocolHandler/unregisterProtocolHandler（part02）——protocol.https 0/244→242/244（+242 全落 html/）**：校验链六步按钉面序实装（scheme ASCII-only 小写→blocklist 24 项 SecurityError→合法面 safelisted 24 项∪`web+`+1+ASCII 字母 SecurityError→URL 解析 SyntaxError→'%s' 缺位 SyntaxError 先于 origin 检查→异源 SecurityError）＋内存注册表，unregister 同链。**探针定谳**＝引擎 URL 解析对钉面 12 合法/12 非法形态全对齐（怪形态 'https:%s//…' 落 host=文档 host＋%s 落 path；parse-fail 形态恰为钉面 SyntaxError 案）。**两案真 bug 修复**＝① 'web+K̄elvinsign'（U+212A）：JS `toLowerCase()` Unicode 小写变 'k' 绕过字母校验→改 `replace(/[A-Z]/g,…+32)` ASCII-only（registry 键同口径）；② 余 2 红＝`href.replace(location.port,…)` 钉面按有端口部署编写、runner 无端口时退化为 `'%s'+href` 与合法面同串互钉（一案不抛/一案 SYNTAX_ERR 不可同时满足）→ FIXME(corpus-env) 不硬解，Chrome 同环境同红。engine lib 首跑 4403P/6F＝`navigator_platform_object_t66` 钉「接口原型零 own 键」过时，按 WebIDL 操作属性 Enumerable:true 更新期望 0→2（part95.rs），复跑 **4404P/5F 恒同**；fmt rc=0。证据：[刀99 协议处理器案卷](evidence/2026-11-30-knife99-protocol-handler.md)（本地不入库）。
**2026-11-30（午前三）· 序列化刀＝刀98 XMLSerializer XML 模式序列化（part02）——domparsing 1316→1337（+21）、xml-serialization 0→15/17**：outerHTML 委托（HTML 序列化时代）改为按 DOM-Parsing §XML serialization 实装：元素递归（**localName 保形 tag 源**＋无子自闭合 `<a/>`＋属性 XML 转义 `&<>"`＋\t\n\r 数值实体 roundtrip）、text（`&<>`）、CDATA `<![CDATA[...]]>`、PI `<?target data?>`（空 data 留空格＝spec 拼接序）、comment `<!--...-->`、DocumentType `<!DOCTYPE name PUBLIC "p" SYSTEM "s">`（id 原样拼接不转义）、fragment 子项拼接；**已知限制**＝无 namespace prefix 机（不产 xmlns/不解析前缀，DOM-Parsing #47/#45 钉面未覆）。**探针 v1/v2 定谳**＝DOMParser `_zwParseEl` 代理世界 `.attributes` 访问不物化（解析树属性存 `_attrs` 平面 map；setAttribute 后物化且从 `_attrs` 播种＝collection 存在即完备、两通道不共存免去重）、子元素 nodeName 大写化而 localName 保原样、SVG 两世界（createElementNS/parse 修正表）三读全保 camelCase → tag 源取 localName（兼顾 SVG 高频导出）。首版 nodeName 源曾翻红 XMLSerializer 页 test1（CHILD1 大写），探针后修正。分页：xml-serialization 15/17（comment ×4＋doctype ×7＋PI ×4；余 2 案 href 需 xmlns）、XMLSerializer-serializeToString 3→9/33（attr 转义 ×4＋TENTATIVE＋empty-URI；test1/redundant-ns/attr-node 保）；逐页 diff 基线 **REGRESS NONE**。engine lib 首跑 6F＝`test_xmlserializer_importnode_r2818` 钉旧委托行为（comment 裸 nodeValue），按规范更新期望 `"note"`→`"<!--note-->"`（WPT 同钉面），复跑 **4404P/5F 恒同**（名单逐一同一）；fmt rc=0。家族电池未跑（改动面与 innerText 无交集）。**候选刀**＝XML 模式完整序列化器 namespace prefix 机大刀（本页余 ~24＋href ×2；前置＝_zwParseEl replaceChild 等 mutation、XML parse bogus `<meta>` 注入、CDATA parse 保留）。证据：[刀98 序列化案卷](evidence/2026-11-30-knife98-xmlserializer-xml-mode.md)（本地不入库）。
**2026-11-30（午前二）· 诊断刀＝刀97 前置纯诊断轮（零码面）＝innertext-setter 29 根因勘误（appendChild/firstChild 脱钩非 void 解析）＋伪元素 layout-blocked 定谳**：① **勘误**（探针 v1–v3，wpt-data 临时页用后即删）：既有「M 世界 innerHTML= 顶层 void/结构性元素丢解析」证伪——解析面对 br/img/hr/input/canvas/area/base/table/div/span/template/title 全部正常物化（head/body/html 双世界一致丢＝spec 正确）；29 失败＝innertext-setter-tests.js 元素上下文 forEach **全列表**（createElement(tag) 产物 append 进 gEBI 容器），字符串上下文 97 案全过＝97+29=126 自洽；真根因＝**gEBI wrapper `innerHTML=''` 清空路径后 firstChild 读 null 与 childNodes 脱钩**（B 组合必现 `[0=3:#text,1=1:BR]` kids=2 first=null＋幽灵 #text；A＝parse 后 firstChild=BR ✓、C＝fresh append ✓ 双对照锁定清空路径；createElement/qSel/gEBI 三 wrapper 视图并存、`createElement('br').offsetWidth=0` 正常排除缺布局面）。setupTest 断点形：firstChild null → while 耗尽 → `e.offsetWidth` throw null＝报错逐字吻合。**part03 配方已出**（疑点 `_zwK91Set` 写入与 firstChild/childNodes 读侧描述符失步；owning stream 插桩描述符解析链复验）＝与 dom 流共享工作面，按碰头纪律本流不动码。② **::first-line/::first-letter（getter 3 案）＝layout-blocked**：gCS 伪元素投影通道在（k136 槽），但 getter.html 钉面含 `style='width:0'` 变体（"ABC def"＝仅首行变换、"Abc def"＝仅首字母）需宽度感知断行——无布局不可为，归 layout-aware innerText 大项候选，shim 侧不立刀（float 案 :106 不适用变换本就过）。③ **getter 页 Timeout＝负载嫌疑**：batch50（11-28 CI）该页 0/87 全 87 案上报无超时；k95/k96 电池页超时仅现于刀94 全量腿并跑窗（16 核被占）——待腿收后静机复跑家族电池定谳（兼确认 unreported 1 案归属）。④ **宽网不变**：刀94 全量腿在飞（pid 1855925）＝合并面 pre 基线，回收后发射刀96 腿做 95+96 合并 A/B（家族电池已分解 95=+173/96=+13）。⑤ 本轮零码面零提交（控制面勘误笔即本轮交付）。证据：[刀97 诊断案卷](evidence/2026-11-30-knife97-probe-innertext-setter29-rootcause-correction.md)（本地不入库）。
**2026-11-30（午前）· 原子行内刀＝刀96 原子行内空白分段＋根不渲染 textContent 回落落库（part01.js 单文件）＝getter.html 70/87→83/87（+13）、家族电池 1182/1215**：① **钉面归因**（getter.html 失败账）：原子行内（replaced/inline-block 族）是空白**分段边界**——两侧段各自折叠、段间不合并（`abc <img> def`→"abc  def" 双空格，旧单挂起空格模型并成一格）＋段界后行首空格不 trim（`<img> abc`→" abc"）＋端界空格兑现存活（`abc <img>`→"abc "）＋带内容 inline-block 内部独立段首末 trim（`abc <span ib> def </span> ghi`→"abc def ghi"）——旧 inline-block 走刀92b 单边下推误发块界换行（"abc\ndef"）；display:none 根 spec「not being rendered」应回落 textContent（" abc def " 原样，旧收集器剔自身得 ""）。② **实现**：根入口 gCS display:none → textContent 原样返回（visibility:hidden 仍正常收集＝空文本——盒在不可见≠不渲染）；段边界状态机扩 `_afterAtomic`＋`_interiorSkip` 两态（_flush 重置）；原子臂＝`_atomic` 标签判定（img/canvas——UA 表落 'inline' 兜底、display 通道不可辨原子性）＋computed inline-block/flex/grid/table——挂起空格先兑现、内部独立收集、出口置 `_afterAtomic`；**块级判定优先于标签原子性**（首轮电池抓回：`img display:block` 仍须发块界 "abc\ndef"，`!_atomic &&` 过度排除修正）；input 值馈入臂加段边界（textarea/select 维持旧形态零扰动）；**废刀92b inline-block 单边下推**（white-spaces 语料零 inline-block＝零扰动面，grep 实证仅 getter-tests.js 触原子形）。③ **验证**：家族电池 **1182/1215（+13）**＝getter **83/87**、innertext-setter 97/126、outertext-setter 43/43、dynamic-getter 7/7、white-spaces 948/948 恒同；domparsing TOTAL 1316 恒同＋outerhtml-01 pin 1/1；engine lib 4404P/同名既有 5F。④ **遗留**：::first-line ×2＋::first-letter ×1（伪元素级联面＝刀97 候选）＋getter 页 Timeout unreported 1（既有形态）；innertext-setter 29（M 世界 innerHTML= 顶层 void 丢解析）＝part03 与 dom 流共享工作面，按碰头纪律待协调不硬动。⑤ **宽网**：刀94 全量腿在飞（刀96 重建持新 inode 互不扰）＝合并面 pre 基线，回收后发射刀96 腿做 95+96 合并 A/B（家族电池已分解各自增量 95=+173/96=+13）。⑥ 飞书已通知。证据：[刀96 案卷](evidence/2026-11-30-knife96-atomic-inline-segmentation-notrendered-fallback.md)（本地不入库）。
**2026-11-30（晨二）· outerText 刀＝刀95 outerText 接口＋innerText rendered-text setter＋text-transform 落库（push `c48b4456e`）＝家族电池 1169/1215（+173）**：① **根因链**（探针五轮定位）：三个 setter/getter 页（dynamic-getter/getter/innertext-setter/outertext-setter）全用 `document.getElementById` 取元素＝**M 世界 `_zwMEl` plain 对象**（探针定谳 `gEBI===qSel=false` 双 wrapper 世界），与 querySelector trap 世界 proxy 分家；M 世界 innerText 走 part14 HTMLElement.prototype accessor＝setter `Reflect.set(this,'innerText',v)` 对 MEl plain 对象重入自身＝**无限递归**（innertext-setter rendered 簇 "Maximum call stack size exceeded" 根因；detached 变体走 trap 世界不递归但 LF 原样进文本＝"abc\ndef" vs 期望 "abc<br>def" 双失败形态与电池吻合）；outerText 全 shim 零出现（undefined）；walker（`_zwGetInnerText`）本身无恙（静态树探针 `abc\ndef` 正确、隐藏子正确排除）＋text-transform 全 shim 零接线。② **实现**（3 文件 311+/15−）：part01 `collect(node, ws, tt)` 三参——text-transform 生效值 computed→style accessor/attr→参数继承＋**根外祖先 ladder**（dynamic-getter「transform applied to parent」形：声明落在 walker 根父元素，沿 parentNode 链取最近自身声明）＋`_zwRenderedTextFragment`（rendered text fragment steps：非 LF/CR 码点聚 Text、每 LF/CR〔CRLF 计一〕一 br、空串空列表）；part04 get trap `outerText` 并入 textContent/innerText 分支（collector 共用，spec 两 getter 同一步骤文案）＋set trap 外置 outerText 全步骤（父空抛 NoModificationAllowedError、fragment 插于 this 前并 remove this、前一/后一 Text 合并不全树 normalize、**空串插单个空 Text 节点＝Blink 钉面**）＋innerText 含 LF/CR 写分流（清子委托既有 textContent='' 臂——写流语料热路径不动——再按 fragment 逐节点 appendChild；无换行写原臂直落零漂移）＋`_tcVal` undefined 归一分叉（innerText→"undefined"〔WebIDL ToString〕、textContent 维持 R81 钉面 ''〔LegacyNullToEmptyString null-only〕）＋innerText setter SVG/MathML 名域门（textContent 不门＝SVG 有 textContent）；part14 HTMLElement.prototype.innerText accessor 根修（getter→`_zwGetInnerText` collector 缺位回落融合读；setter 无换行→textContent= 单文本、含换行→fragment appendChild，递归消灭）＋新增 outerText accessor（同 getter 形；setter 全 spec 步骤含名域门与空串空 Text 节点）。③ **Blink 钉面**：`outerText=""` spec 字面为空列表但 outertext-setter「Empty string」期望父 childNodes[0] 空 Text 节点、「with surrounding」期望前后 Text 合并 "23"——空串插单个空 Text 节点后合并逻辑自然同形；innerText 空串无此形（innerHTML='' 即清子）＝两 setter 空串语义分叉如实记。④ **验证**：家族电池 1169/1215＝outertext-setter 43/43（+41）、innertext-setter 97/126（+53）、getter 70/87（+70）、dynamic-getter 7/7（+7）；white-spaces 948/948 恒同；domparsing TOTAL 1316 恒同＋outerhtml-01 pin 1/1；engine lib 4404P/同名既有 5F（xpath_r2981/event_proto_r138/t8g_npo_iframe/treewalker_r41/wc_m1_ce_reactions）；fmt 零 diff（纯 .js）；guard PASS（0 发现）。⑤ **剩余失败面（非本刀回归，刀96 候选）**：getter 17＝replaced 元素（input/img/canvas）与 inline-block/flex/grid 周边空白**分段保留**（"abc  def" 双空格——replaced 打断空白段、段内折叠、段间不合并；现单挂起空格模型合并了段边界）＋inline-block 误发块界换行＋不渲染根（display:none container）应回落 textContent（"abc"）而非空串＋::first-line/::first-letter 3 案；innertext-setter 29＝`setupTest` 对 `<area>/<base>/<br>/<img>/<html>/<table>` 顶层形 `e.offsetWidth` throw null——M 世界 `innerHTML=` 对**顶层 void/结构性元素丢解析**（container.firstChild null）＝part03 M 世界解析面独立刀（detached trap 世界同形通过＝对照面）。⑥ **门哨与宽网**：qualify 对 push 窗命中刀93 `1d594e27a`（part16 Q_PATH）记账 defer（foreign build 在飞）＝复演预期 FAIL；刀95 三文件（part01/04/14）非 qualify 集＝零额外复演；M 世界 getter 换 collector 面外溢（所有 gEBI＋innerText 读形）由全量腿 A/B 兜底。⑦ 飞书已通知。证据：[刀95 案卷](evidence/2026-11-30-knife95-outertext-innertext-setter-text-transform.md)（本地不入库）。
**2026-11-30（晨）· 白空间折叠刀＝刀94 innerText CSS white-space 处理＋spec 标记项装配落库（push `719f0d79b`）＝12 变体页 948/948 满仓**：① **规范机制**：get the text steps 三关键＝块级元素 items 首尾各附计数 1（p 应为 2，本刀随 block 计 1 FIXME）＋空串项移除＋相邻计数连串按 max 收敛＋首末连串移除——刀92b 单边标记两处偏差修正：`abc<div>X</div>def` 旧丢块尾换行（`abc\nXdef`）、`<div></div><div></div>abc` 旧余 `\nabc`（spec 应 `abc`）。② **实现**：行装配状态机（_lines/_seps(block|br|char|edge)/_cur/_pend）＋文本三型馈入（mode 0 normal/nowrap 全折叠含 \n、mode 1 pre-line 折空格保 \n＝硬断行、mode 2 pre/pre-wrap/break-spaces 逐字）＋生效值 computed→style attr→pre 族→父链继承（级联面 white-space 未接通＝过渡臂 FIXME）；inline-block 沿刀92b 单边下推不为扩面扰动；white-space 读数复用既有 cs 对象零新增 gCS。③ **电池抓 bug**：首轮 `_mode` 漏 `pre-wrap`（归折叠型）＝pre-wrap 79/79→0×3，修复后满仓——模式枚举须对 white-space 全值表核。④ **验证**：948/948（+378 vs 刀92b 面 570P；+558 vs batch50 CI 面 390P）＋whitespace-pre-line +1；家族页恒同（setter 44/126、outertext 2/43、dynamic-getter 0/7、getter 0/87）；domparsing 套件 1316 无塌缩、outerhtml-01 pin 1/1；engine lib 4404P/同名 5F rebase 前后双跑恒等；fmt 零 diff；guard PASS。基线勘误＝getter 87 subs（刀92b 档记 86 系陈旧）。⑤ **宽网在飞**：全量腿脱离（14,400s 帽）→ 逐页对 batch50（11-28 face）A/B＝drop 即嫌疑。⑥ **门哨**：复演在飞预期 FAIL（tempo 未修）；本刀零额外复演；push 窗含刀93 part16 可能再触发一次同样预期 FAIL 归 dom 流账。⑦ 飞书已通知。证据：[刀94 案卷](evidence/2026-11-30-knife94-innertext-white-space-collapse.md)（宽网 JSON/门哨日志 /tmp 本地）。
**2026-11-29（深夜二）· 纯归因＋一修复刀＝html/dom −173 定谳刀㉝ innerText 空贡献门＋刀92b 修复落库（push `cdd8e46fb`）＋分子账两处勘误**：① **归因三角**：组级对账锁唯一下跌组 html/dom −173 → CI artifact 锚点 per-key A/B（batch22-46 产物旧态 {0,32,79,79}×3＝570P、batch49/50 翻面态 {12,20,49,49}×3＝390P；**batch32 目录名陷阱**＝该目录 run 45198754756 checkout 实为 11-23 face `bf7e188ab`，首判曾误作批32 面致刀169 伪嫌疑，已订正）→ 回归窗收窄 11-25T16:49Z→11-27T17:12Z → 本地 git bisect 8 步（分类器＝white-spaces 页计数形态 good/bad/125；三踩坑：bisect good 起点写纯 SHA 非 range 形、step 脚本必须 cd 回主仓根否则 runner 找不到 wpt-data/resources 全步 125、runner rc=1 是有用例失败正常退出非异常）→ **first bad＝`9413c0f16`（刀㉝）**：空贡献门使空 hr/空 div 夹心案丢块界 \n，12 变体页 pre/pre-wrap 79→49（−30×3）、pre-line 32→20（−12×3）、normal 0→12（+12×3 凑对）＝净 −180＋组内小项 +7＝−173。② **修复刀92b `cdd8e46fb`**：块界换行恢复无条件下推（{b:1} 标记项，字节序与刀㉝ 前恒等）＋收集完按 spec rendered text collection steps 首末各裁一个——刀㉝ 证据两面恒保持（[空div]→""、嵌套空 div→""）、domparsing outerhtml-01 1/1 保持；验证＝12 变体精确回形 +180、家族邻页恒同（innertext-setter 44/126、getter 0/86、dynamic-getter 0/7、outertext-setter 2/43、whitespace-pre-line 1/2）、engine lib A/B 双跑逐名恒等（刀92b 面 4403P/5F vs 干净 HEAD 同名 5F＝xpath_r2981/event_proto_r138/t8g_npo_iframe/treewalker_r41/wc_m1_ce_reactions 既有红）、合树（pull --rebase 上 `f8a349a24`）复验 4404P/同名 5F。③ **撞号勘误**：dom 流 `f8a349a24`（XML face inherit＋NNM length，23:07Z 入库）先取刀92 号——本刀账面记 **92b**；白空间折叠大刀暂记 94，落笔前与 dom 流对齐。④ **分子账勘误二**：+777 九组分解恒等（表见证据档）；「批32 dom worker 腿 +417 未物化」订正＝**已物化**，落 coverage `dom` 根组 +523P（119→642、dDen +537、dCov +1、dFiles 0，计入 dom topdir +1,064）＝round-1 只查 html/ 组前缀的误读；**批31~34 分子无缺账**。残差小翻面 4 项（reflection-text −17/innertext-setter −4/reflection-misc −2/nameditem −1）cron/HEAD 恒在与刀92b 无关，待逐项归因。⑤ 门哨交互预判：push 窗 `0b12aeefb..cdd8e46fb` 含 `f8a349a24` 触 part03/part16＝Q_PATH 命中→复演一次预期 FAIL（节流通知），属设计内自愈；刀92b 触 part01.js 非 qualify 集零额外复演。⑥ 飞书已通知。证据：[2026-11-30 归因＋修复案卷](evidence/2026-11-30-innertext-block-break-regression-attribution-and-knife92b.md)（bisect 日志/面 JSON /tmp 本地）。

**2026-11-29（深夜）· stage B 定谳 slow-not-hang＝崩形＝300s 看门狗段超时伪影非 hang；预算侧 CI 缓解定谳不可行；11-29 cron 快照已入库 face +777；门哨重臂（纯归因＋对账轮零码面）**：① **stage B 完跑**（15:50:10Z→21:41:08Z，wall 21,058s＝guard 21600s 内余 542s，二进制＝face `af96ee213` 同字节 md5 `00781d3b`，唯一变量 `ZW_SCRIPT_TIMEOUT_MS=1800000`）：**10 页全完跑 subs 9,767/pass 9,764/ratio 0.9997，满页 9＋尾页 767 自然尾、塌缩页 0**＝judge v2 PASS；非 Pass 仅 3＝页 3 既有 2 F（healthy 恒同）＋尾页 1 TO＝**结果面与 healthy 满形恒同、纯墙钟膨胀**；衰减幅度 **~7.0×**（healthy ~50min→5h51m；mt2 低剂量外推 1.5-1.6× 在全池×10 navigation 域严重低估＝衰减超线性，RSS 1.9→2.4GB 锯齿增长＝持留累积旁证）。② **崩形机理定谳**（b49 CI er0 JSON 占位页消息直证）：`page script threw (declared tests: 0): Script error: page script: Execution timeout: 300000ms`＝V8 看门狗对**连续执行段**截断（非页累计预算）——30min 预算下逐段全过、页自然完跑；b49 CI 页 5 半页截断（535 subs）＋页 6-10 setup 段 300s 内不能完＝衰减随 navigation 计数超线性。③ **预算侧缓解 CI 可行性判定＝er0 量级不可行**：本地全池 @30min 预算 5h51m×CI 1.2-1.5×→7-8.7h＞GH job 静态帽 360min（动态矩阵无法 per-shard timeout，run 41401305431 定谳）；可行变体＝er0 按 query 变体拆 10 片但 runner filter 不含 query（bisect 教训）需先加变体枚举特性＝contingency 备选（仅 tempo 修复跨周不落地时立项）。④ **11-29 weekly cron 快照 `fb18de57a`（15:49:15Z 入库）＝快照通道未冻结的实证**：tempo 在树的全量 coverage 照常提交——topdir 对账 11-25→11-29＝editing 108,000→86,455（**−21,545＝−19.9% 擦线过** GUARD_DROP_RATIO 0.2＋GUARD_DROP_FLOOR 1000 双地板；单次抖动即翻沿拒写，不可依赖）＋html 109,414→**110,191**（+777）＋dom +1,064＋css +1,892＋shadow-dom +426＋trusted-types +523 全健康或正向＝**tempo CI 损伤当前仅 editing er* 族**（b49 时代的 css-fonts/web-components 截断本轮未现）。⑤ **分子 +777/+1,293 分解**（组级对账 11-25 vs 11-29）：html/interaction +30＝批34 全额 ✓；html/webappapis +348≈批32 webappapis 腿 +335 ✓；html/semantics +499≈interfaces.html +257（批31）＋semantics worker 腿 +234（批32）✓；html/syntax +35＋html/canvas +10≈批33 +20+extra ✓；**缺口 ≈ −590 集中 html/dom 组**：批32 dom worker 腿 +417（idlharness.any 806 subs 键）未见物化＋html/dom 组本身 −173 翻面（疑刀89/90 枚举面 P2F，归因待核）——下轮核对 html-dom 分片 runner 路径是否带 worker_variants（批32 只开 `run_html_syntax_cases` 通道，若 CI 该组走另一分片通道即接线缺口）。⑥ **门哨窗记实**（本笔干预在案）：af96ee213 FAIL 第七连（15:24:26Z subs 5,454）后连判 ba63f5349（16:58Z 5,377）／6af0fa2eb（18:11Z 5,393）／3aac8a0e0（19:34Z 5,393，窗含刀89-C）／4b30acd7a（20:48Z 5,429，窗含 k177 码刀）＝同族 FAIL 十一连；**0b12aeefb face 复演于 21:19:58Z 主动终止**（run rc=1 json_bytes=0 判 FAIL 节流通知、cursor 已前推）＝为 stage B 判读窗清场的冗余面让路（该 face 崩形判定早被十连预定，62min 复演零信息增量；gate 循环同停 26min 后重臂）。⑦ **门哨重臂**：pid 1529851（21:46:38Z armed），DEADLINE 沿用 1796011609（04:06:49Z 11-30），CURSOR＝0b12aeefb，配方不变（300s 预算复演判 PASS＝tempo 修复落地的实证信号→自动发批五十一）。⑧ 飞书已通知（stage B 定谳＋face +777＋editing 擦线警示＋唯一路径归 dom 流）。案卷 §6 stage B 段已回填（[案卷](evidence/2026-11-29-b51-tempo-disagreement-dossier.md)，本地不入库）；复演 JSON /tmp/batch51/replay-probe-1h.json。


**2026-11-29（午后三）· stage A 定谳＝切片剂量 post-clear 同字节平坦复现＝「主机态」窄缝关闭＝刀82 分歧收敛为纯剂量域（纯归因轮零码面）**：① **复演产物**：zz-k82-p1..p10（52 case/页）scratch 语料区（真语料零污染），脚本预算 1h（刀82 同款），guard 6G/8G/3000s，二进制＝门哨 face `af96ee213` 构建（md5 `00781d3b40714b19ee4c98695e34d27c`＝15:24Z 门哨复演同字节），**post-clear ~17h** 完跑 rc=0——10 页全 Pass（subs 1008/1008/1008/1008/1015/1008/1008/1087/833/533），elapsed 6.3-8.5s/页全平坦（[案卷 §6](evidence/2026-11-29-b51-tempo-disagreement-dossier.md)）。② **判读**：与刀82 s10k92 平坦形逐字同族（8.5-12.1s/页、零 setup 崩、exit 0）＝同字节同机同日下切片剂量平坦 vs 全池剂量七连崩（案卷 §2 台账 #5-11）→**环境因子分支关闭，分歧收敛为纯剂量域**；刀82 遗留操作结论「重臂后再揭同形优先按主机态因子排查」的触发前提被排除——重臂后同形确已再揭（六连），但主机态因子经同字节同机同日对照排除；「不可复现＝卡点解除」只对零剂量域成立，**批五十一持扣维持**。③ **域内教训**（案卷 §6 已录防重蹈）：探针页首版两连 0-test 伪败＝IIFE 漏 `()` 调用（`});` vs `})();`），编排器自动 stage A（15:48-15:50Z rc=1 全塌 json 2,885B）即该伪败非行为面结果；修复后手动重跑（probe-slice3.json 16:03Z 完跑）方得定谳产物——页面级探针页改后必须先单页验证再串行。④ **门哨照常**：face `af96ee213` 复演 FAIL（15:24:26Z subs 5,454/pass 5,447/ratio 0.999、满页 5＋塌缩 4、首塌 ？5001-6000＝崩形同族第七连）已收账、CURSOR 前推；他流 s863 `ba63f5349` 窗 qualify（15:55:33Z probe HEALTHY→REPLAYING，窗 af96ee213..ba63f5349 含 R150000-H 码刀测试面非 docs-only）；本笔纯文档窗（ba63f5349..本笔）按 docs-only 预检跳复演；**DEADLINE 重臂 20:51:36Z → 04:06:49Z 11-30**（standing watch 不退役，崩形七连仍在、批五十一未发）。⑤ **stage B 在飞**（15:50:10Z 起，guard 21600s 至 ~21:50Z）：保真配方唯一变量 `ZW_SCRIPT_TIMEOUT_MS=1800000`，判读表见案卷 §6——完跑 subs ≥ ~9,000＝slow-not-hang→预算侧缓解路径（门哨判读配方升脚本预算＋ci-shards 墙贴重校准，先落笔后实施）；守卫杀 JSON 不完＝深衰减/hang→预算侧不可行、唯一路径＝刀㊼ 修复。⑥ 下一步＝采集 stage B（probe-round.log stage B judge／replay-probe-1h.json／PROBE_RESULT）→按判读回填案卷 §6→走预算侧缓解或 dom 流复核两件事（案卷 §5：零成本读案卷／50min 保真配方复演一行命令在案）→批五十一发射→收账 A/B 对 b47/b50（builtins 改对 b50）→批三十一~三十四分子 coverage 入读数（face 109,414 → 预期 ~110,707：+257+986+20+30）→DC-3 快照对账（≥148,391）。

**2026-11-29（午后二）· tempo 分歧案卷落档＋双判别实验布置（纯归因轮零码面）＝刀82 复核证据包收敛**：① **案卷** [evidence/2026-11-29-b51-tempo-disagreement-dossier.md]（本地不入库）：十一行崩形台账（b49 双面复演→bisect 三点→b50 CI 跨机→c9a9e4d78 tip→门哨 v2 五 face 733b81a52/e4a7685b4/44c400acb/5b3b92869/c02c27b8f/4ed09881e）＋**剂量对齐分析**——multitest query 页不切 case（页内全池执行、query 只过滤上报：healthy ~300s/页 ÷ cliff-onepage ~33ms/sub ≈ 10,078 subs/页 vs 刀82 切片页 52 case ≈ 1,007 subs/页＝**执行量差 ~10×、墙钟差 ~20-30×**）；崩形判别面＝页面 setup 越过 300s script 墙（塌页恰 1 sub＝页路径名 Fail 占位、半页千位内截断，replay JSON 直证）；healthy 面后段页 ~300s 贴墙零裕量（批四十九 50min/10 页恒等墙钟直证）＋刀㊼ 放大 ~1.5-1.6×（mt2 剂量数据）→页 6 起穿墙；CI 机更慢→穿墙更早（b50 er0 −4,971 签名）＝同机制更早翻沿；刀82 配方 9-12s/页距墙 ~25×＋1h 脚本预算拆墙＝**双保险结构性不可复现，其「不可复现」只覆盖零剂量域，「现象不在码域」应读作「现象不在该剂量域」**。② **主机态假设（刀82 遗留观察「重臂后再揭同形按主机态因子排查」）时序核驳**：reboot/清场窗 ∈（11-28 21:46Z v2 臂，22:57Z 换 PID 重臂）（gate.log armed 行）；pre-clear 崩形＝c9a9e4d78 tip 22:46Z（reboot 前数分钟完跑，subs 4,006 满页 4＋页 5-10 各 1 Fail）＋b49/b50 全部；post-clear 崩形六连＝门哨 05:28Z~14:01Z（733b81a52 4,192→e4a7685b4 4,387→44c400acb 5,548→5b3b92869 5,507→c02c27b8f 5,491→4ed09881e 5,507，首塌 ？4001-5000→？5001-6000→？6001-7000 带内漂移）＝**崩形跨 clear 恒在、clear 未引入未消除**；CI GitHub runners 跨机同族；5b3b92869/4ed09881e sha256 997615f8cb13 恒等（2h46m 两进程）＝机态噪声不进判定面；**剩余唯一窄缝＝「切片平坦只有 pre-clear 数据点」（s10k92 的 /tmp 日志已随清场灭失）→stage A 关缝**。③ **双判别实验布置**（/tmp/batch51/probe-round.sh nohup pid 1118304，wait_quiet 让位门哨复演与外流构建后自动串行；探针页落 scratch 语料区 /tmp/batch51/pwd 真语料零污染，页尾嵌 elapsed 探针＝ground-truth-in-name）：**stage A**＝zz-k82-p1..p10（52 case/页）post-clear 重跑，1h 脚本预算（刀82 同款），二进制＝门哨 face af96ee213 构建（复制私用 md5 落 PROBE_RESULT）——平坦复现＝剂量是唯一变量、「主机态」分支关闭；崩形＝环境因子复活改判读路线。**stage B**＝保真配方原命令唯一变量 `ZW_SCRIPT_TIMEOUT_MS=1800000`（guard 6G/8G/21600s）——完跑 subs ≥ ~9,000＝slow-not-hang（超时墙伪影→**预算侧缓解路径开**：门哨判读配方升脚本预算＋CI er*/fonts/web-components 分片墙贴重校准〔b49 test262-builtins 9000→19800 同类先例〕，DC-3 读数可不等刀㊼ 修复先解冻，tempo 回归本身仍归 dom 流）；守卫杀 JSON 不完＝深衰减/hang→预算侧不可行，唯一路径＝刀㊼ 修复。④ 门哨在岗照常：face `af96ee213`（窗 4ed09881e..af96ee213＝dom 刀89-A v2 `db19f048c`＋css 刀 A' `2bd51353d` 合成面，均接口/布局面非 tempo 修复，docs-only 预检正确未跳＝窗含码刀）14:22:17Z 复演在飞判读 ETA ~15:15Z，预期同族 FAIL；DEADLINE 20:51:36Z 到点退役，下轮按协议重臂。⑤ 下一步：下轮采集 /tmp/batch51/PROBE_RESULT＋probe-round.log＋gate VERDICT→回填案卷 §6 判读表→stage B=slow-not-hang 时预算侧缓解方案落笔待议后实施（门哨判读配方＋ci-shards.yml 墙贴均本流域）→否则/并行移交 dom 流复核三件事（案卷 §5：零成本读案卷／15min 等 stage A／50min 保真配方复演一行命令在案）→批五十一发射→收账 A/B 对 b47/b50（builtins 改对 b50）→批三十一~三十四分子 coverage 入读数（face 109,414 → 预期 ~110,707：+257+986+20+30）→DC-3 快照对账（≥148,391）。
**2026-11-29（午后）· 批三十三链 judge 收账＝门哨 face `4ed09881e` 复演 FAIL（14:01:17Z：subs 5,507／pass 5,501／ratio 0.999）＝塌缩域复演产物与 face `5b3b92869` 逐字节恒等（sha256 997615f8cb13 双 face 同一 JSON）＝崩形形态学定谳升级：引擎确定形非 flaky、接口/布局面修复对塌缩域零影响**：① face 窗含 dom 刀88（原型成员挂载 `b3e7ac813`）＋render 刀173（静态桥区重建布局 img 固有 `003a437d2`）＋dom 刀89-A（接口原型枚举分档 `4ed09881e`）＝三刀修复面合成态复演。② 判定：subs 门（≥8,884）FAIL，且复演 JSON 与 5b3b92869 face 产物 **sha256 恒等**（5b3b92869 跑于 11:15Z、4ed09881e 跑于 14:01Z，相隔 2h46m 两独立进程产出同一字节流）——塌缩域（editing/run multitest 串行 10 页）在 4 个接口面刀＋3 个布局面刀间隔内产物零漂移＝崩形为引擎 navigation 态确定性形，既非 flaky 也随引擎功能面修复不动；唯一翻转路径＝tempo 刀㊼ per-navigation 持留态修复（dom 流）。③ 门哨效率含义（移交 dom 流参考）：接口/布局面刀的 qualify 复演产物可预期恒等，62min/次的白跑在 tempo 修复落地前不可避免（门哨职责就是实证每刀，不可跳过）。④ 批五十一不可发持扣维持；CURSOR 前推由门哨自理；本笔前 c02c27b8f face（subs 5,491）已记账。复演 JSON：/tmp/batch51/replay-4ed09881e.json。
**2026-11-29（午）· 批三十三链 judge 收账＝门哨 face `c02c27b8f` 复演 62min FAIL（12:48:24Z：subs 5,491／pass 5,485／ratio 0.999；满页 5（各 1,000 满）＋半页 ？5001-6000（487 subs 截断）＋塌缩 4、首塌 ？6001-7000）＝批五十一不可发持扣维持＝刀87/171/172 面 tempo 无关实证**：① face 窗 5b3b92869..c02c27b8f 含 dom 流刀87（IDL 实例 own 遮蔽伪装 `8c5b11742`）＋render 流刀171（grid minmax 显式模板轨道 `987cf16eb`）＝两流修复面合成态首次全页复演（defer 一段后 11:46Z 起跑）。② 判定：subs 门（≥8,884）5,491 FAIL——**刀87（接口面）/刀171（grid 布局面）均非 tempo 修复，跨 navigation 引擎态累积崩形（刀㊼ per-navigation 持留态）不受影响＝预期 FAIL 实证成立**。③ 三 face 崩形形态学序列：44c400acb（subs 5,548／首塌 ？5001-6000）→ 5b3b92869（5,507／半页 503／首塌 ？6001-7000）→ c02c27b8f（5,491／半页 487／首塌 ？6001-7000）——截断带稳定于 ？5001-7000 区间小幅漂移，subs 计量随半页截断点单调微降＝崩形同族无形态学变化，与「修复刀不影响 tempo」判据自洽。④ 门哨继续链动：上游 tip 已至刀88 `b3e7ac813`（tw/ni 工厂原型接线＋DocumentType.prototype 七成员——仍接口面），窗 ..b3e7ac813 将续 qualification 复演（预期同族 FAIL）；游标仍 5b3b92869（判后前推 c02c27b8f 链由门哨自理）。⑤ 本流差集收口笔（be0e89871）同窗不触 qualify 面。复演 JSON：/tmp/batch51/replay-c02c27b8f.json。
**2026-11-29（午前）· 批三十五零星搭车评估落空＝webappapis/events 2 键 post-pin 漂移不拉定谳＝差集三分类账本就此收口**：候选笔移交类「webappapis/events 2/2（随下批搭车可选）」逐键核证——wptfyi-cache（056c528ccb 对齐 run）全源码根集前缀匹配定位 `/html/webappapis/events/event-handler-object-environment-instantiation.html` 与 `event-handler-processing-algorithm-non-booleans.html`（各 1 sub；上游在 webappapis 直下新设 events/ 目录、非 scripting/events，根集零覆盖）；jsdelivr＋raw 双 host 404@pin 后 git trees API 权威实证：pin 树 `html/webappapis/` 直下无 events 子目录＝两键均系 post-pin 上游重构新增，归拍板① post-pin 扣除域，**pin 纪律不拉，批三十五不立项**。本流分母差集三分类至此全落账：候选面已接（批三十四）、硬边界不接（候选笔 (b)）、移交/漂移不接（候选笔 (c)）——语料接线面无可再接，余下推进全部在 tempo 崩形恢复（er*/fonts/web-components 截断簇 ~+25k，dom 流）与 engine 域挂账移交。
**2026-11-29（午前）· 批三十三 judge 收账＝门哨 face `5b3b92869` 复演 62min FAIL（11:15:05Z：subs 5,507／pass 5,501／ratio 0.999；满页 5（？1-1000…？4001-5000 各 1,000 满）＋半页 ？5001-6000（503 subs 处截断）＋塌缩 4（？6001-7000 起 4 页各 1 sub 0 pass）、首塌 ？6001-7000）＝批五十一不可发持扣维持＝刀85 非 tempo 修复实证**：① face 窗＝本流批三十三 judge 收账 docs 提交触发 qualify（标题含 subs/塌缩关键词），窗内实含 dom 流刀85 js_dom_bridge 修复＝刀85 修复面首次全页复演（docs-only 预检正确未跳——窗内有非 docs 触面）。② 判定：judge v2 subs 门（≥8,884）5,507 远低于线＝FAIL；ratio 0.999 与刀169 face（44c400acb subs 5,548／首塌 ？5001-6000）同形——**刀85 是 dom 接口面修复非 tempo 修复，跨 navigation 引擎态累积崩形（刀㊼ `347774e88` per-navigation 持留态）不受其影响＝预期 FAIL 实证成立**；截断点漂移一格（半页 503＋塌缩起点 ？6001-7000）＝崩形形态学内波动，批五十笔「同族截断点漂移」判据再加一笔。③ 游标前推：CURSOR＝5b3b92869，门哨续守（IDLE 等下一 qualify 窗）；fail notify 已按 4h 节流发出（不再手工重发）。④ 本批三十四接线两提交（`0aeafeb1a` testharness.rs 根/谓词面＋`41b16c485` 收账 docs）均非 qualify 面（路径不在 js_dom_shim/js_dom_bridge 集、标题无 parentNode/IDL/原型/cloneNode/editing/execCommand 关键词）＝不白烧复演。⑤ 下一步不变：等 tempo 真修复（dom 流对刀㊼ per-navigation 持留态）→门哨自动双段→批五十一发射→收账 A/B 对 b47/b50（builtins 改对 b50）。复演 JSON：/tmp/batch51/replay-5b3b92869.json（10 页 5,507 subs 全量在档）。
**2026-11-29（午前）· DC-2 批三十四接线落库 `0aeafeb1a`＝html/interaction/focus 域非 tentative 计分面首接入（6 根，定向腿 42 键 75 subs 30 Pass＝DC-3 分子 +30）＝候选笔（分母全域差集三分类）第一落地批**：① **接线五件**：`HTML_SYNTAX_CORPUS_SUBDIRS` 加 6 根（focus 根直下＋sequential-focus-navigation-and-the-tabindex-attribute／the-autofocus-attribute／processing-model／focus-management／document-level-focus-apis——flat read_dir 非递归深层叶子显式列根，support//resources/ 子目录不落扫描面）；skip 谓词 2 门（让渡键 sequential/focus-tabindex-default-value.html 归 testharness-html 套件＝HTML_INTERACTION_CASES DC-1 时代既有账；域内 .tentative.html 推迟挂账）；fetch 脚本 66（GOAL_FETCH_DEEP=1 git trees 全树拉取 217 blob——focusgroup/focusreset/optional tentative 推迟域 144 键 540 subs 随树在盘但扫描根不列＝spec 未定域零分子价值，re-pin 想接随时可接；幂等标记 @pin 31597693 实落、218 文件零失败，jsdelivr 403 限流扰动 raw 回落消化）；Makefile `fetch-wpt-html-focus` 挂 `testharness-html-syntax` 依赖链＋.PHONY；ci-shards syntax-dom fetch 行追加。② **防跨套件重复计账（learnings 2026-11-29 全源码根集前缀匹配流程首次实战）**：grep 全 testharness*.rs 根集——html/interaction 零根覆盖（206 根差集实证）＝零 claim 冲突，唯一命中 HTML_INTERACTION_CASES 单文件数组即让渡键；姊妹套件双证腿＝`testharness-html "focus-tabindex-default-value"` 定向 **1 键 2 subs 2 Pass 在账在跑**（本通道谓词排除同步实证：42 键列表面无该键）。③ **定向腿实跑**（warm build 51s rc=0＋fmt 零 diff＋test-guard 4G/8G/1200s）：`testharness-html-syntax "html/interaction/focus"` **42 键 75 subs 30 Pass**（Fail 43＝焦点导航语义/tabindex 序行走/focusVisible/focus fixup 引擎分歧预期难域；TO 2＝focus-01/02 各 1）；键形正向面：tab-table-caption.html 出 2 query variant 键（?caption-side=top/bottom）＝wpt.fyi 键形对齐、composed.window.js window 腿 1 键。④ **缺席键形归因 20**（候选笔直下叶 62 面→实跑 42）：让渡 1＋域内 tentative 2（@pin 树实证均在根直下：sequential-focus-navigation-starting-point／setSequentialFocusStartingPoint——候选笔「focus-fixup-rule-disabled tentative」不在现树，processing-model 现盘 10 blob 全非 tentative＝候选笔该点勘误）＋reftest 形 2（anchor-element-focus-ring＋-ref）＋crash 非 testharness 形 2（focus-after-attach-shadow／focused-element-move-documents 零 testharness.js 引用）＋iframe/popup 内容门 13（tabindex-getter/-frame、tabindex-focus-flag、document-level-apis、preventScroll、autofocus 9＝跨 browsing context 域挂账）。⑤ **分母对账**：域全分母 210 键 842 subs（@pin chrome 全过）；本批 6 根分母子集 66 键 302 subs＝实跑 42 键 75 subs（差＝内容门面＋引擎子测试物化差）；autofocus 27 键 vs 现树 26 页、processing-model 10 键 vs 8 页差≈post-pin 漂移或键源分叉，随 coverage 对账核实（分母差异是 chrome 键集 vs 本仓语料键集常态记账项，不影响本批分子）。⑥ **面位预期**：批三十一 +257／批三十二 +986／批三十三 +20／批三十四 +30 随 coverage 首次入读数 face 109,414 → 预期 ~110,707（以 CI 实测为准）。⑦ 门哨照常：face `5b3b92869`（dom 流刀85 修复面）复演 10:12:51Z 起 judge ETA ~11:14Z——刀85 是 dom 接口面修复非 tempo 修复，预期 FAIL 需实证收账；本提交仅触 testharness.rs 非门哨 qualify 面不白烧复演。
**2026-11-29（上午）· 批三十四候选面定形＝分母全域差集扫描（10,999 键→根覆盖 10,105/未覆盖 894 三分类）＋interaction/focus 依赖详查**：① **扫描方法**：testharness*.rs 全源码 206 扫描根（syntax/infra/html-semantics/speculative/xhtml/rendering/dnd 全通道并集）对 summary-chrome @pin /html/ 域 10,999 键做最长前缀覆盖——批三十三后 syntax 通道根覆盖完整。② **三分类**：(a) **批三十四候选＝html/interaction/focus 210 键 842 subs**（8 子目录：focusgroup tentative／the-autofocus-attribute／processing-model／sequential-focus-navigation／focusreset tentative／focus-management／document-level-focus-apis；键形 196 .html＋1 window＋9 tentative＋2 optional＋2 variant）——10 样本 curl 详查 testdriver 引用仅 3/iframe 0＝低依赖可接；焦点管理域（focus/blur/activeElement/sequential navigation）runner 过率未知，接线后定向腿定面，分母价值 842 subs（chrome 全过）。(b) **不接＝拍板①硬边界域 ~371 键 ~1,651 subs**（COOP 164/654＋COEP 109/599＋DIP 59/324＋anonymous-iframe 32/57＋capability-delegation 7/17）＋browsers 多窗面（windows 58/126＋windowproxy 8/55＋sandboxing 23/35＋browsing-the-web 未覆盖余量 87/124＝navigation 单页模型域）＋user-activation 72/114（testdriver 激活面）。(c) **移交＝editing 域 ~62 键 ~212 subs**（editing-0 27/148＝execCommand editing 流既有域＋the-hidden-attribute 25/48＋focus 7/10＋activation 3/6）＋syntax/parsing-xml-fragments 1/5（XML 边界）＋webappapis/events 2/2（零星，随下批搭车可选）。③ 下轮＝批三十四接线（interaction/focus 8 子目录整目录拉＋根列＋防重核证〔editing/keyboard 流根不含 interaction 先例核证〕＋定向腿）；门哨在岗照常（IDLE 等下一 qualify 窗）。

**2026-11-29（晨）· DC-2 批三十三接线落库 `2328a95b0`＝deep leaves worker lane 收口（5 根 28 键 90 subs，分母逐键对齐定向三腿 27P）＝批十八 microtasks worker 挂账兑现＋对候选笔三勘误**：① **接线五件**：`HTML_SYNTAX_CORPUS_SUBDIRS` 加 5 根（microtasks／html/canvas／canvas-context／imagebitmap／refresh——flat read_dir 深层叶子显式列根，批八「depth-2 叶子整枝漏扫」同形）；skip 谓词 3 门（microtasks .html 归 html-sem 套件防双计＝批十八口径同款；imagebitmap／refresh 白名单防 re-pin 补拉静默错跑＝批四 worker 门先例）；fetch 脚本 65（21 文件全 200@pin 双 host 核证）；Makefile 目标 `fetch-wpt-html-deep-leaves` 挂 `testharness-html-syntax` 依赖链＋.PHONY；ci-shards syntax-dom fetch 行追加。② **勘误一：import-attributes 整目录挂账不列根**——源 `dynamic-import-with-attributes-argument.any.js` META 含 window token，腿级 `AnyJsLane::Window` 与 dedicated variant 并存无单腿放行机制，而其 window 键（.any.html 3 subs）已被 html-sem 套件 claim（25 脚本语料 11-22 在盘＋scripting-1 根递归 window 腿）——syntax 收之即双计，防双计优先＝candidate 笔「可接 8 键」中 worker 键 3 subs 落空让渡（单腿放行机制缺位挂账）。③ **勘误二：createImageBitmap-resolves-in-task 路径与面位修正**——实落 `html/canvas/element/manual/imagebitmap/`（非 canvas 根），window 键 .any.html [34,34]＝候选笔 window 加成 ~15 subs 估小（实际 34+historical 2+options 1=37）；@pin 首查 jsdelivr 单点 404 系限流扰动非漂移，raw+jsdelivr 双 host 200 复核洗清（三分记账法双核纪律兑现）；接线加第 6 根 imagebitmap＋白名单谓词（目录整域 21 .html 推迟不变）。④ **勘误三：canvas 根直下另有两键候选笔未列**——canvas-css-random.html [1,1] 与 color.window.js（键源 .window.html [15,15]）均 200@pin，一并接入。⑤ **分母定案 28 键 90 subs**：microtasks classic worker 腿 3 键 3 subs（checkpoint-importScripts＋nothrow/throw-importScripts；**-module 形 4 源腿级 `AnyJsLane::Skip`＝分母外同形零漂移**）＋canvas 根 7 键 66 subs（historical 双源 3＋css-random 1＋color 15＋createImageBitmap 双腿 47）＋canvas-context 16 键 16 subs（2d.canvas.context.*.html 14 页＋options 双腿 2；crash 页 0 subs 不拉）＋refresh/subresource 双腿 2 键 5 subs；sharedworker 键分母有但 runner 不跑＝分母外记账。⑥ **定向三腿验证**（本仓 target build 1m08s rc=0＋test-guard 6G/8G；fmt 零 diff＋clippy 零警告）：canvas 23 键 37 subs 24P——**canvas-context 14 页 14/14 全过**＋historical.window/css-random 2＋color 8/15；microtasks 3/3 全过 rc=0（.html 排除与 -module Skip 生效实证）；refresh 双腿 0/5；imagebitmap 键补拉 helper 后复跑（见⑦）。首版口径 DC-3 分子 +34（未察觉 canvas 套件批七链对 context .html 的先 claim——勘误四见⑥b 修正为 +20）。⑥b **勘误四（批三十三收账后补刀）：canvas-context .html 14 键归 canvas 套件＝跨 goal 双计定向腿实证后谓词排除**——`run_canvas_cases` 批七链 CANVAS_OFFSCREEN_SUBDIRS（testharness.rs 行 ~1484「offscreen 主线程 .html 面」）先列根但语料批七时不在盘零实际跑；本批拉取即为其供料，`testharness-canvas offscreen/canvas-context` 定向腿实证 **14 键 14/14 全过在 canvas 套件账**（rc=0）＝先 claim 成立；html-syntax 通道谓词目录门排除该 14 键（批十八「.html 形不入本通道」口径同款，`2d.getContext.options` 双腿仍归本通道——canvas 套件不跑 .any.js 变体定向腿同证）。**本通道认领面修正：14 键 76 subs**（microtasks 3＋canvas 根 7 键 66＋options 2＋refresh 2 键 5）；**修正后 DC-3 分子 +20**（canvas 域 Pass 17＝historical.window 1＋css-random 1＋color 8＋createImageBitmap 补拉后 7，加 microtasks 3；域分母 +90 不变——canvas 套件认领 14 键同属 html/ 域新增跑面）。批三十四候选笔（下笔）的根覆盖扫描口径不受影响（206 根含 canvas 通道根，interaction/focus 判定独立）。⑦ **F 簇挂账（canvas 绘制域，与 imagebitmap 目录推迟同域）**：createImageBitmap 双腿首跑 tests:0 占位＝接线缺陷（源第二 META 行 `script=./common.sub.js` helper 漏拉），fetch 脚本 65 补拉后复跑真实面 47 subs **7P**（window 4/34＋worker 3/13；F＝同步 invalid-crop/resize reject 校验缺＋HTMLVideoElement/ImageElement/SVGImageElement 源加载缺〔Unhandled rejection〕＋Blob/ImageBitmap 源 resolve 缺）；2d.getContext.options 双腿 0/1（contextAttributes 断言缺）；historical.any 双腿 0/1（断言「commit method is removed」需先引用 OffscreenCanvasRenderingContext2D 本体再断言方法缺——runner 全局缺该接口本体引用即抛；.window.js 变体 1/1 过＝两文件断言面不同）；color 7 subs 颜色解析缺；subresource 5 subs 子资源加载计时缺。⑧ 门哨照常：face `44c400acb`（dom 流刀169）复演 08:59:38Z 起 probe HEALTHY 全页在飞；本提交触 testharness.rs 非门哨 qualify 面不白烧复演。⑨ **面位预期**：批三十一 +257／批三十二 +986／批三十三 +20（⑥b 勘误四修正；域分母 +90 不变）随 coverage 首次入读数 face 109,414 → 预期 ~110,677（以 CI 实测为准）。
**2026-11-29（晨）· 批三十三候选面定形＝worker lane 分母收口 18 键精确清单＋深层目录整枝漏扫坐实＋套件归属盲区勘误**：① **分母对齐勘误**：`/html/` 域 `.any.worker.html` 键总数实测 **58**（chrome 1,894 subs/1,870 过）——批三十一估 47 键口径有偏；本流批三十二实得 40 键 1,715 subs，余口 **18 键 177 subs/173 过**（腿产物键形 `.any.worker.js`→chrome `.any.worker.html` 差集实证，非先前估的 7 键）。② **套件归属盲区勘误（上笔初稿 A 簇翻案）**：`testharness_html_infra.rs` 实读——批九 infra 套件扫描根 `html/infrastructure` **整树递归**（非 syntax flat）且三车道含 DedicatedWorkerJs worker 腿＝infrastructure 4 键 145 subs **已在账**（批三十二 A/B 表「infra messagechannel.any.worker.js 115P/21F/1Precond 批四十九在账值」即其键形）；`testharness_html_semantics.rs` 实读——html-sem 套件 9 根含 `html/semantics/scripting-1` **整域递归**（仅 window 腿，无 worker 腿）＝microtasks/import-attributes 的 window 腿键已 claim；**真实 claim 面＝syntax 40＋infra 4＝44 键，真缺口 14 键**。③ **真缺口三簇**：**可接 8 键**＝microtasks worker 腿 3 键 3 subs（checkpoint-importScripts＋nothrow/throw-importScripts；static-import/evaluation-order-2/3 的 worker 键 chrome 分母无＝源形态分母本就不含）＋import-attributes worker 腿 1 键 3 subs＋canvas 3 文件（historical 1＋2d.getContext.options 1＋createImageBitmap-resolves-in-task 13，逐文件 curl @pin 31597693 200 实证；window 腿 .any.html 加成另计）＋refresh/subresource 2 subs（200@pin raw 复核）；**不接 6 键**＝COEP 3（多源隔离硬边界拍板①族）＋zero-settimeout（post-pin 漂移）＋atomics-wait-async（嵌套 worker engine 域挂账）＋imagedata-data-attribute（**404@pin curl 实证＝漂移不拉**，三分记账法兑现）。④ **面位下修**：初稿 650 subs 量化含已 claim 面（infra 根 537＋SAB 76＋microtasks/import-attributes window 腿）作废；批三十三真面位 **~47 subs**（worker 键 ~18＋canvas-context .html 14 页〔.worker.js 14 原生源 workers-compat 域挂账＝runner 无原生 .worker.js 枚举〕＋canvas 3 文件 window 加成 ~15）；**根因坐实**：syntax 通道 flat read_dir 非递归（testharness.rs 行 ~5177 头注）深层叶子须显式列根＝批八「depth-2 叶子整枝漏扫」同形，而 infra/html-sem 两套件递归先例在案——批三十三接线可循 html-sem 递归形或逐叶列根，倾向逐叶列根（面最小、分母逐键可对）。⑤ 门哨在岗照常：刀169 face 复演在飞（face 44c400acb 探针 HEALTHY 08:59:38Z 起），judge 待出。
**2026-11-29（深夜后）· DC-2 批三十二＝html worker lane 接入（40 键 1,715 subs 986P 首窗）＝批四 META 门迁腿级＋合成内联/globalThis 影子双修复**：① **接线**：`CorpusRunOptions.window_lane_by_meta`（默认关）＋枚举器 is_any_js 分支腿级分道（`workers_any_js_lane` 多行并集判定，worker-only 源不跑 window 腿）——批四 META 门自 `html_syntax_case_skipped` 迁出（勘误在案：skip 谓词先于腿分派，留原地连 worker 腿一并挡掉；`.window.js` 156 源零非 window META＝零既有键漂移）；`run_html_syntax_cases` 开 `worker_variants＋window_lane_by_meta`；idlharness.any.js carveout 移名门块前（首版误放名门后＝probe 暴露即修）。② **根因链**（idlharness worker 腿塌单 Fail → 805 subs 417P/388F）：v1 探针证三资产与 `fetch('/interfaces/html.idl')` worker 内全通；v2 证 `self !== globalThis`（bare `globalThis` 透传页面全局，shim worker 经 `with(self)` 包装）＋`globalThis.fetch_spec` 落 undefined——`_zwImportBodyPrefix` 为 `new Function` 函数作用域，顶层 `function` 声明不落全局（主脚本有 `_zwCollectTopLevelFunctionNames` 自挂补丁、importScripts 没有＝引擎缺口）→ idlharness.js `.map(globalThis.fetch_spec)` TypeError。**修复（runner 侧不动引擎）**：`synthesize_any_worker_source` META script 内联（读盘合成期，`apply_wpt_substitutions` 同源；读盘失败内联 throw 同 NetworkError 面）＋wrapper 头 `globalThis` 影子（非枚举）——内联使顶层声明进 wrapper 文本被既有体尾自挂 pass 挂上 self、影子使 `globalThis.fetch_spec` 解析 worker ctx，双机制协同实证（v3 探针：同步 test 体挂载前 undefined／promise_test 微任务体 Pass＝真实链不受挂载时机影响）。③ **A/B 零漂移**：HEAD 基线二进制（门哨 worktree 构建）对拍 infra messagechannel 115P/21F/1Precond 恒、workers/examples 逐 subtest 列表恒、atob 310P/70F×2 恒、invalid-content-type 100P×2 恒；四腿窗口腿成对读取恒（structured-clone 148P/3F/1Precond、queue-microtask 4P/1F、evil-spec TO 1 等）。④ **收账数字**（分片腿跑——满跑 2h 撞守卫墙 JSON 缓冲全丢＝教训：满跑墙按 CI 13,200s 校准或直接分片）：四腿 938 键 77,562 subs 66,389P；**worker 40 键 1,715 subs 986P**（dom 2/806/417＋webappapis 16/568/335＋semantics 15/255/234＋browsers 7/86/0）；分母对齐 chrome 40 键 1,717 subs／1,697 过＝**DC-3 新增分子 +986**；F/other 729 拆簇＝idlharness 接口存在性 388＋structured-clone 152（worker 全局缺 `structuredClone`，window 腿 148P 对照）＋origin/api 86（worker Origin 面全缺）＋atob 70＋module 族 ~20＋TO 3＋self-origin 1。⑤ **余口**：atomics-wait-async（嵌套 worker 命中 worker 执行面内容门——谓词注「语料零命中」已过时＝本键即命中，嵌套 worker 归 engine 域）＋refresh/subresource 目录不扫＋zero-settimeout post-pin 漂移＝批三十一估 47 键差 7 构成。⑥ **移交（workers-compat/engine 域三件）**：importScripts 顶层声明自挂补丁、worker `globalThis===self` 原生影子、自挂时机在 body 末（同步期不可见，spec 应 eval 即可见）。⑦ **面位预期**：批三十一 +257 与本批 +986 随批五十一 coverage 首次入读数 face 109,414 → 预期 ~110,657（以 CI 实测为准）。证据 [批三十二收账](evidence/2026-11-29-dc2-batch32-html-worker-lane.md)。
**2026-11-29（深夜后）· DC-2 批三十一＝html/semantics 根级两键接入＋自有通道「真缺口」post-pin 漂移审计翻案**：① **根级缺口成因**：html-sem 套件 9 扫描根（fetch 25）与 syntax 通道补簇（fetch 59）都只拉/扫子目录，`html/semantics/` 根级计分文件从未入语料——interfaces.html（438 子测试，chrome 过 432）＋rellist-feature-detection.html（4，chrome 全过）共 442 subs 零认领（防跨套件重复计账核证：根级两键任何套件均未跑）。② **接线四件**：fetch 脚本 64（显式单文件三拉：两页＋页内 helper interfaces.js——根级 helper 同样此前未拉）；`HTML_SYNTAX_CORPUS_SUBDIRS` 加收 `html/semantics` 根（flat 扫描仅取根下 .html，interfaces.js 非 .any.js/.window.js 不入账）；Makefile 新目标 `fetch-wpt-html-semantics-root` 挂入 `testharness-html-syntax` 依赖与 `.PHONY`；ci-shards.yml syntax-dom 分片 fetch 行追加。③ **验证**（warm target build 51.2s rc=0＋fmt 零 diff；FILTER 定向 test-guard 6G/8G/600s 两跑）：interfaces.html 恰 1 页 438 subs＝**257P/181F**（F 簇：useParser 137/146＝**DOMParser 文档元素不挂 HTML 接口原型**〔`[object Object]`，engine 域挂账〕＋useNS/createElement 各 22＝废弃名 HTMLUnknownElement 映射缺项）；rellist 4/4 F＝relList 反射/SameObject/supports 未实现。④ **「真缺口」判读翻案**：变体归一后 webappapis/infrastructure/browsers「本地缺失」16 文件/123 subs 候选逐文件 curl 双 revision 核证＝**全部 404@pin 31597693 / 200@run 67903cd58b**＝全数为上游 post-pin 新增，已在拍板① 3,705 扣除内——**pin 纪律不拉，本批零 webappapis/infra/browsers 补档**（早前判读未核 pin 存在性，勘误在案）；随附：拍板①所引三方核账证据档属 evidence/ 本地惯例不入库且本机缺失——3,705 口径以拍板①文字与本批逐文件 curl 自证为准。⑤ **移交注记**：9 根内缺失叶 ~289 文件归 html-semantics-compat 流（**拉前先核 pin 存在性**＝404 即漂移不拉）；named-access 3 文件 38 subs 归 dom 流（批五既定）；engine 域挂账三件（DOMParser 接口链/relList 族/HTMLUnknownElement 映射）。⑥ **面位预期**：随批五十一 coverage 首次入读数 face 109,414 → 预期 109,671（＋257，分母 +442；以 CI 实测为准），距验收线 ≥148,391 余 ~38,720。证据 [批三十一收账](evidence/2026-11-29-dc2-batch31-semantics-root-files-and-postpin-gap-audit.md)。
**2026-11-29（晚）· 批五十灾损收账＝骑墙翻沿证伪→判读盲区定谳→合成探针 bisect 定谳刀80＝dom 流刀80b/c 自修复落库→tip 探针 HEALTHY 但复演揭 tempo 刀㊼ 仍活→B51 门哨 v2 两段制挂岗**：① **CI 灾损**（run 46179690638 failure）：167 jsons retrydl 收齐，ab49.py 对 b47＝总 P 1,925,363→1,381,414（**−543,949**）；毒 artifact 两件（mb-decode shard 7200s 墙杀 360,431→0〔b49 同 shard 健康〕；builtins 对被 **b47 侧空 artifact** 成对排除——不可解析者是 b47 旧墙 9000s 时代 wall 杀形〔失败 job 139360419814 在档〕，**b50 builtins 实健康 23,508 subs**，初判「b50 侧不可解析」订正；批五十一 A/B builtins 对仍将被 b47 空侧排除，改对 b50 builtins 比对）；er0-er10 全灭 −85k、dom 56,987→6,261、selection 48,910→8,422、web-components −9,885、html-syntax −557P/+3,354F；aggregate latch 拒快照＝face 读数持批四十六 109,414。② **归因订正**：「骑墙翻沿幸运满形」证伪——b50-judge.py 只看形态（subs≥8884＋零塌缩），刀80 功能破坏使 setup 即抛→用例速败→subs 反而满形 9,709→形态 PASS 误发；replay-6eb3df80f.json 全 Fail 在档＝**judge 必须含通过率**（b50 教训主项）。③ **bisect 定谳**：合成探针页（multitest 骨架＋tests.js 池＋browserTests.slice(0,2)，1s/面）双向自证（健康 33 Pass／刀80 面 33 setup throws，TypeError 签名逐字同 CI）→窗口 `ae34a8fa1..6eb3df80f` 238 commits 二分 7 点（pos119/179/209/224/232 全 HEALTHY→tip BROKEN）＝**单刀 `6eb3df80f`（刀80 IDL 接口原型面系统性挂载）**；机理证据：cloneNode(true) 产出**无属性残形**（meta 丢 charset、div 丢 id、#test-container 整枝缺失）＋clone 后 live 树退化（innerHTML→""、[contenteditable] 属性选择器匹配→0、childElementCount 恒 2）＝part16-idl-proto 属性/操作路由转发劫持属性内部路径嫌疑；暖 target 单点 build ~2min＝bisect 全程 ~15min。④ **交接闭环兑现**：dom 流 canonical/smoke 电池自行捕获（s834「伤亡窗双面塌方＝bridge GONE=213＋corpus −367 键蒸发」），落 **刀80b `7f0e7c59c`（路由转发委托自环修复）＋刀80c `157ca1c84`（补装门 routed 占位透明）**＋s835 伤亡窗闭合收账＝run-rules #10 移交成立，本流零代修。⑤ **tip 实弹双段＋断崖机理定谳**：`c9a9e4d78` 探针 HEALTHY（33 Pass/0 throws）→全页复演 58min＝**tempo 刀㊼ 形仍在**（subs=4,006/pass=3,998/ratio=0.998＋塌缩页 6〔4001-5000 起每页恰 1 sub＝前 4 页 4×1,000 满后硬断崖，订正旧读「7001-8000 起」〕）→judge v2 FAIL＝批五十一不可发，**发射卡点唯一归 tempo 刀㊼ `347774e88`**（修复笔仍待 dom 流）。**断崖机理（移交证据）**：塌缩起点＝全局 subtest ~4,001（≈257 case 串行后）；断崖域用例 slice(250,260) 单页隔离探针 1.5s 全绿（195 Pass，c9a9e4d78 面）＝**用例内容无关、单页不复现**；**单页判别探针定谳（11-29 深夜）**：`zw-cliff-onepage`（slice(0,350)＝case 0-349 全域，实测 6,783 subs，含断崖域 createlink 簇 subs idx 4,480-5,119）单 load 3m44s 完跑**全 6,783 Pass**（~3.3s/100 subs；ZW_SCRIPT_TIMEOUT_MS 提至 1h 防 300s 吞吐墙毁判读，探针页自带配方 /tmp/batch51/pwd/…/zw-cliff-onepage.html）——断崖与 tempo 退化在单 load 内全程不出现，而串行 10 页同域 ~30s/100 subs（每页 ~300s 贴墙）＋load 5 起 setup 即崩（declared 0）＝**崩崖与慢速都随 load 数走、不随 sub/case 数走＝跨 navigation 引擎态累积定谳**（单页 0 F vs 串行页 1-4 同域 2 F 属次要疑点〔flaky/variant 机差〕不改主判）；移交 dom 流审计＝`347774e88` 解析视图 context 激活路径 **per-navigation 持留态**（context/registry/缓存按 load 键控未释放；定位第 5 次 navigation 后 setup 链首雷）。⑥ **B51 门哨 v2 挂岗**（/tmp/batch51/，12h 窗至 09:46Z；窗内重启换 PID 以 gate.log armed 行为准）：两段制（合成探针 ~2.5min 破即拒→跳过 ~50min 复演）＋judge v2 形态＋**通过率 ≥0.9** 双门＋qualify 扩 `js_dom_shim/part16-*|part03|part05` 路径＋标题关键词 parentNode/IDL/原型/cloneNode/editing/execCommand＋**docs-only 窗预检跳过**（`git diff --name-only cur new` 除 docs/CHANGELOG 外零触面→直进 cursor 不建不复演＝防本流收账提交标题 tempo 关键词误 qualifying 白烧 ~1h 复演）；批五十一发射＋五件套（waiter/autodl/failarch/shas-gated/finalarch，路径已换 batch51）沿 b50 配方；探针页 scratch /tmp/batch51/pwd（符号链接子树自足）。⑦ 下一步＝tempo 修复笔落库→门哨自动双段→批五十一发射→下轮收账 A/B 对 b47；旧笔「CI A/B 定谳判据」段作废（批五十已无复原可判，failure 直接收账）。

**2026-11-29 · B50 门哨实弹全链首演走通＝PASS 满形→自动发射批五十（run 46179690638）→哨退役＝但窗内无修复笔，PASS 归因 fix-vs-flip 待 CI A/B 定谳（核心挂账）**：哨 18:18:19Z 捕静默窗起首次实弹（face `6eb3df80f`）：warm build 58.7s rc=0→md5 双门过（`b1876dd04c` ≠culprit≠前次）→全页复演 ~50min rc=1（runner 非 Pass 即 1 设计）→**形态判读 PASS＝pages=10 subs=9,709／满页 9／塌缩页 0／尾页 9001-last=709**（判据 ≥8,884＋零塌缩全达）→自动 dispatch（pull→weekly.yml `-f run_wptfyi_coverage=true`→**run 46179690638** 19:09:34Z queued，HEAD `a0fd40e9f`）→五件套 nohup 挂接→哨 exit 0 退役＝自动化配方全链首演成功。**归因未定**：发射窗 `5520d28ab..a0fd40e9f` 码刀恰四笔＝刀157（css js_dom_bridge/computed_style+cssa_registry）＋刀80（IDL 原型挂载 js_dom_bridge.rs +18 路由，非回退）＋刀158/159（css @container/@function）——**无一是解析视图刀㊼ `347774e88` 的修复笔**（元凶触碰面 js_dom_bridge.rs/callbacks.rs/part03/part13 无回退形），且 bisect 期 culprit 面全页复演 3/3 崩形（4,634/4,501/4,581）→本地 PASS 高概率＝机制笔已录的骑墙翻沿幸运满形（翻落随机翻沿非确定性阈值）；css 刀157-159 mixins 域改动间接回补 tempo 未能排除，待证。**CI A/B 定谳判据（下轮收账适用）**：批五十 er0-er8/css-fonts/web-components 对健康对照（批四十七 b47→b48 同套件全健康面）——**复原≈真修复兑现→DC-3 快照对账**（验收线 ≥148,391，face 基线持批四十六 109,414）；**仍截断（er0 −4,971 量级签名）＝翻沿定谳→快照照写但 face 读数回吐属预期噪声→按 B50 配方重臂门哨续等真修复笔**（重置 DEADLINE/CURSOR 即可；可选优化＝qualify 收窄排除 css mixins 域刀面，刀157 实证 css 刀触 js_dom_bridge/ 会白烧 ~1h 复演，不强制）。飞书订正通知已发（门哨原 PASS 通知「节奏回归面已恢复」表述过早）。**【同日晚订正：翻沿假设证伪，PASS 实为判读盲区＋刀80 功能破坏，见上新笔】**

**2026-11-29 · B50 门哨首捕获＝css 流刀157 Q_PATH 真命中非误报＝未修复面逐刀 FAIL 复演属设计内自愈（读判据课）**：哨 17:38Z/17:48Z/17:58Z 三 tick 捕获 window `5520d28ab..98871af44` 内 `33b83e114`（fix(css) 刀157 shadow @keyframes：触 `js_dom_bridge/computed_style.rs`＋`cssa_registry.rs`＝Q_PATH 真命中；busy 守卫让位于对端 R95000 收账批，后续实弹见上笔）。**读判据课（下轮 session 适用）**：css 流刀也触 js_dom_bridge/（刀157 实证；刀158 @container 条件域 WIP 同域候选）→ 修复未落时哨会对每笔此类刀 face 做预期 FAIL 复演：FAIL 通知 4h 节流、判读全落盘、FAIL 后游标前推续守望——**gate.log 的 css 面 FAIL ≠ 修复失败信号；解除持扣唯一判据＝VERDICT PASS（满形 ≥8,884 subs 且零塌缩页 ≤5）**；BUILD_FAIL/瞬败 face 跳过由下一 qualify 窗自愈。发射链 sanity 已核：test-guard／V8 archive／warm target 在位，ci-shards 墙贴 19800/340 仅动 builtins 块（euckr 19800/350 系既有非误伤），b50-dispatch 五件套脚本核查通过。升级拍板仍零回复（~15h），不重复打扰。

**2026-11-29 · B50 门哨挂起＝等修复窗自治化＝修复落树→自动复演满形→自动解除持扣发批五十**：升级拍板 ~14h 无回复、dom 流持续自磨 css-animation 队列，等待窗不再烧 session 轮询——**B50 门哨**（`/tmp/batch50/b50-gate.sh`，nohup 脱离，存活查 `pgrep -af b50-gate`＋HEARTBEAT，12h 自限窗至 ~04:59Z（11-29，重臂时刷新））复刻批四十九 bisect 配方自动化默认路径（归属不越 run-rules #10，仍由 dom 流修）：每 600s fetch origin main，**qualify**＝diff 触 `js_dom_shim/part13-sanitizer.js`｜`js_dom_bridge.rs`｜`js_dom_bridge/`（收窄两轮：①排除 `js_dom_bridge_tests*` 钉测面＝cfg(test) 不入 runner 二进制，防 css 流刀+钉测提交白烧构建，刀156 实证；②排除 `js_dom_shim/` 泛前缀——part03.js 与 dom 流 animation 队列共面，泛匹配会把 dom 每笔 animation 码刀逐刀拉进 ~1h 复演并占机扰其电池判读，刀78 实证排除正确；修复仅触 part03 时靠标题关键词＋dom master 认领扫描兜底）或 commit 标题含 节奏|tempo|解析视图|提速|perf|性能 或 dom master.md 新增行含 节奏|tempo|解析视图（docs-only 仅推 cursor 零复演；终版 dry-run 五点核证：元凶刀 347774e88＝Q_PATH、刀78/刀152/刀156css＝排除、刀147提速＝Q_PATH 属回归面族〔本触 bridge 面，md5 去重兜底〕）；qualify 命中→**busy 守卫**（他流 cargo/rustc/runner 在飞即让位顺延）→worktree release 构建（systemd 24G/1800s＋RUSTY_V8_ARCHIVE＋warm target `/tmp/batch48/target-head`）→**md5 双门**（＝culprit `f6aadd8c542756` 跳过＝回归必在；＝上次复演跳过＝同面去重）→全页复演（test-guard 6G/8G/5400s，ZW_SCRIPT_TIMEOUT_MS=300000/ZW_CORPUS_CASE_TIMEOUT_SECS=3600）→**形态学判读**（`b50-judge.py`：subs ≥8,884 且零塌缩页(≤5)＝PASS；<7,000＝FAIL；中间带＝FAIL 保守；看形态不锚值承机制笔纪律；**已对批四十九存档双面验证**＝bisect2 满形 9,564→PASS/exit0、bisect3 崩形 4,634→FAIL/exit3，塌缩页=5 与首塌页 ?4001-5000 提取同录）→PASS 即自动 `b50-dispatch.sh`（先决＝树净＋无 coverage 在飞；pull→`gh workflow run weekly.yml -f run_wptfyi_coverage=true`→RUNID→waiter/autodl/failarch/shas-gated/finalarch 五件套 sed 换装 batch50 挂接）→FAIL 则记账续守望（**FAIL 飞书通知 4h 节流**＝FAIL_NOTIFY_F：dom 流逐刀落 shim 时未修复面会逐刀 FAIL 复演，通知不刷屏、判读仍全量落盘）。判读/状态全落 `/tmp/batch50/`（VERDICT/judge-*/replay-*/STAGE/HEARTBEAT/gate.log）；退役协议＝12h 窗满写 REARM_NEEDED＋飞书，下轮 session 读本笔重臂（重置 DEADLINE/CURSOR 即可；脚本改动须先停哨再编辑＝bash 增量读取）。failures 三防＝notify 硬超时 30s／checkout 瞬败不推 cursor／dispatch 连败 3 次转 DISPATCH_GIVEUP 交人工。飞书已通知用户（含②授权直修快捷路径：回复即下轮按已录配方直修）＋协调频道指针。

**2026-11-28 · 等修复窗机制判读＝串行节奏劣化放大＝骑墙翻落非确定性阈值＝复现纪律入账**：等待窗（三信号核过＝无 dom 修复刀〔刀64-68 皆无解析视图面交集，rebase 后刀69 `e46c2aa14` query.rs/part04/06 亦零交集〕、dom master 无认领笔、升级 ~3.5h 无用户回复）以 bisect 存活二进制做只读 A/B 探针（bisect2 face `0cdf68303` vs bisect3 face `347774e88`，test-guard 6G/8G 全包裹；探针文件已清场）。五证据：① **隔离操作微基准**（11 相位：innerHTML/insertAdjacentHTML/样式风暴/table/textarea/execCommand delete|formatblock|insertparagraph|forwarddelete/cloneNode/queryCommand）＝culprit 面全相位等于或更快（D 837 vs 1133、E 1450 vs 2248 ms）＝单操作变慢排除；② **新进程单 case**（?4001-5000 1000 subs）＝两 face 均 ≤120s 满形完跑＝崩塌需同进程先序 case；③ **全页串行**（bisect 存档）＝bisect2 满形 9,564 vs bisect3 页 5 截断 629＋页 6-10 各 1 Fail 占位「declared tests: 0」＝setup 期即挂；④ **剂量-响应 mt2 两变体**＝n=1 时 culprit 11min vs healthy 7min44s（对照新进程基线 ~≤120s/case）＝先序 1 case 拉低 tempo ~2-3×、culprit 再高 ~1.5-1.6×，RSS 两面同量级锯齿（非显存账面差异）；⑤ **同剂量对照 mt5**＝culprit 面同 n=4 剂量 **26.8min 完跑 4,998**（仅 ?2001-3000 既有 2 F＝与 healthy 面恒同）＝与 bisect3 截断 629 同面同剂量两读＝**tempo 骑在 300s 墙沿，翻落是随机翻沿非确定性阈值**（快速复现配方主张作废）。**定性**：两面共有结构性串行节奏劣化（healthy 后段页亦 ~300s 贴墙沿运行＝50min/10 页恒等墙钟直证），元凶刀放大 ~1.5-1.6× 推 editing 页过沿＝CI 机更慢更载故成簇确定性截断（er*/fonts/web-components 同机制）。**复现纪律移交**：小页面/新进程单 case 不复现，修复验证必须串行多 case 全页复演；截断点数字逐次漂移属预期（629/576/634），判读看形态学（满形/截断形＋setup 占位）不锚具体值；修复验证口径不变（全页 ≥8,884 subs 满形）。证据：[机制探针判读](evidence/2026-11-28-editing-rhythm-poisoning-mechanism-probes.md)（探针 json/log 存 /tmp/batch49/）。**redispatch 持扣不变**；飞书指针已发协调频道。

**2026-11-28 · bisect 点 3 定谳＝元凶单刀 `347774e88`（解析视图 context 激活，wptfyi-dom 刀㊼）＝移交 owning stream**：点 3 面 `347774e88`（wt3）00:55:18Z 完跑 rc=1＝**崩形 4,634 subs**（?1-4000 满页→?4001-5000=634 起后段塌 1，回归形同构）＝四点链 `049291a67` 8,884 满形→`0cdf68303` 9,564 满形（k147 系提速旁证）→**`347774e88` 4,634 崩形**→`5fed0f2d4` 4,501 崩形＝**回归恰在解析视图刀落点引入，k148/k149/CE hooks 全链洗清**。移交要点：① 节奏回归＝DOM/style 变更密集套件族全中（er* −24,302/fonts/web-components，multitest 页撞 300s script 墙后段塌缩），元凶刀自称 san 电池 +10P（739→749）无 edit 侧回归观测＝其判据面盲区；② html-syntax innertext white-space 翻面簇（F +183）疑同刀 knock-on（继承 white-space 计算值序列化漂移），修复后应以批五十 A/B 复核归零；③ 修复验证口径＝修复面本地 `editing/run/multitest.html` 全页复演回 ≥8,884 subs 满形（bisect 探针配方可复用：RUSTY_V8_ARCHIVE＋systemd 24G/1800s build cap＋build rc 门＋md5≠前点双门＋test-guard 6G/8G/90min）。**bisect 三点闭环收工**（wt/wt2/wt3 探针树清理），单写者判读窗交回。飞书已通知（om_x100b7f96d537b0a4df0f195f372ea8d）。

**2026-11-28 · bisect 点 2 判读＝FULL＝culprit 窗收窄至恰两刀＋点 3 单刀定谳在飞**：点 2 面 `0cdf68303`（san hooks，wt2，判读窗承点 1 笔让位）00:03:15Z 完跑 rc=1＝**满形 9,564 subs**（?1-9000 全满页→尾 564；比批四十八 face 8,884 还多 680＝k147/k147⑤/刀②b/san hooks 四刀无回归且 k147 sheet 缓存系反而提速）→ **culprit ∈ {解析视图 `347774e88`，k148 `5fed0f2d4`} 恰两刀**。**点 3＝`347774e88` 单刀定谳已臂**（pid 2074460，wt3 分树，同配方 build rc 门＋md5≠点 2 二进制＋test-guard 6G/8G/90min，~01:05Z 判读）：崩形→**解析视图刀＝节奏回归元凶（wptfyi-dom 线）**，满形→**k148 刀＝元凶（wptfyi-css 线）**。旁证：innertext white-space 翻面簇（pre/pre-line/pre-wrap P 79→49/32→20＝继承 white-space 计算值序列化漂移，见深判读二轮②）两刀皆在 style/解析路径上，点 3 定谳后随元凶归属一并移交。

**2026-11-28 · 批四十九深判读二轮＝截断簇定性翻案＝face 节奏回归非 runner 变慢＝culprit 窗锁定 8 笔 engine 码刀（html-semantics-compat 流）＋builtins 墙贴已改＝redispatch 持扣**：上一笔「runner 近月变慢同源」读法被三件证据推翻——① **本地双面复演**（同 runner 代、ZW_SCRIPT_TIMEOUT_MS=300000/ZW_CORPUS_CASE_TIMEOUT_SECS=3600、test-guard 包裹、editing/run/multitest.html 全 range 面）：现面 `8dfdeb851` 4,581 subs（?1-4000 满页→?4001-5000=576→?5001-9001+ 崩 1，页序后段塌缩＝回归形）vs face `049291a67`（批四十八 gate 二证面）**8,884 subs**（?1-8000 满页→?8001-9000=319→尾 565，近满形）＝同 runner 双面 ~2× 分差＝**回归在 face 不在 runner**；两面墙钟均 ~50min（崩形页撞 300s script 墙与满形快页相抵）。② **A/B 批四十七→批四十九**（run47 vs run49，毒行 builtins 剔除，b47→b48 同套件全健康对照）：er0-er8 P **−24,302**（er0 −4,971/er2 −5,424/er1 −4,900…，subs −24,625，F 多腿塌缩＝纯截断）＋**css-fonts P −642**（subs −574＋F +67＝截断带小翻面）＋**web-components P −998**（subs −1,192，F −196＝纯截断败尾被切）＋**html-syntax P −150（F +183 TO −2 subs +31＝subs 反增＝真翻面簇非截断）**＝节奏回归打 DOM/style 变更密集全族（editing/fonts/web-components），html-syntax 另挂行为变化小簇待 owning stream 判。③ **culprit 窗**＝`049291a67..ae34a8fa1` 27 笔恰 **8 笔 engine 码刀**：k147 `68138c0e1`＋k147⑤ `381870fab`（sheet 缓存换代失效谓词）＋刀②b `e19a672e0`＋san SVG hooks `0cdf68303`＋解析视图 `347774e88`＋k148 `5fed0f2d4`（STYLE owner sheet 生命周期）＋CE hooks `5ff02c7bd`＋k149 `5c38220cc`（父链 recompute）＝主嫌 **css-mixins 失效链 k147/k148/k149＋CE 钩子族**（style-mutation 密集套件全中指向失效重算路径）；全数 html-semantics-compat 流码刀〔归属勘误见 bisect 点 1 笔＝实为 wptfyi-css ×3＋wptfyi-dom ×3〕，按 run-rules #10 归属裁定，本流不硬修。**CI 墙贴已改**（tests/wpt-runner/ci-shards.yml，同日提交）：test262-builtins `time_limit 9000→19800`（证据链＝健康代 CI 实测 6,670–8,038s〔run 45494445571/45517085385/45536569566〕→批四十九带修复恰 9000s 死于守卫无内存行→本地同语料修复后实测 12,522s＝旧墙按健康代标定已不够；19800＝GH job 静态顶 360min 扣 setup 余量，上限非预留超配零成本）＋`job_timeout 240→340`（< 既有最大 350）；language/misc 完跑不动。**redispatch 持扣**＝现面 dispatch 仍复现截断簇（er*/fonts/web-components 同翻），待面回归修复＋本地复演满形后发批五十；DC-3 快照持批四十六 109,414，验收线 ≥148,391 不变。

**2026-11-28 · 双实例碰头记录＋墙贴订正**：上会话（47632c94）截断后未退出，与本轮新会话并行共树工作约 7 分钟；本地 06:21:53（22:21:53Z）上会话将本轮已暂存的两文件内容抢先 commit＋push（`b950126be`，内容经独立 pre-commit-guard 扫描 PASS）。订正：该提交标题写 `9000→16200`，实际入库为 `time_limit 19800 / job_timeout 340`（内容正确、标题数字过时，以 diff 与上文证据链为准）；后续本流按单写者纪律收敛——谁持有 bisect 判读窗谁写下一笔，避免再次共树双写。

**2026-11-28 · bisect 点 1 判读＝CASCADE＝culprit 窗收窄至 6 刀＋归属勘误＋点 2 在飞**：点 1 面 `5fed0f2d4`（k148）全页复演 4,501 subs（?1-4000 满页→?4001-5000=496→?5001-9001+ 崩 1，23:06:58Z 完跑）＝崩形同 repro2 → culprit ∈ {k147 `68138c0e1`、刀②b `e19a672e0`、k147⑤ `381870fab`、san SVG hooks `0cdf68303`、解析视图 `347774e88`、k148 `5fed0f2d4`}，CE hooks/k149 两刀**洗清出局**。**归属勘误**：6 刀实为 **wptfyi-css ×3**（k147/k147⑤/k148）＋**wptfyi-dom ×3**（刀②b/san hooks/解析视图），深判读二轮「全数 html-semantics-compat 流」读法订正（按各刀收账笔 label 归属）。**点 2 由对端会话持有判读窗**（`bisect-wt2` 面 `0cdf68303` 全页探针 23:13:01Z 起跑，ETA ~24:03Z；本会话让位只记账）：崩形→culprit ∈ 前 4 刀（点 3 中点 `381870fab`），满形→culprit ∈ {`347774e88`, k148}（点 3 `347774e88` 定谳）。**工具课（后续探针免踩）**：runner filter 只匹配 corpus 文件相对路径（`testharness_editing_corpus.rs` 的 `relative.contains(part)`），`?4001-5000` query 形式作 filter＝零用例 rc=1 空 json——multitest 单变体不可经 CLI 单选，bisect 探针只能全页 ~50min/点（通用点脚本 `/tmp/batch49/bisect-point.sh`；不得给 runner 加变体过滤来提速＝旧面构建无此特性且污染 face 纯度）。

**2026-11-28 · 批四十九收账（本流接管）＝run 46040008041 concluded failure（19:47:50Z，2h35m）＝CI 墙钟预算问题非回归**：败相定性（failed job log 直读）——test262-builtins 分片 test-guard「超时 (9000s) 杀进程树」（17:17:17Z→19:47:18Z 整 150min）→「testharness-test262 无 JSON 输出」exit 1＝**无 内存超限 行＝气球修复在 CI 持住**（对照本地同语料 16200s 墙内 208.7min 完跑）；aggregate 连带败（builtins 缺 JSON）；全 run 仅此 2 败，52+ 分片健全。五哨兵自然收兵（RUN_DONE 19:48:44Z→failarch 归档两份失败 log＋INDEX）。**A/B（166 套件 vs 批四十六 run46，毒行剔除）**：总 P −46,457 拆解＝毒行 test262-builtins −23,079（0 字节 json，CI 超时无数据）＋**editing-run er0-er8 截断簇 −23,551**（subs 减半形：er0 9,212→4,540 等，runner 撞分片时间预算写部分 json）＝与 builtins 杀同源（runner 近月变慢，9000s 预算全面吃紧）＋余健康面净 **+173**。**刀面正面兑现**：**trusted-types P 1,671→2,203（+532）F 347→2 TO 64→17**＝刀㊺ TT 池域＋刀㊺b 预导航＋刀㊽b＋js_dom_shim TT 族满账（F 近归零）；**css-mixins 158→506（+348）F 362→16**＝k129+k147+k149 链满账；css-color +47／css-conditional +18／css-animations +5／cascade +5／forms +5／csp +4／anchor-position +3 等 31 套件正向；**workers 696→697（+1）F 12→11＝唯一差异 SharedWorker exposure F→P 已知单键**（workers 判据持续成立）。**DC-3 快照未落**（aggregate 败＝环比门拒写）＝face 持批四十六 109,414（净 +38,318）；验收线 ≥148,391（拍板①校准）待下批。**候选（供拍板，未实施）**：weekly.yml test262-builtins 分片 tl 9000s→16200s 或大分片拆分（er*/builtins/fonts/web-components 同预算吃紧）；19:56:30Z run 46060173541（sha 2f2904088，20 jobs）＝常规周报路径 success 非 coverage 重跑。html 流 17:14:41Z 发射笔后静默 ~4h44m，收账由本流（守门流）接管落笔。

**2026-11-27 · 门二十一演判读＝CLEAN 二证确立＝批四十九 coverage 已发射（run 46040008041）**：二十一演 face `049291a67`（对端刀② `87b57bb69` 在面）13:30:52Z 起跑 16200s 墙，16:59:23Z 完跑 3h28min30s＝rc=1（runner 非 Pass 即 1 设计）peak 2,593,204 KB json 11,851,067B＝**51,913P/1,190F/59TO 全量 53,162 页，P/F/TO 三键与二十演逐字同值**＝刀② 面 test262 零回归；workers 腿 175 files 696P／TO-F-wobble=0／other_diff=1 单键恒持（SharedWorker exposure F→P）＝与二十演合成**二连完跑二证**（链判据 CLEAN=rc∈{0,1}+json 可解析+peak<5.5GiB 原生直出 `VERDICT=CLEAN JSON=COMPLETE`）＝十八连贴帽带正式关账。哨按 pid 973708 停（20:00Z 帽线前退役）＋其在飞 run 臂（face `ae34a8fa1`）soak 段按 pid 1456029 同停＝二证后门使命完成不再接岗新演；run 证据 `.run21` 快照留档（t262 json/time＋workers 三件）。**17:12:41Z `dispatch49.sh` 发射 weekly.yml `-f run_wptfyi_coverage=true`＝run 46040008041**（HEAD `ae34a8fa1`，17:12:44Z in_progress）→`RUNID.txt`；waiter/autodl(内联 retrydl)/failarch/shas-gated/finalarch 五件套 nohup 绝对路径脱离（pid 1507400-1507404 ps 核对，旧 sentinel 预清）。**收账窗＝下轮**：coverage 完跑→RUN_DONE→autodl 落 run49（≥165 json）→shas/finalarch→DC-3 快照对账（验收线 ≥148,391／净增 ≥77,295，口径见下表拍板①）。飞书已通知。

**2026-11-27 · 用户批量拍板口径同步与三方核账落定**（详见 [zero-web/master.md](../zero-web/master.md) 同日批复表及 [三方互斥核账证据](../wptfyi-dom/evidence/2026-11-27-wpt-rev-pin-drift-audit-and-dc3-calibration.md)）：① **`WPT_REV` 裁决选 B（已核账勘误）**——本周期维持当前 pin（`31597693`）不动，经 `pin 31597693` 完整 GitHub 树核账，真实互斥 `post_pin` 漂移为 **3,705 项**（962 文件；勘误批十九 15,429S 口径——七簇与 `wide-gamut-canvas` 在 pin 内均真实存在，批十九误将 `in_pin_uncovered` 14,067 项大部归入漂移），Chrome `pin` 内上限 `151,503` 已低于原线；**严格仅扣真实漂移的 DC-3 校准验收线定为 ≥ 148,391 项通过**（净增 ≥ 77,295），同时诚实单列 `pin` 内三类非单文档硬边界 **5,660 项**（`worker/shadowrealm` 2,443 + `manual` 2,144 + 多源隔离五簇 1,073，Chrome 5,404，对应单文档 Chrome 上限约 146,099，待快照解冻后按实测进展复议，不借错误漂移数降标）；待主力冲刺收官后再跨流窗口统一 bump。② **`test262-builtins` 6 GiB 内存帽卡点督办已落地验证**——对端 `wptfyi-dom` 已定谳并修复根因（`70f04eb1b`，非 TT/CSP 链，系 `_zwAsciiLower` / `_zwTtAsciiLower` 全局正则撞 `RegExp.prototype.exec` 覆写进入无限分配；全量 `test/built-ins` 验证 `23,065P/393F`、峰值 RSS `648 MB`，见 `4974ee5df`），本流十九演穿越 18 连贴帽带（`58cb7f51c`），二十演已在 `16200s` 墙内 3h29min 完跑全量 `53,162` 页（峰值 RSS `2.59 GB`，`79d29e4d7`），正待二十一演二证窗确认 CLEAN 后发射批四十九。

**2026-11-26 · DC-3 批四十八收账（run 45658084700 concluded
failure，attempt-1 无 rerun）**：**net 分片 SUCCESS**＝batch47
肇事#1 被对端 b3fab8330 修复兑现；**test262-builtins 贴帽击杀
第三演**（6,309,664 KB>6 GiB 帽差 0.29%，三演全 <0.7% 贴帽带
＝确定性）→毒 JSON 二连→aggregate exit 3 拒写快照二连
（third_party 51907→28,831 同数字逐字重演）＝**快照未落，html
face 读数持批四十六 109,414（净 +38,318 余 42,682）**。A/B 健
全面 +1,614（css-mixins 158→476 +318＝k112+k113+k117..k128
十四刀链满账／TT 1,671→1,886 +215＝四刀归零精确兑现／gethtml
3,801→4,186 +385 大回位／css-values +47 逐字；负面带 css-color
−46 镜像/dom-ranges −70 第 24 采样外穿/corner-shape −12）＝待
下批快照落账。**卡点**＝test262-builtins 内存回归归属对端 TT/CSP
链（b3fab8330 洗 workers 面未洗 test262 面；二分已定谳 culprit=
built-ins，s10k25返修~返修三g＋刀㉚ 均未解），本流不硬修。
**门判定（22:44Z）＝CAPKILL_BALLOON 门不开**：adf767f5b 面
~70min cap 击杀（6,297,236 KB）＝s10k25返修+刀㉗+刀㉘ 未解；
**门判定二演（02:45-02:50Z）＝CAPKILL_BALLOON 门不开**：v3 链
run-1 HEAD 重取 a842bf953（返修三g）~72.3min 击杀
6,370,364 KB＝返修三g 未解；**门判定三演（04:22-04:27Z）＝
CAPKILL_BALLOON 门不开**：run-2 HEAD 重取 2ea852d1c（返修三g＋
刀㉚ 在面）73.6min 击杀 6,344,380 KB＝六源同带
6.30-6.43GB（击杀点带 72.3-73.6min 漂移＝中途存活读数不作数，
唯完跑/cap-kill 可判）；workers 腿三演 SET-IDENTICAL；B46 平行
点按判据均未触发＝dispatch 不发＝批四十九窗再顺延＝快照持
109,414。
**门重探四演判读（06:43Z）＝CAPKILL_BALLOON 门不开（四连）**：
上会话 04:56Z 的 cde8a7bde 面在飞 26min 时刀㉜落树→停杀无判定；
05:25Z 重臂 b07f9a77f（arm），build 携本流 docs 笔 bdc8bcbff
（恒等形）→探针 ~73min 被 cap 击杀（6,317,064 KB）＝**六源同带
6.30-6.43GB**（CI 6,309,664／探针A 6,338,488／五臂 6,297,236／
二演 6,370,364／三演 6,344,380／四演 6,317,064；击杀点
~67-74min）＝刀㉗/㉘/㉘-B＋刀㉙＋s10k25返修~三g＋刀㉛/㉜ reactions
簇＋k140 全未解＝气球仍归对端 TT/CSP 链，本流不硬修；workers
SET-IDENTICAL 四连（175 files 696P）。face 后漂移＝k141
c734bfa4f（engine computed_style_cache＝css 语义刀，test262
built-ins 纯 JS 不触＝判读洗清形）＋docs-only 五笔＝无 TT/CSP
新笔不触发重演
（[四演证据](evidence/2026-11-26-dc3-batch49-gate-fourth-play-capkill-six-source-band.md)）。
**门重探五演判读（09:51Z）＝CAPKILL_BALLOON 门不开（五连）**：
哨 08:32:18Z 捕刀㉝（9413c0f16，js_dom_shim part01/part04＝TT
handle 域）→guarded ff-pull 后零间隙臂 run#4→探针 08:34:48Z 起跑
72.3min 贴帽击杀（6,400,124 KB）＝**七源同带 6.30-6.43GB**（六源
带＋五演 6,400,124，击杀点带内）＝刀㉝ TT 簇未解＝气球仍归对端
TT/CSP 链；workers SET-IDENTICAL 五连。run#4 在飞时刀㉞
（33809a5c6，shadow host 域码刀）落树→哨 09:52:05Z ff-pull
4d8a469b5 自动接岗 run#5（pid 3502218，面＝刀㉝+㉞）＝判读窗
~11:10Z。
**门重探六演判读（11:26Z）＝CAPKILL_BALLOON 门不开（六连）**：
run#5 soak 后 build 面 edeecaa7b（刀㉝+㉞ 码面＋docs 恒等形）rc=0
10:09:50Z→探针 72.3min 贴帽击杀（6,423,472 KB）＝**八源同带
6.30-6.43GB**（七源带＋六演 6,423,472，击杀点 ~72min 带内）＝刀㉝/
㉞ 均未解＝气球仍归对端 TT/CSP 链；workers SET-IDENTICAL 六连
（175 files 696P）。六演在飞时对端新码笔落树（刀㉟ CE
disconnected-callbacks＋刀㊱ CE 记账融合双键门＋PR#328
ZW_V8_MAX_SEMI_SPACE_MB 环境门控 V8 semi-space 笔，script-sandbox
域＝哨触发面）→哨 11:27:21Z ff-pull dde29c6cb 自动接岗 run#6
（pid 3630224，面＝刀㉟+㊱+semispace 笔）＝判读窗 ~13:00Z。
**门重探七演判读（13:00Z）＝CAPKILL_BALLOON 门不开（七连）**：
run#6 soak 后 build 面 f83eb8f3a（dde29c6cb 码面＝刀㉟+㊱+semispace
笔＋docs 恒等形）rc=0 11:43:50Z→探针 72.2min 贴帽击杀
（6,332,116 KB，12:56:03Z）＝**九源同带 6.30-6.43GB**（八源带＋七
演，击杀点带内）＝刀㉟/㊱ CE 域未解＋semispace 笔为 ZW_V8_MAX_
SEMI_SPACE_MB 环境门控（探针不带 env＝默认路径不变，无效应预
合）＝气球仍归对端 TT/CSP 链；workers SET-IDENTICAL 七连。七演在
飞时对端刀㊲（ac6341283，11:54:59Z 哨捕，js_dom_shim part02/03
快照文档 createElement 实体化＝TT 池 createHTMLDocument 域＝气球
归属域首个后续刀位）落树不在面→哨 13:02:36Z 链结后接岗遇
TREE_DIRTY/LAGGING（恰逢本流收账提交）保 pending→本流推送后
head==cur 自动臂 run#7。
**门重探八演判读（14:35Z）＝CAPKILL_BALLOON 门不开（八连）**：
run#7 soak 后 build 面 df2db2f4f（刀㊲ 码面＋docs 恒等形）rc=0
13:18:09Z→探针 73.1min 贴帽击杀（6,292,392 KB，14:31:18Z）＝
**十源同带 6.29-6.43GB**（九源带＋八演＝带新下缘，击杀点带内）＝
刀㊲ TT 池 createHTMLDocument 域未解＝气球仍归对端 TT/CSP 链；
workers SET-IDENTICAL 八连。八演在飞时对端刀㊴（29f40a997，
part03/04/05/06/part12-trusted-types＝TT 池域又一刀）落树不在面
→哨保 pending（链结后遇对端构建 busy 形自愈重试）＝系统静默后
自动臂 run#8（九演）。
**门重探九演判读（16:10Z）＝CAPKILL_BALLOON 门不开（九连）**：
run#8 soak 后 build 面 94ed02152（刀㊴ 码面＋docs 恒等形）rc=0
14:53:20Z→探针 72.5min 贴帽击杀（6,300,308 KB，16:05:52Z）＝
**十一源同带 6.29-6.43GB**（十源带＋九演，击杀点带内）＝刀㊴ TT
池域未解＝气球仍归对端 TT/CSP 链；workers SET-IDENTICAL 九连。
九演在飞时对端刀㊵（2c0c12aae insertAdjacentText 同步子视图脱 sel
门）＋刀㊶（ed2a526a3 eval(TrustedScript) 薄包装，触 part12＋
part14-trusted-sinks＝批四十七气球回归首候选域自气球起首笔）落树
不在面→哨 16:10:35Z 自动臂 run#9（十演，面 b0a861ee2）＝判读窗
~17:30Z。
**门重探十演判读（17:45Z）＝CAPKILL_BALLOON 门不开（十连）**：
run#9 soak 后 build 面 685e41b50（刀㊵/㊶ 码面＋docs 恒等形）rc=0
16:28:49Z→探针 72.5min 贴帽击杀（6,423,228 KB，17:41:18Z）＝
**十二源同带 6.29-6.43GB**（十一源带＋十演，击杀点带内）＝刀㊶
part14-trusted-sinks 首笔非修复＝气球仍归对端 TT/CSP 链；workers
SET-IDENTICAL 十连。十演在飞时对端刀㊷（5f4c2bf6b TT script 门序
三修正，再触 part03＋part14-trusted-sinks）落树不在面→哨
17:45:47Z 零间隙自动臂 run#10（十一演，面 8ff1477da）＝判读窗
~19:05Z。
**门重探十六演判读（02:54Z）＝CAPKILL_BALLOON 门不开（十六连）**：
run#15 build 面 6975f9f43（刀㊽b 码面＋本流收账 docs）rc=0 01:34:44Z→
探针 74.0min 贴帽击杀（6,343,012 KB，02:48:42Z）＝**十八源同带
6.29-6.46GB**（十七源带＋十六演，击杀点带内）＝刀㊽b 未解＝气球仍
归对端 TT/CSP 链；workers 比对仅剩已知差集单键恒持（SharedWorker
exposure F→P）。链结后哨零间隙自动臂 run#16（十七演，面 7c13d6148
＝对端双笔 01:02:45Z＋02:07:06Z webview.rs QUALIFYING_PEN＋CI
workflows 批＋本流收账 docs）＝判读窗 ~04:15Z。
**门重探十九演判读（09:28Z）＝FAIL_RC_124 墙钟形＝十八连贴帽带首次被穿越
（气球解冻候选）**：run#18 build 面 e27b8b51f（70f04eb1b 双刀码面＋docs
恒等形）rc=0 06:47:15Z→探针穿越 18 连击杀带（67-77.2min）**150min 无
内存击杀**→09:17:15Z 撞 9000s 墙钟 rc=124（peak=none json INCOMPLETE
＝time -v 未及写报告，非内存击杀）＝双刀（f634df5f2 part05＋70f04eb1b
part05/part12-trusted-types）奏效强证；但 CLEAN 判据（rc=0 peak<1GiB
json COMPLETE）未达＝墙钟成新约束（b46 对照基线亦 >77min 未完跑＝健
康全量本地本就 >2.5h，9000s 限额健康路径从未实测过）。**处置＝探针
墙钟 9000→16200s**（head/b46 两腿同步＋脚本内注记证据；气球复现仍会
~73min 触发 CAPKILL＝检出力不削弱）＝链结后哨捕第三刀 b9f4fe6c9
（part02.js，08:55:33Z QUALIFYING_PEN）零间隙自动臂 run#19（二十演，
面 5df950dd2）＝CAPKILL 判读仍 ~73min 带内；CLEAN 完跑窗最晚
~14:15Z。
**门重探十八演判读（06:33Z）＝CAPKILL_BALLOON 门不开（十八连）**：
run#17 build 面 f634df5f2（对端 fix(engine,cargo) 笔＝js_dom_shim
part05＋script-sandbox/webview Cargo.toml，05:04:43Z
QUALIFYING_PEN）rc=0 05:10:22Z→探针 73.6min 贴帽击杀（6,413,196 KB，
06:23:56Z）＝**二十源同带 6.29-6.46GB**（十九源带＋十八演，击杀点
带内）＝该刀未解＝气球仍归对端 TT/CSP 链；workers 比对仅剩已知差
集单键恒持（SharedWorker exposure F→P）。十八演在飞时对端第二刀
70f04eb1b（js_dom_shim part05＋part12-trusted-types，05:44:42Z
QUALIFYING_PEN）落树→哨 PENDING=1；链结后臂遇对端 kb309-H 批在飞
（busy 拒臂自保护）保 pending＝系统静默后自动臂 run#18（十九演）。
**门重探十七演判读（04:29Z）＝CAPKILL_BALLOON 门不开（十七连）**：
run#16 build 面 ef07db54b（对端双笔 01:02Z＋02:07Z webview.rs
QUALIFYING_PEN＋CI workflows 批＝7c13d6148 码面＋docs 恒等形）rc=0
03:10:49Z（57.3s 增量）→探针 73.4min 贴帽击杀（6,389,700 KB，
04:24:10Z）＝**十九源同带 6.29-6.46GB**（十八源带＋十七演，击杀点
带内）＝对端双笔 webview.rs 域未解＝气球仍归对端 TT/CSP 链；workers
比对仅剩已知差集单键恒持（SharedWorker exposure F→P）。十七演在飞
期间对端七笔（24524f5db→ce1d48855）全 docs/css/bridge-only 哨不
触发＝无新码刀＝run#17（十八演）待新笔接岗。
**门重探十五演判读（01:18Z）＝CAPKILL_BALLOON 门不开（十五连）**：
run#14 build 面 951d871c6（刀㊻+㊼ 码面＋本流收账 docs）rc=0
23:59:26Z→探针 73.6min 贴帽击杀（6,388,236 KB，01:13:00Z）＝**十七
源同带 6.29-6.46GB**（十六源带＋十五演，击杀点带内）＝刀㊻ S1 eval
RO＋刀㊼ module R1-a 双笔未解＝气球仍归对端 TT/CSP 链；workers 比
对仅剩已知差集单键恒持（SharedWorker exposure F→P）。run#14 在飞时
对端刀㊽b（TT 杂项拼盘 setAttribute 域 part04/05，00:32:10Z
QUALIFYING_PEN）落树→哨保 PENDING（链结后臂遇对端 busy 拒臂自保
护）→系统静默后自动臂 run#15（十六演，面 5988ee06a+）＝判读窗约臂
时 +80min。
**门重探十四演判读（23:42Z）＝CAPKILL_BALLOON 门不开（十四连）**：
run#13 build 面 15c5dbe20（刀㊺ 码面＋本流收账 docs）rc=0 22:20:24Z→
探针 77.2min 贴帽击杀（6,294,152 KB＝帽差 +0.04% 十四演最贴，
23:37:35Z）＝**十六源同带 6.29-6.46GB**（十五源带＋十四演，击杀点
77.2min＝带新右缘）＝刀㊺ TT 散布三簇未解＝气球仍归对端 TT/CSP
链；workers 比对仅剩已知差集单键恒持（SharedWorker exposure F→P）。
run#13 在飞时对端刀㊻（96e706979 S1 eval RO 报告边双面 part06，
22:05:16Z）＋刀㊼（fa75fd1f5 module R1-a part14-trusted-sinks，
22:11:24Z）双 QUALIFYING_PEN 落树→哨保 PENDING；链结后臂遇对端
html-semantics reftest-upstream runner 在飞（system-wide busy 守卫
拒臂＝串行纪律自保护）保 pending→系统静默后自动臂 run#14（十五演，
面 f6e6fe38b+）＝判读窗约臂时 +80min。
**门重探十三演判读（22:00Z）＝CAPKILL_BALLOON 门不开（十三连）**：
run#12 build 面 bdc984759（刀㊹b 码面＋docs 恒等形）rc=0 20:41:57Z→
探针 72.7min 贴帽击杀（6,338,896 KB，21:54:37Z）＝**十五源同带
6.29-6.46GB**（十四源带＋十三演，击杀点带内）＝刀㊹b 未解＝气球仍
归对端 TT/CSP 链；workers 比对仅剩已知差集＝SharedWorker exposure
F→P 单键（pass_total 696 恒＝head 侧 +1P 持续兑现）＝十二演修订的
CLEAN 判据（仅限已知差集）首演自洽。run#12 在飞时对端刀㊺
（5337e546d TT 散布三簇＝'default' 政策重名无条件 throw＋三数据
接口 serial 化，part04+part12-trusted-types +44 行＝TT 池域又一刀，
20:39:34Z QUALIFYING_PEN）落树→哨 21:59:10Z 链结后 ff-pull 自动臂
run#13（十四演，面 6a61ae446）＝判读窗 ~23:20Z。
**门重探十二演判读（20:27Z）＝CAPKILL_BALLOON 门不开（十二连）＋
workers SET-IDENTICAL 十一连破＝首演 DIFF（刀㊹ 兑现形）**：run#11
build 面 b65311dd6（刀㊸+㊹ 码面＋docs 恒等形）rc=0 19:07:54Z→探针
72.4min 贴帽击杀（6,457,580 KB，20:20:17Z）＝**十四源同带
6.29-6.46GB**（十三源带＋十二演＝带新上缘，击杀点带内）＝刀㊸/㊹
worker 面未解＝气球仍归对端 TT/CSP 链；workers 比对恰 1 键
OTHER＝exposure.any.js「SharedWorker exposure」F→P＝刀㊹ 第一臂
（SharedWorker 构造落地）在 175 文件电池的直接兑现＝pass_total 696
双 Pass 恒持（head 侧 +1P）＋无 TEST-SET/缺档/wobble＝已知正向归因
漂移非回归。哨 19:55Z 帽出 REARM_WATCHER_TIMEOUT→本轮 19:59Z 重臂
（fresh 12h，pid 4173673）＋补装 pending 携带机制
（REARM_PENDING_CARRY＝老哨 PENDING=1 帽出死亡时轮次落文件恢复，
防重臂丢臂）；守候中 19:45:09Z 对端刀㊹b（53a13c828
part01/03/05/14-trusted-sinks＝iframe 写入执行链三面）
QUALIFYING_PEN 触发臂→run#12（十三演，面 090c1fc6e＝刀㊹b＋本流
收账 docs）＝判读窗 ~21:55Z。
**门重探十一演判读（19:04Z）＝CAPKILL_BALLOON 门不开（十一连）**：
run#10 build 面 8ff1477da（刀㊷ 码面＋docs）rc=0 17:48:16Z→探针
72.2min 贴帽击杀（6,420,040 KB，19:00:28Z）＝**十三源同带
6.29-6.43GB**（十二源带＋十一演，击杀点带内）＝刀㊷ 未解＝气球仍
归对端 TT/CSP 链；workers SET-IDENTICAL 十一连。十一演在飞时对端
刀㊸（f23efc550 iframe 本地 scheme CSP 继承三面）＋刀㊹
（12233868f worker 面 TT 门三臂）落树不在面→哨 19:07:56Z 帽前零
间隙自动臂 run#11（十二演，面 b65311dd6）＝判读窗 ~20:35Z；哨
19:55Z 帽出 REARM_WATCHER_TIMEOUT 后由本轮重臂（fresh 12h）续守。
**下一步**＝TT/CSP 下笔守候持续自动化（哨 19:59Z 重臂 fresh 12h
续守；哨帽出时轮次重臂，老哨 PENDING=1 帽出死亡须先落
REARM_PENDING_CARRY 再启，防丢臂）→轮次读 b49-rearm-status.txt＋
B49_GATE_V3_SUMMARY 判读 run#19+（CLEAN rc=0 peak<1GiB json
COMPLETE＋workers 比对仅限已知差集＝SharedWorker exposure F→P 单键
〔刀㊹ 兑现后 b46 冻结参照的常驻 DIFF，十一演起各演皆然〕）→双
CLEAN 再 /tmp/batch49/dispatch49.sh（pull→dispatch -f
run_wptfyi_coverage=true→RUNID→waiter/autodl/failarch/shas-gated/
finalarch 收账族）；CAPKILL 则记账续守，新 TT/CSP 码笔哨自行
接岗（docs/css/桥面单笔不触发）。
**t262 气球目录二分收官（01:29Z）＝culprit `test/built-ins` 定谳**：
五臂逐目录判定 annexB/staging/intl402/language 全 RC_1 完跑峰
0.26/1.77/0.38/0.61GB，唯 built-ins 66min 贴帽击杀（guard 读数
6,434,960 KB→CULPRIT_TOP／BISECT_DONE）；runner 自身 VmHWM 击杀
臂全程 ≤0.61GB 平台＝6GB 单进程在子进程侧＝渲染子进程机制画像
再加证；跨面确定性三源＝8485db7a76 CI 二演 6,309,664＋探针 A
6,338,488@67min＋adf767f5b 本轮＝s10k25返修+刀㉗+刀㉘ 未解；
证据随 blocker 归对端 TT/CSP 链（嫌疑域 part12-trusted-types/
part14-trusted-sinks 已两刀未中）
（[批四十九二分证据](evidence/2026-11-26-dc3-batch49-t262-balloon-bisect-culprit-builtins.md)）。
刀㉙ be7080635（engine TT eval 门惰性装置）＋返修三/四/三f/三g
落树＝TT/engine 域码笔→门按 drift 甄别重开：v3 门链 soak 于
BISECT_DONE 后自动开启、HEAD 重取至 a842bf953（返修三g，docs-only
a5b2f8d0e 不在探面），build rc=0 全量探针在飞（冻结判形不变）
→02:45Z 判定 CAPKILL_BALLOON 见上门判定二演。
（[批四十八证据](evidence/2026-11-26-dc3-batch48-run-reconciliation-net-fixed-test262-cap-third-play-snapshot-refused-again.md)）。
批四十七收账（破窗＝attempt-1 双分片内存败 net V8 OOM＋
test262-builtins 贴帽击杀，0 字节毒 JSON→环比门闩锁拒写 exit 3
＝rerun ×2 确定性同败＝本地 workers RSS 二分定谳肇刀 9f4486302
（对端 dom 流 k20 补丁滞留形），E1/E2 反向 apply 收窄到
part14-trusted-sinks.js 单文件面＝gethtml 对照实验洗清截断簇＝
早期 A/B 刀面正面 +598＝对端修复笔 b3fab8330 七测 CLEAN
（175 files 696P SET-IDENTICAL）开门＝批四十八发射，发射头漂移
8485db7a76 三笔新码笔八测同 CLEAN 洗清＝run 45655664157 被
concurrency 取代以 45658084700 记账；五课落档含在途 log 须
concluded 后 rerun 前提取）
（[批四十七证据](evidence/2026-11-25-dc3-batch47-run-reconciliation-broken-window-double-memory-fail-culprit-knife-9f4486302-local-workers-bisect-latch-two-plays-snapshot-not-landed.md)）。
批四十六收账（五码刀全分片首跑窗＋rerun 自愈落账首演＝k18+k18b
dom/events 66→132 满仓 EXACT（k16 +11→k17 +55→k18 +66 三刀链
+132 收官＝对端刀⑱交叉互证闭环）＋k107 合面 +68＋k108 +3 逐字＋
k109 合面 +72（css-mixins 六键 +52 领衔 dashed-function-eval
0→30＋css-values random-in/sibling +20）＝刀面 +209 全 html/ 域
外＝face 109,425→109,414（−11＝semantics +1 dialog-overlay/
modal-dialog 回位双键对冲 rendering −12）＝净 +38,318 余 42,682
＝A/B/zw_passes/组行口径差 0 三连＝attempt-1 test262-language＋
aggregate 双失败→rerun --failed attempt-2 自愈＝aggregate 同
attempt 重评估自跑落快照 78a4588cf＝本地聚合兜底变双证＝gethtml
3,450→3,798 八读 +348）见
[批四十六证据](evidence/2026-11-25-dc3-batch46-run-reconciliation-five-knife-window-k18-full-66-132-k107-plus68-k109-plus72-ab-minus184-gap-zero-face-minus11-aggregate-self-heal.md)。
批四十五收账（十二码刀全分片首跑窗＝k106 ζ 5fb707c0e MQ/CQ 条件
CSSOM 表面化双域 +114 首读兑现＝mediaqueries +90＋css-conditional
+24＋k17 44ba2a03d 激活链全分片首跑＝dom/events +55＝k16 +11→k17
+55 双刀链 +66 收官残 66F＝k18 域＝k103 γ2＋k105 ε random 150→154
满仓九读＋k104 δ corner −2 churn 九读＝A/B +490＝口径差 0 二连＝
face −3 全落 onblur/dialog 水位带＝gethtml +278 七读回位＝editing
四读出带收窄＝ranges 第 22 采样外穿＝快照 168142d04 同日第二覆写
＝布防第十五窗 shas 后台常规形课）见
[批四十五证据](evidence/2026-11-25-dc3-batch45-run-reconciliation-twelve-knife-window-k106z-dual-domain-plus114-k17-chain-66-verbatim-ab-plus490-gap-zero-face-minus3-water-band.md)。
批四十四收账（双 docs 分层＋k17 码刀 2 分片窄落窗＝刀⑮ TT +180 逐
字精确（Node-multiple-arguments 0→90×2 全帧内零帧损）＝k16
dom/events +11 逐字＝k99/k100/k102 random 三刀首跑合读 +10＝
k103/k104/k105 仅入 aggregate 零窗面＋k17b 完成后 +90s 落树未跑＝
A/B −1,077＝口径差 0 双向零差归零＝face +39 五页全列零刀面
（rendering +25 svg-inline 回满＋infra +10 messagechannel 回满＋
semantics +4＝onblur 5/dialog 3/track-cues-sorted 1 首过换员形）＝
editing 93,006 出带四读＝gethtml −564 六读再截＝css-color +70 七读
完美反对称封环＝flexbox −110 镜像回吐＝dom/ranges 42,185 第 21 采
样回带＝合成 Fail 四读 94 三连恒＝run 1h57m3s 快边新纪首破＝布防第
十四窗＋收账侧基线路径课留档）见
[批四十四证据](evidence/2026-11-25-dc3-batch44-run-reconciliation-k17-narrow-landing-tt180-verbatim-gap-zero-face-plus39-env-only.md)。
批四十三收账（均匀码窗 docs 分层携带变体首演＝13 分片 docs-ahead 码
面全同＝san 三刀合面 +122（刀⑬ ~+63 候选＋刀⑫ 链 +23＋刀⑭ +20 逐
字）＝刀⑬ 直触 html face（syntax +24）＝kc5r94 font-palette 五键
+65 首读＝A/B +2,146 单窗最大面＝口径差 +8 帧构成小形＝face −12＝
rendering/infra 截断 −35 抵消刀面 +25＝editing 94,088 满仓回带＋
ranges 41,837 第 20 采样＋gethtml +639 五读大回位＝TT 十一读 1,491
＝合成 Fail 三读＝布防第十三窗）见
[批四十三证据](evidence/2026-11-24-dc3-batch43-run-reconciliation-seven-knife-uniform-window-ab-plus2146-record-face-minus12-truncation-offset.md)。
批四十二收账（半窗携带第四演＝携码超集首演＝cf5 fmt +9m 三分片 2398 ⊂
cf5 ⊂ 7197 晚起分片亦带全五刀＝五刀全分片窗实锤＝san 双刀合面 +169
逐字精确（刀⑩ +140 三 tentative 页／刀⑪ +28 自报差 +2）＝口径差 +140
帧构成形首演（tentative 页三家分母帧外＝suite +169 vs 组行 +29）＝
kc5r93 合面 +39（vtn +20 差 −1＋ident() +19）＋kc5r92 math-depth +4
首读＋kc5r91 +5 差 +4＝face −2＝onblur 水位带二读＝gethtml 四读 +135
反转回位＝editing 截断搬家 er0↔er2＝dom/ranges 41,675 二次外穿＝TT
十读破形二连 1,488＝合成 Fail 新法 103=103 定义存档＝布防第十二窗）
见
[批四十二证据](evidence/2026-11-24-dc3-batch42-run-reconciliation-five-knife-full-carry-san-double-verbatim-frame-gap-140.md)。
批四十一收账（半窗携带第三演＝刀⑩ +5m28s 落树 6 晚起分片携带其套件分
片 baseline＝face 零现顺延批四十二＝携码刀套件分片归因新课＋刀⑨
domparsing +48P/−48F 逐字精确 1,264→1,312＋css-values 四刀合面 +37 vs
自报 +38 差 −1＝face −1＝script_009＋A/B −1,984 口径差 0 精确闭合＝
gethtml −1,726 三读加深＋editing 93,057 外穿二连＋dom/ranges 42,025
回带＋TT 九读破形 1,483＝布防第十一窗）见
[批四十一证据](evidence/2026-11-24-dc3-batch41-run-reconciliation-half-window-knife10-carry-domknife9-verbatim-face-minus1.md)。
批四十收账（均匀码窗 54 套件分片逐字同 9dc352bfd＝六刀＋PR #323 读数
全兑现（刀⑦ +18/刀⑧ +15/kc5r87 +19 逐字精确＋cssom 刀 F2P 2 兑现＝吸
收形键名甄别修正）＝face 109,404 持位零变化＝A/B −3,712 三口径闭合＝
停摆带第 17 采样双下缘外穿＝manifest 恒第十二窗＝布防第十窗）见
[批四十证据](evidence/2026-11-24-dc3-batch40-run-reconciliation-uniform-code-window-six-knives-face-hold.md)。
批三十七收账（五码刀均匀窗＝R2 css 动画面 +829 大解锁＋刀②续 WC +20
自报逐字＋B-cut multicol +16；face −9＝img-sizes-auto 新负形首现＋
svg-inline 回吐；A/B +1,146 resolve 闭合；布防第七窗＋跨流碰撞第三起还
原收尾＋run ~2h01m 新快边；窗外三码刀批三十八预布）见
[批三十七证据](evidence/2026-11-24-dc3-batch37-run-reconciliation-r2-mass-unlock-wc-verbatim-face-minus9-img-sizes.md)。
批三十六收账（三码刀窗＝columns 刀 +230 自报逐字精确＋d4bd1cec1 刀②归
因窗第一读零 face＝face 109,426 持位零变化（净 +38,330）＝A/B +611 精确
闭合＝停摆形第 13 采样 regs+P 双升新变体＋svg-inline 收缩新形首现＝快照
同日覆写落 9ed72ec31＝布防第六窗＋批间复制 exec 位丢失新课＝6a8df8cee
刀②续＋B-cut 对＋font-mmap 批三十七预布）见
[批三十六证据](evidence/2026-11-24-dc3-batch36-run-reconciliation-columns-knife-230-verbatim-face-hold.md)。
批三十五收账（三码刀均匀窗＝72957ce1e→domparsing +170＋587250e6e→
sanitizer +80＋7f8df21ce→web-components +90 自报逐字，face −1 全落
track-cues 十三演 flake 带＝43ca50c9d columns 刀唯 aggregate 捡到套件
未及）见
[批三十五证据](evidence/2026-11-24-dc3-batch35-run-reconciliation-triple-knife-uniform-window-face-minus1-track-cues.md)。
批三十四收账（零码窗 54 分片 60b3dc45d＝face −3 全落 flake 带＝dialog
第六演破形转震荡带＋onblur 5P→3P＋双引擎刀 72957ce1e/587250e6e 唯
aggregate 捡到＝停摆形第 11 采样交替互补＋editing +108 二读 delete 632
持位＝caret 定谳强化＋css 负腿二读不定谳＋A/B −376 两口径精确闭合＋
布防全绿第四窗）见
[批三十四证据](evidence/2026-11-24-dc3-batch34-run-reconciliation-zero-code-window-face-minus3-dialog-break-shape.md)。
批三十三收账（双码刀均匀窗＝be78d24cf＋a2295242d 全分片携带＝
a2295242d 双正向兑现 domparsing +923＋dom/ranges +403 registration
首次满额（批二十四移交对端 dom/ −350 修复兑现）＋san +3＋syntax +4＋
editing +108 单窗不定谳＝be78d24cf 嫌疑 css 新负腿两形首现＋face +2
键级构成 dialog 第五演兑现＋mapped-attribute 写入体域；A/B +1,457＝
coverage 分子 +528 两口径各自闭合（tentative 不入 aligned 分子）；
DP①② 五窗零变化 watch 以码因关闭；分母漂移 +588 另报不入账；布防
课两条＝A/B SIGPIPE 丢失须 `> file`＋shas.sh 缺 cd 假完成须自带 cd＋
行数验收）见
[批三十三证据](evidence/2026-11-24-dc3-batch33-run-reconciliation-dual-knife-window-domparsing-plus923-face-plus2.md)。
批三十二收账（face +3 全落 flake 带＝track-cues 第十演回 P＋onblur
五连 3P 破形跳回 5P＝5P↔3P 水位震荡形；零新码窗＋全分片携带
a3932b528＝TT 面首码归因读四面全零动＝编译适配零行为面定谳；A/B
−180 组行闭合；停摆形第九演 editing +258 尖峰证伪；css −49 非镜像
新腿；shas.sh 收紧 fallback 首演零误抓；布防全绿二窗）见
[批三十二证据](evidence/2026-11-24-dc3-batch32-run-reconciliation-face-plus3-flake-keys-and-tt-compile-fix-zero-face-read.md)。
批三十一收账（face 持位零变化 109,425＝双 SHA 窗真码刀 a3932b528
落全部 54 套件分片起跑后唯 aggregate 捡到＝套件面零码归因维持；A/B
+298 组行五项闭合＝css 带精确镜像回位＋停摆形第八演双边外穿；负向
两形第五窗零回位；egress 503 逐件韧形下载课＋cache-key 误抓第三演
＋布防全绿一窗）见
[批三十一证据](evidence/2026-11-23-dc3-batch31-run-reconciliation-face-hold-and-code-knife-outside-suite-shards.md)。
批二十八收账（DP①② 双向账 domparsing +17／CE +24 双精确＋san +8
清单外正溢出＝组行 +49 vs 自报 +41；停摆带外上穿 +306）见
[批二十八证据](evidence/2026-11-23-dc3-batch28-run-reconciliation-dp12-verbatim-and-stall-band-breakout.md)；
批二十七收账（TT 两刀双向账 +114＝③③b +88 精确＋③⑤ +11＋交互窗
+15；负向两形移交；face −4 全落 flake 带）见
[批二十七证据](evidence/2026-11-23-dc3-batch27-run-reconciliation-tt-dual-knife-verbatim-and-negative-spillover.md)；
批二十六收账（③b②/③③a 兑现 tt +87＋CE·SD 第二窗持位＋停摆形三窗
交替震荡 timing 定谳＋track-cues 勘误）见
[批二十六证据](evidence/2026-11-23-dc3-batch26-run-reconciliation-tt-knife-second-window-and-stall-oscillation.md)；
批二十五（TT/Sanitizer 刀簇双向账＋CE·SD 香窗移交）见
[批二十五证据](evidence/2026-11-23-dc3-batch25-run-reconciliation-tt-cluster-both-faces-and-ce-sd-spillover.md)；
批二十四（per-global +3 闭环＋编辑刀首窗＋dom 碰撞移交）与 TO 面
根因定谳见
[批二十四证据](evidence/2026-11-23-dc3-batch24-run-reconciliation-perglobal-editing-knife-and-dom-collision.md)、
[根因定谳证据](evidence/2026-11-23-dc3-batch24-speculative-to-face-rootcause-probes.md)；
批二十二/二十三见
[批二十二证据](evidence/2026-11-23-dc3-batch22-run-reconciliation-three-fixes-and-rt-spillover.md)、
[批二十三证据](evidence/2026-11-23-dc3-batch23-navigator-object-support-closure.md)。
批一 html/dom +1,888；批二 rendering 通道 +2,551；批三 window 变体源通道 +11；
批四 webappapis +1,537；批五 browsers 簇 +40；批六 semantics 补簇 +1,955 + 未引
号 variant 解析修复；批七 offscreen 主线程面 +1,062（对账 +1,046）；批八 html5lib
驱动三件套 +118（1,049 键零回归）；批九 `testharness-html-infra` 新通道
html/infrastructure + 五小簇 +623（193 键分母全量对平）；批十 inline 脚本
`pipe=sub` 臂补 `{{GET[name]}}` 注入（infra 套件 A/B Pass 550→665＝scheme +20/
history +6/eventsource#url +3，对批九基线净 +42，其中 +13 为 messagechannel
.any.worker.js 键级截断恢复抖动带，零回归）；批十一 syntax template 子树定向腿
+42（19 键/329 子测试全执行，19/19 键计数精确对平，22 键宽估修正为 19 键）；
批十二 speculative-parsing 族新通道（127 键分母新入账，chrome 过 118）：
126 执行键（负案 popup skip 1）**50 Pass / 76 TO、墙钟 ~15 min、A/B 两轮逐键
零漂移**——无扫描器下 pass 面为引擎 loader 怪癖（iframe/嵌套 write 管道
`document.write('<plaintext>')` kill 不生效＋template 取数不惰性，探针实证），
leg-2 engine 修后此面重排（[批十二证据](evidence/2026-11-22-dc2-batch12-syntax-speculative-parsing.md)）。
批十九跑道勘误二新增共享面决策项：语料 pin 315976933 后上游漂移面
15,429S（七簇整目录、canvas wide-gamut 族、forms 新形等）——WPT_REV
bump 属 goals/lib.sh 共享面（五 goal 脚本共用），bump 与否、何时 bump
待用户或跨流碰头拍板，本流不单方面动。
批十二勘误（批十三重跑实测）：route_speculative_stash take 臂漏设 body →
JS fetch text() 恒空 → 7 键假 Pass，重跑 126 执行键 **43 Pass / 83 TO**
（A/B 两轮零漂移），净记账 **50→43**，7 键全 document-write 形（真实头
序列比较生效后两 put 头序列不等 → TO 0 Fail；嵌套 write 管道头序列差为
engine 碰头输入新增一形）；批十三 query-encoding 族四端点备料腿
（resource.py/blank.py/stash.py/css-tmpl.py 上游 1:1 + green-2x2.png 与
media 5 资产补档）：infra 全量 A/B 132 键 before 665/352/151 → after
**674/376/138 净 +9 P**，18 变更键全 query-encoding 面、其余 114 键
（含 messagechannel 抖动键）逐键零漂移（xhr +3P/eventsource +3P/loading
+3P/css 8 TO→F——端点上线前 404 挂起 TO、上线后 poll 收敛断言面曝光，
css 余 97 TO 待 stylesheet 载入链碰头刀）
（[批十三证据](evidence/2026-11-22-dc2-batch13-query-encoding-py-fixtures.md)）。
批十四备料核查（无码笔，DC-3 对账前）：批九 pin_missing 6 键 gh api 按目录
实证 pin 315976933 内不存在（collections/scripting/shared-array-buffers/
obsolete 四目录列表均无）＝上游漂移 bucket（同批五 13 键处理），pin 内不可
拉取、随周跑另报；TO 面 83 键勘误后构成＝document-write 45 + page-load 38
（7 翻转键全 dw 形，page-load 面持 38 不动；余量按批十二证据 img×text/plain
载入不完成＋头序列不等两形归因）。
批十四 CI 缺档腿（无 Rust 码笔）：11-21 快照 infra zw_passes 82 对本地 674
的差定谳＝分片语料缺 9 支撑文件（sab/utils/get-host-info/dispatcher/
subset-tests-by-key/IndexedDB support/structured-clone battery 三件；本地由
其他 goal 通道带入、CI 分片作业只跑本 goal fetch）——缺档形＝load support
os error 2（messagechannel/SAB 大簇）＋ subsetTestByKey 未定义 0 注册 TO
（query-encoding 5 页 × 16 include ＝ 80 键全灭）；三先期假设（限流洞/
截断/端点缺位）全证伪（fetch 失败 0、墙钟 106s 帽内、检出批九码）。62 脚本
+10 fetch_raw 补档（含本地同缺的 wpt-logo svg）；本地同码复跑 131/132 键
逐键零漂移（唯一漂移键 messagechannel.any.worker.js＝批十已知抖动带）。
select/options-length-too-large.html 的 0 注册 TO 本地/CI 同形（三份全量
产物＋过滤单跑核对均同一 Timeout，初稿「速度敏感嫌疑」表述勘误）＝engine
select 慢路径域稳定 TO，归 page-load TO 面候选形。补档后另派 coverage-only
周跑取新快照做 DC-3 对账
（[批十四证据](evidence/2026-11-22-dc2-batch14-ci-corpus-support-files.md)）。
批十五 CI 分片三通道缺档定谳（无 Rust 码笔）：控制点 44972755575 快照
infra 82 逐字复现批十四缺档形＝批十四「待实证」兑现；控制快照组基线
（zw_passes 1,914,204/2,276,004＝84.1%，infra 82、webappapis 3、browsers
217、semantics 8,508、rendering 2,793、syntax 2,747、xhtml 25,606、dom
59,634）。根因＝CI fetch 步只拉分片 `fetch:` 清单、套件直跑不经 Makefile
依赖——① syntax-dom 缺批四/五/六三 fetch 目标（run 实测 webappapis 语料
1 文件、补簇全缺＝三通道快照挂账全此形）；② speculative 缺 /common/utils.js
（catch-all-4 实测 126 F/0 P/0 TO「token is not defined」，本地同码 43 P/
83 TO）；③ 57/58/59 支撑文件闭包 14 文件（16 fetch_raw 位点，计分域实跑页
引用扫描）。方法论勘误：朴素「本地语料−CI 键」差集超计（rendering 556/
dom 259 误判缺档），按枚举规则模拟键域后 rendering 152=152 全对齐＝零行动，
56 误改已回退；py-routes 引用非缺档。验证：bash -n ×4＋GITHUB_TOKEN 幂等
重跑失败 0＋discovery 矩阵 syntax-dom 携全 5 目标、53 分片不变。
44983026495（批十五前码）取消（缺四通道必中间态；infra 通道输入同码＝
批十四验证力全额承接），改派 44985566993（cde99ad26，04:33Z）
（[批十五证据](evidence/2026-11-22-dc2-batch15-ci-shard-corpus-channels.md)）。
批十六 DC-3 对账收账（44985566993 五分片产物逐键 A/B，无 Rust 码笔）：
infra 82→674（132 键与批十三本地 after 逐项相同＝批十四兑现）、semantics
8,032→9,991（批六 231 delta 键逐键零漂移＝+1,959 face 兑现）、browsers
44→84（批五 +40 逐键兑现；agent-clusters ~55／open-features 13／
on-new-window 零注册 TO 与本地同形＝行为面挂账不重计）、syntax
2,748→2,791（speculative 勘误后 CI 首跑 43P/83TO 同形＋html5lib/template
基底零漂移）、xhtml 25,606／dom 59,644／rendering 2,795／CE·SD 11,361
持位；唯 webappapis 3→438 距本地 face 1,537 缺 1,099 定谳三形：
event-handler 8 页运行期 `fetch("/interfaces/html.idl")` 失败零注册
（−919 P，批十五静态 `<script src>` 闭包扫描盲区）、structured-clone.any.js
缺 common/sab.js（−148 P，os error 2；62 脚本不在本分片清单）、
base64.any.js 运行期 `fetch_json` 跨 topdir 引用
`fetch/data-urls/resources/base64.json` CI 缺档 → atob 节 94 子测试不注册
（−32 P；勘误：双 scope 初判有误）。批十六 fix＝57 脚本两 `fetch_raw`
补档（bash -n＋GITHUB_TOKEN 幂等重跑 FAILED_FETCHES=0）＋勘误补档
base64.json（b29107e7e），run 44996021189 在飞预期 face 438→~1,505
（base64 +32 随下批 run →~1,537）。另有同根因搭车面：html/dom
idlharness.https 三查询键 CI 零注册（A/B delta=0 初判未现），本地定向
单跑实证三键注册 5,822 子测试 1,397P，批十六 run 预期 +~1,394。邻居观察：
dom/ranges −13＝2 键子测试注册抖动形，归 wptfyi-dom 账本
（[批十六证据](evidence/2026-11-22-dc3-batch16-reconciliation-and-closure.md)）。
DC-3 preflight 三腿收账：syntax 腿与批八 after 字节级全同（1049 键
67,387/10,656/286 四项逐一相同）；infra 腿唯一漂移= messagechannel.any.worker.js
单键负载抖动（Pass 102→29 键级截断，键集不变）；rendering 腿对批二基线共享键
漂移 -62（legend-display -56、fieldset-display -11、video-aspect-ratio -1，
aspect-ratio 族 +6 回冲；+2 新键为批三 fetch 带入非漂移），归因渲染流域
（[批十证据](evidence/2026-11-22-dc2-batch10-query-encoding-getsub.md) +
[批十一证据](evidence/2026-11-22-dc2-batch11-syntax-template-leg.md)）。
DC-3 周跑接入预检完成：discovery 矩阵实证五通道落位（html-infra+rendering 入
catch-all-3、实体矩阵随零头打包漂至 catch-all-9、template 腿随 syntax-dom 手调
分片），修正 syntax-dom 预算截断 3600→13,200s（CI 11-20 快照实证 html/syntax
仅 40/439 文件入账；本地 93 min 实测）；批十二后矩阵重跑实证 speculative
通道零 CI 编辑入 **catch-all-4**（伴 import-maps，本地 ~15 min 对 5400s 预算
充裕）、实体矩阵漂至 catch-all-10（编号不锁）
（[接入预检证据](evidence/2026-11-22-dc3-weekly-integration-preflight.md)）。

**卡点** 解锁 UA 样式面 ≈4,400 的刀位＝engine shim/bridge 同任务 DOM 可见性
（js_dom_bridge 深面＝零-web 流核心域且其 WIP 正在这些文件），本 goal 流不单方面
改，待跨流碰头/用户点名；批八新增同域刀位：Node.normalize 上移共享 Node 原型
（js_dom_shim 面，363 F）、document open/write 管道挂起（engine 域，110 键 TO；
批十新证 base-href 面「This document is an XML document」doc.write XML 拒绝
同域）；批九新增刀位：带查询串样式表载入链挂起（engine stylesheet fetch/加载
管域，?include=css 105 TO）、HTMLAllCollection 可调用语义（40 F）、
structured clone/transfer 深面（47 F）——engine/JS 域待碰头。批十
query-encoding 刀位分解后余量归属：非特殊 scheme 文档编码越界 ~54 F +
`'href' in elm` 原型面 + search setter（js_dom_shim/bridge 面待碰头）、UA 样式
background 属性 8×3 F（rendering 流域）。批十三已把 resource.py/blank.py/
stash.py/css-tmpl.py 四端点备料落地（infra 面 +9 P；css 面 8 TO→F 后余
97 TO + 8 F 落 CSSOM 门；收益余量待 iframe/doc.write/CSSOM 碰头刀兑现）。rendering 腿 -62 漂移待渲染流域定向定谳与修复（不入本流回归账）。
批十二新增 engine 刀位（speculative-parsing 战役图，待碰头）：预加载扫描器
刀（leg-2 主刀，兑现上限 +118）、iframe/嵌套 write 管道
`document.write('<plaintext>')` kill 不生效（与批八 write 挂起同域不同形）、
template 内容取数不惰性（批十一 223 F owner-document 面的取数侧同源）、
非图片响应 img 载入不完成 → 页面 load 不触发（img 管道域）、嵌套 write
管道两 put 头序列不等（批十三勘误后 7 键 TO 形，勘误前被 take 空体遮蔽）。

**下一步** DC-3 收口两步：① 批四十九窗——**dispatch 门＝双探针
RSS 对照链双 CLEAN**（batch48 门盲区课：batch47 只测 workers 面
开门，batch48 破在未测的 test262-builtins 面）。**四演后漂移核查
（08:10Z）＝pull 携入仅 docs（a96d4182b s769 收账）＋码面唯一笔
k141（已洗清形）＝无 TT/CSP 新笔，门持四连 CAPKILL 不重演；守候
改自动哨 b49-rearm-watcher.sh（见头部下一步，判读与 dispatch 仍由
本流轮次承接）**。**碰头信号记入
（2026-11-26 03:15Z 后）**：另一恢复会话已于 02:56 在同 clone 先
起 test262 A/B 探针对（探针 A＝p8 二进制面 8485db7a76 跑
test262-builtins〔T262_PROBE_DONE 哨兵〕；判据＝完整 JSON＋
RSS<6 GB），本流同刻起的两点对照链已主动停杀让路
（`t262-aborted-chain-*` 存档；**同 clone 串行纪律＝重测试探针
互斥，并发跑互相污染 RSS 测量并换装 target/release 二进制破坏
对方面序**）。**勘误（19:32Z）＝「探针 B 在飞」误判**：03:16
观察到的第二条链实为本流停杀链的孤儿 b46 探针（kill 只杀 bash
包装、test-guard/time/runner 子树存活 PPID=1，仍写
`t262-aborted-chain-b46.json`；与探针 A 并发＝其 RSS 读数带
污染仅作旁证）；`t262-probeB-run.sh` 从未起跑、
`T262B_PROBE_DONE` 永不出现。两点对照链
（/tmp/batch48/t262-probe-chain.sh，b46 基线 vs head 同仪器同跑）
**本流已武装串行门链 v2**（`/tmp/batch48/b49-gate-chain.sh`
nohup 在飞，终哨兵 `B49_GATE_DONE`：等探针 A 哨兵〔记录不强制〕＋
test262 runner 进程连续 10 分钟静默→两点链 b46bcfacb/head→
workers 复测 `workers-retest.json`＋SET-IDENTICAL 比对
`workers-retest-compare.txt` 全自动串行；4h 等待帽＝
WAIT_TIMEOUT 形）；**对端会话见此记入勿再起探针/两点链**
（checkout 换树＋换装二进制互相破坏对方面序），门判读与
dispatch 由本流后续轮次承接。判据细则：a) **test262-builtins
两点对照**（release 二进制＋test-guard `--per-proc-mem 6
--total-mem 8 --time-limit 9000`＋`/usr/bin/time -v`＝CI 同形；
b46bcfacb 基线 vs 现行 main head；CLEAN 判据＝完整 JSON＋head
peak RSS ≈ 基线档——**本地 RSS 低档不能单独证 CI CLEAN**〔workers
本地 4.5 GB 档 vs CI 6.3 GB 击杀档，本地/CI 差 ~1.8 GB〕，单点
被杀或 RSS 高档＝门不开）；b) **workers 复测**（s10k25返修/s10k26
再触 part03/04/06/14 面＝9f4486302/b3fab8330 同域须重测；CLEAN
判据＝175 files 696P 与 b46 SET-IDENTICAL，唯一差异＝已知
wobble 页 TO↔F）。双 CLEAN→dispatch（coverage-only 带
`-f run_wptfyi_coverage=true`，dispatch 前 pull 一次）＝**批四十九
窗口读**：k129 d06dbbca6 css-mixins +4（batch48 未表达首读）＋
s10k25返修/s10k26 TT/DOM 面＋dom-ranges 第 25 采样（第 24 采样
−70 外穿负向，s10k25返修 R522c 原序恢复回带候选）；test262 面
内存回归仍归属对端 dom 流（TT/CSP 链，9f4486302 part14 面首候
选），本流不硬修。/tmp/batch48/ 脚本族自 batch47 `cp -p`＋sed 同
换（RUN/A/B 路径三处）＋**目标目录已有内容先 ls＋diff 再覆盖＝批四
十六课⑤**＋**脚本启动前 bash -n＋test -x 双验＝exec 位丢失二演课**；
A/B 基线照旧 /tmp/batch46/run46/。**窗语义按批三十八~四十八
课执行**：dispatch 后他流在途码刀可随时落树破均匀窗（先例六演），
收账必须 shas.sh 55 行逐分片甄别归因（**shas.sh 后台 nohup 跑为常
规形**）；**rerun 形预案＝attempt-1 有失败先归档失败 log 再 rerun
（批四十六课①）；rerun --failed 后 aggregate 同 attempt 重评估自
跑落快照为预期（批四十六课③）；completed 后 aggregate 仍缺账→本
地聚合复现兜底（fetch --refresh＋coverage 同脚本，快照手动落）**；
携码谱系先 merge-base 判 docs-only 超集/码超集/窄落/分歧携带，归因
前先查各刀自身套件分片所在 SHA；aggregate 捎到的窗外后落码 SHA 先
fetch 再判 docs-only 与码刀（批三十七课）；shas 空行行数验收＋定向
补提取；RUN_DONE 后验收 dl.log 完成形（flattened=167/done）＋
autodl.out 无错误。**收账侧基线两课**＝A/B 基线 runNN 目录在上一批
/tmp/batchNN 树下（非本批树），复量前先 ls 验基线文件存在，防 glob
空集伪 0→N 大面误读；快照组行基线取上一批快照 commit（`git show
<prev>:docs/compat/wptfyi/coverage-<日>.json` 形），防两窗净差误读
（批四十五实证）。观察清单（批四十八承接口）：**trusted-types 持位
读**（1,886 新基＋HTMLScriptElement-internal-slot 9→1 regs 收缩
负面读二读）＋dom/ranges 第 25 采样（41,632 外穿负向回带候选＋
replaceChild −4＝s10k25返修 R522c 原序恢复回带候选）＋css-mixins
（k129 +4 未表达首读＋476 新基恒读）＋css-values（6,717 新基持
位＋random 154 满仓持位）＋**dom/events 十六读**（593 恒读续）＋
gethtml 十读（4,186 距 4,688 差 502）＋editing 九读（93,749 出带
新高位持位读）＋face 八读（rendering 2,781/infra 635＋svg-inline
408 回满二读＋onblur 5P 破带持位/dialog-overlay 2→1 带读）＋
color 十一读（hsl regs 3,523 镜像带回摆候选）＋corner-shape 十二
读＋getAnimations 十一读 wobble＋san 七读＋domparsing 1,313＋
CE·SD 二十四窗＋DSD 十七腿＋selection 十五读＋track-cues 交替
带二读＋合成 Fail 七读（104 基，+1 抖动）＋R2 归渲染流域照例行
＋负向两形第十九窗（test262/csp 恒值）＋dat 170 键/per-global
照旧；快照侧照旧（coverage-<UTC 日> 同日覆写；CI aggregate
aligned manifest＝分母漂移常态另报不入账，本地旧 cache 复现 face
行做双证，护栏命中 GUARD_EXIT 时以 artifact 收账）。

**门链 v2 击杀勘误＋v3 隔离门链武装（2026-11-26 20:52-20:58Z）**：
v2 于 20:52Z 被本流击杀——其两点链脚本对**共享树** `git checkout`
b46bcfacb（detached）恰逢对端流 commit/起腿窗；reflog 实证零实害
（对端 commit 全部 20:33:44Z 落库，本流 detached 窗 20:50:58-20:52:29
仅 91s、对端无树依托操作），但形态禁用：**v3 起门链对共享树零
checkout、零 target/release 换装**。跨 clone 澄清：对端 s766 流实际
执行 clone＝ZeroWeb-2（/proc/2328511/exe 直证），其腿面序与本 clone
二进制无关＝「换装破坏对端腿」危险度重评为零（同 clone 探针互斥
纪律仍对本 clone 内会话有效）；其 wait-and-run v3.4 窗判据＝按 comm
全局数 cargo/rustc/rustup/clippy/zero-wpt-runner/test-guard＋load1<3
三查 45s 浸泡、无击杀逻辑——**本流协调形＝v3 启动浸泡镜像同判据**
（绝不在对端腿飞行中起跑；本流在飞时对端守望只见重进程持闭窗＝
延迟不污染，其 9000s deadline 可能超时一次属预期、对端轮次自会
重臂）。v3 形态＝每点 `git worktree add --detach`＋CARGO_TARGET_DIR
隔离构建→二进制 cp 出→worktree remove；探针 cwd＝主树
（third_party/test262 未跟踪语料只在主树）；输出名全带 `-v3` 后缀
零覆写（`t262-head-v3.*`/`t262-b46-v3.*`/`workers-retest-v3.*`）；
终哨兵沿用 `B49_GATE_DONE`＋新增 `B49_GATE_V3_SUMMARY` 判词。
**判据修订（范围收敛非放宽）**：两点链改 HEAD 点优先、b46 平行点
仅 AMBIGUOUS（peak 1-5.5GiB 带）触发——仪器对齐已锚定（探针 A＝
p8 面 cap 击杀 6,338,488KB vs CI 6,309,664KB 差 0.46%；孤儿 b46
对照 ~554MB@77min 外杀未完整），悬而未决者唯现行 main 是否仍
balloon；判读带 CLEAN（rc=0＋peak<1GiB＋JSON 可析）/
BALLOON_RISK（rc=0＋peak≥5.5GiB＝CI 余量 ~12% 不开门）/
CAPKILL_BALLOON（rc≠0＋peak≥cap）/FAIL_RC_n（构建 11/12/13 或
他形）。workers 腿照旧 175 files 696P SET-IDENTICAL
（b3f-compare.py）。s10k27（678e17076）＋k131（9ef9851b4）已落
main＝head 点实测此新面（dispatch 即携带之，属窗语义预期）。
**重臂勘误（21:02Z）**：v3 首臂 20:58Z 实测面 a3d2f3be8；浸泡刚过
（21:00:09Z）对端即推入 s10k28 刀㉗ a09bdd83c（part12-trusted-types/
part14-trusted-sinks＝气球嫌疑域本体）＋clippy 解堵 d10adbfcd（零
语义）→21:01Z 击杀重臂至 dispatch 真面 97239d176（陈旧面探针两向
都无法裁决：CLEAN 证不了新面、BALLOON 冤枉可能已修的新面＝门判
准必须对准 dispatch 携带面）；击杀时 worktree add 未落盘＝零残留
实证（无注册项、无部分目录、无 cargo/rustc 存活）。

**三臂/四臂勘误（21:09-21:21Z）**：三臂＝build_point 首行 `local
sha=$1 tag=$2 wt=…/wt-$tag …` 同一 local 语句**先全量展开后赋值**
＝`$tag` 未绑定即崩（set -u 语义，bash -n 测不出；nohup log 双行
报错实证，首臂死于浸泡窗未触及同一雷）＝拆分 local 声明修复
（差分复现确证）。四臂首试 build rc=101＝rusty_v8 预编译静态库在
worktree 内解析树根 `.cargo/rusty_v8/archive`（gitignored 符号链
接→~/.cache blob v150.2.0＝lock 同版）不携带→build.rs:937
NotFound panic＝`RUSTY_V8_ARCHIVE` 指回主树修复。四臂 21:21Z 构建
过（1m04s 增量复用）→**探针在飞**（zw-run-head 131,142,720 B，
face a53dcd0af）＝本流首次真正到达 head 点实测。**可复用课＝
无人值守 bash 脚本 bash -n 之外须 smoke 首个函数调用**（set -u
展开序雷）＋**worktree 隔离构建须携带 gitignored 本地构建资产**
（rusty_v8 archive 形）。门判读仍由后续轮次承接：查
B49_GATE_DONE→SUMMARY 判词→双 CLEAN 即 dispatch49.sh；balloon
则记 dom 流 blocker。

**追刀一次到位＋冻结判形（21:31-21:44Z）**：四臂探针在飞 9min 时
对端再落 s10k28 刀㉘＋刀㉘-B（part14-trusted-sinks/csp.rs/
webview.rs＝气球嫌疑域再进两刀）＋k132 css（style-system 域）→
击杀重臂至 adf767f5b（s10k28 批收尾＝自然间歇点）**并冻结：此后
对端再推刀不再追，判读按漂移集域甄别**——docs-only 恒等洗清；
css/style-system 域码刀与 test262 face 无关（testharness-test262
纯 JS builtins 不触 CSS）恒等洗清；**TT/CSP/engine/script-sandbox
域码刀＝face 已变→门不开、下轮重探**（误开是危险向＝CI 重演
batch48 毒 JSON 拒快照；误关只延迟一天）。**杀链教训＝探针二进制
副本 comm=zw-run-head＋/usr/bin/time 不在既有 kill/soak 模式**→
孤儿对 2403182/84（PPID=1）实证后补杀，soak clean_check 模式扩
zw-run-head|time（自残留同堵）。五臂 21:34Z 构建过（58.78s 增量）
→**探针在飞 face adf767f5b**（zw-run-head 131,163,056 B≠四臂
131,142,720 B＝新刀已入二进制旁证）；四臂 9min 部分 json/time＝
我方中止非面行为＝无证据价值由五臂覆写。balloon 击杀点预计
~22:41Z（探针 A 67min 形）、CLEAN 完跑 ~23:30-24:05Z＋workers
~15min→终哨兵最迟 ~00:20Z。门判读由后续轮次承接。

**批四十九门判定＝CAPKILL_BALLOON 门不开（2026-11-26 22:44-22:49Z）**：
五臂探针 adf767f5b 面跑 ~70min 被 cap 击杀（`单进程内存超限
(6297236 KB > 6291456 KB)`；探针 A 6,338,488／batch48 CI
6,309,664 同带 <1% 离散＝确定性再现；击杀点 22:41:08Z 仍存活
1:07:10→22:44:40 rc=124＝~70min 形，探针 A 67min 同形）＝
**s10k25返修＋s10k27 刀㉗＋s10k28 刀㉘/-B 均未解** test262 气球＝
blocker 仍归对端 TT/CSP 链（b3fab8330 只洗 workers 面），本流
不硬修。workers 腿 **SET-IDENTICAL**（175 files 696P 零
other_diff 零 wobble＝json 与基线字节同尺寸 106,832 B；RSS
4,439,008 KB＝已知 4.5GB 档；4:20 完跑）＝workers face 与 b46
恒等。脚本两课落档：① cap 击杀时 guard 连 time 一起 SIGKILL＝
time -v 报告不落盘，SUMMARY 标签 FAIL_RC_124 实为
CAPKILL_BALLOON——peak_of 已加 guard 消息读数源（差分验证
t262=6,297,236/workers=4,439,008）；② workers rc=1＝套件含非
Pass 即 exit 1 非错误。dispatch 不发＝批四十九窗顺延，快照持
109,414（净 +38,318 余 42,682）。飞书已报卡点。**下一步＝守对端
TT/CSP 修复笔落树（重探判据＝气球击杀 ~70min 形须消失、完跑压回
9000s 帽内）→落树后重跑 /tmp/batch48/b49-gate-chain-v3.sh
（HEAD 重取＝冻结判形继续适用，drift 域甄别不变）→双 CLEAN 再
dispatch49.sh。**
门判读与 dispatch 仍由本流后续轮次承接：查 `B49_GATE_DONE`→读
SUMMARY→双 CLEAN 跑 /tmp/batch49/dispatch49.sh（pull --rebase→
dispatch→RUNID.txt）→按 RUNID 起 waiter/autodl/failarch/
shas-gated/finalarch 收账族；balloon 则记 dom 流 blocker
（test262 内存回归归属对端＝s10k25返修后首实测）并继续守其返修。
② 目标级前置账按批四十六快照重排：净 +38,318（109,414/71,096）、
余量 42,682；**拉取与接线两杠杆均耗尽**（勘误二 pin 可拉未计分 0；勘误三五簇
甄别＋窗腿姊妹键校正后真扫描域缺口 ≈487S＋窗腿真残差 ~400S 全在
导航/iframe 行为域，接线批取消），批二十唯一新增可回收杠杆（html5lib
dat +118P）批二十二兑现 +98，残差 −20 归 document.write 刀位；
余量路径收敛两杠杆：① pin bump（上游漂移
15,429S 杠杆，WPT_REV 共享面跨流决策**待拍板**）；② 行为面刀位（UA
样式面 ≈4,400、popovers 余 ~2,540（批二十二 RT 溢出已兑 +204）、
rendering ≈9,164、scripting-1 blob:
URL 模块图与 module-map 缓存族、safe-passing MessagePort instanceof
接口对象缺位 ~150–200S＋structuredclone iframe 内容门 117S、worker 面挂账
dom idlharness.any.worker 808S＋webappapis 589S）维持待碰头
（[前置账证据](evidence/2026-11-22-dc3-goal-accounting-and-corpus-runway.md)
＋[批二十七证据](evidence/2026-11-23-dc3-batch27-run-reconciliation-tt-dual-knife-verbatim-and-negative-spillover.md)）。
批十二 leg-2 备料
顺序：engine 扫描器刀待碰头排期。TO 面 83 键根因定谳已收口（批二十四
备料腿：script/stylesheet 车道探针补齐，三车道同形——非标准响应资源载入
永不完成 → load 链阻断；逐键归因 script 37/img 26/stylesheet 12/preload 8
＋四键 dw 形独有 TO 非对称观察＝engine 碰头输入）
（[根因定谳证据](evidence/2026-11-23-dc3-batch24-speculative-to-face-rootcause-probes.md)）。
批九余量挂账续推：service/sharedworker 生成形通道
（messagechannel 274 子测试最大单项＝engine worker lane 域待碰头）。
批十刀位余量：.py fixture 备料已批十三落地 + shim 编码越界刀（待碰头）。
刀位储备
首选仍为批六战役图——popovers 2,744 F+T/66 键（engine popover 语义域）、
command-and-commandfor 318/23 键、interestfor 112/28 键；批八挂起面两刀
（normalize / document.write）与批七战役图（text 65 / createImageBitmap
门 ~33）、批五（origin/api 序列化族 215、open-features 特性串族 135）、
批四（navigator.protocol 244 / event-handler 反射面 ~455 / atob 70）续挂；
批二十三新增小刀：clientInformation 缺 navigator 别名（js_dom_shim 面，
per-global 三测 assert_implements 红，~3S 上限）。
engine 刀（同任务可见性）与 UA 样式值差刀按碰头结论排期。syntax 套件周跑
墙钟 +80 min（148 页级 TO 各 ~30s）随两刀落地消解。

[执行契约](../wptfyi-html.md) · [全量预算](../../compat/wptfyi-90-plan.md)

| 里程碑 | 状态 | 缺口和证据 |
|---|---|---|
| DC-1 基线与试跑 | 完成 | 分片缺失核对＋实体矩阵试跑 25,606/25,606 全过：[dc1 证据](evidence/2026-11-20-dc1-baseline-and-xhtml-entity-trial.md) + [逐文件 JSON](evidence/2026-11-20-dc1-xhtml-entity-trial.json) |
| DC-2 按簇收敛 | 进行中 | dom 批一 +1,888 零回归：[dc2 证据](evidence/2026-11-20-dc2-dom-batch1-variants-idlharness.md)；rendering 批二 +2,551 通道落地＋根因归因修正：[批二证据](evidence/2026-11-20-dc2-rendering-batch2-channel.md) + [逐文件 JSON](evidence/2026-11-20-dc2-rendering-batch2.json)；批三 window 变体通道 +11：[批三证据](evidence/2026-11-20-dc2-batch3-window-forms-channel.md) + [逐文件 JSON](evidence/2026-11-20-dc2-batch3-window-forms.json)；批四 webappapis +1,537：[批四证据](evidence/2026-11-20-dc2-batch4-webappapis-channel.md) + [逐文件 JSON](evidence/2026-11-20-dc2-batch4-webappapis.json)；批五 browsers window/origin +40：[批五证据](evidence/2026-11-21-dc2-batch5-browsers-window.md) + [逐文件 JSON](evidence/2026-11-21-dc2-batch5-browsers-window.json)；批六 semantics 补簇 +1,955＋variant 解析修复：[批六证据](evidence/2026-11-21-dc2-batch6-semantics-complement.md) + [逐文件 JSON](evidence/2026-11-21-dc2-batch6-semantics-complement.json)；批七 canvas offscreen 主线程面 +1,062（对账口径 +1,046，覆盖键 +1,252）：[批七证据](evidence/2026-11-21-dc2-batch7-canvas-offscreen-main-faces.md) + [逐文件 JSON](evidence/2026-11-21-dc2-batch7-canvas-offscreen-main-faces.json)；批八 html5lib 170 变体键 +118（对账 +118，覆盖键 +170，零回归）：[批八证据](evidence/2026-11-21-dc2-batch8-syntax-html5lib-dat.md) + [逐文件 JSON](evidence/2026-11-21-dc2-batch8-syntax-html5lib-dat.json)；批九 infrastructure+五小簇 132 键 +623（覆盖键 +132，193 键分母对平）：[批九证据](evidence/2026-11-21-dc2-batch9-infra-small-clusters.md) + [逐文件 JSON](evidence/2026-11-21-dc2-batch9-infra-small-clusters.json)；批十 {{GET}} 注入刀 infra 净 +42（对批九基线，含抖动带 +13；A/B changed 键 12 零回归）：[批十证据](evidence/2026-11-22-dc2-batch10-query-encoding-getsub.md) + [逐文件 JSON](evidence/2026-11-22-dc2-batch10-query-encoding-getsub.json)；批十一 template 子树 19 键 +42（计数精确对平）：[批十一证据](evidence/2026-11-22-dc2-batch11-syntax-template-leg.md) + [逐文件 JSON](evidence/2026-11-22-dc2-batch11-syntax-template-leg.json)；批十二 speculative-parsing 新通道 127 键分母新入账（chrome 118）126 执行键 +50 Pass / 76 TO（A/B 零漂移，loader 怪癖面归属见证据）：[批十二证据](evidence/2026-11-22-dc2-batch12-syntax-speculative-parsing.md) + [逐文件 JSON](evidence/2026-11-22-dc2-batch12-syntax-speculative-parsing.json)；批十三 query-encoding 四端点备料腿 infra 净 +9 P（132 键全量 A/B 665→674，18 变更键全 query-encoding 面、其余零漂移，定向三轮互证）＋批十二 speculative 勘误 50→43（take body 缺设致 7 假 Pass，重跑 43/83 零漂移）：[批十三证据](evidence/2026-11-22-dc2-batch13-query-encoding-py-fixtures.md) + [逐文件 JSON](evidence/2026-11-22-dc2-batch13-query-encoding-py-fixtures.json)；批十四 CI 缺档定谳＋62 脚本支撑文件补档（无 Rust 码笔，本地 131/132 键零漂移）：[批十四证据](evidence/2026-11-22-dc2-batch14-ci-corpus-support-files.md) + [逐文件 JSON](evidence/2026-11-22-dc2-batch14-ci-corpus-support-files.json)；批十五 CI 分片三通道缺档补档（syntax-dom 三 fetch 目标＋speculative utils.js＋57/58/59 闭包 14 文件；rendering/dom/syntax 全对齐零行动，56 误改回退）：[批十五证据](evidence/2026-11-22-dc2-batch15-ci-shard-corpus-channels.md) + [逐文件 JSON](evidence/2026-11-22-dc2-batch15-ci-shard-corpus-channels.json)；批十六 DC-3 对账收账＋CI 专有缺档两文件补档（webappapis 438/1,537 缺 1,099 定谳＝html.idl 运行期 fetch −919＋sab.js −148＋base64 fetch_json 跨 topdir 缺档 −32（勘误：双 scope 初判有误，补档 b29107e7e）；infra/semantics/browsers/syntax 四通道 face 逐键兑现）：[批十六证据](evidence/2026-11-22-dc3-batch16-reconciliation-and-closure.md) + [逐文件 JSON](evidence/2026-11-22-dc3-batch16-reconciliation-and-closure.json)；余簇缺口（11-20 快照）：rendering ≈9,164 / syntax 余量=pin 缺失 26 + 驱动变体 3 + 无扫描链 43-19(template 批十一落地)=24 键（speculative-parsing 127 键此前不在 syntax 余量账内，批十二新入账）（webappapis 3,672 已批四接入余 126 键挂账见批四证据；browsers window/origin 通道分母 234 键已批五接入余 102 键挂账见批五证据；semantics 补簇 428 键已批六接入余 197 键挂账见批六证据；canvas 4,240 已批七接入余 pin 缺失 135 键 + manual 门 469 键挂账见批七证据；syntax parsing+fragments 262 键已批八接入余 72 键挂账见批八证据；infrastructure+五小簇 193 键已批九接入余 61 键挂账=内容门 42 + lane 缺位 4 + .xhtml 1 + pin 缺失 6 + 记账 8，见批九证据） |
| DC-3 全量对账 | 净 +38,318/校准线余 38,977（原线余 42,682）；pin 维持 31597693 已拍板，余量取决于行为刀位与载体边界 | 2026-11-27 维持 pin 校准验收线 **≥148,391**（净增 ≥77,295，仅扣实测 `post_pin` 漂移 3,705，勘误批十九 15,429S；另单列 `pin` 内非单文档载体硬边界 5,660/Chrome 5,404，对应单文档 Chrome 上限约 146,099，见 [2026-11-27 核账证据](../wptfyi-dom/evidence/2026-11-27-wpt-rev-pin-drift-audit-and-dc3-calibration.md)）；原跨周期验收线 152,096 未到（当前 109,414，净 +38,318）；45556963936（批四十六收账，快照 coverage-2026-11-25 同日第三覆写 09:34:26Z 落 78a4588cf＝rerun 自愈落账首演，manifest 恒 056c528ccb 第十八窗零漂移）：html 面 109,425→109,414＝**−11＝净 +38,318**（构成＝semantics +1 dialog 回位双键对冲 rendering −12 svg-inline 408→396 截断＝**刀面 +209 全在 html/ 域外＝face 零刀面四连**）；窗码图＝五码刀全分片首跑窗＋attempt-1 双失败 rerun 自愈首演（attempt-1＝53 shard 绿＋test262-language 败 log 被清空＋aggregate Merge digest-mismatch 瞬态；rerun --failed attempt-2＝aggregate 同 attempt 重评估自跑落快照＝run success；completed 后 rerun API 全锁＝本地聚合复现兜底变双证三证）；窗内码刀读数＝k18+k18b dom/events 66→132 满仓 EXACT（k16 +11→k17 +55→k18 +66 三刀链收官＝对端刀⑱交叉互证闭环）＋k107 合面 +68＋k108 +3 逐字＋k109 合面 +72（css-mixins 六键 +52＋random-in/sibling +20）；三口径＝A/B −184 vs zw_passes −184 vs 组行 −184＝口径差 0 三连；负面带＝editing/run 92,998 −445 出带加深二读＋dom/ranges 41,702 第 23 采样外穿二连＋css-color −185 九读镜像带＋getAnimations 17→1 wobble＋corner-shape +9 churn 十读；正面＝gethtml 3,450→3,798 八读 +348 三读连续正向；full_pass 63,690→63,700（+10）＋covered 恒＋本地三证＋护栏未触发＋合成 Fail 六读 103=103＝GONE/NEW 0 五连＋布防第十六窗六课（rerun 前归档 log/aggregate digest-mismatch 瞬态/config 回显甄别/rerun --failed 语义/shas 三段式/cp 先查目标/ab.py 去重口径）：[批四十六证据](evidence/2026-11-25-dc3-batch46-run-reconciliation-five-knife-window-k18-full-66-132-k107-plus68-k109-plus72-ab-minus184-gap-zero-face-minus11-aggregate-self-heal.md) + [逐文件 JSON](evidence/2026-11-25-dc3-batch46-run-reconciliation-five-knife-window-k18-full-66-132-k107-plus68-k109-plus72-ab-minus184-gap-zero-face-minus11-aggregate-self-heal.json)；45536569566（批四十五收账，快照 coverage-2026-11-25 同日第二覆写 05:17:22Z 落 168142d04，manifest 恒 056c528ccb 第十七窗零漂移）：html 面 109,428→109,425＝**−3＝净 +38,329**（构成＝semantics −3＝onblur 5→3 水位带四读回 3＋dialog 3→2 episode 四读＝交替带单窗回吐不定谳；rendering 2,781/infra 635 新基恒＝**刀面 +169 全在 html/ 域外＝face 零刀面三连**）；**窗码图＝十二码刀全分片首跑窗**（54× dea1943b3 dispatch HEAD 自推零易主五连＋1× 2542e606 唯 aggregate docs-ahead 第九演；谱系 dea1943b3 ⊂ 2542e606＝窗外实列 docs＋码刀五笔 k107/k108/k18/k18b/k109 零窗面全部顺延；**布防侧普查时点课**＝k106 ζ 落树在批四十四普查之后、dispatch 前 22m＝预布漏计＝收账普查须贴近 dispatch 时点重验）；**窗内码刀读数＝k106 ζ 5fb707c0e MQ/CQ 条件 CSSOM 表面化双域 +114 首读兑现**（mediaqueries +90＝113→203 16 页均匀开面 prefers-* 族＋css-conditional +24＝at-container-parsing +15＋at-container-serialization 0→9 D6 锚逐字）＋**k17 44ba2a03d 激活链全分片首跑＝dom/events +55 逐字**（Event-dispatch-single-activation 11→66＝k16 +11→k17 +55 双刀链 +66 收官形，残 66F 恰为 k18 域＝对端刀⑱交叉互证闭环）＋k103 γ2＋k105 ε＝random-computed 150→154＝满仓收官九读＋k104 δ corner −2 churn 九读＋k17b 零 suite 面；**三口径＝A/B +490 vs zw_passes +490＝口径差 0 双向零差二连**；负面带＝editing/run 93,443 四读仍出带收窄（er0 +123＋er2 +639 回＋er1 −289 截＝trio +437）＋dom/ranges 41,800 双缘外穿第 22 采样（dataChange −201＋replaceData −184＝−385 账归 wptfyi-dom）＋transitions −7＋corner-shape −2；正面＝gethtml 3,172→3,450 七读回位 +278（距 4,688 差 1,238）；full_pass 63,689→63,690（+1＝random 满仓首过）＋covered 74,189 恒＋分母恒＋本地三行逐字同双证三连＋护栏未触发＋合成 Fail 五读 94=94＝GONE/NEW 0 四连＋run 2h20m1s 慢边回带内＋布防第十五窗一小课（waiter 29 轮一次成功＋autodl ~8m 慢边二演零事故＋shas 零空行五连〔前台 5min 墙钟截断→nohup 后台重跑补齐＝后台跑为常规形〕＋在位等待零跨会话损失）：[批四十五证据](evidence/2026-11-25-dc3-batch45-run-reconciliation-twelve-knife-window-k106z-dual-domain-plus114-k17-chain-66-verbatim-ab-plus490-gap-zero-face-minus3-water-band.md) + [逐文件 JSON](evidence/2026-11-25-dc3-batch45-run-reconciliation-twelve-knife-window-k106z-dual-domain-plus114-k17-chain-66-verbatim-ab-plus490-gap-zero-face-minus3-water-band.json)；45517085385（批四十四收账，快照 coverage-2026-11-25 新日首写 02:15:38Z 落 fdb8fd978，manifest 恒 056c528ccb 第十六窗零漂移）：html 面 109,389→109,428＝**+39＝净 +38,332**（构成五页全列＝rendering +25 svg-inline 383→408 regs 648 回满＋infra +10 messagechannel.any.worker 105→115 regs 137 回满＋semantics +4＝onblur 3→5 水位带三读回上带＋dialog 2→3 episode 三读回位＋track-cues 族总 2→3＝sorted-before-dispatch 0→1 首过换员形；**零刀面**＝刀⑮ TT/k16 events 均不在 html/* 路径）；**窗码图＝双 docs 分层＋k17 码刀 2 分片窄落窗**（40× 92abb4b5a dispatch HEAD 自推零易主四连＋12× 421f9b074 s746 docs-only +2m＋2× 44ba2a03d k17 +9m editing-run-10/catch-all-2 窄落＝批三十八刀④窄域特例＝零 suite 面兑现〔目标域 wptfyi-dom 电池不在 coverage 套件集〕＋1× 6df72d978 k106 布防 docs 唯 aggregate 第八演；谱系 92ab ⊂ 421f ⊂ 44ba ⊂ 6df7；**k103/k104/k105 仅入 aggregate 零窗面顺延＋k17b 完成后 +90s 落树未跑顺延**）；**窗外码刀读数＝刀⑮ TT +180 逐字精确**（Node-multiple-arguments 0→90×2＝自报 90+90 全清；TT 1,491→1,671；TT 页全帧内零帧损；ab44.json 键级 quirk 留档＝直接工件复量权威）＋**k16 dom/events +11 逐字**（Event-dispatch-single-activation 0→11＝自报 132F→121F）＋k99/k100/k102 random 电池三刀首跑合读 +10（random-computed 140→150 五读连涨 127→132→140→150 页级不定谳）；**三口径＝A/B −1,077 vs zw_passes −1,077＝口径差 0 双向零差归零**（+140→+8→0）；负面三带＝editing/run 93,006 下缘外穿四读（er0 −345＋er2 −855 截＋er1 +118＝trio −1,082 截断搬家五演）＋gethtml −564 六读再截（3,736→3,172 高幅震荡带确立距 4,688 差 1,516）＋flexbox −110 position-absolute-013 镜像回吐归渲染流账；正面＝css-color +70 镜像带七读完美反对称封环（−136/+136/−130/+130/−70/+70）＋dom/ranges 42,185 回带内第 21 采样（dataChange +149＋replaceData +199）＋corner-shape +12 churn 八读；full_pass 63,684→63,689（+5＝TT +2＋semantics +2＋color/web-animations +1×2−editing −1）＋covered 74,189 恒＋分母恒＋本地三行逐字同双证＋护栏未触发＋合成 Fail 四读 94=94=94 同提取器三连恒（历史 103 系含续行宽度读数口径注记留档）＋run 1h57m3s 快边新纪首破＋布防第十四窗零新课（waiter 25 轮一次成功＋autodl ~6m52s 慢边一演零事故＋shas 零空行四连＋在位等待零跨会话损失＋收账侧基线路径课留档）：[批四十四证据](evidence/2026-11-25-dc3-batch44-run-reconciliation-k17-narrow-landing-tt180-verbatim-gap-zero-face-plus39-env-only.md) + [逐文件 JSON](evidence/2026-11-25-dc3-batch44-run-reconciliation-k17-narrow-landing-tt180-verbatim-gap-zero-face-plus39-env-only.json)；45494445571（批四十三收账，快照 coverage-2026-11-24 同日第五覆写 23:53:41Z 落 9a1976811，manifest 恒 056c528ccb 第十五窗零漂移）：html 面 109,401→109,389＝−12（构成＝刀面 +25＝html/syntax +24 刀⑬ html5lib math/svg/foreign-fragment 各 +8＋webappapis +1 刀⑭ parseHTML 面−环境截断 −35＝rendering −25 svg-inline regs 648→599＋infra −10 messagechannel.worker regs 137→127 截断搬家入 face 域首演−semantics −2 modal-dialog episode；rendering 零变化行不适用）；**窗码图＝均匀码窗 docs 分层携带变体首演**（41× 77fbff6a3 dispatch HEAD 自推零易主三连＋13× 5c03a1220 R6510 docs-only +4m 宽域拉到＝谱系 77fb ⊂ 5c03 ⊂ 3377 docs-only 超集码面全同归因零混淆＋1× 3377ef780 唯 aggregate 同形第七演）；**窗外七码刀读数兑现＝A/B 总 P +2,146 单窗最大面**＝san 三刀合面 +122（P 584→706＝F 172→50 深收敛；basic-filtering +64＋parseHTML +20 刀⑭逐字＋sethtml 链 +23＝刀⑫；javascript-url +10＋names +3＋html5lib +2＝刀⑬ 余量 ~+63 候选；自报可归和 59）＋TT 交叉兑现（刀⑫ 面 +3 差 −1）＋kc5r94 font-palette 五键全开 +65 首读大面＋kc5r95 animations net +14 内（getAnimations 1→17 六读回位＋event-dispatch 截断对冲）＋kc5r96 color −70 内淹没＋cf5 fmt 二读零面；**三口径＝A/B +2,146 vs zw_passes +2,138 口径差 +8 帧构成小形二读**；正面三带＝editing/run 94,088 回带（er0 multitest +453 满仓 TO 清＋er2 +543＋er1 +116 三截全回）＋dom/ranges 41,837 回带内第 20 采样（dataChange +92＋replaceData +70）＋gethtml +639 五读大回位（3,097→3,736 距 4,688 差 951＝DSD 108→109 十三腿交替带回）；负面＝css-color −70 镜像带六读（regs 3,753→3,684 截断形首见＝kc5r96 同域淹没）＋corner-shape −10 churn 六读；full_pass 63,679→63,684（+5）＋covered 74,189 恒＋分母恒＋本地三行逐字同双证＋护栏未触发＋合成 Fail 三读 103=103 恒＋flexbox position-absolute-013 0→110 regs 1→432 大面回位归渲染流账＋run 2h7m20s 回带内＋布防第十三窗零新课（waiter 27 轮一次成功＋autodl ~2m21s 快下载三连＋shas 零空行三连＋在位等待零跨会话损失）：[批四十三证据](evidence/2026-11-24-dc3-batch43-run-reconciliation-seven-knife-uniform-window-ab-plus2146-record-face-minus12-truncation-offset.md) + [逐文件 JSON](evidence/2026-11-24-dc3-batch43-run-reconciliation-seven-knife-uniform-window-ab-plus2146-record-face-minus12-truncation-offset.json)；45468215603（批四十二收账，快照 coverage-2026-11-24 同日第四覆写 21:16:03Z 落 8862fa3ae，manifest 恒 056c528ccb 第十四窗零漂移）：html 面 109,403→109,401＝−2（构成＝html/semantics −2＝checkable-active-onblur 5→3 onblur 3↔5 水位带二读＋webappapis 1,541 恒＝script_009 二读恒＋emptyish 二读恒 5＝两形关闭；rendering 零变化）；**窗码图＝半窗携带第四演＝携码超集首演**（51× 2398ca8a6 dispatch HEAD＝批四十一收账自推零易主二连＋3× cf5dc15ad cargo fmt 纯形刀 +9m 三晚起分片〔css-face-a＋test262-builtins＋catch-all-1〕＝谱系 2398 ⊂ cf5 ⊂ 7197 晚起分片亦带全五刀＝**五刀全分片窗实锤**＋1× 7197fb154 s741 docs 唯 aggregate 同形第六演）；**五码刀读数兑现＝san 双刀合面 +169 逐字精确**（刀⑩ +143＋刀⑪ +26 自报和精确＝P 415→584/F 341→172/subs 757 恒；刀⑩ 域 +140＝sethtml-tt 129＋immutable +5＋parsehtmlunsafe-tt +6；刀⑪ 域 +28＝config +18＋modifiers +10 自报差 +2）＋**口径差 +140 帧构成形首演**（刀⑩ 三 tentative 页三家分母帧外＝suite +169 vs 组行 sanitizer-api 368→397 仅 +29＝非漂移，恒偏移 ~18.4k 两端相消不再成立首窗）＋kc5r93 合面 +39（vtn +20 自报 21 差 −1＋css-values ident() 家族 +19）＋kc5r92 math-depth +4 首读兑现＋kc5r91 +5 自报 +1 差 +4＝五刀合面 suite 级 +217；A/B 总 P **−79 vs zw_passes −219 口径差 +140**（帧构成）；负面带＝editing 92,976 下缘外穿三读（er0 multitest 全回 +696＋er2 delete −611＋er1 −166＝截断 er0↔er2/er1 搬家环境形再证）＋dom/ranges 41,675 二次外穿第 19 采样（dataChange −233＋replaceData −117＝双缘带再证）＋corner-shape −4 churn 五读；正面 gethtml 四读 **+135 反转回位**（2,962→3,097 regs 2,963→3,098 截断缓和 135 条回录＝距 4,688 全量远缓和非回位；web-components 组行 +135 全由 gethtml＝DSD 恒 108）＋TT 十读破形二连 1,483→1,488（时序候选，刀⑫ TT+4 下窗入归因分离注意）＋domparsing 持位 1,312→1,313；full_pass 63,674→63,679（+5）＋covered 74,189 恒＋分母恒＋本地三行逐字同双证＋护栏未触发＋合成 Fail 新法二读 103=103 恒（ab.py 提取器定义存档结清批四十勘误候选）＋run 2h1m1s 快边二演＋布防第十二窗零新课（waiter 25 轮一次成功＋autodl ~2m24s 快下载新快边二演＋shas 零空行二连＋在位等待零跨会话损失）：[批四十二证据](evidence/2026-11-24-dc3-batch42-run-reconciliation-five-knife-full-carry-san-double-verbatim-frame-gap-140.md) + [逐文件 JSON](evidence/2026-11-24-dc3-batch42-run-reconciliation-five-knife-full-carry-san-double-verbatim-frame-gap-140.json)；45437133238（批四十一收账，快照 coverage-2026-11-24 同日第三覆写 18:40:40Z 落 60d1db094，manifest 恒 056c528ccb 第十三窗零漂移）：html 面 109,404→109,403＝−1（构成＝html/webappapis −1＝html-syntax script_009 1→0 document.write 刀位残差域抖动＋html/semantics 净 0＝onblur 3→5 水位带回 5P＋2 与 emptyish-script-elements 7→5 −2 对消单窗不定谳；rendering 零变化）；**窗码图＝半窗携带第三演**（48× 4dc925d64 dispatch HEAD＝批四十收账自推零易主＋6× c5818cb57 刀⑩ sanitizer dispatch 后 +5m28s 落树被 6 晚起分片拉到〔editing-run ×3＋forms-clip＋test262-misc＋syntax-dom〕＋1× 88fea2a93 R6430 docs 唯 aggregate docs-ahead 树含窗外五码刀不跑套件；**刀⑩ 自身套件分片 catch-all-8 baseline 码面＝刀⑩ face 本窗零现顺延批四十二**＝携码刀套件分片归因新课）；**窗外四码刀全分片携带读数兑现＝刀⑨ domparsing +48P/−48F 逐字精确**（1,264→1,312 subs 恒，四键 +11/+2/+17/+18，分片 baseline 归因纯）＋css-values 四刀合面 +37 vs 自报和 +38 差 −1（kc5r88 +29＋gCS +1＋kc5r90 +8＝random 族六键全正向 7/21/2/1/3/3，单键合翻转候选，full_pass_files +4）；A/B 总 P **−1,984＝zw_passes 口径差 0 精确闭合**（批四十 −3 差消解）；负面三带＝gethtml −1,726 截断三读加深（−913→−1,307→−1,726 单调加深候选，分片 baseline＝环境形实锤）＋editing −705（93,057）下缘外穿二连（er0 −1,071 深截＋er1 −45＋er2 +411 回位）＋css-animations −15 getAnimations 17→1 四读回位；正面 dom/ranges +247（42,025）停摆带第 18 采样回带内＝双缘带定谳强化＋color +130 镜像带四读对称＋position-absolute-013 二读回位关闭＋interpolation 族宽带零位移持位；full_pass 63,670→63,674（+4）＋covered/分母恒＋本地三行逐字同双证＋护栏未触发；观察清单（TT 九读破形 1,483＝script-enforcement-003 +1/san 415 持位刀⑩⑪未携正确零现/CE·SD 十七窗持位/DSD 第十一腿 108/selection 八读 48,902/track-cues 十九演 3P/负向两形十五窗/合成 Fail 报告扫描 100=100＋批四十 103 口径勘误候选）＋run ~2h14m24s 回带内＋布防第十一窗零新课（快下载 ~4.5m 新快边候选＋shas 零空行零复发＋在位等待零跨会话损失）：[批四十一证据](evidence/2026-11-24-dc3-batch41-run-reconciliation-half-window-knife10-carry-domknife9-verbatim-face-minus1.md) + [逐文件 JSON](evidence/2026-11-24-dc3-batch41-run-reconciliation-half-window-knife10-carry-domknife9-verbatim-face-minus1.json)；45405289405（批四十收账，快照 coverage-2026-11-24 同日覆写 15:37:38Z 落 c1e98b9c7c，manifest 恒 056c528ccb 第十二窗零漂移）：html 面 109,404→109,404＝**持位零变化**（20 组行全零动＝六刀全在 html/ 外；rendering 零变化）；**窗码图＝均匀码窗**（43× 9dc352bfd dispatch HEAD＋11× a538eb037 本流布防 docs 晚起分片拉到＋1× 371be6508c aggregate docs-ahead 树含窗外三码刀不跑套件＝54 套件分片码面逐字同＝归因窗纯净）；**窗外六刀读数全兑现**＝刀⑦ +18 逐字精确（CustomElementRegistry 27→45）＋刀⑧ +15 逐字精确（element-mutation 0→15 页全绿）＋kc5r87 +19 逐字精确（shorthand-001 0→16＋overflow-valid 15→18＋清单外溢出 cssom/overflow-serialization +3）＋kc5r86 净 +3 候选读（properties-value-003 +4/inherit-003 −1 单窗不定谳）＋cssom 刀 +2 F2P 精确（columns-shorthand-reset-wrap 1→3＝**批三十九吸收形预布修正**＝键名甄别勘误）＋PR #323 零行为面兑现；A/B 总 P **−3,712**（zw_passes −3,715＝口径差 −3 照记）；负面三带＝dom/ranges −931 **停摆带第 17 采样下缘外穿**（dataChange 1211→716＋replaceData 1146→710＝带暂记 41,778~42,709）＋editing −1,349 下缘外穿深落（er0 −202/er1 −408/er2 −739＝带暂记 93,762~95,442）＋gethtml −1,307 截断二读加深非回归＋color −130 镜像带三读＋flexbox −110 position-absolute-013 regs 432→1 新截断形候选单窗不定谳；正面 ~+50 interpolation 族宽带＋getAnimations 1→17 回位＋corner-shape 135→141 震荡带；full_pass 63,662→63,670（+8）＋covered 74,189 恒＋分母恒＋本地三行逐字同双证＋护栏未触发；观察清单全持位（TT 八读 1,482/domparsing 六读 1,264 刀⑨未携正确持位/san 415/CE·SD 十六窗回位 2,910+2,910/DSD 第十腿 109/selection 七读 48,902/track-cues 十八演 3P/closedby-complex −12 二读未复现关闭/负向两形十四窗/合成 Fail 103=103 页级 GONE 0/NEW 0）＋run ~2h01m04s 批三十七快边带复现＋布防第十窗（blob 瞬断退避零损失＋shas 空行定向补提取＋在位等待零跨会话损失＋nohup cd 坑记档）；窗外三码刀 kc5r88/刀⑨/gCS px 锚全数顺延批四十一：[批四十证据](evidence/2026-11-24-dc3-batch40-run-reconciliation-uniform-code-window-six-knives-face-hold.md) + [逐文件 JSON](evidence/2026-11-24-dc3-batch40-run-reconciliation-uniform-code-window-six-knives-face-hold.json)；45369836111（批三十九收账，快照 coverage-2026-11-24 同日覆写 12:12:30Z 落 e98b3a243，manifest 换代 e00a7b14e8→056c528ccb 第十一窗＝分母漂移 +61 文件/+282 子测试另报不入账）：html 面 109,412→109,404＝−8（构成＝html/infrastructure messagechannel +4 键级抖动带恢复＋html/semantics −14＝onblur 5→3 水位震荡＋dialog-popover-closedby-complex 24→12 新面 −12 单窗不定谳＋dialog-focus −1＋track-cues 十七演回 P＋webappapis +2；rendering 零变化）；**窗码图＝半窗携带第二演**（50× a6581f10a dispatch HEAD＋4× 61a7edb2b cssom 刀 dispatch 后 +6m44s 落树被晚起 4 分片拉到＋1× 1e81edff5 唯 aggregate docs-ahead 不跑套件；cssom 刀 face 吸收形＝其 multicol F2P 2 两键已被 multicol 三刀先行翻转，批四十携带窗预期读 ~0）；**窗外六刀全分片携带窗读数＝刀⑤ 大刀 DSR 域自报逐字兑现**（property-reflection-idl-setters 225→2,910＝+2,685 恒等纯翻面＝批二十五 CE·SD −2,772 溢出面回摆定谳闭合＋attachment +68＋fixture 族五页＋sanitizer +1＋setHTMLUnsafe.html +2 直接页 face）＋刀⑥ +31 逐字精确（define 48→70＝22F→0F＋define-customized-builtins +1＋CustomElementRegistry +8 接口页外溢）＋刀④ 面 Element-customCR +2/ShadowRoot-init-customCR +1＋交互窗＋multicol 三刀 +118＝自报 98+14+6 逐字精确（column-count +37/column-width +37/discrete +42/wrap 键 ×2）；gethtml −913（regs −912）＝刀⑤⑥ 页预算截断 CI 环境差如实记（自报 −371；非回归）；A/B 总 P **+2,516＝零 zw_only 差三口径精确闭合**；负面 wobble 带（css-animations −18＝getAnimations 17→1 批三十三形复现＋corner-shape −22＝批三十八 +24 二读回位定谳强化＋css-transitions −2 镜像回吐＋backgrounds −1 四连）＋dom/ranges **+540＝停摆带第 16 采样上缘外穿新高**（regs+P 双升 +539＝带暂记 42,022~42,709）＋editing/run +8 带内回位；full_pass 63,652→63,662＋covered 恒＋zw_passes +2,516＋本地 face 109,404 双证＋护栏未触发；观察清单全持位（TT 七读/domparsing 五读/selection 六读/DSD 第九腿 108/负向两形十三窗/合成 Fail 103=103 GONE 0/NEW 0）；PR #322 perf hit_test 首入窗＝timing 干扰变量照记（run ~2h16m48s 回带内）＋布防第九窗零新课（poll26 网络抖动手动补 RUN_DONE 批三十课幂等承接＋韧性下载第四窗零事故＋aggregate 先 fetch 再判 docs-only 首实战确认）：[批三十九证据](evidence/2026-11-24-dc3-batch39-run-reconciliation-wc-dsr-mass-recovery-cesd-plus2685-multicol-plus118-face-minus8.md) + [逐文件 JSON](evidence/2026-11-24-dc3-batch39-run-reconciliation-wc-dsr-mass-recovery-cesd-plus2685-multicol-plus118-face-minus8.json)；45345696071（批三十八收账，快照 coverage-2026-11-24 同日覆写 09:23:15Z 落 c9c584ed0，manifest 恒 e00a7b14e8 零漂移第十窗）：html 面 109,417→109,412＝−5（构成＝html/infrastructure messagechannel −4 键级抖动带截断＋html/semantics track-cues −1 十六演交替带 F；rendering 零变化）；**窗码图破形＝刀④ 半窗携带新形首例**（40× 6ea86a6ea＋14× 85c872f28＝dom 流刀④ dispatch 后 +2m36s 落树被晚起 14 分片拉到＋1× ee5c29562 唯 aggregate；携刀④分片清单全留档＝均匀窗前提不再默认成立，按分片 SHA 逐分片甄别归因）；**窗内三码刀＝刀③ WC 六页 +114P 自报逐字精确（effective-global-registry 18→66＝48F→0F 页全绿逐字）＋shim③ multicol columns-interpolation +21 自报逐字（regs 恒 F2P 21/P2F 0、页全绿）＋73f4d5dcf 恢复恒等性照读兑现**；A/B 总 P −225＝零 zw_only 差三口径精确闭合（负面全落停摆带截断形 dom/ranges −123＋editing/run −255＝regs −307 加深；清单外 wobble corner-shape +24＝F2P 76/P2F 52 双向点位值级形单窗不定谳＋transitions +2/backgrounds +1 镜像带）；定谳两项＝idbcursor +1 回吐 timing wobble＋xhr send-timeout 镜像闭合；R2 二读兑现＝css +829 域持位＋contain-intrinsic-size-interpolation −49 与 img-sizes-auto 真形定谳（归渲染流域照例行）；full_pass 63,652 恒＋covered/分母恒＋zw_passes −225＋本地 face 109,412 双证＋护栏未触发；停摆带第 15 采样 dom/ranges 带内（双升新变体连续两窗未复现）＋editing/run 下缘外穿 −27＝带暂记 95,103~95,442；观察清单全持位（TT 六读/domparsing·san 四读/selection 五读/CE·SD 十四窗逐字/负向两形十二窗/合成 Fail 103=103/text-input-vertical-overflow −1 二连慢截断 watch）；run ~2h14m52s 回带内（批三十七快边未复现）＋布防第八窗一课＝刀④ 半窗携带＋韧性下载第三窗零事故＋脚本三课三窗零复发＋跨流第四起未发生：[批三十八证据](evidence/2026-11-24-dc3-batch38-run-reconciliation-half-window-knife4-carry-wc-plus114-multicol-plus21-face-minus5.md) + [逐文件 JSON](evidence/2026-11-24-dc3-batch38-run-reconciliation-half-window-knife4-carry-wc-plus114-multicol-plus21-face-minus5.json)；45326847882（批三十七收账，快照 coverage-2026-11-24 同日覆写 06:29:51Z 落 92d5fce57，manifest 恒 e00a7b14e8 零漂移第九窗）：html 面 109,426→109,417＝−9（构成＝img-sizes-auto 12→0 新负形首现〔12 全 contain-intrinsic-size 子测试 expected '' got 'none'〕＋svg-inline +3＝批三十六收缩形回吐 wobble 定谳）；**五码刀均匀窗＝R2 css 动画面 +829 大解锁＋刀②续 WC +20 自报逐字＋B-cut multicol +16 逐字**（3e8cdfc12 自报 transitions F2P=93 vs CI +89 环境差如实记；6a8df8cee 六页全限定 effective-global-registry 10→18＝56F→48F 逐字；45efa2584+cd65c9f47 columns-interpolation +13 超门收账形兑现）；A/B 总 P +1,146＝resolve 闭合（zw_only border-radius-interpolation +98＋idbcursor +1 不入 aligned 分子＝分子账 +1,047≈CI +1,048 两口径各自闭合）＋停摆带第 14 采样 dom/ranges −316 带内（批三十六 regs+P 双升新变体未复现＝回吐截断形）＋er2 delete +107 截断回吐/er1 forwarddelete −18 截断首读＋R2 域负溢出候选 contain-intrinsic-size-interpolation −49 全 P→F 单窗不定谳＋小项 ±2（idbcursor_iterating 长持位后首翻）；full_pass 63,643→63,652＋covered 恒＋zw_passes +1,048＋本地 face 109,417 双证＋护栏未触发；观察清单全持位（TT 五读/domparsing·san 三读/selection 四读定谳新平台/CE·SD 十三窗逐字/负向两形十一窗/合成 Fail 103=103 同法互证）；布防第七窗全绿＋shas 新形（aggregate SHA 不在本地对象库＝先 fetch 再判与 cache-key 误抓区分）＋跨流碰撞第三起（96ee337b4 wholesale 误删批三十六 evidence 两文件等，对端 73f4d5dcf/6bccb8472 还原收尾零损失）＋run ~2h01m 新快边（font-mmap 候选观察）；窗外三码刀 a3e299907/96ee337b4/73f4d5dcf 唯 aggregate 捡到＝批三十八全分片预布：[批三十七证据](evidence/2026-11-24-dc3-batch37-run-reconciliation-r2-mass-unlock-wc-verbatim-face-minus9-img-sizes.md) + [逐文件 JSON](evidence/2026-11-24-dc3-batch37-run-reconciliation-r2-mass-unlock-wc-verbatim-face-minus9-img-sizes.json)；45304091946（批三十六收账，快照 coverage-2026-11-24 同日覆写 03:35:19Z 落 9ed72ec31，manifest 恒 e00a7b14e8 零漂移）：html 面 109,426→109,426＝**持位零变化**（构成＝semantics +3＝onblur 5P 回位＋track-cues 十四演 F→P；rendering −3＝svg-inline regs 收缩新形首现＝净 0）；**三码刀窗＝columns 刀 +230 自报逐字精确兑现**（43ca50c9d+3fc122daa 全分片首携：multicol 三键 +198/+18/+14＝F 镜像 P2F=0 subs 恒）＋**d4bd1cec1 刀②归因窗第一读零 face**（registries 域零键变化＋双向扫溢出无新形＝单窗不定谳）；A/B 总 P +611 精确闭合＝停摆形第 13 采样 dom/ranges +417（**regs+P 双升注册完成度新变体**带上缘内 42,608/42,677）＋editing er0 +49/er2 −75（delete 626→551 截断第四读加深）＋css wobble 尾巴（corner-shape −12/event-dispatch regs 19→32 P 恒）＋columns 清单外 +1（css-backgrounds 不定谳）；full_pass 63,640→63,643＋covered 恒＋zw_passes 1,928,825→1,929,436＝A/B 精确闭合＋本地旧 cache face 109,426 双证＋护栏未触发；观察清单全持位（TT 1,482 四读/domparsing·san 二读/selection +44 三读定谳强化/CE·SD 十二窗逐字/负向两形十窗零回位/合成 Fail 61=61）；**布防第六窗＋新布防课＝批间脚本复制 exec 位丢失**（retrydl.sh 失 x 位＝autodl「权限不够」断，上一会话 429 前手动 bash 补跑 167/167 无损＝修复 cp -p/chmod +x＋dl.log 完成形验收）；6a8df8cee 刀②续＋columns B-cut 对＋05d32ab5c font-mmap 批三十七预布：[批三十六证据](evidence/2026-11-24-dc3-batch36-run-reconciliation-columns-knife-230-verbatim-face-hold.md) + [逐文件 JSON](evidence/2026-11-24-dc3-batch36-run-reconciliation-columns-knife-230-verbatim-face-hold.json)；45280793303（批三十五收账，快照 coverage-2026-11-24 新日首写 00:31:38Z 落 3842330c7，manifest 063eb7cae2→e00a7b14e8 换代＝第八窗漂移另报）：html 面 109,427→109,426＝**−1 全落 flake 带**（track-cues Pass→Fail 交替带第十三演＝face 唯一构成；dialog 1/1＋onblur 3P 持位零变化键）；**三码刀均匀窗＝批三十四预布归因读兑现＋新识别刀① 7f8df21ce**（72957ce1e→domparsing +170 subs 恒 F→P／587250e6e→sanitizer +80 regs 扩张 +98／7f8df21ce→web-components +90 自报逐字精确 15 键全 registries/*＝刀域全在 html/ 外 face 零扰自洽；43ca50c9d columns 刀 dispatch 后 27m40s 落唯 aggregate 零套件面影响）；A/B 总 P **+425**＝清单内 +317＋清单外 +108＝分子 +253 差 −64 子测试名级交集差两口径各自闭合；停摆形第 12 采样交替互补（dom +87/editing −63 双带内刀域无关）＝delete 第三读注册截断伴生非码回吐；css 负腿三读回位兑现定谳（getAnimations 17＋event-order regs 4 精确回位＝be78d24cf 嫌疑卸除）；selection +44 单窗不定谳；full_pass 63,642→63,640＋covered 恒＋本地 face 109,426 双证＋护栏未触发＋布防全绿第五窗（waiter cd 课落地＋retrydl 第二轮补齐）＋d4bd1cec1 刀② 00:34Z 落＝批三十六全分片携带预布：[批三十五证据](evidence/2026-11-24-dc3-batch35-run-reconciliation-triple-knife-uniform-window-face-minus1-track-cues.md) + [逐文件 JSON](evidence/2026-11-24-dc3-batch35-run-reconciliation-triple-knife-uniform-window-face-minus1-track-cues.json)；45253935330（批三十四收账，快照 coverage-2026-11-23 同日覆写 22:08:26Z 落 5558ca516，manifest 恒 063eb7cae2 零漂移第七窗分母恒）：html 面 109,430→109,427＝**−3 全落 flake 带**（dialog-overlay 2/2→1/1＝dialog 回稳候选第六演破形转震荡带例行＋onblur 5P→3P 水位震荡例行）；**零码窗**＝54 分片全 60b3dc45d 对批三十三 docs-only＋双引擎刀 72957ce1e（domparsing +118P 自报）＋587250e6e（sanitizer +52P 自报）dispatch 后落唯 aggregate 捡到（批三十一同形）＝归因读顺延批三十五；停摆形第 11 采样交替互补（dom/ranges −424＝42,104 带内＋editing +36＝95,350 带内＝timing 形续证，dom/ 归 wptfyi-dom 账本）；editing +108 二读＝delete 632 持位零回吐＝a2295242d caret 域正向定谳强化；css 负腿二读混合形不定谳维持（corner-shape +13 回位 timing 向＋getAnimations 持 1 不回位＋注册点 wobble 双向）；selection regs 12→8→12 镜像对收口 timing 定谳；负向两形第八窗零回位＋TT 三读 1,482 持位＋CE·SD 第十窗持位＋DSD-opt-in 第五腿 109→108＋track-cues 第十二演三连 P＋color 第六窗零键变化＋domparsing/san 1,094/334 持位＋合成 103=103；A/B 总 P −376＝coverage 分子 −376 精确闭合（零 tentative 差）＝full_pass 63,641→63,642＋covered/分母恒＋本地 face 行 109,427 双证＋护栏未触发＋布防全绿第四窗（run 时长 ~2h12-16m 记档）：[批三十四证据](evidence/2026-11-24-dc3-batch34-run-reconciliation-zero-code-window-face-minus3-dialog-break-shape.md) + [逐文件 JSON](evidence/2026-11-24-dc3-batch34-run-reconciliation-zero-code-window-face-minus3-dialog-break-shape.json)；45229462020（批三十三收账，快照 coverage-2026-11-23 同日覆写 19:28:07Z 落 9d41d5fb9，manifest 恒 063eb7cae2 零漂移第六窗）：html 面 109,428→109,430＝**+2＝净 +38,334**（构成＝dialog-overlay 1/2→2/2＝**dialog 回稳候选第五演兑现为 face** 与本地三连 2P 首次同值＋mapped-attribute-adopt-001 0→1＝写入体域）；**双码刀均匀窗**（be78d24cf renderer 图片取回出临界路径＋a2295242d engine 位置方法族＋stream*HTML 写入体，均 dispatch 前落树全分片携带，55 提取 40×c251c1212＋14×bda7fa14b＋1×1f8635665 祖先链互验＋docs-only 互 diff）；**a2295242d 双正向兑现**＝domparsing 171→1,094（+923，23 键 tentative stream-*/positional-* F→P，对端自报 +297 vs CI +923 环境差如实记）＋dom/ranges +403（Range-mutations 两键 **registration 首次满额**＝批二十四移交对端 dom/ −350 直写形**修复兑现**）＋san +3＋syntax +4＋editing +108（caret 刀候选 vs timing 单窗不定谳）；**be78d24cf 嫌疑面＝css 新负腿两形首现**（getAnimations 17→1＋corner-shape −17＋event-dispatch 注册收缩×2 单窗不定谳；color +49＝−49 逐键镜像对）；A/B 套件面总 P **+1,457** 组行闭合（domparsing +923/dom +403/editing +108/html +5/css +15/san +3/selection·web-animations·shadow-dom 零）＝coverage 分子 +528 两口径各自闭合（tentative 不入 aligned 分子，domparsing 组 138 恒）；full_pass 63,638→63,641；分母漂移 +588 另报不入账＋本地 face 行 109,430 双证＋护栏未触发；负向两形第七窗零回位；TT 二读 1,482 持位；CE·SD 第九窗持位＋DSD-opt-in 第四腿 109 持位；**DP①② 五窗零变化 watch 以码因关闭**；onblur 5P 带读持位；track-cues 第十一演 Pass 持位（键级验证）；dat 170 键字节同＝**write-driver 110 键仍 TO（stream*HTML 刀不解锁 write-driver 形，批十二 loader 怪癖域预期内）**；合成 103=103；布防全绿第三窗＋**布防课两条：A/B 报告 SIGPIPE 丢失（必须 `> file` 重定向）＋shas.sh 缺 cd 假完成（DONE_ALL 非成功证明，脚本自带 cd＋行数验收）**：[批三十三证据](evidence/2026-11-24-dc3-batch33-run-reconciliation-dual-knife-window-domparsing-plus923-face-plus2.md) + [逐文件 JSON](evidence/2026-11-24-dc3-batch33-run-reconciliation-dual-knife-window-domparsing-plus923-face-plus2.json)；45198754756（批三十二收账，快照 coverage-2026-11-23 同日覆写，manifest 恒 063eb7cae2 零漂移第五窗）：html 面 109,425→109,428＝**+3 全落 flake 带**（track-cues Fail→Pass＝交替带第十演两连 F 后回 P 仅记不追＋onblur 3P→5P＝**五连 3P 后六演破形＝回稳判定破形＝5P↔3P 水位震荡形降级例行读数**）；**零新码窗＋全分片基线携带 a3932b528＝TT 面首码归因读四面全零动＝编译适配零行为面定谳**（tt 1,482＋test262 51,907＋csp 199＋CE·SD 第八窗）；55 提取全 CONTAINED 零误抓（40×bf7e188ab＋14×f4908b6f5＋1×5c1890fb14 docs-ahead）＝**shas.sh 收紧 checkout 行锚 fallback 首演有效**；A/B 套件面总 P **−180**＝组行六项闭合（editing −236/css −50/web-animations −1/shadow-dom +1/html +3/dom +103）＝zw_passes 1,928,600→1,928,420＋分母恒 2,279,168＋full_pass 63,638＋本地 face 行双证＋护栏未触发；**停摆形第九演＝editing +258 尖峰证伪再演**（95,442→95,206 带内）＋dom +103 带内＝timing 形续证；css −50 新震荡腿（color −49 非镜像＝四窗 ±34/−136/+136/−49 扩幅震荡 watch）；DSD-opt-in 108↔109 震荡对第三腿；负向两形第六窗零回位（对端监测第三读顺延批三十三）；DP①② 第五演持位；观察清单全持位（合成 103=103 逐套件同）；布防全绿第二窗（autodl＋retrydl 主路径零事故＋瞬时失败退避补齐）：[批三十二证据](evidence/2026-11-24-dc3-batch32-run-reconciliation-face-plus3-flake-keys-and-tt-compile-fix-zero-face-read.md) + [逐文件 JSON](evidence/2026-11-24-dc3-batch32-run-reconciliation-face-plus3-flake-keys-and-tt-compile-fix-zero-face-read.json)；45169842737（批三十一收账，快照 coverage-2026-11-23 同日覆写，manifest 恒 063eb7cae2 零漂移第四窗）：html 面 109,425→109,425＝**face 持位零变化**（track-cues 第九演 media 套件零变化＝b30 Fail 持位，两连 F 仅记不追）；**双 SHA 窗＝窗内真码刀 a3932b528（script-sandbox TT 跳板 rquickjs 0.7 编译适配）落在全部 54 套件分片起跑之后，唯 aggregate 捡到（只聚合不跑套件）＝套件面零码归因维持**；批三十二预布＝TT 面首个码归因读数到期；A/B 总 P +298＝组行五项闭合（dom −118/shadow-dom −1/web-animations +2/css +157/editing +258）＝zw_passes 1,928,302→1,928,600＋分母恒＋full_pass 63,636→63,639＋本地 face 行双证＋护栏未触发；**css 带精确镜像回位**（color-computed-hsl +136 与批三十 −136 同键逐字节镜像对＋borders +18＝对称震荡定谳强化）；**停摆形第八演双边外穿**（editing +258 上缘外穿 95,442＋dom −118 下缘再穿 42,022＝带暂记 42,022~42,677/95,130~95,442）；负向两形第五窗零回位（对端监测第二读未落行为修复）；CE·SD 第七窗持位；DP①② 第四演持位；onblur 3P/4F 五连（回稳判定候选升级）；观察清单全持位（合成 103=103 逐套件同）；下载窗新形＝**egress 503 账号带宽滚动窗**（整包式无续传全弃→逐 artifact 韧形下载器 167/167）＋**cache-key 误抓第三演**（对象存在性捕获＋定向补提取）；布防全绿一窗（批二十九/三十两课落地首演）：[批三十一证据](evidence/2026-11-23-dc3-batch31-run-reconciliation-face-hold-and-code-knife-outside-suite-shards.md) + [逐文件 JSON](evidence/2026-11-23-dc3-batch31-run-reconciliation-face-hold-and-code-knife-outside-suite-shards.json)；45145268804（批三十收账，快照 coverage-2026-11-23 同日覆写，manifest 恒 063eb7cae2 零漂移第三窗）：html 面 109,426→109,425＝−1 唯一构成 track-cues Pass→Fail＝交替带第八演（F P F P F F P F 带内续不追）；**零码刀窗全变化零码归因**（码图同 da82f2226，55 分片三 SHA 全对象存在性验证）；**负向两形第四窗零回位＝对端修复兑现监测通道首读持位**（对端未修）；CE·SD 第六窗持位；DP①② 第三演持位；停摆形第七演 dom/ranges −96 下缘轻微外穿 −33（实测带暂记 42,140~42,677 双侧扩缘）＋editing −29 带内；onblur 3P/4F 四连持位；shadow-dom +1＝DSD-opt-in 回批二十七水位；css −140 震荡带（color −136 regs 收缩扩幅 watch）；观察清单全持位；快照 −268 组行闭合＋本地 face 行双证＋护栏未触发；**布防课二**＝批间 sed 复制残留字面量子目录名 run29（产物落错目录＋A/B 全零伪回归 −1,945,824 识别为缺档形，改名重跑恢复）＋waiter API 抖动 RUN_DONE 手动补写：[批三十证据](evidence/2026-11-23-dc3-batch30-run-reconciliation-zero-code-window-and-autodl-dirname-lesson.md) + [逐文件 JSON](evidence/2026-11-23-dc3-batch30-run-reconciliation-zero-code-window-and-autodl-dirname-lesson.json)；45124287002（批二十九收账，快照 coverage-2026-11-23 同日覆写，manifest 恒 063eb7cae2）：html 面 109,425→109,426＝+1 唯一构成 track-cues Fail→Pass；**零码刀窗全变化零码归因**；**批二十八勘误**（track-cues「Pass 持位」误＝artifact 实 Fail，未下键验键＝批二十六课复发，七演交替带 F P F P F F P）；**负向两形第三窗零回位（零码窗下 dom −441 对照）＝timing 假说弱化、码形主导证据加强**（③③b／③③a+③⑤ 主嫌证据链已移交对端）；CE·SD 第五窗持位；DP①② 第二演持位（+49 组行读数稳定）；停摆形第六演 dom/ranges −441 回撤带内（批二十八带外上穿单窗尖峰证伪）＋editing −20 带内；css +16 镜像震荡带（color +34 精确回位）；观察清单全持位；快照 −444 组行闭合＋本地 face 行双证＋护栏未触发；布防课 autodl 等待窗击穿＝RUN_DONE 后幂等重跑成功：[批二十九证据](evidence/2026-11-23-dc3-batch29-run-reconciliation-zero-code-window-and-negative-third-window.md) + [逐文件 JSON](evidence/2026-11-23-dc3-batch29-run-reconciliation-zero-code-window-and-negative-third-window.json)；45109059524（批二十八收账，快照 coverage-2026-11-23 同日覆写，manifest 恒 063eb7cae2 零漂移）：html 面 109,424→109,425＝+1 唯一构成 dialog 回位（flake 交替带第二演）；**DP①② 双向账**＝唯一窗码刀 4c1816d14 兑现组行 +49 vs 自报 +41（domparsing +17 逐字精确＋CE +24 组行级精确/套件 +23 regs 口径差＋sanitizer +8 清单外正溢出＝对端净零自报冲突如实记）；tt 1,482 持位；**负向两形第二窗零回位零加深＝判读窗顺延**；CE·SD 第四窗持位；停摆形第五演 dom/ranges +306 **带外上穿**（dataChange 新高 1,179）＋editing −125 带内；观察清单全持位（合成 Fail 103=103 两侧）；快照 +201 组行闭合＋本地 face 行双证＋护栏未触发：[批二十八证据](evidence/2026-11-23-dc3-batch28-run-reconciliation-dp12-verbatim-and-stall-band-breakout.md) + [逐文件 JSON](evidence/2026-11-23-dc3-batch28-run-reconciliation-dp12-verbatim-and-stall-band-breakout.json)；45091003913（批二十七收账，快照 coverage-2026-11-23 同日覆写 7542fd567）：html 面 109,428→109,424＝−4 全落 html/semantics flake 带（onblur 5P→3P＋track-cues 交替带第五演＋dialog 3→2 新形）＝零窗口码归因；**TT 两刀双向账**＝tt 套件 1,368→1,482（+114：③③b +88 与自报逐键精确同值＋③⑤ 名单域 +11＋交互窗 +15）组行 1,343→1,447 两口径闭合＋san 323 零键变化；**负向扫溢出两形移交对端**（test262 −13 Function 构造器域＝③③b collateral 嫌疑／csp −4 timer-eval 签名＋页级 Timeout＝码/timing 并存单窗不定谳）；CE·SD 第三窗持位；停摆形第四演带内（dom/ranges 42,371/editing 95,358）；分母漂移 a3830cd8f7→063eb7cae2 另报不入账＋本地复现 face 行双证＋快照 +301 闭合＋护栏未触发：[批二十七证据](evidence/2026-11-23-dc3-batch27-run-reconciliation-tt-dual-knife-verbatim-and-negative-spillover.md) + [逐文件 JSON](evidence/2026-11-23-dc3-batch27-run-reconciliation-tt-dual-knife-verbatim-and-negative-spillover.json)；45077609991（批二十六收账，快照 coverage-2026-11-23 新日首写）：html 面 109,427→109,428＝③b②＋③③a 兑现 tt +87（组行同值清单内全落第二演：block-string 族＋setTimeout/setInterval +4）＋san 323 持位＋**CE·SD −2,772 持位第二窗**（idl-setters 225P/2,685F 注册不变全同值＝不修不加深；③③b 081d40b4a 落窗外归批二十七）＋**停摆形第三采样交替互补**（dom/ranges −247 vs editing/run +223 完全回位≈批二十四水位＝三窗零码关联 timing 形定谳强化）＋**track-cues 勘误**（批二十五「持 Pass 第二连演」误＝artifact 实 Fail，组行 +1＝onblur +2 与 track-cues −1 净和；四演交替带非收敛不再追）＝face +1 唯一构成；观察清单全持位＋css 带镜像震荡（−14→+14/+7→−9）；快照 +73 组行闭合＋本地复现逐字同＋护栏未触发：[批二十六证据](evidence/2026-11-23-dc3-batch26-run-reconciliation-tt-knife-second-window-and-stall-oscillation.md) + [逐文件 JSON](evidence/2026-11-23-dc3-batch26-run-reconciliation-tt-knife-second-window-and-stall-oscillation.json)；45063183178（批二十五收账，快照 442d0e6a1 同日覆写）：html 面 109,408→109,427＝TT/Sanitizer 刀簇正向面兑现（Sanitizer interface object 曝光 16 F→P＋setHTML 家族 +4＝html/dom +18；tt 套件 +338 组行同值＝③b① 全落清单内、san +263 组行 +242 口径各自闭合）＋**CE·SD −2,772 溢出**（property-reflection-idl-setters 2,910→225 P→F 整面翻红＝对端看门狗盲区，coverage 通道唯一探测器，移交对端定谳修复）＋dom/ranges +120 无修复回位（批二十四 4fb594667 归因降级＝停摆形 timing 敏感）＋editing/run −220 同款停摆形（timing vs 码两假说并存）；观察清单全持位；快照总差 −2,286 组行闭合＋护栏未拦截总回落（wptfyi-data 域观察）：[批二十五证据](evidence/2026-11-23-dc3-batch25-run-reconciliation-tt-cluster-both-faces-and-ce-sd-spillover.md) + [逐文件 JSON](evidence/2026-11-23-dc3-batch25-run-reconciliation-tt-cluster-both-faces-and-ce-sd-spillover.json)；45049069340（批二十三码）收账（快照 coverage-2026-11-22）：html 面 109,404→109,408＝per-global +3 精确兑现（第 8 例 CI 闭环，webappapis 1,537→1,540，残 3F navigator 别名刀位挂账）＋track-cues +1 带外回摆（flaky 候选）；观察清单四项持位判定（write TO 恒定成立不再追/interestfor −3/variant nameset 逐字同/合成 Fail 扫描）；邻账 edf8ce921 TT 刀兑现 tt +912/san +21（组行差＝清单外三键 zw_only 分母契约非异常）＋4fb594667 编辑刀首窗 editing +96 正向、dom/ −350 对端碰撞归 wptfyi-dom 待定谳（消失子测试＝nodeValue/textContent/data/replaceData 直写形，本地 FILTER 复现页级 TO）；快照组差 +632＝1,930,093→1,930,725 闭合：[批二十四证据](evidence/2026-11-23-dc3-batch24-run-reconciliation-perglobal-editing-knife-and-dom-collision.md) + [逐文件 JSON](evidence/2026-11-23-dc3-batch24-run-reconciliation-perglobal-editing-knife-and-dom-collision.json)；批二十四备料＝TO 面 83 键根因定谳收口（script/stylesheet 车道探针三车道同形＋逐键归因＋四键 dw 非）：[根因定谳证据](evidence/2026-11-23-dc3-batch24-speculative-to-face-rootcause-probes.md) + [逐文件 JSON](evidence/2026-11-23-dc3-batch24-speculative-to-face-rootcause-probes.json)；批二十三备料＝per-global 支撑闭包（object-association.js 全局缺档＝隔离律第 8 例全局变体）57 脚本补拉，本地实跑 1 Fail→6 注册/3P/3F，+3P 批二十四兑现：[批二十三证据](evidence/2026-11-23-dc3-batch23-navigator-object-support-closure.md) + [逐文件 JSON](evidence/2026-11-23-dc3-batch23-navigator-object-support-closure.json)；45028417732（批二十一码）收账（快照 c22c3c0de）：html 面 112,102→109,404＝过滤纠偏 −3,002 精确兑现（三键 48/1,003/426＝1,477P/5,822 注册与本地探针逐字同、同值检测互异，第 7 例闭环）＋non-object +4 兑现（第 6 例闭环）＋dat +98/预期 +118（url 驱动兑现、write/write_single 110 键 CI 全 TO＝document.write 刀位挂账 −20）＋对端 ec4ef28dc RT 切片 2 溢出 +204（popover-invoking-attribute 0P→204P＋command/interest 反射 +3−interestfor −3 反转红归 RT 流域）＋onblur flaky −1 带内回摆；邻账 dom/ +222（5e217bdba 兑现）、web-components RT 三键注册全开 +8,640（CE·SD 邻账）、san/tt 首批 39P/31P（829c56fb1 兑现）：[批二十二证据](evidence/2026-11-23-dc3-batch22-run-reconciliation-three-fixes-and-rt-spillover.md) + [逐文件 JSON](evidence/2026-11-23-dc3-batch22-run-reconciliation-three-fixes-and-rt-spillover.json)；45017894086（批十九码）收账（快照 c7725c4de）：html 面 107,392→112,102＝dom +4,479（三查询键兑现但揭全页未过滤虚增＝subset-tests-by-key.js syntax-dom 分片恒缺，隔离律第 7 例，40 脚本补拉）＋semantics +231（批十八 14 键 230P＋onblur +1；−4＝non-object 4 json 缺档第 6 例，59 脚本补拉）＋其余十一组持位；CE·SD 组持位（+66P reference-target tentative 形不入 aligned face）：[批二十一证据](evidence/2026-11-22-dc3-batch21-run-reconciliation-and-subset-key-shard-gap.md) + [逐文件 JSON](evidence/2026-11-22-dc3-batch21-run-reconciliation-and-subset-key-shard-gap.json)；45008050513（批十七码）收账：webappapis 586→1,537 键级兑现（+919 event-handler＋+32 base64）＋syntax +43/infra +6 回位＋semantics −2 flaky；dom 三键落空定谳＝idl_test setup 各 1 Fail（Error fetching /interfaces/dom.idl，分片语料隔离律第 4 例）＝40 脚本补拉兑现（挪走实跑 cmp）：[批十九证据](evidence/2026-11-22-dc3-batch19-batch17-run-reconciliation-and-domidl-shard-gap.md) + [逐文件 JSON](evidence/2026-11-22-dc3-batch19-batch17-run-reconciliation-and-domidl-shard-gap.json)；批二十备料＝五簇甄别＋窗腿姊妹键校正（接线杠杆取消），揭出 html5lib 170 键 CI dat 404＝隔离律第 5 例，ci-shards.yml 补 fetch-wpt-html-syntax-dat：[跑道勘误三](evidence/2026-11-22-dc3-goal-accounting-and-corpus-runway.md) + [清点 JSON](evidence/2026-11-22-dc3-batch20-scan-domain-lever-census.json)；批十六码 44996021189 收账（html 面 106,394 净 +35,298＝sab.js +148 兑现；瞬态网络窗 syntax −43/import-maps −37 下批自愈回位兑现）：sab.js +148 兑现（webappapis 438→586），计划缺口 −2,313＝WebIDLParser 生成路由 404（上游非 Git blob，57/59 改真身落别名）＋base64 +32 预期内未含；瞬态网络窗 syntax −43／import-maps −37（下批自愈）；批十七 run 在飞承接 +919＋+1,394＋+32＋回位：[批十七证据](evidence/2026-11-22-dc3-batch17-webidlparser-alias-and-rerun.md) + [逐文件 JSON](evidence/2026-11-22-dc3-batch17-webidlparser-alias-and-rerun.json)；44985566993（批十五码）五分片逐键收账＋aggregate 快照（全量 1,914,204→1,917,413 +3,209）逐组对齐：infra 82→635／webappapis 3→438／browsers 217→257／semantics 8,508→10,467／syntax 2,747→2,790／xhtml·dom·rendering 持位，唯 webappapis 距本地 face 1,099＝html.idl −919＋sab.js −148＋base64 fetch_json 缺档 −32，57 脚本三 fetch_raw 落码：[批十六证据](evidence/2026-11-22-dc3-batch16-reconciliation-and-closure.md) + [逐文件 JSON](evidence/2026-11-22-dc3-batch16-reconciliation-and-closure.json)；目标级前置账（余量主序 dom 12,818/semantics 12,022/rendering 8,924/syntax 6,223/canvas 3,436/webappapis ~2,170/browsers 3,070/七簇 2,131＋语料跑道缺失 2,768 文件/14,413 子测试）：[前置账证据](evidence/2026-11-22-dc3-goal-accounting-and-corpus-runway.md) + [逐文件 JSON](evidence/2026-11-22-dc3-goal-accounting-and-corpus-runway.json)；控制点 44972755575（infra=82 形）与 44985566993 预期形记档见[批十五证据](evidence/2026-11-22-dc2-batch15-ci-shard-corpus-channels.md)；接入预检五通道落位＋syntax-dom 预算修正 3600→13,200s：[接入预检证据](evidence/2026-11-22-dc3-weekly-integration-preflight.md)；实体矩阵随打包漂至 catch-all-9/10（编号不锁），rendering 通道入 catch-all-3 已首跑入账（2,793 持位）；批十二后 discovery 重跑（147 套件）：speculative 通道入 catch-all-4 兑现 43 P |

碰撞记录：2026-11-20 rendering 解锁刀（engine shim 同任务 DOM 可见性）与零-web 流
js_dom_bridge 域重叠且其在途 WIP 在同文件——本流不动刀，记待碰头；UA 样式表值差
刀与 rendering 流域重叠，同待碰头。2026-11-21 批八战役图新增两刀同性质待碰头：
Node.normalize 上移共享 Node 原型（js_dom_shim 面，363 F）、document open/write
管道挂起（engine 域，110 键 TO）。2026-11-21 批九：workspace clippy `-D warnings`
门禁被渲染流域提交破坏（f25940399 css-parser doc_lazy_continuation 缩进、
21e0ea83d/22787ab21 style-system computed_style 缺字段文档注释 + apply let-else、
layout-engine too-many-arguments ×2 需签名重构）——渲染流域，待该流或碰头修复；
本批门禁降级为 scoped `cargo clippy -p zero-wpt-runner --all-targets`（本批文件
零警告；批十复扫同样 25 条既有警告全在渲染流域文件，runner 本域零警告），
workspace 门禁恢复前各流提交均需自行 scoped 核验本流域文件。
2026-11-22 凌晨：wptfyi-css 流 stale 工作树提交 ee2ad7855 连带删除批九全部交付
（模块/接线/Makefile target/fetch 脚本/两份 evidence/master.md 回退批八态，非有意
回滚，同 a8de9c124 自记事故型第二起）——已整批还原（f76250c81，blob 与原提交
逐一相同）+ 批十一准备提交 rebased（a62d221df）；跨流 stale 回写已两起，建议
碰头议工作树钉扎约定。同窗口 DC-3 preflight 三腿（本地 test-guard 链）发现
跨流 engine 漂移形：rendering 套件对批二基线**共享键 -62 Pass**（legend-display
-56、fieldset-display -11、video-aspect-ratio -1、aspect-ratio 族 +6 回冲；
批十证据含逐键 A/B），漂移键集中 computed display/UA 呈现域——批三后渲染流
engine 提交 3f05d6acf/21e0ea83d/22787ab21/f25940399 在途（11-21 19:33-22:00 入
HEAD，23:42 runner 二进制内嵌），归因渲染流域待该流定向定谳，不入本流回归账；
syntax 套件字节级零漂移（批八 after 四项 totals 逐一相同）、infra 套件仅
messagechannel.any.worker.js 单键负载抖动（Pass 102→29 键级超时截断，键集
不变，批十后跑 115 恢复带 +13 抖动带宽）——两套件无漂移面。2026-11-22 批十二
战役图新增 engine 刀位三形（探针实证，待碰头）：iframe/嵌套 write 管道
`document.write('<plaintext>')` kill 不生效（批八 write 挂起同域不同形）、
template 内容取数不惰性（template 资源照常 fetch）、非图片响应 img 载入永不
完成 → 页面 load 不触发（76 TO 主构成）——speculative 50 Pass 面依赖前两形，
engine 修后此面重排；本流不动 engine，记碰头输入。2026-11-22 批十七：
resources/WebIDLParser.js 恒 404 事故两课——① goal 脚本补档的幂等重跑在
本地在盘时逐文件跳过，FAILED_FETCHES=0 对新增 fetch_raw 零验证力，补档
验证必须在挪走目标文件后实跑；② 上游「文件存在」必须四路核对
（jsdelivr/raw/contents API/git trees），wptserve 生成路由形
（WebIDLParser=webidl2.js 的服务端别名）不落 Git，fetch_raw 永远失败——
57/59 改真身落别名，归档 99-webgl-compat.sh:39 同款休眠记档。同日
07:06–07:08Z CI 网络劣化窗一次（git trees 超时＋git clone 连接失败，
catch-all-4 双套件语料空转），优雅降级设计路径自愈，下批 run 回位。
2026-11-22 批十九：A/B delta=0 初判再坐实一课——「零注册」必须下分片
产物核对注册形（本轮真形＝三键各 1 子测试 idl_test setup Fail，非
tests:0 TO=0）；共享支撑件「本地在册」前提必查带入脚本是否在本分片
fetch 清单（dom.idl＝99-webgl 脚本带入，分片隔离律第 4 例）。
2026-11-22 批二十：隔离律第 5 例变体形——语料 fetch 目标只在 Makefile
套件依赖链（testharness-html-syntax → fetch-wpt-html-syntax-dat）而
分片 fetch 步直跑清单不经 Makefile 套件依赖，批八 dat 语料 CI 恒缺
（170 键各 1 synthetic Fail `fetch <file>.dat: 404` 隐身于 syntax
2,790 持位面内）；「A/B 持位≠语料在册」——对账时 synthentic Fail
message 扫描（fetch 404 形）应入对账例行。同轮甄别教训：窗腿分母键
（.any.html/.window.html）与 zw 键（.any.js/.window.js）同测异名，
未计分面核算前必须做姊妹键残差校正，否则虚增（本轮 195 键 1,101S
名义残差大头实为已计分）。
2026-11-22 批二十一：隔离律第 6/7 例＋新虚增形两课——① 支撑闭包枚举
漏「源文件自身 import 闭包」（non-object.any.js 4 json：批十八按静态
引用枚举 20 文件，漏源文件 import 的 null/true/false/string.json，
CI 形 4 Fail `Failed to fetch module` 隐身为键内低 Pass 不报错）；
② 过滤助手缺档是**静默虚增**形（subset-tests-by-key.js 只有 62 脚本在
清单，syntax-dom 分片恒缺 → 三 variant 键各跑全页不报错不 TO，
face +4,479 中 ~3,002 为重复计入——「A/B 持位≠过滤生效」，本地探针
复现过滤形（三键不相交）与 CI 全页形（三键逐字节同）比对即定位；
CI 三键同值＝未过滤指纹，对账例行应加「variant 键族同值检测」）。
修过滤缺档 = face 回吐非增益，记账纠偏照实入账不粉饰。
2026-11-23 批二十二：对端 engine 刀首次在 html 面内溢出实证——批十六只
预登记 dom/ 面观察，本轮 ec4ef28dc（RT 切片 2，批二十一 run checkout 之后
落 main）对 html/semantics 补簇溢出 +204（含 interestfor −3 反转红）。
两 run A/B 必须先核对分片 checkout 窗口内落 main 的跨流码刀再归因，
正负位移都照实入账并标注对端 commit；同 run 另证 dat 语料到位后 CI 实跑
首证 write 驱动 TO 形——「语料修复兑现」预期须按驱动形态拆分（url 驱动
兑现 +98、write 驱动落 engine 刀位 −20），不按键数一刀切预估。
2026-11-23 批二十三：隔离律第 8 例全局缺档变体两课——① 支撑闭包扫描的
盲区＝页面从未实跑：静态 <script src> 扫描（批十五）与运行期引用扫描
（批十六）都以「页面跑过并留下信号」为前提，从未运行的页面两法皆不可见，
唯一可见通道是合成 Fail 例行扫描（批二十教训）的 os error 2 形——对账
例行必须保留该扫描，不因前两法已入册而裁撤；② 「本地在册」前提的对称
面＝「本地也缺档」：批十九教训查分片 fetch 清单之前，先确认文件本地是否
真的在册（本轮 object-association.js 两处皆无，修复位＝语料 owner 脚本
而非分片清单）。
2026-11-23 批二十四：对端刀首入窗双向扫溢出＋快照两口径各自闭合两课——
① 4fb594667 编辑路径刀首入 weekly 窗：本域正向 +96（editing 面）同时
dom/ 面溢出负位移 −350（Range-mutations 两键 P→None 未注册＋页级 TO，
消失子测试恰为该刀改写的 nodeValue/textContent/data/replaceData 直写形，
本地当前树 FILTER 复现页级 TO）——「对端刀首入 run 窗按域双向扫溢出、
正负位移都入账」与批二十二课并列入对账例行；机制证据链（逐键 flips＋
本地复跑）移交 wptfyi-dom 对端刀作者定谳，本流不动 engine 不修。
② 快照组行账与套件产物账首次出现可感差（tt +887 vs +912、san 持 39
vs +21）——定谳＝eval-csp-tt ×2＋sethtml-tentative 三键在 wpt.fyi
aligned stable 清单外（resolve None 入 zw_only），两口径皆为真：套件账
证刀兑现全额、组行账按并集清单口径记账；对账遇组行差先查 resolve 归属
再谈管线异常（本地 wptfyi_gap.py coverage 同 cache 重跑复现即定谳）。
2026-11-23 批二十五：对端刀簇双向扫溢出第二演＋停摆形归因降级课——①
TT/Sanitizer 刀簇（abfa08966/6346b9981/efb757973）正负两向同时入账：正向
tt +338／san +263／Sanitizer IDL 面 +16 兑现；负向 CE·SD −2,772
（property-reflection-idl-setters 2,910→225 P→F 整面翻红，注册不变）——
**对端自家 runner 全桥 fail=3 持位＝该溢出对其看门狗不可见**，coverage
通道为其唯一探测器（探测不对称第二实证），证据链移交对端定谳修复。
② 批二十四 dom/ −350 的 4fb594667 归因**降级为「嫌疑形＋timing 不稳定
并存」**：批二十五窗内无任何 dom 侧修复落码而 dom/ranges +120 部分回位
（同款停摆形再现 editing/run −220）＝停摆形对负载/时序敏感、非确定码
行为——**对端刀后停摆形归因必须等下一窗回位证据再定谳，单窗形不定谳**
入对账纪律（与批二十二「先核窗内跨流码刀再归因」并列）。
③ 快照环比护栏未拦截 −2,286 总回落（快照照常回写 main）＝护栏判定域
观察记档，归 wptfyi-data 域待碰头。
2026-11-23 批二十六：停摆形三窗定谳＋组行反推课——① 停摆形三窗交替
震荡零码关联（b24 dom −350/editing +96 → b25 dom +120/editing −220 →
b26 dom −247/editing +223 完全回位）＝**timing 形定谳强化**：停摆形归
负载/时序带非确定码行为，4fb594667 机制归因维持降级；后续读数以多窗
水位带为准（dom/ranges 42,173~42,420、editing/run 95,130~95,353），
单窗回位/加深不作修复证据。② **组行反推课（勘误入账）**：批二十五把
html/semantics 组行 +1 误读为 track-cues「持 Pass 第二连演」——artifact
实为 Fail，组行 +1 实为 onblur +2 与 track-cues −1 净和；四演真形
Fail→Pass→Fail→Pass 交替带。「组行 +1 不能反推单键 Pass，单键判定
必须下 artifact 验键」与批十九/A/B delta=0 初判课同族入对账例行。
③ CE·SD −2,772 持位第二窗（③b②/③③a 不修不加深全同值）＝溢出
归因面稳定，对端修复读数通道不变。
2026-11-23 批二十七：分片 checkout 逐 job 实测课＋交互窗归账课——①
分片 checkout 必须**逐 job** 从 log `git log -1 --format=%H` 提取：API
`head_sha`（workflow_dispatch 时点）≠ 分片实际 checkout（jobs `ref:
main` 在 job start 时各自解析）；本窗 dispatch 后 4s 落码＋55 分片
跨 8 分钟启动＝60 分片双 SHA 共存（45 dc81c2168＋10 956c94cef），
docs-only 领先分片按「等码性判定」（逐 commit 验零码差）归并同码窗
后才可全窗归因。② CI aggregate 每次新拉 aligned manifest＝分母漂移
常态（本窗 +593），本地**旧 cache** 复现 face 行做双证（分子与分母
版本解耦）。③ 两刀同窗时「自报之和 ≠ 实测」的差值先按域分组再定
交互窗（本窗 tt +114＝③③b +88 精确＋③⑤ 名单域 +11＋交互窗 +15），
交互域（default-policy 族）单刀自报均不含＝如实记交互窗，不冒充
未知漂移；负向扫溢出（test262 −13/csp −4）继续「单窗不定谳、下窗
回位/加深再判」纪律（批二十五课续）。
2026-11-23 批二十八：cache key 误抓复发＋对端自报环境差课——①
SHA 提取 fallback grep 40-hex 再次抓到 Cargo.lock cache key
（b8a594ea5，不在本地对象库）＝批二十七课复发实证：**提取的 40-hex
必须做对象存在性＋祖先链检查**（`git merge-base --is-ancestor <码刀>
<sha>`），不在对象库即非 checkout SHA；job name 经 `--jq --arg` 提取
全空（gh CLI 无 --arg flag）不影响 SHA 判定。② 对端自报与 CI 读数
环境差两形如实记不深挖：sanitizer-custom-elements-constructor 对端
报净零、CI +8P（清单外正溢出）；upgrade-criteria 对端报 4F→页级
TO、CI regs 14→11（3 消失＋1 F→TO）＝「自报 vs CI 冲突先记环境/语料
差，连续两窗同形再定谳」。③ 负向两形第二窗零回位零加深＝「判读窗
顺延」首次演（不定谳期不自动定谳，顺延须显式记窗号）。
2026-11-23 批二十九：单键验键复发＋布防等待窗课——① 批二十八把
track-cues「零变化」直接写成「Pass 持位第六演」，artifact 实为 Fail
持位——**「零变化＝上一窗状态持位」仍须下键验 status**：上一窗的
判定本身可能是错的（本例批二十八未验键、沿用了批二十六预测），
勘误随下一批 evidence 落账（批二十六组行反推课同族第二演）。
② /tmp/batch29/autodl.sh 等待循环 60×120s＝2h 上限被 run 实际时长
~2h16m 击穿，marker 出现前 16 分钟误判 timeout 退出＝**布防脚本
等待窗必须 ≥ run 时长历史上界 + 余量**（批二十七/二十八 ~2h20m 为
参考上界，取 4h+ 安全）；marker 已在时幂等重跑即成功，无产物损失。
2026-11-23 批三十：批间 sed 复制子目录名残留课两形——① 批二十九→
三十布防脚本复制用 `s|/tmp/batch29|/tmp/batch30|g` 只替换了路径前缀，
autodl.sh 内**字面量子目录名 run29-raw/run29 未替换**＝批三十产物
下载落 /tmp/batch30/run29/，ab30.py 以不存在的 run30/ 为 new dir →
glob 空 → 全套件 subs=0＝伪回归 −1,945,824——识别形：**P/F/TO 三值
全零＝缺档形非真回归**（真回归至少一侧非零）；**批间 sed 复制必须
同时替换子目录名字面量**（与路径前缀并列两条 s 命令）。② **A/B
首跑前必须预验证 new dir 存在且 subs 总量与基线同量级**（本轮两侧
各 150,582 互证后才采信 A/B）；waiter 另遇 gh API 网络抖动两拍
（error connecting to api.github.com）＝收账时人工核对 run 终态后
手动补写 RUN_DONE，autodl 幂等承接无损失，网络抖动不重试升级。
2026-11-23 批三十一：egress 503 整包下载课＋cache-key 误抓第三演两
条——① `gh run download` 整包式（--pattern 全量）先遇连接重置、
重试遇 **HTTP 503 egress over the account limit**（账号级带宽滚动
窗，多流并行下载挤占）：整包式无断点续传、一件失败全弃重来的形状
在限流窗内反复烧配额；**逐 artifact 韧形下载器**（已提取跳过＋45s
退避＋多轮循环）让重试只补缺口、滚动窗恢复即收齐（167/167）＝
批三十二起逐件下载为主路径。② fallback grep 40-hex 再次抓到
Cargo.lock cache key（b8a594ea5，批二十八同值）＝对象存在性检查
当场捕获（批二十八课第三演实证）；补提取用定向 `git log -1` 上下文
grep 取真身——**fallback 应收紧到 checkout 行锚**（HEAD is now at/
git log -1 邻近行），批三十二 shas.sh 已照此修。同窗布防全绿一窗
（批二十九等待窗课＋批三十子目录名课双双落地首演零复发）。
2026-11-24 批三十三：工具链两课——① A/B 报告 SIGPIPE 丢失：ab33.py
首跑经 `| head` 截断管道，python 在 json.dump 前被 SIGPIPE 杀死＝
分析 stdout 在、报告 JSON 缺（本次重跑补齐零损失）；**长输出必须
`> file` 重定向后再读，不在管道内截断**。② shas.sh 缺 cd 假完成：
batch32/batch33 两代脚本均无 `cd` 到仓库，batch32 靠调用方 cwd 侥幸
成立，batch33 从 /tmp/batch33 调用即 gh 全报错＋shas.txt 空＋仍打
DONE_ALL＝**脚本必须自带 cd＋调用方验收输出行数（期望 55）再续，
DONE_ALL 非成功证明**（批三十子目录名复制课同族第三演，批三十四
脚本族已照修：自带 cd＋行数验收＋A/B 重定向）。同窗双码刀窗范式：
**dispatch 前先核对 main 码刀（祖先链＋docs-only 互 diff 判均匀窗），
dispatch 后收账前再 pull 复核零第三刀**（be78d24cf＋a2295242d 双刀
全分片携带＝归因窗均匀，避免批三十一「刀落分片起跑后唯 aggregate
捡到」的零归因形）。同窗布防下载侧全绿第三窗（retrydl 54 artifact
首轮全 ok 零失败）。
2026-11-24 批三十七窗：跨流 wholesale 碰撞第三起——96ee337b4（css 流
shim③ 刀）落库时 wholesale 卷入他流面删除：本流批三十六 evidence 两文件、
rendering-compat.md、dom 刀③ a3e299907 源面/钉测/evidence 均被删；对端
73f4d5dcf 还原 CE 源面（7 文件 PURE-STALE 逐位恒等直证＋part03 合成 blob）、
6bccb8472 接岗轮还原 9 路径 docs 含本流两文件；本会话独立自还原 commit
78b745e81 被 pull --rebase 判「补丁内容已在上游」丢弃＝零净损。与 11-22
ee2ad7855 stale 回写（第二起）、a8de9c124 自记事故（首起）同族——wholesale
落库前须 `git status` 核对暂存面不含他流域文件，工作树钉扎约定建议
（11-22 已提，第三起强化）。
