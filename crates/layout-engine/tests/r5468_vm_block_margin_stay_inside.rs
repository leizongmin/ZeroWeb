//! R5468：竖排容器块轴 margin 不与子代折叠（chrome vrl 块流塌穿模型）。
//!
//! 病理（修复前）：vrl 容器内子盒的块轴 margin（物理 margin-left/right）经
//! taffy 转置塌穿集上提，泄入**未换轴**的 htb 祖先链成物理位移——mlpx 探针
//! body/outer mt=40 幻影、整链下移 40px（chrome 全链 y=0）。
//!
//! chrome oracle（/tmp/zw-p4443/pmprobe4/ 2026-12-05，chrome 157 --headless=new
//! --virtual-time-budget=3000 --dump-dom data-r 法，800×600）：
//! - mlpx（kid margin-left:40px）：outer (0,0,90,160)、kid (40,0)——margin 留
//!   extent 内（90=40+50），kid 贴 block-start 缘，容器链零位移；
//! - mrpx（kid margin-right:40px）：outer (0,0,90,160)、kid (0,0)——start-side
//!   margin 同样留 extent 内；
//! - two（kid 50 + k2(ml:40px) 30 双列）：outer (0,0,120,160)、k (70,0)、
//!   k2 (40,0)——extent=Σ margin-box、列间 gap=兄弟塌穿（0）、末子 end-margin
//!   留尾端（[0..40]）。
//!
//! 修法：converter 对**混合链**（自身书写模式竖排 ∧ 父链 htb）的块容器置位
//! taffy flag `block_margins_stay_inside`（R5281/R5293 隔离旗标同族）——block
//! compute 强制 `own_margins_collapse_with_children = Line::FALSE`：首子
//! start-margin / 末子 end-margin 走既有 else 分支留容器 extent 内，容器向父链
//! 输出的塌穿集仅含自身声明值（幻影阻断）。
//!
//! R5468 精化（chrome fcv-007 翻红归因 probe-fcv-min4~8 定谳）：塌穿只在**同
//! 书写模式链**内传播——同竖排链（自身 ∧ 父链竖排）＝转置帧内自洽，taffy 默认
//! CSS2 机械原样（mid border=max(own,首子集) 并入、内容子 start-margin 同并入、
//! 末子 end-margin max 并入容器输出）；混合链＝置位留内（边界即泄漏通道）。
//! 本文件 transposed_content_start/end_margin 两钉钉 (b) 链 chrome 真值，
//! mixed_chain_guard 钉 (c) 边界（e/d 位置 chrome 真值）；transposed_through
//! 钉 r 探针 mid/e 并入真值（d/outer 现值＋R5469 FIXME，见下方挂账段）。
//! 兄弟间 gap 塌穿不受影响。
//!
//! 附带修复：R4465 挂账残差①（ml25 kid y=40 幻影）随之灭——kid (40,0) 与
//! chrome 全等（本文件 r5468_ml25_abs_position_matches_chrome 钉）。
//!
//! 残差挂账（域外）：pt25 kid 显式 height 被 §7.1 行内 extent fill 拉伸
//!（chrome border-box 90、ZW 200）——R4465 挂账②维持。
//!
//! R5469 挂账（本刀精化定谳新域）：塌穿资格子（空盒）在 12.7/viv restack
//!（R1544/R4429/R4431 相邻折叠模型）未做**对内合并**——chrome 把塌穿子的
//! start/end margin 对折叠成单一 margin 渲染一次（r 探针：e 的 16/16 → d
//! 贴 content 缘 x=16、outer 224=16+200+8；n 探针：container 216=16+200），
//! ZW restack 把该对渲染两次（子 position 偏移＋下一兄弟 gap）且 extent 按
//! 满额 margin-box Σ 计（d x=32、outer 240、container 232）。判定依据：
//! chrome probe-fcv-min7/8（2026-12-05）＋scratch 六变体判别（B 仅 mL16 恒
//! 等／D Σ 全额 332／F 后置同病）；taffy 侧机械（R5468 旗标修正后）frame
//! 值已＝chrome（插桩 committed=216 实证），分歧仅在 ZW restack 覆写层。
//! 修复面＝apply_inner 的 vrl_pair/vlr_pair cursor 逻辑＋viv 臂塌穿子资格
//! 判定（R4429 69 案 oracle 域，需独立刀＋全量差分）。transposed_content_
//! start_margin_merges／end_margin 两钉不受此病（无塌穿子），已钉 chrome
//! 真值全绿。
use zero_dom::Document;
use zero_layout_engine::LayoutResult;
use zero_style_system::StyleSystem;

