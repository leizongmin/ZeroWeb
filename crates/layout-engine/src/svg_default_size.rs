//! R4000（css-sizing-3 §intrinsic-sizes + SVG2 sizing + csswg #1801581）：
//! inline `<svg>`（非 outermost，HTML 文档内嵌）的 default object size 三件套。
//!
//! chromium 110 / Safari 16.4 实证语义（svg-intrinsic-size-006 案内注释 + 005）：
//! - **max-content 贡献**（intrinsic width）：无 abs width（attr/CSS）时——
//!   viewBox/CSS-ar-only → **0**；width %（attr/CSS）→ **300**；完全无来源 → **300**。
//! - **used size**：width auto（无 attr/CSS 宽）时——viewBox/ar-only → **0×0**；
//!   完全无来源 → **300×150**。width % 时 height 落 default **150** 且**不**与
//!   viewBox 比复合（006 ref：div 300 宽、svg 10%×150，绿色来自 div 背景）。
//!
//! R3935 警告遵从：默认尺寸**不走** attr 双 Some definite 路径——attr abs 值仍走
//! R1683/attr 既有路径；本模块只在 attr/CSS 均无 abs 值的分支给 default。
//!
//! kill-switch `ZW_SVG_DEFAULT_SIZE=0`。

use zero_css_parser::values::LengthValue;
use zero_dom::ElementData;
use zero_style_system::ComputedStyle;

/// CSS 默认对象尺寸（css-sizing-3 §5.1.1：300px × 150px）。
pub(crate) const SVG_DEFAULT_W: f32 = 300.0;
pub(crate) const SVG_DEFAULT_H: f32 = 150.0;

/// inline `<svg>` 的 max-content 宽度贡献（css-sizing-3 intrinsic width）。
///
/// 返回 `None` = 走既有 abs width 路径（attr/CSS abs——调用方按既有逻辑解析）。
pub(crate) fn svg_max_content_contribution(elem: &ElementData, style: &ComputedStyle) -> Option<f32> {
    if std::env::var("ZW_SVG_DEFAULT_SIZE").as_deref() == Ok("0") {
        return None;
    }
    let attr_w = elem.get_attribute("width");
    // 0 值 = 存在的 abs 声明（R34xx 零维语义），非「缺失」。
    let attr_abs_w = attr_w.as_deref().and_then(parse_attr_abs);
    let css_abs_w = matches!(style.width, LengthValue::Px(v) if v.is_finite() && v >= 0.0);
    // 既有 abs 路径优先——不动。
    if attr_abs_w.is_some() || css_abs_w {
        return None;
    }
    // (c) width 来源为百分比（attr 或 CSS，± 比例/viewBox）→ default 300
    //（chromium 006：% 宽 div 均 300 宽，比不改变贡献）。
    let width_pct =
        matches!(style.width, LengthValue::Percentage(_)) || attr_w.as_deref().is_some_and(|s| s.trim().ends_with('%'));
    if width_pct {
        return Some(SVG_DEFAULT_W);
    }
    // (a) viewBox / CSS aspect-ratio-only（无任何 width 来源）→ 0。
    if svg_has_ratio_source(elem, style) {
        return Some(0.0);
    }
    // (b) 完全无来源 → default 300。
    Some(SVG_DEFAULT_W)
}

