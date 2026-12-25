//! R5191：transform 函数列表插值（css-transforms-1 §13.2 #decomposing-a-2d-matrix /
//! css-transforms-2 §14 #interpolation-of-transforms）。
//!
//! 插值策略（与 [`crate::animation::interpolate_property_value`] 的 filter 臂同型）：
//! - 同长同序同函数逐参数线性插值；k38358r2 起 3D 函数面（translate3d/scaleZ/
//!   scale3d/rotateX/rotateY/rotate3d/perspective）进入逐参臂（css-transforms-2
//!   #interpolation-of-transforms）；
//! - 旋转族跨形按轴配对（rotate/rotateX/rotateY/rotateZ/rotate3d）：同轴线性角、
//!   异轴 raw quaternion slerp（无最短路径归一）；
//! - perspective 倒数插值（1/lerp(1/d0,1/d1)，none=∞），结果 ≤0 → 函数从输出剔除；
//! - matrix ↔ matrix 走 2D Gram-Schmidt 列分解（θ/sx/sy/shear 分量 lerp 后按
//!   R(θ)·Shear·S 重组，k38402 起 shear 面不再拒离散），非可逆/秩退化 → 离散；
//! - `none` 一侧展开为对侧函数序列的恒等对应；
//! - 同长列表咨询通道逐位 matrix 回退（gate 通道不进，007 教训）；matrix3d 对
//!   k38415 起按 §14 特规走 4×4 分解插值（gate/consult 同进，spec 级可插值对）；
//! - 异构列表（长度不匹配）→ 离散。

use zero_css_parser::values::{TransformFunction as Tf, TransformValue, parse_transform};

use crate::js_dom_bridge::computed_style::{transform_function_to_css, transform_list_matrix_2d, transform_to_css};

/// 插值 `transform` 属性两个计算值字符串，返回插值结果的序列化形态；返回 `None`
/// 表示不可插值（调用方按 `t > 0.5` 离散切换，css-transforms-2 同款回退）。
/// `matrix_fallback`：同种函数配对失败后的异种 2D matrix 分解插值升级臂——动画
/// 咨询通道（css-animations/waapi/keyframe）恒 `true`（css-transforms-2
/// #interpolation-of-transforms 配对失败按矩阵插值）；可插值性 gate
///（`interpolate_property_value_strict`）与 registered @property 面传 `false`——
/// allow-discrete 离散过渡与非注册属性离散语义依赖 gate 保持 None（007 页
/// allow-discrete 12 P2F 教训：gate 与 consult 同开 fallback → 离散步进被连续
/// matrix 插值覆盖）。
pub(crate) fn interpolate_transform_value(from: &str, to: &str, t: f64, matrix_fallback: bool) -> Option<String> {
    let from_v = parse_transform(from)?;
    let to_v = parse_transform(to)?;
    match (from_v, to_v) {
        (TransformValue::None, TransformValue::None) => Some("none".to_string()),
        // none ↔ 列表：none 展开为对侧函数序列的恒等对应（css-transforms-2
        // #interpolation-of-transforms：none 与列表插值按恒等函数补齐）。
        (TransformValue::None, TransformValue::List(tl)) => {
            let il = identity_list(&tl)?;
            let out = lerp_lists(&il, &tl, t)?;
            Some(transform_to_css(&out))
        }
        (TransformValue::List(fl), TransformValue::None) => {
            let il = identity_list(&fl)?;
            let out = lerp_lists(&fl, &il, t)?;
            Some(transform_to_css(&out))
        }
        (TransformValue::List(fl), TransformValue::List(tl)) => {
            // 同种函数逐参插值优先（保 % 单位/逐函数语义）；异种 2D 升 matrix 分解
            // 插值（css-transforms-2 #interpolation-of-transforms：函数列表无法逐项
            // 配对时按矩阵插值）。k239 起必然出现 matrix ↔ 函数列表混形态：WAAPI
            // neutral/inherit 端点由 shim 缺帧合成读 gCS（matrix face）物化，对侧
            // 为函数列表——旧离散回退塌成端点值（006 页 8 P2F＝got 恒 from/to）。
            if let Some(out) = lerp_lists(&fl, &tl, t) {
                return Some(transform_to_css(&out));
            }
            // k38361：不同长列表短侧尾补恒等函数再逐项配对（css-transforms-1
            // #interpolation-of-transforms：长度不齐先以恒等变换函数补齐，逐项
            // 可配对则逐函数插值——transform-interpolation-003
            // `skewX(10rad)↔skewX(20rad) scaleZ(2)` 期望函数级 skew/scaleZ 双
            // 线性，整列表矩阵分解只对齐端点、中点偏差大）。补齐位成对可插值才
            // 接管；仍失配（如 `translate↔scale translate` 位置互换）→ None 落
            // 回矩阵链。函数级配对非矩阵回退，gate/consult 双通道同进。
            if fl.len() != tl.len()
                && let Some(out) = lerp_padded_lists(&fl, &tl, t)
            {
                return Some(transform_to_css(&out));
            }
            if !matrix_fallback {
                return None;
            }
            // 整列表 2D 矩阵分解优先于逐位回退（css-transforms-2
            // #interpolation-of-transforms：列表不可逐项配对时按**全列表**矩阵
            // 分解插值——k38358r2r2 顺序翻转：list-interpolation 语料
            // `scale(2) rotate(0) translate(100px)↔rotate(720) scale(2) translate(200px)`
            // 期望整列表分解（rotate 720≡0 折叠后 scale 恒 2、tx lerp 250），
            // 逐位分解产错配矩阵（got scale 2.19，2 P2F 勘形定谳）。
            // 真 2D 门：含 3D 形（rotateX/Y 投影、translate3d/scale3d 丢 z、scaleZ
            // 恒等投影、matrix3d 投影）不入回退——2D 投影有损，translateZ 对塌恒等
            // matrix（钉测 test_3d_functions_discrete 教训），3D 对保离散语义。
            if fl.iter().all(is_2d_function) && tl.iter().all(is_2d_function) {
                let fm = transform_list_matrix_2d(&fl)?;
                let tm = transform_list_matrix_2d(&tl)?;
                let m = lerp_matrix(
                    fm[0], fm[1], fm[2], fm[3], fm[4], fm[5], //
                    tm[0], tm[1], tm[2], tm[3], tm[4], tm[5], t,
                )?;
                return Some(transform_function_to_css(&m));
            }
            // k38358r2：同长列表逐位 matrix 回退（仅动画咨询通道）——整列表 2D 门
            // 拒收（混 2D/3D 同长列表）后的次级回退：异种 2D 函数位按位矩阵分解
            // 插值、含 3D 函数的失配位维持 None（3D 分解挂账）。gate 通道
            //（matrix_fallback=false）不进——离散语义依赖 gate None（007 页 12 P2F
            // 教训：gate 与 consult 同开回退 → 离散步进被连续覆盖）。
            if fl.len() == tl.len() {
                let mut out = Vec::with_capacity(fl.len());
                let mut ok = true;
                for (f, g) in fl.iter().zip(tl.iter()) {
                    match lerp_function(f, g, t) {
                        Some(Some(x)) => out.push(x),
                        _ if is_2d_function(f) && is_2d_function(g) => {
                            let fm = transform_list_matrix_2d(std::slice::from_ref(f))?;
                            let tm = transform_list_matrix_2d(std::slice::from_ref(g))?;
                            match lerp_matrix(
                                fm[0], fm[1], fm[2], fm[3], fm[4], fm[5], //
                                tm[0], tm[1], tm[2], tm[3], tm[4], tm[5], t,
                            ) {
                                Some(m) => out.push(m),
                                None => {
                                    ok = false;
                                    break;
                                }
                            }
                        }
                        _ => {
                            ok = false;
                            break;
                        }
                    }
                }
                if ok {
                    return Some(transform_to_css(&TransformValue::List(out)));
                }
            }
            // 刀 k38359：整列表 4×4 分解插值尾级（仅动画咨询通道）——
            // matrix-composition「Matrix decomposition cases」异种列表
            //（rotX90+translate ↔ rotX90+scale）期望 css-transforms-2 §13.1 分解
            // lerp（translation/scale/skew 线性 + quaternion slerp + recompose）。
            // gate 通道不进（离散语义，007 页 12 P2F 教训同口径）。
            if let Some(out) = super::transform_compose::interpolate_transform_3d(from, to, t) {
                return Some(out);
            }
            None
        }
    }
}

