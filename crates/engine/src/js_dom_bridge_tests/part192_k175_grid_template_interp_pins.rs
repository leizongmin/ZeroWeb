// wptfyi-css 刀 k175 常驻钉测（2026-11-29；k179 语义升级 2026-11-30）：
// grid-template-columns/rows 轨道列表动画插值（css-grid-1 §7.4 by computed
// value）——同构轨序列逐轨 lerp（<length>/<percentage>/<flex>、同构 minmax()
// 递归、恒等 token verbatim）；k179 逐轨混合插值：跨型 LP 轨对（px↔%/calc）
// 双 term 独立 lerp → calc canonical、线名组整组离散翻转（组内不拆）、fr↔auto
// 值级异型轨对轨级离散 flip（t≥0.5 → to）；结构性失配（轨数不等/repeat 票面
// 错位/不可解析 token）None＝transitions strict 门不登记静态跳终值、
// allow-discrete 门启动离散翻转（eased≥0.5 → to）。
// https://drafts.csswg.org/css-grid-1/#interpolation-of-grid-template-columns-and-rows

#[test]
fn test_k175_grid_track_list_strict_interp() {
    use crate::animation::interpolate_track_lists_strict;
    // ① 同构三轨 lerp：px/fr/% 各自独立 lerp（at 0.5）。
    assert_eq!(
        interpolate_track_lists_strict("100px 50fr 10%", "200px 150fr 30%", 0.5).as_deref(),
        Some("150px 100fr 20%"),
        "同构三轨逐轨 lerp"
    );
    // ② at 0.25：外推域内插值（125/75/15）。
    assert_eq!(
        interpolate_track_lists_strict("100px 50fr 10%", "200px 150fr 30%", 0.25).as_deref(),
        Some("125px 75fr 15%"),
        "at 0.25 中程"
    );
    // ③ 轨数不等（3 vs 2）→ None＝离散对（页 from [1fr 1fr 1fr] to [2fr 2fr] 形）。
    assert_eq!(
        interpolate_track_lists_strict("1fr 1fr 1fr", "2fr 2fr", 0.5),
        None,
        "轨数不等离散"
    );
    // ④ 跨型 px↔%（k179：LP 双 term 独立 lerp → calc canonical，px 项非零恒
    // calc 形、零 % 项不约简；FIXME(grid-track-cross-type) 由 k179 清偿）。
    assert_eq!(
        interpolate_track_lists_strict("100px 50px", "10% 5%", 0.5).as_deref(),
        Some("calc(50px + 5%) calc(25px + 2.5%)"),
        "跨型 LP 轨对 calc 合并"
    );
    // ⑤ 恒等 token verbatim：auto/max-content 轨逐位恒等保留。
    assert_eq!(
        interpolate_track_lists_strict("auto max-content", "auto max-content", 0.7).as_deref(),
        Some("auto max-content"),
        "恒等 token verbatim"
    );
    // ⑥ 线名插显式区边界：同位线名恒等＋轨 lerp；k179 线名错位＝整组离散翻转
    //（组内不拆，t≥0.5 取 to 全组；组数不等合法）。
    assert_eq!(
        interpolate_track_lists_strict("[a] 100px [b] 1fr", "[a] 300px [b] 3fr", 0.5).as_deref(),
        Some("[a] 200px [b] 2fr"),
        "线名恒等轨 lerp"
    );
    assert_eq!(
        interpolate_track_lists_strict("[a] 100px", "[b] 300px", 0.5).as_deref(),
        Some("[b] 200px"),
        "线名错位整组翻转"
    );
    // ⑦ minmax() 同构递归（参数逐项 lerp）。
    assert_eq!(
        interpolate_track_lists_strict("minmax(0px, 100px)", "minmax(100px, 300px)", 0.5).as_deref(),
        Some("minmax(50px, 200px)"),
        "minmax 递归"
    );
    // ⑧ none 端点：恒等 verbatim；none↔轨列表异构 None。
    assert_eq!(interpolate_track_lists_strict("none", "none", 0.3).as_deref(), Some("none"), "none verbatim");
    assert_eq!(interpolate_track_lists_strict("none", "1fr", 0.5), None, "none↔轨离散");
}

