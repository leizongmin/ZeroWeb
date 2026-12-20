# 刀78 证据：CSS Animation free 转型 + doc 走档 transitions 段（2026-11-29 s10k90）

刀：`58832545c` fix(engine)（基于 `4059a6110`）。判据页 `css/css-animations/Document-getAnimations.tentative.html` **10P/8F → 14P/4F**（+4P/−4F，四个目标子测全绿）。

## 刀形

判据：css-animations-2 §disassociation（样式解除关联后 play() 重启转 free 动画仍入文档枚举）+ css-transitions-1（Document.getAnimations 返回 CSSTransition）+ §animation-composite-order（transitions 先于 CSS 动画、free 在 markup 绑定之后按启动序）。

实现分两处：

**part03.js（free 注册表 + 解除关联标记）**

1. `_zwCssFreeAnims` free 动画注册表（全局数组，启动序）。
2. 回写路径：`anyMatch` 保留环里未认领未取消槽标 `disassociated = true`（收缩型回摆保留槽带标记）；槽带 `disassociated` 且重被样式认领时从 free 注册表摘除并清标记（防同对象 CSS 段/free 段双计）。
3. `anim.play()` 孤儿注册门：槽不在数组（清空型键删除）或带 `disassociated`（收缩型保留）时 push 进 free 注册表；`indexOf` 保位使 cancel→play 重启不换序（「free animations」子测的「重启不变序」断言依赖）。

**part06.js（doc 走档补两段）**

4. doc `getAnimations()` 元素路由 transitions 段：gETN('*') 走档逐元素调 `_pe.getAnimations()` 抽 `transitionProperty !== undefined` 且非 idle 的对象（CSSTransition 工厂产物仅在元素路由存在），复用 part04 原 paths 零触碰；同元素内 transitions 先于 CSS 动画。
5. free 动画段：`_zwCssFreeAnims` 在 markup 绑定动画之后浮出，idle 过滤；目标连通性过滤（`_seenEls` 映射自走档收集）防 harness `addDiv` 清理离树目标跨用例污染。

## 自纠错链（solo 两轮设计缺陷回退）

- 初版 solo 6P/12F（基线 10P/8F）：缺陷一＝收缩型解除关联经回摆路径槽仍在数组，`indexOf(slot) === -1` 孤儿判永假 → 加 `disassociated` 标记消费于 play 注册门；缺陷二＝free 注册表只进不清，running 动画污染后续全部用例（+1 级联）→ doc 走档加 `_seenEls` 目标连通性过滤。终版 solo 14P/4F。

## 跨流碰头（规则 9）记录

刀152（css 流 `a577b08af`，CSSGroupingRule 域）part06 第 4 hunk 把刀77 的 gETN('*') 走档回退成 `query_all('*')`——恰为刀77 证伪的盲区形（对 createElement 动态元素盲；cssom 域电池面看不见此回归）。复归解决保留双方：刀152 其余 3 hunk + part181 钉测 + 刀77 gETN 走档 + 刀78 全部落立；唯一残缺陷（stale 注释仍写 query_all）订正后 amend 成 `58832545c`。已按规则 9 记碰头信号，不硬解一边。

## 验证链

**solo（终版二进制）**：判据页 14P/4F；残余 4F＝未实现域：树手术 1F（'across elements' 深度优先重排序，appendChild 后 div1/div4 识别失败）+ 伪元素域 3F（'pseudo element with replaced target' expected 4 got 0、sorting 两子测 expected 4/5 got 2——::before/::after/::marker 动画域未实现）。

**电池 A/B 门**（GITHUB_TOKEN 修限流后同法同步语料；首跑逐页 segment 分组差分）：

- A 臂（刀77 树 `6a933786e`）：880P/416F/7T；B 臂（刀78 树 `58832545c`）：883P/415F/8T。
- 首跑仅两页漂移：目标页 +4P/−4F 精确兑现；`Element-getAnimations.tentative.html` −1P/+3F/+1T（A 18/4/0 → B 17/7/1）。
- B 二进制 solo 三抽定谳（`ZW_TESTHARNESS_RAF_FRAME_DRIVEN=1`）：draw1 **18P/4F/T0 与 A 臂精确同形**；draw2/3 18P/6F/1T（25 行复跑变体：'finished' 子测名双计 + '@keyframes rule is added later' 浮现 + 页级 Timeout）＝刀77 已立档的投毒带复跑签名。同二进制可抽干净形 → 电池 B 臂该页 delta 为抽签方差，非刀78 回归。确定性核＝3× subtree:true F 三抽恒在。

**dom 腿名册恒等门**（`make testharness-dom`，test-guard 900s 窗）：57,083P/10F/6T——F 名册逐行恒等（events 5＋nodes 4〔Document-URL 1＋MutationObserver-document 2＋remove-and-adopt-thcrash 1〕＋traversal 1）、T 6 同页集；逐页 P 表 375 页对刀77 基线 **373 页恒等**，唯二差异＝Range-mutations-dataChange（707→463）＋replaceData（776→530）恰为 T 名册内两个 Timeout 截断页，−490 与总差精确闭合；刀76→刀77 间同页已漂 −117/−73（刀77 不触 Range 域）＝固有截断抽签方差铁证，非刀78 效应（刀体不触 Range mutations 路径）。

**限流修复注记**：`css/support` 同步三连败（GitHub API 匿名 60 req/h）；token 从 `~/.config/gh/hosts.yml` 顶层 `github.com` 键（旧格式，非 hosts 包装）提取，`GITHUB_TOKEN` 环境变量传入 make，同步 14 目录 missing=0。

## 边界与未解决

- free 动画不出现在元素路由 getAnimations()（§disassociation free 动画仅文档枚举面）——判据页 'CSS animations canceled and restarted' 走元素路由的 cancel→play 复用槽路径，未触 free 注册门，独立正确。
- 残余 4F 域：伪元素动画 3F、doc 树手术深度优先重排 1F（刀79 候选：cancel 引擎桥 B 簇 ≈14F 或伪元素域）。
- dom 面头数不变（css-animations 族增益不入 dom census 84,781；距 DC-3 校准线 ≥94,093 仍 9,312）。
