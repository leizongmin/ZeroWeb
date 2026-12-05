//! Style-system 测试模块。

mod advanced;
mod apply_coverage;
mod apply_coverage_extra;
mod basic;
mod color_scheme_synthesis;
mod coverage_round3;
/// k121：dashed-function 产物元素级 CSS 宽关键字落地钉测。
mod custom_keyword_landing;
mod custom_properties_sharing;
mod edge;
mod first_letter;
mod font_feature_values;
/// k126：函数求值端 attr() 替换＋attr-security taint 钉测。
mod function_attr_substitution;
/// k124：`@function` 体条件规则组钉测。
mod function_conditionals;
/// k125：标准属性值域 `<dashed-function>` 替换钉测。
mod function_standard_property;
mod helpers;
mod incremental_oracle;
/// k123：会话内 inherit() 记法父栈帧替换钉测。
mod inherit_substitution;
mod inline_style;
/// k158：@function 体 @container 条件域钉测（and 组合＋style query 全祖先资格）。
mod k158_container_cond_pins;
/// k159：@function result descriptor 域 revert-layer/revert-rule 关键字回退钉测
///（csswg-drafts#10443 判据页端到端）。
mod k159_revert_result_pins;
/// k163：style-query 内层组合域钉测（括号等值/not/and-or/unknown 守卫）。
mod k163_style_query_pins;
/// k164：style() Range 数学比较域钉测（单位换算/零 number 跨类/var-calc-env/链）。
mod k164_style_range_pins;
/// k165：style() Range attr() 操作数域钉测（typed kind 门/untyped string invalid/token 回退）。
mod k165_attr_operand_pins;
/// k244：::placeholder 槽 font 存储位 + 作者 color 显式性位（css-pseudo-4 §4）。
mod k244_placeholder_explicit;
/// k245：rotate/scale 独立属性 trig 域 sibling 通道钉面（css-values-5 §tree-counting）。
mod k245_trig_sibling;
/// k246：inherit(--name[, fallback]) 函数钉面（css-values-5 §inherit-notation）。
mod k246_inherit_function;
/// k246：inherit() 全管线钉面（级联门→4.45 父表替换站→apply）。
mod k246_inherit_pipeline;
/// k247：inherit() within if()——4.45 产物 zwif 凭据窄放行臂钉面。
mod k247_inherit_if;
/// k248：`@property` 注册 custom property typed `<length>` 求值站钉面。
mod k248_property_typed_length;
/// k249：calc-mix() apply 期折叠＋tree-counting 权重叶钉面。
mod k249_calc_mix;
/// k250：typed arithmetic 整数槽真值 ctx＋负零符号位钉面。
mod k250_typed_arith_int_slot;
mod k252_rem_root_truth;
mod k253_container_truth;
/// k256：rem 根真值长度槽（resolve 阶段 RootRelativeMetrics.font_size 注入）。
mod k256_rem_length_truth;
/// k257：line-height 白名单 Lh/Rlh 放行＋根行高真值位钉面。
mod k257_lh_rlh_root_truth;
/// k258：line-height 依赖环消费站钉面（css-properties-values-api-1 §2.7.1）。
mod k258_lh_cycle_iacvt;
mod k260_attr_station_pins;
/// k263：font 相对单位环基分层探针＋钉测（css-properties-values-api-1 §2.7.1）。
mod k263_font_unit_cycle_pins;
/// k266：CSS-wide 关键字作为 custom property 值钉面（css-variables-1 §2/§2.2＋
/// css-variables-2 §defining-variables；gather 步骤 2.5）。
mod k266_csswide_pins;
/// k269：var() 名字实参任意替换＋依赖环 guaranteed-invalid 钉面（css-variables-2
/// §replace-a-var-function＋css-variables-1 §3.4 Cycles；gather 步骤 2.4）。
mod k269_var_name_cycle_pins;
/// k271：环边名字实参通道化＋if() 环语义委托＋attr 材料名字实参收口钉
/// （css-variables-1 §3.4＋css-values-5 §if-notation S4/§attr-security；gather
/// 步骤 2.4＋4.76 站＋级联前 attr drops 站）。
mod k271_cycle_channel_pins;
/// k273：if()/attr() 替换产物 revert 族关键字级联重选钉（css-values-5
/// §if-notation＋§attr-notations＋css-cascade-5 §7.3.6；4.76 站＋4.77 站）。
mod k273_ifattr_revert_pins;
/// k274：空值替换产物简写 pending 重展开 trim 钉（css-variables-1
/// §substitute-a-var；4.6 站替换产物首尾空白放行，R2127 守卫域不变）。
mod k274_empty_subst_pins;
/// k275：object-position 逻辑缘 flow-relative 物理映射钉（css-values-5 §4.2
/// `<position>`；writing-mode/direction 真值表 8 组＋EdgeOffset 缘方向）。
mod k275_objpos_logical_pins;
/// k276：var() 写面实参文法钉（css-variables-2 §funcdef-var＋css-values-5
/// §component-function-commas；var-parsing 18 形＋嵌套递归＋custom 豁免）。
mod k276_varargs_pins;
/// k277：SVG presentation 属性 specified 承载表＋cursor 8 向恒等枚举钉
///（SVG 2 Appendix M；variable-presentation-attribute 语料）。
mod k277_svg_presentation_pins;
/// k285：§2.7.1 相对单位环真值臂＋JS registerProperty 注册镜像桥钉测。
mod k285_js_registry_bridge_pins;
/// k287：§2.7.1 相对单位环全判据钉——声明元素绝对化（em/ex/rem/lh）＋
/// 传递环成员裁 initial＋未注册桥键除名＋font-size 槽 ch 父基＋env 产物再裁。
mod k287_unit_cycle_pins;
/// k288：var() 引用环全判据＋注册属性 IACVT 兜底钉——typed 成员裁 initial、
/// universal/未注册成员除名、消费端 typed→initial/universal→除名标记、
/// `--x:;` 空值声明合法。
mod k288_var_cycle_pins;
/// k289：惰性求值函数域槽级不判死钉——random-item 未选分支 var() 与
/// ident() 无上下文形保 raw 直通下游，普通 var() 代入失败弃置判据保留。
mod k289_lazy_fn_slot_pins;
/// k290：margin/inset 族 lh 放行钉面（css-values-4 §6.2）——白名单 Lh 臂
/// 落槽翻转＋1.2em 近似基＋var/calc-env/inset 形。
mod k290_mb_lh_whitelist_pins;
/// k291：resolve_length Calc 臂 lh/rlh 叶基钉——fs 槽 calc+lh fail-closed 0
/// 修复（语料判例 3 全形）＋rlh 叶臂＋双通道一致性控制锚。
mod k291_calc_lh_ctx_pins;
/// k292：注册属性 IACVT inherit 臂钉——直写非法/替换失败/产物不合 syntax
/// 三站按 inherits 分路（inherits:true 取父表计算态值），语料
/// registered-property-cssom test4＋invalid-at-computed-value-time 判例形。
mod k292_iacvt_inherit_pins;
/// k293：注册属性计算值继承面钉——var() 替换在声明元素 computed-value 期
/// 一次完成并落表，继承面传父计算值（后代不得用后代表重代），语料
/// registered-properties-inheritance test1「22px 非 40px」判例形＋test7
/// absolute before inheritance 判据。
mod k293_inherit_computed_pins;
/// k298：attr() EOF 恢复尾残片剥除全管线钉（css-syntax-3 consume-a-function
/// EOF 恢复＋css-values-5 §attr-notations；`}`/`;` 残片剥除＋invalid 保持拒）。
mod k298_attr_eof_tail_pins;
/// k299：calc-size() width 轴 intrinsic basis 槽布局期解析钉（css-values-5
/// §calc-size × box-sizing；capture→pass 双臂勘形链）。
mod k299_calcsize_width_boxsizing_pins;
/// k135：伪元素存储槽 background 判据扩面（CSS Shadow Parts §3.2.2）。
mod kc5r135_slot_gate;
/// k136：异种伪元素槽表＋first-line/first-letter part 通道 plumbing。
mod kc5r136_other_slots;
mod matcher_coverage;
mod matcher_coverage2;
mod matcher_coverage3;
mod matcher_coverage4;
mod matcher_coverage5;
mod matcher_extra;
mod pseudo_clearfix;
mod r4398_probe_ws;
mod registered_property;
mod review_r3345;
mod root_font_units;
mod shadow_host_segment;
/// k133：`::part(<ident-list>)` 段级联测试（CSS Shadow Parts §3.2.2）。
mod shadow_part_segment;
/// 45 号 M2：`::slotted` 段级联测试。
mod shadow_slotted_segment;
mod shorthand_coverage;
/// g19：sibling-index()/sibling-count() 兄弟序位置 + 端到端。
mod sibling_tree_counting;
mod style_system_coverage;
/// k122：style() 冒号等值类型感知比较钉测。
mod typed_style_query;
mod ua_dialog_overlay;
mod ua_dialog_visibility;
