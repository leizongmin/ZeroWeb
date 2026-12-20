# k355 刀蓝图：stream 位置族 call-time 锚二刀（prepend 首批锚快照 ×4＋replaceWith 统一去壳模型 ×20）＋P2F 拦截与移除序修正

时间：2026-12-12 00:20-00:57（双席合刀：prepend 席＋replaceWith 席，NOTICE 协调 /tmp/k355-knife-NOTICE-k355.txt）。刀位：`crates/engine/src/js_dom_shim/part15-positional.js`（两 hunk 域不相交）。
spec：https://wicg.github.io/declarative-partial-updates/ （插入点＝call 时参考子驻留；参考子缺失＝尾插域；层级门 → 配置校验 → 接收者移除步序）。

## 起点（k354 收账残面）

k354 落库后 `domparsing/stream-insertion-logic.html` 页 **129P/24F**（HEAD e7aea9e92 字节域）。剩 24F 四族：表族上下文 script ×14（k356 parser 深项）、preposition 捕获 ×6、adopting-target ×3、cross-realm ×1。本刀收 preposition ×6 中的 prepend ×4＋replaceWith 直调 ×2；replaceWith 面实际增益远超预期（统一模型连带翻绿 CE/TT/sanitizer/stylesheet 族，见判读）。

## 根因两族

### prepend 首批锚（×4：call-time first child ×2＋empty target 尾插 ×2）

corpus 注释钉形（782-784 行）：「referenceChild is captured when the method is called. If there is none（prepend 空目标）, the streamed content is appended, so children added later by other means end up before it」。旧 flush 臂首批锚＝各批重解 `container.firstChild`（活首子）——call 与首冲刷间他动增删子时插入点漂移。注：锚**校验**面（k352 切片 8）早已用创建时快照 ppFirstS——插入臂与校验臂双快照不同源即本刀根因。

修法（prepend 席）：首批锚改同源快照 ppFirstS（`st.lastIns` 置位后续批仍走末写锚链保写序——k348 双写案形不变）；锚离位宽容域回退尾插不弃 kid；insertBefore 掷错兜底 appendChild 不弃 kid。

### replaceWith 直调元素接收者（统一去壳模型，增益 ×20）

corpus 直调形（818-827 行）：`ref_node.streamReplaceWithHTML()`＝接收者即 ref_node，call 断言 `ref_node.parentNode === null`，期望 `<i></i><p>A</p>`（他动后加 `<i>` 居内容前＝**append 域**）。旧引擎元素接收者自壳形：接收者驻父至 close（call 断言红）＋创建即清旧子（无效配置变异面红）。

统一模型（replaceWith 席）：**接收者＝占位，移除执行**（旧子随移除自消＝整体替换，「got AB/AAB」泄漏族自解）；参考子 `rwNextS＝移除前读 self.nextSibling`——非 null＝内容插其前位（create_stream 占位形＝原位替换＋k352 A 族 12 拒绝案位移面同锚保形），null＝append 域；内容直落 parentS（`replaceWrap=false` 走既有 ref 臂）＝免壳免提升；`_p15AnchorDead` 改 rwRefS 单判（离创建时父 → 拒；null＝append 域恒活）。Comment/Text 既有铸壳臂保守保留（直调案均为元素接收者，mid-stream 观察面零证据）。

## P2F 拦截与移除序修正（核验席发现 → replaceWith 席落补丁）

v2（统一模型首版，bin 826a4f46）双席 solo 目标页 135P/18F 达标后，核验席 risk 页 solo＋v2 全腿 dom（2969P/438F/7T）判读发现 **stream-positional −2P/+2F P2F**：`streamReplaceWithHTML{,Unsafe} throws HierarchyRequestError before validating the sanitizer config`，断言崩溃 `Cannot read properties of null (reading 'childNodes')`＝校验掷 TypeError 时「the node is not removed」——v2 路由 `parentS.removeChild(self)` 先于 sanitizer 校验掷错点 `sanSnapS = resolveS(...)` 执行。

修法（v3）：元素接收者移除改挂起 `rwRemovePendS`，执行点后置到 sanitizer 校验块之后、仍在 call 同步域（先于锚快照/首冲刷/任何写）。保形依据：rwNextS 读数仍先于移除；有效配置路径移除同调用内同步完成（call 即移除断言不变）＝18 F2P 增益面全保；掷错路径回基线形（零变异）＝2 P2F 复位＋连带翻绿 `stream-html-sanitizer` 2 案（「invalid config 不得变异 DOM」——v2/base 双红：base 红自旧模型创建即清旧子，v2 红自校验前移除）。

## 迭代谱（双席收敛全记录）

- prepend 席：c1d05e1b（prepend 快照臂终形）→ bin c7525c2b **作废**（混入 replaceWith 席在飞中间态，未判读未绑）。
- replaceWith 席：三版占位提升迭代 → 中间态 solo **106P/47F（−23P mass P2F）＝锚死 self 判每写必拒实证**（bin 04c1d8ce 作废）→ 统一模型 v2（树 d0bf826c/abbacb56，bin 826a4f46）solo 135P/18F 达标 → v2 全腿 dom 2969P/438F/7T（+16/−16 含 stream-positional −2P/+2F P2F）→ **v3 移除序修正**（树 7685f21e，bin 66400d77）。
- 协调协议：/tmp/k355-knife-NOTICE-k355.txt 双席五轮署名（三缺口认领→统一模型→让位＋单席制→核验 P2F 拦截→补丁字节签收）。

## 判读收账（v3，2026-12-12 00:57 完跑）

- solo 门：insertion-logic **135P/18F**（恒等）＋positional **132P/10F**（复位）——双页达标后发射全腿。
- **dom 全腿 vs k354 基线（2953P/454F/7T）：2973P/434F/7T，dP=+20 dF=−20，changed=7/88，regression_rows=0，v3-only F=0，T Δ=0**。changed 页：insertion-logic +6/−6（prepend ×4＋replaceWith 直调尾子 ×2）、fragment-context +2/−2（tr 上下文 ×2）、custom-element +3/−3（CE 反应同步性 ×2＋CE 回调先行 ×1）、stream-html-sanitizer +2/−2（无效配置零变异 ×2）、stylesheet-does-not-block +1/−1、tt-pass-trusted +2/−2、tt-sanitizer +4/−4（24P/0F 全绿）。
- **tt 保险腿 vs k354 冻结基线：2963P/19F/16T，changed=0/180 全恒等**。
- v2 在飞 tt 腿随 v2 作废（kill，无判读价值）；v2 全腿 dom 判读存档（+16/−16 含 P2F ×2）为拦截证据。

## 残面（k356 交接）

表族上下文 script ×14（inert parse 表族 token 逐 token 执行＝引擎 parser 深项）＞adopting-target ×3＞cross-realm ×1；k353 遗留 id 组 `:not([id])`（s81 雷区）仍候选；replaceWith Comment/Text 壳臂 mid-stream 观察面（零证据，保守保留）。