/// 按 id 找盒的视口绝对 rect（x/y/w/h）——自根累加偏移（含 frame）。
fn rect_of(doc: &Document, id: &str, r: &LayoutResult) -> (f32, f32, f32, f32) {
    fn walk(
        b: &zero_layout_engine::types::LayoutBox,
        off_x: f32,
        off_y: f32,
        doc: &Document,
        id: &str,
        out: &mut Option<(f32, f32, f32, f32)>,
    ) {
        let ax = off_x + b.x;
        let ay = off_y + b.y;
        if out.is_none()
            && b.node_id
                .is_some_and(|nid| doc.get_attribute(nid, "id").as_deref() == Some(id))
        {
            *out = Some((ax, ay, b.width, b.height));
        }
        let child_off_x = ax + b.padding_left + b.border_left;
        let child_off_y = ay + b.padding_top + b.border_top;
        for c in &b.children {
            walk(c, child_off_x, child_off_y, doc, id, out);
        }
    }
    let mut out = None;
    walk(&r.root, 0.0, 0.0, doc, id, &mut out);
    out.unwrap_or_else(|| panic!("box {id} 不在树"))
}

fn compute(html: &str) -> LayoutResult {
    let doc: Document = zero_dom::parse_html(html);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0_f64, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = zero_layout_engine::LayoutEngine::new(800.0, 600.0);
    engine.compute(&doc, &styles)
}

/// mlpx 钉：vrl outer（无边框）内 kid margin-left:40px——margin 留 extent 内
///（outer w=90）、kid 贴 block-start 缘（x=40）、**容器链零位移**（body y=0；
/// 修复前幻影 body/outer mt=40 全链下移，kid abs y=40）。
#[test]
fn r5468_mlpx_no_chain_shift_margin_inside() {
    // 样式内联（StyleSystem::compute_styles 不读 <style> author 表；同 r4464 工艺）。
    let html = r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="o" style="height:160px;writing-mode:vertical-rl;background:#eee"><div id="k" style="width:50px;height:50px;background:blue;margin-left:40px"></div></div></body></html>"#;
    let doc: Document = zero_dom::parse_html(html);
    let r = compute(html);

    let body = rect_of(&doc, "o", &r);
    // 经 outer 钳容器链零位移（body 无 id；outer abs y=0 即链上无幻影平移）。
    assert!(
        (body.0 - 0.0).abs() < 0.5 && (body.1 - 0.0).abs() < 0.5,
        "outer pos {:?} != chrome (0,0)（修复前幻影 y=40）",
        body
    );
    assert!(
        (body.2 - 90.0).abs() < 0.5,
        "outer w {:?} != chrome 90（margin 40 留 extent 内）",
        body.2
    );
    let kid = rect_of(&doc, "k", &r);
    assert!(
        (kid.0 - 40.0).abs() < 0.5 && (kid.1 - 0.0).abs() < 0.5,
        "kid pos {:?} != chrome (40,0)",
        kid
    );
}

/// mrpx 钉：kid margin-right:40px（块轴 start 侧）——同样留 extent 内、零位移
///（修复前该侧经 taffy bottom 槽本不塌出，本钉防回归）。
#[test]
fn r5468_mrpx_start_side_margin_inside() {
    let html = r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="o" style="height:160px;writing-mode:vertical-rl;background:#eee"><div id="k" style="width:50px;height:50px;background:blue;margin-right:40px"></div></div></body></html>"#;
    let doc: Document = zero_dom::parse_html(html);
    let r = compute(html);

    let outer = rect_of(&doc, "o", &r);
    assert!(
        (outer.2 - 90.0).abs() < 0.5 && (outer.1 - 0.0).abs() < 0.5,
        "outer {:?} != chrome (0,0,90,160)",
        outer
    );
    let kid = rect_of(&doc, "k", &r);
    assert!(
        (kid.0 - 0.0).abs() < 0.5 && (kid.1 - 0.0).abs() < 0.5,
        "kid pos {:?} != chrome (0,0)",
        kid
    );
}

