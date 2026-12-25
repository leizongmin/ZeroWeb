//! 刀 k38359：transform 族 composition 全链（css-transforms-2 §15 addition /
//! accumulation of transform lists + §13.1 4×4 矩阵分解 + web-animations-1
//! §5.4.4 combining values；WPT css/css-transforms/animation/*-composition.html
//! 13 页族勘形定谳，见 .acceptance/wptfyi-css/k38359/NOTES.md）。
//!
//! 语义（WPT 期望实证锁定）：
//! - `transform` add = 列表拼接（§15：Vb 追加到 Va）；accumulate = 逐位配对合并
//!   （缺位函数原样保留——恒等垫齐累加 ≡ 自身）：translate 族分量和、scale 族一基和（s_u+s_f−1）、rotate 族
//!   平行轴角度和 / 异轴四元数积（页注释「addition of underlying angles …
//!   identical to concatenating」）、skew 同形角度和、matrix/matrix3d/perspective()
//!   → 矩阵分解加法；任一对不可合并 → 整列表矩阵分解加法；不可逆（分解失败）
//!   → `None`（replace 回落，页注释「not invertible → fall back to replace」）。
//! - `rotate` 属性 add/accumulate：none=恒等；平行归一轴 → 方向校正角度和
//!   共享轴；异轴双非零 → 四元数积轴角（≡ 拼接，页注释验证）。
//! - `scale` 属性 add = 逐轴乘（WPT `2 1 ⊕ 3 1 → 6 1`）；accumulate = 一基和；
//!   none = 恒等 (1,1,1)，none⊕none = `1`。
//! - `translate` 属性 add/accumulate = 逐槽加（px/% 独立 term）；none = 全零；
//!   `calc` 混合叶 parse 层拒收（挂账残留）。
//! - `perspective` 属性 add = px 和；accumulate = 倒数和（m34 加法 ≡
//!   1/(1/d_u+1/d_v)）；none = +∞ 中性。
//! - `perspective-origin` add = 逐轴 LP 加（关键字先归一 %；% 升 px 需盒尺寸
//!   → 关键字块挂账残留，px 块全修）。
//!
//! 矩阵约定（全部以 WPT 期望 flat 算术锁定）：
//! - matrix3d flat → `M[r][c] = flat[4c+r]`：**平移 = 第 4 列 `M[0..2][3]`**
//!   （flat a13/a14/a15——WPT rotX90·translate t=0 期望 (100,~0,100) 直证，
//!   合成平移 = R·t 验证 post-multiply 语义）；**perspective = 第 4 行
//!   `M[3][0..2]`**（flat a4/a8/a12，perspective(d) 项 −1/d 落 a12）。
//!   rotX(90) → `M[1][2]=−sin`、`M[2][1]=+sin`；rotZ → `M[1][0]=+sin`、
//!   `M[0][1]=−sin`；rotY → `M[0][2]=+sin`、`M[2][0]=−sin`——即 M 恒为列向量
//!   约定 Rodrigues 矩阵（WPT flat a7/a10 直证）。
//! - 4×4 分解（§13.1.1）：行正交化（r_i = M[i][0..2]）+ spec 提取公式；符号修正
//!   三条件按 spec_row[i][j] = M[j][i] 转置读（rotZ(±45)/rotY(±45) 符号单测
//!   锁定）；skew recompose = `M3 = D·R`，D 下三角
//!   `[[s0,0,0],[s1·k0,s1,0],[s2·k1,s2·k2,s2]]`（spec 伪码 temp 上三角位对
//!   skewX/skewY 形均不 roundtrip，实证弃用）；scale 折叠进 D。
//! - 2D 分解走**列**约定（col0 = (a,b)、col1 = (c,d)；4×4 行约定对 skewY 形不
//!   roundtrip）：recompose `a=s0·cosθ, b=s0·sinθ, c=s1(skew·cosθ−sinθ),
//!   d=s1(skew·sinθ+cosθ)`——skewX(45)⊕ₐskewY(45)=matrix(1,1,0.5,1.5,0,0)
//!   仅列约定精确复现（单测锁定）。
//! - half-angle 歧义（|θ|>180° 分解为半角象限同形）与 perspective 行
//!   （`M[0..2][3]≠0`）→ 分解 `None` fail-closed；语料 accumulate/插值面全在
//!   域内（perspective 对走 pairwise 倒数通道）。

use zero_css_parser::values::{
    AnimationCompositionValue, LengthValue, TransformFunction as Tf, TransformValue, parse_individual_scale,
    parse_individual_translate, parse_transform,
};

use super::transform_interp::{parse_rotate_endpoint, rotation_view};
use crate::js_dom_bridge::computed_style::{format_num, transform_function_to_css, transform_to_css};

/// 4×4 行主序矩阵：`M[i][j]` = m_(i+1)(j+1)；与 matrix3d flat 列主序互转见
/// [`mat4_from_flat`] / [`mat4_to_flat`]。
type Mat4 = [[f64; 4]; 4];

/// transform 族 composition 分发入口（[`super::compose_animation_value`] 臂）。
/// 返回 `None` = 不可合成 → 调用方保留动画值原样（replace 回落语义）。
pub(crate) fn compose_transform_property(
    name: &str,
    op: &AnimationCompositionValue,
    u: &str,
    v: &str,
) -> Option<String> {
    let accumulate = matches!(op, AnimationCompositionValue::Accumulate);
    match name {
        "transform" => compose_transform_list(op, u, v),
        "rotate" => compose_rotate_property(u, v),
        "scale" => compose_scale_property(accumulate, u, v),
        "translate" => compose_translate_property(u, v),
        "perspective" => compose_perspective_property(accumulate, u, v),
        "perspective-origin" => compose_perspective_origin(u, v),
        _ => None,
    }
}

// ── transform 列表 ──────────────────────────────────────────────

fn parse_list(s: &str) -> Option<Vec<Tf>> {
    match parse_transform(s)? {
        TransformValue::None => Some(Vec::new()),
        TransformValue::List(fns) => Some(fns),
    }
}

/// `transform` add/accumulate（css-transforms-2 §15）。
fn compose_transform_list(op: &AnimationCompositionValue, u: &str, v: &str) -> Option<String> {
    let uf = parse_list(u)?;
    let vf = parse_list(v)?;
    let out = if matches!(op, AnimationCompositionValue::Add) {
        // add = 拼接（§15）；双空 = none。
        let mut fns = uf;
        fns.extend(vf);
        fns
    } else {
        accumulate_lists(&uf, &vf)?
    };
    if out.is_empty() {
        return Some("none".to_string());
    }
    Some(transform_to_css(&TransformValue::List(out)))
}

/// accumulate 逐位配对合并（单侧缺位函数原样保留）；任一对不可合并 → 整列表
/// 矩阵分解加法；分解失败（不可逆）→ None（replace 回落）。
fn accumulate_lists(uf: &[Tf], vf: &[Tf]) -> Option<Vec<Tf>> {
    let len = uf.len().max(vf.len());
    let mut merged: Vec<Tf> = Vec::with_capacity(len);
    for i in 0..len {
        let m = match (uf.get(i), vf.get(i)) {
            (Some(f), Some(g)) => merge_pair(f, g),
            // 单侧缺位：函数原样保留——恒等对侧累加恒等价于函数自身
            // （css-transforms-2 §15 accumulate 恒等垫齐语义；WPT translate/
            // rotate-composition 混合列表期望 underlying rotate/skew 原样）。
            // k38406 勘形：缺位臂原误推 identity_of(f) 恒等替换原函数。
            (Some(f), None) | (None, Some(f)) => Some(f.clone()),
            // i < len = max(双侧长度) 保证至少一侧 Some；臂为穷尽性要求。
            (None, None) => continue,
        };
        match m {
            Some(x) => merged.push(x),
            None => {
                // 整列表矩阵分解加法（css-transforms-2 §15 + §13.1；异基元
                // skewX/skewY 与跨族对由本路径承载——skewX(45)⊕ₐskewY(45)
                // =matrix(1,1,0.5,1.5,0,0) 验证）。双侧整列表合成为真 2D 时
                // 优先走 2D 列约定分解加法（4×4 spec 分解对 skewY 形 shear
                // 不 roundtrip——已知局限）；含真 3D 才走 4×4 路径。
                let um = matrix4_of_list(uf)?;
                let vm = matrix4_of_list(vf)?;
                if let (Some(a), Some(b)) = (mat2_of_mat4(&um), mat2_of_mat4(&vm)) {
                    let m = mat2_accumulate(a, b)?;
                    return Some(vec![Tf::Matrix(m[0], m[1], m[2], m[3], m[4], m[5])]);
                }
                let m4 = mat4_accumulate(&um, &vm)?;
                return Some(vec![mat4_to_tf(&m4)]);
            }
        }
    }
    Some(merged)
}

