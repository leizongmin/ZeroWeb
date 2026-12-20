# 刀180 · per-interface 迭代器原型 @@toStringTag 8F 清零（2026-12-04）

WPT `webidl/ecmascript-binding/class-string-iterator-prototype-object.any.js` 5F（webidl 残池最大簇）：URLSearchParams 迭代器原型对象缺 own @@toStringTag 规范形。刀后邻接同根因增益 default-iterator-object 2F＋iterator-prototype-object 1F，合计 webidl 415→423P / 27→19F。

## 根因

part02.js `_ZW_HEADERS_ITER_PROTO` 是 URLSearchParams（entries/keys/values）与 Headers 共享的单一原型单例：`Object.create(%IteratorPrototype%)` 链正确（M2-S2 headers-basic checkIteratorProperties）＋own `next` stub {w:true,e:true,c:true}，但**无 own @@toStringTag**。WebIDL iterator prototype object 规范形要求 per-interface 原型＋own @@toStringTag `"<Interface> Iterator"` {w:false,e:false,c:true}。5 测全链路：①tag own desc 断言；②`Object.prototype.toString.call(proto)`；③defineProperty 改 tag 后 toString 跟随（writable:false 但 configurable:true 合法重定义）；④null-prototype 实例回落内置 Object 标签；⑤null 化外层原型后 own tag 仍显。shim 未覆写 `Object.prototype.toString`（part01b:2718 在案依赖 V8 原生 Get 走原型链读 tag 语义），原型对象修规范即 5 测自然闭合，无需动 toString 侧。

## 刀形（part02.js +31/-16）

共享单例改 per-interface 工厂 `_zwInterfaceIterProto(iface)`（`_ZW_ITER_PROTOS` per-tag 缓存＝接口单例恒等）：`Object.create(%IteratorPrototype%)`＋`next` stub 同旧形＋`Symbol.toStringTag` {w:false,e:false,c:true, value: iface+' Iterator'}；`_zwHeadersLiveIter` 签名加首参 proto，6 调用点（USP×3 传 'URLSearchParams'、Headers×3 传 'Headers'）。live 语义、实例 `it[Symbol.iterator]` 自返、链对齐全部不动。

邻接增益归因（k179 锚 F 行）：default-iterator-object.html `Object.prototype.toString returns correct value`＋`@@toStringTag has correct value from prototype`、iterator-prototype-object.html `Is specific to an interface`（per-interface 单例拆分直接兑现 USP≠Headers 原型恒等）。iterator-prototype-object 残 1F＝`next() throws TypeError when called on ineligible receiver`（%IteratorPrototype%.next 品牌检查，异根因留池）。

## 验证链（launcher flock pid 3082209，22:33:11–22:44:19Z）

- **钉 solo**（/tmp/k180-pin-solo.log）：part228 `test_iter_proto_k180_pins` 首跑即绿（4589 filtered，总面 4590）。
- **靶页 solo**（/tmp/k180-solo.log）：class-string-iterator **5P/0F** rc=0（release 重建内联，bin `295e0a94`）。
- **englib 腿**：**4585P/5F**＝恰五预存红（r138/t54/r41/r2979/wc_m1 恒等）＋part228 入册（4585+5=4590 闭合）。
- **webidl 腿**（bin `295e0a94`）：415→**423P** / 27→**19F** / 0T。F 集对 k179 锚（/tmp/k180-anc-webidlF.txt）comm：**REMOVED=8**（class-string-iterator ×5＋default-iterator-object ×2＋iterator-prototype-object ×1）/ **ADDED=0**，ΔP+8=−ΔF 闭合；逐页 P diff 仅三页（0→5、1→3、2→3），余 32 页逐字节恒等；页 multiset +1＝靶页自 0P 翻入册。
- **dom 腿**（同 bin）：60,155→**60,282P** / 2F（keypress-dispatch-crash＋idlharness 恒等）/ 4→3T。F 集恒等 comm 双向空；T−1＝interface-objects 整页 Timeout wobble 本轮未复现（在案 ~13% 基线，页级 P 恒等＝子测行零丢失，runner 终态补形挂账不变）；ΔP+127 恰 Range 双页截断带（dataChange −86↔+86、replaceData −41↔+41 双向漂移在案），余 384 页逐页恒等＝刀零 dom collateral。
- **bin md5 三点**：BEFORE=MID=AFTER `295e0a94`（solo 内联重建后三腿零漂移＝提交域 e11f36d12 字节判读）。
- fmt RC=0；拼接 shim node --check 过（34 chunks）；门禁 lei-pre-commit-guard PASS（3 文件 144 新增行零发现零提醒）。

## census

本刀 **+8**（webidl）。实测轨 fold 挂账顺延：k173 基 91,424 起，k176 ~133＋k177 +3＋k178 +12＋k179 +11＋本刀 +8 并轨，下轮电池轮实测收账（放大轨账面 94,138 同延）；DC-3 结论维持 s10k161 九腿判定。

## 残面与下一步

webidl 残池 19F/13 页：replaceable-setter-throws 3F（**下一刀候选**）＋put-forwards 2＋lpo/DefineOwnProperty 2（k178 V8 Proxy 不变量天花板）＋default-toJSON-cross-realm 2＋allow-resizable 2＋iterator-prototype-object 1（next 品牌检查）＋window-named-properties 1＋no-regexp-special-casing 1＋legacy-factor-function-subclass 1＋interface-prototype-constructor-set-receiver 1＋global-immutable-prototype 1＋builtin-function-properties 1＋attributes-accessors-unique-function-objects 1。

证据日志：/tmp/k180-pin-solo.log、/tmp/k180-solo.log、/tmp/k180-leg-{englib,webidl,dom}.log、/tmp/k180-legs-main.log（launcher）、/tmp/k180-{anc-webidlF,anc-domF,anc-domT,webidlF,domF,domT,na,np,nda,nd}.txt（锚与判读集）、/tmp/k180-shim-concat.js（拼接语法查）。