/// `rotate` 属性轴角端点插值（css-transforms-2 #rotate-property，k38358r2）：
/// `none | <angle> | [x|y|z|<number>{3}] && <angle>` → raw quaternion slerp
///（[`slerp_axis_angle`]：同轴线性角、异轴 slerp、无最短路径归一）。none 端点 =
/// 对侧轴恒等旋转（WPT `none→7 -8 9 400grad` at(-1)=`0.5 -0.57 0.65 -400grad`，
/// grad 换算 deg 后数值比较同形）。canonical：z 平行轴裸 `<angle>deg`（与 RotateZ
/// 存储回显同形，纯 angle 对 echo 恒等），其余归一化轴 4 token。关键字端点解析
/// 失败 → None（非插值对，调用方离散）。
pub(crate) fn interpolate_rotate_axis_angle(from: &str, to: &str, t: f64) -> Option<String> {
    let f = parse_rotate_endpoint(from)?;
    let g = parse_rotate_endpoint(to)?;
    let norm = |mut ax: [f64; 3]| {
        let len = (ax[0] * ax[0] + ax[1] * ax[1] + ax[2] * ax[2]).sqrt();
        if len > 1e-12 {
            ax = [ax[0] / len, ax[1] / len, ax[2] / len];
        } else {
            ax = [0.0, 0.0, 1.0];
        }
        ax
    };
    let ser = |axis: [f64; 3], ang: f64| {
        if (1.0 - axis[2].abs()).abs() < 1e-9 {
            format!("{ang}deg")
        } else {
            format!("{} {} {} {ang}deg", axis[0], axis[1], axis[2])
        }
    };
    match (f, g) {
        (Some((fa, fang)), Some((ga, gang))) => {
            let (axis, ang) = slerp_axis_angle((norm(fa), fang), (norm(ga), gang), t);
            Some(ser(axis, ang))
        }
        (Some((fa, fang)), None) => Some(ser(norm(fa), crate::animation::lerp(fang, 0.0, t))),
        (None, Some((ga, gang))) => Some(ser(norm(ga), crate::animation::lerp(0.0, gang, t))),
        (None, None) => Some("none".to_string()),
    }
}

/// `rotate` 属性端点解析；`None` = 端点为 `none`（恒等旋转）。
pub(crate) fn parse_rotate_endpoint(s: &str) -> Option<Option<([f64; 3], f64)>> {
    let toks: Vec<&str> = s.split_whitespace().collect();
    match toks.len() {
        1 if toks[0] == "none" => Some(None),
        1 => parse_angle_deg_any(toks[0]).map(|a| Some(([0.0, 0.0, 1.0], a))),
        2 => {
            let axis = match toks[0].to_ascii_lowercase().as_str() {
                "x" => [1.0, 0.0, 0.0],
                "y" => [0.0, 1.0, 0.0],
                "z" => [0.0, 0.0, 1.0],
                // `<number> <angle>` 非文法形（css-transforms-2 number{3} 三轴俱全）。
                _ => return None,
            };
            parse_angle_deg_any(toks[1]).map(|a| Some((axis, a)))
        }
        4 => {
            let x: f64 = toks[0].parse().ok()?;
            let y: f64 = toks[1].parse().ok()?;
            let z: f64 = toks[2].parse().ok()?;
            Some(Some(([x, y, z], parse_angle_deg_any(toks[3])?)))
        }
        _ => None,
    }
}

/// 角度 token → 度数（deg/grad/rad/turn 换算；裸数字 = deg，与
/// css-parser parse_angle 裸数口径一致）。
fn parse_angle_deg_any(s: &str) -> Option<f64> {
    let s = s.trim();
    for (suf, k) in [
        ("grad", 0.9_f64),
        ("deg", 1.0),
        ("rad", 180.0 / std::f64::consts::PI),
        ("turn", 360.0),
    ] {
        if let Some(v) = s.strip_suffix(suf) {
            return v.trim().parse::<f64>().ok().map(|v| v * k);
        }
    }
    s.parse::<f64>().ok()
}

/// 真 2D 函数判定（[`interpolate_transform_value`] matrix 回退门）：3D 形与其
/// 2D 投影形不入回退——投影有损（见 List-List 臂注）。
fn is_2d_function(f: &Tf) -> bool {
    matches!(
        f,
        Tf::Translate(_, _)
            | Tf::TranslateMixed(..)
            | Tf::TranslateXMixed(..)
            | Tf::TranslateYMixed(..)
            | Tf::TranslateX(_)
            | Tf::TranslateY(_)
            | Tf::Rotate(_)
            | Tf::RotateZ(_)
            | Tf::Scale(_, _)
            | Tf::ScaleX(_)
            | Tf::ScaleY(_)
            | Tf::Skew(_, _)
            | Tf::Matrix(..)
    )
}

/// 对侧函数序列的恒等对应列表；无恒等语义的函数（perspective）→ `None`。
fn identity_list(fns: &[Tf]) -> Option<Vec<Tf>> {
    fns.iter().map(identity_of).collect()
}

