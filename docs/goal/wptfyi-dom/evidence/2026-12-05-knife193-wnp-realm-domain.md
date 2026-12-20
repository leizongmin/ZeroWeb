# 刀193 · wnp set/delete 刀面定谳＝零手术诊断轮（realm 污染域＋孙代窗物化缺失）

日期：2026-12-05。基线：HEAD `8c9e89a78`（pull 并入 css 流 `406bb9a80` 无面重叠）；bin `168725a06e41820767a177f031b8e5ea`（刀192 终版，本轮零 shim 手术未重建）。锚日志：`/tmp/k192r-leg-webidl.log`（webidl 454 行基线，wnp 7F）、`/tmp/k193-realm{,2,3}.log`（探针三轮）、`/tmp/k193-wnp.log`（空跑对照）。探针页两枚（zz-k193-flanks / zz-k193-realm）判读后已删、未入库。

## 1 · k192 挂账「iframe 幻影两翼」证伪（k193-a）

k192 残余面挂账候选「iframe 生命周期 body.childNodes 幻影两翼」**不存在**：探针 zz-k193-flanks 五臂（V1 append+remove 立即 dump／V2 动态 script／V3 gETB·qSA·qiframe 对账／V4 第二 iframe 同形／V5 终态计数）在刀192 终版 bin 上三跑全密——remove 后 len=3 无洞位、`qiframe=0`、`UNDEF` 计数 0。刀192 的 pending/桶簿记/R140 修复即 iframe 簿记侧效修复，无残余刀面。

## 2 · legacy-platform-object/DefineOwnProperty 2F＝k178 天花板复核确认

本轮对 k178「V8 Proxy 不变量闭死」结论做复核：修复假说（write-through 精确 desc 到 target＋gOPD 规范形重写）在 proxy gOPD 校验步即死——`IsCompatiblePropertyDescriptor(extensibleTarget, resultDesc, targetDesc)` 拒绝对 target 非 configurable 属性报告 `writable:true/configurable:true`，而不变量步又要求 target 持有该非 configurable prop。两约束互斥，无 shim 侧修位。维持 k178 原判，页面 2F（SELECT indexed setter＋dataset named setter）继续挂账。

## 3 · wnp 7F 全谱系定谳

### 3.1 批日志逐面消息（基线 `/tmp/k192r-leg-webidl.log`）

```
[[GetOwnProperty]]        typeof desc expected "object" but got "undefined"          （L49 indexed 臂；L48 "a" 字符串臂已过）
[[Get]]                   supported non-index expected Element <form> but got "[object Object]"   （L106）
[[Get]] (visibility)      supported indexed expected (number) 20 but got "[object Object]"        （L130）
[[Set]] (direct)          supported non-index expected (object) null but got (number) 10          （L145）
[[Set]] (Reflect.set)     unsupported non-index expected true got false                           （L187）
[[Delete]]                supported non-index expected Element <form> but got (number) 10         （L209）
[[OwnPropertyKeys]]       expected [...,"0","addEventListener",...,"a"] got ["0",undefined,...]   （L225）
```

（`[[Set]] (prototype chain)` L172 全绿；`[[GetOwnProperty]] (visibility)`/`[[HasProperty]]`/`[[DefineOwnProperty]]`/`[[SetPrototypeOf]]`/`[[PreventExtensions]]` 绿。）

### 3.2 探针三轮（zz-k193-realm，throw-dump 全文）

- v1（form 名臂对照）：`A w.Object===gT.Object:false w.EventTarget===gT.EventTarget:true w.document!==document:true ### B gT.Object.prototype.k193probe=42 ### C gOPD(wp,0) typeof=object val===true ### C gOPD(wp,"0") typeof=object val===true ### D gOPD(wp,"a") typeof=object val===true ### E Reflect.has(wp,0)=true Reflect.has(wp,"0")=true`
- v2（iframe 名臂）：`C0 f0.contentWindow typeof=object null=true name-attr=null ### C gOPD(wp,0) typeof=undefined ### E Reflect.has(wp,0)=false`（A/B 同 v1）
- v3（name 读回归因）：`C1 f0.name=0 gOPD-own(typeof)=object gOPD-proto(typeof)=object`（其余同 v2）