/// inline `<svg>` 的 used size 补全（width auto 或 width % 时的 height/全尺寸语义）。
///
/// `content_bbox` = R4090 content bbox（`svg_content_bbox` 对子形状的并集；None = 不可
/// 计算，调用方传 None 即可）。
///
/// 返回 `Some((w, h))` = 应写入 taffy 的 definite 尺寸；`None` = 走既有路径。
/// width % 时不返回宽度（taffy 对 CB 已定时自行解析 %），仅由调用方钳 height。
pub(crate) fn svg_default_used_size(
    elem: &ElementData,
    style: &ComputedStyle,
    content_bbox: Option<(f32, f32)>,
) -> Option<(Option<f32>, f32)> {
    if std::env::var("ZW_SVG_DEFAULT_SIZE").as_deref() == Ok("0") {
        return None;
    }
    let attr_w = elem.get_attribute("width");
    let attr_h = elem.get_attribute("height");
    // 0 值 = 存在的 abs 声明（R34xx 零维语义），非「缺失」。
    let parse_abs = |v: &Option<String>| v.as_deref().and_then(parse_attr_abs);
    let css_abs = |v: &LengthValue| matches!(v, LengthValue::Px(x) if x.is_finite() && *x >= 0.0);
    // R4000b（csswg #6286）：attr height=0（退化比标记）+ attr width abs → 比退回
    // viewBox 推导（used = w × viewBox ratio）。
    if let Some(aw) = parse_abs(&attr_w)
        && attr_h.as_deref().map(str::trim) == Some("0")
        && let Some(ratio) = svg_ratio_value(elem, style)
    {
        return Some((Some(aw), aw / ratio));
    }
    // 既有 abs 路径（attr/CSS 任一 abs）优先——不动。
    // R4091 例外臂（重试）：宽无来源 + 高有 abs 来源（attr_h 或 CSS Px h）→
    // used = (min(bbox_w, 300), 显式高)。显式高优先级 = **CSS Px > attr abs**
    //（级联序：-003 CSS h=100 → 100 而非 attr 50；-009 CSS h 缺 → attr 300）。
    // abspos 门 = 显式 position 检查（R4016 校准纯 default + R3935 inset 方程保护）。
    let is_abspos = !matches!(style.position, zero_css_parser::values::PositionValue::Static);
    // margin auto 门（CSS2 §10.3.2：inline replaced 的 auto margin used = 0）——definite
    // 双尺寸 + auto margin 会触发 ZW IFC 对 atomic inline 的中心化 x 偏移（-003 首版 44px
    // 实测）；auto margin 形态交旧路径（rect 泄漏宽恰好 = content bbox，-003 基线绿）。
    // R5319 例外：float 侧放行——float 不走 IFC 中心化（converter 已按 §10.3.2
    // float-replaced-width 把 float 的 auto margin 解析为 used 0），而旧路径在 float
    // 语境塌 0：无定宽 svg 落 taffy R5308 MAX_CONTENT 臂测宽 0 → 整盒消失
    //（float-replaced-width-007/008：float svg + margin auto + height attr 只剩 border）。
    // kill-switch `ZW_SVG_FLOAT_MARGIN_AUTO=0` 回退（本函数已按调用点逐案读
    // `ZW_SVG_DEFAULT_SIZE`，同口径不缓存）。
    let is_floated = !matches!(style.float, zero_css_parser::values::FloatValue::None)
        && std::env::var("ZW_SVG_FLOAT_MARGIN_AUTO").as_deref() != Ok("0");
    let no_auto_margin = is_floated
        || (!matches!(style.margin_left, LengthValue::Auto) && !matches!(style.margin_right, LengthValue::Auto));
    if !is_abspos && no_auto_margin && attr_w.is_none() && matches!(style.width, LengthValue::Auto) {
        let explicit_h = match &style.height {
            LengthValue::Px(v) if v.is_finite() && *v >= 0.0 => Some(*v as f32),
            _ => parse_abs(&attr_h),
        };
        if let Some(ah) = explicit_h {
            // CSS2 §10.3.2 / CSS Sizing 4 §5.1 (https://drafts.csswg.org/css-sizing-4/#aspect-ratio):
            // width:auto + 显式 height + 有效固有/CSS 宽高比（非 contain:size）时，
            // used width = height * ratio（与下方 R5367 width-only 臂对称；replaced-element-001/007/010）。
            let ratio = if style.contain.has_size() {
                None
            } else if style.aspect_ratio_auto {
                svg_viewbox_ratio(elem).or_else(|| svg_ratio_value(elem, style))
            } else {
                svg_ratio_value(elem, style)
            };
            let w = match ratio {
                Some(r) if r.is_finite() && r > 0.0 => ah * r,
                _ => {
                    let (bw, _) = content_bbox.unwrap_or((SVG_DEFAULT_W, SVG_DEFAULT_H));
                    bw.min(SVG_DEFAULT_W)
                }
            };
            return Some((Some(w), ah));
        }
    }
    if parse_abs(&attr_w).is_some() || parse_abs(&attr_h).is_some() || css_abs(&style.width) || css_abs(&style.height) {
        // R5367（CSS2 §10.6.2 inline/float replaced used height + css-sizing-3
        // default object size）：宽有 abs 来源、高**全无来源**（attr/CSS 均无）的
        // width-only 形态——旧 abs 早退交既有路径后 height auto 无内容贡献塌 0
        //（`<svg width="150">` 实测 150×0；chromium 150×150）。高回退：
        //   有比（viewBox/CSS ar；attr 单边不立比，R5196）→ w/ratio 比转移
        //（§10.6.2 height auto + ratio + width 非 auto → width/ratio）；
        //   无比 → default object size 高 150。
        // R4000b attr height=0 退化比形态已在其前处理，不进本臂。
        // contain:size 让路（css-contain-1 §3.1：size containment 下 replaced 的固有
        // 尺寸按空内容计——viewBox 比转移与 default 150 都是固有输入，回退 0 + padding
        // 才是正确 used；contain-size-replaced-002 回归实证）。
        let height_absent = attr_h.is_none() && matches!(style.height, LengthValue::Auto) && !style.contain.has_size();
        if height_absent && let Some(aw) = parse_abs(&attr_w).or_else(|| css_abs_value(&style.width)) {
            // R4161 同语义：`aspect-ratio: auto <ratio>` 时 replaced 自然比（viewBox）
            // 优先于声明比——css-sizing-4 auto 语义下声明比不得遮蔽固有比，无比回落
            // 声明（svg_ratio_value 的 attr 对/声明序不变）。r3997_ifc_ar_transfer pin。
            let ratio = if style.aspect_ratio_auto {
                svg_viewbox_ratio(elem).or_else(|| svg_ratio_value(elem, style))
            } else {
                svg_ratio_value(elem, style)
            };
            let h = match ratio {
                Some(r) if r.is_finite() && r > 0.0 => aw / r,
                _ => SVG_DEFAULT_H,
            };
            return Some((Some(aw), h));
        }
        return None;
    }
    let width_pct =
        matches!(style.width, LengthValue::Percentage(_)) || attr_w.as_deref().is_some_and(|s| s.trim().ends_with('%'));
    // (a) viewBox / CSS-ar-only，width auto → **隐式 width:100%**（SVG 根缺省
    // width/height = 100%，chromium：body 块流 definite 宽下 fills、max-content
    // 语境贡献 0——与 (c) 同一条 % 路径）。R4002 勘察统一：(a) 与 (c) 同语义，
    // 006 max-content=0 由 contribution 谓词承载（intrinsic_sizing），used size
    // 走 % 解析 + 比推高（aspect-ratio-intrinsic-size-007 ref：viewBox 2:1 svg
    // 在 body → 784×392）。
    if !width_pct && svg_has_ratio_source(elem, style) {
        let ratio = svg_ratio_value(elem, style);
        return Some((None, -ratio.unwrap_or(SVG_DEFAULT_H)));
    }
    // (c) width %：高度由解析宽 × 比推导（viewBox/ar），无比 → default 150。
    //（006 ref：% 宽 div 高度 ≠ 150——比随解析宽生效；宽 % 解析归调用方容器语境。
    //  以 `h < 0` 承载比信号：|h| = ratio，调用方解析宽后 h_used = w_resolved / ratio。）
    if width_pct {
        let ratio = svg_ratio_value(elem, style);
        return Some((None, -ratio.unwrap_or(SVG_DEFAULT_H)));
    }
    // (b) R4090 统一规则（R4089-N chromium 5/5 数据点归约）：natural = content bbox，
    // used = **per-axis min(natural, default object size)**，显式高覆盖 h 轴：
    //   w = min(bbox_w, 300)；h = 显式高（CSS Px/attr abs）? 显式 : min(bbox_h, 150)。
    // bbox 不可计算（空 svg / 复杂子树）→ 旧 default 300×150（= clamp 空集退化）。
    // css-images-3 §5.1.1：default object size 对 natural 的钳制即此 per-axis min。
    // **abspos 不参与 bbox 钳制**（R4016 chromium 校准：abspos 无尺寸 svg = 纯 default
    // 300×150——§10.3.8 shrink-to-fit 面无 bbox 语义；校准单测 r4016_abspos_svg_default_size）。
    let is_abspos = !matches!(style.position, zero_css_parser::values::PositionValue::Static);
    let (bw, bh) = if is_abspos {
        (SVG_DEFAULT_W, SVG_DEFAULT_H)
    } else {
        content_bbox.unwrap_or((SVG_DEFAULT_W, SVG_DEFAULT_H))
    };
    let w = bw.min(SVG_DEFAULT_W);
    // 显式高：attr abs（parse_abs 已证 None——上方 abs 早退拦了双 Some……此处 attr_h abs
    // 存在但 attr_w 缺失的情形走不到（line:abs 早退 return None），故此臂只接 CSS Px 高
    // ——但 css_abs 早退同样拦了。保守再取一次 attr abs（与 -009 形态一致：attr h=300、
    // attr w 缺失不触发早退……attr h abs 在早退条件里成立会 return None）。
    // 实际可达形态：attr h 缺失或 % + CSS height auto/%。attr % 高 → default/比臂未覆盖，
    // 显式高 = None。
    let explicit_h = parse_abs(&attr_h).or_else(|| css_abs_value(&style.height));
    let h = match explicit_h {
        Some(v) => v,
        None => bh.min(SVG_DEFAULT_H),
    };
    Some((Some(w), h))
}

