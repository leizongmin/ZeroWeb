# 刀77 · document.getAnimations 枚举载体修复（s10k89）

日期：2026-11-28　分支：main　bin：`cargo 直构`（工作树，shim part06.js 单文件刀体）
基线：刀76 域（79ee1f166 提交域，event-dispatch 31P/1F／电池 867P/431F/8T／dom 57,763P/10F/6T）

## 刀形

`document.getAnimations()` 的 CSS 动画枚举段（part06.js）载体从 `__zw_query_all('*')` 选择器串视图换 `getElementsByTagName('*')` 元素 proxy 视图：

- 归因链（zz-k77-probe1/2 定谳，跑后已删）：addDiv（createElement→handle 身份）＋`style.animation` 设置后，`document.getAnimations()` 恒 0——P2 树可见（gETN('div') ≥2）／P3 handle-gCS 有值（animLeft）／P4 元素枚举正常（el=1）／P5-P7 doc 枚举 0（先物化槽、先 gCS barrier 都救不了）；probe2 P9 实证 `__zw_query_all('*')` 枚举产出尾部只有静态 markup（动态 div 不在），P10 显式 id 选择器 sel 通道 gCS 可用＝**枚举器与匹配器视图不同步**，doc 走档（query_all 串→sel 单身份）与槽位键/双身份路由断裂。
- 修复＝逐元素 proxy 双身份（`__zwSelector` 优先 `__zwHandle` 回落）传入 `_zwCssAnimationsForElement`，未物化动画现场 gCS 物化（覆盖「设样式后直接 doc.getAnimations」形态）；gETN 文档序＝css-animations-2 §animation-composite-order 跨元素序；wildcard 门（刀57 `_zwNonElNodeEntry` 域）经 nodeType!==1 过滤非元素 wrapper。

## 判读

- **Document-getAnimations.tentative 3P/15F→10P/8F＝+7P/−7F**（solo 双跑稳定）。
- 电池全语料 123 案 **880P/416F/7T** vs 刀76 域 867P/431F/8T：净 −15F/−1T＝Document-getAnimations −7（真回收）＋getComputedTiming 9→3／Element-getAnimations 7→5（上轮墙钟毒化伪象消退带，solo 干净形 42P/1F 恒）＋event-order 截断浮动态 −1；**零新增 F 零回归**；parsing 156／text-decoration-inset-auto 49／animationevent-interface 23／KeyframeEffect-getKeyframes 16／display-interpolation 15／canceling 9／effect 7 等簇全恒等。
- 刀76 收益保持：event-dispatch 31P/1F、event-order 1P/5F 恒等。

## 剩余 8F 归因（挂账刀78）

1. **free 转型 3F**（markup-vs-free 1＋free-vs-transitions 1＋free animations 1）：css-animations-2 §disassociation——`style.animation=''` 解除后 CSS 动画对象转 free、`play()` 重启仍应枚举；shim 槽产物未注册 WAAPI 面＝转型机制缺口（探针 P12 证纯 free 枚举正常、P15 证混合枚举正常＝缺的只是解除转型）。
2. **doc 走档 transitions 段缺失 1F**（Both css+transitions got 1）：`__zw_transitions` 哨兵通道（part04 元素路由 7501 域）未接 doc 走档；补齐成本＝每元素哨兵 gCS 问询。
3. **伪元素动画浮出 3F**（expected 4 got 0/2/2）：伪元素（::before/::after）动画不浮出＝刀72/76 在案挂账域。
4. **tree surgery 深序 1F**（across elements surgery 后序）：gETN 文档序对 DOM 移动后跨元素合并序的精化。

## 探针纪律插曲（跨执行体）

probe1/probe2 被在飞旧执行体（pid 234556，session 63cd9f6a，ppid 634，59min 在飞＝压缩前旧轮）按「探针跑后全删」惯例误清——`--json` 返回 `[]` rc=0 之谜＝**文件不存在**（非页死）；pgrep 谱系定谳后不再恢复（探针已尽使命）。教训＝探针页 `[]` 先 `ls` 文件再查 shim；并行轮误清自己的探针不构成阻塞。
