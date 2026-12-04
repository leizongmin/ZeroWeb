# 刀179 · es-exceptions 三站点 11F 清零（2026-12-04）

WPT `webidl/ecmascript-binding/es-exceptions/` 三页 11F：DOMException-stack-accessor.any.js 5F＋exceptions.html 5F（"In iframe:" 消费面）＋DOMException-is-error.any.js 1F。上一轮 429 中断前完成根因定谳＋probe2-5 探针链收口（/tmp/k179-probe*.log：deStackDesc own→槽、protoStack undefined→accessor、IFRAME face RangeError→HierarchyRequestError 四级演进），本轮收养 WIP 完成验证落库。

## 根因与刀形（三站点）

### ① DE stack 规范形＋Error.isError（dom_exception.rs 单文件 +188）

- 实例 stack 从 own 空串改 `PRIV_STACK` 私有槽——实例非 own（"does not have an own stack property" 断言面），读面经 Error.prototype.stack accessor fallback 读槽（headless 无真调用栈，槽值空串）。proposal-error-stack-accessor 规范形。
- `Error.prototype.stack` accessor 化 `{get,set,e:false,c:true}`（经 Object.defineProperty 装 function-accessor 形，`has_accessor` 预检防双层包裹）：getter own data first（native Error own 形保真）→ DE 槽 fallback；setter 对 Error.prototype 本身 no-op（"setter ignores Error.prototype itself"），其余 receiver 装 own data `{w,e,c:true}`。
- `Error.isError` 覆写＝`is_native_error`（原生 Error 族）＋`PRIV_ISERR` 品牌槽补判（fill_instance 置位）——DOMException 判 error 是 whatwg/webidl#1421 语义，原生 branding 不识 DE。
- 安装时点：`build_and_register`（install_dom_bindings 链）内、global DOMException 定义后。`has_dom_exception` 早退门保幂等——**钉测 setup 必须先 install 后注 shim**（见钉面纪律）。

### ② docEl pre-insert 守卫（part03 +16＋part05 +15 双刀位）

detached docEl（part03 `appendChild`/`insertBefore`）＋R177 synthetic docEl（part05 同形两点）补 pre-insert 校验：Document 子（nodeType 9）→ `HierarchyRequestError` DOMException。https://dom.spec.whatwg.org/#concept-node-pre-insert

旧缺守卫直接 reparent：doc 挂入 docEl.childNodes 后 adoptAll330 沿 doc↔docEl childNodes 环无限递归 → RangeError 栈炸（探针栈直证 `adoptAll330` 帧 ×N；insertBefore 臂无 adopt 走查为静默环）。exceptions.html "In iframe:" 消费面（`document.documentElement.appendChild(iframeDoc)` 形）。

### ③ iframe BoundObject 静态面（part05 R187 +11）

R187 旧只转发 `Object.keys` 一静态——iframe 语料 `Object.getPrototypeOf` undefined 假面（探针 `gPO=undefined` 实证）。改全静态逐键 desc 复制（`{w,e,c}` 保真；prototype/length/name 除外——prototype 自挂、length/name 构造器自有形不覆写）。

## 钉面纪律（part227 常驻，132 行三站点断言面）

- **setup 顺序 = install→shim**（对齐 js_worker.rs 生产顺序）：`install_native_bindings` 先于 `generate_js_dom_shim()` 执行。后装被 `build_and_register` `has_dom_exception` 早退门挡（shim part01b polyfill 先占 globalThis.DOMException），native 面全缺席；part01b polyfill 仅 absent 时发布（`if (!globalThis.DOMException)`），先装后注全局面即 native 构造器。首跑 englib 钉测 TypeError `_acc.get of undefined` 即此因（4583P/6F）。
- **断言形状**：JSON dump 内嵌对象按转义串形写（part226 同款）；JS 字符串拼接字段（typeof 直拼）不带引号——`\"g\":function` 非 `\"g\":\"function\"`（二跑修此，4584P/5F 收口）。

## 验证链（launcher flock 串行 pid 3035545，22:12:55–22:24:46Z）

- **englib 腿**（/tmp/k179-leg-englib2.log，test-guard 包装）：**4584P/5F**＝恰五预存红（r138/t54/r41/r2979/wc_m1 红集恒等）＋`test_es_exceptions_k179_pins ... ok` 入册（4583+1 算术闭合）。
- **webidl 腿**（bin `ca9fc078`＝提交域 504794fda 字节）：404→**415P** / 38→**27F** / 0T。F 集对 k178 批3 锚（/tmp/k178-b3-webidlF.txt）comm：**REMOVED=11**（is-error ×1＋stack-accessor ×5＋exceptions ×5）/ **ADDED=0**，ΔP+11=−ΔF 闭合；逐页 P diff 仅三目标页（stack-accessor 4→9、exceptions 7→12、is-error 0→1），余 31 页逐字节恒等。
- **dom 腿**（同 bin）：60,309→60,155P / 2F / 3→4T。F 集对锚 comm **双向空**（2F/2F 零迁移）；T+1＝`dom/interface-objects.html` 整页 Timeout wobble（在案基线 ~13%，逐页 P 恒等＝子测行全在案零丢失，runner 终态补形挂账不变）；P −154 逐页 diff **恰 Range-mutations 双页截断带**（dataChange −89＋replaceData −65），余 384 页逐页恒等＝刀零 dom collateral。
- **bin md5 三点**：BEFORE `31983c6a`（21:54 旧 bin，LEG1 内 release 重建）→ **MID=AFTER `ca9fc078`**（两腿同字节＝提交域判读；DRIFT-WARN 为旧 bin 预期形，k178 同例）。
- solo 判据（/tmp/k179-esx2.log）：es-exceptions 七页 **137P/0F**（stack-accessor 8 测全 P、custom-bindings "If the implementation has a stack property on normal errors, it also does on DOMExceptions" P）。
- fmt RC=0；探针页跑后删净（wpt-data 零 zz-k179 残留）；门禁 lei-pre-commit-guard PASS（5 文件 358 新增行零发现零提醒）。

## census

本刀 **+11**（webidl es-exceptions）。实测轨 fold 挂账顺延：k173 基 91,424 起，k176 ~133（dom idlharness）＋k177 +3＋k178 +12＋本刀 +11 并轨，下轮电池轮实测收账（放大轨账面 94,138 同延）；DC-3 结论维持 s10k161 九腿判定。

## 残面与下一步

webidl 残池 27F 构成：class-string-iterator-prototype-object 5F（**下一刀候选**，iterator prototype 形态面）＋replaceable-setter-throws 3F＋put-forwards 2F＋legacy-platform-object/DefineOwnProperty 2F（k178 V8 Proxy 不变量天花板）＋iterator-prototype-object 2F＋default-toJSON-cross-realm 2F＋default-iterator-object 2F＋allow-resizable 2F＋window-named-properties 1F＋no-regexp-special-casing 1F＋legacy-factor-function-subclass 1F＋interface-prototype-constructor-set-receiver 1F＋散单。

证据日志：/tmp/k179-esx{,2}.log（solo）、/tmp/k179-leg-{englib,englib2,webidl,dom}.log、/tmp/k179-legs-main.log（launcher）、/tmp/k179-probe{2,3,4,5}.log（探针链）、/tmp/k179-{anc-,webidlF,domF,domT,*-pp}*（锚与判读集）。
