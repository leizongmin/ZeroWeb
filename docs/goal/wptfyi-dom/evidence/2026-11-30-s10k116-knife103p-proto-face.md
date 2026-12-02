# s10k116 · 刀103'：PI 实例 relink＋原型缺席 op 钉＋原型 getter brand check 族

**日期** 2026-11-30\
**刀位** k102' 挂账⑤（PI 原型 EventTarget 断裂）＋刀90-A 排除面部分清偿\
**刀体基座** 上游并入 29e75c8ab（兄弟流刀102 template contents ownerDocument，part03/part04 零码域相交本刀触面）\
**判读二进制** BIN_MD5 `1a550a427f97532ee9786a25f562fe38`（k103b2 五腿电池；k103b1 前批 9d2dd651 为 F 补钉前中间批）\
**基线锚** k102'（solo 2598P/119F / dom 60,276P/129F / tt 2289P/15F / san 773P/5F / ref exit0）

## 根因链（探针四轮定谳，zz-k103diag q/r/s 系 22+10+4 检查项）

1. **PI 断裂根因**（q12 活验）：part03 detached 厂 createPI 尾行 R117 relink
   `setPrototypeOf(n7, Node.prototype)`（先于 PI 链修正）→ 实例链跳过
   PI.prototype/CharacterData.prototype → primary interface/Stringification/instanceof
   红＋刀94 动态 own 遮蔽（链感知 gOPD 隐藏＋arity 门壳）对 CharacterData 方法族
   不生效（链上无同名）。**relink 一行修 18 键**（inherit 8＋too-few 8＋primary＋
   Stringification）。part02 maker（_zwMPiFromBogus 路径，R179 臂落
   Comment.prototype）同形补 relink。
2. **挂错层**：CharacterData.remove 曾在 Node.prototype（R238 泛型兜底——探针 s4：
   CD 链上 ET 无 remove、r6 却可达）；Element.remove desc w/e 缺省 false＋匿名 name。
3. **brand check 缺席八面**：AbortSignal.aborted/reason、AbortController.signal、
   Attr.value/nodeValue、Node.isConnected、customElementRegistry×3 原型 getter 对
   prototype 接收者不抛 TypeError。
4. **stringifier 缺席**：DOMTokenList/Range 原型 toString 缺（Range 实例 own
   toString 在，r10）。

## 修形（part02 +2 块 / part03 +3 块 / part05 +1 块 / part16 +2 块）

- **面A**：part03:32545 区＋part02 maker 尾 relink PI.prototype（保底 Node）。
- **面C**：part16 刀103' 块 CharacterData.prototype.remove（**直实现体**——k88
  转发模板不适：CD 实例无 own remove，转发自环；R238 Node.prototype.remove 兜底
  保不动——Range extractContents 守卫依赖）＋part03 Element.remove desc 补
  w/e:true＋name/length 钉。
- **面F**：六 getter brand check（instanceof 判）＋enumerable:true＋getter name
  「get X」规范形钉。CER×3 经 _k103CerB 包层（_defGetter 共享 helper 的
  R3046 enumerable:false 契约不动，仅三成员装后重钉——k90 attr accessor
  enumerable 先例 ADDED=0）。
- **面G**：DOMTokenList/Range 原型 toString（brand throw＋own toString gOPD
  委托＋name/length 钉）。

**链式揭示两次**（刀102' 三层掩盖同族）：①brand throw 修后断言链推进到
enumerable 层（isConnected/Attr/CER「property should be enumerable」）→ 翻 true；
②Attr.value 推进到 setter 层（「calling setter on wrong object type must throw
TypeError」——_r122Set 缺 brand）→ **挂账 104'**（本轮收口不再追层）。

## 判读（五腿，BIN_MD5 `1a550a42`）

| 腿 | k102' 基线 | k103' | 判定 |
|---|---|---|---|
| solo idlharness | 2598P/119F | 2636P/81F | **R=38/A=0**（ΔP+38＝ΔF−38 算术闭合） |
| dom 电池 | 60,276P/129F | 60,299P/91F | **R=38/A=0**（ΔP+23 vs ΔF−38 差额＝页预算截断落位，F 集恒等） |
| TT | 2289P/15F | 2289P/15F | 恒等 |
| SAN | 773P/5F | 773P/5F | 恒等 |
| reftest | exit 0（521/521＋204/204） | exit 0 同 | 恒等 |

兑现 38 行逐族＝PI 簇 18＋CD.remove 2＋DTL/Range stringifier 4＋brand check 族
14（signal×2/aborted×2/reason×2/CER×6/isConnected×2），与修面一一对应。

**判读纪律两记**：①基线 /tmp/k102-solo-cur2.t 是键级剥离格式，与全行 comm
对账产生「全换血」假象（REMOVED=119/ADDED=95）——从 v2 solo log 重提全行基线
后 R/A 定谳（k102' 页级 comm 纪律同族）；②发射器 sed 派生日志名
k102b2-v2run.log→k103b1run.log（连字符丢失）——首查 `ls /tmp/k103b1*` 定位。

## 挂账（104' 输入）

- **Attr.value/nodeValue setter brand**（链式揭示③——_r122Set 包层，键×2 残红）
- **PI previousElementSibling/nextElementSibling**：relink 修继承判后值仍
  undefined（_zwMDefineSiblings 无父臂返 undefined 非 null）×2 残红
- **attr/doctype k91 accessor 槽缺省族 9 键**（undefined→null/''/空 NL——**og
  返 undefined 是 v5 基线契约不可动**，修槽供值侧：doctype childNodes 槽
  NL 实例化＋兄弟父槽 null＋baseURI 槽）
- **Event isTrusted own accessor 化 5 键**（value→accessor 形；写点谱广——
  part03:22422 R312＋part06 defineProperty 标记四处，须槽写点同步）
- **NodeIterator.prototype 3 op**（nextNode/previousNode/detach——工厂槽实现）
- Document.prototype 族 ~30（implementation/children/firstElementChild/
  lastElementChild/childElementCount/contentType instanceof/own 面＋fullscreen
  setter 形＋exitFullscreen/requestFullscreen reject promise）
- Element classList setter（PutForwards）/children/attributes instanceof
  （NamedNodeMap 全局缺席——刀89 留档工厂 length 写点面未全谱）
- NodeList proto Array→Object（R198 RadioNodeList 依赖面先核）/toString join
  形/item own 面；Stringification HTMLDivElement 之谜（text 实例 own tag
  proxy 病面——s1 syms:0 与 r1 tag 矛盾待查）；HTMLCollection primary；
  AbortSignal.onabort inherit

上游 TT 1 行跨流协调仍挂。DC-3 census 87,646 距验收线 ≥94,093 余 6,447（本刀
dom −38F/+23P 方向增益未入快照口径）。
