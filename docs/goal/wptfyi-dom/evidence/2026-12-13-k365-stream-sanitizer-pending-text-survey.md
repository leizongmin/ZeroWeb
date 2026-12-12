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
