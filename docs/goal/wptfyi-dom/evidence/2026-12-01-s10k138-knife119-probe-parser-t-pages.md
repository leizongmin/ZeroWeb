# s10k138 · 刀119 前置：custom-elements/parser 整页 T 两案根因定位（探针分治 11 页）

- bin：`/tmp/k118-arm.bin` md5 `6367c1c3dc352fe2072cc3d3fc03ee89`（k118 终形冻结，本轮零改码）。
- 判读域：solo 探针腿 `/tmp/k119-leg-*.log`，time-limit 45-90s；`/tmp/k119-probe*.sh` 四轮发射器。

## 目标两案

- `custom-elements/parser/parser-uses-constructed-element.html`：k117h6 基线整页 T 零 partial。
- `custom-elements/parser/parser-custom-element-in-foreign-content.html`：同形。

## 分治探针结果（zz-k119-*，判读后保留至刀实施收尾删除）

| 页 | 语义 | 结果 |
|---|---|---|
| d-baseline | body tag 普通构造 | P |
| a-recursive-new | ctor 内 super 前 new 同类 | **T 零行** |
| b-return-another | ctor 内 new＋return 另实例 | **T 零行** |
| b2-return-prebuilt | ctor return 预建元素（无 new） | **T 零行** |
| a3-new-other | ctor 内 new 另一注册类 | P |
| a5-ce-face | 同 a 语义走 createElement 面 | F（完成，trace 断言不符） |
| b3-return-this | ctor return this | P |
| b4-return-primitive | ctor return 5 | **T 零行** |
| b5-return-object | ctor return 普通对象 | **T 零行** |
| b6-min-return5 | 最小 `constructor(){super();return 5;}` | **T 零行** |
| b7-d-shape-return5 | d 形＋return 5 | **T 零行** |
| b8-error-capture | error listener＋动态 test 名 | **T 零行**（listener 未注册＝head script 未执行） |
| b10-head-only | 无 body tag 同款 head | 2P |
| b11-stepped | 正常 tag 前置＋分步 script | **T 零行**（registry 含 T-ctor 条目即全页断） |
| d9-error-capture | d 形＋listener 头 | 2P（观测结构有效） |
| b15-b6-setup | b6＋`setup({allow_uncaught_exception:true})` | **3P**：`captured-error: Derived constructors may only return object or undefined` |
| b16-define-guard | test 前置＋try 包 class/define | 4P |
| b17-head-test | define 后空 test | T 零行 |
| b18-try-wrap | try 包 class/define（无前置 test） | T 零行 |
| b19-class-expr | class 表达式 | T 零行 |

## 根因链（定谳）

1. **V8 语义**：derived ctor `return <primitive/object 非 this>` → primitive 抛 `TypeError: Derived constructors may only return object or undefined`（b15 captured-error 实证；object 合法但触发 shim 合成判定）。
2. **shim 偏差 A（页 1）**：`_ceRunCtorInner` ret-check（part03:15287-15288）对 **parser 同步构造面**合成 `TypeError("...returned a value that is not the element being upgraded")`——该失败臂属 **upgrade 既有元素**语义（#upgrades），parser 构造（#concept-custom-element-construction）的 return-override 是**合法语义**（spec 要求 parser 使用 ctor 返回值——页 1 断言 `instance === anotherInstance`）。误报 → s358 report。
3. **shim 偏差 B（页 2）**：升级入口（`_ceUpgradeNode`/`_ceApplyConn` walk）**不查 namespace**——svg foreign content 内 hyphen tag 误构造 CE（spec #create-an-element-for-the-token 仅 HTML namespace 查 registry；c1 实证 svg 内 ctor 被跑）→ ctor `throw 'Bad'` → 吞＋report。c3 另证 svg 内元素连 SVGElement 面都缺（建成 HTML 面，`instanceof SVGElement` false）＝namespace 建面独立缺口。
4. **report → 页死机制**：s358（part03:15302）按 spec「report the exception for the global」fire window `error` → vendored testharness.js:5074 error listener → error_handler → `!allow_uncaught_exception` → **done()（5070）→ tests.complete() → phase 4** → 此后所有 `test()` 构造即 COMPLETE 不注册（2729-2730）→ probe `__zw_harness_complete`＋partial 空 → runner Timeout 收案（testharness.rs:10900-10907）＋1 秒即断。
5. **上游免疫模式**：fallsback 页 4 案全带 ctor throw/return 非法 → 上游带 `setup({allow_uncaught_exception:true})`（5069 不 done）→ 正常 fallback 断言全过。**页 1/页 2 无 setup**＝上游期望真浏览器零异常（页 1 return-override 合法；页 2 ctor 根本不该跑）。

## 修复面（刀119，待实施）

- **A**：ret-check 按**构造 vs 升级**分流——parser/createElement 同步构造面不走失败臂；完整 spec 需 parser 用 ctor 返回值插入（替换树内元素）。分阶段：先停 report（页活）→ 再修返回值插入（子测全翻）。
- **B**：升级入口 namespace 门（非 HTML namespace 元素跳过 registry 查找）＋ svg 元素 SVGElement 建面（c3 缺口独立评估）。
- 验收锚：两目标页 k118 bin 整页 T → 修复后页活（≥F 形）；子测期望页 1 = 2、页 2 = 1；wc 腿 F∪T 集只减不增（REG=0）。

## census

零翻面（纯定位轮），s10k137 权威 **82,859P 余 11,234** 不变。
