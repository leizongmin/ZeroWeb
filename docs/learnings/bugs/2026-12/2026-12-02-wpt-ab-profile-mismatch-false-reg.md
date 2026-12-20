---
date: 2026-12-02
modules: testing
---

# WPT A/B 双腿必须同构建 profile——release 对照配 debug 实验臂产生整页 Timeout 伪 REG

## 问题描述

刀119 验收电池（debug 构建 bin）对 k118 release 基线判读时，`shadow-dom/slotchange-event.html` 出现可复现「整页 Timeout＋前 16 子测 Pass」：双 bin solo A/B 稳定 3/3 抽红、挂点固定在第 17 子测（第一个 fire 类 async_test）。页内零 customElements 使用，刀面 ns 门按短路分析不应触达——表面上是刀119 引入的真 REG。逐臂 bisect 13 臂（刀119 shim、HEAD 树、多个历史提交树、touch 强制重编排 rlib 混链）全部复现红，REG「不在任何可 checkout 的源码域」。

## 根因分析

对照 bin（k118，绿）是 **release 构建**（132 MB、无 `.debug_info`），全部实验臂（红）是 **debug 构建**（986 MB、含 `.debug_info`）。debug V8 执行 JS 慢 ~50×：插桩实测页内每层 `setTimeout(1ms)` 实耗 ~20-30 ms，async fire 链活着但跑不完——runner 页预算在第一个 async_test 中途截断，产生「已完成子测 Pass＋整页 Timeout」终态（`pending:16, phase:3` 截断形，非 `pending:0` wobble 形）。「逐臂全红」恰恰因为 13 个臂**全部**是 debug 构建——只换了源码域、没换 profile，把 profile 常量当成了源码变量。内嵌 shim 字节提取（首尾锚切取 11 MB shim 三方 md5 恒等）证明绿红两 bin shim 零差后，bin 体积 7.4× 差才指向 profile。

## 解决方案

- A/B 判读铁律：**对照 bin 与实验 bin 必须同 profile**（同为 release 或同为 debug）。发射前校验实验 bin 与对照 bin 的构建 profile 一致（`readelf -S | grep debug_info`＋体积量级）。
- 「重建 bin 全红、冻结 bin 全绿」且差异与源码域无关时，先比 bin 元数据（体积、debug 段、构建命令的 `--release`），再怀疑未提交 WIP。
- debug bin 电池数含速度混杂，不作 REG/F2P 验收口径；终验收以 release bin 复跑（本例 release k119 复跑后 REG=0、F2P=2 全兑现）。
- 整页 Timeout 伪象判别签名：挂点＝第一个长 async 链子测、`pending` 计数非零且稳定、solo 与电池同红跨窗稳定（区别于争抢伪影与 wobble）。
