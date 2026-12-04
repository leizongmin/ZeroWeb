---
date: 2026-12-04
modules: zero-engine
---

# shim 孤立 proxy 结构路径选择器过期——树变异后同路径解析到占位元素致串线

> 刀173 勘误重写：本文初版（d83f63ec1）把机制记成「宿主句柄表槽复用」，
> 刀173 静态考古＋动态 census 证伪，真机制是 sel 键的结构路径过期。观测
> 记录与诊断法仍然有效，机制与防御方向以下述为准。

## 问题描述

刀171（wptfyi-html popover focus 还原）让 WPT `popover-focus.html` 的
focus test 首次存活到「Remove from the document」块（`popover.remove()` +
`document.body.appendChild(popover)`）后，同页后续测试出现跨元素属性串线：
`popover.id = 'popover-id'` 写到另一个 div 上；`document.querySelectorAll
('body > [popover]')` 计数从 10 递减到 7（元素丢失 `popover` 属性）；闭包
proxy 的 `data-test` 读回别的 div 的值；QSA 列表中身份命中位翻转
（@N↔NONE）。位移恒为 **+2**：div14 闭包读 div23、div19 闭包读 div25。

## 根因分析

**句柄复用说证伪**（刀173 静态三证据）：宿主 `__zw_create_element` 经
`HANDLE_COUNTER.fetch_add` 铸 `__n{n}` 单调句柄，永不复用
（callbacks.rs）；`RemoveHandle` apply 只摘树节点、不从句柄表删条目；
parser 产物元素根本不带 handle——census 探针 `__zwHandle` 读回 null。

**真机制＝结构路径选择器过期**（census v3 实证）：

1. 无 id 的页面元素 proxy 身份键是**全 nth-child 结构路径**——
   `html:nth-child(1) > body:nth-child(2) > div:nth-child(1)`（有 id
   元素经 R3254 近 id 祖先截断得 `#p0` 浅选择器，稳定不串线——**id 锚
   即免疫**）；
2. 属性写派发按 `__zw_set_attr(sel, ...)` 走 host `find_by_selector`
   按当前树态解析（part03）；
3. 树变异（remove/reappend＋dialog/button 插入）后同一路径解析到
   **现占位者**——census 跨 turn 探针：变异前捕获的 proxy 写属性
   `landed=p2`、读 `data-test` 回 `p2`（p0 原位现占者）；
4. 同 turn 内写读**不串线**（DomMutation 批次按 turn 落 host 树，快照
   未及更新时路径碰巧仍指原元素）——串线只在跨 turn 后显形；
5. ＋2 位移＝dialog＋button 插入使 nth-child 位置偏移的算术，与初版
   假想的「句柄复用序两槽」同形——静态推演不可分辨，动态 census 才能
   定谳。

三个叠加条件缺一不可：

1. 页面对 remove 前的元素持有闭包引用（WPT 测试闭包 `popover` 变量）；
2. 元素无 id 锚（结构路径键）；
3. 变异后跨 turn 经旧 proxy 读写。

刀170 及以前该路径从未在同页走通——focus test 在更早的 ESC 断言就失败
退出——所以 bug 存在多年未暴露。**修复（还原类）让页面走得更深，是暴露
既有缺陷的典型形态**：A/B 的 P→F 不一定是新逻辑回归。

## 解决方案

刀173 仍以诊断法定谳归因（机制修正后防御另行开刀）：

- **census 探针法**（zz 取证页，用后即删）：蓄意失败 assert 携观测值进
  JSON（`assert_equals(x, sentinel, 'observed=' + x)`）；探针集＝proxy
  的 `__zwSelector`/`__zwHandle` 双查＋变异后跨 turn（setTimeout 过
  turn 边界）写落点＋读回对账。注意 QSA 对动态 createElement 产物
  不解析（host 选择器引擎只认 parser 树）——复制语料页用 parser 标记。
- **HEAD 二进制对照**：stash 改动→重建 runner→跑同一诊断页→unstash。
  HEAD 零串线（nList 恒 10、dataTest 全对）即证明「WIP 揭盖既有 bug」
  而非「WIP 引入」——勿靠静态推演断案。
- **防御方向（刀172 候选，另行勘界）**：QSA 结果铸 handle 绑定（动态
  元素也落句柄表，写读走句柄不再解析路径）；或变异时对受影响路径
  re-stamp（proxy 键随树变异刷新）。位移量会随树形态漂移，勿以固定
  ＋2 写死断言；句柄生命周期与本题无关，勿再沿「句柄复用」方向排查。
