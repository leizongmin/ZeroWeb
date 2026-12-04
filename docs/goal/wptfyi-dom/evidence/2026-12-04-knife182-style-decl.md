# 刀182 · CSSStyleDeclaration 全局构造器 2F 清零（2026-12-04）

WPT `webidl/ecmascript-binding/put-forwards.html` 2F：F2「Overriding setter of [PutForwards] target attribute」＋F5「Exception propagation from setter of [PutForwards] target attribute」。https://webidl.spec.whatwg.org/#PutForwards

## 根因

两测失败消息同为 **"CSSStyleDeclaration is not defined"**（ReferenceError 在
`Object.getOwnPropertyDescriptor(CSSStyleDeclaration.prototype, "cssText")` 行即炸）——shim 无该全局构造器：inline style 仅以 style proxy 物化（`_zwMStyleProxy` plain 形＋`_styleProxy` proxy 族），无接口对象。k163b 转发链（part03 style setter `Reflect.set(_pfT, 'cssText', v)` throw=false）与 set trap own 臂（`Reflect.set(_t, p, v)`，accessor receiver=target）本已规范；F5 异常传播路径经 own 覆写 thrower 即通。corpus 引用面核查：webidl/dom/editing 三语料唯 put-forwards.html 一页引用该全局（新全局零扰动面）。

## 刀形（part03，两工厂注册＋cssText 写臂抽单源）

cssom-1 接口对象形：不可构造（`Illegal constructor` TypeError，new/直调双门）＋prototype 挂语料消费的唯一成员 cssText accessor {e:true,c:true}——经 WeakMap（`_zwStyleDeclNodes`）取回**闭包对** `{get, set}` 落 style attribute：

- **`_zwMStyleProxy`**（node 后端，plain 形元素）：`get=readRaw`（attr 快照）、`set=raw 透传 setAttribute`（T52 mini-impl 边界不 trim/归一）。工厂 return 重构 target/proxy 双键注册。
- **`_styleProxy`**（sel/handle 后端，proxy 族元素 get trap 'style' 分支产物）：cssText 写臂抽 `_k182Write` 单源闭包（T49 parse-reserialize 管线 `_parseDeclarations`/`_zwSerializeDecls` 注记随闭包），trap 臂与 WeakMap 注册同体；`get=readRaw`（lw 通道）。缓存存档前双键注册。
- 无注册 this（非本厂实例）get/set 均抛 `Illegal invocation` TypeError（WebIDL attribute this 门）。

**一轮弯路**：首形 WeakMap 仅注册 `_zwMStyleProxy`——proxy 族元素 `element.style` 走 `_makeProxy` get trap 'style' 分支（part03:42590）返 `_styleProxy` 产物未注册；F2 wrapper `descriptor.set.call(target)` receiver=target WeakMap miss → 假 Illegal invocation（靶页 solo F2 红＋钉测实例直调行同形暴露，stack `Proxy.set` 71504 定位到 accessor throw 行）。二轮闭包对＋双厂注册闭合。

## 钉面（part230，~150 行）

装载形（global 值形 `{w:true,e:true,c:true}`＋prototype cssText accessor `{g,s,e:true,c:true}`）＋不可构造 new/直调双门 TypeError＋无注册 this get/set 双门 TypeError＋实例直调（this=proxy 落 attr/读回/readRaw）＋trap 路回归（cssText 写臂原形不回退）＋F2 形重放（own accessor 覆写 wrapper 命中→转发落库→.color 读回 green）＋F5 形重放（own set SyntaxError 传播）＋F7 回归（own data {value:null,w:false} 静默失败＋SameObject＋null 读回＋desc 保持——defineProperty 部分描述符缺省 e/c 双 false＝JS 语义）。钉侧期望三轮修正：函数值归一（`v:function` 不带引号）、`_styleProxy` 闭包 T49 尾分号形（`color: blue;`）、f7Desc c:false。

## 验证链（launcher flock pid 3252637，23:27:19–23:39:09Z）