/// R4088 遗留 helper（css_abs 提取）：Px 有限非负 → f32。
fn css_abs_value(v: &LengthValue) -> Option<f32> {
    match v {
        LengthValue::Px(x) if x.is_finite() && *x >= 0.0 => Some(*x as f32),
        _ => None,
    }
}

/// R4018：svg 的 **百分比 attr 固有高**（`height="50%"` → Some(50.0)；无 % 高 → None）。
///
/// 与 [`svg_attr_intrinsic_height`] 互补：该函数只解析 abs（px）值，% 落 None；
/// 本函数只解析 % 值。css-sizing/SVG2：百分比 attr 是存在的声明（非缺失），used =
/// % × 包含块高（abspos 语境 = 最近 positioned 祖先 padding-box）。仅 attr 来源
///（CSS height 的 % 归 converter/taffy CB 解析既有路径，不在此处理）。
pub(crate) fn svg_attr_percentage_height(node_id: zero_dom::NodeId, doc: &zero_dom::Document) -> Option<f32> {
    let node = doc.get(node_id)?;
    let zero_dom::NodeKind::Element(elem) = &node.kind else {
        return None;
    };
    if elem.local_name() != "svg" {
        return None;
    }
    let h = elem.get_attribute("height")?;
    let t = h.trim();
    if !t.ends_with('%') {
        return None;
    }
    let pct: f32 = t.trim_end_matches('%').parse().ok()?;
    pct.is_finite().then_some(pct)
}

