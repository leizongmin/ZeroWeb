# s10k162 · 刀159.1 DOMException attribute getter 函数名规范形＝webidl idlharness attribute 3F 翻面（2026-12-04）

刀159 残池挂账「getter 函数名 3F」窄刀收口。基线＝s10k161 九腿 census webidl 腿（349P/93F，bin `b7669bd78e5cb2e7`，HEAD `d296e85ba` 谱系）；本轮基座 HEAD `0154feea2`（css 刀264b＋rendering docs 已并入，与本刀文件域不相交）。

## 1. 断言面

idlharness.any.js 三键：`DOMException interface: attribute name/message/code`——WebIDL §es-attributes 规定 regular attribute 的 getter 函数名＝`"get " + 属性标识符`，idlharness 断言 `Object.getOwnPropertyDescriptor(proto, id).get.name === "get <id>"`。刀159 accessor-property 形生成函数默认名空串（实证 `expected "get name" but got ""`）。

## 2. 刀形（dom_exception.rs +29 行）

`FunctionTemplate` 侧 v8 crate 未暴露 `SetName`（仅 `set_class_name`，且 getter Function 由 `set_accessor_property` 在原型**实例化时**才生成），故在既有实例化块（`tmpl.get_function` 之后，`proto_obj`＝真实原型对象在手处）经 property descriptor 取 getter 函数改名：

`proto.get_own_property_descriptor(id)` → desc `.get` → `v8::Local<v8::Function>` → `Function::set_name("get <id>")`——与 R137 构造器改名同路径（V8 函数 name 属性 JS 侧只读，set_name 为 C++ 侧通道）。三属性循环 {name, message, code}；任一环节取不到静默 continue（既有红集不受影响）。

## 3. 判读（bin md5 `f0afd8290d563534`）

| 面 | 数 |
|---|---|
| webidl solo 腿 | **352P / 90F / 0T**（基线 349P/93F/0T） |
| REMOVED | **3**＝idlharness attribute name/message/code（逐键列出） |
| ADDED | **0** |
| ΔP | +3 == −ΔF 闭合 |
| TT 腿 | 2897P/1F/16T，F/T 集对 census 锚 comm=0 |
| san 腿 | 773P/5F，F/T 集对 census 锚 comm=0 |
| engine lib | 4557P/5F，红集 {r138, t54, r41, r2979, wc_m1_ce_clone_initial_attr} 与刀264b 期台账逐键恒等 |

fmt 零 diff；构建域仅 dom_exception.rs（引擎增量编译）。

## 4. census 记账

实测轨（s10k161 口径）91,376 → **91,379**；放大轨账面 94,107 → 94,110。DC-3 线 94,093：实测口径差 −2,714，未变达标结论（s10k161 判定与杠杆分析维持）。

## 附：日志

`/tmp/k1591-leg-{webidl,tt,san}.log`；F 集提取 `/tmp/k1591-{anchor,new}-f.s`（comm 四象限）、`/tmp/k1591-{tt,san}-{a,n}.s`、`/tmp/k1591-englib-f.s`。