/// 单函数恒等形态（css-transforms-2 #interpolation-of-transforms none 展开与
/// k38358r2 同长列表恒等补齐共用）。
pub(crate) fn identity_of(f: &Tf) -> Option<Tf> {
    Some(match f {
        Tf::Translate(_, _) => Tf::Translate(0.0, 0.0),
        Tf::TranslateMixed(_, txp, _, typ) => Tf::TranslateMixed(0.0, *txp, 0.0, *typ),
        Tf::Translate3dMixed(..) => Tf::Translate3dMixed(0.0, false, 0.0, false, 0.0),
        // k38408：calc 混合槽恒等（全零——z 槽零值折叠 canonical）。
        Tf::TranslateCalc(..) => Tf::TranslateCalc(0.0, 0.0, 0.0, 0.0, 0.0),
        Tf::TranslateXMixed(_, pct) => Tf::TranslateXMixed(0.0, *pct),
        Tf::TranslateYMixed(_, pct) => Tf::TranslateYMixed(0.0, *pct),
        Tf::TranslateX(_) => Tf::TranslateX(0.0),
        Tf::TranslateY(_) => Tf::TranslateY(0.0),
        Tf::Rotate(_) => Tf::Rotate(0.0),
        Tf::RotateZ(_) => Tf::RotateZ(0.0),
        Tf::Scale(_, sy) => Tf::Scale(1.0, sy.map(|_| 1.0)),
        Tf::ScaleX(_) => Tf::ScaleX(1.0),
        Tf::ScaleY(_) => Tf::ScaleY(1.0),
        Tf::Skew(_, ay) => Tf::Skew(0.0, ay.map(|_| 0.0)),
        Tf::Matrix(..) => Tf::Matrix(1.0, 0.0, 0.0, 1.0, 0.0, 0.0),
        // k38358r2：3D 函数恒等形态（none ↔ 3D 列表按恒等函数补齐后逐位插值）。
        Tf::Translate3d(..) => Tf::Translate3d(0.0, 0.0, 0.0),
        Tf::ScaleZ(_) => Tf::ScaleZ(1.0),
        Tf::Scale3d(..) => Tf::Scale3d(1.0, 1.0, 1.0),
        Tf::RotateX(_) => Tf::RotateX(0.0),
        Tf::RotateY(_) => Tf::RotateY(0.0),
        // 恒等旋转复用对侧轴 → 与 rotate3d 配对走同轴线性角（WPT `none→rotate3d(0,1,0,450deg)`
        // at(0.25)=`rotate3d(0, 1, 0, 112.5deg)`）。
        Tf::Rotate3d(x, y, z, _) => Tf::Rotate3d(*x, *y, *z, 0.0),
        // perspective 恒等 = ∞（倒数 1/d = 0；Tf::Perspective 载荷无 ∞ 形，
        // 挂账——perspective 对走 pairwise 倒数通道）。
        Tf::Perspective(_) => return None,
        // k38415：matrix3d 恒等 = 4×4 单位阵（css-transforms-2 §2 identity
        // transform function）——none↔matrix3d 展开后按 §14 特规走 4×4 分解
        // 插值（此前返 None → 全离散，transform-interpolation-005 116F 主面）。
        Tf::Matrix3d(_) => Tf::Matrix3d(Box::new([
            1.0, 0.0, 0.0, 0.0, //
            0.0, 1.0, 0.0, 0.0, //
            0.0, 0.0, 1.0, 0.0, //
            0.0, 0.0, 0.0, 1.0,
        ])),
    })
}

/// 同长同序同函数逐参数插值；不满足 → `None`（离散回退）。k38358r2：perspective
/// 倒数插值可产出 ≤0（函数剔除语义，`10px→1px` at(-1) 期望仅余 translateZ），
/// 故逐位结果为双层 `Option<Option<Tf>>`——外层 `None` = 位不可配对（整表离散），
/// 内层 `None` = 该函数从输出剔除。
fn lerp_lists(fl: &[Tf], tl: &[Tf], t: f64) -> Option<TransformValue> {
    if fl.len() != tl.len() {
        return None;
    }
    let mut out = Vec::with_capacity(fl.len());
    for (f, g) in fl.iter().zip(tl.iter()) {
        // 内层 None = perspective 剔除位（倒数插值 ≤0 → 该函数从输出列表消失）。
        if let Some(x) = lerp_function(f, g, t)? {
            out.push(x);
        }
    }
    Some(TransformValue::List(out))
}

/// 不同长列表恒等补齐后逐项配对（k38361，css-transforms-1
/// #interpolation-of-transforms）：短侧尾部追加长侧对应恒等函数，补齐后走
/// [`lerp_lists`]；补齐位与原位仍失配 → None（调用方落回矩阵链，位置互换形
/// `translate(10px)↔scale(2) translate(10px)` 不适用补齐）。
fn lerp_padded_lists(fl: &[Tf], tl: &[Tf], t: f64) -> Option<TransformValue> {
    let (sh, lo) = if fl.len() < tl.len() { (fl, tl) } else { (tl, fl) };
    let mut padded: Vec<Tf> = sh.to_vec();
    for f in &lo[sh.len()..] {
        padded.push(identity_of(f)?);
    }
    if fl.len() < tl.len() {
        lerp_lists(&padded, tl, t)
    } else {
        lerp_lists(fl, &padded, t)
    }
}

/// 旋转函数族的轴角视图：`(归一化轴, 角度deg)`。rotate/rotateZ 轴 z、rotateX 轴
/// x、rotateY 轴 y、rotate3d 轴归一化；零长轴（非法语法）→ None。k38358r2 旋转
/// 族统一判据（css-transforms-2 #interpolation-of-transforms：rotate 家族跨形按
/// 轴配对——`rotateX(90deg)↔rotate3d(50,0,0,180deg)` 同轴角度 lerp、
/// `rotate(45deg)↔rotate3d(0,0,-1,45deg)` z 轴角度 lerp）。
pub(crate) fn rotation_view(f: &Tf) -> Option<([f64; 3], f64)> {
    let (axis, ang) = match f {
        Tf::Rotate(a) | Tf::RotateZ(a) => ([0.0, 0.0, 1.0], *a),
        Tf::RotateX(a) => ([1.0, 0.0, 0.0], *a),
        Tf::RotateY(a) => ([0.0, 1.0, 0.0], *a),
        Tf::Rotate3d(x, y, z, a) => {
            let len = (x * x + y * y + z * z).sqrt();
            if len < 1e-12 {
                return None;
            }
            ([x / len, y / len, z / len], *a)
        }
        _ => return None,
    };
    Some((axis, ang))
}

