# 刀k224：insertAdjacentHTML 产物引擎孪生 hydration——form-disabled-callback 9P/1F→10P/0F

刀面 bin `85bc0cf2e21f33f4d66a0382a3ff74d6`（/tmp/k224-final.bin，knife 特征串 grep=4；guard 构建
`--per-proc-mem 6 --total-mem 12 --time-limit 2400`，34.66s）。k223 残红 submit 键（submit-entry 1F）收口。

## 根因链（三探针定谳，probe a/b 对 bin `321c36a1`）

页面链：`populateForm`（targetted-form.js）= `document.body.insertAdjacentHTML('afterbegin',
'<iframe…><form>…<my-control>…</form>')` → 断言 `e=my-control-value` 必须出现在 submit query。
失败面 `assert_not_equals: got disallowed value -1`（第二断言）。

1. **probe a（zz-k224-a）推翻 k223 t1 旧读数**：IAH attach 站钩子 `__zwCeAttachForAdded` 正常触发
  （`roots=[MC-X,FORM], pc=true`），ctor n=2（镜像 p1＋form 内 e 均升级），gEBI 返回镜像（sel=null）
   protoSwap=true。升级不缺位——k223 探针 t1「n=0/protoSwap=false」测的是 engine 域对象，归因域错。
2. **probe b（zz-k224-b，test-4 逐字克隆）**：页面持有的 form = **引擎 wrapper**（gEBN→nextSibling，
   sel=`form`），其 childNodes = 引擎子（sel=`mc-x[name="d"]/[name="e"]`，protoSwap=false）；
   `_formControls` CE 臂 `_ceUpgraded.get(引擎子)` 恒 false → elementsLen=0、fd=""、submit query=""。
   **wrapper 视图 FACE 身份分裂**：升级态（ctor/attachInternals/setFormValue → `_ceFormStateVals`）
   全在解析镜像（`_zwFragmentAdded` 本地视图）上，宿主 apply 产物（引擎树，查询/提交消费域）零携带。

## 修复面（2 文件）

- **part03**：`_zwCeHydrateEngineTwins117(roots)`（`__zwCeAttachForAdded` 定义后，~19485）——镜像升级
  后按 k197 viewSel 路径反查引擎孪生（qS 重放 InsertAdjacentHtml，apply 前可解析），移植
  `_ceUpgraded`＋`_ceFormStateVals` 双表。语义＝同一逻辑元素双表示的状态一致性，**非 ctor 重放**
  （spec 一次 ctor，用户侧效已在镜像发生）。FACE registry 不注册孪生＝k223 disabled sweep 不达无
  ctor 孪生（sweep 仍走镜像，disabledHistory 页面不变）。未盖 viewSel 位形（beforebegin/afterend、
  handle 容器形）不 hydrate。
  https://html.spec.whatwg.org/multipage/custom-elements.html#upgrade-an-element
- **part04**：IAH attach 站（14700 后）调 `globalThis._zwCeHydrateEngineTwins117(_iahAdded)`。

## 验证

- solo form-disabled-callback（bin 85bc0cf2）：**10P/0F rc=0**（基线 9P/1F）。
- probe b 复跑：q=`?e=my-control-value`（d 键精确缺席）、elementsLen 0→2、n=2（无 ctor 重放）。
- 钉面零漂 ×4：ElementInternals-validation 12P/2F（既有红）、form-associated-callback 5P/0F、
  form-reset-callback 3P/0F、ElementInternals-form 2P/0F。
- **电池双轮**（launcher flock 单例＋逐轮 bin md5 内嵌断言，TIME_LIMIT=1800；s1 09:08:58Z、s2
  09:19:49Z–09:28:23Z，bin 85bc0cf2 双轮同字节；发射前 zz 探针删净，corpus zz-grep=0）：
  - 锚 = k223-s1 nozz 272 键（/tmp/k223-s1-ft-nozz.txt，保前缀提取式同形）。
  - **s1** 17749P/261F/12T·273 键：GONE=1 恰 submit 键；NEWIN=2＝property-reflection-idl-setters
    （首发）＋property-reflection-imperative-setup（k222-s1 T/k222-s2 P 在册振荡者）两整页 Timeout。
  - **s2** 17843P/261F/10T·271 键：**NEWIN=0 严格**、T 10=10、GONE=1。s1↔s2 comm 恰两 proprefl
    Timeout 键＝同 bin 翻侧＝wobble 族非刀因。
  - 冻结 bin solo 双页（2700P/0T ×2，同字节第三采样）＝proprefl wobble 归因闭合（k223 +11P env
    benefit 同族先例）。
  - 算术闭合：F 261=262−1（submit）；T 12=10+2（s1 wobble）→10；键 273=272−1+2→271=272−1。
  - P 总数浮动（17354→17749/17843）＝gethtml.html 截断噪声带＋proprefl 完成化，不入判读不入 census。
- census：92,529+1 → **92,530，距 DC-3 校准线 ≥94,093＝1,563**。

## 判读陷阱注记

- k223 探针 t1 旧读数（n=0/protoSwap=false）归因域错：t1 测的是 gEBN 域引擎对象，镜像域升级早已
  发生——「钩子未触发」叙事证伪，真实缺口在消费域身份。跨域对象判读先核对返回域（sel 有无）。
- FormData ctor 面（fd="" 恒）＝独立枚举臂（非 _formControls），本刀不触（k225 候选，无语料钉面）。
- 引擎孪生 protoSwap 观察为 true（n 恒 2 无 ctor 重放）＝视图物化路径的旁路升级面，未植入、未触
  本刀语义，挂记待考。

## 残面挂账（k225+ 候选）

FormData ctor FACE 值臂（独立枚举臂）；IAH beforebegin/afterend 位形 CE hydration（viewSel 缺章）；
innerHTML setter 面孪生 hydration（part05 attach 站同构缺口，无语料钉面）；孪生 validity/disabled
seen/proto 面；owner form checkValidity＋:valid :invalid CE 臂 2F；delegatesFocus 2F；target-element
GC 1F 低优；pending 窗连接面 FACE 首派；engine id 索引 tree-order-first。
