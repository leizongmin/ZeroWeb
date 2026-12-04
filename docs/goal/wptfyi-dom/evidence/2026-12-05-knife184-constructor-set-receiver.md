# 刀184 · interface prototype object `constructor` own 遮蔽 1F 清零（2026-12-05）

WPT `webidl/ecmascript-binding/interface-prototype-constructor-set-receiver.html` 子测②「Prototype chain [[Set]] creates property on receiver」1F。https://webidl.spec.whatwg.org/#interface-prototype-object

## 根因（探针两轮定谳）

页三形 set＋readback：window/navigator（普通对象）全过；`document.createElement('span')` 元素 proxy 形 set 后读回仍接口对象。探针（zz-k184-probe{,2}.html，用后即删）钉死：

- set 落位正确：`Object.getOwnPropertyDescriptor(span,'constructor').value === testValue`（gOPD trap 读 `_expando[key]` 可见）——R3042 set trap 已把非原始值落 own expando。
- 读回恒接口对象：与 set/读顺序无关（先读后 set／set 后读同形）＝非 memo 陈旧；expando 普适名（foo）set/get/delete 全通＝非通道问题。
- 唯 `prop === 'constructor'` 被 get trap R95 顶部短路（part03:40394）截走：分支内直走原型链（8 层 `_zwR98ProtoMemoFor` 走查返首层 own desc 值＝接口对象），先于一切 expando 分支——own 遮蔽不可达。

OrdinaryGet own 优先序（ECMA-262 §10.4.5 → §10.1.8）：实例 own 数据属性先于原型链；WebIDL interface prototype object 链 [[Set]] 须 CreateDataProperty on receiver（§3.6.9.3）。

## 刀形（part03 +14）

R95 分支顶部 own expando 先答：`_expando[key]` own 命中 `'constructor'` 即返该值＋`_zwNoMemoMark()`（expando live 面——set/delete 可变，no-memo 同本臂既有标记）；未设则原型走查照旧，未设 expando 的实例 `constructor` 恒接口对象（idl harness 身份面零扰动）。window/navigator 路径不经此分支，零变化。原始值 set 落 content attribute 的既有分流＝域外不落形（预存分歧，本刀不动）。

## 钉面（part232，~110 行）

子测①原样（Location/HTMLDocument/HTMLDivElement 三原型直设改值保 [[Enumerable]]: false）＋子测② window/navigator/span 三形（set 读回 testValue＋原型 constructor 不变）＋own gOPD 形 {w,e,c}=true＋live 二次赋值＋delete 回落原型链＋div 普适形（原型已被①改 testValue，own 遮蔽双证）＋未设实例身份回归。钉面一次过。

## 验证链（锚批+批 B 两发射，flock /tmp/k184-legs.lock 家族）

上游 2d4e7ab74（dataset defineProperty，webidl +15P 增益）后 k183 锚过期——先采同 HEAD（d4d37060d）零刀锚再落刀：

- **锚批**（/tmp/k184-anchor.sh，bin e8a12fe8 四点恒等）：webidl 445P/12F/0T（F 集=残池 12F 逐字恒等）／dom 60,194P/2F/3T（五线形恒等）／englib 4588P/5F（五红恒等，R2022 pin 不在 lib 面 grep=0）。
- **批 B**（/tmp/k184-batchb.sh，bin e8a12fe8→c87c5eed 两点）：webidl **446P/11F/0T**＝F comm REMOVED=1 恰靶页②／ADDED=0／逐页 P diff 全空，ΔP+1=−ΔF 闭合。dom **60,232P/2F/3T**＝F/T 四象限双向全空，ΔP+38 恰 Range 双页截断带（dataChange 687→728 +41／replaceData 691→688 −3，已知 ±150 双向带在案；k183 同带 −51 反向同性质），余 383 页恒等。englib **4589P/5F**＝五红恒等＋part232 pin ok（+1）。
- fmt RC=0；拼接 shim node --check 34 chunks 过。

## census

本刀 **+1**（webidl）。实测轨 fold 挂账顺延：k173 基 91,424 起，k176 ~133＋k177 +3＋k178 +12＋k179 +11＋k180 +8＋k181 +3＋k182 +2＋k183 +2＋本刀 +1 并轨，下轮电池轮实测收账；DC-3 结论维持 s10k161 九腿判定。
