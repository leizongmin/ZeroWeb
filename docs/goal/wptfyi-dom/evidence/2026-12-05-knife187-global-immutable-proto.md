# 刀187 · global 原型链不可变面收口 1F 清零（2026-12-05，wptfyi-dom）

WPT `webidl/ecmascript-binding/global-immutable-prototype.any.js` 子测①「Setting to a different prototype」1F。https://webidl.spec.whatwg.org/#interface-prototype-object

双席协同批注：本刀与姊妹席刀186（iterator-prototype 1F，part02，commit 7b858d2f/e242c14ac）同窗并行；跨轨 k187 撞号（wptfyi-css 2026-11-30 part199 calc-size 已有 css 域 k187）按 goal 域消歧（k174 先例）。

## 根因（探针定谳）

判据对 self 原型链 setup 快照**每环**断言 `Object.setPrototypeOf` 异值必抛、同值必过。探针三页（zz-k187-probe{,2,3}.html，用后即删）链解剖：probe1 初版 live 走查是**自污染探针**——link0 对 self 的 diff-set 当场成功（正是被探 bug）把全局原型改成新 `{}`，walk 从此走自造无限新对象链（12 环帽截断假象）；probe2 无变异走查定谳真链五环形：

```
globalThis → Window.prototype(k149 透明转发 Proxy 门✓) → WindowProperties NPO(slice37 setPrototypeOf trap V===baseProto 门✓) → EventTarget.prototype(无门✗) → Object.prototype(V8 内建 immutable 面✓)
```

已抛三环＝k149 门／NPO 门／**V8 内建**（`%Object.prototype%` 内建 immutable-prototype face——内嵌 rusty_v8 与 node V8 同形抛「Immutable prototype object 'Object.prototype' cannot have their prototype set」，node 12.4 实测互证；Reflect 面 V8 quirk 返 true 实改原型，判据不消费）。缺环＝globalThis（真全局无 JS 可见 `[[SetPrototypeOf]]` 钩子——V8 `ObjectTemplate::SetImmutableProto` 模板臂与 NPO setPrototypeOf 接线互斥，k149 注释 24080 挂账「另刀评估」即本刀）与 EventTarget.prototype（裸函数 prototype 槽普通对象，diff/dunder/Reflect 全不抛）。

## 刀形（part05 +47）

**Object.setPrototypeOf 宿主函数包装**（非 Proxy 包裹——零身份漂移，ET.prototype 上千引用站恒等保形）：不可变集＝`globalThis`＋`EventTarget.prototype`（仅 wired 腿安装），异值抛 TypeError／同值放行原生 no-op；其余 target 原生透传。method 简写落 name/length 内建面（`'setPrototypeOf'`/2、无 own prototype 槽），赋值走既有 `{w:true,e:false,c:false}` 槽 enumerable 保形。接线块条件提升为 `_zwV8Semantics37` 变量复用作安装门（wired=false 腿 QuickJS slice36 own 面零漂移）；安装点在接线块后——接线 probe 与接线自身对 globalThis 的 setPrototypeOf 走原生。审计：接线块后 shim/宿主 JS 无 bare globalThis 直设点；全 wpt-data 仅 3 处 test262 hit（`setPrototypeOf(Object.prototype)` 期望原生抛错面＋ShadowRealm Reflect 面——均不经包装器）。挂账面（FIXME 在码）：`__proto__` 写与 `Reflect.setPrototypeOf` 对不可变集仍走原生内部方法可实改原型（test-setting-immutable-prototype 三面判据未入 webidl 语料）；真三面不可变须 Proxy/模板臂协同设计另刀评估。

## 钉面（part235，~150 行）

wrapper 内建面三证（name/length/无 own prototype 槽）＋两环门面六证（globalThis/ET.prototype 异值 TypeError、同值 NO-THROW＋链保形、null 与原始值 spec 形）＋透传两证（普通对象/函数）＋V8 内建 Object.prototype 面保形（native 抛不遮蔽）＋链形双跳恒等（WP→NPO→ET→OP 五环全形）＋interface 装配链保形＋判据复刻双证（快照五环子测①全抛/子测②全过）。首版 `npoIdentity` 断言写错（单跳比较 WP 的 proto＝NPO 与 ET 的 proto＝Object.prototype——本就不同对象），订正为双跳恒等断言后全绿。