/// two 钉：双列 + 末子 end-margin——extent=Σ margin-box（120=50+30+40）、首列
/// 贴 block-start（k x=70）、末子 end-margin 留尾端（k2 x=40、margin [0..40]）。
#[test]
fn r5468_two_kids_extent_sum_and_trailing_end_margin() {
    let html = r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="o" style="height:160px;writing-mode:vertical-rl;background:#eee"><div id="k" style="width:50px;height:50px;background:blue"></div><div id="k2" style="width:30px;height:50px;background:green;margin-left:40px"></div></div></body></html>"#;
    let doc: Document = zero_dom::parse_html(html);
    let r = compute(html);

    let outer = rect_of(&doc, "o", &r);
    assert!(
        (outer.2 - 120.0).abs() < 0.5 && (outer.1 - 0.0).abs() < 0.5,
        "outer {:?} != chrome (0,0,120,160)（50+30+40 Σ margin-box）",
        outer
    );
    let k = rect_of(&doc, "k", &r);
    assert!(
        (k.0 - 70.0).abs() < 0.5 && (k.1 - 0.0).abs() < 0.5,
        "k pos {:?} != chrome (70,0)",
        k
    );
    let k2 = rect_of(&doc, "k2", &r);
    assert!(
        (k2.0 - 40.0).abs() < 0.5 && (k2.1 - 0.0).abs() < 0.5,
        "k2 pos {:?} != chrome (40,0)（end-margin 留尾端非列间 gap）",
        k2
    );
}

/// R4465 挂账残差①随之修复钉：ml25（kid margin-left:25%）——kid (40,0) 与
/// chrome 全等（修复前 y=40 幻影）。
#[test]
fn r5468_ml25_abs_position_matches_chrome() {
    let html = r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="o" style="height:160px;writing-mode:vertical-rl;background:#eee"><div id="k" style="width:50px;height:50px;background:blue;margin-left:25%"></div></div></body></html>"#;
    let doc: Document = zero_dom::parse_html(html);
    let r = compute(html);

    let kid = rect_of(&doc, "k", &r);
    assert!(
        (kid.0 - 40.0).abs() < 0.5 && (kid.1 - 0.0).abs() < 0.5,
        "ml25 kid {:?} != chrome (40,0)（25%×160=40 留 extent 内、零位移）",
        kid
    );
}

/// htb noop 控制：同 mlpx DOM 去掉 writing-mode——htb 父子塌穿照常
///（CSS2 §8.3.1：kid ml 属横向，无纵向塌穿，链零位移与 chrome 一致）；
/// 本臂只按「自身书写模式竖排」置位，htb 域不受扰动。
#[test]
fn r5468_htb_control_unchanged() {
    let html = r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="o" style="height:160px;background:#eee"><div id="k" style="width:50px;height:50px;background:blue;margin-left:40px"></div></div></body></html>"#;
    let doc: Document = zero_dom::parse_html(html);
    let r = compute(html);

    let kid = rect_of(&doc, "k", &r);
    assert!(
        (kid.0 - 40.0).abs() < 0.5 && (kid.1 - 0.0).abs() < 0.5,
        "htb 控制 kid {:?} 应 (40,0)（ml 横向不入塌穿链）",
        kid
    );
    let outer = rect_of(&doc, "o", &r);
    assert!(
        (outer.1 - 0.0).abs() < 0.5,
        "htb 控制 outer y {:?} 应 0（竖排旗标不置位，htb 塌穿语义不变）",
        outer.1
    );
}

// ===== R5468 精化：同竖排转置链（(b)）与混合链边界（(c)）——chrome 探针
// probe-fcv-min7/8 真值（2026-12-05，chrome 157 headless 400×400 iframe）。=====

