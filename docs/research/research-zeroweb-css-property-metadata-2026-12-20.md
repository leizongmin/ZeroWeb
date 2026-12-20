# ZeroWeb CSS 属性单源：统一分派合同，保留现有槽位

**日期：2026-12-20（Asia/Shanghai）**\
**范围：PropertyDescriptor、宏生成、强类型属性 ID、既有槽位适配，以及继承／初值／WAAPI／性能完整性门禁。**\
**代码基线：`7ca66e4434d554fd2e25b61bcb7b8798ca62bd62`（读取时的 main）。**\
**发布前复核：`d0d4ba08f4d9ae1e8b688b8d4b21441937ac344c`；新增的 XHR IDL 与 selectedcontent 两项提交未改本文依赖的属性实现及 WAAPI 区段，源码引用继续固定到研究基线。**\
**修复基点：k38353 `1e243eaec650779c529d687666838e874c1bc7d8`。**\
**交付状态：研究方案已整理入库，产品设计尚未实施。本次只更新研究文档与导航，没有修改产品源码，也没有构建或执行 ZeroWeb、WPT、性能基准。**

## 并行实施入口

本文供 CSS 属性接线与 WAAPI 工作的并行 agent 参考，**预研完成不等于产品实现完成**。先读第 2–4 节的当前集合、调用链和适用条件，再按第 7 节建立独立用例，依第 9 节 M0–M4 分阶段推进。首个结构变更限定为 16 项单源声明、强类型 ID 和旧槽位适配；k38353 已完成修复继续保留。

相关入口：[CSS 任务](../goal/wptfyi-css.md)、[CSS 控制面](../goal/wptfyi-css/master.md)、[文档索引](../README.md)。后续接手应先比较自己的 main 与本文基线；不得把七项静态分派差集、草案属性表差异或测试定义直接记为实测失败数。

## 来源与置信度

| 标记 | 含义 | 本报告使用范围 |
|---|---|---|
| 一手事实 | 固定提交的源码、测试定义、官方规范 | 实际分派、槽位表示、调用前置条件、规范属性表 |
| 历史验收记录 | 提交说明或既有账本记录的测试结果 | k38353 的 +140、P2F=0；并非本次复测 |
| 静态风险 | 源码可达路径与预期合同不一致，但未运行真实页面 | 七项显式继承分派、WAAPI unset／换帧／动态依赖 |
| 作者设计 | 建议的数据模型、阶段、探针和验收规则 | 不代表已经实现或取得性能收益 |

## 执行摘要

**推荐采用“声明式宏定义属性 → 生成强类型 ID、静态 Descriptor 和分派 → 适配现有槽位”的组合。第一批范围限定为当前 16 项 keyword_extras 属性。**

当前问题有三个层次，不能仅靠把名单合并解决：

1. **分派完整性。** 通用属性集合 16 项、显式复制分支 9 项、当前默认继承名单 8 项。三个集合表达不同语义；`zoom` 不默认继承但必须允许显式 `inherit`，k38353 已正确区分它们。[S01][S02][S03]
2. **状态操作合同。** `inherit_into` 只在父槽有值时写入。普通样式的实际重算从新 default 开始，因此不能直接认定现有 no-op 产生陈旧值。新的通用“赋父计算值”接口应能够覆盖非空目标，同时保留空槽零写入的快速路径。[S04][S05]
3. **规范与跨入口语义。** 当前元数据存在独立规范差异；WAAPI 创建、换帧及普通 CSS 也并非同一条路径。生成同一张表并不自动补齐父上下文、动态依赖和 CSSOM 读出。[S06][S07][S08][N01][N02][N03]

k38353 的六属性拷贝及 zoom 非默认继承修正已在基线中，三个相关文件的 Git blob 与该提交相同。本报告不将这些修复重新列为待办。提交说明报告 268 页对照净增 140、case 级 P2F=0；本次仅核对记录与代码，不重复声称实测。[S01]

建议依次推进：**固定独立合同与现状 → 16 项单源等价迁移 → 显式赋值／初值合同补齐 → WAAPI 上下文统一 → 有证据后再改存储。** 规范差异每项单独修正、单独验收，不与结构迁移混成一个难以归因的改动。

> **来源说明：**上述代码状态为一手事实；+140 为历史验收记录；后续路径、顺序和架构为作者设计。所有新增失败数、性能收益均未测量。

## 1. 调研范围与证据验证

### 1.1 任务约束

| 维度 | 本次取值 |
|---|---|
| What | 当前通用属性族的元数据单源与完整性合同 |
| Why | 防止属性进入解析／注册后，继承、初值或动画消费面遗漏 |
| Where | zero-style-system 与 zero-engine 的实际边界 |
| When | 2026-12-20 的固定 main；k38353 仅作为已完成修复背景 |
| Who | 后续并行实施、复核和 WPT 验收的 agent |
| How | 精确属性集合、真实调用链、独立语义 oracle、配对性能回归 |

“槽位缺席”指已知属性在稀疏表中没有条目；“默认继承”指没有级联胜者时是否从继承父获取值；“显式继承”指作者指定 `inherit`，不受默认继承标志限制；“computed”与 CSSOM 返回的“resolved”值是不同层次。

### 1.2 写作前证据矩阵

| 结论 | 源码／规范证据 1 | 证据 2 | 判定 |
|---|---|---|---|
| 16／9／8 是三个不同集合 | keyword_extras 集合与继承辅助函数 | inherit.rs、registry.rs 实际分派 | 高置信源码事实 |
| 七项无显式复制后备 | inherit_property 完整函数 | inheritance.rs 显式 inherit 调用 | 可达静态缺口；未执行页面 |
| 父缺席 no-op 不等于普通重算脏值 | inherit_into | 新建 default、级联与默认继承顺序 | 普通新鲜目标前置条件成立 |
| WAAPI 并非全部缺父 | animation.rs 的 None 路径 | part03.js 创建前父 gCS 预解析 | 旧单文件推断不充分 |
| 换帧与创建有差别 | setKeyframes shim | registry／clock 的换帧调用 | 静态风险；待真实入口验证 |
| 初值查询存在旧测试合同冲突 | registry known／initial_value | core.rs completeness 测试 | 静态冲突；未执行测试 |
| 宏与现有 typed 槽可共存 | 现有 typed 与 extras 两类 owner | Blink 自定义 hooks、Stylo 生成代码 | 设计模式有一手先例 |
| 元数据还需独立规范 oracle | 当前继承／初值表 | CSS Inline／UI／Filter 等官方属性表 | 规范差异，非失败计数 |

当前 goals 脚本的 `WPT_REV` 为 `315976933870b34d6ea30e3f6643403edae678ba`。[S17] 这只是脚本配置：本次没有读取 k38353 当时运行目录的完整 corpus 和 receipt，不能把该 pin 当作那次 268 页全部字节的独立证明，也不据此宣称上游语料纯净。

发布前复核 main 为 `d0d4ba08f4d9ae1e8b688b8d4b21441937ac344c`。与研究基线相比新增 XHR IDL 与 selectedcontent 两项提交，共涉及九个文件。独立对照确认 13 个相关 Rust 源码／测试文件的 Git blob 相同；part03.js 整文件有变化，但原第 24600–27400 行对应的新第 24691–27491 行内容逐字一致，涵盖本次核验的 WAAPI 创建、换帧、登记与属性筛选代码。本文的属性集合、普通继承、初值合同及 WAAPI 源码结论继续适用；这不证明其他行为或性能没有回归。因此保留固定源码引用，不将新的行号套回旧引用。[S23]

> **来源说明：**证据矩阵来自多模块交叉核验；验证级别由本报告判定。没有把源码扫描当作行为测试。

## 2. 当前 16 项属性的真实状态

### 2.1 精确集合

下表的“默认继承”与“缺席读出”均为**当前源码行为定义**，不是对其规范正确性的背书。缺席读出由 keyword_extra_initial 和 engine 的专门 serializer 联合决定。[S02][S03][S06]

