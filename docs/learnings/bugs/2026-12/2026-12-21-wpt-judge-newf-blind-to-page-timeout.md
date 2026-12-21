---
date: 2026-12-21
modules: wpt-runner
---

# WPT judge NEWF 门对页级 Timeout 回归盲区

## 问题描述

k493 刀（2026-12-21）在 custom-elements upgrading 域引入页级回归：
`custom-elements/parser/parser-uses-constructed-element.html` 在 armB（刀面 bin）
整页超时（0 判定行、harness `tests:0`），armA（HEAD）完跑 2 Pass。r4 轮 judge
NEWF=0、DF=7/6、pages parity 全过，仅 lines parity 差 1 行（22037 vs 22036）——
唯一失败信号就是这行差值，其余门全部绿灯。若 lines parity 未设或恰好对齐，
该回归将随 JUDGE-PASS 落库。

## 根因分析

- judge 的 NEWF 门只统计「Fail 判定行翻转」（A 臂 Fail、B 臂 Pass/新 Fail），
  页级 Timeout 产生的是**整页零判定行**：页死＝所有子测消失，既无 Fail 行可翻、
  也无 Pass 行可比，NEWF/GONEF 两个 multiset 门对此天然沉默。
- pages parity 门按页名集合计数，该页两臂都在页集合内（Timeout 行仍是一页），
  同样沉默。唯一显影点是 lines parity：B 臂该页少 2 行（2 判定行）而 A 臂 2 行，
  总行数差 1 的另一来源是页序/行数偶合，不能稳定指认到具体页。
- 整页超时的根因形态：栈门 element-top 分支把在途升级元素消费给 ctor 体内
  super 前嵌套直构（`new SameCtor()` 的 super 先到门），误置换 marker；外层
  super 撞 marker 抛未捕获 AlreadyConstructed（页无 allow_uncaught_exception）
  → harness 零注册 → 页级 Timeout。属于「升级/构造重入」类刀的高发形态：
  刀面域内有 parser/create 族构造页时，重入语义变化首先表现为整页死而非断言红。

## 解决方案

1. 刀面域含 parser/create/构造重入语料时，solo 门必须逐页覆盖，且判读不能只看
   NEW-F 行数——需加**P/T 计数门**（对比基线的 Pass/Timeout 计数，防止
   「零判定行＝零新 Fail」的假绿）。k493 postland solo（scripts/k493-postland-solo.sh）
   已按此形落地：11 页含 P/T 计数门。
2. lines parity 是页级回归的最后一道网，刀域 battery 必须保留该门；出现 ±1~2 行
   级差值时先查「某页整页死」再查断言翻转。
3. 新刀 solo 页清单要覆盖刀面的**所有构造来源脸**（parser token/clone/importNode/
   createElement/innerHTML/define-walk），k493 的 solo3 门曾因只覆盖
   upgrading-parser-created-element 而漏掉 parser/parser-uses-constructed-element
   （异脸异点：define 后元素走连接脸，define 前元素走 walk 脸）。

## 验证

- r4（bin e0097c37）judge：NEWF=0 但 lines 22037/22036 差 1 → JUDGE-FAIL，
  唯一来源即该页 Timeout（r4-parity-attribution NOTICE §2 逐页重聚合实证）。
- 修复（create-face no-push）后 r6 电池 JUDGE-PASS，B2 字节 722552
  （=r4 722422+130，parser 页完跑增量），postland 组合态 solo P/T 门全绿。
