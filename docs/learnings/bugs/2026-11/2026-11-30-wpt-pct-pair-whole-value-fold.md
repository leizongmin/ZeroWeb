---
date: 2026-11-30
modules: engine
---

# WPT composition % 对：整值折叠 by construction，勿拆组件、勿信巧合 Pass

## 问题

刀 k185（sizing composition % 通道）solo 探针 height-composition cssa at(1)
P2F=1：`underlying [10%] from add [100px] to add [20%] at (1) should be [30%]`
expected 75px、got 150px（组件折叠）→ 委派声明形后 got `30%`（逐字 echo）。
同一案在 b1（k184 基线）是 Pass——修根因反而翻红。

## 根因（三层叠加）

1. **composer 丢 % 号**：注册期预合成 `compose_animation_value` LP 臂把
   underlying 折入双端时混合形输出 `calc(100px + 10)` 裸数形——非合法
   <length-percentage>，下游 parse_lp_terms 拒收 → 通道 lerp 不可达 →
   离散钳；整值解析通道把裸数当 px 叠加（b1 got 110px 铁证）。
2. **b1 的 Pass 是两错相消**：mangled 端点使 tick 产空串（height 裸 % 字面
   不写值契约）→ canonicalize apply 恒等返 None → 静态回显 75px（auto
   content 折叠）恰好等于 expected 30%×250=75px。巧合恒等，非解析正确。
3. **echo 通道不解析**：canonicalize（apply+串化往返）在裸 ComputedStyle
   clone 上无布局语境，height % 值逐字透传；expected 侧却是 resolved px。

## 修法

- 共享路径根修：render_lp_terms 混合形 % 项补 % 号。
- width/height used 域 u=Some % 对走**整值折叠**：端点通道 lerp 出插值
  声明形（lerp_lp_declaration）→ fold_ep 整值布局折叠 → used px。
  expected 元素 = inline setProperty 同串 → 本引擎 gCS 同链解析——
  **同串恒同解析 by construction**，不依赖引擎 % 解析语义是否合规。
- min/max 计算值域走声明形通道 lerp（serialize_pct_pair_declaration），
  canonical 项序 % 先序（以 solo expected 显示串为准，勿按直觉 px 先序）。

## 第四、五层（gen5 电池 P2F=12 追出的两层）

4. **pair 收窄门挡道**：js_anim `pair_core` 的「纯 LP 对跳过收窄」（r72，
   前提＝tick+roundtrip 通道对纯 LP 对已正确）把 u=None 纯 LP % 对挡在
   pair 查询外 → gCS 落 override echo 通道（裸 clone 无布局语境，width
   used 域 % 形逐字透传 `calc(30% + 7px)`）。修法＝收窄域加 % 例外：
   % 涉入对出收窄交消费端整值折叠；纯 px 对 tick+apply 恒真保持收窄；
   min/max u=None % 对 serialize 门拒回落 echo＝既有恒等。**教训：领域
   收窄门的前提失效时（echo 通道被证伪），门本身成为回归面——收窄门要
   随通道能力重估，不能只随消费端扩域。**
5. **解析器嵌套 AST × 扁平提取器**：`calc(-25px + 25%)` 解析产成嵌套形
   `(0px - 25px) + 25%`，postprocess `extract_calc_percentage_and_offset`
   只匹配扁平二元 → px 偏移静默丢失（taffy percent-only 兜底，折叠
   `calc(-5px + 150%)` 得 300px ≠ 145px）。修法＝加/减线性树行走
   （px/pct 双累加；乘除/数学函数保守 None）。**教训：负项字面量在任何
   「模式匹配提取」通道都要单测（前导负号是解析器 AST 形的分叉点）；
   直接 rlib 探针打 parse_calc 的 Debug 是最快定谳手段。**

## 避免方式

- 基线 Pass 先验尸再保留：确认其 served 值来自哪条通道、是否两错相消
  （本例静态回显值 ≡ expected 纯属页锚数字巧合；width [10px→100%] 块
  裸数当 px ≡ %×100px 基是同族第二处）。修根因后它翻红不是回归，
  是巧合偿还——但账面是 P2F，须同刀给出真通道承值。
- 动画值消费端选择通道时问一句：expected 侧这个串过了哪条管线？
  与其模拟管线，不如让 actual 串过**同一条**管线（整值解析）。
- 组件分别折叠（fold 端点再 lerp px）只在「解析对端点形线性」时等价于
  整值解析；% 基内容折叠（auto 基）或 u 组件化双计任一在场即破。
- diff 基线账本先核代际：对账基线必须是 HEAD 真基线（k184 终面 b3），
  旧臂（b1/pre-k184）会把上一刀的增益误读成本刀 F2P。
