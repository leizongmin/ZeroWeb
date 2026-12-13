# 刀k368 电池判读（2026-12-13）

- 刀体：`e078ab04c`（part03 documentElement getter＋`_detDocElement`/body getter 双回落收窄 +19/−2）；BASE＝`e078ab04c^`（`d781f5d64`）。
- 发射门：树净（两刀均落库后发射）；gate 2 核刀面恰 part03.js；探针页 sweep（zz-k368-×13 移 /tmp/k368-work/probes-hold/，发射前核 0 残留）。
- 电池：BASE/NEW 双臂×5 腿（dp/tt/san/wc/dom），腿帽 1800/1800/1800/2400/3600s，11:47:17–13:10:53（83min），pid 2340453，全部 LEG-END exit=2（有 F 正常退出码，k366b 同形）。
- bin 域闭合：BASE 臂五腿 `fff4028f` 恒定；NEW 臂五腿 `bedd7975` 恒定；盘上终 bin `bedd7975` 内嵌刀字节直证（`_k368Ln` ×3、`刀k368` ×2 grep -a）。

## 判读（judge-k368.py，judge-k368.txt rc=0）

| 腿 | BASE | NEW | Δ | 判定 |
|----|------|-----|---|------|
| dp | 3157P/261F/7T | 3159P/259F/7T | +2P/−2F | **主判 CLEAN**：F2P×2 与 dP+×2 恰落 stream-html-sanitizer.html 两案 AAA 行（`element.streamHTML{,Unsafe}: the adoption agency algorithm…`），零 newF/newT/零他页漂移 |
| tt | 2963P/19F/16T | 2963P/19F/16T | 0 | 保险恒等（与 k366b 计数同形） |
| san | 1641P/413F/7T | 1641P/413F/7T | 0 | 保险恒等（同形） |
| wc | 22009P/277F/10T | 22009P/277F/10T | 0 | 保险恒等 |
| dom | 60310P/130F/7T | 60481P/130F/6T | +171P/0F/−1T | 零 F 漂移；+171P 全落 Range-mutations 双页（101+70）已知截断抖动族；−1T＝interface-objects.html x1 wholesale Timeout（在案 wobble 族，BASE 侧抽签） |

- 探针 tripwire：zz-k368-* 零出现（sweep 生效）；zz-k367-* 双臂恒等（恒 F 探针剔除记账）。
- 结论：**k368 判读通过——domparsing 面 +2P 持久计分（两案 AAA 行为语料常驻稳定测试，非抖动族），全腿零附带损伤**。BASE 主判锚与 k366b landed dp 日志 san 页 2F 行逐字一致（byte-true BASE 域复核）。
- 挂账：docEl mock attributes 缺槽（testharness format_value ELEMENT_NODE 分支读 `.attributes.length` 崩溃，assert 失败路径才触达＝format_value 掩蔽面，harness-face 审计项）；k367（pending-text 25F）在飞另席。