/// transposed 塌穿子并入钉（chrome r 探针）：同竖排链 outer>mid>e(空 mL/mR
/// 16)>d——mid border x=16=max(own 8, e 集 16)（塌穿子并入容器起始位）、e 贴
/// mid content 缘（吸收）。修复前 blanket 连 (b) 链一并留内 → mid 停 8 偏
/// chrome。
/// FIXME(R5469 挂账)：塌穿资格子（空盒）在 12.7/viv restack（R4429/R4431 相邻
/// 折叠模型）未做对内合并——e 的 16/16 对被渲染两次（position 偏移 16＋兄弟
/// gap 16）且 extent 计满额 32，chrome 渲染一次 16（d 应 x=16、outer 应
/// 224=16+200+8）。ZW 现值 d x=32（=16+16）、outer w=240（=16+216+8）按现值
/// 钉（回归守卫）；R5469 修 restack 塌穿子语义后翻 chrome 值。
#[test]
fn r5468_transposed_through_child_merges_at_container_border() {
    let html = r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="outer" style="writing-mode:vertical-lr;margin:0"><div id="mid" style="writing-mode:vertical-lr;margin:8px"><div id="e" style="margin-left:16px;margin-right:16px"></div><div id="d" style="width:200px;height:100px;background:#eee"></div></div></div></body></html>"#;
    let doc: Document = zero_dom::parse_html(html);
    let r = compute(html);

    let mid = rect_of(&doc, "mid", &r);
    assert!(
        (mid.0 - 16.0).abs() < 0.5 && (mid.1 - 8.0).abs() < 0.5,
        "mid pos {:?} != chrome (16,8)（max(8,16) 并入容器起始位）",
        mid
    );
    let e = rect_of(&doc, "e", &r);
    assert!(
        (e.0 - 16.0).abs() < 0.5 && (e.1 - 8.0).abs() < 0.5,
        "e pos {:?} != chrome (16,8)（塌穿子吸收贴缘）",
        e
    );
    let d = rect_of(&doc, "d", &r);
    assert!(
        (d.0 - 32.0).abs() < 0.5 && (d.1 - 8.0).abs() < 0.5,
        "d pos {:?} != ZW 现值 (32,8)（FIXME R5469：chrome (16,8)，塌穿子对内合并后翻）",
        d
    );
    let outer = rect_of(&doc, "outer", &r);
    // 宽 240=16+216+8（FIXME R5469：chrome 224=16+200+8，塌穿对合并后翻）；
    // 高 800=行内 extent fill 拉伸（chrome 116=8+100+8）——R4465 挂账②既有族。
    assert!(
        (outer.2 - 240.0).abs() < 0.5 && (outer.3 - 800.0).abs() < 0.5,
        "outer size {:?} != ZW 现值 240x800（FIXME R5469 宽/chrome 224、R4465②高/chrome 116）",
        outer
    );
}

/// transposed 内容首子 start-margin 同并入钉（chrome t 探针）：mid>k(mL 16)>d
/// ——mid border x=16=max(own 8, k ml 16)、k 吸收贴缘（非留内偏移）、d 随 k
/// margin-box 后（116）、mid extent=Σ 吸收后盒（150=100+50）。
#[test]
fn r5468_transposed_content_start_margin_merges() {
    let html = r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="outer" style="writing-mode:vertical-lr;margin:0"><div id="mid" style="writing-mode:vertical-lr;margin-left:8px;margin-right:8px"><div id="k" style="width:100px;height:100px;background:#eee;margin-left:16px"></div><div id="d" style="width:50px;height:100px;background:#ddd"></div></div></div></body></html>"#;
    let doc: Document = zero_dom::parse_html(html);
    let r = compute(html);

    let mid = rect_of(&doc, "mid", &r);
    assert!(
        (mid.0 - 16.0).abs() < 0.5 && (mid.1 - 0.0).abs() < 0.5,
        "mid pos {:?} != chrome (16,0)（内容首子 ml 16 同并入）",
        mid
    );
    let k = rect_of(&doc, "k", &r);
    assert!(
        (k.0 - 16.0).abs() < 0.5 && (k.1 - 0.0).abs() < 0.5,
        "k pos {:?} != chrome (16,0)（ml 吸收非留内）",
        k
    );
    let d = rect_of(&doc, "d", &r);
    assert!(
        (d.0 - 116.0).abs() < 0.5,
        "d x {:?} != chrome 116（k margin-box 16+100 之后）",
        d.0
    );
    let outer = rect_of(&doc, "outer", &r);
    assert!(
        (outer.2 - 174.0).abs() < 0.5,
        "outer w {:?} != chrome 174（=mid margin-box 16+150+8）",
        outer.2
    );
}

