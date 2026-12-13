# k365 候选勘形：domparsing 流式解析家族（stream sanitizer＋pending-text）

**2026-12-13 04:30 · 勘形轮（k363 在飞期并行席静态勘形，树零码改动，零构建零腿跑）**。
F 构成取自 `dp-NEW3.log`（chain3 终局电池，兄弟席终迭代字节，04:06-04:09）。

## 1. 家族地图（dp 腿 336F 中的 86F）

| 页 | F | 机制族 |
|---|---|---|
| `domparsing/stream-html-pending-text.html` | 25 | flush-pending-text 合并缺失（单一机制） |
| `domparsing/stream-html-sanitizer.html` | 38 | 36＝sanitizer×template 三族＋2 adoption-agency |
| `domparsing/stream-sanitizer-img-ctor.html` | 3 | control check（stream*Unsafe img ctor） |
| `domparsing/stream-html-custom-element-sanitizer.html` | 20 | **scoped registry×sanitizer×CE ctor＝k363 域重叠，落库后归因再勘** |

## 2. 机制证据

**pending-text 25F（已坐实）**：`part15-positional.js`（2166 行）grep
`replaceData|pendingText|pending_text|flushPending` **零命中**＝流式 flush 路径逐块新建
Text 节点，未实现 spec「append a character→flush pending text 合并进尾随 Text 节点经
`replaceData`」（https://html.spec.whatwg.org/multipage/parsing.html#flush-pending-text）。
判据全族经 MutationObserver `characterData` 记录观测（coalescing 可观测性）。变体含
RCDATA/raw-text 端点：textarea（raw value 经 replace data 同步）×2、style（children
changed 步触发样式表重估）×1、template.content 内流式 ×1、ShadowRoot 接收器 ×6、
Text 接收器（streamAfterHTML 直补接收节点）×4、abort 保留已 flush 文本 ×1、
Unsafe/runScripts 中断恢复 ×3。

**sanitizer 36F（三族）**：12 方法 × 3 断言，全部「流式期 sanitizer×template」：
①`sanitize template contents`——配置（`elements` allowlist＋属性过滤）须下探
`template.content` 内元素（`<span allowed=a forbidden=b>` 过属性保元素）；
②`escaping template`——`replaceWithChildrenElements: ["template"]` 对 template 的
取子即弃语义（light tree 无子→内容 drop 非 hoist，注释内嵌该推理）；
③`replaced template inside a table`——table 上下文 template 替换后内容 drop＋
`assert_html_equals` 序列化恒等（tbody/tr 归一）。另 2F＝AAA 不插入有 document
element 的 document。sanitizer 实现域＝`part13-sanitizer.js`（独立 part）。

## 3. 实现域与 WIP 稳定性地图

streamHTML 家族横跨：`part15-positional.js`（流式管线＋template 路由，:70 方法表／
:245 容器判定）＋`part13-sanitizer.js`（sanitizer）＋part04/05/06 钩子
（:15283 prop 门等）。**part04/05/06 在 k363 WIP 在飞清单**＝字节漂移中，线级根因
与刀面草案待 k363 落库后做；part15-positional/part13 稳定，本轮证据已采。

## 3.5 订正（04:35 失败消息级勘形）：pending-text 25F 非单机制

dp-NEW3 失败消息逐条取证后推翻 §2 首段「单机制坐实」读法（grep 零命中误导——
`procOpS` :1649 已有 `'T'+ap` 增量臂经 `appendData`，注释「C3 合并自然形」；DOM 语义
appendData≡replaceData(length,0,data)，观测面恒等）。25F 实为四族：
A 跨 chunk 合并未达（13 条：节点数 2-vs-1／3-vs-2／0-vs-1＝逐 write 新建 Text，
`ap` 形 op 未达 materialization 或 fid 链断）；B mock data 投影 null（firstChild.data
＝null）；C ShadowRoot 接收器零物化（6 条 1-vs-0）；D script 阻塞边界 flush 时序
（3-4 条：阻塞前未 flush／trailing 过早解析／resume 合并）。且 `procOpS/pendStash/
liveMap` 即 k36x op-materialization 域＝**与 k363 落库面重叠，k363 落库后须重勘归因**
（部分断言或随其重写翻面）。刀面草案顺延，k365 排序让位 k366（sanitizer×template
36F＝part13/part15 稳定面，勘形不受影响）。

