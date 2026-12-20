# 刀k217：custom-elements/reactions 簇 D 收编（ShadowRoot 2F＋Range 3F）＋同根因赠品 2F

日期：2026-12-06。基线：k216 推送后 origin/main `539b309ad`，census 92,491（距 DC-3 线 94,093 差 1,602），电池基线 k216 round-2＝18337P/301F/10T（F∪T 全行去重 311 键）。

## 探针归因（zz-k217-srd.html v3，iframe 工厂域＋主文档域双语境）

corpus `test_with_window`＝srcdoc iframe 域（`define_custom_element_in_window` 用 window.HTMLElement），探针必须复刻该语境——v1 主文档域假绿（handle 域链在案）、v3 用真 helper 定谳：

| 面 | corpus 页 | 实际行为（修复前） | 根因 |
|---|---|---|---|
| A connected host / B clearing | ShadowRoot.html ×2 | iframe 工厂域 `ShadowRoot.prototype.innerHTML` setter（R366，part03）**零 CE 派发**：新树升级循环无 connected 补派、旧树清理无 disconnected（主文档域 handle 臂在案故主文档形不红） | R366 setter 双臂缺口 |
| C extractContents | Range.html | 克隆件在 cloneNode 内**多派 constructed**（C3 dissect 定位升级点＝part04 刀123 克隆构造面＋part03 工厂域克隆尾）——spec extractContents 是 move 语义（fragment 得原件零新构造），shim clone+remove 仿真的克隆件升级＝伪影 | 克隆升级未抑制 |
| D cloneContents observed class+title | Range.html | 初始 attributeChanged 按 **observedAttributes 数组序**派发（title 先）；D4 钉面实证属性表序正确（attr-table-order=["lang","class","title"]，期望 class 先）——spec #concept-upgrade-an-element 要求按 element's attribute list 表序 | `_ceFireInitialAttrChanges` 序错＋未过滤 unobserved |
| E createContextualFragment bare range | Range.html | 刀124 scoped walk `_k124CtxSlot === undefined` **提前 return 零升级**（bare document.createRange() element null→body context 产物走文档默认 registry；element-context 形态走 scoped 臂已绿） | body-context 升级臂缺失 |

## 刀面字节（part03.js 三处＋part06.js 两处）

1. **刀① R366 setter 双臂**（part03，`_zwK91Set(this,'childNodes',_r366kids)` 前后）：旧树 element 子女 `_ceApplyConn(_k217oc,false)` disconnected 清理；升级循环 `_ceRunCtor` 之后 `_elConnected(_r366host)` 为真补派 `_ceApplyConn(_r366kids[_r366j],true,_r366EffDoc)`。
2. **刀② `_ceUpgradeElIfRegistered` 头部抑制印记消费**（part03）：`globalThis.__zwCeCloneUpgradeSuppress > 0` 时直接 return el——extractContents move 语义仿真不再多派 constructed；消费点覆盖工厂域克隆尾与 trap 域刀123 克隆构造面。
3. **刀③ `_ceFireInitialAttrChanges` 属性表序**（part03）：attributes 表 `item(i)`→name 过滤 observed→`_k217fired` 去重→`acb.call(el,nm,null,val,null)`；表不可读回落原 observed 序循环。注释引 spec #concept-upgrade-an-element。
4. **刀④ extractContents coveredChildren 克隆段置印记**（part06）：cloneNode 前自增 `__zwCeCloneUpgradeSuppress`，finally `Math.max(0,…)` 递减。
5. **刀⑤ 刀124 walk body-context 臂**（part06，`_k124CtxSlot === undefined` 分支改块）：`_zwCeDocDefault(doc)` 文档默认 registry `_k217Dm` 递归 walk frag.childNodes——注册名 `_ceRunCtor(_ctor217,n,true)`（instanceof 失败回退 `setPrototypeOf`）；非 CE 连字符名 pin HTMLElement.prototype。

## 验证链

34 part 拼接 `node --check` PASS → `cargo build --release --bin zero-wpt-runner` 显式重建（33.11s）→ bin 刀面特征串 4/4 `grep -qaF` HIT（`__zwCeCloneUpgradeSuppress`/`_k217docReg`/`_k217fired`/`_k217old`）→ solo：探针页 **9P/3F**（A/B/C/D1/D2/E2/C2/D3/E3 全绿；C3/D4/E 为刻意哨兵——判据体写死 `['X']` 必败断言或写反保留，dump 信息面用）＋ corpus solo ShadowRoot.html **3P/0F**（2 红翻绿）＋ Range.html **10P/0F**（3 红翻绿全绿）。

## 电池判读（两轮纪律）

### round-1（bin md5 `b053a4ba`，9.1 min）

**18212P / 301F / 10T**：

- **GONE=7**：簇 D 5 键（ShadowRoot ×2＋Range extractContents/cloneContents/createContextualFragment）＋**同根因赠品 2 键**（Node.html cloneNode attributeChanged＋upgrading-enqueue-reactions unobserved attributeChanged——刀③ 属性表序＋observed 过滤同时覆盖两面的克隆升级与 unobserved 派发）。
- **NEWIN=7**：探针页哨兵 3（预期红）＋`declarative-shadow-dom-opt-in.html` 4 子测回潮——同页 89P→110P 摆动族上行摆，**恰为 k216 round-2 判掉的 4 键镜像往返**（110→89 消失、89→110 回潮）＝不入账。
- Timeout 10=10 恒等。
- **ΔP −125 页级精确闭合**：刀面 **+7**（Node +1/Range +3/ShadowRoot +2/upgrading +1）＋探针页 **+9**（新页单侧 9P）＋opt-in **+21**（89→110 摆动）＋gethtml **−162**（截断 wobble 族，±200 带内）＝**+7+9+21−162=−125** ✓。

### round-2 终判（同 bin md5 `b053a4ba`，9.1 min）

**18304P / 301F / 10T**（F∪T 311 键）：

- **r1↔r2 F∪T 311 键字节恒等**（`comm -3` 空）。
- **GONE=7 同形·NEWIN=7 同形·Timeout 10=10**＝零 REG。
- **ΔP −33 页级精确闭合**：刀面 +7＋探针 +9＋opt-in +21＋gethtml **−70**（截断族下行摆）＝**+7+9+21−70=−33** ✓。

## 判读门生效记录

两轮电池零真 REG：round-1/round-2 GONE=7 键集恒等、NEWIN 语义面仅摆动族与预期哨兵；opt-in 4 键回潮与 k216 round-2 消失侧成镜像往返（同族振荡实证）。本轮未捕获需修复回归面。

## census

92,491＋7→**92,498**（corpus-only；探针页不入 census），距 DC-3 线 94,093 差 **1,595**。

终判锚：bin md5 `b053a4baa318ae627ebb58b0ee7a18f1`（两轮同 bin）。探针页 zz-k217-srd.html 留盘不入库（k198/k215 惯例）。

## 挂账

簇 E with-exceptions 1F；A3 HTMLOptionElement 跨文档插入 1F；NamedNodeMap removeNamedItemNS 3F（reactions 簇残池 5F）。