| 属性 | 当前默认继承 | inherit_property 可达通用复制 | 当前缺席读出 |
|---|---:|---:|---|
| text-underline-position | 是 | 是 | auto |
| baseline-source | 否 | 否 | auto |
| alignment-baseline | 否 | 否 | baseline |
| dominant-baseline | 否 | 否 | auto |
| forced-color-adjust | 是 | 是 | auto |
| scroll-axis-lock | 否 | 否 | auto |
| interactivity | 否 | 否 | auto |
| color-interpolation-filters | 是 | 是 | auto |
| initial-letter | 否 | 否 | normal |
| link-parameters | 否 | 否 | 空串后备 |
| orphans | 是 | 是 | 2 |
| widows | 是 | 是 | 2 |
| hyphenate-limit-lines | 是 | 是 | no-limit |
| zoom | 否 | 是 | 1 |
| text-size-adjust | 是 | 是 | auto |
| stroke-color | 是 | 是 | rgba(0, 0, 0, 0)，专门颜色读出 |

七项缺复制分派的属性在 `inherit_property` 中没有另外的同名 typed 分支，九项通用分支后即 `_ => false`。它们不是因为“非继承属性”就无需处理；显式 `inherit` 对它们仍有语义要求。不过，源码中的七项差集并不等于七个已观测 WPT 失败。[S04][S05][N01]

### 2.2 当前共享了什么，仍重复了什么

| 消费面 | 当前接线 | 单源化应覆盖的范围 |
|---|---|---|
| 解析与写面校验 | parse_keyword_extra 被 apply 与 validate 复用 | 保留同一文法入口 |
| 通用族成员 | is_keyword_extra 的 16 名 matches | 由声明列表生成 |
| 默认继承 | keyword_extra_inherited 与 registry 各有名单 | 统一由 descriptor 产生 |
| 显式复制 | inherit.rs 单独列 9 名 | 由所有支持 longhand 的操作合同生成 |
| 重置 | apply_initial_value 用 is_keyword_extra 通用清槽 | 保留，补状态断言 |
| 初值回读 | 常量字符串表＋stroke-color 专门臂＋空串后备 | 把语义初值与输出格式拆开 |
| 动画 | engine 的解析、插值、apply、registry 与 shim 清单 | 元数据标注能力与上下文，调用链逐入口验收 |
| 存储 | Arc<HashMap<String,String>> | 第一阶段不改布局 |

当前 `keyword_extra_inherited` 的调用在已核验代码中主要是同文件测试；生产默认继承与 `unset` 使用 `PropertyRegistry::is_inherited`。因此只修辅助名单不会自动改生产行为。[S02][S03][S05]

通用表使用共享空 Arc，写入通过 `Arc::make_mut`。但 `inherit_into` 是逐属性复制键和值，并非直接把父整张表 Arc 赋给子；不能根据类型注释推定继承已经零分配共享。[S02][S10]

### 2.3 必须单独保存的规范审计项

官方文档核验于 2026-12-20；其中有编辑草案、工作草案和候选推荐快照。后续应在固定 WPT 与目标兼容版本上确认，分别建立见证用例。

| 项目 | 当前定义 | 当前官方属性表 | 本次处理 |
|---|---|---|---|
| dominant-baseline | 不默认继承 | 默认继承 | 记录元数据差异，不报运行失败 |
| interactivity | 不默认继承 | 默认继承 | 同上 |
| color-interpolation-filters | 初值 auto | 初值 linearRGB | 独立初值 oracle |
| link-parameters | 注释称无初值文本，读空串 | 初值 none | 记录草案版本与实现能力 |
| forced-color-adjust | preserve-user-color；通用动画路径可处理 | preserve-parent-color；not animatable | 文法、动画能力分别核验 |

由前两项对照，至少需要在当前 8 项默认继承名单上重新审计 dominant-baseline 与 interactivity；按这两项规范要求接入后，本族名单会变为 10 项。这个数字描述属性元数据集合，不表示两项测试失败。[N04][N05] 初值与文法的其他差异分别依据 Filter Effects、Linked Parameters 和 Color Adjustment 属性表。[N06][N07][N08] 源码中的 `stroke-color` 透明初值与规范一致，不应误改成 currentcolor。[N09]

迁移单源时先记录现状并保持可归因；不能把旧表复制到宏后，就将其视为永远正确的规范事实。规范表变化也不应自动覆写实现或验收基线。

> **来源说明：**本章代码清单为一手事实；规范差异来自对应官方属性表。缺口的页面影响、布局／绘制效果和失败数量仍待运行验证。

## 3. 普通样式、显式关键词与槽位合同

### 3.1 普通元素的实际调用链

全量与增量路径需要实际重算时共用 `compute_element_style_internal`，生产调用 `compute_inherited_style_with_quirks`，随后执行 computed-value 解析。继承函数先建立 `ComputedStyle::default()`；字体、书写模式等 prepass 仍保持既有执行顺序。[S11][S05]

| 输入 | 当前动作 | 元数据职责 |
|---|---|---|
| 没有级联胜者 | known_properties 中 canonical 名且 is_inherited=true 时复制父 | 决定默认继承；不是看槽位是否存在 |
| inherit，有继承父 | 直接 inherit_property | 所有支持 longhand 都必须有操作 |
| inherit，无继承父 | apply_initial_value | 真实无父才落初值 |
| unset | 按 is_inherited 分到复制父或初值 | 与默认继承使用同一标志 |
| initial | apply_initial_value | 重置该属性，不清空整张表 |
| all: inherit／unset／initial | cascade 展开属性，再走相同关键词路径 | 保留 direction／unicode-bidi 等现有例外 |

当前显式 inherit 不受默认继承标志门控；这条正确的控制关系必须保留。默认继承循环还会跳过 canonical 别名，防止一个没有级联键的别名覆盖其 canonical 属性的自身声明。[S05][S12]

### 3.2 为什么不能把 no-op 直接定为普通样式失败

父槽缺席时 `inherit_into` 不触碰子槽，这是确定的源码事实。但已追踪的普通重算路径新建目标，prepass 不预写这 16 个通用槽；每个属性使用唯一的级联胜者；默认继承只对没有级联键的属性运行。因此在该路径，父缺席与子缺席能够同时成立。

k38353 新测试也只把“父缺席”施加于新 default child，没有覆盖已有非初值的目标。它将该场景写成了断言；本次未执行，不能由此证明任意目标均被覆盖。[S02][S05]

新的操作建议明确命名为 `assign_inherited_computed`，后置条件是“目标该属性具有所需的继承计算态”。对于这组稀疏槽：

| 父槽 | 子槽 | 必须建立的结果 |
|---|---|---|
| P | 缺席 | 写入 P |
| P | C | 替换成 P |
| 缺席 | 缺席 | 保持缺席，不触发 COW |
| 缺席 | C | 移除 C，使用该属性的初值表示 |

这属于**新通用接口合同设计**。改变现有 helper 前应先确认所有调用方，再用实际场景验收；不是宣布当前所有调用已经出错。

操作内部的快速路径应满足：

- 父子共享同一 Arc、或适配器确认该属性计算态等价：可不写入；不能任意用 CSSOM 文本比较代替内部语义判断。
- 父缺席且子也缺席：直接返回。
- 只有确实需要插入、替换或删除时才调用 `Arc::make_mut`。
- 父数据、其他属性、共享该 Arc 的第三个 style 必须保持不变。
- `initial` 与“移除一个 specified 声明”不同；后者可能重新露出级联值或默认继承，应继续由现有 cascade 处理。

### 3.3 三种“缺席”必须分开

`Option<&ComputedStyle>` 在跨层接口中不宜同时表示：

1. 已确认没有继承父，例如真正的根。
2. 继承父存在，但尚未完成查找或计算。
3. 父 style 已获得，只是这个属性的稀疏槽缺省。