/// raw quaternion slerp（k38358 census 全量实证；**无最短路径 dot 取反**——
/// 同轴对必须保持线性角外推：`100deg→-100deg` at(-1)=`300deg`）。同轴（叉积 ≈0
/// 或 dot>1-ε）走轴角直接 lerp；异轴 raw slerp 公式 `k0·p + k1·q`（Ω=acos(dot)）。
fn slerp_axis_angle(fa: ([f64; 3], f64), ga: ([f64; 3], f64), t: f64) -> ([f64; 3], f64) {
    let ((fax, fang), (gax, gang)) = (fa, ga);
    let cross = [
        fax[1] * gax[2] - fax[2] * gax[1],
        fax[2] * gax[0] - fax[0] * gax[2],
        fax[0] * gax[1] - fax[1] * gax[0],
    ];
    let q = |axis: [f64; 3], ang: f64| {
        let h = ang.to_radians() / 2.0;
        (h.cos(), h.sin() * axis[0], h.sin() * axis[1], h.sin() * axis[2])
    };
    let dot4 = |p: (f64, f64, f64, f64), r: (f64, f64, f64, f64)| p.0 * r.0 + p.1 * r.1 + p.2 * r.2 + p.3 * r.3;
    let cr_len = (cross[0] * cross[0] + cross[1] * cross[1] + cross[2] * cross[2]).sqrt();
    // 容差 1e-5（≈5.7e-4°）：端点轴经 6 位小数 computed 值序列化回读差 ~6e-7，
    // 须与合成侧 [`transform_compose::axes_parallel`] 同口径判平行（k38359）。
    if cr_len < 1e-5 || dot4(q(fax, fang), q(gax, gang)) > 1.0 - 1e-9 {
        return (fax, crate::animation::lerp(fang, gang, t));
    }
    let p = q(fax, fang);
    let r = q(gax, gang);
    let omega = dot4(p, r).clamp(-1.0, 1.0).acos();
    let so = omega.sin();
    let k0 = ((1.0 - t) * omega).sin() / so;
    let k1 = (t * omega).sin() / so;
    let w = (k0 * p.0 + k1 * r.0).clamp(-1.0, 1.0);
    let ang = (2.0 * w.acos()).to_degrees();
    let sv = (1.0 - w * w).sqrt();
    // 零角（sin(θ/2)≈0）轴不稳定 → 跟随 to 轴（WPT `none↔rotate3d` at(0) 期望
    // `x 0deg` 形态，轴取 to 侧）。
    let axis = if sv < 1e-9 {
        gax
    } else {
        [
            (k0 * p.1 + k1 * r.1) / sv,
            (k0 * p.2 + k1 * r.2) / sv,
            (k0 * p.3 + k1 * r.3) / sv,
        ]
    };
    (axis, ang)
}

/// perspective() 倒数插值（css-transforms-1；WPT `100px↔25px` at(0.5)=`40px`、
/// `100px↔none` at(0.5)=`200px`）。none 承载 +∞（1/d = 0）；一侧 d=0 退化线性
///（WPT `0px↔3px` at(0.5)=`1.5px`）。
fn lerp_perspective(d0: f64, d1: f64, t: f64) -> Option<f64> {
    let clamp = |d: f64| if d.is_finite() { d.max(1.0) } else { d };
    let (d0, d1) = (clamp(d0), clamp(d1));
    if (d0 > 0.0 || d0.is_infinite()) && (d1 > 0.0 || d1.is_infinite()) {
        // 正有限/∞ 对：倒数插值。倒数和 < 0（外插越过深度零点，WPT
        // `perspective(10px)↔perspective(1px)` at(−1) 期望仅 translateZ 保留）→
        // None（调用方剔除该函数）；= 0（none↔none 双 +∞）→ +∞ 即 `perspective(none)`
        //（computed-value 页期望面）；小正深度外插由 matrix face 1px 钳收口。
        let inv = |x: f64| if x.is_infinite() { 0.0 } else { 1.0 / x };
        let inv_d = crate::animation::lerp(inv(d0), inv(d1), t);
        (inv_d >= 0.0).then_some(1.0 / inv_d)
    } else {
        // 含 0（或负）端点退化线性；结果深度钳 1px 下限（css-transforms-1
        // perspective()；Blink kPerspectiveDepthMinimum 混入插值结果）。k38406
        // 勘形：`perspective(0px)↔perspective(0px)` at(0.5)（双侧深度 +∞）期望
        // `perspective(1px)`——旧 d≤0 → None 剔除该函数投影成 2D identity，
        // 静态面 matrix3d 真积后两侧失配（verify-reftests P2F 2 键）。
        let d = crate::animation::lerp(d0, d1, t);
        (!d.is_nan()).then_some(d.max(1.0))
    }
}

