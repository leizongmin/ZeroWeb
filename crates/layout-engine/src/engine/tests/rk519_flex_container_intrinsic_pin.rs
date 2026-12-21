//! rk519 刀⑲ 探针（css-flexbox-1 §9.9.3 贡献＋§9.9.1.1 Ideal Algorithm）：flex 行容器
//! 主轴 intrinsic main size = 逐 item 贡献（max 内容 max/min-content 与 preferred 定值，
//! 非 growable cap／非 shrinkable floor 于 flex base，末钳显式 min/max——§4.5 automatic
//! minimum 不入 intrinsic 查询面），desired flex fraction（贡献−外 base）线内取最大，
//! item = base + 因子×fraction 再钳显式 min/max。定值 basis 不再直加——大 basis 向内容
//! 贡献收缩、小 basis 贡献被 cap 钳回。WPT flex-container-{max,min}-content-001 矩阵
//! 锚形（row 方向）。

/// 布局 inline HTML 并取指定 id 盒（视口 800×600；rk518 同构）。
fn rk519_box(html: &str, css: &str, id: &str) -> crate::types::LayoutBox {
    let doc = zero_dom::parse_html(html);
    let sheet = zero_css_parser::Parser::parse_stylesheet(css);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[sheet]);
    let mut engine = crate::engine::LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    let dom_id = doc.get_element_by_id(id).expect("目标元素应存在");
    find_box(&result.root, dom_id).expect("目标盒应存在")
}

fn find_box(root: &crate::types::LayoutBox, id: zero_dom::NodeId) -> Option<crate::types::LayoutBox> {
    let mut stack = vec![root.clone()];
    while let Some(b) = stack.pop() {
        if b.node_id == Some(id) {
            return Some(b);
        }
        stack.extend(b.children.iter().cloned());
    }
    None
}

/// 矩阵锚形：`.wrap` 100px 定宽内 float + `width:max-content` 的 flex 行容器，
/// item 内容 = 20px 定宽块（内容 20，水平 frame = padding 3×2 + border 2×2 = 10，
/// margin = 5×2 = 10）。贡献 = max(内容 max-content 30, preferred) 外加 margin 10。
fn rk519_row(flex_style: &str, row_width: &str) -> crate::types::LayoutBox {
    let html = format!(
        r#"<html><body><div class="wrap"><div id="t" class="row"><div class="item" style="{flex_style}"><div class="w"></div></div></div></div></body></html>"#
    );
    rk519_box(
        &html,
        &format!(
            r#".wrap {{ width: 100px; height: 100px; }}
.row {{ display: flex; flex-flow: row; float: left; width: {row_width}; }}
.item {{ margin: 5px; padding: 3px; border: 2px solid aqua; }}
.w {{ width: 20px; height: 10px; }}"#
        ),
        "t",
    )
}

fn rk519_row_max(flex_style: &str) -> crate::types::LayoutBox {
    rk519_row(flex_style, "max-content")
}

/// a. flex:auto → basis=auto(内容) → delta 0 冻结 → 容器 = 30+10 = 40。
#[test]
fn rk519_mc_flex_auto() {
    let t = rk519_row_max("flex: auto;");
    assert!(
        (t.width - 40.0).abs() < 0.5,
        "探针：flex:auto max-content 40，实测 {}",
        t.width
    );
}

/// b. flex:40px → basis 40 大于贡献 30：delta −20，frac = −20/(1×30 内基) = −2/3，
/// item 收缩到 40−20 = 20 内容 → 容器 = 30+10 = 40（§9.9.1.1 收缩臂，ref case 04 同形）。
#[test]
fn rk519_mc_flex_len_shrinks_to_contribution() {
    let t = rk519_row_max("flex: 40px;");
    assert!(
        (t.width - 40.0).abs() < 0.5,
        "探针：flex:40px 大 base 向贡献 30 收缩 → 容器 40，实测 {}",
        t.width
    );
}

/// c. flex:0 1 auto（不 grow）→ 同 a，40。
#[test]
fn rk519_mc_no_grow_auto() {
    let t = rk519_row_max("flex: 0 1 auto;");
    assert!(
        (t.width - 40.0).abs() < 0.5,
        "探针：flex:0 1 auto max-content 40，实测 {}",
        t.width
    );
}

/// d. flex:0 1 4px（grow 0 非 growable → §9.9.3 贡献 cap 于 flex base 14，无 §4.5
/// automatic minimum 地板——Chromium ref flex-container-max-content-001 case13 同形
/// 22 = base+margins）→ 容器 = 14+10 = 24。
#[test]
fn rk519_mc_grow0_caps_contribution_at_base() {
    let t = rk519_row_max("flex: 0 1 4px;");
    assert!(
        (t.width - 24.0).abs() < 0.5,
        "探针：非 growable cap 钳贡献于 base 14 → 容器 24，实测 {}",
        t.width
    );
}

/// e. flex:1 0 4px（可增）：delta +16，frac +16 → item = 14+16 = 30 → 容器 40
///（fraction 增长臂到达贡献，§9.9.1 注记例：grow ≥1 → 容器 = max-content 贡献）。
#[test]
fn rk519_mc_no_shrink_grows_to_contribution() {
    let t = rk519_row_max("flex: 1 0 4px;");
    assert!(
        (t.width - 40.0).abs() < 0.5,
        "探针：flex:1 0 4px 增长到贡献 30 → 容器 40，实测 {}",
        t.width
    );
}