/// 单对函数合并（同基元配对；异基元 → None 走整列表回退）。
fn merge_pair(f: &Tf, g: &Tf) -> Option<Tf> {
    // translate 族：分量和（% 槽无 transform 列表 3 值混合变体 → None 回退，
    // 语料 transform 页 translate 块全 px）。
    if let (Some(a), Some(b)) = (translate_axes(f), translate_axes(g)) {
        if a[0].1 || a[1].1 || b[0].1 || b[1].1 {
            return None;
        }
        return Some(Tf::Translate3d(a[0].0 + b[0].0, a[1].0 + b[1].0, a[2].0 + b[2].0));
    }
    // scale 族：一基和 s_u+s_f−1。
    if let (Some(a), Some(b)) = (scale_axes(f), scale_axes(g)) {
        return Some(Tf::Scale3d(a[0] + b[0] - 1.0, a[1] + b[1] - 1.0, a[2] + b[2] - 1.0));
    }
    // rotate 族：平行轴方向校正角度和 / 异轴四元数积（≡ 拼接）。
    if let (Some(fa), Some(ga)) = (rotation_view(f), rotation_view(g)) {
        let (axis, ang) = compose_axis_angle(fa, ga);
        return Some(Tf::Rotate3d(axis[0], axis[1], axis[2], ang));
    }
    // skew：同形角度和（skewX-form↔skewY-form 异基元 → None 走整列表回退）。
    if let (Some(a), Some(b)) = (skew_axes(f), skew_axes(g)) {
        return match (skew_form(f), skew_form(g)) {
            (SkewForm::X, SkewForm::X) => Some(Tf::Skew(a.0 + b.0, None)),
            (SkewForm::Y, SkewForm::Y) => Some(Tf::Skew(0.0, Some(a.1 + b.1))),
            (SkewForm::XY, SkewForm::XY) => Some(Tf::Skew(a.0 + b.0, Some(a.1 + b.1))),
            _ => None,
        };
    }
    // perspective() 对：倒数和（m34 加法；WPT transform-perspective accumulate）。
    if let (Tf::Perspective(a), Tf::Perspective(b)) = (f, g) {
        if *a > 0.0 && *b > 0.0 {
            return Some(Tf::Perspective(1.0 / (1.0 / a + 1.0 / b)));
        }
        return None;
    }
    // matrix/matrix3d 对：2D 对走 2D 分解加法保 matrix() 形；含 3D 走 4×4
    // 分解加法（rot90⊕I、matrix3d tx100+rot45⊕ₐtx100 单测锁定）。
    if matches!(f, Tf::Matrix(..) | Tf::Matrix3d(_)) && matches!(g, Tf::Matrix(..) | Tf::Matrix3d(_)) {
        if let (Some(a), Some(b)) = (matrix2_of(f), matrix2_of(g)) {
            // 不可逆（None）→ replace 回落（页注释语义）。
            return mat2_accumulate(a, b).map(|m| Tf::Matrix(m[0], m[1], m[2], m[3], m[4], m[5]));
        }
        let am = fn_matrix4(f)?;
        let bm = fn_matrix4(g)?;
        return mat4_accumulate(&am, &bm).map(|m| mat4_to_tf(&m));
    }
    None
}

/// 平行轴对 → 方向校正角度和（dot<0 时对侧角取反——rot(−a, θ) ≡ rot(a, −θ)）；
/// 异轴 → 四元数积轴角（css-transforms-2 §15 rotate3d accumulate）。
fn compose_axis_angle(fa: ([f64; 3], f64), ga: ([f64; 3], f64)) -> ([f64; 3], f64) {
    let f = (normalize_axis(fa.0), fa.1);
    let g = (normalize_axis(ga.0), ga.1);
    if axes_parallel(f.0, g.0) {
        let sign = if dot3(f.0, g.0) >= 0.0 { 1.0 } else { -1.0 };
        let ang = f.1 + sign * g.1;
        let axis = if f.1.abs() > 1e-12 { f.0 } else { g.0 };
        (axis, ang)
    } else {
        quat_mul_axis_angle(f.0, f.1, g.0, g.1)
    }
}

fn normalize_axis(mut ax: [f64; 3]) -> [f64; 3] {
    let len = (ax[0] * ax[0] + ax[1] * ax[1] + ax[2] * ax[2]).sqrt();
    if len > 1e-12 {
        ax = [ax[0] / len, ax[1] / len, ax[2] / len];
    } else {
        ax = [0.0, 0.0, 1.0];
    }
    ax
}

fn axes_parallel(a: [f64; 3], b: [f64; 3]) -> bool {
    let cr = cross3(a, b);
    // 容差 1e-5（≈5.7e-4°）：underlying 经 gCS 6 位小数序列化回读后轴分量差
    // ~6e-7，cross 长度 ~1e-6——1e-9 门放近平行轴入四元数积，旋转和相消
    // （90+270=360）后偏离项主导积轴 → 垃圾轴（k38359 rotate P2F 勘形）。
    // 语料真异轴间隔 ≥0.01，余量 16×。
    (cr[0] * cr[0] + cr[1] * cr[1] + cr[2] * cr[2]).sqrt() < 1e-5
}

/// 轴角四元数积（异轴 rotate 族 accumulate ≡ 拼接积）→ 积的轴角。
fn quat_mul_axis_angle(a: [f64; 3], aa: f64, b: [f64; 3], ba: f64) -> ([f64; 3], f64) {
    let half = |deg: f64| deg.to_radians() / 2.0;
    let (sa, ca) = (half(aa).sin(), half(aa).cos());
    let (sb, cb) = (half(ba).sin(), half(ba).cos());
    let qa = [a[0] * sa, a[1] * sa, a[2] * sa, ca];
    let qb = [b[0] * sb, b[1] * sb, b[2] * sb, cb];
    // q = qa ⊗ qb（Hamilton 积）。
    let q = [
        qa[3] * qb[0] + qa[0] * qb[3] + qa[1] * qb[2] - qa[2] * qb[1],
        qa[3] * qb[1] - qa[0] * qb[2] + qa[1] * qb[3] + qa[2] * qb[0],
        qa[3] * qb[2] + qa[0] * qb[1] - qa[1] * qb[0] + qa[2] * qb[3],
        qa[3] * qb[3] - qa[0] * qb[0] - qa[1] * qb[1] - qa[2] * qb[2],
    ];
    quat_to_axis_angle(&q)
}

fn quat_to_axis_angle(q: &[f64; 4]) -> ([f64; 3], f64) {
    let w = q[3].clamp(-1.0, 1.0);
    let ang = 2.0 * w.acos().to_degrees();
    let s = (1.0 - w * w).sqrt();
    if s < 1e-9 {
        return ([0.0, 0.0, 1.0], ang);
    }
    ([q[0] / s, q[1] / s, q[2] / s], ang)
}

fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[derive(PartialEq)]
enum SkewForm {
    /// skewX(ax)（解析层存 `Skew(ax, None)`）。
    X,
    /// skewY(ay)（解析层存 `Skew(0, Some(ay))`）。
    Y,
    /// 双参 skew(ax, ay)。
    XY,
}

fn skew_form(f: &Tf) -> SkewForm {
    match f {
        Tf::Skew(_, None) => SkewForm::X,
        Tf::Skew(0.0, Some(_)) => SkewForm::Y,
        Tf::Skew(..) => SkewForm::XY,
        _ => SkewForm::XY,
    }
}

/// skew 族 → `(ax, ay)` 角度对。
fn skew_axes(f: &Tf) -> Option<(f64, f64)> {
    match f {
        Tf::Skew(ax, ay) => Some((*ax, ay.unwrap_or(0.0))),
        _ => None,
    }
}

/// translate 族 → `[(v, is_pct); 3]`（z 槽恒 px）。
fn translate_axes(f: &Tf) -> Option<[(f64, bool); 3]> {
    let px = |v: f64| (v, false);
    match f {
        Tf::Translate(x, y) => Some([px(*x), px(*y), (0.0, false)]),
        Tf::TranslateMixed(x, xp, y, yp) => Some([(*x, *xp), (*y, *yp), (0.0, false)]),
        Tf::TranslateX(x) => Some([px(*x), (0.0, false), (0.0, false)]),
        Tf::TranslateXMixed(x, xp) => Some([(*x, *xp), (0.0, false), (0.0, false)]),
        Tf::TranslateY(y) => Some([(0.0, false), px(*y), (0.0, false)]),
        Tf::TranslateYMixed(y, yp) => Some([(0.0, false), (*y, *yp), (0.0, false)]),
        Tf::Translate3d(x, y, z) => Some([px(*x), px(*y), px(*z)]),
        Tf::Translate3dMixed(x, xp, y, yp, z) => Some([(*x, *xp), (*y, *yp), px(*z)]),
        _ => None,
    }
}