/// 同种函数逐参数插值；异种/3D 失配 → 外层 `None`（离散回退）。
fn lerp_function(f: &Tf, g: &Tf, t: f64) -> Option<Option<Tf>> {
    // 端点 verbatim：t==0/1 的插值结果即端点本身（css-transforms-1
    // #interpolation-of-transforms）——输出源函数原样（保 raw 轴分量与原始
    // 函数形），与 oracle（参考元素静态串化端点字面量）同形。此前端点也走
    // slerp，归一化轴把 rotate3d(1,1,0,90deg) 端点串化成 rotate3d(0.71,0.71,0,…)
    // 失配 from 字面量（transform-001 端点键 P2F 勘形定谳；base 离散翻转
    // 天然 verbatim）。外插（t<0 / t>1）不在此列，仍走完整插值公式。
    if t == 0.0 {
        return Some(Some(f.clone()));
    }
    if t == 1.0 {
        return Some(Some(g.clone()));
    }
    // k38415：matrix3d 对特规（css-transforms-2 #interpolation-of-transform-functions
    // 「Special rules apply to <matrix()>, <matrix3d()> and <perspective()>」）
    // ——先转 4×4 矩阵再按 §13.1 分解插值。此前无臂落 `_ => None` 全离散
    //（transform-interpolation-005 116F 主面）。
    if let (Tf::Matrix3d(..), Tf::Matrix3d(..)) = (f, g) {
        let fs = transform_to_css(&TransformValue::List(vec![f.clone()]));
        let gs = transform_to_css(&TransformValue::List(vec![g.clone()]));
        let s = super::transform_compose::interpolate_transform_3d(&fs, &gs, t)?;
        return match parse_transform(&s) {
            Some(TransformValue::List(mut l)) if l.len() == 1 => Some(Some(l.pop().unwrap())),
            _ => None,
        };
    }
    // 旋转族统一轴判先行（rotate/rotateX/rotateY/rotateZ/rotate3d 跨形配对）。
    if let (Some(fa), Some(ga)) = (rotation_view(f), rotation_view(g)) {
        let (axis, ang) = slerp_axis_angle(fa, ga, t);
        let out = match (f, g) {
            // 同形保持原函数形态（`rotate↔rotate3d(z 轴)` 期望 `rotate(0deg)`）。
            (Tf::Rotate(_), Tf::Rotate(_)) => Tf::Rotate(ang),
            (Tf::RotateX(_), Tf::RotateX(_)) => Tf::RotateX(ang),
            (Tf::RotateY(_), Tf::RotateY(_)) => Tf::RotateY(ang),
            (Tf::RotateZ(_), Tf::RotateZ(_)) => Tf::RotateZ(ang),
            // 跨形：同轴保持 from 形，异轴输出 rotate3d（归一化轴）。
            _ if {
                let cr = [
                    fa.0[1] * ga.0[2] - fa.0[2] * ga.0[1],
                    fa.0[2] * ga.0[0] - fa.0[0] * ga.0[2],
                    fa.0[0] * ga.0[1] - fa.0[1] * ga.0[0],
                ];
                (cr[0] * cr[0] + cr[1] * cr[1] + cr[2] * cr[2]).sqrt() < 1e-9
            } =>
            {
                match f {
                    Tf::Rotate(_) => Tf::Rotate(ang),
                    Tf::RotateZ(_) => Tf::RotateZ(ang),
                    Tf::RotateX(_) => Tf::RotateX(ang),
                    Tf::RotateY(_) => Tf::RotateY(ang),
                    // 同轴 rotate3d 保 from 侧 raw 轴分量——oracle（参考元素
                    // gCS）串化保声明轴原形（rotate3d(7,8,9,…) 不归一），tick
                    // 输出经 slerp 归一化产 (0.5,0.57,0.65) 失配（transform-001
                    // 同轴对 12 P2F 勘形定谳）。
                    _ => {
                        if let Tf::Rotate3d(x, y, z, _) = f {
                            Tf::Rotate3d(*x, *y, *z, ang)
                        } else {
                            Tf::Rotate3d(axis[0], axis[1], axis[2], ang)
                        }
                    }
                }
            }
            // 跨形异轴：恒等端点（角 ≡ 0 mod 360）→ 对侧函数形 raw 角 lerp
            //（css-transforms-1 #interpolation-of-transforms rotate3d 恒等规则：
            // rotateX(0deg)↔rotateY(900deg) at(-1) 期望 rotateY(-900deg)。角保持
            // raw 不归一——-900 与轴翻转的 180deg 矩阵同构，但输出须经与 oracle
            //（参考元素静态串化）同管线才恒等；此前的轴翻转归一产 rotate3d 形
            // 串化失配（transform-001 24 P2F 勘形定谳）。双恒等取 from 形。
            // 双非零异轴维持 raw slerp → rotate3d 形（真 3D 矩阵分解挂账）。
            _ if fa.1 % 360.0 == 0.0 || ga.1 % 360.0 == 0.0 => {
                let (proto, ang) = if ga.1 % 360.0 != 0.0 {
                    (g, crate::animation::lerp(fa.1, ga.1, t))
                } else {
                    (f, crate::animation::lerp(fa.1, ga.1, t))
                };
                match proto {
                    Tf::Rotate(_) => Tf::Rotate(ang),
                    Tf::RotateX(_) => Tf::RotateX(ang),
                    Tf::RotateY(_) => Tf::RotateY(ang),
                    Tf::RotateZ(_) => Tf::RotateZ(ang),
                    Tf::Rotate3d(x, y, z, _) => Tf::Rotate3d(*x, *y, *z, ang),
                    _ => return None,
                }
            }
            _ => Tf::Rotate3d(axis[0], axis[1], axis[2], ang),
        };
        return Some(Some(out));
    }
    Some(Some(match (f, g) {
        (Tf::Translate(ax, ay), Tf::Translate(bx, by)) => {
            Tf::Translate(crate::animation::lerp(*ax, *bx, t), crate::animation::lerp(*ay, *by, t))
        }
        // 混合百分比：逐分量同单位（%↔% / px↔px）数值插值（同一盒子参照下线性
        // 等价）；单位不一致 → 离散（跨单位插值须 layout 长度，动画层无盒信息）。
        (Tf::TranslateMixed(ax, ap, ay, ayp), Tf::TranslateMixed(bx, bp, by, byp)) => {
            if ap != bp || ayp != byp {
                return None;
            }
            Tf::TranslateMixed(
                crate::animation::lerp(*ax, *bx, t),
                *ap,
                crate::animation::lerp(*ay, *by, t),
                *ayp,
            )
        }
        (Tf::Translate3dMixed(ax, ap, ay, ayp, az), Tf::Translate3dMixed(bx, bp, by, byp, bz)) => {
            if ap != bp || ayp != byp {
                return None;
            }
            Tf::Translate3dMixed(
                crate::animation::lerp(*ax, *bx, t),
                *ap,
                crate::animation::lerp(*ay, *by, t),
                *ayp,
                crate::animation::lerp(*az, *bz, t),
            )
        }
        // k38408：calc 混合槽形逐项 lerp（(px,pct) 双项载体无同型约束，全值域
        // 可插；端点零项折叠复现端点形）。
        (Tf::TranslateCalc(ax, ap, ay, ayp, az), Tf::TranslateCalc(bx, bp, by, byp, bz)) => Tf::TranslateCalc(
            crate::animation::lerp(*ax, *bx, t),
            crate::animation::lerp(*ap, *bp, t),
            crate::animation::lerp(*ay, *by, t),
            crate::animation::lerp(*ayp, *byp, t),
            crate::animation::lerp(*az, *bz, t),
        ),
        (Tf::TranslateXMixed(av, ap), Tf::TranslateXMixed(bv, bp)) => {
            if ap != bp {
                return None;
            }
            Tf::TranslateXMixed(crate::animation::lerp(*av, *bv, t), *ap)
        }
        (Tf::TranslateYMixed(av, ap), Tf::TranslateYMixed(bv, bp)) => {
            if ap != bp {
                return None;
            }
            Tf::TranslateYMixed(crate::animation::lerp(*av, *bv, t), *ap)
        }
        (Tf::TranslateX(a), Tf::TranslateX(b)) => Tf::TranslateX(crate::animation::lerp(*a, *b, t)),
        (Tf::TranslateY(a), Tf::TranslateY(b)) => Tf::TranslateY(crate::animation::lerp(*a, *b, t)),
        // scale(sx) ≡ scale(sx, sx)（css-transforms-1 #funcdef-scale），None 先归一。
        (Tf::Scale(ax, ay), Tf::Scale(bx, by)) => {
            let ay = ay.unwrap_or(*ax);
            let by = by.unwrap_or(*bx);
            let sx = crate::animation::lerp(*ax, *bx, t);
            let sy = crate::animation::lerp(ay, by, t);
            if (sx - sy).abs() < 1e-9 {
                Tf::Scale(sx, None)
            } else {
                Tf::Scale(sx, Some(sy))
            }
        }
        (Tf::ScaleX(a), Tf::ScaleX(b)) => Tf::ScaleX(crate::animation::lerp(*a, *b, t)),
        (Tf::ScaleY(a), Tf::ScaleY(b)) => Tf::ScaleY(crate::animation::lerp(*a, *b, t)),
        // skew(ax) ≡ skew(ax, 0)（css-transforms-1 #funcdef-skew），None 归一为 0。
        (Tf::Skew(ax, ay), Tf::Skew(bx, by)) => {
            let ay = ay.unwrap_or(0.0);
            let by = by.unwrap_or(0.0);
            let rx = crate::animation::lerp(*ax, *bx, t);
            let ry = crate::animation::lerp(ay, by, t);
            if ry.abs() < 1e-9 {
                Tf::Skew(rx, None)
            } else {
                Tf::Skew(rx, Some(ry))
            }
        }
        (Tf::Matrix(a1, a2, a3, a4, a5, a6), Tf::Matrix(b1, b2, b3, b4, b5, b6)) => {
            lerp_matrix(*a1, *a2, *a3, *a4, *a5, *a6, *b1, *b2, *b3, *b4, *b5, *b6, t)?
        }
        // k38358r2：3D 函数逐参臂（css-transforms-2 #interpolation-of-transforms）。
        (Tf::Translate3d(ax, ay, az), Tf::Translate3d(bx, by, bz)) => Tf::Translate3d(
            crate::animation::lerp(*ax, *bx, t),
            crate::animation::lerp(*ay, *by, t),
            crate::animation::lerp(*az, *bz, t),
        ),
        (Tf::Scale3d(ax, ay, az), Tf::Scale3d(bx, by, bz)) => Tf::Scale3d(
            crate::animation::lerp(*ax, *bx, t),
            crate::animation::lerp(*ay, *by, t),
            crate::animation::lerp(*az, *bz, t),
        ),
        (Tf::ScaleZ(a), Tf::ScaleZ(b)) => Tf::ScaleZ(crate::animation::lerp(*a, *b, t)),
        // perspective 倒数插值；d≤0 → 内层 None（输出列表剔除该函数）。
        (Tf::Perspective(a), Tf::Perspective(b)) => match lerp_perspective(*a, *b, t) {
            Some(d) => Tf::Perspective(d),
            None => return Some(None),
        },
        // 其余异种/3D（matrix3d 等）：离散回退（既有默认臂同语义）。
        _ => return None,
    }))
}