/// svg 的有效比例值（CSS aspect-ratio → viewBox w/h → attr width/height 之比）。
pub(crate) fn svg_ratio_value(elem: &ElementData, style: &ComputedStyle) -> Option<f32> {
    if let Some(r) = style.aspect_ratio.filter(|r| r.is_finite() && *r > 0.0) {
        return Some(r);
    }
    if let Some(r) = svg_viewbox_ratio(elem) {
        return Some(r);
    }
    if elem
        .get_attribute("viewBox")
        .or_else(|| elem.get_attribute("viewbox"))
        .is_some()
    {
        // viewBox 在场但非法（非 4 数 / 非正维）→ 比不立且不回退 attr 对
        //（保持原序：viewBox 臂 fail-closed）。
        return None;
    }
    // R5196 无 viewBox：attr width/height 双在场（均非 %）→ 固有比 = attr 值之比。
    // % attr 对不产比（css-sizing-3 §intrinsic sizes：% 在内在尺寸贡献中按 auto
    // 处理，比率随之不立——svg-intrinsic-size-005：attr %/% 有比而 CSS %/% 无比
    // 会在 max-content 容器内两侧失配；bugzilla 1790167 同结论）。
    let pw = parse_ratio_dim(elem.get_attribute("width")?)?;
    let ph = parse_ratio_dim(elem.get_attribute("height")?)?;
    (pw > 0.0 && ph > 0.0).then_some(pw / ph)
}

/// viewBox 属性的自然比（w/h，非法/缺省 → None）。R4161/R5367 共用解析。
fn svg_viewbox_ratio(elem: &ElementData) -> Option<f32> {
    let vb = elem
        .get_attribute("viewBox")
        .or_else(|| elem.get_attribute("viewbox"))?;
    let nums: Vec<&str> = vb.split([' ', ',']).filter(|t| !t.is_empty()).collect();
    if nums.len() == 4
        && let (Ok(vw), Ok(vh)) = (nums[2].parse::<f32>(), nums[3].parse::<f32>())
        && vh > 0.0
        && vw > 0.0
    {
        return Some(vw / vh);
    }
    None
}