/// f. flex:auto + width:30px → flex-basis:auto 时 width 接管 basis（css-flexbox-1
/// §flex-basis auto→main size）→ 贡献 = preferred 40 → 容器 = 40+10 = 50。
#[test]
fn rk519_mc_width_overrides_auto_basis() {
    let t = rk519_row_max("flex: auto; width: 30px;");
    assert!(
        (t.width - 50.0).abs() < 0.5,
        "探针：flex:auto+width:30px → basis 30 → 容器 50，实测 {}",
        t.width
    );
}

/// g. flex:60px + width:10px → basis 60 优先于 width 作 base；§9.9.3 贡献 = max(内容
/// max-content 30, pref 20) = 30（content-only 口径，声明宽不压制内容测量）→ delta
/// −40，frac = −40/60，item 收缩到 30 → 容器 40。
#[test]
fn rk519_mc_flex_basis_beats_width_but_shrinks() {
    let t = rk519_row_max("flex: 60px; width: 10px;");
    assert!(
        (t.width - 40.0).abs() < 0.5,
        "探针：flex:60px 大 base 收缩到贡献 30 → 容器 40，实测 {}",
        t.width
    );
}

/// h. flex:0 1 4px + min-width:12px → 显式 min 钳：冻结 base 14 → §10.4 地板 22
///（min 12 内容 + frame 10）→ 容器 = 22+10 = 32。
#[test]
fn rk519_mc_explicit_min_clamps_base() {
    let t = rk519_row_max("flex: 0 1 4px; min-width: 12px;");
    assert!(
        (t.width - 32.0).abs() < 0.5,
        "探针：min-width:12 地板 base → 容器 32，实测 {}",
        t.width
    );
}

/// i. flex:40px + max-width:20px → base 50 收缩臂到 30，§10.4 cap 30 → 容器 = 30+10 = 40。
#[test]
fn rk519_mc_explicit_max_clamps_shrunk() {
    let t = rk519_row_max("flex: 40px; max-width: 20px;");
    assert!(
        (t.width - 40.0).abs() < 0.5,
        "探针：max-width:20 cap 收缩后 item 30 → 容器 40，实测 {}",
        t.width
    );
}

/// j. 两个 item 求和：flex:20px ×2（均 delta 0 冻结）→ 容器 = (30+10)×2 = 80。
#[test]
fn rk519_mc_two_items_sum() {
    let html = r#"<html><body><div class="wrap"><div id="t" class="row"><div class="item" style="flex: 20px;"><div class="w"></div></div><div class="item" style="flex: 20px;"><div class="w"></div></div></div></div></body></html>"#;
    let t = rk519_box(
        html,
        r#".wrap { width: 100px; height: 100px; }
.row { display: flex; flex-flow: row; float: left; width: max-content; }
.item { margin: 5px; padding: 3px; border: 2px solid aqua; }
.w { width: 20px; height: 10px; }"#,
        "t",
    );
    assert!(
        (t.width - 80.0).abs() < 0.5,
        "探针：双 item Σ(30+10)=80，实测 {}",
        t.width
    );
}

/// k. min-content 测量分离（双 inline-block 20px 子：max-content = 40+frame 10 = 50，
/// min-content = 最宽子 20+frame = 30）：flex:auto item base = max-content 50（delta
/// −20 收缩臂）→ min 贡献 30 → 容器 = 30+10 = 40。单测环境 @font-face 不加载，
/// 文本宽度走回退字体不可锚定，故用定宽原子子分离（s376 实录）。
#[test]
fn rk519_mnc_inline_atom_min_content() {
    let html = r#"<html><body><div class="wrap"><div id="t" class="row"><div class="item"><span class="w"></span><span class="w"></span></div></div></div></body></html>"#;
    let t = rk519_box(
        html,
        r#".wrap { width: 100px; height: 100px; }
.row { display: flex; flex-flow: row; float: left; width: min-content; }
.item { margin: 5px; padding: 3px; border: 2px solid aqua; }
.w { display: inline-block; width: 20px; height: 10px; }"#,
        "t",
    );
    assert!(
        (t.width - 40.0).abs() < 0.5,
        "探针：min-content 贡献 30 → 容器 40，实测 {}",
        t.width
    );
}

/// l. 同形 max-content 对照：item 50 → 容器 60。k/l 分离证明 min_mode 线程化生效
///（旧近似 min=max 均 60）。
#[test]
fn rk519_mc_inline_atom_max_content() {
    let html = r#"<html><body><div class="wrap"><div id="t" class="row"><div class="item"><span class="w"></span><span class="w"></span></div></div></div></body></html>"#;
    let t = rk519_box(
        html,
        r#".wrap { width: 100px; height: 100px; }
.row { display: flex; flex-flow: row; float: left; width: max-content; }
.item { margin: 5px; padding: 3px; border: 2px solid aqua; }
.w { display: inline-block; width: 20px; height: 10px; }"#,
        "t",
    );
    assert!(
        (t.width - 60.0).abs() < 0.5,
        "探针：max-content 50 → 容器 60，实测 {}",
        t.width
    );
}