/// matrix ↔ matrix 2D 分解插值。参数化 = R(θ)·Shear(sh)·S(sx, sy)（列向量、
/// 列主序 matrix(a,b,c,d)：M 列1 = sx·R·e1 纯净，列2 含 shear 自由度）——
/// Gram-Schmidt 列分解（css-transforms-1 §13.2 #decomposing-a-2d-matrix +
/// Chromium/Skia 4×4 分解的 2D 投影，skew = 列2 投影/正交分量）。k38402：旧实现
/// 把「残差恒等」当分解守卫，含 shear/非均匀 scale 的对（WPT
/// transform-interpolation-005 `matrix(1,0,0,7)↔matrix(7,0,1,1)` 族）被拒离散
/// 跳端点（126F）——shear 现作为独立分量参与 lerp（at(0.5) expected
/// `matrix(4,0,2,4)`：c = lerp(sh_a,sh_b,t)·lerp(sy_a,sy_b,t) 三家对齐实证）。
/// 非可逆（轴长 0）与秩退化（列2 ∥ 列1，shear 完全吸收）→ `None` 离散。
#[allow(clippy::too_many_arguments)]
fn lerp_matrix(
    aa: f64,
    ab: f64,
    ac: f64,
    ad: f64,
    ae: f64,
    af: f64, //
    ba: f64,
    bb: f64,
    bc: f64,
    bd: f64,
    be: f64,
    bf: f64,
    t: f64,
) -> Option<Tf> {
    let (atx, aty) = (ae, af);
    let (btx, bty) = (be, bf);
    // --- A 端分解：θ 从列1（(a,b)）读（shear 不污染列1），列2 去旋转后
    // (sh·k, k) 形提 shear；flip 符号随 sx（列1）/sy（列2 去旋转 y 分量）自然携带。
    let (mut s0a, mut s1a) = (aa.hypot(ab), ac.hypot(ad));
    // 行列式 < 0 → 镜像：翻转单位向量点积较小的轴（规范 flip 步骤）。
    if aa * ad - ab * ac < 0.0 {
        if aa < ad {
            s0a = -s0a;
        } else {
            s1a = -s1a;
        }
    }
    if s0a == 0.0 || s1a == 0.0 {
        return None;
    }
    let mut angle_a = (ab / s0a).atan2(aa / s0a).to_degrees();
    let (cs_a, sn_a) = (angle_a.to_radians().cos(), angle_a.to_radians().sin());
    // 列2 单位向量去旋转（R(−θ)）；flip 已把 det 归正 → y 分量 > 0。
    let (c2ax, c2ay) = (ac / s1a, ad / s1a);
    let a2x = cs_a * c2ax + sn_a * c2ay;
    let a2y = -sn_a * c2ax + cs_a * c2ay;
    if a2y.abs() < 1e-12 {
        return None;
    }
    let sh_a = a2x / a2y;
    let sy_a = s1a * a2y;

    let (mut s0b, mut s1b) = (ba.hypot(bb), bc.hypot(bd));
    if ba * bd - bb * bc < 0.0 {
        if ba < bd {
            s0b = -s0b;
        } else {
            s1b = -s1b;
        }
    }
    if s0b == 0.0 || s1b == 0.0 {
        return None;
    }
    let mut angle_b = (bb / s0b).atan2(ba / s0b).to_degrees();
    let (cs_b, sn_b) = (angle_b.to_radians().cos(), angle_b.to_radians().sin());
    let (c2bx, c2by) = (bc / s1b, bd / s1b);
    let b2x = cs_b * c2bx + sn_b * c2by;
    let b2y = -sn_b * c2bx + cs_b * c2by;
    if b2y.abs() < 1e-12 {
        return None;
    }
    let sh_b = b2x / b2y;
    let sy_b = s1b * b2y;

    // 插值预处理（规范）：x/y 轴交叉翻转 → 双端 scale 取负 + 角度 ±180° 补偿
    //（R(θ±180)·S(−sx,−sy)·Shear(sh) ≡ R(θ)·S(sx,sy)·Shear(sh)，sh 不动）。
    let (mut sx_a, mut sy_a) = (s0a, sy_a);
    if (sx_a < 0.0 && sy_b < 0.0) || (sy_a < 0.0 && s0b < 0.0) {
        sx_a = -sx_a;
        sy_a = -sy_a;
        angle_a += if angle_a < 0.0 { 180.0 } else { -180.0 };
    }
    if angle_a == 0.0 {
        angle_a = 360.0;
    }
    if angle_b == 0.0 {
        angle_b = 360.0;
    }
    if (angle_a - angle_b).abs() > 180.0 {
        if angle_a > angle_b {
            angle_a -= 360.0;
        } else {
            angle_b -= 360.0;
        }
    }

    // 各分量线性插值：sx/sy/sh/θ/tx/ty（css-transforms-1
    // #interpolation-of-decomposed-2d-matrix-values：分量逐一 lerp）。
    let sx = crate::animation::lerp(sx_a, s0b, t);
    let sy = crate::animation::lerp(sy_a, sy_b, t);
    let sh = crate::animation::lerp(sh_a, sh_b, t);
    let angle = crate::animation::lerp(angle_a, angle_b, t);
    let tx = crate::animation::lerp(atx, btx, t);
    let ty = crate::animation::lerp(aty, bty, t);

    // 重组（R(θ)·Shear(sh)·S(sx, sy)，列主序）：列1 = sx·(cs, sn) 纯净；
    // 列2 = sy·(sh·cs − sn, sh·sn + cs)。sh = 0 严格退化为 R(θ)·diag(sx, sy)
    //（与旧残差恒等实现逐位同形，纯 rotate/scale/translate 对零漂移）。
    // |sin|<1e-9 吸收 360°/0° 三角函数舍入尾差，避免序列化出现 1e-16 级噪声
    //（渲染不可见，仅数值整洁）。
    let rad = angle.to_radians();
    let (cs, sn) = {
        let (c, s) = (rad.cos(), rad.sin());
        (
            if c.abs() < 1e-9 { 0.0 } else { c },
            if s.abs() < 1e-9 { 0.0 } else { s },
        )
    };
    let a = cs * sx;
    let b = sn * sx;
    let c = sy * (sh * cs - sn);
    let d = sy * (sh * sn + cs);
    Some(Tf::Matrix(a, b, c, d, tx, ty))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn interp(from: &str, to: &str, t: f64) -> Option<String> {
        interpolate_transform_value(from, to, t, true)
    }

    #[test]
    fn test_matrix_scale_midpoint() {
        // transform-interpolation-matrix 驱动案形：matrix scale 1→2 中点 1.5。
        let out = interp("matrix(1,0,0,1,0,0)", "matrix(2,0,0,2,0,0)", 0.5).expect("可插值");
        assert!(out.contains("matrix(1.5, 0, 0, 1.5, 0, 0)"), "got {out}");
    }

    #[test]
    fn test_matrix_rotation_halfway_quarter_turn() {
        // identity → matrix(-1,0,0,-1)（= rotate 180°）：规范 0→360 归一后中点 270°
        //（与 -90° 同渲染），残差恒等、行列式 1。
        let out = interp("matrix(1,0,0,1,0,0)", "matrix(-1,0,0,-1,0,0)", 0.5).expect("可插值");
        let v = parse_transform(&out).unwrap();
        let TransformValue::List(fns) = v else {
            panic!("expected list, got {v:?}")
        };
        let Tf::Matrix(a, b, c, d, _, _) = fns[0] else {
            panic!("expected matrix, got {:?}", fns[0])
        };
        assert!((a.abs() - 0.0) < 1e-9 && (d.abs() - 0.0) < 1e-9, "四分之一转 {out}");
        assert!((b * c + 1.0).abs() < 1e-9, "行列式分量积 -1（旋转非镜像）{out}");
    }

    #[test]
    fn test_rotate_function_lerp() {
        let out = interp("rotate(0deg)", "rotate(360deg)", 0.5).expect("可插值");
        assert_eq!(out, "rotate(180deg)");
    }

    #[test]
    fn test_none_expands_to_identity() {
        let out = interp("none", "rotate(180deg)", 0.5).expect("可插值");
        assert_eq!(out, "rotate(90deg)");
        let out = interp("translate(100px, 40px)", "none", 0.5).expect("可插值");
        assert_eq!(out, "translate(50px, 20px)");
    }

    #[test]
    fn test_function_list_pairwise() {
        // 驱动案全形：matrix(...) rotate(...) → matrix(...) rotate(...) 同构列表。
        let out = interp(
            "matrix(1,0,0,1,0,0) rotate(0deg)",
            "matrix(2,0,0,2,0,0) rotate(360deg)",
            0.5,
        )
        .expect("可插值");
        assert!(out.contains("matrix(1.5, 0, 0, 1.5, 0, 0)"), "got {out}");
        assert!(out.contains("rotate(180deg)"), "got {out}");
    }

    #[test]
    fn test_mismatched_lists_matrix_fallback() {
        // 长度不同 / 函数异种：k239 前 None（调用方离散切换）。
        // k239：同数异种列表 fallback=true 升 matrix 分解插值（css-transforms-2
        // 配对失败按矩阵插值）；fallback=false（strict gate / registered 面）保 None
        // 离散。异数列表（5 函数 vs 1 函数）matrix 组合后仍可分解插值——同升级。
        assert_eq!(
            interp("translate(10px)", "rotate(90deg)", 0.5),
            Some("matrix(0.707107, 0.707107, -0.707107, 0.707107, 5, 0)".to_string())
        );
        assert_eq!(
            interpolate_transform_value("translate(10px)", "rotate(90deg)", 0.5, false),
            None
        );
        // k38361 起 pad 逐函数插值先于整列表分解接管（css-transforms-1
        // #interpolation-of-transforms 恒等补齐）——语义同 matrix(1.5, 0, 0, 1.5,
        // 10, 0)（gCS 层解析恒等），串形变函数列表；整列表分解路径由上方
        // `translate↔rotate` 失配钉测继续钉住。
        assert_eq!(
            interp("translate(10px)", "translate(10px) scale(2)", 0.5),
            Some("translate(10px, 0px) scale(1.5)".to_string())
        );
    }

    #[test]
    fn test_waapi_neutral_matrix_endpoint_fallback() {
        // k239 006 页形：WAAPI neutral/inherit 端点 shim 缺帧合成读 gCS（matrix
        // face）物化 ↔ 函数列表对侧——异种 2D 升 matrix 插值；旧离散回退塌端点值
        //（at(±t) got 恒 from/to，8 P2F）。at(2) 外域不钳（lerp 线性外推）。
        assert_eq!(
            interp("matrix(1, 0, 0, 1, 10, 0)", "translate(20px)", 0.25),
            Some("matrix(1, 0, 0, 1, 12.5, 0)".to_string())
        );
        assert_eq!(
            interp("matrix(1, 0, 0, 1, 30, 0)", "translate(20px)", 2.0),
            Some("matrix(1, 0, 0, 1, 10, 0)".to_string())
        );
    }

    #[test]
    fn test_3d_functions_discrete() {
        // k38358r2：translateZ 进逐参插值（css-transforms-1 §interpolation-of-transform-functions）。
        assert_eq!(
            interp("translateZ(10px)", "translateZ(20px)", 0.5),
            Some("translate3d(0px, 0px, 15px)".to_string())
        );
        // k38415：matrix3d ↔ none 按 §14 特规走 4×4 分解插值（恒等对中点 =
        // 恒等；真 2D 结果保 matrix() 形）。
        assert_eq!(
            interp("matrix3d(1,0,0,0, 0,1,0,0, 0,0,1,0, 0,0,0,1)", "none", 0.5),
            Some("matrix(1, 0, 0, 1, 0, 0)".to_string())
        );
    }

    #[test]
    fn test_invalid_input_discrete() {
        assert_eq!(interp("garbage(", "rotate(90deg)", 0.5), None);
    }

    #[test]
    fn test_endpoints_round_trip() {
        // rotate(30°)·scale(1.5,2)·translate(15,25) 组合：端点插值序列化后与
        // 原值同语义（format_num 三位小数舍入内）。
        let from = "matrix(1.299038105676658,0.75,-1,1.7320508075688774,-5.514428414850132,54.551270189221935)";
        let to = "matrix(2,0,0,2,0,0)";
        assert_eq!(interp(from, to, 0.0).unwrap(), normalize(from));
        assert_eq!(interp(from, to, 1.0).unwrap(), normalize(to));
        // k38402：含 shear 的矩阵（列非正交）→ R(θ)·Shear·S 分解线性插值，
        // 不再离散跳端点（css-transforms-1 §13.2 Gram-Schmidt 列分解）。
        assert_eq!(
            interp("matrix(1,0.5,0,1,0,0)", "matrix(2,0,0,2,0,0)", 0.5),
            Some("matrix(1.51731, 0.358189, 0.0196232, 1.49162, 0, 0)".to_string())
        );
    }

    #[test]
    fn test_matrix_shear_lerp_wpt_005() {
        // k38402 钉测：css-transforms interpolation 005 页 Chromium aligned 数值。
        // `matrix(1,0,0,7)↔matrix(7,0,1,1)` at(0.5)：c = lerp(sh)·lerp(sy) = 0.5·4，
        // 旧残差守卫离散跳端点（got from/to）。
        assert_eq!(
            interp("matrix(1,0,0,7,0,0)", "matrix(7,0,1,1,0,0)", 0.5),
            Some("matrix(4, 0, 2, 4, 0, 0)".to_string())
        );
        // at(-1) 外域线性外推不钳。
        assert_eq!(
            interp("matrix(1,0,0,7,0,0)", "matrix(7,0,1,1,0,0)", -1.0),
            Some("matrix(-5, 0, -13, 13, 0, 0)".to_string())
        );
        // none 端点展开恒等列表后同走 lerp_matrix（组 4 形）。
        assert_eq!(
            interp("none", "matrix(7,0,2,2,6,0)", 0.25),
            Some("matrix(2.5, 0, 0.3125, 1.25, 1.5, 0)".to_string())
        );
    }

    /// 端点经插值序列化后与原值同语义（规范化空白）。
    fn normalize(s: &str) -> String {
        let v = parse_transform(s).unwrap();
        transform_to_css(&v)
    }

    // ---- k38358r2：3D 函数臂 / 旋转族统一 / perspective 倒数 / rotate 属性轴角 ----

    #[test]
    fn test_rotate3d_same_axis_linear_extrapolation() {
        // 同轴 = 线性角、无最短路径归一（WPT rotate3d(0,1,0,0deg→450deg)：
        // at(-1)=-450、at(2)=900）。
        assert_eq!(
            interp("rotate3d(0, 1, 0, 0deg)", "rotate3d(0, 1, 0, 450deg)", -1.0),
            Some("rotate3d(0, 1, 0, -450deg)".to_string())
        );
        assert_eq!(
            interp("rotate3d(0, 1, 0, 0deg)", "rotate3d(0, 1, 0, 450deg)", 2.0),
            Some("rotate3d(0, 1, 0, 900deg)".to_string())
        );
    }

    #[test]
    fn test_none_expands_to_3d_identity() {
        // none ↔ rotate3d：恒等旋转复用对侧轴 → 同轴线性（WPT at(0.25)=112.5deg）。
        let out = interp("none", "rotate3d(0, 1, 0, 450deg)", 0.25).expect("可插值");
        assert!(out.contains("112.5"), "got {out}");
        // none ↔ translate3d：全零恒等。
        let out = interp("none", "translate3d(4px, 8px, 12px)", 0.5).expect("可插值");
        assert!(out.contains("2px"), "got {out}");
    }

    #[test]
    fn test_perspective_reciprocal_interpolation() {
        // 倒数插值（WPT perspective(100px)↔perspective(25px) at(0.5)=perspective(40px)）。
        let out = interp("perspective(100px)", "perspective(25px)", 0.5).expect("可插值");
        assert!(out.contains("40px"), "got {out}");
        // none = ∞（1/d = 0）：100px↔none at(0.5)=200px。
        let out = interp("perspective(100px)", "perspective(none)", 0.5).expect("可插值");
        assert!(out.contains("200px"), "got {out}");
        // d=0 退化线性（WPT perspective(0px)↔perspective(3px) at(0.5)=1.5px）。
        let out = interp("perspective(0px)", "perspective(3px)", 0.5).expect("可插值");
        assert!(out.contains("1.5px"), "got {out}");
    }

    #[test]
    fn test_perspective_drops_nonpositive_result() {
        // 倒数结果 ≤0 → perspective 从输出列表剔除（WPT 10px→1px at(-1) 仅余 translateZ）。
        let out = interp(
            "perspective(10px) translateZ(0.5px)",
            "perspective(1px) translateZ(0.5px)",
            -1.0,
        )
        .expect("可插值");
        assert!(!out.contains("perspective"), "got {out}");
        assert!(out.contains("0.5px"), "got {out}");
    }

    #[test]
    fn test_translate3d_scale3d_lerp() {
        let out = interp(
            "translate3d(100px, 200px, 300px)",
            "translate3d(200px, 300px, 400px)",
            0.5,
        )
        .expect("可插值");
        assert!(out.contains("150px"), "got {out}");
        let out = interp("scale3d(2, 2, 2)", "scale3d(4, 4, 4)", 0.5).expect("可插值");
        assert!(out.contains("scale3d(3, 3, 3)"), "got {out}");
    }

    #[test]
    fn test_rotate_property_axis_angle_slerp() {
        // 同轴线性外推（WPT rotate `0 1 0 100deg↔0 1 0 -100deg` at(-1)=`0 1 0 300deg`）。
        assert_eq!(
            interpolate_rotate_axis_angle("0 1 0 100deg", "0 1 0 -100deg", -1.0),
            Some("0 1 0 300deg".to_string())
        );
        // z 轴裸 angle canonical（纯 angle 对 echo 恒等）。
        assert_eq!(
            interpolate_rotate_axis_angle("45deg", "45deg", 0.5),
            Some("45deg".to_string())
        );
        // none 端点 = 对侧轴恒等（WPT none→7 -8 9 400grad at(-1)：轴归一化、角 -360deg）。
        let out = interpolate_rotate_axis_angle("none", "7 -8 9 400grad", -1.0).expect("可插值");
        assert!(out.contains("-360"), "got {out}");
    }

    #[test]
    fn test_per_position_matrix_fallback_consult_only() {
        // 同长列表异种 2D 位：咨询通道逐位矩阵插值（WPT translateX(100px)↔translateY(200px)
        // at(0.25)=`translate(75px, 50px)`）；gate 通道维持 None（007 离散语义）。
        let consult =
            interpolate_transform_value("translateX(100px)", "translateY(200px)", 0.25, true).expect("可插值");
        assert!(consult.contains("75"), "got {consult}");
        assert_eq!(
            interpolate_transform_value("translateX(100px)", "translateY(200px)", 0.25, false),
            None
        );
    }

    #[test]
    fn test_lerp_perspective_reciprocal_linear_floor_domains() {
        // 正有限对：倒数插值（WPT 100px↔25px at(0.5)=40px）。
        assert_eq!(lerp_perspective(100.0, 25.0, 0.5), Some(40.0));
        // 含 0 端点退化线性（WPT 0px↔3px at(0.5)=1.5px），不受 1px 下限影响。
        assert_eq!(lerp_perspective(0.0, 3.0, 0.5), Some(1.5));
        // 双 0（深度 +∞）内点 → 1px 下限钳（Blink kPerspectiveDepthMinimum；
        // verify-reftests perspective(0px)↔perspective(0px) at(0.5) 期望 perspective(1px)）。
        assert_eq!(lerp_perspective(0.0, 0.0, 0.5), Some(1.0));
        // 外插倒数和变号 → None（剔除该函数；WPT 10px↔1px at(−1) 期望仅 translateZ）。
        assert_eq!(lerp_perspective(10.0, 1.0, -1.0), None);
        // 外插小正深度（WPT 1px↔10px at(−1) 倒数和 1.9 → 0.526px 原样返回，
        // matrix face 侧 1px 钳收口）。
        let d = lerp_perspective(1.0, 10.0, -1.0).expect("正深度");
        assert!((d - 1.0 / 1.9).abs() < 1e-12, "got {d}");
        // 双 ∞（perspective(none) 对）→ +∞ 原样（csm 面 `perspective(none)` 期望）。
        assert_eq!(lerp_perspective(f64::INFINITY, f64::INFINITY, 0.5), Some(f64::INFINITY));
    }
}