/// attr 尺寸值按比率语义解析：无单位数 / px（% 拒绝——见上 R5196 注）。
fn parse_ratio_dim(v: String) -> Option<f32> {
    let t = v.trim();
    if t.ends_with('%') {
        return None;
    }
    let t = t.strip_suffix("px").unwrap_or(t);
    t.parse::<f32>().ok().filter(|n| n.is_finite())
}

/// SVG 尺寸 attr 值解析：剥离 `px` 后缀后按 f32（SVG2 允许 px 单位；% 由调用方分支）。
fn parse_attr_abs(v: &str) -> Option<f32> {
    let t = v.trim();
    if t.is_empty() || t.ends_with('%') {
        return None;
    }
    let t = t.strip_suffix("px").unwrap_or(t);
    t.parse::<f32>().ok().filter(|n| n.is_finite())
}

/// R4016：svg 的 attr/CSS 绝对固有高（height attr px 值 → CSS Px → None）。
///
/// R3929 replaced-collapse h 臂的固有高来源——`<svg height="50">`（仅 attr 高）的
/// abspos 盒塌 0 时，高应回填固有 50 而非 default 150（009/023/030：used h=50）。
/// 与 [`svg_default_used_size`] 的「attr/CSS abs 走既有路径」语义一致：本 helper 只
/// 读取不参与 gate，% 高（50%）不在此解析（CB 链归深域，返回 None 落 default 150）。
pub(crate) fn svg_attr_intrinsic_height(
    node_id: Option<zero_dom::NodeId>,
    doc: &zero_dom::Document,
    style: &ComputedStyle,
) -> Option<f32> {
    let id = node_id?;
    let node = doc.get(id)?;
    let zero_dom::NodeKind::Element(elem) = &node.kind else {
        return None;
    };
    if elem.local_name() != "svg" {
        return None;
    }
    if let Some(h) = elem.get_attribute("height").as_deref().and_then(parse_attr_abs) {
        return Some(h.max(0.0));
    }
    if let LengthValue::Px(v) = style.height {
        if v.is_finite() && v >= 0.0 {
            return Some(v as f32);
        }
    }
    None
}

/// svg 是否有比例来源（viewBox 或 CSS aspect-ratio）。
fn svg_has_ratio_source(elem: &ElementData, style: &ComputedStyle) -> bool {
    if style.aspect_ratio.is_some() {
        return true;
    }
    elem.get_attribute("viewBox")
        .or_else(|| elem.get_attribute("viewbox"))
        .is_some_and(|vb| {
            let nums: Vec<&str> = vb.split([' ', ',']).filter(|t| !t.is_empty()).collect();
            nums.len() == 4
                && nums
                    .iter()
                    .all(|n| n.parse::<f32>().map(|v| v.is_finite()).unwrap_or(false))
        })
}