## 验证链（批 flock /tmp/k187-legs.lock）

锚＝k185 复跑腿（HEAD 48ff1b3cf 纯域，bin 35c6dbdb：webidl 432P/10F/0T／dom 60271P/2F/3T／englib 4590P/5F）＋k186 批腿（bin 1842fb01＝k186-only 域，webidl 443P/9F）。

- **批**（发射 02:12:10，HEAD 7b858d2f＝姊妹席 k186 已提交、我方字节未提交的混装树；源码冻结 md5 断言 KNIFE-DRIFT-ABORT 门过，bin 三点 0edbc680→0edbc680→38700551 同源漂移已知形）：webidl **434P/8F**＝432+2 翻行闭合，F comm REMOVED=2 恰双靶行（iterator＋global-immutable）/ADDED=0；englib **4592P/5F**＝4590+双 pin 全 ok＋五预存红恒等（R138/t54/r41/r2979/wc_m1）。dom 腿瞬态零输出死（fetch 行缺失＝make 内部竞态，2071 字节即崩；磁盘 511G 充沛排除守卫连坐），独立补腿重跑（flock 同锁 /tmp/k187-legs.lock，pid 3930491）：**dom 60295P/2F/3T**＝F/T 四象限双向空、ΔP+24 恰 Range 双页截断带（带 ±150，已知噪声形），runner 全程 100% CPU 端缓冲常态（11 分钟墙钟）。
- k186 批混装 englib 交叉证：4591P/6F＝基线 5＋其 pin 瞬态 1F（我方复跑该 pin ok）；其 b-webidl P 443＝432+1 翻行+10 **我方 probe1/probe2 骑其腿污染**（01:53 时 zz-k187-probe{,2}.html 尚在语料，01:59 删；COORD 已闭合归属，F 集零污染）。
- 靶页 solo（FILTER=global-immutable-prototype）双子测全 Pass（刀后即时）；探针三页用后即删，批发射时语料零 zz 页。

## 换基复验（推送域 1a80d7631）

push 前 rebase（a1cac8f35→1a80d7631）并入上游四刀：ab9feb240（layout-engine crate，零 engine 交集）、e242c14ac（姊妹席 k186，本地 7b858d2f 同 diff 异基，rebase 判已上游自动 drop）、**21d344d32**（html 轨刀175 域：part04 +25/-25 R3042 get/set 门控收尾＋**part05 +11/-2 同文件异 hunk 无冲突合并**＋part38 钉面＋keyboard 页 24F 清零）＋b188aa1db（css k280 perspective-origin：纯 Rust 侧 computed_style 新文件零拼接面）。同拼接体（k182 判例）→ 推送域三腿复验（flock /tmp/k187-legs.lock，发射 02:32:15）：

- webidl **434P/8F**＝F comm 对批腿双向空（REMOVED=0/ADDED=0）。
- dom **60103P/2F/2T**＝F/T 四象限 comm 零迁移（批锚 T 行锚定 grep 3→2 差为未锚定计数含行内 Timeout 字样，anchored comm 恒等），ΔP−192 恰 Range 双页截断带回摆（k185 +192/k186 −162 同带，已知噪声形）；上游 keyboard 页增益在 html 语料不落 dom 面。
- englib **4600P/5F**＝五预存红恒等（R138/t54/r41/r2979/wc_m1），+8P＝上游 b188aa1db/21d344d32 自带钉面增量（归因其 commit，非本刀域）。

复验全净，推送域 shim/engine 面验证闭合。

## census

本刀 **+1**（webidl）。实测轨 fold 挂账顺延：k173 基 91,424 起，k176 ~133＋k177 +3＋k178 +12＋k179 +11＋k180 +8＋k181 +3＋k182 +2＋k183 +2＋k184 +1＋k185 +1＋本刀 +1 并轨，下轮电池轮实测收账；DC-3 结论维持 s10k161 九腿判定。