- **钉 solo**（/tmp/k182-pin3.log）：1P ok（4591 filtered，总面 4592）。
- **靶页 solo**（/tmp/k182-solo2.log）：**11P/0F** rc=0。
- **englib 腿**（/tmp/k182-leg-englib.log）：**4587P/5F**＝k181 4586P/5F＋part230 入册（+1），五预存红原形。
- **webidl 腿**（bin `b3aae933`）：426→**428P** / 16→**14F** / 0T。F 集对 k181 腿真基线（/tmp/k181-leg-webidl.log 426P/16F）comm：**REMOVED=2**（put-forwards ×2）/ **ADDED=0**，ΔP+2=−ΔF 闭合；逐页 P diff 仅靶页（9→11），余 35 页恒等。注意 /tmp/k181-anc-* 锚文件是 k180 域（k181 launcher 复用同名，含 replaceable×3/pp 9）——判读基线从 k181 腿日志重提。
- **dom 腿**（同 bin）：60,313→**60,329P** / 2F / 3T。F/T 集四象限 comm 双向全空；ΔP+16 恰 Range-mutations-replaceData 单页（737→753，已知截断噪声带 ±150 双向漂移在案），余 385 页逐页恒等＝刀零 dom collateral。
- **bin md5 三点**：BEFORE=MID=AFTER `b3aae933`（三腿零漂移＝工作树字节判读）。
- fmt RC=0；拼接 shim node --check 过（34 chunks）。

## 换基复验（推送域，HEAD bdc28d93b）

push 前 rebase 并入上游 fix(engine) `5f90e6ab7`（刀173 showModal/popover：part01/part04）——本刀域（part03）不相交，但推送组合字节从未同跑。推送域复验（/tmp/k182-reverify-main.log launcher flock pid 3324208，23:43–23:45Z）：钉 solo 1P（PIN-EXIT=0）＋靶页 solo 11P（SOLO-EXIT=0）＋webidl 全腿 **428P/14F/0T**，F 集对 k181 基线 comm **REMOVED=2 恰 put-forwards ×2 / ADDED=0**，逐页 diff 唯靶页 9→11，36 页恒等——与判读域逐字节同形，上游并入零涟漪。

## census

本刀 **+2**（webidl）。实测轨 fold 挂账顺延：k173 基 91,424 起，k176 ~133＋k177 +3＋k178 +12＋k179 +11＋k180 +8＋k181 +3＋本刀 +2 并轨，下轮电池轮实测收账（放大轨账面 94,138 同延）；DC-3 结论维持 s10k161 九腿判定。

## 残面与下一步

webidl 残池 **14F/11 页**：default-toJSON-cross-realm 2F＋allow-resizable 2F＋lpo/DefineOwnProperty 2F（k178 V8 Proxy 不变量天花板）＋iterator-prototype-object 1F（next 品牌检查）＋window-named-properties 1F＋no-regexp-special-casing 1F＋legacy-factor-function-subclass 1F＋interface-prototype-constructor-set-receiver 1F＋global-immutable-prototype 1F＋builtin-function-properties 1F＋attributes-accessors-unique-function-objects 1F。**下一刀候选：default-toJSON-cross-realm 2F**（跨 realm 对象身份）或 allow-resizable 2F（resizable ArrayBuffer ECMA 提案，需 V8 支持＋API 边界拒绝检查）。

换基复验日志：/tmp/k182-rv-pin.log（推送域钉 solo）、/tmp/k182-rv-solo.log（推送域靶页 solo）、/tmp/k182-rv-webidl.log（推送域 webidl 全腿）、/tmp/k182-reverify-main.log（复验 launcher）。

证据日志：/tmp/k182-pin.log（v1 钉 raw）、/tmp/k182-pin2.log（v2 双厂注册钉 raw）、/tmp/k182-pin3.log（终形钉）、/tmp/k182-solo.log（v1 靶页 raw）、/tmp/k182-solo2.log（终形靶页 11P/0F）、/tmp/k182-leg-{englib,webidl,dom}.log、/tmp/k182-legs-main.log（launcher）、/tmp/k181-leg-{webidl,dom}.log（k181 判读基线）、/tmp/k182-shim-concat.js（拼接语法查）、/tmp/k182-concat.js（拼接生成器）。