建议在新接口边界显式区分 `NoInheritanceParent`、`Ready(parent)`、`PendingContext`。第三种属于 Ready 的正常属性读取结果。Pending 不能静默伪装成根并用初值固化结果。

继承父应由既有样式树关系提供。Shadow DOM 的 flattened tree、slot 与伪元素继承不能退化为统一读取 DOM parentNode。[N01] 本次不重写这些关系，只要求新 API 不丢弃已有上下文。

### 3.4 已有 typed 路径不应被宏打乱

`font-size` 先继承并归一化；writing-mode／direction 先处理；逻辑属性延后映射。注册面外的 `interpolate-size` 也有专门默认继承块和 typed copy。它说明 known_properties 并不等于所有已实现样式能力。[S05][S22]

首阶段只迁移 16 个 canonical longhand。其他属性仍由现有 handler 和顺序处理；后续逐族接入 adapter，不把“全部属性无序遍历同一表”当成必要目标。

> **来源说明：**普通路径与旧 helper 行为来自固定源码；覆盖式赋值、三态上下文和快速路径是作者设计；尚无相关新性能或页面失败实测。

## 4. WAAPI：需要统一计算上下文，而不只是统一名单

### 4.1 创建、换帧、读取是三条需要分别验证的链

| 阶段 | 已核验调用链 | 关键事实 |
|---|---|---|
| 初次 animate | _makeAnimation → _zwWaapiSpecKeyframes → 父端点预解析 → __zw_js_anim_register → registry.register → start_animation | shim 已处理通用 inherit |
| 已登记且通过既有 replace／帧形守卫的换帧 | effect.setKeyframes → _zwWaapiSpecKeyframes → __zw_js_anim_set_keyframes → clock.set_animation_keyframes | 没有复用初次创建的父预解析 |
| Rust 关键词 | start／set → resolve_keyframe_keywords | WAAPI 传 underlying=None、parent=None；CSSA 可传实际父 |
| 可观察读出 | gCS → registry query_core → tick／interpolate → canonicalize → clone base → apply_to_computed_style → apply_single_property → style apply → serializer | 还有采纳／回落判断，局部分派不等于最终读值 |

初次创建的 shim 支持 selector 父查找，也有 handle-only 父反链。它将父 gCS 的非空结果替换 `inherit`。同一位置只有 `font-variation-settings` 与 `font-size` 两项对 `unset` 特判。因此“Rust parent=None，所以全部 WAAPI inherit 失败”不是有效结论。[S08][S09][S07]

### 4.2 本次可提出的精确风险

**继承型 unset。** orphans 等原始 unset 若未在 shim 解析，Rust 会按 registry 判为继承，却因 parent=None 选择 default 串化。这是可达静态路径；需要真实 selector／handle 页面验证最终值。

**setKeyframes。** 已登记且通过既有 replace／帧形守卫的换帧直接构造 spec，再调用 resolver(None,None)。创建阶段的父值替换不能证明换帧同样正确；现有 `_zwEngComp`、逐帧 add／accumulate、没有有效属性等守卫需在探针中单独记录。

**动态父值。** 创建时把关键词替换为具体字符串，后续仅有该字符串时难以知道它来自 inherit。当前相关路径未见一套通用的父样式版本驱动端点重求值机制。这是需要暂停动画、改变父值后再读的风险点。

**currentcolor。** stroke-color 专门 serializer 根据所传 style 的 color 解析；父 gCS 可能已经把符号依赖变成父 RGB。对 stroke-color 等非 color 属性，currentcolor 的计算值可保留关键字并被继承，随后在子元素的颜色上下文中求值；不能统一把继承实现成“父 gCS 串 → 子重新 parse”。color 属性自身的特殊规则须单独处理。[S06][N03]

**已有颜色近似。** animation.rs 已注释 WAAPI raw currentcolor 在宽松颜色解析中可能回落黑的中程近似；这是既有实现限制，不应包装为 k38353 遗漏的六属性拷贝修复。[S07]

WAAPI 端点路径没有直接调用 `keyword_extras::inherit_into`。所以其 clone-base 目标已有值，不能单凭这一点就把 no-op 归因为 WAAPI 残值。要分别验证“端点求值”和“插值结果覆盖目标”的合同。

### 4.3 能力名单也要按消费面核对

`KeyframeEffect` 的 `_zwKfNormalize` 使用 `_zwIsAnimatableProp`；而初次动画登记使用原始 keyframes，经 `_zwWaapiSpecKeyframes` 构造 spec。仅发现某属性未列入前一名单，不能推定它从未登记。[S08]

同样，`canonicalize` 以串化前后是否变化决定是否返回值。返回 None 可能是写入未支持，也可能只是动画值恰等于 base。完整性门禁要观察结果和原因，不能将一个布尔值或 None 统一计作失败。[S09]

### 4.4 目标接口与缓存合同

建议创建和换帧都保留原始端点，再调用同一个内部语义入口：

~~~rust
// 设计示意，未编译、未接入仓库。
enum SpecifiedEndpoint {
    CssWide(CssWideKeyword),
    Value(ParsedPropertyValue),
    Underlying, // 缺失端点；不同于 inherit / unset / initial
}

fn resolve_endpoint(
    id: ExtraPropertyId,
    specified: &SpecifiedEndpoint,
    context: &EndpointContext,
) -> Result<ComputedEndpoint, ResolveError>;
~~~

`EndpointContext` 提供目标当前计算上下文、真实继承父、underlying、相关环境以及身份／版本。目标上下文需遵守属性依赖顺序；例如颜色或字体本身正在动画时，依赖它们的属性不能永远读取初次的 base。该入口只计算结果，不改写目标样式来“试算”。[N02]

原始端点与已计算端点分开保存。缓存键按实际依赖包含：

- 父身份与父样式版本：inherit、继承型 unset。
- 目标计算值版本与相关依赖：currentcolor、相对单位等。
- underlying／effect-stack 版本：缺失端点、add／accumulate。
- effect 的 keyframes 版本：setKeyframes 后必失效。
- 动画采样代次，或依赖动画属性的当前采样值版本：DOM／CSS 未变而 currentTime 推进时也能失效。
- 只在该属性真正消费时记录 color-scheme、字体、书写模式等输入。

首阶段可采用保守的既有 style epoch 加动画采样代次失效；对依赖当前动画值的端点，也可暂不跨采样缓存。之后再以测量指导缩小依赖，不为本任务重建完整依赖图。任何缓存都要满足 computed keyframes 的 live 语义。[N02]

本阶段只统一这 16 项属性的端点语义适配，不扩展既有 add／accumulate、effect-stack 合成支持范围。

迁移时可保留旧 string API，但每个已迁移属性只选择一个端点 owner。不能一面让 JS 将 inherit 固化成 RGB，一面又要求 Rust 从该字符串恢复继承语义。过渡期间并行比较可以使用诊断构建，生产路径只保留一条权威求值链。

> **来源说明：**前三节为多模块源码事实与静态风险；4.4 为作者设计。WAAPI 语义依据官方规范，未运行端到端探针。

## 5. PropertyDescriptor、宏与强类型 ID 的组合

### 5.1 方案比较

| 方案 | 能解决什么 | 仍然存在的问题 | 本次选择 |
|---|---|---|---|
| 继续补各处字符串 match | 局部改动小 | 新属性仍需多点同步，无法制度化完整性 | 仅作独立语义修复的最小步骤 |
| 只加 const Descriptor 表 | 集中继承性、初值、能力信息 | 表、ID、分派若分别手写仍会漂移 | 作为生成结果 |
| macro_rules 定义整组属性 | 可一起生成 ID、表、集合、分派与 adapter 入口 | 宏需控制复杂度，专门语义仍需 hooks | **首选** |
| build.rs／外部 schema 生成器 | 便于大量字段、跨语言输出和 schema 校验 | 多一层构建工具、产物新鲜度与诊断成本 | 跨语言产物确有需要时再引入 |
| proc-macro | 可提供更复杂语法检查 | 多 crate／编译和调试负担；16 项不足以证明必要性 | 暂不引入 |
| 一次替换全量属性和值存储 | 理论上可获得统一类型系统 | 影响所有 typed 槽、顺序、布局、动画与缓存 | 不作为本次起点 |

