---
date: 2026-12-05
modules: wpt-runner
---

# 电池批判读用 python Counter 多重集差取代 comm——collation 陷阱与 P-only 净差定位

## 问题描述

电池批腿对锚判读（F/T 零迁移断言＋ΔP 闭合）惯用 `LC_ALL=C awk | sort | comm -23/-13`。刀190 批判读中 dom 语料行上 `comm` 两度报 `file 1 is not in sorted order`（两侧同用 LC_ALL=C sort 仍顽抗），webidl 侧还出现「粗 comm 按 `状态+页路径` 键聚合后 P 计数差 1」的算术不闭合。

## 根因分析

- comm 要求两侧按**同一 collation**严格有序；`LC_ALL=C sort` 与 comm 的 strcoll 在含 `::`、非 ASCII 子测名、重复行的语料行上仍可能不一致，报错即判读中断。
- 行键若只取 `状态+页路径`（awk `$1" "$2`），同名页的多条子测行折叠成一个键——「P 只增不减但差 1」这类漂移无法定位到具体子测行。
- 全行多重集差还要分清三件事：F comm 双向空≠零迁移之外的结论（整页 Timeout 页在 F comm 里是盲的，须 T tally）；P-only diff 才能把 ΔP 拆到行级归因（他席跨刀增益 vs 本刀命名行）。

## 解决方案

批判读脚本统一改 python Counter：

```python
from collections import Counter
c = Counter()
for ln in open(log, encoding='utf-8', errors='replace'):
    if ln.startswith(('Pass ', 'Fail ', 'Timeout ')):
        c[ln.rstrip('\n')] += 1
removed = base - k   # 仅锚有（REM）
added   = k - base   # 仅刀有（ADD）
```

±计数精确、collation 免疫、天然支持 P-only/F-only/T-only 切分（刀190 判读实录：webidl P-only diff 双向净＝+1 他席面＋6 命名 P，零 P 丢失，算术闭合）。comm 可保留做粗筛，终判以 Counter 为准（k174 剥前缀判例的延伸）。