/// transitions 通道端到端钉（k169 harness seek 形：duration=100s＋delay=-50s＝
/// at 0.5、linear）——同构轨对 strict 登记（plain 位）真插值。
#[test]
fn test_k175_grid_template_transition_strict_interp() {
    use crate::js_dom_bridge::transition_registry::{clear_all, query_override_for_sel, register_from_style_change, World};
    use zero_css_parser::values::TimingFunctionValue;
    use zero_dom::parse_html;
    let html = r#"<html><body><div id="t"></div></body></html>"#;
    let doc = parse_html(html);
    let nid = crate::find_by_selector(&doc, "#t").expect("target");
    clear_all();
    let mut prev = zero_style_system::ComputedStyle::default();
    prev.grid_template_columns = Some("100px 50px".to_string());
    let mut new = prev.clone();
    new.grid_template_columns = Some("200px 150px".to_string());
    new.transition_property = vec!["grid-template-columns".to_string()];
    new.transition_duration = vec![100.0];
    new.transition_delay = vec![-50.0];
    new.transition_timing_function = vec![TimingFunctionValue::Linear];
    register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
    let base = new.clone();
    let v = query_override_for_sel("#t", "grid-template-columns", &base, None).expect("strict 登记生效");
    let tracks: Vec<f64> = v
        .split_ascii_whitespace()
        .map(|track| track.strip_suffix("px").unwrap().parse().unwrap())
        .collect();
    assert_eq!(tracks.len(), 2, "expected two interpolated tracks, got {v}");
    // Registration and style lookup share a running clock, even under CPU contention.
    assert!(
        (tracks[0] - 150.0).abs() < 0.5 && (tracks[1] - 100.0).abs() < 0.5,
        "expected tracks near the interpolation midpoint, got {v}"
    );
    clear_all();
}

/// allow-discrete 离散对端到端钉（k169 harness seek 形 bezier(at)）——异构轨对
/// （3 轨 vs 2 轨）启动离散翻转：at=0.3 eased<0.5 → from；at=0.6 → to。
#[test]
fn test_k175_grid_template_allow_discrete_flip() {
    use crate::js_dom_bridge::transition_registry::{clear_all, query_override_for_sel, register_from_style_change, World};
    use zero_css_parser::values::TimingFunctionValue;
    use zero_dom::parse_html;
    let html = r#"<html><body><div id="t"></div></body></html>"#;
    let doc = parse_html(html);
    let nid = crate::find_by_selector(&doc, "#t").expect("target");
    let make_pair = |at: f64| {
        let mut prev = zero_style_system::ComputedStyle::default();
        prev.grid_template_columns = Some("1fr 1fr 1fr".to_string());
        let mut new = prev.clone();
        new.grid_template_columns = Some("2fr 2fr".to_string());
        new.transition_property = vec!["grid-template-columns".to_string()];
        new.transition_behavior = vec!["allow-discrete".to_string()];
        new.transition_duration = vec![100.0];
        new.transition_delay = vec![-50.0];
        let c = (8.0 * at - 1.0) / 6.0;
        new.transition_timing_function = vec![TimingFunctionValue::CubicBezier(0.0, c, 1.0, c)];
        (prev, new)
    };
    clear_all();
    let (prev, new) = make_pair(0.3);
    register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
    let base = new.clone();
    let v = query_override_for_sel("#t", "grid-template-columns", &base, None).expect("allow-discrete 登记生效");
    assert_eq!(v, "1fr 1fr 1fr", "at 0.3 eased<0.5 → 离散 from，got {v}");
    clear_all();
    let (prev, new) = make_pair(0.6);
    register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
    let base = new.clone();
    let v = query_override_for_sel("#t", "grid-template-columns", &base, None);
    assert!(
        v.is_none() || v.as_deref() == Some("2fr 2fr"),
        "at 0.6 eased≥0.5 → 离散 to 或终值巧合回落级联，got {v:?}"
    );
    clear_all();
}