声明式宏负责“一次列出”，Descriptor 表达“每项是什么”，ID 让消费方在编译期区分属性；三者互补。宏不能自行实现 CSS 语义，仍要调用已有 parser、初值、颜色与动画专门函数。

Blink 的元数据区分 inherited、字段存储和 initial／inherit／value 自定义 hooks；Stylo 生成 LonghandId，并给非默认继承属性生成显式 inherit 方法。这支持“单源声明＋专门适配器”路线，但不能据此承诺 ZeroWeb 获得相同性能或覆盖率。[E01][E02]

### 5.2 建议的最小描述模型

~~~rust
// 设计示意。字段是语义标签或静态数据，不在每个元素上实例化。
struct PropertyDescriptor {
    id: ExtraPropertyId,
    css_name: &'static str,
    inherits_by_default: bool,
    initial: InitialPolicy,
    storage: StorageBinding,
    grammar: GrammarId,
    computed: ComputedPolicyId,
    serialization: SerializationPolicyId,
    animation: AnimationPolicyId,
    dependencies: DependencyFlags,
}
~~~

| 字段 | 需要表达的差异 | 避免的错误 |
|---|---|---|
| inherits_by_default | default／unset 的分支 | 用该标志禁止显式 inherit |
| initial | 常量计算值、透明色、上下文 hook、明确登记的 legacy 限制 | None 同时表示未知、专门输出与空串 |
| storage | 当前 extras 或具名旧 typed adapter | 同一属性双份权威存储 |
| grammar | 关键字集合、组合文法、整数、比例、颜色等 | 通用 parser 过宽或多入口分叉 |
| computed | zoom 百分比归一、颜色符号态等 | 指定值字符串等于计算值 |
| serialization | canonical echo、颜色 resolved、既有专门实现 | 用父 gCS 文本作通用计算值 |
| animation | 不可动画、离散、整数、数值、颜色、已有专门策略 | 用一个 animatable 布尔覆盖全部情况 |
| dependencies | parent／self color／underlying 等实际输入 | 缓存键漏依赖 |

字段使用小 enum／bitset 和静态函数标识；不要把每个属性变成堆分配 trait object。跨 crate 的 engine serializer、interpolator 以 policy ID 或既有 hook 连接，不能让底层 zero-style-system 反向依赖 zero-engine。

首阶段 Descriptor 不承担整个浏览器的布局、绘制失效规则。将来需要扩展时再加入；避免把 16 项接线整理升级成全局样式架构替换。

### 5.3 单源声明与生成结果

声明行应同时包含语义和调用的策略标识。例如以下是概念结构，不是可直接编译的补丁：

~~~rust
define_extra_properties! {
    Orphans {
        css: "orphans",
        inherits: true,
        initial: Integer(2),
        storage: LegacyExtraText,
        grammar: PositiveInteger,
        computed: CanonicalInteger,
        serialization: CanonicalText,
        animation: ExistingOrphansInteger,
    }
    Zoom {
        css: "zoom",
        inherits: false,
        initial: Number(1),
        storage: LegacyExtraText,
        grammar: ExistingZoomGrammar,
        computed: ExistingZoomNormalization,
        serialization: CanonicalText,
        animation: ExistingZoomNumber,
    }
    StrokeColor {
        css: "stroke-color",
        inherits: true,
        initial: TransparentColor,
        storage: LegacyExtraText,
        grammar: Color,
        computed: PreserveColorDependencies,
        serialization: ResolveColorInTarget,
        animation: ExistingStrokeColor,
    }
}
~~~

建议一次生成以下内容：

1. `ExtraPropertyId`、`ALL_EXTRA_IDS`、规范名往返映射。
2. `const EXTRA_DESCRIPTORS` 和默认继承 ID 列表。
3. 当前 `is_keyword_extra`、`keyword_extra_inherited` 的兼容 facade。
4. registry 的这 16 项 registered／inherited／initial 适配。
5. 所有迁移 ID 的显式继承、重置、解析与存储操作入口。
6. engine 侧按 policy ID 分派的能力摘要和审计 manifest。
7. 结构测试所需的枚举输入；**规范期望仍由独立 fixture 提供**。

宏应生成完整 enum／函数／match，而不是让多个文件各自手写名单再用宏包装。对迁移 ID 的语义分派不保留吞掉新增枚举项的 `_ => false`；字符串边界处理未知属性时仍可返回“不支持”。

要保留当前受支持集合中的分派缺口作过渡，必须显式登记“legacy gap＋影响入口＋证据＋清理条件”。这种条目仍属于未完成覆盖，不可因此把最终完整性门禁算作通过。

### 5.4 强类型 ID 的渐进边界

第一步只为 16 项建立 `ExtraPropertyId`。现有公开 `&str` 接口继续存在，在入口将已迁移名转换为 ID；未迁移标准属性仍走 legacy handler；自定义属性保留独立动态名字类型。

建议概念上区分：

