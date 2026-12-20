# 刀86 收账：.any.js/.window.js 包装骨架补 `<div id=log>`＝obj-eval 48 行对称翻绿（s10k96，2026-11-29）

刀体单文件：`tests/wpt-runner/src/testharness.rs`（`any_js_window_wrapper` 骨架 +6 行）。判读域二进制（release runner）：`c47eca8d3156821a69d3b6a5c51ef90a`。

## 根因

wptserve 对 `.any.js`/`.window.js` 语料的标准页面包装带 `<div id=log></div>` 容器（上游 wptserve handler 生成的固定骨架）；runner 的 `any_js_window_wrapper`（~10 调用点：dom idlharness＋webcrypto＋webgl 形等）此前缺它。idlharness 接口成员测试的 obj 表达式依赖该元素——dom.idl Node 面的 `document.querySelector("[id]").attributes[0]` 在无 `[id]` 元素页面恒返回 null，求值抛 `Cannot read properties of null (reading 'attributes')`，被 idlharness 记为「Unexpected exception when evaluating object」＝must-inherit 族集中假败。

## 刀85 收尾残池 census（chain85 dom 名册 1,396F 分组，本轮刀位选择依据）

- idlharness.window.js 1,011＋idlharness.any.js 375＝1,386＋散页 10。
- testname 形态：must-inherit 399／too-few-args 229／iface-proto 46／other 722。
- must-inherit 消息分解：obj-eval 异常 75（全部 `[id]`→null 形）＋341 原型缺成员（「expected string got undefined」——xmlDoc 68／new 72／element 63／Attr 57／PI 32／Range 52／DocumentType 23 等，接口原型成员挂载缺口，下一刀位）。
- obj-eval 异常构成：`querySelector("[id]")` null **75**＋`createExpression("//*")` Illegal invocation 4＋idl_test setup Illegal invocation 2。

## 修复

`any_js_window_wrapper` 骨架在 testharnessreport.js 与 case script 之间插入 `<div id=log></div>`，对齐 wptserve 标准包装。所有 ~10 调用点语料同享（均为 .any.js/.window.js 包装面，wptserve 对应形态同款骨架）。

## solo 判读（三页 any＋exclude/Node＋include/Node，bin `c47eca8d3156821a69d3b6a5c51ef90a`）

- F 1386→1338：**ADDED=0 / REMOVED=48** 对称零回归（P 1283→1331）。
- REMOVED 构成：must-inherit 37＋too-few-args 9＋other 2。
- null 异常 75→**0** 行；27 行 `attributes[0]` 残留转「expected string got undefined」＝**Attr 接口原型成员真缺口显形**（localName/name/namespaceURI/ownerElement/prefix 等——泛化臂刀80 已挂 Attr 接口但成员面不全，下一刀位）；6 行 Illegal invocation 残留（createExpression 4＋setup 2＝XPathExpression shim 面独立缺陷挂账）。

## 电池 chain86（09:55:15–10:12:25Z，17.2min；四腿 md5_pre==md5_post 恒等 `c47eca8d…`；CHAIN86-EXIT=0）

- san 773P/5F/0T：计数恒等。
- dom **59,161P/1,348F/3T**：F 名册 comm **ADDED=0 / REMOVED=48**——REMOVED 集**与 solo 域逐字节恒等**（diff rc=0）；T 名册逐页恒等（3 页集）；ΔP −41 逐页闭合＝翻面 +48 − Range-mutations 截断带 −89（dataChange −108／replaceData +19，±150 已知振荡族内，刀83 −362/刀84 +606/刀85 −59 同族）＝零未知页。注意基线对账勘误：chain85 dom P 实为 **59,202**（59,107 是 chain84 数字，判读时口算基线错记一次即对账纠正）。
- tt 2,288P/14F/18T：F/T 名册逐行恒等。
- ref：Layout 521/521＋Text 204/204＝725/725 恒等。

census：**+48 → 86,445，距 DC-3 ≥94,093＝7,648**（ΔF=−48 全真翻面；截断带不入）。

## 残面挂账（不闭）

- Attr 接口原型成员缺口 27 行（solo 域）＋must-inherit 原型缺成员 341 行（电池域 xmlDoc 68/new 72/element 63/Range 52/PI 32/DocumentType 23 等）＝接口原型成员挂载面，下一刀位。
- XPathExpression `createExpression` Illegal invocation 4 行＋idl_test setup 2 行＝XPath shim 面（obj-eval 族残余，独立刀位）。
- too-few-args 229 行＝操作调用 arity throw 检查面。
- NodeIterator/TreeWalker 实例原型链（刀85 挂账沿袭）。