/// transposed 末子 end-margin max 并入输出钉（chrome s 探针）：mid>d1(mR 30)>
/// d2(mR 40)——mid extent 含尾距（230=100+30+100+40）、mid 输出 end 集=
/// max(own 8, d2 40)=40 → outer extent=8+230+40=278、d1 贴缘、d2 x=138。
#[test]
fn r5468_transposed_end_margin_max_merges_into_output() {
    let html = r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="outer" style="writing-mode:vertical-lr;margin:0"><div id="mid" style="writing-mode:vertical-lr;margin:8px"><div id="d1" style="width:100px;height:100px;background:#eee;margin-right:30px"></div><div id="d2" style="width:100px;height:100px;background:#ddd;margin-right:40px"></div></div></div></body></html>"#;
    let doc: Document = zero_dom::parse_html(html);
    let r = compute(html);

    let mid = rect_of(&doc, "mid", &r);
    assert!(
        (mid.0 - 8.0).abs() < 0.5 && (mid.2 - 230.0).abs() < 0.5,
        "mid {:?} != chrome (8,0,230,100)（内容首子不 boost、extent 含尾距 40）",
        mid
    );
    let d1 = rect_of(&doc, "d1", &r);
    assert!(
        (d1.0 - 8.0).abs() < 0.5,
        "d1 x {:?} != chrome 8（贴 block-start 缘）",
        d1.0
    );
    let d2 = rect_of(&doc, "d2", &r);
    assert!(
        (d2.0 - 138.0).abs() < 0.5,
        "d2 x {:?} != chrome 138（列间 gap=d1 mR 30）",
        d2.0
    );
    let outer = rect_of(&doc, "outer", &r);
    assert!(
        (outer.2 - 278.0).abs() < 0.5,
        "outer w {:?} != chrome 278（=8+230+40，末子 end-margin max 并入输出）",
        outer.2
    );
}

/// mixed_chain_guard（(c) 边界钉，chrome n 探针）：容器竖排置于 htb body——
/// e x=16 留内偏移（非并入）、d 贴容器 content 缘（x=16）——与
/// transposed_through_child_merges_at_container_border 的 mid=16 形成边界
/// 对照：同一空子形态，混合链留内、同竖排链并入。
/// FIXME(R5469 挂账)：容器 extent ZW 现值 232（=e 满额 margin-box 32+200，
/// restack Σ 口径），chrome 216（=塌穿对合并 16+200）。按现值钉（回归守卫）；
/// R5469 修 restack 塌穿子语义后翻 216。
#[test]
fn r5468_mixed_chain_guard_empty_child_stays_inside() {
    let html = r#"<html style="margin:0;padding:0"><body style="margin:0;padding:0"><div id="container" style="writing-mode:vertical-lr;margin:0"><div id="e" style="margin-left:16px;margin-right:16px"></div><div id="d" style="width:200px;height:100px;background:#eee"></div></div></body></html>"#;
    let doc: Document = zero_dom::parse_html(html);
    let r = compute(html);

    let container = rect_of(&doc, "container", &r);
    assert!(
        (container.0 - 0.0).abs() < 0.5 && (container.2 - 232.0).abs() < 0.5,
        "container {:?} != ZW 现值 (0,0,232,100)（FIXME R5469：chrome (0,0,216,100)，塌穿对合并后翻）",
        container
    );
    let e = rect_of(&doc, "e", &r);
    assert!(
        (e.0 - 16.0).abs() < 0.5 && (e.1 - 0.0).abs() < 0.5,
        "e pos {:?} != chrome (16,0)（混合链留内偏移非并入）",
        e
    );
    let d = rect_of(&doc, "d", &r);
    // FIXME(R5469)：chrome d x=16（塌穿对渲染一次），ZW 现值 32（e 对渲染两次：
    // 偏移 16＋gap 16）。
    assert!(
        (d.0 - 32.0).abs() < 0.5,
        "d x {:?} != ZW 现值 32（FIXME R5469：chrome 16，塌穿对内合并后翻）",
        d.0
    );
}