~~~rust
enum PropertyKey<'a> {
    Migrated(ExtraPropertyId),
    LegacyStandard(&'a str),
    Custom(&'a str),
}
~~~

实际解析应在已有规范化边界完成：标准 CSS 属性名按规则归一，别名解析到 canonical ID；`--Name` 与 `--name` 的自定义属性区别保留。不要另造一份与现有 canonical_property_name 冲突的别名规则。

`LegacyStandard` 只接收经既有 registry 确认、尚未迁移的标准属性；未知名字应在解析边界返回 `None`／`Unsupported`。不能把所有未匹配名字都当成已知 legacy 属性。

内部 ID 可以使用紧凑整数表示，但不能直接当持久化格式或稳定 IPC 协议。跨版本 manifest 使用规范名及 schema 版本；若将来确实要传数字 ID，必须显式版本化。枚举次序也不应决定 cascade 优先级或逻辑属性处理顺序。

> **来源说明：**现有形态来自项目源码；Blink／Stylo 是独立一手实现参考。字段、宏和接口均为作者设计，代码片段未编译。

## 6. 现有槽位兼容与初值 API 整理

### 6.1 第一阶段维持现有数据布局

`ComputedStyle::keyword_extras` 继续为 `Arc<HashMap<String,String>>`，共享空表和现有 canonical 值保持不变。ID 通过 `css_name()` 访问旧表，首先消除属性定义和分派的重复，不承诺本阶段减少全部字符串操作。

其他 typed 字段通过具名 adapter 迁移，例如 Color、FontSize 或既有复合槽。每个属性必须恰有一个权威存储位置。旧 API 与新 API 可以并存，旧字段与新 map 两份值不应并存。

尤其不要把父整张 extras 表直接共享给子作为默认继承：当前一张表同时有默认继承和非继承属性，整表共享会把 zoom 等值带过去。若以后拆 inherited／reset 两组，要作为独立存储实验，保留显式 inherit 对 reset 组的支持。

### 6.2 初值的三个面应该由一个语义来源派生

当前存在三种接口：

| 接口 | 用途 | 当前问题 |
|---|---|---|
| PropertyRegistry::initial_value | 返回 typed PropertyValue | 16 项无分支，尾部 None |
| apply_initial_value | 将属性恢复初始状态 | 通用族已支持清槽 |
| keyword_extra_initial／engine serializer | 缺席时对外输出 | 透明色专门处理、link-parameters 空串与未知混淆 |

不能仅给 registry 填一个无意义的 Some 占位，以便旧测试变绿。应让 descriptor 的语义初值产生：

- 内部初始计算态或其可共享表示；
- 原有 apply_initial_value 的操作；
- 独立的 CSSOM 序列化；
- 兼容 registry 查询的真实值。

当前 `PropertyValue` 没有一个适合全部新增语义的统一类型时，可以增加准确的值变体或提供新的明确查询类型，再让旧 API 作转换。若决定弃用仅测试消费的旧查询，也要一起调整合同与调用方，并留下清晰迁移记录；不能默默削弱 completeness 测试。[S03][S14]

`link-parameters` 的 legacy 空输出应登记为具体限制，不能用它证明“该已知属性没有规范初值”。当独立语义修正将其变为 none 后，同一来源应同时改变 reset、普通回读和 WAAPI initial 解析。[N07]

### 6.3 不同层次的“单源”

元数据定义只写一份，但以下仍是不同职责：

- 初值与继承规则：style-system 的语义 owner。
- parser：复用现有属性文法，不由 serializer 猜合法性。
- computed 值：保留上下文依赖与 typed 规则。
- CSSOM serializer：决定对外 resolved 文本。
- animation：按端点域选择现有数学／离散策略。
- JS shim：处理 Web API 对象和参数，不再手写另一份属性语义名单。

若 JS 确需能力清单，可从 Rust 单源生成静态 payload，在 shim 构造边界一次性提供，或在宿主现有查询接口中批量获取。不要新增逐属性、逐帧 host 往返，也不要在宿主尚未注册时把缺省答案缓存为永久结果。具体机制应先复用现有 shim 构建／回调入口。[S19]

### 6.4 可选的后续存储实验

等行为等价后，再比较 `Arc<HashMap<ExtraPropertyId, Value>>`、稀疏有序小表和按族 typed 槽。每项都独立评估默认空状态、写入和继承成本、COW 整表克隆、查找次数、缓存 locality 与实际内存。

不建议直接给所有元素内联 `[Option<String>; 全属性数]`。它可能降低查找成本，却让没有使用该族的普通页面也承担空间成本。具体字节数与收益由 `size_of`、分配计数及同平台配对测量确认，再通过各桌面平台既有 CI／预算检查移植影响；本报告不给未经测量的百分比收益。

> **来源说明：**旧槽和 API 状态为源码事实；迁移与存储候选是作者设计。不存在本次已验证的性能提升。

## 7. 完整性门禁：结构、状态、入口与规范分别验证

### 7.1 复用已有门禁，先补它的盲点

仓库已有 `test_initial_value_completeness`：遍历 known_properties，要求 registry.initial_value 为 Some。目前这 16 项与该合同静态冲突。该测试有注册且没有 ignore，但本次没有执行，不能写“本次测出 16 个失败”，也没有本次 CI 执行证据。[S14]

另一现有测试 `test_apply_initial_value_all_properties` 先尝试写 `999px`，不核对写入是否受理或值是否改变，再只检查 reset 返回 true。对关键字属性，这通常不能建立有效的脏值。应增强已有测试，用各属性合法非初值建立状态后验证清槽及回读，而不是另加一个相同的 bool 检查。[S14]

k38353 的拷贝测试、k38352 数值插值与 gCS round-trip，以及 Rust 的 initial／inherit／unset 与换帧普通值／revert 测试继续保留。新增测试只填入它们没有覆盖的状态和真实入口。[S02][S06][S07]

### 7.2 G0：静态结构完整性

首批迁移集合记为 M，恰为报告列出的 16 个 canonical longhand。独立验收清单中的 M 不能由被测 descriptor 临时反向生成。

最终要求：

- ID 集合、descriptor 集合、规范名往返集合与 M **恰集相等**。
- parse、reset、显式赋父值、内部有效值读取和 serializer 覆盖 M。
- default-inherited 集合等于 descriptor 的对应过滤；并与独立规范 fixture 比较。
- 每个 ID 恰有一个 storage owner。
- 别名的 canonical 结果无重复 owner，未知属性不被当作 legacy 已知属性接入。
- migrated ID 的分派穷尽，不允许 _=>false／None 吞掉新增项。
- 动画能力按 NotAnimatable／Discrete／具体连续策略逐项有结果，不要求“不允许动画”的属性必须产生动画覆盖值。
- 若生成 JS payload／manifest，确定性重建后无陈旧产物；feature gate 下各集合仍一致。

结构门禁检查的是成员、操作和依赖，不是“两个数组长度都为 16”。宏定义漏掉一项时，独立 M 必须能使测试失败。

### 7.3 G1：属性操作的状态矩阵

每项 fixture 至少给一个合法非初值 A，以及需要时的另一合法值 B；只有两个合法值的属性不强求两个不同的非初值。先断言 parser 受理且确实建立了预期状态。

| 组 | 输入状态 | 断言 |
|---|---|---|
| I1 | parent=A，child 缺席 | 显式赋父值后语义为 A |
| I2 | parent=A，child=B | A 替换 B；父和相邻属性不变 |
| I3 | parent 缺席，child=A | 新覆盖合同恢复初值表示 |
| I4 | parent 缺席，child 缺席 | 不新增键，不分配／分离空表 |
| I5 | child=A，initial | 清该键，回读符合该属性初值 |
| I6 | 两个 style 共享 Arc，修改一个 | 另一个及父 style 完全不变 |
| I7 | parent=A，child=A | 结果相同，避免不必要 COW |
| I8 | 非法值写入已有 A | 沿用既有拒绝合同，不污染值 |

不要将“所有 inherit 后父子 gCS 文本相等”写成通用断言。颜色符号态、逻辑属性及 CSSOM resolved 特例需要按其语义验证。[N01][N03]

### 7.4 G2：普通样式真实入口

通过 stylesheet 与 CSSOM setProperty 两条入口，覆盖：

| 场景 | 关键区别 |
|---|---|
| 子无声明 | 默认继承与默认不继承 |
| inherit | 所有支持 longhand，包括 baseline-source 和 zoom |
| unset | 按 descriptor 继承性分支 |
| initial | 忽略父非初值，恢复初值 |
| 根 inherit／unset | 真实没有继承父 |
| 父 A→移除→B | 比较全量与增量重算，不把缓存命中当已重算 |
| all: inherit／unset／initial | 展开、属性声明前后次序和 direction／unicode-bidi 例外 |
| 有其他通用属性 | 重置／复制单项不能覆盖整表 |
| 不同 color／font／writing-mode | 旧 typed handler 的上下文顺序保持 |
| 伪元素、slot／Shadow | 继承父关系保持，按现有支持能力选真实样例 |

每条首先记录声明是否被接受，再读具体计算结果。不要用 CSS.supports=false 就跳过一个声称支持的属性，从而把入口缺失洗成全绿。

七项静态缺分派的最小输入可选：baseline-source:first、alignment-baseline:central、dominant-baseline:hanging、scroll-axis-lock:none、interactivity:inert、initial-letter:2 3、link-parameters:param(--color: red)。这些只是按当前 parser 源码设计的夹具，尚未运行。涉及规范差异的独立 fixture 不能用当前错误元数据作期待。

### 7.5 G3：WAAPI 的入口与端点矩阵

首批使用下表两组控制值，使 parent、initial、underlying 互不相等：

| 属性 | 父 | 子 base | 另一端点 | inherit 起点 | unset 起点 | initial 起点 | 缺省端点 |
|---|---:|---:|---:|---:|---:|---:|---:|
| orphans | 7 | 11 | 15 | 7 | 7 | 2 | 11 |
| zoom | 3 | 2 | 4 | 3 | 1 | 1 | 2 |

这是**待实现的规范测试期待**，不是当前 ZeroWeb 测量结果。正常声明中 zoom 默认不继承；显式 inherit 仍取父 3。[N01][N10]

每组独立覆盖：

- 创建时的 animate，和已登记、通过既有 replace／帧形守卫的 setKeyframes。
- 静态 HTML selector、动态创建并连接的 handle-only 元素。
- 三种 CSS-wide 在 from 与 to 两侧；缺省端点另测。
- t=0、0.25、0.5−ε、0.5、0.5+ε、1；外推用能产生超界 eased progress 的既有 harness，另测整数舍入与钳位。
- 父槽缺席但父存在、根无父、上下文暂不可得三种状态。
- paused 且时间不变时父 7→9；移除父属性；重新挂到另一父下。
- DOM/CSS 不变但 currentTime 改变，或父／目标 color 动画继续采样，检验动态依赖。
- stroke-color 的透明初值、显式 RGB 和 currentcolor 分开；父红子蓝时使用规范独立期望。
- effect.getKeyframes 的 specified 面和 gCS computed 面各自断言，不能期待两者总是同一字符串。
- NotAnimatable 属性以“不产生该动画效果”为验收；不能用离散 fallback 代替规范能力。

为节省日常运行成本，不做所有维度笛卡尔积。每个属性执行基础端点合同；整数／比例／颜色／离散／不可动画各取代表，展开动态上下文和生命周期矩阵。夜间或发布前再跑完整相关家族。

诊断构建记录入口、属性 ID、原始值、父身份／槽存在性、endpoint 求值、插值结果、apply 和采纳原因。日志只用于定位；正式对照用撤除诊断后的产物，避免探针改变时间行为。[S19]

### 7.6 G4：独立规范 oracle 与防止“同错全绿”

生成测试输入可以复用 descriptor，**生成期待不可以全部复用 descriptor**。手写规范 fixture 至少包含：

- zoom 非默认继承、显式 inherit；
- dominant-baseline 与 interactivity 的默认继承；
- color-interpolation-filters 的 linearRGB 初值；
- link-parameters 的 none 初值；
- forced-color-adjust 的合法关键字与不可动画；
- currentcolor 在父子不同颜色下的语义；
- 根、已有目标值、缺省动画端点与显式 CSS-wide 的区别。

结构迁移前记录这些 fixture 的当前实际结果。尚未修正的规范项明确列为未完成，不把结果改写成兼容性 PASS；等价性阶段只判断没有新增回退，语义阶段要求指定项按规范变化。更改期待必须说明规范版本或兼容决策，不能由本次输出自动回填。

可在隔离测试 fixture 中验证门禁灵敏度：删除一个属性、遗漏 copy adapter、反转 zoom 继承位、缺一个预期子测，分别应被结构、语义或覆盖门捕获。无需修改生产仓库做这次调研实验。

### 7.7 G5：接入已有源码／产物／结果绑定

仓库已有 wpt-binding-build、wpt-binding-batch、wpt-binding-verify 和独立计划合同，继续复用。[S16] 新增元数据源、任何生成器、生成 payload、fixture 与 feature 选择都纳入冻结输入。

每次有效验收保留：固定源码身份、工具链与 feature、实际可执行文件、WPT pin 与 corpus 字节、独立 case／subtest 恰集、退出状态、旧红集、预期修复集与新增回退集。不要以总通过数增长抵消别处 P2F，也不要将 Timeout／NotRun 计作完成。

BOUND 只证明结果归因，不能替代语义和性能通过。reftest 与性能报告不属于现有绑定工具全覆盖范围，应沿用各自有效凭据。此处不重新实现第二套绑定脚本，也不假定已有 CSS 分腿／CI 聚合器已自动接入 verify。[S16]

> **来源说明：**现有测试和绑定能力为源码／项目文档事实；G0–G5 为作者设计，尚未执行。表中的数字均为测试输入或期待，不是成绩。

## 8. 性能回归与低开销实现

### 8.1 优先守住空状态和现有热路径

单源化第一阶段的目标是减少遗漏并维持性能。宏、ID 和 Descriptor 本身不证明更快。主要成本应分别检查：

| 成本面 | 当前关注点 | 迁移约束 |
|---|---|---|
| 默认 style | LazyLock 共享空 extras Arc | 不增加每元素 descriptor／大数组／heap allocation |
| 属性查找 | 多处字符串匹配 | 边界归一一次；内部 ID 分派不逐条扫描全表 |
| 继承 | 逐键／值 clone | 父子均缺席或目标已语义等价时不写；父缺席而子已有值时须清除／复位；不跨组整表继承 |
| reset | 当前无条件 make_mut/remove | 缺席项不为“清理”触发 COW |
| COW | map 分离可能复制同表全部条目 | 记录密集表和共享表写入成本 |
| WAAPI | parent／base／serializer／sample 往返 | 缓存正确失效，不新增长链 gCS 递归或逐属性 IPC |
| 代码生成 | 分派内联与模板展开 | 记录 .text 和编译时间，避免泛型膨胀 |

### 8.2 复用基准并添加必要场景

现有 style_bench 包含 computed_style_default、50／200 元素样式计算、cascade 和 selector matching。[S18] 这些先作基线，再追加本变更直接影响的场景：

| 场景 | 主要指标 |
|---|---|
| 无 extras 的普通树 | default 分配数、样式计算 p50／p95、峰值内存 |
| 仅一项默认继承的深树 | 属性查找、键／值复制、每节点成本 |
| 16 项混合的宽树 | 稀疏表占用、COW、未声明项处理 |
| 父值更新与删除 | 增量重算和缓存失效范围 |
| 共享 style 后单项 initial／inherit | COW 次数、是否复制无关表项 |
| 反复 gCS 读取 | serializer 成本与缓存命中 |
| 多个暂停／运行 WAAPI 效果 | 单次采样、父／自身动画依赖重求值 |
| 现有中等页面 fixture | 总 style 阶段、首屏与峰值内存 |

性能输入固定 A／B、深／宽和空／密集形状；样本规模按可稳定运行和已有预算选定。不对未来属性总量先做大规模优化，也不把所有 typed 属性迁移作为跑这些基准的前提。

### 8.3 验收协议

- A、B 使用同平台、编译 profile、feature、依赖、数据和硬件条件；独立 target／bundle。
- 先做控制版本重复测量判断噪声，再按 AB／BA 交错配对；与现有基线保持 CPU 亲和性和可用并行度一致。
- 记录 p50、p95、样本数与 paired ratio；分配计数和语义结果同步核对。
- 复用现有 bench-gate，不自行放宽基线或预算。其通过只是原有预算结果，不应描述为“完全零性能差异”。[S15][S20]
- **建议新增迁移专项目标**：在控制噪声足够小的主测平台上，关键场景 p50 增幅不超过 3%、p95 不超过 5%；空 extras 路径不增加 heap allocation，ComputedStyle 布局保持不变。这是建议门槛，不是现有规则或测量结论。噪声接近门槛时记 INCONCLUSIVE，选择稳定窗口复核，不据单次超线认定代码回退。
- 只有实际调用增多、分配增长或稳定超预算等具体风险出现，才扩大测量。桌面平台继续使用各自现有 CI／预算；不跨硬件直接比绝对时间。
- 构建、测试和 benchmark 按仓库现有内存／墙钟守卫执行；本次未运行这些命令。[S15]

存储结构优化独立于功能接线；若 ID map／小表实验没有稳定收益，就保留原来的 string-key sparse map。无需为了“强类型更彻底”承担无证据的内存成本。

> **来源说明：**已有基准和预算来自项目代码／文档；新增场景与 3%／5% 是作者建议的验收目标，不是速度预测。

## 9. 渐进实施与交付判据

下表是后续产品实施方案。本轮仅发布研究文档与导航，不改变属性实现或启动运行验收。

| 阶段 | 实施范围 | 可审阅交付 | 完成判据 |
|---|---|---|---|
| M0 固定合同 | 16 属性精确库存、已完成修复、已有测试／规范差异 | 独立 fixture 清单、静态覆盖矩阵、真实入口探针结果 | 将静态疑点升级为有输入／输出的判断；没有新失败也如实记录 |
| M1 单源等价迁移 | 宏、ExtraPropertyId、Descriptor、string facade；存储布局不变 | 小范围重构、生成 manifest、已支持操作的等价性证据 | 旧测试恰集无新增回退；legacy gap 明示，不能称最终全覆盖 |
| M2 属性操作补齐 | 七项显式复制、覆盖式赋值、准确初值查询／reset | 按合同拆分的语义改动和 G1／G2 见证 | M 的 required 操作均可达；父缺席旧目标、root、all 有实际结果 |
| M3 规范差异逐项处理 | 默认继承、初值、forced-color-adjust 文法／能力等 | 每项独立规范依据、锁定用例和前后结果 | 不靠修改期待掩盖差异；无法完成的能力明确未完成 |
| M4 WAAPI 统一上下文 | 这 16 项的创建／换帧共享端点计算；保存原始值和依赖 | selector／handle、unset、setKeyframes、live 端点证据 | G3 逐入口通过；不可动画负例与 currentcolor 正确分域 |
| M5 可选存储优化 | ID 键／稀疏小表／typed 值中的一个独立实验 | 语义恒等和受控 A/B | 真实收益且无内存／代码体积代价失衡；无收益即保留旧槽 |

M2 与 M3 的具体顺序可按已复现风险调整，但**结构重构与行为改变分提交**。先将七项复制覆盖写成生成规则，再由同一规则产生分派；不要补完七个字符串后又留下两份需要人工同步的名单。

M4 不扩展既有 add／accumulate 或 effect-stack 支持范围，只为本族已支持入口建立正确上下文；不把旧全局动画限制当作这次单源工程必须一次解决的目标。

### 9.1 文件职责建议

| 位置（建议） | 职责 |
|---|---|
| style-system/property 的小型 metadata 模块 | 属性声明、ID、Descriptor 与派生集合 |
| keyword_extras.rs | 既有 grammar 与 string-slot adapter，逐步减少重复名单 |
| registry.rs／inherit.rs | 保持旧 API，已迁移集合委托新 owner |
| inheritance.rs | 保持调度与上下文顺序，消费统一继承标志／操作 |
| engine/animation 相关模块 | 按 descriptor policy 复用既有插值；统一本族 endpoint resolver |
| engine/js_dom_bridge | 从内部 style context 获取计算值；保留 CSSOM 专门输出 |
| 现有 style／engine tests 与 WPT 常驻用例 | 结构、状态、真实入口和独立规范 fixture |
| 既有 binding／bench 接入点 | 绑定生成输入、精确测试计划与性能证据 |

没有必要把全部实现都放进一个大型 PropertyDescriptor 文件。声明可短，现有专门算法继续留在最接近其消费者的模块。

### 9.2 并行推进边界

后续可由一席负责 metadata／兼容 facade，一席负责独立 fixture 与真实入口验收，一席负责 WAAPI context 适配。三席先固定 ID、操作与能力合同；只有一席修改单源声明。避免多个 agent 同时各补一份继承名单。

合并后的候选重新冻结与运行相关门禁，不能用任一分流的通过记录给组合源码签收。保留原有 k38353 修复与测试，新增结论分别标注结构完整性、语义结果和性能结果。[S16]

### 9.3 实施完成时应回答的问题

1. 新增一个迁移属性，是否只需声明一行及必要的专门实现？
2. 编译器／结构测试能否阻止漏初值、漏显式 inherit、漏 owner？
3. 默认继承性改变时，普通 CSS、unset、WAAPI 与独立规范期待是否同步核验？
4. 父槽缺席与上下文不可得是否可区分？已有目标是否被正确覆盖？
5. 创建和换帧是否走同一个本族语义入口，动态依赖是否随采样更新？
6. 是否有旧基线之外的 P2F、空跑、截断、错误 feature 或产物漂移？
7. 空状态内存、样式计算与 WAAPI 采样是否满足既有预算和迁移专项目标？

“能回答这些问题”比“16 个名字已经集中到一个文件”更接近本次任务的完成定义。

> **来源说明：**本章为作者设计；并行产物归因要求复用仓库现有规则。没有估算实施人日或承诺新增 WPT 通过数。

## 10. 核验范围、已解决的证据冲突与质量检查

### 10.1 本次实际完成

- 读取 k38353 与固定研究基线的相关源码，核验三个关键文件 blob 未变；入库前再对照 main `d0d4ba08f4d9ae1e8b688b8d4b21441937ac344c`，相关源码结论保持适用。
- 逐函数核对 16／9／8 集合，交叉检查普通样式与动画消费者。
- 阅读已有回归测试定义、质量门禁、性能基准和源码／产物绑定文档。
- 将 metadata 与官方规范表对照，并参考 Blink／Stylo 一手生成方案。
- 对调用链和设计进行独立复核，整理阶段、最小探针及完整性合同。

### 10.2 没有完成、也不作暗示的验证

- 没有构建或运行 ZeroWeb，没有实际运行任何新增／旧 Rust 测试或 WPT。
- 没有读取 k38353 当时完整 268 页原始结果包并复算 +140。
- 没有运行 Chrome／Firefox 对照、性能测量、分配统计或布局尺寸测量。
- 本轮变更仅含研究文档与导航链接，没有修改产品源码、测试、构建依赖或运行资源；没有把本方案标为已实现或验收通过。
- 方案中的代码片段是接口示意，未作为可编译补丁验证。

### 10.3 已消解的证据冲突

| 表面冲突 | 核验后的解释 |
|---|---|
| 16 属性只有 9 copy，所以必有 7 个失败 | 数量是结构差集；还需确认真实入口、有效值和可观察结果 |
| 父缺席不清旧槽，所以普通增量一定陈旧 | 普通重算使用新 default；不能把任意目标 helper 的不足直接外推 |
| Rust parent=None，所以 WAAPI inherit 全坏 | 初次创建 shim 已预解析父；unset、换帧与动态依赖需要分别验证 |
| registry.initial_value=None，所以 initial 都失效 | 生产 initial 走 apply_initial_value 清槽，typed 查询是另一合同 |
| 父子 gCS 不同，所以继承错 | currentcolor 等计算值可能合法保留符号，由子上下文解析 |
| 单源后所有生成测试通过，所以符合规范 | 相同错误可同时进入实现和期待；必须有独立 oracle |
| Arc 槽意味着继承已共享整表 | 当前 inherit_into 逐项 clone；共享空表与共享父整表不同 |

报告优先呈现这些已查清的条件。新风险全部维持“静态／待实测”标签；不会拿源码差异或既有测试定义冒充本轮失败证据。

> **来源说明：**本章记录本次执行边界与综合判断；运行验收应由后续实施产生独立证据。

## 参考资料

### 项目源码与既有合同

除 S01 的修复提交与 S23 的终检 compare 外，下列 ZeroWeb 链接均固定到本报告的 main 基线。

| 编号 | 来源 | 主要用途 |
|---|---|---|
| [S01] | k38353 提交与 diff | 已修复内容；历史 +140／P2F=0 口径 |
| [S02] | property/keyword_extras.rs | 16 项、8 项、解析、初值、槽操作与回归测试 |
| [S03] | property/registry.rs | known／默认继承／typed 初值 |
| [S04] | property/inherit.rs | 显式复制与 initial 重置 |
| [S05] | inheritance.rs | 新鲜目标、默认继承、CSS-wide 与上下文顺序 |
| [S06] | engine/js_dom_bridge/computed_style.rs | extras 与颜色 serializer、round-trip 测试 |
| [S07] | engine/animation.rs | 关键词、start／setKeyframes、插值、apply 与旧测试 |
| [S08] | engine/js_dom_shim/part03.js | animate、父预解析、setKeyframes、输入接受面 |
| [S09] | engine/js_dom_bridge/js_anim_registry.rs | 登记、query、canonicalize 与采纳 |
| [S10] | property/computed_style.rs | KeywordExtras、共享空表及旧 typed 槽 |
| [S11] | style-system/lib.rs | 全量／增量／伪元素计算入口 |
| [S12] | style-system/cascade.rs | all 展开与 canonical 处理 |
| [S13] | property/apply.rs | 求值、validate 通用入口 |
| [S14] | property/tests/core.rs | 两个现有初值完整性合同 |
| [S15] | engineering/quality-gates.md | 验证入口与资源守卫 |
| [S16] | engineering/wpt-binding-gate.md | 固定输入、build／batch／verify 与覆盖边界 |
| [S17] | tests/wpt-runner/scripts/goals/lib.sh | 当前配置的 WPT_REV |
| [S18] | style-system/benches/style_bench.rs | 已有性能基准 |
| [S19] | zeroweb-guidelines | 热路径、通道核验、对照与精确计数 |
| [S20] | performance-and-resource-budget.md | 当前性能预算体系 |
| [S21] | engine/js_dom_bridge/transition_registry.rs | 连续插值能力与 transition 消费边界 |
| [S22] | 注册面外 CSS 属性继承学习记录 | interpolate-size 既有特殊接线的背景 |
| [S23] | 研究基线与发布前 main 的 compare | 确认新增 XHR IDL／selectedcontent 两项提交未改变本文依赖的属性／WAAPI 区段 |

### 官方标准与一手实现参考

标准检索日期为 2026-12-20。编辑草案与工作草案仍可能变化，应把本次读取版本和后续兼容目标一并记录。

| 编号 | 来源 | 主要用途 |
|---|---|---|
| [N01] | CSS Cascade 5 §7 | 初值、继承、根、unset 和 flattened tree |
| [N02] | Web Animations 1 §5.3 | 端点上下文、缺省端点、computed keyframes live 语义 |
| [N03] | CSS Color 4 §15.5 | currentcolor 的计算／继承／使用语义 |
| [N04] | CSS Inline 3 dominant-baseline | 默认继承元数据 |
| [N05] | CSS UI 4 interactivity | 默认继承元数据 |
| [N06] | Filter Effects 1 color-interpolation-filters | linearRGB 初值 |
| [N07] | CSS Linked Parameters 1 | none 初值与属性文法 |
| [N08] | CSS Color Adjustment 1 | preserve-parent-color、not animatable |
| [N09] | CSS Fill and Stroke | stroke-color 透明初值 |
| [N10] | CSS Viewport | zoom 非继承与初值 1 |
| [E01] | Blink css_properties.json5 | 单源数据、定制 hooks、独立存储 owner |
| [E02] | Stylo properties.mako.rs，固定 faf332974468eb88e249809016ec196d4a593485 | 生成 ID、显式继承和重置 |

[S01]: https://github.com/leizongmin/ZeroWeb/commit/1e243eaec650779c529d687666838e874c1bc7d8
[S02]: https://github.com/leizongmin/ZeroWeb/blob/7ca66e4434d554fd2e25b61bcb7b8798ca62bd62/crates/style-system/src/property/keyword_extras.rs
[S03]: https://github.com/leizongmin/ZeroWeb/blob/7ca66e4434d554fd2e25b61bcb7b8798ca62bd62/crates/style-system/src/property/registry.rs
[S04]: https://github.com/leizongmin/ZeroWeb/blob/7ca66e4434d554fd2e25b61bcb7b8798ca62bd62/crates/style-system/src/property/inherit.rs
[S05]: https://github.com/leizongmin/ZeroWeb/blob/7ca66e4434d554fd2e25b61bcb7b8798ca62bd62/crates/style-system/src/inheritance.rs
[S06]: https://github.com/leizongmin/ZeroWeb/blob/7ca66e4434d554fd2e25b61bcb7b8798ca62bd62/crates/engine/src/js_dom_bridge/computed_style.rs
[S07]: https://github.com/leizongmin/ZeroWeb/blob/7ca66e4434d554fd2e25b61bcb7b8798ca62bd62/crates/engine/src/animation.rs
[S08]: https://github.com/leizongmin/ZeroWeb/blob/7ca66e4434d554fd2e25b61bcb7b8798ca62bd62/crates/engine/src/js_dom_shim/part03.js
[S09]: https://github.com/leizongmin/ZeroWeb/blob/7ca66e4434d554fd2e25b61bcb7b8798ca62bd62/crates/engine/src/js_dom_bridge/js_anim_registry.rs
[S10]: https://github.com/leizongmin/ZeroWeb/blob/7ca66e4434d554fd2e25b61bcb7b8798ca62bd62/crates/style-system/src/property/computed_style.rs
[S11]: https://github.com/leizongmin/ZeroWeb/blob/7ca66e4434d554fd2e25b61bcb7b8798ca62bd62/crates/style-system/src/lib.rs
[S12]: https://github.com/leizongmin/ZeroWeb/blob/7ca66e4434d554fd2e25b61bcb7b8798ca62bd62/crates/style-system/src/cascade.rs#L575-L603
[S13]: https://github.com/leizongmin/ZeroWeb/blob/7ca66e4434d554fd2e25b61bcb7b8798ca62bd62/crates/style-system/src/property/apply.rs
[S14]: https://github.com/leizongmin/ZeroWeb/blob/7ca66e4434d554fd2e25b61bcb7b8798ca62bd62/crates/style-system/src/property/tests/core.rs
[S15]: https://github.com/leizongmin/ZeroWeb/blob/7ca66e4434d554fd2e25b61bcb7b8798ca62bd62/docs/engineering/quality-gates.md
[S16]: https://github.com/leizongmin/ZeroWeb/blob/7ca66e4434d554fd2e25b61bcb7b8798ca62bd62/docs/engineering/wpt-binding-gate.md
[S17]: https://github.com/leizongmin/ZeroWeb/blob/7ca66e4434d554fd2e25b61bcb7b8798ca62bd62/tests/wpt-runner/scripts/goals/lib.sh#L1-L20
[S18]: https://github.com/leizongmin/ZeroWeb/blob/7ca66e4434d554fd2e25b61bcb7b8798ca62bd62/crates/style-system/benches/style_bench.rs
[S19]: https://github.com/leizongmin/ZeroWeb/blob/7ca66e4434d554fd2e25b61bcb7b8798ca62bd62/.agents/skills/zeroweb-guidelines/SKILL.md
[S20]: https://github.com/leizongmin/ZeroWeb/blob/7ca66e4434d554fd2e25b61bcb7b8798ca62bd62/docs/specs/performance-and-resource-budget.md
[S21]: https://github.com/leizongmin/ZeroWeb/blob/7ca66e4434d554fd2e25b61bcb7b8798ca62bd62/crates/engine/src/js_dom_bridge/transition_registry.rs
[S22]: https://github.com/leizongmin/ZeroWeb/blob/7ca66e4434d554fd2e25b61bcb7b8798ca62bd62/docs/learnings/patterns/2026-11/2026-11-30-outside-registry-property-inheritance-wiring.md
[S23]: https://github.com/leizongmin/ZeroWeb/compare/7ca66e4434d554fd2e25b61bcb7b8798ca62bd62...d0d4ba08f4d9ae1e8b688b8d4b21441937ac344c
[N01]: https://drafts.csswg.org/css-cascade-5/#defaulting
[N02]: https://drafts.csswg.org/web-animations-1/#computing-property-values
[N03]: https://drafts.csswg.org/css-color-4/#resolving-other-colors
[N04]: https://drafts.csswg.org/css-inline-3/#propdef-dominant-baseline
[N05]: https://drafts.csswg.org/css-ui-4/#interactivity
[N06]: https://drafts.csswg.org/filter-effects-1/#ColorInterpolationFiltersProperty
[N07]: https://drafts.csswg.org/css-link-params-1/#propdef-link-parameters
[N08]: https://drafts.csswg.org/css-color-adjust-1/#forced-color-adjust-prop
[N09]: https://drafts.csswg.org/fill-stroke/#propdef-stroke-color
[N10]: https://drafts.csswg.org/css-viewport/#zoom-property
[E01]: https://chromium.googlesource.com/chromium/src/+/main/third_party/blink/renderer/core/css/css_properties.json5
[E02]: https://github.com/servo/stylo/blob/faf332974468eb88e249809016ec196d4a593485/style/properties/properties.mako.rs
