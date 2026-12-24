//! paint 模块的单元测试。

mod advanced;
mod advanced_part2;
mod background_repeat;
mod basic;
mod border_image_repeat;
mod clearfix;
mod content_objectfit;
mod counters;
mod css_remaining;
mod css_table_3d;
mod css_unpainted;
mod effects;
mod effects_visual;
mod helpers;
/// iframe `srcdoc` 与脚本收集的 live 子文档须画进父页面内容盒。
mod iframe_srcdoc_paint_tests;
/// 文章行内 code 芯片盒级与 orphan 片段背景都须带 4px 圆角。
mod inline_code_chip_radius_tests;
mod inline_dashed_border_tests;
/// 单行 orphan inline 片段背景须消费 border-radius（morning.work 多标签行）。
mod inline_fragment_bg_radius_tests;
mod interaction_indicators;
/// 几何列表标记对齐首行行盒中线（morning.work 文章 `line-height: 1.75`）。
mod list_marker_line_align_tests;
/// collapse 表 overflow:hidden + border-radius 须圆整外框（morning.work 文章表）。
mod morning_table_overflow_radius_tests;
mod r2311_background_multilayer_tests;
mod r3818_canvas_bg_anchor_tests;
mod r3997_ifc_ar_transfer;
mod r4058_cv_hidden_replaced_tests;
mod r4059_shadow_clip_tests;
mod r4068_bfc_empty_child_margin_tests;
mod r4073_abspos_intrinsic_pct_box_side_tests;
mod r4074_ar_transfer_ife_reclaim_tests;
mod r5150_contain_size_multicol_paint;
mod r5151_zeroh_fragmentainer_oof_flush;
mod r5155_contain_paint_corner_clip_tests;
mod r5171_inline_ca_paint;
mod r5173_transform_3d_axis_direct;
mod r5174_parent_perspective;
mod r5175_perspective_used_value;
mod r5176_transformed_paint_phase;
mod r5177_inline_text_color;
mod r5179_corner_shape_geometry;
mod r5180_round_border_band;
mod r5182_border_shape_fill_ring;
mod r5183_shaped_percent_radius;
mod r5185_border_area_shape_band;
mod r5186_shape_join_outline;
mod r5187_svg_css_presentation;
mod r5188_border_shape_shadow;
mod r5201_overflow_clip_radius_tests;
mod r5202_anon_table_caption_tests;
mod r5203_bg_clip_radius_tests;
mod r5204_skip_spaces_decoration_tests;
/// R5205 paint Path B 分带窗口绝对锚定（line-clamp serif 簇省略号行位）。
mod r5205_clamp_ellipsis_anchor_tests;
/// R5255 迟延 positioned 后代的 shaped clip edge（R5201 圆角改写覆盖 R3922 补裁窗口）。
mod r5255_deferred_positioned_rounded_clip_tests;
/// R5256 整contents 选区的后代 owner 行（R5054 后代 owner FIXME 首片）。
mod r5256_selection_descendant_owner_tests;
/// R5258 ::first-line 首格式行字形 color（切片 1，CSS2 §5.12.1）。
mod r5258_first_line_color_tests;
/// R5259 appearance widget 纳入 per-node 效果窗口（transform 作用于全部渲染输出）。
mod r5259_appearance_transform_window_tests;
/// R5260 clip:text 恒色染色接入 flex/grid 匿名文本项（css-backgrounds-4 §background-clip:text）。
mod r5260_clip_text_anonymous_item_tests;
/// R5263 collapse 横带端部随相邻竖格线胜者伸缩（CSS2 §17.6.2 带端归属）。
mod r5263_collapse_band_end_tests;
mod r5264_collapse_content_half_shift_tests;
/// R5265 collapse 带 z 序相位间插（CSS2.1 Appendix E / Blink kCollapsedTableBorders）。
mod r5265_collapse_band_phase_tests;
/// R5267 clip:text 恒色层间混合（css-compositing-1 §background-blend-mode）。
mod r5267_bg_clip_text_layer_blend_tests;
/// R5268 clip:text 逐层 clip（css-backgrounds-4 §background-clip:text）。
mod r5268_bg_clip_text_per_layer_tests;
/// R5269 inline owner 自持选区行高亮（css-pseudo-4 §highlight-cascading）。
mod r5269_inline_owner_selection_tests;
/// R5270 inline owner 选区行高亮 fill 同站同几何（css-pseudo-4 §highlight-painting）。
mod r5270_inline_owner_selection_fill_tests;
/// R5271 选区高亮 UA 默认回落面（css-pseudo-4 §highlight-styling）。
mod r5271_selection_ua_default_tests;
/// R5272 祖先链整 contents 选区 UA 默认高亮（css-pseudo-4 §highlight-painting）。
mod r5272_selection_ancestor_ua_default_tests;
/// R5273 图片替换元素作者 ::selection 底 tint（css-pseudo-4 §highlight-painting）。
mod r5273_selection_img_bg_tests;
mod r5296_inline_bg_ml_gate_tests;
/// R5297 多片段 slice inline 背景行连续域 + 内容区锚（css-break-3 §5.3）。
mod r5297_inline_ml_band_extents_tests;
/// R5299 单行整盒裂解段表（css-writing-modes-3 #bidi-box-model 切段判据）。
mod r5299_inline_slice_segment_tests;
/// R5320 ::first-line 首格式行 background-color 带（切片 2 bg-color 位，CSS2 §5.12.1）。
mod r5320_first_line_bg_tests;
/// R5321 作者 ::selection transparent/同值声明存储探针（css-pseudo-4 §highlight-cascading）。
mod r5321_selection_transparent_bg_tests;
/// R5322 pre 容器 `\n` 强制断行 strut（CSS Text 3 §5.2 / CSS2 §10.8.1）。
mod r5322_pre_newline_strut_tests;
/// R5341 椭圆圆角双轴解析（css-backgrounds-3 §5.1/§5.5，非方盒 50% 椭圆非胶囊）。
mod r5341_elliptic_radius;
/// R5365 scrollable overflow 传递遍历（abspos 逃逸 static 裁剪盒）+ 反向滚动轴真值表。
mod r5365_scroll_overflow_extent;
/// R5386 @property 注册初值在管线 var() 解析（css-properties-values-api-1 §2）。
mod r5386_registered_var_render_tests;
/// R5389 部分行选区分段绘制（css-pseudo-4 §highlight-painting：段内字形与
/// originating decoration 以 ::selection color 重绘；账平门/UA 回落/整行零触碰守卫）。
mod r5389_selection_partial_line_tests;
/// R5391 嵌套裁剪器携带矩形取交集（css-overflow-3：迟延 positioned 后代可视域 =
/// 沿途裁剪矩形组合；单裁剪器 None 分支/空交集零面积承载守卫）。
mod r5391_nested_clip_intersect_tests;
/// R5392 负 margin float earliest-fit 下探（CSS 2.1 §9.5.1：候选带高
/// max(margin 盒高, border 盒高)，负总 margin float 不再漏避让更早 float）。
mod r5392_negative_margin_float_tests;
/// R5394 纯原子行内盒行的 strut 行盒（CSS2 §10.8.1：strut 每行必参与，
/// va:bottom 原子盒底对齐扩展后行底；line-height:0 容器 R5303 域不回归）。
mod r5394_atomic_line_strut_tests;
mod r5428_viewport_scroll;
mod s10_hotlist_paint_tests;
mod ui_indicators;
mod visual;
mod visual_inline;
mod visual_part2;
mod visual_resize_scroll;

/// R5410：static flex item 负 z-index 下沉绘制（flex-item-z-ordering-002 锚 +
/// 非 flex 父 legacy 守卫）。
mod r5410_flex_item_neg_z_tests;
mod r5420_float_global_tree_order_tests;
/// R5467 缺陷 2¹⁹：viv 叶 paint IFC 断列深度不约束（标记集 → INFINITY 单列纵溢）。
mod r5467_viv_leaf_paint_glyphs;
/// R5472：floats flush 段逐容器 App E step4<step5 splice（draw_order 序钉子）。
mod r5472_float_app_e_insert_tests;
