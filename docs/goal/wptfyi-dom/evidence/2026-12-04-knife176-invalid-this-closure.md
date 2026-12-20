# 刀176 invalid-this-value 品牌检查收账（2026-12-04，V6 席尾链）

## 目标与刀形

k175 挂账「invalid-this-value-cross-realm 3F 同族另列」收编：真平台对象身份注册表
（`__zwK176Reg` 登记 / `__zwK176Has` 查询）＋ Node 链收窄（k174 窗形门收窄为仅窗形
throw，其余接收者回落既有 k90 品牌门），常驻钉 part222 `test_invalid_this_k176_pins`
（12 断言面）。

刀体谱系（rebase 后推远端 `7ebea1d18`，pre-rebase 判读域 `9c619f1bc`；WIP 链
`c04d9c43a`←`a8a9076e0`、`63a5c7d1a`←`8fa988f8f`）：

1. **part03.js ~12770 qSA funnel s173 修正**（V6 席）：k165 包装入参改传已规范强制
   的 `s173`（同函数 ~12717 `var s173 = String(sel);`）——原裸 `sel` 进 wrapper 后被
   `String(sel == null ? '' : sel)` 空串合并把 spec 强制形（qSA(null)→选择器 `"null"`）
   改写成空 selector 恒 0 命中。
2. **part05.js**（写者席 W2 遗产）：帧子文档 documentElement 登记（R207 字面量＋
   R177 合成两路径）＋ canvas cloneNode 重建件登记。
3. **part06.js**（W2）：canvas createElement 特殊工厂产品登记。
4. **query.rs `parse_simple_selector_ctx`**（W2）：`[a="v" i]` 引号值带尾旗标形改
   **先旗标后引号**（`strip_attr_case_flag` 先行再剥引号）——旧序先剥引号致 k165 CI
   旗标丢失、值残留字面引号恒 miss。

## 执行体谱系与接管

429 限流连环死亡：R5（`553b274c`，18:18）→ 写者孪生 2353146（18:20:35，全部遗产在树）
→ 核验席 VER 2353636（~19:01）。V6 席按 VER-takeover 遗产盘点接管尾链（席位图终版
/tmp/k176-V6-NOTICE.md；尾链回执 /tmp/k176-W2-UNFREEZE.md；三腿 flock
/tmp/k176-verify-legs.lock 先锁先跑）。

## 回归排查链（k176 WIP 电池 135F → 定谳三处潜伏缺口）

修复前 k176 dom 电池腿：**59,977P/135F/3T**（/tmp/k176-leg-dom2.log）。F 分解算术
闭合：**qSA 56＋matches 38＋webkitMatches 38＋cloneNode 1＋锚预存 2＝135**。

qSA 页四臂 bisect（/tmp/k176-solo-arm{B,C,D,E}*.log）：

| 臂 | 状态 | 结果 |
|---|---|---|
| armB | WIP 全量 | 1920P/56F |
| armC | 复跑对照 | 1920P/56F |
| armD | k175 回退 | 1976P/0F |
| armE | k176 去 k165 CI 重写 | 1976P/0F |

→ selector-miss 族因＝k165 CI 重写（query.rs 旗标路径）潜伏面，k176 帧子文档
contentType 真值化后首次进入。修复（先旗标后引号）后 solo qSA 首跑仍残 8F
（1967P/8F）→ 第二根因＝qSA funnel 裸 sel 空串合并（上 1）→ 修后 solo2
**1975P/0F**。canvas/cloneNode 族（Illegal invocation）由 part05/06 双点登记回收
（cloneNode solo 135P/0F 实证 createElement(canvas) Pass）。

## 验证账（bin `e6a44ccf352bc91781391df79ca8fbc0`，launcher BIN-BEFORE=AFTER 断言）

- **engine-lib 4579P/5F**：红集恒等（r138/t54/r41/r2979/wc_m1 基线五红）；测试名全集
  ADDED=6（`test_invalid_this_k176_pins`＋css 流 k268 `k268_consult_inset_used_tests`
  5）REMOVED=0；零探针污染（grep 撞名 7 命中全是 dom_bindings 既有
  `tests_ab_compare` 模块）。
- **webidl 389P/53F/0T**：F 集对修复前腿（389P/53F/0T，/tmp/k176-leg-webidl2.log）
  ADDED=0/REMOVED=0 逐字节恒等；对 k175 锚（386P/56F）＝+3P/−3F＝本刀翻面收益
  （W2 阶段已达成，尾链验证保持）。
- **dom 电池 60,150P/2F/3T**：F 集对 k175 锚（60,047P/2F/4T，/tmp/k175-leg-dom2.log）
  comm 双向空（2 预存红 keypress-dispatch-crash＋Document @@unscopables 零迁移）；
  ΔP+103 精确闭合＝Range-mutations-dataChange +96＋replaceData +7（pp 逐页 diff 仅
  此两页非零，余 345 页逐页零漂移）；T 3 vs 锚 4＝interface-objects 整页 Timeout
  wobble 缺席（基线 ~13% 在案，solo 必不复现）。
- **solo 四页**：Node-cloneNode 135P/0F、Element-matches 669P/0F、
  Element-webkitMatchesSelector 669P/0F（三页早期 bin `f9ca93e9`＝part03 s173 修复
  前——该修复仅涉 qSA funnel 路径，终态电池 e6a44ccf 全绿覆盖三页）；
  ParentNode-querySelector-All 1975P/0F（solo2，19:18 时序窗介于 cloneNode 19:14 与
  dom 腿 19:20 BIN 断言之间，无 intervening build）。
- `cargo fmt --all -- --check` RC=0（rebase 后复跑仍 RC=0）。
- 门禁：lei-pre-commit-guard 委派扫描 PASS（4 文件 29 新增行，0 安全发现 0 文件提醒）。

## 收编口径

- 修复前 k176 WIP 135F → 2F 锚预存＝**133F 回收**；englib WIP 中途 4555P/30F
  （`a8a9076e0` 提交题在案）→ 4579P/5F 红集恒等。
- census 口径：dom 对锚 F 集恒等净零（ΔP 全为 Range 截断带已知噪声）；webidl
  56→53F 为本刀真实收益。
- 组合态注记：rebase 并入远端 16 提交（k168 popover 等），三腿判读锚定 pre-rebase
  bin `e6a44ccf`；组合态 F 集含 k166/k167/k168 域增益，按域白名单归因不属本刀。

## 挂账

- invalid-this-value 同族残余：document.all ×3＝[[IsHTMLDDA]] 引擎级 DDA 刀
  （k174 起在案）。
- bin md5 账：终验 `e6a44ccf`（三腿＋solo2）；早期 solo `f9ca93e9`（三页，见上）；
  WIP 中途臂 `a8a9076e0` 期 4555P/30F 对应 bin 未留 md5（bisect 臂 armB/armC 形态
  证据已足）。
