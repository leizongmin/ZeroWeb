---
date: 2026-11-30
modules: zero-engine
---

# composition-add 组合代数必须按 interpolate-size:allow-keywords 分域——两代 WPT 页族同形臂反期语义

## 问题

k183 刀给 sizing 属性（width/height 六长手）实现 composition-add 关键字类型代数（underlying ⊕ 关键字端点 → calc-size 合成形），css-values calc-size composition 页 +35P 全绿，但全谱电池在 css-sizing 的 width/height-composition 页爆出 27 个 P2F：此前 Pass 的 `underlying [100px] from add [100px] to add [auto]` 型臂翻红，got 变成连续 lerp 中间值（如 `expected 200px got 207.5px`、`expected 75px got 187.5px/175px/162.5px`，值形恰为 lerp(200,175,t)）。

## 根因

同一形状的臂在两个页族里期望相反，判别器是 `interpolate-size: allow-keywords`：

- css-values calc-size/animation 页**全带** `:root{interpolate-size:allow-keywords}`（15/15 页）：auto/尺寸关键字按 css-values-5 语义可插值，`auto ⊕ 100px` 合成受理（calc-size(auto, size + 100px)），Length 同型连续。
- css-sizing animation 页**全无**（0/15 页）：合成类型检查失败 → underlying 忽略 → 端点保裸关键字，与 plain 端点异型 → 离散翻转。

组合代数若不读这个设置，就会把旧代页的「合成失败回退离散」错做成「合成受理连续 lerp」。solo 值序列（at 0/0.5/1/1.5 → 200/187.5/175/162.5）对 lerp(200,175) 线性拟合完全吻合，是定谳的关键证据——裸靠断言名猜不出机制。

## 解决

组合改写入口把 `allow_kw`（`style.interpolate_size == AllowKeywords`）传进每条规则：allow 开 → calc-size 合成形（原设计）；allow 关 → rule3 退化为端点原样（端点对回纯 LP，域门 false，回落 cssa tick 裸 lerp）、rule4 退化为裸关键字（异型离散钳）。fold 层契约相应是 None（裸 kw 对无 allow 出域，值证据由 tick 通道承载）。

## 避免方式

- 给动画/合成类语义落实现前，先普查语料页的**能力开关设置**（interpolate-size、animation-composition 等新代属性常被旧代页缺省），同形臂分属不同代际页族时必须分域门，不要假设全语料同语义。
- 判腿值形先做线性拟合（两点定斜率）：got 序列对某 lerp(a,b) 拟合吻合＝连续通道在跑，期望端点值＝离散通道在跑，一测即分。
- 新语义刀的电池必须双臂全谱跑完再收账；首跑 P2F 往往是刀自己的越域（本次 27 P2F 全部消失于分域门），别急着归因 flake。