## 4. 刀形预估与排队

k365 主刀＝pending-text 25F（part15-positional flush 合并臂，单机制预期高翻面率）；
k366 候选＝sanitizer×template 36F（part13×part15 联合面）＋img-ctor 3F 顺带；
custom-element-sanitizer 20F 归因后另定（可能部分随 k363 落库翻面）。排序在 k364
（runner 域，已排队）之后。预期收益 dp 腿 +66P 上限。

## 5. custom-element-sanitizer 20F 勘形（k365 电池等待期补，2026-12-13）

k363 落库后重勘（k365 BASE bin `b3de2260` dp 腿 20F 现势确认）。页面
`domparsing/stream-html-custom-element-sanitizer.html`（319 行）：CE ctor 旗标
控制检查族——sanitizer 弃除元素时 constructor/connectedCallback 不得运行。
主 registry 变体**全 PASS**；20F 全部 scoped registry。

**A 族 18F＝attachShadow NotSupportedError**（"Shadow root cannot be created on a
host which already hosts a shadow tree"）。执行序：首方法（appendHTML）scoped 双
变体 PASS，**其后所有方法**（prependHTML/×Unsafe×3/stream×6）scoped attachShadow
全恒抛。即第 3 个及以后的 scoped attachShadow 必撞已登记根。容器来自
`getElementById`，cleanup 用 `document.createElement` 换新同 id 容器。候选根因三形
（solo 探针定谳前不定读）：①plain 元素 `_elKey(null,null)`＝null 全局槽
（part03.js:21581 `return handle ? '@'+handle : sel`——part03:21584 注释已记载
同族 CE conn key 碰撞）；②getElementById wrapper sel-only key 同 id 撞
（`_shadowRoots[sel]` 跨换容器存活）；③handle 回收撞旧登记。判定面三处：
part05.js:5308 工厂域 `__zwDeclarativeSR` 检查、part05.js:10515 `_attachShadow`
`_shadowRoots[key]` 命令式恒抛臂、声明式重挂臂。同 id 撞形态与「首方法双 PASS、
其后全 FAIL」执行序自洽性待探针核（appendHTML scoped #2 PASS 与 sel-only 撞形
矛盾，null 槽形亦然——需实测 `_shadowRoots` 键值）。

**B 族 2F＝plain 世界 setHTMLUnsafe 丢 options**（静态根因钉死）。仅 setHTMLUnsafe
失（同族 setHTML/async/sync 全 PASS）；目标＝createHTMLDocument 产物 MEl 经 R125
继承按 tag 接口原型解析——`HTMLElement.prototype.setHTMLUnsafe`
（part14-trusted-sinks.js:1601，刀㉒ dc2-s10k22 TT 面产物）签名 `function (html)`
**丢弃 options** 落 `this.innerHTML = sv`（raw 解析无消毒）。XML/SVG 文档根不继承
HTMLElement.prototype → 落 part18 k123 stub（:905 刀k280 臂，options 透传✓）——
两臂分派歧义＝HTML plain 世界唯 prototype 臂可达。修复形状镜像 part04 trap 臂
（:2230 ProcessParserOptions→CspDirty→单咽喉 `__zwSanSetHtml(null,null,this,sv,
options,false)`；TT 门保留，bypass 旗仅 innerHTML 回落臂置位）。同页 setHTML 变体
solo 回归共盯。

k366 刀形待 solo 探针定谳后立蓝图；A 族若为 key 槽形修（对象身份盖章），预期
18F 高翻面率＋顺带排查其他 plain 元素 `_elKey` 消费面。
