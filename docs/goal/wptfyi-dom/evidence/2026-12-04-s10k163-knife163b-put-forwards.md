# s10k163 · 刀163b [PutForwards] 转发语义＝webidl put-forwards 9F 翻面（2026-12-04）

簇C setter 语义子刀：`webidl/ecmascript-binding/put-forwards.html` 11F 中 9F 翻面（face 2/5 挂账）。基线＝刀162b 后 webidl 腿 357P/85F；基座 HEAD `ecf2abc13`（刀162b 已推）。

## 0. 刀号

刀163 与 css 流既有刀撞号（`0ea08a085` `fix(css): 刀163 style-query 内层组合域`）；160-170 带全域多流占用（css 164/165/166、wptfyi-html 169）。承 162b 惯例取 b 后缀＝**刀163b**，pin 名 `_k163b`。

## 1. 断言面

WebIDL #PutForwards：setter 语义＝`Get(O, id)`（普通 [[Get]]——own 覆盖参与）→ 非 Object → TypeError → `Set(forwardedValue, forwardAttribute, V, throw=false)`（普通失败静默、setter 异常传播）。语料 11 案＝A 族 7（style→cssText：own getter 覆盖/fake 目标/getter 抛/setter 覆盖/getter 抛传播/null TypeError/non-writable 静默+SameObject）＋B 族 4（a/area/form/link relList→rel 反射写）。

## 2. 刀形（js_dom_shim part01/part03/part04，净 ~+90 行）

- **[SameObject] 缓存**（part01 `_styleProxyCache`＋part03 `_styleProxy` 头尾）：`element.style` 每次访问返同一对象（spec [SameObject]；classList R19 同形）——face 7 identity 前提，旧每次 new Proxy。
- **原型 setter 规范转发**（part03 HTMLElement.prototype style setter，_zwBuiltNodeChain 面）：直写 setAttribute → Get(this,'style')+null 检+`Reflect.set(t,'cssText',v)`（物化面 assignment 与 CE R98 派发共用本 setter）。
- **元素 set trap 'style' 臂改转发**（part04 R122 臂重写）：`_makeProxy(sel,handle).style` → 非 Object TypeError → `Reflect.set(_pfT,'cssText',value)` 返布尔——终点＝style proxy cssText 臂（host 写+MO notify+CE sync 全语义，T49 parse/serialize 规范形）。旧 R122 直写 host（instance-sync/moAttr 由 cssText 臂等价承担，dom 横护恒等实证）。
- **元素 get trap 'style' 臂补 own 参与**（part03 trap 尾臂）：target own（defineProperty 经默认 trap 落 target）→ accessor getter 以 proxy 为 receiver 调用/data 直返，`_zwNoMemoMark()` 动态面禁 memo。
- **style proxy 双面 trap 补 own 参与**（part03 sel/handle 面＋物化面孪生）：get＝own data 直返（face 7 读回 null）；set＝`if (own) return Reflect.set(_t,p,v)`（non-writable 静默拒绝/accessor 委托）。
- **set trap 'relList' 臂新增**（part04）：a/area/form/link（HTML ns）+SVG a（R374 get 侧同判据）→ `setAttribute('rel', value)`（null→'null' 与 title/lang/dir 臂同约定）；表外元素落 expando 常规语义。

## 3. pin（part14.rs，+2 测试）

- `test_put_forwards_style_k163b`：face 1（own getter 参与＋color 解析）/face 3（fake 目标写入＋原 style 不动）/face 4（SyntaxError 传播）/face 6（null→TypeError）/face 7（identity＋non-writable 静默＋cssText 读回 null）。
- `test_put_forwards_rel_list_k163b`：instanceof DOMTokenList＋a 转发/清空（空串在位）/area/form/link 转发/div 表外不转发。

## 4. 判读（bin md5 `3fe8543b636ddb15`）

| 面 | 数 |
|---|---|
| webidl solo 腿 | **366P / 76F / 0T**（基线 357P/85F） |
| REMOVED | **9**＝put-forwards face 1/3/4/6/7＋B 族四键逐键 |
| ADDED | **0** |
| ΔP | +9 == −ΔF 闭合 |
| 残 F | face 2/5＝`CSSStyleDeclaration is not defined`（runner 缺接口全局——挂账 §6） |
| engine lib | **4561P/5F**＝4559+2 新 pin，红集 {r138, t54, r41, r2979, wc_m1_ce_clone_initial_attr} 恒等 |
| fmt | 零 diff |

dom 横护腿（style 赋值路径改道消费面）结果见 §5 补记。

## 5. dom 横护（补记）

| 面 | 数 |
|---|---|
| dom solo 腿 | **60,384P / 22F / 3T**（census 锚 `/tmp/dc3-leg-dom.log` 60,112P/22F/3T） |
| F 集四象限 | REMOVED **0** / ADDED **0**＝恒等 |
| T 集 | comm 三列空＝恒等（3 页同键） |
| ΔP | +272＝Range-mutations 双页已知抖动（dataChange +192、replaceData +80，±150+ 带内）；其余 380 页零漂移 |

style 赋值路径改道（R122 直写→cssText 序列化管线）在 dom 语料零 F 外溢，instance-sync/moAttr 删除由 cssText 臂等价承担实证成立。

## 6. 挂账

- **CSSStyleDeclaration 接口全局暴露**（runner 语境 ReferenceError）：face 2/5 前置，同域红利＝idlharness「CSSStyleDeclaration interface: attribute cssText」族断言目标解锁。接口对象须全 spec 形（name/length/proto 链），否则 idlharness 新面净增红——与 interface-object 大域（198F 池）合并立项，不单刀。
- part14.rs 3,311 行超 2,000 行限（既有状态，partNN 即既定拆分机制；本轮零重构）。

## 附：日志

`/tmp/k163b-leg-webidl.log`、`/tmp/k163b-leg-dom.log`、`/tmp/k163b-englib.log`；F 集提取 `/tmp/k163b-{a,n}.s`（comm 四象限）。