/// scale 族 → `[sx, sy, sz]`。
fn scale_axes(f: &Tf) -> Option<[f64; 3]> {
    match f {
        Tf::Scale(sx, sy) => Some([*sx, sy.unwrap_or(*sx), 1.0]),
        Tf::ScaleX(sx) => Some([*sx, 1.0, 1.0]),
        Tf::ScaleY(sy) => Some([1.0, *sy, 1.0]),
        Tf::ScaleZ(sz) => Some([1.0, 1.0, *sz]),
        Tf::Scale3d(sx, sy, sz) => Some([*sx, *sy, *sz]),
        _ => None,
    }
}

// ── 2D 矩阵分解加法（列约定）─────────────────────────────────

/// matrix() / 真 2D matrix3d() → (a,b,c,d,e,f)（第三行/列非恒等不入——有损投影
/// 不合成）。
fn matrix2_of(f: &Tf) -> Option<[f64; 6]> {
    match f {
        Tf::Matrix(a, b, c, d, e, f2) => Some([*a, *b, *c, *d, *e, *f2]),
        Tf::Matrix3d(flat) => {
            let m = mat4_from_flat(flat);
            is_2d_mat4(&m).then_some([m[0][0], m[1][0], m[0][1], m[1][1], m[0][3], m[1][3]])
        }
        _ => None,
    }
}

fn is_2d_mat4(m: &Mat4) -> bool {
    m[0][2] == 0.0
        && m[1][2] == 0.0
        && m[2][2] == 1.0
        && m[2][0] == 0.0
        && m[2][1] == 0.0
        && m[2][3] == 0.0
        && m[3][0] == 0.0
        && m[3][1] == 0.0
        && m[3][2] == 0.0
        && m[3][3] == 1.0
}

/// 4×4 → 2D 六元组（仅真 2D 形；含 3D 分量 → None 走 4×4 路径）。
fn mat2_of_mat4(m: &Mat4) -> Option<[f64; 6]> {
    is_2d_mat4(m).then_some([m[0][0], m[1][0], m[0][1], m[1][1], m[0][3], m[1][3]])
}

/// 2D unmatrix 分解（列约定：col0=(a,b)、col1=(c,d)）：`(θ, s0, s1, skew)`；
/// 平移位独立相加不经此。det≤0（翻转）→ None（fail-closed；语料 accumulate
/// 面全正 det——翻转矩阵走 None replace 回落）。
fn mat2_decompose(m: [f64; 6]) -> Option<(f64, f64, f64, f64)> {
    let [a, b, c, d, _, _] = m;
    let det = a * d - b * c;
    if !det.is_finite() || det <= 1e-12 {
        return None;
    }
    let s0 = (a * a + b * b).sqrt();
    if s0 < 1e-12 {
        return None;
    }
    let r0 = [a / s0, b / s0];
    // skew = dot(r0n, col1)（r0 已归一，勿再除 s0）；c1 = col1 − skew·r0n
    // 先正交化、再以 |c1| 归一（skewY(45)=matrix(1,1,0,1) roundtrip 锁定）。
    let dot = r0[0] * c + r0[1] * d;
    let c1 = [c - dot * r0[0], d - dot * r0[1]];
    let s1 = (c1[0] * c1[0] + c1[1] * c1[1]).sqrt();
    if s1 < 1e-12 {
        return None;
    }
    let skew = dot / s1;
    Some((b.atan2(a), s0, s1, skew))
}

/// 2D recompose：`a=s0·cosθ, b=s0·sinθ, c=s1(skew·cosθ−sinθ), d=s1(skew·sinθ+cosθ)`
/// （列约定 roundtrip：skewX(45)/skewY(45)/rotate(±90) 单测锁定）。
#[allow(clippy::many_single_char_names)]
fn mat2_recompose(theta: f64, s0: f64, s1: f64, skew: f64) -> [f64; 6] {
    let (sn, cs) = theta.sin_cos();
    [s0 * cs, s0 * sn, s1 * (skew * cs - sn), s1 * (skew * sn + cs), 0.0, 0.0]
}

/// 2D 分解加法：角度和、skew 和、scale 一基和、平移和。不可逆 → None。
fn mat2_accumulate(a: [f64; 6], b: [f64; 6]) -> Option<[f64; 6]> {
    let (ta, ta_s0, ta_s1, ta_k) = mat2_decompose(a)?;
    let (tb, tb_s0, tb_s1, tb_k) = mat2_decompose(b)?;
    let mut out = mat2_recompose(ta + tb, ta_s0 + tb_s0 - 1.0, ta_s1 + tb_s1 - 1.0, ta_k + tb_k);
    out[4] = a[4] + b[4];
    out[5] = a[5] + b[5];
    Some(out)
}

// ── 4×4 矩阵（css-transforms-2 §13.1）───────────────────────────

fn mat4_identity() -> Mat4 {
    let mut m = [[0.0; 4]; 4];
    for (i, r) in m.iter_mut().enumerate() {
        r[i] = 1.0;
    }
    m
}

fn mat4_from_flat(flat: &[f64; 16]) -> Mat4 {
    let mut m = [[0.0; 4]; 4];
    for r in 0..4 {
        for c in 0..4 {
            m[r][c] = flat[4 * c + r];
        }
    }
    m
}

fn mat4_to_flat(m: &Mat4) -> [f64; 16] {
    let mut flat = [0.0; 16];
    for r in 0..4 {
        for c in 0..4 {
            flat[4 * c + r] = m[r][c];
        }
    }
    flat
}

/// 函数列表 → matrix3d flat（16 分量，列主序约定同 `Tf::Matrix3d`）。任一函数无
/// 4×4 语义（% 混合形）→ `None`。`pub(crate)` 供 gCS matrix face 整列表 3D 连乘
/// 尾投影复用（k38406：compositing census A2 膜——rotateX 列表按函数级 2D 投影
/// 连乘得 cos20·cos40=0.72，列表级 4×4 连乘后投影得 cos(60)=0.5，后者是
/// css-transforms-1 #transform-property resolved value 与 Chromium 观测口径）。
pub(crate) fn list_matrix4_flat(fns: &[Tf]) -> Option<[f64; 16]> {
    Some(mat4_to_flat(&matrix4_of_list(fns)?))
}