### 3.3 逐面机制闭合

**六面＝跨子测 realm 污染域**。探针 A/B 实证：子窗 `w.Object` 与主 realm 构造器双子（`!==`）但 **prototype 对象共享**（经子窗写 `Object.prototype.k193probe` 落主 realm 持久可见）；`w.EventTarget === globalThis.EventTarget` 全等。wnp 每子测假设新 iframe＝新 realm（L62/63、L123/124、L159/160、L182/183 的原型写应随 iframe 销毁），本 shim 全部子测共享同一内建原型对象，写跨子测泄漏：

- `[[Get]]` L106 "got [object Object]"＝L62 `w.Object.prototype.a={}` 泄漏→named "a" 判 visibleAbove 隐名→走链命中 `{}`。
- `[[Get]]-vis` L130 "expected 20 got [object Object]"＝同源（L63 `EventTarget.prototype[0]={}` 隐名→走链 `{}`）。
- `[[Set]] direct` L145 "expected null got 10"＝L123 `EventTarget.prototype.a=10` 泄漏（elA 侧另有孙窗 contentWindow null＝expected null 形）。
- `[[Set]] Reflect.set` L187 "expected true got false"＝L160 `EventTarget.prototype.b {writable:false}` 泄漏压本子测 L182 accessor（走链先命中只读数据属性返 false）。
- `[[Delete]]` L209 "expected form got 10"＝L123 泄漏同 direct。
- `[[OwnPropertyKeys]]` L225 **expected 数组本身被污染**（`Object.keys(w.EventTarget.prototype)` 含泄漏键 "0"/"a"；真实浏览器该断言应为三个 EventTarget 方法名）。

**set/delete trap 语义自身已正**＝k191 挂账「set/delete trap 语义后续刀面」就此收口、无手术位：`[[Set]] (prototype chain)` 四断言全绿（receiver 落地/setter this=receiver/只读走链返 false），set trap `Reflect.set(baseProto,P,V,R)` 对 §3.9.2 四断言形与 OrdinarySet 等价；`defineProperty/deleteProperty → false` 与 §3.7.4.2/4.3 逐字一致。

**`[[GetOwnProperty]]` 一面＝孙代 iframe 物化缺失**（k183 嵌套 realm 族延伸）：探针 C0——子文档 iframe `contentWindow === null`（孙代窗不物化）且 `getAttribute('name') === null`；C1——`f0.name` IDL 槽读回 "0" 为真、gOPD own 描述符存在（accessor 形疑似，`_zwNameOf37` 的 own-value-槽回退按 k191 注记对 accessor 形跳过）。spec named indexed 值＝`contentWindow`，孙窗不物化则 desc 无法合成；form 名臂对照（v1）全绿证明名臂机制本体在。次要挂点：`_zwNameOf37` 对 iframe 双子补 IDL 读回（`el.name`）第三回退。

### 3.4 判读修正（防重蹈）

「数字键漏归一」假说被 v1 探针证伪：`Object/Reflect.getOwnPropertyDescriptor` 走 ToPropertyKey 先 ToString，**proxy trap 恒收字符串键**——工厂 gOPD/get/has 的 `typeof P !== 'string'` 门对这三条调用路径不构成数字键缺口。若按纸面推演直接改三 trap 会做无效手术；探针先行协议本次拦截了一处错修。

## 4 · 结论与 k194 候选

wnp 7F 全部归并 **k183 嵌套 realm 待决族**，分两子题：(a) 子窗独立内建（六面污染域根治，架构域随 realm 隔离整体评估，不单独手术）；(b) **孙代 iframe contentWindow 物化**（k194 候选，单一面可先行：物化＋身份稳定性＋`_zwNameOf37` IDL 读回第三回退）。census +0（零手术零迁移）。DefineOwnProperty 2F 维持 k178 挂账。
