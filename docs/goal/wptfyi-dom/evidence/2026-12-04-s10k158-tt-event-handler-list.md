# s10k158 · 刀158 TT 事件处理器内容属性名单 21 名补全＝100F 清零＋1F 同刀红利（2026-12-04）

上轮（s10k157）解锁两 module 页后的新 F 库存 100F（81 set-event-handlers「calls default policy」＋19 getAttributeType）定性为 TT event-handler content attribute sink 面。本轮定谳根因＝**事件处理器内容属性名单不完整**（part12/part13 同表副本同缺），名单补全即双面收口，**零逻辑改动**。

## 1. 根因定谳

- **getAttributeType 19F**：语料全名集（pin html.idl 四接口 GlobalEventHandlers/WindowEventHandlers/HTMLMediaElement/SVGAnimationElement regexp 解析，90 名）对 `_zwTtEventHandlers`（part12:216，s10k101 期建）comm 恰 19 名缺口：onafterprint/onbeforeprint/onbeforeunload/oncommand/onhashchange/onlanguagechange/onmessage/onmessageerror/onoffline/ononline/onpagehide/onpagereveal/onpageshow/onpageswap/onpopstate/onrejectionhandled/onstorage/onunhandledrejection/onunload＝WindowEventHandlers mixin（body/frameset 反射面）＋GlobalEventHandlers oncommand（invoker commands）。现有臂 a（名单成员 × elementNs ∈ {HTML,SVG,MathML} × attrNs 空 → TrustedScript）逻辑完备，纯名单缺。
- **set-event-handlers 81F**：`__zwTtAttrSinkData`（part14:511）复用 `__zwSanEventHandlers`（part13 同表副本）——同 19 名缺 → setAttribute/setAttributeNS 不咨询 default policy（seenSinkName undefined）。
- **特例组 2F**：页尾字面钉面 div.setAttribute("onwaitingforkey"/"onbegin")——语料 helper `IDL.match(regexp)[0]` 只取首 interface 块未入主循环名集，但 TT 判定按属性名单不按元素（div 设 media/svg 专属名亦须咨询 policy）。onwaitingforkey＝HTMLMediaElement encrypted-media 扩展、onbegin＝SVGAnimationElement。
- **负例边界核实**：14 个负例名（onreadystatechange/onvisibilitychange/ondevicemotion/onopen/ondoesnotexist 等＝XMLHttpRequest/Document/Window 专属 IDL handler 非元素 content attribute）与 21 名不相交；基础 getAttributeType 页循环生成无字面负例——补名零外溢。

## 2. 修复（刀158，零逻辑改动）

`part12-trusted-types.js` `_zwTtEventHandlers` 与 `part13-sanitizer.js` `_zwSanEventHandlers` 两表各补 21 名（19 缺口＋onbegin/onwaitingforkey），带 spec 链接（HTML #event-handlers-on-elements）与同表副本纪律注释。消费面审计闭合：part12:261（getAttributeType）／part14:511（AttrSinkData，本刀目标面）／part13:1024/1029/1212（sanitizer 删面，语料零钉面）。

## 3. 验证（bin `b47c21691aef2410`＝提交域字节）

| 面 | 数 |
|---|---|
| set-event-handlers 页 solo | **521P/0F/0T**（k157 440P/81F→全绿） |
| getAttributeType 页 solo | **90P/0F/0T**（71P/19F→全绿） |
| 全 TT 腿 | **2897P/1F/16T** vs k157 锚 2796P/102F/16T |
| san 腿（part13 共享文件） | 773P/5F/0T，F 集对 k129 锚逐字节恒等 |

**REG 四象限**：REMOVED=101（恰两目标页 81+19＋红利 1）、ADDED=0、Timeout 16=16 恒等、ΔP+101==−ΔF 闭合＝零未解释残差。**红利**：`trusted-types-event-handlers.html :: div.oncommand should be blocked`（enforced 页无 default policy 须 TypeError——k157 缺表不抛）1F→P，页 91P/1F→92P/0F，同刀机制归因。残 1F＝SVGScriptElement.innerText（跨流 carryover，s10k107 在案归因上游 html 流刀95，非本刀域）。

**双席互证**：同 session 核验席自发分化（/tmp/k158-RECEIPT-TT-RECON.txt），独立四象限对账与 writer 席逐项一致；san 腿双跑互证（writer /tmp/k158-leg-san.log vs verifier /tmp/k158-leg-san-authoritative.log 均 773P/5F/0T）。发射窗事故记录：两次 make 实例死于 head 管道 SIGPIPE／启动竞态（孤儿 test-guard 树已按 cmdline+cwd 归属清理），干净重发后在飞双跑未连坐。

## 4. census（放大轨口径）

93,780 ＋ 101（两页 100 翻面＋红利 1）＝ **93,881，距 DC-3 校准线 ≥94,093 余 212**。TT 真实池 102F→1F（carryover）。

## 5. 挂账

- SVGScriptElement.innerText 1F 跨流协调（上游 html 流刀95 innerText setter 面，s10k107 起在案）。
- webidl worker 腿（8 源 dedicatedworker ≈300+ 子测分母）。
- webidl 307F 四簇（A interface-objects 198F／C legacy-platform-object 44F／B DOMException 30F／D cross-realm 25F）。
- 沿承：custom-elements zz-k125-p1..3 探针未测量；existence 14F（k129，html 流）；`cargo test -p zero-engine --lib` E0308 ×4（part146 scratch，html 流）；solodata rc=101 观察项。

## 附：日志

`/tmp/k158-leg-tt.log`（全 TT 腿）＋latch 副本 `/tmp/k158-leg-tt-authoritative.log`（核验席冻结）；`/tmp/k158-leg-san.log`（writer san 腿）＋`/tmp/k158-leg-san-authoritative.log`（核验席 san 腿）；`/tmp/k158-page1b.log`/`/tmp/k158-page2.log`（solo）；`/tmp/k158-RECEIPT-TT-RECON.txt`（核验回执）。