fn mat4_mul(a: &Mat4, b: &Mat4) -> Mat4 {
    let mut out = [[0.0; 4]; 4];
    for i in 0..4 {
        for j in 0..4 {
            out[i][j] = (0..4).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    out
}

/// 单函数 → 4×4。rotate3d 按列向量约定 Rodrigues（rotX/rotY/rotZ 三组符号事实
/// 单测锁定）；rotate 零长轴 = 恒等（css-transforms-2 rotate3d 零向量语义）；
/// perspective 深度钳 1px 下限（d≤0 一并钳入）；translate % 槽无盒尺寸 → None。
fn fn_matrix4(f: &Tf) -> Option<Mat4> {
    let mut m = mat4_identity();
    // 平移 = 第 4 列 M[0..2][3]（flat a13/a14/a15；WPT rotX90·translate
    // t=0 期望 (100,~0,100) 直证）；perspective = 第 4 行 M[3][0..2]
    // （flat a4/a8/a12）。与 [`mat4_from_flat`] 边界同一约定。
    let set_translate = |m: &mut Mat4, x: f64, y: f64, z: f64| {
        m[0][3] = x;
        m[1][3] = y;
        m[2][3] = z;
    };
    match f {
        Tf::Translate(x, y) => set_translate(&mut m, *x, *y, 0.0),
        Tf::TranslateMixed(..) | Tf::TranslateXMixed(..) | Tf::TranslateYMixed(..) | Tf::Translate3dMixed(..) => {
            return None;
        }
        // k38408：calc 混合槽 % 项无盒尺寸 → None（同 Mixed 族语义）。
        Tf::TranslateCalc(..) => {
            return None;
        }
        Tf::TranslateX(x) => set_translate(&mut m, *x, 0.0, 0.0),
        Tf::TranslateY(y) => set_translate(&mut m, 0.0, *y, 0.0),
        Tf::Translate3d(x, y, z) => set_translate(&mut m, *x, *y, *z),
        Tf::Scale(sx, sy) => {
            m[0][0] = *sx;
            m[1][1] = sy.unwrap_or(*sx);
        }
        Tf::ScaleX(sx) => m[0][0] = *sx,
        Tf::ScaleY(sy) => m[1][1] = *sy,
        Tf::ScaleZ(sz) => m[2][2] = *sz,
        Tf::Scale3d(sx, sy, sz) => {
            m[0][0] = *sx;
            m[1][1] = *sy;
            m[2][2] = *sz;
        }
        // matrix(cos, sin, −sin, cos)：b=sin → M[1][0]，c=−sin → M[0][1]。
        Tf::Rotate(deg) | Tf::RotateZ(deg) => {
            let (sn, cs) = deg.to_radians().sin_cos();
            m[0][0] = cs;
            m[1][1] = cs;
            m[1][0] = sn;
            m[0][1] = -sn;
        }
        // WPT rotX(90) flat：m23=−sin（M[1][2]）、m32=+sin（M[2][1]）。
        Tf::RotateX(deg) => {
            let (sn, cs) = deg.to_radians().sin_cos();
            m[1][1] = cs;
            m[2][2] = cs;
            m[1][2] = -sn;
            m[2][1] = sn;
        }
        // rotY：m13=+sin（M[0][2]）、m31=−sin（M[2][0]）。
        Tf::RotateY(deg) => {
            let (sn, cs) = deg.to_radians().sin_cos();
            m[0][0] = cs;
            m[2][2] = cs;
            m[0][2] = sn;
            m[2][0] = -sn;
        }
        Tf::Rotate3d(x, y, z, deg) => {
            let len = (x * x + y * y + z * z).sqrt();
            if len < 1e-12 {
                return Some(mat4_identity());
            }
            let (x, y, z) = (x / len, y / len, z / len);
            let rad = deg.to_radians();
            let (sn, cs) = rad.sin_cos();
            let inc = 1.0 - cs;
            m[0][0] = cs + x * x * inc;
            m[0][1] = x * y * inc - z * sn;
            m[0][2] = x * z * inc + y * sn;
            m[1][0] = x * y * inc + z * sn;
            m[1][1] = cs + y * y * inc;
            m[1][2] = y * z * inc - x * sn;
            m[2][0] = x * z * inc - y * sn;
            m[2][1] = y * z * inc + x * sn;
            m[2][2] = cs + z * z * inc;
        }
        // skew(ax, ay) = matrix(1, tan(ay), tan(ax), 1)（双轴独立剪切，
        // 矩阵主对角 d 恒 1；交叉项仅由独立 skewX/skewY 连乘产生）。
        Tf::Skew(ax, ay) => {
            let tax = ax.to_radians().tan();
            let tay = ay.unwrap_or(0.0).to_radians().tan();
            m[0][1] = tax;
            m[1][0] = tay;
        }
        Tf::Perspective(d) => {
            // 1px 深度下限（css-transforms-1 perspective()；Blink 同域钳制
            // kPerspectiveDepthMinimum）：更小深度与 d≤0 一并钳 1px（WPT
            // verify-reftests perspective(0.1px) 期望 m34=−1 而非 −10；
            // perspective(0px) 静态面（from==to 过渡不启动 → from 原样串化，
            // css-transitions-1 §starting-of-transitions）期望 m34=−1 而非恒等）。
            let d = d.max(1.0);
            m[3][2] = -1.0 / d; // a12（perspective 行）
        }
        Tf::Matrix(a, b, c, d, e, f2) => {
            m[0][0] = *a;
            m[1][0] = *b;
            m[0][1] = *c;
            m[1][1] = *d;
            m[0][3] = *e;
            m[1][3] = *f2;
        }
        Tf::Matrix3d(flat) => return Some(mat4_from_flat(flat)),
    }
    Some(m)
}

/// 列表 → 4×4 积（post-multiply：pᵀ·M；css-transforms-2 §2.1 列表左到右应用）。
fn matrix4_of_list(fns: &[Tf]) -> Option<Mat4> {
    let mut m = mat4_identity();
    for f in fns {
        m = mat4_mul(&m, &fn_matrix4(f)?);
    }
    Some(m)
}

/// 4×4 分解结果（css-transforms-2 §13.1.1；k38415 起 perspective 行按 spec 提取）。
struct Decomp {
    translation: [f64; 3],
    scale: [f64; 3],
    skew: [f64; 3],
    quat: [f64; 4],
    /// spec §13.1.1 perspective 四分量（p·U = 底行重构；恒等分解 = `[0,0,0,1]`）。
    perspective: [f64; 4],
}

/// quaternion → 3×3（列向量约定；与 [`fn_matrix4`] rotate3d 同式）。
fn quat_to_rotation_matrix(q: &[f64; 4]) -> [[f64; 3]; 3] {
    let [x, y, z, w] = *q;
    [
        [
            1.0 - 2.0 * (y * y + z * z),
            2.0 * (x * y - z * w),
            2.0 * (x * z + y * w),
        ],
        [
            2.0 * (x * y + z * w),
            1.0 - 2.0 * (x * x + z * z),
            2.0 * (y * z - x * w),
        ],
        [
            2.0 * (x * z - y * w),
            2.0 * (y * z + x * w),
            1.0 - 2.0 * (x * x + y * y),
        ],
    ]
}

/// spec §13.1.1 分解：CSS 实参列正交化（spec「row[i]」即 matrix3d 第 i 个
/// 实参三元组＝数学列，k38419 勘形——math 行字面抽取对 R·S 形给畸变
/// scale/skew/quat，rotY·scale 端点插值全 face）+ scale/skew 提取 +
/// quaternion 提取（列约定公式；roundtrip 仍失配 → None fail-closed）。
fn mat4_decompose(m: &Mat4) -> Option<Decomp> {
    if !m[3][3].is_finite() || m[3][3] == 0.0 {
        return None;
    }
    // spec §13.1.1 步骤 1：全矩阵按 m[3][3] 归一（CSS 函数矩阵恒 m[3][3]=1，
    // 归一为 no-op；守 spec 步骤防外域矩阵）。
    if m[3][3] != 1.0 {
        let mut n = *m;
        for r in &mut n {
            for v in r.iter_mut() {
                *v /= m[3][3];
            }
        }
        return mat4_decompose(&n);
    }
    // perspective 提取（k38415，css-transforms-2 §13.1.1「First, isolate
    // perspective」）：底行（a4/a8/a12）非零时 p = rhs·U⁻¹（U = 底行清零、
    // m[3][3]=1 的同矩阵），满足 P·U = M（P = 恒等矩阵底行替换为 p）；
    // U 奇异 → None fail-closed。此前 fail-closed 拒解底行非零矩阵，
    // perspective 对只能走 pairwise 倒数通道，none↔matrix3d(perspective) 无
    // 通道可用（transform-interpolation-005 116F 主面）。
    let mut perspective = [0.0f64, 0.0, 0.0, 1.0];
    if m[3][0] != 0.0 || m[3][1] != 0.0 || m[3][2] != 0.0 {
        let mut u = *m;
        u[3][0] = 0.0;
        u[3][1] = 0.0;
        u[3][2] = 0.0;
        u[3][3] = 1.0;
        let uinv = mat4_inverse(&u)?;
        let rhs = [m[3][0], m[3][1], m[3][2], m[3][3]];
        for j in 0..4 {
            perspective[j] = (0..4).map(|k| rhs[k] * uinv[k][j]).sum();
        }
    }
    let mut row = [[0.0f64; 3]; 3];
    for i in 0..3 {
        row[i] = [m[0][i], m[1][i], m[2][i]];
    }
    let mut scale = [0.0f64; 3];
    let mut skew = [0.0f64; 3];
    scale[0] = (row[0][0] * row[0][0] + row[0][1] * row[0][1] + row[0][2] * row[0][2]).sqrt();
    if scale[0] < 1e-12 {
        return None;
    }
    for v in &mut row[0] {
        *v /= scale[0];
    }
    skew[0] = dot3(row[0], row[1]);
    row[1] = sub3(row[1], scale3(row[0], skew[0]));
    scale[1] = (row[1][0] * row[1][0] + row[1][1] * row[1][1] + row[1][2] * row[1][2]).sqrt();
    if scale[1] < 1e-12 {
        return None;
    }
    for v in &mut row[1] {
        *v /= scale[1];
    }
    skew[0] /= scale[1];
    skew[1] = dot3(row[0], row[2]);
    row[2] = sub3(row[2], scale3(row[0], skew[1]));
    skew[2] = dot3(row[1], row[2]);
    row[2] = sub3(row[2], scale3(row[1], skew[2]));
    scale[2] = (row[2][0] * row[2][0] + row[2][1] * row[2][1] + row[2][2] * row[2][2]).sqrt();
    if scale[2] < 1e-12 {
        return None;
    }
    for v in &mut row[2] {
        *v /= scale[2];
    }
    skew[1] /= scale[2];
    skew[2] /= scale[2];
    // 坐标系翻转（det<0）：scale 与三元组同翻（scale(-1,1) 形承载）。
    let pdum = cross3(row[1], row[2]);
    if dot3(row[0], pdum) < 0.0 {
        for (i, r) in row.iter_mut().enumerate() {
            scale[i] *= -1.0;
            for v in r.iter_mut() {
                *v = -*v;
            }
        }
    }
    // GS 三元组为 R 的数学列；转置回列向量约定嵌套形（R_col[i][j] = C[j][i]）
    // 供 quaternion 提取与 roundtrip 按列约定自洽消费（k38419）。
    let mut rot = [[0.0f64; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            rot[i][j] = row[j][i];
        }
    }
    let row = rot;
    // quaternion 提取（列约定 Shepperd 公式；符号修正方向与 quat_to_rotation_
    // matrix 列形输出配对，rx90/rz90 单测锁定）。
    let q0 = 0.5 * (1.0 + row[0][0] - row[1][1] - row[2][2]).max(0.0).sqrt();
    let q1 = 0.5 * (1.0 - row[0][0] + row[1][1] - row[2][2]).max(0.0).sqrt();
    let q2 = 0.5 * (1.0 - row[0][0] - row[1][1] + row[2][2]).max(0.0).sqrt();
    let q3 = 0.5 * (1.0 + row[0][0] + row[1][1] + row[2][2]).max(0.0).sqrt();
    let mut quat = [q0, q1, q2, q3];
    if row[1][2] > row[2][1] {
        quat[0] = -q0;
    }
    if row[2][0] > row[0][2] {
        quat[1] = -q1;
    }
    if row[0][1] > row[1][0] {
        quat[2] = -q2;
    }
    let d = Decomp {
        translation: [m[0][3], m[1][3], m[2][3]],
        scale,
        skew,
        quat,
        perspective,
    };
    rotation_roundtrip(&row, &d.quat).then_some(d)
}

fn scale3(a: [f64; 3], s: f64) -> [f64; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// 4×4 高斯-若尔当求逆（spec §13.1.1 perspective 分解步）；奇异 → None。
fn mat4_inverse(m: &Mat4) -> Option<Mat4> {
    let mut a = *m;
    let mut inv = mat4_identity();
    for col in 0..4 {
        let pivot = (col..4).find(|r| a[*r][col].abs() > 1e-12)?;
        if pivot != col {
            a.swap(pivot, col);
            inv.swap(pivot, col);
        }
        let d = a[col][col];
        for j in 0..4 {
            a[col][j] /= d;
            inv[col][j] /= d;
        }
        for r in 0..4 {
            if r != col {
                let f = a[r][col];
                if f != 0.0 {
                    for j in 0..4 {
                        a[r][j] -= f * a[col][j];
                        inv[r][j] -= f * inv[col][j];
                    }
                }
            }
        }
    }
    Some(inv)
}

/// quaternion → 旋转矩阵并回校（列约定形）；不符 → false（外层 decompose fail-closed）。
fn rotation_roundtrip(row: &[[f64; 3]; 3], q: &[f64; 4]) -> bool {
    let r = quat_to_rotation_matrix(q);
    (0..3).all(|i| (0..3).all(|j| (r[i][j] - row[i][j]).abs() < 1e-6))
}

/// spec §13.1.3 recompose：`M3 = R·U`，U 上三角 `[[s0,s1·k0,s2·k1],
/// [0,s1,s2·k2],[0,0,s2]]`（列约定，k38419——与 decompose 列抽取镜像；
/// roundtrip 单测锁定）。
fn mat4_recompose(d: &Decomp) -> Mat4 {
    let r = quat_to_rotation_matrix(&d.quat);
    let mut umat = [[0.0f64; 3]; 3];
    for (i, scale) in d.scale.iter().enumerate() {
        umat[i][i] = *scale;
    }
    umat[0][1] = d.scale[1] * d.skew[0];
    umat[0][2] = d.scale[2] * d.skew[1];
    umat[1][2] = d.scale[2] * d.skew[2];
    let mut m = mat4_identity();
    for i in 0..3 {
        for j in 0..3 {
            m[i][j] = (0..3).map(|k| r[i][k] * umat[k][j]).sum();
        }
    }
    m[0][3] = d.translation[0];
    m[1][3] = d.translation[1];
    m[2][3] = d.translation[2];
    // spec §13.1.3 apply perspective：perspective 先入恒等矩阵、后续旋转/skew/
    // scale 右乘——等价于底行 = p·U（U = D·R·Sk·S·T 合成，底行恒 [0,0,0,1]）。
    // 替换式写 p 会在非单位 scale 下丢乘（scaleZ(2) 对 m34 −0.001t ≠ 期望
    // −0.002t，transform-interpolation-001 at(1) P2F 勘形）。
    let mut bottom = [0.0f64; 4];
    for (j, cell) in bottom.iter_mut().enumerate() {
        *cell = (0..4).map(|k| d.perspective[k] * m[k][j]).sum();
    }
    m[3] = bottom;
    m
}

/// 分解加法（css-transforms-2 §15 accumulate 矩阵语义）：平移/skew 算术加、
/// scale 一基和、quaternion xyz 加 + w 一基和后归一（§15 one-based 垫齐）。
fn decomp_add(a: &Decomp, b: &Decomp) -> Decomp {
    // Accumulate quaternion rotations by composing them (Hamilton product) then
    // normalizing; component-wise addition does not correspond to rotation
    // accumulation (WPT transform-matrix3d accumulate 45° ⊕acc −90° = −45°).
    let (x1, y1, z1, w1) = (a.quat[0], a.quat[1], a.quat[2], a.quat[3]);
    let (x2, y2, z2, w2) = (b.quat[0], b.quat[1], b.quat[2], b.quat[3]);
    let mut quat = [
        w1 * x2 + x1 * w2 + y1 * z2 - z1 * y2,
        w1 * y2 - x1 * z2 + y1 * w2 + z1 * x2,
        w1 * z2 + x1 * y2 - y1 * x2 + z1 * w2,
        w1 * w2 - x1 * x2 - y1 * y2 - z1 * z2,
    ];
    let len = (quat[0] * quat[0] + quat[1] * quat[1] + quat[2] * quat[2] + quat[3] * quat[3]).sqrt();
    if len > 1e-9 {
        for v in &mut quat {
            *v /= len;
        }
    } else {
        quat = [0.0, 0.0, 0.0, 1.0];
    }
    Decomp {
        translation: [
            a.translation[0] + b.translation[0],
            a.translation[1] + b.translation[1],
            a.translation[2] + b.translation[2],
        ],
        scale: [
            a.scale[0] + b.scale[0] - 1.0,
            a.scale[1] + b.scale[1] - 1.0,
            a.scale[2] + b.scale[2] - 1.0,
        ],
        skew: [a.skew[0] + b.skew[0], a.skew[1] + b.skew[1], a.skew[2] + b.skew[2]],
        quat,
        // §15 one-based 仅 m44（= perspective[3]）；前三分量算术加。
        perspective: [
            a.perspective[0] + b.perspective[0],
            a.perspective[1] + b.perspective[1],
            a.perspective[2] + b.perspective[2],
            a.perspective[3] + b.perspective[3] - 1.0,
        ],
    }
}

/// 4×4 分解加法；分解失败（不可逆）→ None（replace 回落）。
fn mat4_accumulate(a: &Mat4, b: &Mat4) -> Option<Mat4> {
    let da = mat4_decompose(a)?;
    let db = mat4_decompose(b)?;
    Some(mat4_recompose(&decomp_add(&da, &db)))
}

/// 矩阵 → Tf（真 2D 保 matrix() 形、其余 matrix3d()）。
fn mat4_to_tf(m: &Mat4) -> Tf {
    if is_2d_mat4(m) {
        Tf::Matrix(m[0][0], m[1][0], m[0][1], m[1][1], m[0][3], m[1][3])
    } else {
        Tf::Matrix3d(Box::new(mat4_to_flat(m)))
    }
}

// ── 4×4 分解插值（transform_interp 3D tier）──────────────────

/// `transform` 列表整列表 4×4 分解插值（css-transforms-2 §13.1；matrix-composition
/// 「Matrix decomposition cases」rotX90+translate ↔ rotX90+scale 驱动）。仅动画
/// 咨询通道（matrix_fallback=true）调用；gate 通道保 None 离散。
pub(crate) fn interpolate_transform_3d(from: &str, to: &str, t: f64) -> Option<String> {
    let fl = parse_list(from)?;
    let tl = parse_list(to)?;
    let fm = matrix4_of_list(&fl)?;
    let tm = matrix4_of_list(&tl)?;
    let dfn = mat4_decompose(&fm)?;
    let dtn = mat4_decompose(&tm)?;
    let out = decomp_lerp(&dfn, &dtn, t);
    let m = mat4_recompose(&out);
    Some(transform_function_to_css(&mat4_to_tf(&m)))
}

/// 分解插值（css-transforms-2 §13.1.2）：平移/scale/skew 逐分量线性 + quaternion
/// slerp（无最短路径 dot 取反——k38358 同轴线性角外推证据同口径）。
fn decomp_lerp(a: &Decomp, b: &Decomp, t: f64) -> Decomp {
    let lerp = |x: f64, y: f64| super::lerp(x, y, t);
    Decomp {
        translation: [
            lerp(a.translation[0], b.translation[0]),
            lerp(a.translation[1], b.translation[1]),
            lerp(a.translation[2], b.translation[2]),
        ],
        scale: [
            lerp(a.scale[0], b.scale[0]),
            lerp(a.scale[1], b.scale[1]),
            lerp(a.scale[2], b.scale[2]),
        ],
        skew: [
            lerp(a.skew[0], b.skew[0]),
            lerp(a.skew[1], b.skew[1]),
            lerp(a.skew[2], b.skew[2]),
        ],
        quat: quat_slerp(&a.quat, &b.quat, t),
        perspective: [
            lerp(a.perspective[0], b.perspective[0]),
            lerp(a.perspective[1], b.perspective[1]),
            lerp(a.perspective[2], b.perspective[2]),
            lerp(a.perspective[3], b.perspective[3]),
        ],
    }
}

/// quaternion slerp（§13.1.2：dot≈±1 直通；`k0 = cos(tΩ) − dot·sin(tΩ)/sinΩ`、
/// `k1 = sin(tΩ)/sinΩ`）。
fn quat_slerp(a: &[f64; 4], b: &[f64; 4], t: f64) -> [f64; 4] {
    let product = dot4(a, b).clamp(-1.0, 1.0);
    if (product.abs() - 1.0).abs() < 1e-9 {
        return *a;
    }
    let theta = product.acos();
    let w = (t * theta).sin() / (1.0 - product * product).sqrt();
    let aw = (t * theta).cos() - product * w;
    let mut out = [0.0f64; 4];
    for i in 0..4 {
        out[i] = a[i] * aw + b[i] * w;
    }
    out
}

fn dot4(a: &[f64; 4], b: &[f64; 4]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3]
}

// ── individual 属性臂 ────────────────────────────────────────

/// `rotate` 属性 add/accumulate（同义：角度加法）：none=恒等；平行归一轴 →
/// 方向校正角度和共享轴；异轴双非零 → 四元数积轴角（≈拼接）。端点经
/// [`parse_rotate_endpoint`] 文法单源（同 [`super::transform_interp`] 插值臂）；
/// 文法拒 → None 回落。
fn compose_rotate_property(u: &str, v: &str) -> Option<String> {
    let fu = parse_rotate_endpoint(u.trim())?;
    let fv = parse_rotate_endpoint(v.trim())?;
    let ser = |axis: [f64; 3], ang: f64| -> String {
        let a = normalize_axis(axis);
        if (1.0 - a[2].abs()).abs() < 1e-9 {
            format!("{}deg", format_num(ang, ""))
        } else {
            format!(
                "{} {} {} {}deg",
                format_num(a[0], ""),
                format_num(a[1], ""),
                format_num(a[2], ""),
                format_num(ang, "")
            )
        }
    };
    match (fu, fv) {
        // 双非 none：方向校正角度和（平行）/ 四元数积（异轴）。
        (Some(fa), Some(ga)) => {
            let (axis, ang) = compose_axis_angle(fa, ga);
            Some(ser(axis, ang))
        }
        // none = 恒等：结果 = 对侧原值（none⊕none = none）。
        (None, None) => Some("none".to_string()),
        (None, Some(g)) => Some(ser(g.0, g.1)),
        (Some(f), None) => Some(ser(f.0, f.1)),
    }
}

/// `scale` 属性：add = 逐轴乘 / accumulate = 一基和；none = 恒等 (1,1,1)。
/// canonical 冗余折叠（z==1 且 y==x → 一元、z==1 → 二元、否则三元；gCS
/// individual 串化同口径）。
fn compose_scale_property(accumulate: bool, u: &str, v: &str) -> Option<String> {
    let axes = |s: &str| -> Option<[f64; 3]> {
        if s.trim().eq_ignore_ascii_case("none") {
            return Some([1.0, 1.0, 1.0]);
        }
        match parse_individual_scale(s, None, None)? {
            Tf::Scale(sx, sy) => Some([sx, sy.unwrap_or(sx), 1.0]),
            Tf::ScaleX(x) => Some([x, 1.0, 1.0]),
            Tf::ScaleY(y) => Some([1.0, y, 1.0]),
            Tf::ScaleZ(z) => Some([1.0, 1.0, z]),
            Tf::Scale3d(sx, sy, sz) => Some([sx, sy, sz]),
            _ => None,
        }
    };
    let a = axes(u)?;
    let b = axes(v)?;
    let out = if accumulate {
        [a[0] + b[0] - 1.0, a[1] + b[1] - 1.0, a[2] + b[2] - 1.0]
    } else {
        [a[0] * b[0], a[1] * b[1], a[2] * b[2]]
    };
    let ser = if out[2] == 1.0 {
        if out[1] == out[0] {
            format_num(out[0], "")
        } else {
            format!("{} {}", format_num(out[0], ""), format_num(out[1], ""))
        }
    } else {
        format!(
            "{} {} {}",
            format_num(out[0], ""),
            format_num(out[1], ""),
            format_num(out[2], "")
        )
    };
    Some(ser)
}

/// `translate` 属性 add/accumulate = 逐槽项和（px/% 独立 term；z 槽恒 px；
/// translate 无一基参数两 op 同义）。calc 混合叶（TranslateCalc，k38408）逐槽
/// (px, pct) 双项承载，项和后 render_lp_terms 同串化器。
fn compose_translate_property(u: &str, v: &str) -> Option<String> {
    // 纯型槽 (v, is_pct) → (px, pct) 项展开。
    let unpack = |v: f64, pct: bool| -> (f64, f64) { if pct { (0.0, v) } else { (v, 0.0) } };
    let axes = |s: &str| -> Option<[(f64, f64); 3]> {
        if s.trim().eq_ignore_ascii_case("none") {
            return Some([(0.0, 0.0); 3]);
        }
        match parse_individual_translate(s)? {
            Tf::Translate(x, y) => Some([(x, 0.0), (y, 0.0), (0.0, 0.0)]),
            Tf::TranslateMixed(x, xp, y, yp) => Some([(unpack(x, xp)), (unpack(y, yp)), (0.0, 0.0)]),
            Tf::Translate3d(x, y, z) => Some([(x, 0.0), (y, 0.0), (z, 0.0)]),
            Tf::Translate3dMixed(x, xp, y, yp, z) => Some([(unpack(x, xp)), (unpack(y, yp)), (z, 0.0)]),
            Tf::TranslateCalc(tpx, tpc, tpy, typc, tz) => Some([(tpx, tpc), (tpy, typc), (tz, 0.0)]),
            _ => None,
        }
    };
    let a = axes(u)?;
    let b = axes(v)?;
    // 逐槽项和（px+px / %+% 独立累积；零项折叠纯型直出，混合形
    // `calc(Npx ± P%)` canonical——LP 插值臂同串化器）。
    let slot = |x: (f64, f64), y: (f64, f64)| -> String {
        let (px, pct) = (x.0 + y.0, x.1 + y.1);
        if pct == 0.0 {
            return format!("{}px", super::format_interp_num(px));
        }
        if px == 0.0 {
            return format!("{}%", super::format_interp_num(pct));
        }
        let sign = if px < 0.0 { "-" } else { "+" };
        format!(
            "calc({}% {} {}px)",
            super::format_interp_num(pct),
            sign,
            super::format_interp_num(px.abs())
        )
    };
    let mut out = vec![slot(a[0], b[0]), slot(a[1], b[1])];
    let sz = a[2].0 + b[2].0;
    if sz.abs() > 1e-9 {
        out.push(format!("{}px", super::format_interp_num(sz)));
    }
    // canonical 尾零折叠（translate: 50px ⊕ 50px → `100px` 非 `100px 0px`；
    // 静态 gCS 单/双值形同口径）。
    while out.len() > 1 && matches!(out.last().map(String::as_str), Some("0px") | Some("0%")) {
        out.pop();
    }
    Some(out.join(" "))
}

/// `perspective` 属性：add = px 和 / accumulate = 倒数和（m34 加法 ≡
/// 1/(1/d_u+1/d_v)）；none = +∞——add 任一侧 none 结果保持 none（WPT
/// perspective-composition addFrom/addTo none 块），accumulate 1/∞ = 0 取对侧
/// 原值，none⊕none = none。
fn compose_perspective_property(accumulate: bool, u: &str, v: &str) -> Option<String> {
    let parse = |s: &str| -> Option<Option<f64>> {
        let t = s.trim();
        if t.eq_ignore_ascii_case("none") {
            return Some(None);
        }
        super::parse_px_strict(t).map(Some)
    };
    let a = parse(u)?;
    let b = parse(v)?;
    let combined = match (a, b) {
        (Some(x), Some(y)) => {
            // CSS Transforms 2 perspective property: add and accumulate are both
            // length addition (acc-per-property expects 10px ⊕ 10px = 20px).
            let _ = accumulate;
            Some(x + y)
        }
        // add：none = 无穷远（perspective none 语义 = 距离 +∞，非零元）→ 任一侧
        // none 和为 none（WPT perspective-composition `underlying 100px addFrom
        // 100px addTo none` 期望组合端点保持 raw none → none↔length 离散插值）。
        // accumulate（倒数和）：1/∞ = 0 → none 侧取对侧原值。
        (Some(x), None) | (None, Some(x)) if accumulate => Some(x),
        (Some(_), None) | (None, Some(_)) => None,
        (None, None) => None,
    };
    Some(match combined {
        Some(d) => format!("{}px", super::format_interp_num(d)),
        None => "none".to_string(),
    })
}

/// `perspective-origin` add = 逐轴 LP 加（关键字经文法单源
/// [`zero_css_parser::values::parse_transform_origin`] 归一 %；k283
/// transform-origin 臂同构）。calc 叶经 [`super::parse_lp_terms`]。
fn compose_perspective_origin(u: &str, v: &str) -> Option<String> {
    let fs = zero_css_parser::values::parse_transform_origin(u.trim())?;
    let ts = zero_css_parser::values::parse_transform_origin(v.trim())?;
    let to_terms = |lv: &LengthValue, text: &str| -> Option<(f64, f64)> {
        match lv {
            LengthValue::Percentage(p) => Some((0.0, *p)),
            LengthValue::Px(p) => Some((*p, 0.0)),
            LengthValue::Calc(_) => super::parse_lp_terms(text),
            _ => None,
        }
    };
    let mut out = Vec::with_capacity(2);
    for (uv, ut, av, at) in [
        (&fs.x, fs.x_text.as_str(), &ts.x, ts.x_text.as_str()),
        (&fs.y, fs.y_text.as_str(), &ts.y, ts.y_text.as_str()),
    ] {
        let (Some((upx, upc)), Some((apx, apc))) = (to_terms(uv, ut), to_terms(av, at)) else {
            return None;
        };
        out.push(super::render_lp_terms(upx + apx, upc + apc));
    }
    Some(out.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::FRAC_1_SQRT_2;

    fn compose(acc: bool, name: &str, u: &str, v: &str) -> Option<String> {
        compose_transform_property(
            name,
            if acc {
                &AnimationCompositionValue::Accumulate
            } else {
                &AnimationCompositionValue::Add
            },
            u,
            v,
        )
    }

    fn approx(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    // WPT transform-translate-composition.html accumulate 混合列表：underlying
    // 缺位函数（rotate(90deg)）原样保留，配对 translate 逐位累加。
    #[test]
    fn accumulate_mixed_list_unmatched_function_preserved() {
        // translateX(100px) rotate(90deg) ⊕ₐ translateX(200px)
        // = translateX(300px) rotate(90deg)（at=1，页 L155 期望族）。
        assert_eq!(
            compose(
                true,
                "transform",
                "translateX(100px) rotate(90deg)",
                "translateX(200px)"
            )
            .as_deref(),
            Some("translate3d(300px, 0px, 0px) rotate(90deg)")
        );
        // rotate(45deg) skew(10deg, 20deg) ⊕ₐ rotate(225deg)（at=1，页 L160）：
        // rotate 逐位累加 45+225=270，skew 缺位保留。
        assert_eq!(
            compose(true, "transform", "rotate(45deg) skew(10deg, 20deg)", "rotate(225deg)").as_deref(),
            Some("rotate3d(0, 0, 1, 270deg) skew(10deg, 20deg)")
        );
    }

    /// 矩阵约定锚：rotZ/rotX/rotY 六组符号事实（WPT rotX(90) flat 直证）。
    #[test]
    fn fn_matrix4_rotation_sign_facts() {
        let rz = fn_matrix4(&Tf::Rotate(90.0)).unwrap();
        assert!(approx(rz[1][0], 1.0) && approx(rz[0][1], -1.0) && approx(rz[0][0], 0.0));
        let rx = fn_matrix4(&Tf::RotateX(90.0)).unwrap();
        assert!(approx(rx[1][2], -1.0) && approx(rx[2][1], 1.0));
        let ry = fn_matrix4(&Tf::RotateY(90.0)).unwrap();
        assert!(approx(ry[0][2], 1.0) && approx(ry[2][0], -1.0));
    }

    /// 2D 列约定 roundtrip：skewX/skewY/rotate(±90)（skewY 仅列约定可表达）。
    #[test]
    fn mat2_roundtrip() {
        for m in [
            [1.0, 1.0, 0.0, 1.0, 0.0, 0.0],  // skewX(45) = matrix(1,0,tan,1)
            [1.0, 0.0, 1.0, 1.0, 0.0, 0.0],  // skewY(45) = matrix(1,tan,0,1)
            [0.0, 1.0, -1.0, 0.0, 0.0, 0.0], // rotate(90)
            [FRAC_1_SQRT_2, -FRAC_1_SQRT_2, FRAC_1_SQRT_2, FRAC_1_SQRT_2, 0.0, 0.0], // rotate(-45)
        ] {
            let (t, s0, s1, k) = mat2_decompose(m).unwrap();
            let r = mat2_recompose(t, s0, s1, k);
            for i in 0..4 {
                assert!(approx(r[i], m[i]), "idx {i}: {} vs {}", r[i], m[i]);
            }
        }
    }

    /// skewX(45)⊕ₐskewY(45) = matrix(1, 1, 0.5, 1.5, 0, 0)（WPT
    /// transform-skew-composition accumulate 精确期望）。
    #[test]
    fn skewx_plus_skewy_accumulate() {
        let out = compose(true, "transform", "skewX(45deg)", "skewY(45deg)").unwrap();
        assert_eq!(out, "matrix(1, 1, 0.5, 1.5, 0, 0)");
    }

    /// rot90⊕ₐI：2D matrix 对分解加法恒等元 + 平移和（WPT
    /// transform-matrix-composition accumulate）。
    #[test]
    fn mat2_accumulate_identity_element() {
        let a = [0.0, 1.0, -1.0, 0.0, 200.0, 0.0];
        let i = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
        let out = mat2_accumulate(a, i).unwrap();
        for (x, y) in out.iter().zip(a.iter()) {
            assert!(approx(*x, *y));
        }
    }

    /// 4×4 roundtrip：rotZ(±45)/rotY(±45)/rotX(90)/scale(-1,1)/复合 skew·scale·
    /// rot·translate（列约定符号修正 + flip 分支 + 上三角 R·U，k38419）。
    #[test]
    fn mat4_roundtrip() {
        let cases: Vec<Vec<Tf>> = vec![
            vec![Tf::Rotate(45.0)],
            vec![Tf::Rotate(-45.0)],
            vec![Tf::RotateY(45.0)],
            vec![Tf::RotateY(-45.0)],
            vec![Tf::RotateX(90.0)],
            vec![Tf::Scale(-1.0, Some(1.0))],
            vec![
                Tf::Skew(30.0, None),
                Tf::Scale(2.0, Some(3.0)),
                Tf::Rotate(20.0),
                Tf::Translate(10.0, 5.0),
            ],
            vec![Tf::Rotate3d(1.0, 1.0, 0.0, 45.0), Tf::Translate3d(100.0, 0.0, 0.0)],
        ];
        for fns in cases {
            let m = matrix4_of_list(&fns).unwrap();
            let d = mat4_decompose(&m).unwrap();
            let r = mat4_recompose(&d);
            for i in 0..4 {
                for j in 0..4 {
                    assert!(approx(r[i][j], m[i][j]), "M[{i}][{j}]: {} vs {}", r[i][j], m[i][j]);
                }
            }
        }
    }

    /// perspective() 对 accumulate：倒数和 10⊕10 → 5（m34 加法）。
    #[test]
    fn perspective_pair_reciprocal_add() {
        let out = compose(true, "transform", "perspective(10px)", "perspective(10px)").unwrap();
        assert_eq!(out, "perspective(5px)"); // transform_function_to_css px 后缀
    }

    /// transform add = 拼接。
    #[test]
    fn transform_list_add_concat() {
        let out = compose(false, "transform", "rotate(40deg)", "rotate(50deg)").unwrap();
        assert_eq!(out, "rotate(40deg) rotate(50deg)");
    }

    /// scale 族 accumulate 一基和：scale(2,4)⊕ₐscaleZ(3) = scale3d(2,4,3)。
    #[test]
    fn scale_list_accumulate_one_based() {
        let out = compose(true, "transform", "scale(2, 4)", "scaleZ(3)").unwrap();
        assert_eq!(out, "scale3d(2, 4, 3)");
    }

    /// rotate 属性 add：平行轴角度和（WPT [1 2 3 40]⊕[2 4 6 10] → 轴(0.27,
    /// 0.53, 0.8) 角 50）；异轴四元数积（rotateX45⊕rotateY30 ≡ 拼接积）。
    #[test]
    fn rotate_property_axis_sum() {
        let out = compose(false, "rotate", "1 2 3 40deg", "2 4 6 10deg").unwrap();
        let (_, ang) = parse_rotate_endpoint(out.as_str()).unwrap().unwrap();
        assert!(approx(ang, 50.0));
        // 异轴：四元数积 ≡ 拼接积矩阵。
        let prod = compose(false, "rotate", "x 45deg", "y 30deg").unwrap();
        let (pa, pang) = parse_rotate_endpoint(prod.as_str()).unwrap().unwrap();
        let concat = matrix4_of_list(&[Tf::RotateX(45.0), Tf::RotateY(30.0)]).unwrap();
        let d = mat4_decompose(&concat).unwrap();
        let (ca, cang) = quat_to_axis_angle(&d.quat);
        // prod 轴经 2 位小数串化回读（normalizeValue 粒度）→ 容差 1e-2/1e-3。
        assert!(
            (pang - cang).abs() < 1e-2 && (dot3(normalize_axis(pa), normalize_axis(ca)) - 1.0).abs() < 1e-3,
            "prod={prod} axis={pa:?} ang={pang} vs decomposed {ca:?} {cang}"
        );
    }

    /// scale 属性：add 逐轴乘 `2 1⊕3 1 → 6 1`；accumulate 一基和；none 恒等、
    /// none⊕none = `1`。
    #[test]
    fn scale_property_semantics() {
        assert_eq!(compose(false, "scale", "2 1", "3 1").unwrap(), "6 1");
        // 单值 `3` = scale(3,3)（双轴）→ 一基和 [4, 6]。
        assert_eq!(compose(true, "scale", "2 4", "3").unwrap(), "4 6");
        assert_eq!(compose(true, "scale", "none", "none").unwrap(), "1");
        assert_eq!(compose(false, "scale", "none", "2 1").unwrap(), "2 1");
    }

    /// translate 属性逐槽加：px 保形、none 全零、尾 0 折叠。
    #[test]
    fn translate_property_slot_add() {
        assert_eq!(
            compose(false, "translate", "10px 20px", "30px 40px").unwrap(),
            "40px 60px"
        );
        assert_eq!(
            compose(false, "translate", "none", "100px 200px 10px").unwrap(),
            "100px 200px 10px"
        );
        assert_eq!(compose(false, "translate", "50px", "50px").unwrap(), "100px");
    }

    /// perspective 属性：add/accumulate 均按长度和（WPT accumulation-per-property
    /// 期望 10px⊕10px=20px）；none = +∞（add 任一侧 none 保持 none，accumulate 取
    /// 对侧原值）。
    #[test]
    fn perspective_property_semantics() {
        assert_eq!(compose(false, "perspective", "10px", "50px").unwrap(), "60px");
        assert_eq!(compose(true, "perspective", "10px", "10px").unwrap(), "20px");
        // add：none = +∞（WPT perspective-composition addFrom/addTo none 块——
        // 组合端点保持 raw none → none↔length 离散插值）。
        assert_eq!(compose(false, "perspective", "none", "100px").unwrap(), "none");
        assert_eq!(compose(false, "perspective", "100px", "none").unwrap(), "none");
        assert_eq!(compose(false, "perspective", "none", "none").unwrap(), "none");
        // accumulate：1/∞ = 0 → none 侧取对侧原值。
        assert_eq!(compose(true, "perspective", "none", "100px").unwrap(), "100px");
    }

    /// 近平行轴角度和：underlying 经 6 位小数序列化回读后轴差 ~6e-7，须判平行
    /// 走角度和（此前 1e-9 门入四元数积 → 旋转和相消后偏离项主导积轴 → 垃圾
    /// 轴，k38359 rotate P2F 勘形）。
    #[test]
    fn rotate_property_near_parallel_axes_angle_sum() {
        // 6 位小数回读形 underlying ⊕ 整数轴 keyframe（1 2 3 ∝ 2 4 6）。
        let u = "0.267261 0.534522 0.801784 90deg";
        assert_eq!(
            compose(false, "rotate", u, "2 4 6 270deg").unwrap(),
            "0.267261 0.534522 0.801784 360deg"
        );
        assert_eq!(
            compose(false, "rotate", "2 4 6 270deg", u).unwrap(),
            "0.267261 0.534522 0.801784 360deg"
        );
    }

    /// matrix-composition block3（4×4 分解插值）：rotX90·translate(100,100,0) ↔
    /// rotX90·scale(2) at(0.5) → 平移 (50, 0, 50)（WPT 期望 m41=50/m43=50 验证
    /// post-multiply 语义）。
    #[test]
    fn decompose_interpolation_translation_lerp() {
        let out = interpolate_transform_3d(
            "rotateX(90deg) translate(100px, 100px)",
            "rotateX(90deg) scale(2, 2)",
            0.5,
        )
        .unwrap();
        let Some(Tf::Matrix3d(flat)) = parse_transform(out.as_str())
            .map(|v| match v {
                TransformValue::List(f) => f.into_iter().next(),
                TransformValue::None => None,
            })
            .and_then(|f| f)
        else {
            panic!("expected matrix3d, got {out}");
        };
        let m = mat4_from_flat(&flat);
        // 平移 = 第 4 列 M[0..2][3]（flat a13/a14/a15）：R·t = rotX90·(100,100,0)
        // = (100, 0, 100)，t=0.5 → (50, 0, 50)（WPT 期望同形）。
        assert!(approx(m[0][3], 50.0), "m41={}", m[0][3]);
        assert!(approx(m[1][3], 0.0), "m42={}", m[1][3]);
        assert!(approx(m[2][3], 50.0), "m43={}", m[2][3]);
    }

    /// matrix3d 分解加法：T(100)·R(1,1,0,45)⊕ₐ 同体 → 平移翻倍（WPT
    /// tx100+rot45⊕ₐtx100=tx200+rot45）。
    #[test]
    fn mat4_accumulate_translation_doubles() {
        // translateX(100) 先于 rotate3d（WPT matrix-composition block2 underlying
        // 注释序）→ 合成平移 = t 未旋（100, 0, 0）；⊕ₐ 同体 → 200。
        let m = matrix4_of_list(&[Tf::Translate3d(100.0, 0.0, 0.0), Tf::Rotate3d(1.0, 1.0, 0.0, 45.0)]).unwrap();
        let out = mat4_accumulate(&m, &m).unwrap();
        assert!(approx(out[0][3], 200.0), "m41={}", out[0][3]);
        assert!(approx(out[1][3], 0.0));
    }

    /// perspective 行 k38415 起按 spec §13.1.1 提取（roundtrip 还原原矩阵）；
    /// 零尺度（不可逆）仍 mat2 分解 None（replace 回落）。
    #[test]
    fn non_invertible_falls_back_to_none() {
        let m = matrix4_of_list(&[Tf::Perspective(10.0)]).unwrap();
        let d = mat4_decompose(&m).expect("perspective(10px) decomposes per spec §13.1.1");
        assert!((d.perspective[2] - (-0.1)).abs() < 1e-12, "p={:?}", d.perspective);
        assert!(approx(d.perspective[3], 1.0), "p={:?}", d.perspective);
        let back = mat4_recompose(&d);
        for i in 0..4 {
            for j in 0..4 {
                assert!(approx(m[i][j], back[i][j]), "[{i}][{j}] {} vs {}", m[i][j], back[i][j]);
            }
        }
        let sing = [0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        assert!(mat2_decompose(sing).is_none());
    }

    #[test]
    fn fn_matrix4_perspective_depth_floor() {
        // 深度下限 1px：0.1px / 0 / 负深度一并钳 → m34 = −1（k38406 勘形——
        // verify-reftests perspective(0px) 静态面（过渡不启动 from 串化）期望
        // matrix3d m34=−1 而非恒等）。
        for d in [0.1_f64, 0.0, -5.0] {
            let m = fn_matrix4(&Tf::Perspective(d)).unwrap();
            assert_eq!(m[3][2], -1.0, "d={d} m34={}", m[3][2]);
        }
        // 正常深度不钳：10px → m34 = −0.1。
        let m = fn_matrix4(&Tf::Perspective(10.0)).unwrap();
        assert!((m[3][2] - (-0.1)).abs() < 1e-12, "m34={}", m[3][2]);
    }
}