/// R4090（SVG2 intrinsic sizing 专项，R4089-N 归约规则）：svg **content bbox** 计算。
///
/// 接收直接子元素 `(tag, ElementData)` 列表（调用方从 Document 遍历），求几何并集
///（SVG 用户单位）：
/// - rect：x/y（默认 0）+ width/height
/// - circle：cx/cy（默认 0）± r
/// - ellipse：cx/cy ± rx/ry
/// - line：x1/y1/x2/y2
///
/// 嵌套 `<g>`/text/path 等不可计算形状 → None 回退既有路径；形状缺关键 attr → None
/// ——宁缺勿错。返回 `(width, height)`（bbox 尺寸，非坐标）。
pub(crate) fn svg_content_bbox(children: &[(&str, &ElementData)]) -> Option<(f32, f32)> {
    let mut min_x = f32::MAX;
    let mut min_y = f32::MAX;
    let mut max_x = f32::MIN;
    let mut max_y = f32::MIN;
    let num = |e: &ElementData, name: &str, dflt: f32| -> Option<f32> {
        match e.get_attribute(name) {
            Some(v) => v.trim().parse::<f32>().ok().filter(|n| n.is_finite()),
            None => Some(dflt),
        }
    };
    let mut any_shape = false;
    for (tag, e) in children {
        match *tag {
            "rect" => {
                let x = num(e, "x", 0.0)?;
                let y = num(e, "y", 0.0)?;
                let w = e.get_attribute("width").and_then(|v| v.trim().parse::<f32>().ok())?;
                let h = e.get_attribute("height").and_then(|v| v.trim().parse::<f32>().ok())?;
                if !w.is_finite() || !h.is_finite() {
                    return None;
                }
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x + w);
                max_y = max_y.max(y + h);
                any_shape = true;
            }
            "circle" => {
                let cx = num(e, "cx", 0.0)?;
                let cy = num(e, "cy", 0.0)?;
                let r = e.get_attribute("r").and_then(|v| v.trim().parse::<f32>().ok())?;
                if !r.is_finite() {
                    return None;
                }
                min_x = min_x.min(cx - r);
                min_y = min_y.min(cy - r);
                max_x = max_x.max(cx + r);
                max_y = max_y.max(cy + r);
                any_shape = true;
            }
            "ellipse" => {
                let cx = num(e, "cx", 0.0)?;
                let cy = num(e, "cy", 0.0)?;
                let rx = e.get_attribute("rx").and_then(|v| v.trim().parse::<f32>().ok())?;
                let ry = e.get_attribute("ry").and_then(|v| v.trim().parse::<f32>().ok())?;
                if !rx.is_finite() || !ry.is_finite() {
                    return None;
                }
                min_x = min_x.min(cx - rx);
                min_y = min_y.min(cy - ry);
                max_x = max_x.max(cx + rx);
                max_y = max_y.max(cy + ry);
                any_shape = true;
            }
            "line" => {
                let x1 = num(e, "x1", 0.0)?;
                let y1 = num(e, "y1", 0.0)?;
                let x2 = num(e, "x2", 0.0)?;
                let y2 = num(e, "y2", 0.0)?;
                min_x = min_x.min(x1.min(x2));
                min_y = min_y.min(y1.min(y2));
                max_x = max_x.max(x1.max(x2));
                max_y = max_y.max(y1.max(y2));
                any_shape = true;
            }
            _ => return None,
        }
    }
    (any_shape && max_x > min_x && max_y > min_y).then_some((max_x - min_x, max_y - min_y))
}

#[cfg(test)]
mod tests {
    use super::*;
    use zero_css_parser::Parser;

    fn setup(html: &str, css: &str) -> (ElementData, ComputedStyle) {
        let doc = zero_dom::parse_html(html);
        let svg_id = doc.get_elements_by_tag_name("svg").into_iter().next().expect("svg");
        let sheet = Parser::parse_stylesheet(css);
        let mut sys = zero_style_system::StyleSystem::new();
        sys.set_viewport(800.0, 600.0);
        let styles = sys.compute_styles(&doc, &[sheet]);
        let node = doc.get(svg_id).expect("node");
        match &node.kind {
            zero_dom::NodeKind::Element(e) => (e.clone(), styles.get(&svg_id).cloned().expect("style")),
            _ => unreachable!(),
        }
    }

