//! inline 测试模块。

mod advanced;
mod advanced_float_tab;
mod basic;
mod display_none_leak;
mod edge_cases;
mod plaintext;
mod r1975_vertical_ifc_inf_probe;
mod r2156_inline_box_model_coherence;
mod r3701_inline_replaced_attr_finite_tests;
mod r3836_rtl_override_line_reversal;
mod r5101_path_b_oof_skip_tests;
mod r5102_oof_walk_prune_tests;
mod r5165_atomic_gl_no_break_tests;
mod r5229_word_separator_ws_tests;
mod r5235_nested_atomic_walk_signal_tests;
mod r5239_bidi_control_metering_probe;
mod r5240_first_word_float_fit_probe;
/// R5274 preserve 模式纯空白行盒计 line-height（CSS2 §9.2.1.1 preserved white space）。
mod r5274_preserved_ws_line_height_tests;
/// R5297 跨 inline 边界空白折叠（css-text-3 §4.1）：词尾随空白吞并后继前导空白。
mod r5297_ws_collapse_inline_boundary_tests;
/// R5298 混合 line-height 行盒 strut/基线行距（CSS2 §10.8.1 leading）。
mod r5298_mixed_lh_line_pitch_tests;
/// R5303 line-height:0 容器仅原子行 strut 围合（CSS2 §10.8.1 strut）。
mod r5303_lh0_atomic_strut_tests;
/// R5317 va:text-* 原子 margin box 围合 + 基线锚定 + img border-box 口径（CSS2 §10.8.1/§10.3.2）。
mod r5317_va_atom_line_box_tests;
/// R5323 纯空白 run 与前词尾随空格跨边界折叠（css-text-3 §4.1 phase-1）。
mod r5323_ws_seq_pure_run_collapse_tests;
/// R5324 行中 float 锚遇满溢行（剩余带宽 ≤ 0）降行锚定（CSS2 §9.5）。
mod r5324_float_line_overflow_descent_tests;
/// R5325 text-wrap: balance 断点重排（css-text-4 §text-wrap-balance）。
mod r5325_text_wrap_balance_tests;
/// R5342 line-clamp 整行置换行盒取 strut（css-overflow-4 §block-ellipsis）。
mod r5342_clamp_displaced_strut_tests;
mod r5402_ls_line_end_fit_tests;
mod r5404_first_line_lh_tests;
/// R5449 clamp 截断末保留行 hangable 尾随空格剪除（css-overflow-4 §block-ellipsis）。
mod r5449_clamp_hang_trim_tests;
/// R5450 clamp trim 清零 run x 折叠到剪除点（R5297 band 域幻影带收口）。
mod r5450_clamp_hang_x_collapse_tests;
/// R5451 clamp trim 后末保留行再对齐（ellipsis 计入对齐，css-overflow-4 §block-ellipsis）。
mod r5451_clamp_hang_realign_tests;

/// R5453：clamp realign ellipsis advance 度量源 = 容器 face（真面/estimate 分派），driving block-ellipsis-032。
mod r5453_clamp_ellipsis_container_font_tests;

/// k38363：line-break 档位行首禁断粘合（css-text-3 §5.3）。
mod k38363_lb_grade_forbid_tests;
/// R5454：clamp justify realign ellipsis 计入分配项（gap_count = kept_count）+ 线尾旗标，driving block-ellipsis-032 box3。
mod r5454_clamp_justify_ellipsis_item_tests;
/// R5469：fit 门断行新行首词放不下 float 缩短带下绕（CSS2 §9.5 rule 8，c5525-fltmrgn-000）。
mod r5469_postbreak_word_float_fit_probe;
/// R5515：img 原子基线 = margin box 底边（CSS2 §10.8.1，box-sizing-009 驱动）。
mod r5515_replaced_baseline_margin_edge_tests;
mod text_align;
mod text_indent;
mod vertical_bidi;

/// 外层 inline 右缘 margin 在末子为元素形态下的行内推进。
mod inline_outer_right_frame_tests;
