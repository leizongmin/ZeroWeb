# 刀186 · iterator prototype object `next` 品牌门 1F 清零（2026-12-05）

WPT `webidl/ecmascript-binding/iterator-prototype-object.html` 子测「next() throws TypeError when called on ineligible receiver」1F：`assert_throws_js(TypeError, () => iteratorProto.next.call(new Headers().entries()))`。https://webidl.spec.whatwg.org/#es-iterators

## 根因

k180 拆分后的 per-interface 迭代器原型（`_zwInterfaceIterProto`，part02:4892）`next` 是**无门 stub**——`function () { return { done: true, value: undefined }; }`，任意 receiver 返 done，永不抛 TypeError； ineligible receiver 判据（无本接口迭代器内部槽的 this 须抛）完全不设防。实例侧 `_zwHeadersLiveIter`（part02:4910）以 own `next` 覆盖真实 live 算法——`proto.next.call(裸对象)` 走 stub 不抛。

## 刀形（part02）

- **`_ZW_ITER_BRAND_MAP`**（Map：proto → WeakSet）：per-proto 实例品牌注册表，门闭包捕获 `proto` 查表（无全局依赖——k185 同课）。
- **proto.next 品牌门**：`b.has(this)` 失败抛 TypeError「Illegal invocation」；过后委托 receiver 的 own live next（`own.call(this)`）；品牌过但 own next 缺席（被 delete/覆写为非函数）回落旧 stub 形，不经 proto 自委托（避免门函数自递归）。
- **`_zwHeadersLiveIter` 创建实例时注册**进 per-proto WeakSet（URLSearchParams/Headers 六调用点同经此单工厂＝单注册点）。

## 钉面（part234，~100 行）

k180 标签面回归（原型/实例 class string）＋eligible 推进（`proto.next.call(it)` 恰序取 ["a","1"] 再 adv）＋ineligible 三形（裸对象／跨接口双向全 TypeError）＋URLSearchParams 本接口 eligible＋per-interface 原型恒等回归＋实例 own next 主通道（新实例）＋游标共享耗尽面（门内委托推进与 own next 同一 live 游标，_it 耗尽续读 done）＋Array.from 消费路径（不经门）＋原型 own keys 零品牌表污染（字符串键仅 next）。

## 验证链（单发射，flock /tmp/k186-legs.lock）

判读锚＝k185 复跑腿（HEAD 198be9c25 域零刀字节：webidl 432P/10F／dom 60271P/2F/3T／englib 4590P/5F，bin 35c6dbdb）；k186 批跑 HEAD 48ff1b3cf（docs-only 尾随，shim/bridge 域字节恒等）。**混窗归因**：兄弟席 k187 刀体（part05）01:56:37 落树，晚于我 webidl/dom 腿发射（01:53:08/01:53:40，bin 1842fb01＝k186 单刀）——两 WPT 腿净域；我 englib 腿 02:05:34 编译 k186+k187 混合字节（bin 0edbc680）：

- webidl：raw 443P/9F/0T＝432 实域+1 靶+10 zz（兄弟席探针页 zz-k187-probe{,2}.html 在飞污染，已删）；实域 REMOVED=1 恰靶／ADDED=0／43 实页逐页 diff 全空，ΔP=+1=−ΔF 闭合。
- dom：60109P/2F/3T；F/T 四象限双向空；ΔP=−162 恰 Range 双页（dataChange 694→643／replaceData 761→650）截断噪声带，余 383 页恒等。
- englib（混合域）：首跑 4591P/6F——唯一新红＝本刀钉面作者错误：`ownNext` 探针用已耗尽迭代器（elig1/elig2 已消费 Headers 两对，第三读 done=true 是耗尽语义非主通道坏；同 run `spread:"a,b"` 新 keys 迭代器全消费＋`uElig` URLSearchParams 新实例双证主通道绿）。修钉＝ownNext 改新实例＋补游标共享 exhaust 断言；单钉复跑 1P/0F。终值 4592P/5F＝锚 4590+part234+part235（兄弟席钉，混域入册 +1P 绿）各 +1，红集恰五预存。
- fmt RC=0；拼接 shim node --check 34 chunks 过；探针无需（判据体自明）。

## census

本刀 **+1**（webidl）。实测轨 fold 挂账顺延：k173 基 91,424 起，k176 ~133＋k177 +3＋k178 +12＋k179 +11＋k180 +8＋k181 +3＋k182 +2＋k183 +2＋k184 +1＋k185 +1＋本刀 +1 并轨，下轮电池轮实测收账；DC-3 结论维持 s10k161 九腿判定。

## 推送域注记（e242c14ac）

push 前 origin 新到 ab9feb240（fix(layout-engine) R5467 正交竖排，仅 layout-engine 六文件）——与 shim/js_dom_bridge/zero-engine 域**零交集**，rebase 后判读域字节恒等延展成立，免复验（k182 判例域交集检查）。推送域 blob 四点绑定：part02 `e4cdb4228…`／part234 `54739961d…` md5 恒等＋master 刀186 条目=1＋bridge_tests 注册行=1（兄弟席 part235 注册行不入本刀提交域，留其工作区）。