    /// (a) viewBox-only → max-content 贡献 0；used = 隐式 width:100%（负值比
    /// 信号，taffy/IFC 对容器解析——R4002 勘察：body 块流 fills、max-content 0）。
    #[test]
    fn viewbox_only_contributes_zero() {
        let (elem, style) = setup(r#"<html><body><svg viewBox="0 0 1 1"></svg></body></html>"#, "");
        assert_eq!(svg_max_content_contribution(&elem, &style), Some(0.0));
        let (dw, dh) = svg_default_used_size(&elem, &style, None).expect("used");
        assert_eq!(dw, None, "ratio-only = 隐式 100% 宽，交容器解析");
        assert!(dh < 0.0, "负值承载比信号：{dh}");
    }

    /// (b) 完全无尺寸来源 → 贡献 300，used 300×150。
    #[test]
    fn no_dims_get_default_object_size() {
        let (elem, style) = setup(r#"<html><body><svg></svg></body></html>"#, "");
        assert_eq!(svg_max_content_contribution(&elem, &style), Some(300.0));
        assert_eq!(svg_default_used_size(&elem, &style, None), Some((Some(300.0), 150.0)));
    }

    /// (c) width %（attr/CSS）→ 贡献 300；used 高 = 比信号（负值承载）或 default。
    #[test]
    fn percent_width_contributes_default() {
        let (elem, style) = setup(
            r#"<html><body><svg width="10%" viewBox="0 0 1 1"></svg></body></html>"#,
            "",
        );
        assert_eq!(svg_max_content_contribution(&elem, &style), Some(300.0));
        let (dw, dh) = svg_default_used_size(&elem, &style, None).expect("used");
        assert_eq!(dw, None, "% 宽交 taffy/容器解析");
        assert!(dh < 0.0, "% 宽 + viewBox → 负值比信号：{dh}");
    }

    /// attr/CSS abs 值 → None（走既有路径，不干预）。
    #[test]
    fn abs_dims_take_existing_path() {
        let (elem, style) = setup(r#"<html><body><svg width="100" height="50"></svg></body></html>"#, "");
        assert_eq!(svg_max_content_contribution(&elem, &style), None);
        assert_eq!(svg_default_used_size(&elem, &style, None), None);

        let (elem2, style2) = setup(
            r#"<html><body><svg style="width: 100px"></svg></body></html>"#,
            "svg { width: 100px }",
        );
        assert_eq!(svg_max_content_contribution(&elem2, &style2), None);
    }

    /// 0px attr = 存在的 abs 声明（R34xx 零维语义）→ None 不干预。
    #[test]
    fn zero_px_attr_is_present_abs() {
        let (elem, style) = setup(r#"<html><body><svg width="0px" height="0px"></svg></body></html>"#, "");
        assert_eq!(svg_max_content_contribution(&elem, &style), None);
        assert_eq!(svg_default_used_size(&elem, &style, None), None);
    }

    /// R4000b（csswg #6286）：attr width abs + height=0（退化比）→ viewBox 比推导 used。
    #[test]
    fn zero_height_attr_falls_back_to_viewbox_ratio() {
        let (elem, style) = setup(
            r#"<html><body><svg viewBox="0 0 1 1" width="100" height="0"></svg></body></html>"#,
            "",
        );
        let (dw, dh) = svg_default_used_size(&elem, &style, None).expect("used");
        assert_eq!(dw, Some(100.0));
        assert!((dh - 100.0).abs() < 0.5, "viewBox 1:1 → h = 100/1：{dh}");
    }

    /// R5196（SVG2 §intrinsic sizing）：无 viewBox 时 attr width/height 双在场
    /// （均非 %）的固有比；% attr 对不产比（css-sizing-3：% 内在贡献按 auto，
    /// svg-intrinsic-size-005 两侧失配反例）。
    #[test]
    fn r5196_attr_pair_ratio_without_viewbox() {
        // %/% → 无比（% 对不立比，两侧与 CSS %/% 同权落默认解析）。
        let (elem, style) = setup(
            r#"<html><body><svg width="100%" height="100%"></svg></body></html>"#,
            "",
        );
        assert_eq!(svg_ratio_value(&elem, &style), None);
        // abs 对 → 比 4/3。
        let (elem2, style2) = setup(r#"<html><body><svg width="400" height="300"></svg></body></html>"#, "");
        assert_eq!(svg_ratio_value(&elem2, &style2), Some(4.0 / 3.0));
        // viewBox 比优先于 attr 对（attr %/% 亦不回退补位）。
        let (elem3, style3) = setup(
            r#"<html><body><svg viewBox="0 0 100 200" width="100%" height="100%"></svg></body></html>"#,
            "",
        );
        assert_eq!(svg_ratio_value(&elem3, &style3), Some(0.5), "viewBox 比优先于 attr 对");
        // 单边缺失 / 单边 % → None。
        let (elem4, style4) = setup(r#"<html><body><svg width="100%"></svg></body></html>"#, "");
        assert_eq!(svg_ratio_value(&elem4, &style4), None);
        let (elem5, style5) = setup(r#"<html><body><svg width="50%" height="200"></svg></body></html>"#, "");
        assert_eq!(svg_ratio_value(&elem5, &style5), None);
    }

    /// R5367（CSS2 §10.6.2 + css-sizing-3 default object size）：width-only 形态
    /// （宽 abs + 高全无来源）→ 高回退。无比 → default 150；有比（viewBox）→
    /// w/ratio 比转移。修复前 abs 早退交既有路径 height auto 塌 0
    ///（`<svg width="150">` 实测 150×0；chromium 150×150）。
    #[test]
    fn r5367_width_only_height_fallback() {
        // attr width abs、无 viewBox、无 height → (150, 150)。
        let (elem, style) = setup(r#"<html><body><svg width="150"></svg></body></html>"#, "");
        assert_eq!(svg_default_used_size(&elem, &style, None), Some((Some(150.0), 150.0)));
        // viewBox 2:1 + width=150 → 比转移 (150, 75)。
        let (elem2, style2) = setup(
            r#"<html><body><svg width="150" viewBox="0 0 300 150"></svg></body></html>"#,
            "",
        );
        assert_eq!(svg_default_used_size(&elem2, &style2, None), Some((Some(150.0), 75.0)));
        // CSS width abs（attr 均无）同臂：100px → (100, 150)。
        let (elem3, style3) = setup(
            r#"<html><body><svg style="width: 100px"></svg></body></html>"#,
            "svg { width: 100px }",
        );
        assert_eq!(svg_default_used_size(&elem3, &style3, None), Some((Some(100.0), 150.0)));
        // attr height 在场 → 既有路径（None），不干预。
        let (elem4, style4) = setup(r#"<html><body><svg width="150" height="300"></svg></body></html>"#, "");
        assert_eq!(svg_default_used_size(&elem4, &style4, None), None);
        // CSS height Px + attr width → 既有路径（None）。
        let (elem5, style5) = setup(
            r#"<html><body><svg width="150"></svg></body></html>"#,
            "svg { height: 80px }",
        );
        assert_eq!(svg_default_used_size(&elem5, &style5, None), None);
        // contain:size 让路（css-contain-1 §3.1 固有输入置零）→ None 交既有路径。
        let (elem6, style6) = setup(
            r#"<html><body><svg width="100" viewBox="0 0 50 50"></svg></body></html>"#,
            "svg { contain: size }",
        );
        assert!(style6.contain.has_size(), "前置：contain:size 进 ComputedStyle");
        assert_eq!(svg_default_used_size(&elem6, &style6, None), None);
    }

    /// R5319（CSS2 §10.3.2 float-replaced-width）：float svg + margin-left/right:auto +
    /// height attr → R4091 臂对 float 侧放行，used = (min(bbox_w, 300), 显式高)。
    /// 旧 margin-auto 门把 float 形态交旧路径：无定宽 svg 在 float 语境塌 0
    ///（taffy R5308 MAX_CONTENT 臂测宽 0 → float-replaced-width-007/008 整盒消失）。
    /// float 不经 IFC 中心化（converter 已按 §10.3.2 把 float auto margin 解析 used 0），
    /// R4091 的中心化 dodge 对 float 无必要。kill-switch `ZW_SVG_FLOAT_MARGIN_AUTO=0`
    /// （进程级，mutant 腿）：门收回后 dw=None（abs 早退）→ 本测试 FAIL——双向可判别。
    #[test]
    fn r5319_float_margin_auto_svg_keeps_definite_width() {
        let (elem, style) = setup(
            r#"<html><body><svg height="50"><rect /></svg></body></html>"#,
            "svg { float: left; margin-left: auto; margin-right: auto }",
        );
        assert!(
            matches!(style.float, zero_css_parser::values::FloatValue::Left),
            "前置：float 声明进 ComputedStyle"
        );
        assert!(
            matches!(style.margin_left, LengthValue::Auto),
            "前置：margin auto 形态（旧门会截走的输入）"
        );
        let (dw, dh) = svg_default_used_size(&elem, &style, Some((200.0, 100.0))).expect("used");
        assert_eq!(dw, Some(200.0), "bbox 宽 200 = min(200, 300)，不被 margin auto 门截走");
        assert_eq!(dh, 50.0, "显式高 attr 50（CSS Px > attr abs 同臂）");
    }

    /// CSS2 §10.3.2 / CSS Sizing 4 §5.1：height 显式 Px + width:auto + viewBox 固有比时，
    /// used width 应按 `height * ratio` 推导（replaced-element-001/007/010）。
    #[test]
    fn height_only_with_viewbox_derives_width_from_ratio() {
        let (elem, style) = setup(
            r#"<html><body><svg viewBox="0 0 1 1"></svg></body></html>"#,
            "svg { height: 100px }",
        );
        assert_eq!(svg_default_used_size(&elem, &style, None), Some((Some(100.0), 100.0)));

        let (elem2, style2) = setup(
            r#"<html><body><svg viewBox="0 0 2 1"></svg></body></html>"#,
            "svg { height: 100px }",
        );
        assert_eq!(svg_default_used_size(&elem2, &style2, None), Some((Some(200.0), 100.0)));

        // contain:size 禁用 viewBox 固有比，回退默认 300。
        let (elem3, style3) = setup(
            r#"<html><body><svg viewBox="0 0 1 1"></svg></body></html>"#,
            "svg { height: 100px; contain: size }",
        );
        assert_eq!(svg_default_used_size(&elem3, &style3, None), Some((Some(300.0), 100.0)));
    }
}
