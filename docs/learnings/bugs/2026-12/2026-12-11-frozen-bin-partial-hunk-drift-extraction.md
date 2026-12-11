---
date: 2026-12-11
modules: zero-engine, wpt-runner
---

# 冻结 bin 漏补 hunk：include_str! 内嵌字节提取 diff 捕获法

## 问题描述

k349 刀（js_dom_shim 四文件）多席协作：首建冻结 bin 在 16:27:51，兄弟席 16:36:39 又往 part06 补了第三个 hunk（WC-M1 adopt 印记臂）。solo 判读绑定的 bin 不含提交字节——若直接按首腿判读提交，会有一个未经验证的行为改动混入版本库。常规防线上此缺口完全隐形：git status 干净（改动都在工作树）、bin md5 有记载、探针也绿（探针页恰不覆盖该 hunk 的断言面）。

## 根因分析

判读字节绑定纪律通常只核对「bin md5 ↔ 发射记录」，不核对「bin 内嵌源码 ↔ 当前工作树」。shim 经 `include_str!` 逐文件拼接（`generate_js_dom_shim`，OnceLock push_str），编译期把每个 part 的字节原样嵌进二进制——bin 本身就是一棵源码快照，只是没人去读。发射后补刀（多席协作、限流断点续轮）时，「源码冻结」被假设成立而实际不成立。

## 解决方案

用相邻文件作锚，从冻结 bin 提取内嵌区段与工作树做字节比对：

1. 取 `part(N-1)` 尾部 300 字节、`part(N+1)` 头部 300 字节作锚，在 bin 里 `find` 两锚位置；
2. 两锚之间的字节窗即 bin 内嵌的 part(N)（窗尾可能连着其他内嵌串，如 js_dom_bridge 追加的 justify 簇——用「当前文件是提取窗的**字节前缀**」判定恒等，不要要求整窗相等）；
3. 不恒等即漏面：按纪律重建冻结 bin、重跑判读腿，判读只绑定含提交字节的 bin。

k349 实证：提取窗 diff 精确显示 bin 缺 hunk-3（两处注释行＋一处 `_k349Doc || globalThis.document` 改写），重建重跑后 hunk-3 反而是净增益（importNode 两子测 Fail→Pass）。配套判读纪律：跨 bin 残差要用**同语境 A/B 臂**裁决——同 bin 空闲/负载摆幅（±140P）大于跨 bin 残差（−38/−57P）时，位移归墙钟截断噪声不归字节。

## 避免方式

- 发射前 `git status --porcelain` 快照＋全刀面文件 mtime 与 bin 构建时刻比对，任何 mtime 晚于构建的刀面文件即触发提取 diff 复核；
- 多席协作刀面：NOTICE 里约定「补刀必须改冻结 bin 或追加等待窗」，禁止「bin 不动、树继续改」的中间态过夜。
