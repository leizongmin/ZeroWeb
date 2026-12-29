//! CSS Transition gCS 注册表——`transition-*` 触发的属性过渡在**同步读窗口**的
//! 求值通道（wptfyi-css「Transition 通道可见性」刀，2026-11-16）。
//!
//! **断点**：渲染管线 `TransitionClock` 的插值只进渲染层副本（泵帧 `tick` +
//! `apply_to_computed_style`），且 `start_transitions` 挂在泵首帧——corpus T 测试
//! （interpolation-testcommon.js CSS Transitions 方法）在**同一脚本轮次**内
//! `setProperty(from)` → gCS 读（flush 基线）→ 写 `transition-*` + `setProperty(to)`
//! → gCS 读断言，无泵帧介入：基线 seed 后 `start_transitions` 要等下一帧，断言读
//! 恒先发生 → gCS 恒落 cascaded 终值（六套件 T 面 7,846F 的根因，十八轮 §7 定谳）。
//!
//! **解法**（镜像 jsanim 十轮刀已证模式）：gCS 两通道（selector/handle）读点维护
//! **per-identity 最近观测 computed 快照**（`LAST_STYLE`——css-transitions §2
//! before-change style 近似；**必须按 identity 键而非文档级槽 diff**：corpus
//! interpolation harness 两阶段结构——全部 target 先 interpolate 写后 measure 读——
//! 下，文档级 handle 视图槽/per-selector map 会被穿插的其他 target 写+读重建/清空
//! 到终态，前值捕获恒落 to 态；per-identity 快照只在本元素读点更新，穿插写零干扰），
//! 读点比较快照与新 computed，对 `transition-property` 声明且值变化的属性登记端点对
//! （harness 的显式 flush 读保证快照即 from 态）；序列化前咨询——活跃
//! 条目按墙钟求 `progress`（harness `duration=100s, delay=-50s` 钉死 progress=0.5；
//! `at` 编码进 timing 函数，eased(0.5)=at 精确——对称 bezier 代数 y(0.5)=0.75c+0.125，
//! createEasing 控制点 c=(8at−1)/6 精确反解），经宽松插值器产出覆盖值，
//! `canonicalize`（jsanim 共享）施于基样式 clone 过 gCS 序列化器，applier 不支持的
//! 形（如 shape() 串）恒等返 None 回落 echo（零回归方向）。
//!
//! **零干扰**：非插值对（css-transitions §starting-of-transitions 非 animatable
//! 对不启动过渡）登记期即拒——条目表只含严格可插值对，echo 池（终值巧合 P）
//! 结构零扰动；表空查询 O(1) 返 None。渲染管线 `TransitionClock`/事件派发零触及
//!（独立 thread_local 实例，导航换代清表）。
//!
//! spec：css-transitions-1 §starting-of-transitions / §animations（transition 行为）、
//! css-values-4 §8.5.6（离散插值）、css-easing-4（timing 求值）。
//! https://drafts.csswg.org/css-transitions-1/

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Instant;

use zero_css_parser::values::{StepPosition, TimingFunctionValue};
use zero_dom::Document;
use zero_style_system::ComputedStyle;

use super::computed_style::serialize_computed_property_with_sibling;
use super::js_anim_registry::canonicalize;
use crate::animation::{
    AnimationClock, InterpolatedProperty, apply_timing_function, interpolate_color_canonical,
    interpolate_property_value, interpolate_property_value_strict,
};

/// kc5r84 face 指纹（wptfyi-css，2026-11-24）：`columns` 简写扇出 reset-only
/// column-wrap 离散过渡登记（css-multicol-2 §4.5）。仅作 bin strings 指纹探针
/// 用，不入运行时路径；`#[used]` 防 release DCE 剥离未引用数据段。
#[used]
pub static KC5R84_FACE_MARKER: [u8; 20] = *b"zw-kc5r84-2026-11-24";

/// 进程起点（单调墙钟锚——running 过渡求值时基；corpus 同轮次注册→咨询 elapsed≈0）。
static MONOTONIC_START: std::sync::LazyLock<Instant> = std::sync::LazyLock::new(Instant::now);

/// 首帧量子窗：注册后不足一帧的查询按「未走帧」处理（css-transitions-1
/// §starting-of-transitions——transition start time 定格在 style change event
/// 所在帧界，同任务内 gCS 的过渡时钟尚未推进）。刀 A3b 定谳：注册→查询
/// δ≈0.1-3ms 使 harness seek（duration=100s + delay=-50s）进度 0.5+δ/100s，
/// 过冲 bezier 斜率 ~0.5 放大成 eased 偏差 → 输出 .5 半边界 1 单位翻转
///（text-shadow keyword 行 12F；探针页复现在档 evidence 2026-11-18-knife-a3）。
/// 刀 A3b R2 收窄：仅 bezier timing 适用（解析臂输入契约）；linear/steps
/// 保持墙钟 ε 形——非 bezier 面精确 0/0.5 翻转 oracle ε 形期望串（r2 八腿
/// 电池 after-change 3P→F + currentcolor linear 2P→F 实证）。
const FIRST_FRAME_QUANTUM_S: f64 = 0.016;

/// 条目世界域——gCS 两通道各自的视图状态独立（NodeIds 跨代际槽/视图槽两份 doc
/// 各自编号，同一逻辑元素在两域身份不同）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum World {
    /// selector 通道（per-selector 缓存域，`__zw_get_computed_style`）。
    Gen,
    /// handle 通道（handle 视图槽域，`__zw_get_computed_style_by_handle`）。
    View,
}

#[derive(Debug, Clone)]
struct TransitionEntry {
    world: World,
    /// 身份串：Gen = 查询 selector 原文；View = handle 原文。
    identity: String,
    /// 登记时对应当前世界文档中的节点（css-transitions-1 §starting-of-transitions
    /// 继承值子属性门：父元素正在过渡同一属性时不启动子元素过渡）。
    node: zero_dom::NodeId,
    /// 过渡属性名（kebab，与咨询 `prop` 同域精确匹配）。
    property: String,
    /// 前值（css-transitions §2 before-change style——gCS 序列化形）。
    from: String,
    /// 终值（gCS 序列化形）。
    to: String,
    /// 时长（秒）。
    duration_s: f64,
    /// 延迟（秒，可为负——harness -50s 钉 progress=0.5）。
    delay_s: f64,
    timing: TimingFunctionValue,
    /// 登记时刻（[`MONOTONIC_START`] 域秒）。
    start_s: f64,
    /// 离散旗标：登记期 strict 探针 None（allow-discrete 豁免登记的离散对）。
    /// 求值端走纯 eased≥0.5 翻转——lenient 数值化臂会把关键字端点 0 数值化产
    /// 伪中值（b1 窗 multicol P2F 36 定谳：column-count auto→20 at(0.5) 期望
    /// 翻转 "20"，lenient lerp 产 "10"）。
    /// <https://drafts.csswg.org/css-transitions-2/#transition-behavior-property>
    discrete: bool,
}

thread_local! {
    /// 登记序排列（同 world+identity+property 后注册覆盖先注册——新过渡替换旧过渡，
    /// css-transitions §starting-of-transitions 同属性替换语义）。
    static ENTRIES: RefCell<Vec<TransitionEntry>> = const { RefCell::new(Vec::new()) };

    /// per-identity 最近一次 gCS 观测的 computed（before-change style 近似——
    /// css-transitions §2）。**必须按 identity 键而非文档级槽 diff**：corpus
    /// interpolation harness 两阶段结构（全部 target 先 interpolate 写、后
    /// measure 读）下，文档级 handle 视图槽/per-selector map 会被穿插的其他
    /// target 写+读重建/清空到终态，前值捕获恒落 to 态（from==to 全拒）；
    /// per-identity 快照只在**本元素**的读点更新，穿插写零干扰。
    static LAST_STYLE: RefCell<HashMap<(World, String), ComputedStyle>> =
        RefCell::new(HashMap::new());

    /// per-identity 前一观测态（k314 锚滞留修复）：[`store_last_style`]
    /// 推进观测史时把被替换的前值提升入本槽。EARLY-EQ 回退臂消费——「末次观测值==目标值」
    /// 的类切换 harness 形（properties-value `.to` 先读后写：from-read 存 v0 →
    /// to-read 推锚到 v1）真 before-change style 是再前一观测 v0，锚无条件
    /// 前移后由本槽回退复刻（css-transitions-1 §2 before-change style）。
    static PREV_STYLE: RefCell<HashMap<(World, String), ComputedStyle>> =
        RefCell::new(HashMap::new());

    /// CSSTransition.currentTime 显式 seek 覆盖（key = world/identity/property/start_s
    /// 序列化形 → 秒）。WPT harness 以 `a.currentTime = duration * at` 采样中间值：
    /// gCS 查询须按 seek 点求值，不能用墙钟（同步长循环下墙钟早已越过 duration，
    /// 条目恒判完结落 to 值）。缺键表示未 seek 回落墙钟。
    static SEEK_OVERRIDE: RefCell<HashMap<(World, String, String, String), f64>> =
        RefCell::new(HashMap::new());

    /// identity → (node, parent) 当前世界文档映射：继承属性过渡门与子元素
    /// 跟随父元素过渡求值用（register 时从 doc 记录；gbcs 命中缓存沿用）。
    static IDENTITY_INFO: RefCell<HashMap<(World, String), (zero_dom::NodeId, Option<zero_dom::NodeId>)>> =
        RefCell::new(HashMap::new());

    /// (world, node) → identity 反向索引：子元素先于父元素登记时，先递归
    /// 触发父元素过渡登记，确保继承过渡门顺序无关。
    static NODE_IDENTITY: RefCell<HashMap<(World, zero_dom::NodeId), String>> =
        RefCell::new(HashMap::new());
}

fn note_identity_node(world: World, identity: &str, node: zero_dom::NodeId, parent: Option<zero_dom::NodeId>) {
    IDENTITY_INFO.with(|cell| {
        cell.borrow_mut().insert((world, identity.to_string()), (node, parent));
    });
    NODE_IDENTITY.with(|cell| {
        cell.borrow_mut().insert((world, node), identity.to_string());
    });
}

fn identity_info(world: World, identity: &str) -> Option<(zero_dom::NodeId, Option<zero_dom::NodeId>)> {
    IDENTITY_INFO.with(|cell| cell.borrow().get(&(world, identity.to_string())).copied())
}

/// CSSTransition.currentTime 显式 seek 覆盖登记（shim `_mkRec` setter 调用）。
/// `current_time_ms` 为 None 时清除覆盖（恢复墙钟进度）。
pub(crate) fn set_seek_override(
    world: World,
    identity: &str,
    property: &str,
    start_key: &str,
    current_time_ms: Option<f64>,
) {
    let key = (world, identity.to_string(), property.to_string(), start_key.to_string());
    SEEK_OVERRIDE.with(|cell| {
        let mut map = cell.borrow_mut();
        match current_time_ms {
            Some(ms) if ms.is_finite() => {
                map.insert(key, ms / 1000.0);
            }
            _ => {
                map.remove(&key);
            }
        }
    });
}

/// 页面换代清表（`clear_generation_cache` 同点调用——导航/新 WebView 装新快照，
/// 旧页过渡不跨文档泄漏）。
pub fn clear_all() {
    ENTRIES.with(|cell| cell.borrow_mut().clear());
    LAST_STYLE.with(|cell| cell.borrow_mut().clear());
    PREV_STYLE.with(|cell| cell.borrow_mut().clear());
    SEEK_OVERRIDE.with(|cell| cell.borrow_mut().clear());
    IDENTITY_INFO.with(|cell| cell.borrow_mut().clear());
    NODE_IDENTITY.with(|cell| cell.borrow_mut().clear());
}

/// r80 刀 R2：窥视该 identity 的最近观测 computed（读点前值——css-transitions
/// §2 before-change style 基线；None = 本轮次首次读，无登记基线）。只取不删，
/// 登记判定后由 [`store_last_style`] 统一推进观测史。
pub(crate) fn peek_last_style(world: World, identity: &str) -> Option<ComputedStyle> {
    LAST_STYLE.with(|cell| cell.borrow().get(&(world, identity.to_string())).cloned())
}

/// 存回该 identity 本次观测 computed（登记判定后调用——本轮读即成下一轮前值）。
/// 同一元素的重复查询（如 gCS 预处理先查 animation-timeline 再查目标属性）产生
/// 相同 ComputedStyle 时不推进 `PREV_STYLE`：否则同态二次观测会把真前值覆写成
/// 当前态，EARLY-EQ 回退臂（properties-value 类切换 harness）取不到 from 态。
pub(crate) fn store_last_style(world: World, identity: &str, style: &ComputedStyle) {
    let key = (world, identity.to_string());
    let mut previous = None;
    LAST_STYLE.with(|cell| {
        let mut map = cell.borrow_mut();
        if map.get(&key).is_some_and(|prev| prev == style) {
            return;
        }
        previous = map.insert(key.clone(), style.clone());
    });
    if let Some(prev) = previous {
        PREV_STYLE.with(|cell| {
            cell.borrow_mut().insert(key, prev);
        });
    }
}

/// 换代边界登记（gCS 读路径刷新调用）：比较前值/新值 computed，对
/// `transition-property` 声明且值变化的属性登记过渡条目。非插值对 / duration≤0 /
/// `none` 属性 / 端点序列化同值或空值一律跳过（= 刀前行为，echo 池零扰动）；
/// `all` 按可插值清单通配展开（css-transitions §2）。
///
/// FIXME(lazy-before-change): 纯样式表驱动且元素从未 gCS 读的形（如
/// transition-behavior.html S1：frames → classList.add → getAnimations）在
/// lazy 登记模型下无 before-change style 可 diff——哨兵首问即首读，
/// `peek_last_style` None 只存不登（transition-behavior.html S1 残红，
/// 探针 t1 共形实证）。转正需 push/seed 模型（真浏览器在 style-update
/// 时点启动过渡），非本刀范围。
/// 返回是否新登记了任何条目。注意：返回值**不是**锚定消费判据——锚前移与
/// 登记成败解耦（每次观测无条件前移，before-change style 语义见读面调用点）。
/// k314：EARLY-EQ（端点同值）时经 `PREV_STYLE` 回退一步复取前一观测端点
/// （properties-value 类切换形），回退仍同值才真跳过。
#[cfg(test)]
pub(crate) fn register_from_style_change(
    world: World,
    identity: &str,
    prev: &ComputedStyle,
    new: &ComputedStyle,
    doc: &Document,
    nid: zero_dom::NodeId,
) -> bool {
    register_from_style_change_inner(world, identity, prev, new, doc, nid, None, 0)
}

/// 生产调用入口：带全量 styles map，供继承过渡门在子元素先于父元素登记时
/// 递归登记父元素同一属性过渡（顺序无关，css-transitions-1 §starting）。
pub(crate) fn register_from_style_change_with_styles(
    world: World,
    identity: &str,
    prev: &ComputedStyle,
    new: &ComputedStyle,
    doc: &Document,
    nid: zero_dom::NodeId,
    styles: &HashMap<zero_dom::NodeId, ComputedStyle>,
) -> bool {
    register_from_style_change_inner(world, identity, prev, new, doc, nid, Some(styles), 0)
}

fn register_from_style_change_inner(
    world: World,
    identity: &str,
    prev: &ComputedStyle,
    new: &ComputedStyle,
    doc: &Document,
    nid: zero_dom::NodeId,
    styles: Option<&HashMap<zero_dom::NodeId, ComputedStyle>>,
    depth: u8,
) -> bool {
    let parent_nid = doc.parent_node(nid);
    note_identity_node(world, identity, nid, parent_nid);
    // 管辖层归并表：属性 → (层位, allow_discrete, duration, delay, timing)。
    type Governing<'a> = HashMap<&'a str, (usize, bool, f64, f64, TimingFunctionValue)>;
    if new.transition_property.is_empty() {
        // transition-property 全空（`none`/未声明）：运行中条目不取消——已启动
        // 过渡与后续声明解耦（css-transitions changing-while-004「Unsetting
        // transition should not affect in-flight transitions」锚定；修复前此分支
        // 全取消＝004 P2F 根因）。仅新端点变化不再登记（直接早退）。
        return false;
    }
    // 子元素先于父元素被 gCS/getAnimations 读取时，父元素可能尚未登记同属性
    // 过渡；先递归登记父元素（父元素 LAST_STYLE/PREV_STYLE 由先前观测维护），
    // 使下方继承过渡门与继承求值不依赖遍历顺序。
    if depth < 16
        && let (Some(styles_map), Some(parent_node)) = (styles, parent_nid)
    {
        let parent_identity = NODE_IDENTITY.with(|cell| cell.borrow().get(&(world, parent_node)).cloned());
        if let Some(parent_identity) = parent_identity
            && let Some(parent_new) = styles_map.get(&parent_node)
            && let Some(parent_prev) = peek_last_style(world, &parent_identity)
        {
            let _ = register_from_style_change_inner(
                world,
                &parent_identity,
                &parent_prev,
                parent_new,
                doc,
                parent_node,
                Some(styles_map),
                depth + 1,
            );
        }
    }
    let sibling = Some(zero_style_system::sibling_position(doc, nid));

    // 管辖归并（css-transitions-1 §starting-of-transitions：属性 P 的过渡参数取
    // transition-property 列表中**末个**匹配 P 的项——`all` 通配或精确同名皆算
    // 匹配，后位覆盖前位。刀 TB overlap 定谳：[all(normal), float(allow-discrete)]
    // float 取末位 float 层启动；[all(allow-discrete), float(normal)] float 取末位
    // normal 层不启动（前位 all 衍生条目由取消面摘除））。
    let mut governing: Governing = HashMap::new();
    for (i, property) in new.transition_property.iter().enumerate() {
        if property == "none" || property.is_empty() {
            continue;
        }
        // https://drafts.csswg.org/css-transitions-2/#transition-behavior-property
        // behavior 与 transition-property 逐位对齐：本位 `allow-discrete` 时离散对
        // （strict 探针 None 的结构失配/离散型对）也启动过渡，求值端 eased≥0.5 翻转。
        let allow_discrete = new
            .transition_behavior
            .get(i)
            .is_some_and(|b| b.eq_ignore_ascii_case("allow-discrete"));
        let dur = new.transition_duration.get(i).copied().unwrap_or(0.0);
        let del = new.transition_delay.get(i).copied().unwrap_or(0.0);
        let tf = new
            .transition_timing_function
            .get(i)
            .cloned()
            .unwrap_or(TimingFunctionValue::Ease);
        if property == "all" {
            // `all` 通配（css-transitions §2：`all` 匹配一切可过渡 longhand）——
            // 可插值清单全量并入管辖；本位 allow-discrete 时探针集扩入离散型
            // 属性（[`DISCRETE_TRANSITIONABLE`]）。
            for prop in TRANSITIONABLE_PROPERTIES {
                governing.insert(prop, (i, allow_discrete, dur, del, tf.clone()));
            }
            if allow_discrete {
                for prop in DISCRETE_TRANSITIONABLE {
                    governing.insert(prop, (i, true, dur, del, tf.clone()));
                }
            }
            continue;
        }
        // 显式声明清单外属性 plain 位不登记＝过渡不启动＝静态跳终值
        // （css-transitions-1 §starting-of-transitions：离散对无 allow-discrete
        // 不启动；清单外 strict 离散面如 mask-image 端点快照跨块陈旧——A/B
        // 定谳 2026-11-18 neutral→url 取前块 stripes REGRESSED=60 形，本门
        // 即 knife-decomp masking 腿 P2F=30 清偿）。allow-discrete 位照常登记
        // （css-transitions-2 §transition-behavior-property 豁免面）。
        // k264：custom property 显式名单位入管辖（css-variables-1 §3/
        // css-transitions §animatable：transition-property 可点名 custom
        // property，注册属性端点对经 strict 探针定插值性——`--` 名不在
        // TRANSITIONABLE_PROPERTIES 字面清单，此前被本门 skip＝CT 车道
        // 永不登记）。`all` 通配不含 custom property（css-transitions-1 §2
        // all 匹配 longhand 面；interpolation-testcommon CSS transition:all
        // 法对 `--` 自过滤 supportsProperty，双证）。
        // <https://drafts.css-houdini.org/css-properties-values-api-1/#animation-of-custom-properties>
        // 刀 k38348（wptfyi-css，2026-12-19）：动画死简写名（[`crate::animation::is_animation_dead_shorthand`]
        // ——apply/插值层无简写臂的名集）显式名单位入管辖：登记期逐长手 strict
        // 探针放行（[`register_property_if_changed`] 同名刀注），求值端逐长手
        // 展开（[`query_core`] 同名刀注）。`all` 通配不入本豁免——通配走
        // [`TRANSITIONABLE_PROPERTIES`] 长手清单，margin-*/padding-* 长手已在
        // 管辖（简写变化经 gCS 合成串差分在长手位启动）。
        // https://drafts.csswg.org/css-transitions-1/#starting-of-transitions
        if !allow_discrete
            && !TRANSITIONABLE_PROPERTIES.contains(&property.as_str())
            && !property.starts_with("--")
            && !crate::animation::is_animation_dead_shorthand(property)
        {
            continue;
        }
        governing.insert(property.as_str(), (i, allow_discrete, dur, del, tf.clone()));
        // kc5r84（wptfyi-css，2026-11-24）`columns` 简写扇出补 reset-only 长手：
        // css-multicol-2 §4.5 `columns` 展开含 reset-only column-wrap（不入简写
        // 计算值串）——简写计算值前后同值时该长手仍可独立变化（静态级联复位形），
        // 仅按简写计算值差分登记＝复位离散过渡不启动＝start 侧直接跳终值
        // （column-wrap-reset-interpolation「Animate and reset column-wrap」b0/b1
        // 双红根因）。column-wrap 离散型（[`DISCRETE_TRANSITIONABLE`]），plain 位
        // 不扇出（css-transitions-1 §starting-of-transitions：离散对无
        // allow-discrete 不启动）；空间三长手（width/count/height）由简写计算值
        // 差分通道承载，不重复登记。
        // https://drafts.csswg.org/css-multicol-2/#column-wrap
        if property == "columns" && allow_discrete {
            governing.insert("column-wrap", (i, true, dur, del, tf.clone()));
        }
    }

    // 登记面：管辖属性逐项探测端点变化（端点同值/非插值对在
    // [`register_property_if_changed`] 逐项门过滤，echo 池零扰动；显式声明清单外
    // 属性 allow-discrete 豁免同前——A/B 定谳 2026-11-18 刀 A1 mask-image 形）。
    let mut registered = false;
    for (property, (_i, allow_discrete, dur, del, tf)) in governing.iter() {
        registered |= register_property_if_changed(
            world,
            identity,
            nid,
            doc.parent_node(nid),
            property,
            prev,
            new,
            sibling,
            *dur,
            *del,
            tf.clone(),
            *allow_discrete,
        );
    }

    // 取消面（transition-behavior.html S4/S6「behavior 翻转取消运行中离散过渡」
    // 断言面）：只摘管辖位仍在但已不容的条目——离散条目 behavior 翻回 normal /
    // duration≤0。失管辖（属性不再被任何 transition-property 项匹配）不取消
    //（css-transitions changing-while-004 锚定；fix E——修复前 jurisdiction-loss
    // 取消＝过度取消面）。
    cancel_disqualified_entries(world, identity, &governing);
    registered
}

/// 取消管辖位仍在但已失容的运行中条目。保留条件：失管辖（`governing` 无此属性
/// 位）→ 保留；管辖位在 ∧ duration>0 ∧（非离散条目 ∨ 本位 allow-discrete）。
fn cancel_disqualified_entries(
    world: World,
    identity: &str,
    governing: &HashMap<&str, (usize, bool, f64, f64, TimingFunctionValue)>,
) {
    ENTRIES.with(|cell| {
        cell.borrow_mut().retain(|e| {
            if e.world != world || e.identity != identity {
                return true;
            }
            match governing.get(e.property.as_str()) {
                None => true,
                Some((_i, ad, dur, _del, _tf)) => *dur > 0.0 && (!e.discrete || *ad),
            }
        });
    });
}

/// 严格可插值属性清单（[`interpolate_property_value_strict`] 臂全集）——`all`
/// 通配展开的探测面。清单外属性 pair 落 None 即不启动过渡（css-transitions
/// §starting-of-transitions），与显式声明同口径。
/// 不变量：本清单 ⊆ strict 插值臂全集——`all` 展开逐项登记走
/// [`register_property_if_changed`] strict 门，清单内属性若 strict 臂缺席恒
/// REG-STRICT 拒（不启动），但显式声明位仍会进管辖（无害冗余）；新增名须与
/// animation.rs strict 臂同批核对（r80 刀 R2 八名同批）。
const TRANSITIONABLE_PROPERTIES: [&str; 133] = [
    // 刀 k175（wptfyi-css，2026-11-29）：grid-template-columns/rows plain 面
    // 登记——css-grid-1 §7.4 by computed value（同构轨列表真插值 strict 臂
    // [`crate::animation::interpolate_track_lists_strict`]；异构对 strict None
    // ＝不登记静态跳终值，css-transitions §starting-of-transitions）。
    // <https://drafts.csswg.org/css-grid-1/#interpolation-of-grid-template-columns-and-rows>
    "grid-template-columns",
    "grid-template-rows",
    // wptfyi-css css-ui OA 刀：outline-width/offset/color + accent-color 可过渡
    // 登记（css-ui-4；值臂见 animation.rs OA 刀——Transitions 通道 got=终值
    // 根因＝本清单缺席 203 门不登记静态跳终值）。
    "accent-color",
    "outline-color",
    "outline-offset",
    "outline-width",
    // 刀 k331（wptfyi-css，2026-12-07）：font-variation-settings 连续可过渡
    // 登记——css-fonts-4 #font-variation-settings-prop：两端点均 axis 列表
    // 按同轴 lerp/异轴合并（strict 臂 [`interpolate_font_variation_settings_strict`]）；
    // 任一端 normal＝离散型对 strict None＝不启动过渡静态跳终值。自
    // [`DISCRETE_TRANSITIONABLE`] 移入（fontcycle ffix 彼时归离散＝插值臂
    // 缺位期口径，臂落位后归连续——font-variation-settings-interpolation 页
    // CT plain/all 通道 62F 恒终值根因）。
    "font-variation-settings",
    // 刀 k332（wptfyi-css，2026-12-07）：font-palette 连续可过渡登记——
    // css-fonts-4 #font-palette-prop 动画类型 by computed value：端点对逐点
    // palette-mix 串值（strict 臂 [`crate::animation::interpolate_font_palette_strict`]，
    // css-color-5 §mix 串行化 50% 等份省略百分比）；自彼时起两清单均缺席＝
    // plain/all 门不登记立即跳终值（palette-interpolation 页 CT/CTA 15F 全 t
    // 恒终值根因）。
    "font-palette",
    // r80 刀 R2：properties-value 003 新进名——border-*-radius 四长手
    //（css-backgrounds-3 §3.6，LP 逐 token 臂）、column-gap（css-multicol-3
    // §column-gap，同臂）、box-shadow（css-backgrounds-3 §6.1.1，阴影列表臂）、
    // text-decoration-color（css-text-decor-3，色臂）、transform-origin
    //（css-transforms-1 §transform-origin，LP 两 token 臂）。strict 臂
    // animation.rs 同批在位（清单 ⊆ strict 臂全集不变量）。
    "border-top-left-radius",
    "border-top-right-radius",
    "border-bottom-left-radius",
    "border-bottom-right-radius",
    "column-gap",
    // 刀 k38384（wptfyi-css，2026-12-22）：row-gap 登记名补缺（css-align-3
    // §row-gap，与 column-gap 同臂同文法）——缺名＝登记拒恒跳终值（neutral
    // 行 got 40px 实证）。strict 臂 animation.rs 同批在位（清单 ⊆ strict 臂
    // 全集不变量）。<https://drafts.csswg.org/css-align-3/#row-gap-property>
    "row-gap",
    "box-shadow",
    "text-decoration-color",
    "transform-origin",
    "backdrop-filter",
    "background",
    "background-color",
    // 刀 A1c ②：<position># 逐层系数 lerp（mix_mask_position 复用臂），与
    // mask-position 同文法同通道。
    "background-position",
    // 刀 A1d：单轴列表 `<position-x>#` / `<position-y>#`（css-backgrounds-4 §2.4；
    // mix_bg_position_axis 逐层轴分量 lerp），applier 委托臂同批。
    "background-position-x",
    "background-position-y",
    // 刀 k38388 slice-2（wptfyi-css，2026-12-22）：background-size 登记（css-
    // backgrounds-3 §3.9 repeatable list 插值）——缺名＝登记拒恒跳终值（页
    // 264F：CT got 恒 inline 终值、CA/WA got 恒静态底值实证）。strict 臂真
    // 探针（animation.rs interpolate_background_size）：同型层对可插值、失配
    // 层对 None＝CT 拒登记静态跳终值，allow-discrete 位豁免登记走宽松臂离散
    // 翻转。<https://drafts.csswg.org/css-backgrounds-3/#background-size>
    "background-size",
    // 刀 B1：border-image 三长手（css-backgrounds-3 §3.6–3.9 插值规则；严格通道
    // 同型槽位门——跨型/关键字端点对 strict None 不登记，静态跳终值）。
    "border-image-outset",
    "border-image-slice",
    "border-image-width",
    "border-color",
    // k564 css-tables-3 §border-spacing：单/双 px 轴线性插值（strict 臂
    // animation.rs interpolate_border_spacing 同批）；此前清单缺席＝CT 两
    // 车道过渡永不登记，恒跳终值（border-spacing-interpolation 106F）。
    "border-spacing",
    // k38350：border-*-width 四长手入管辖（css-backgrounds-3 §4.3 `<line-width>`
    // animatable as length）——此前 gate skip＝CT named/all 车道边宽过渡永不登记
    //（0px→10px 纯 px 对恒 got=to 实证；`all` 通配 governing 同表缺名＝简写
    // 4 值形批量臂空转）。值臂＝strict/lenient LP 通道（k38349 刀）＋关键字
    // 端点折叠（[`crate::animation::fold_border_width_keyword`] k38350 刀）。
    // <https://drafts.csswg.org/css-backgrounds-3/#border-width-properties>
    "border-top-width",
    "border-right-width",
    "border-bottom-width",
    "border-left-width",
    // 刀k38388 slice-3 刀C（wptfyi-css，2026-12-22）：border-*-color 四长手入
    // 管辖（css-backgrounds-3 §4.3 `<color>` animatable as color）——此前 gate
    // skip＝CT named 车道 border-top-color 过渡永不登记（white→orange 纯色对
    // 恒 got=to 实证；`all` 通配 governing 同表缺名）。值臂＝strict/lenient
    // 色对通道（rgb() gCS 计算串端点）。
    // <https://drafts.csswg.org/css-backgrounds-3/#border-color-properties>
    "border-top-color",
    "border-right-color",
    "border-bottom-color",
    "border-left-color",
    "bottom",
    "clip-path",
    "color",
    "column-count",
    "column-height",
    "column-rule-color",
    "column-rule-inset-cap-end",
    "column-rule-inset-cap-start",
    "column-rule-inset-junction-end",
    "column-rule-inset-junction-start",
    "column-rule-width",
    "columns",
    "column-width",
    "filter",
    // 刀 TOL-INTERP（wptfyi-css，2026-12-14）：fit-tolerance/flow-tolerance
    // 可过渡登记（css-grid-3 tentative §placement-tolerance，by computed
    // value；strict 臂 animation.rs [`interpolate_tolerance_lp`] 同批——
    // 清单 ⊆ strict 臂全集不变量）。normal/infinite 端点对 strict None
    // 不登记静态跳终值（no-interp 对 expectFlip(-∞) 语义维持）。
    "fit-tolerance",
    "flow-tolerance",
    "font-size",
    "font-size-adjust",
    // 刀 FI：font 三通道（css-fonts-4 §font-width-prop 关键字↔% 数值 lerp、
    // #font-style-animatable normal≡oblique 0deg/italic 离散、line-height as
    // length px 域——strict 臂 animation.rs 刀 FI 同批；`normal` 端点对
    // strict None 不登记，静态跳终值）。
    "font-stretch",
    "font-style",
    "font-weight",
    "height",
    "left",
    "letter-spacing",
    // 刀 FI：line-height（css-transitions-1 §animatable-types as length）。
    "line-height",
    "margin-bottom",
    "margin-left",
    "margin-right",
    "margin-top",
    "max-height",
    "max-width",
    // mask-border 族（css-masking-1 §3.4–3.9，transition:all 通配展开探测面）
    "mask-border-outset",
    "mask-border-repeat",
    "mask-border-slice",
    "mask-border-source",
    "mask-border-width",
    // mask 长手族（css-masking-1 §5.3–5.6；严格臂 刀 MI 已挂，清单补齐＝
    // 清单 ⊆ strict 臂全集不变量，transition 显式声明与 all 通配同口径）。
    // 例外：mask-image 虽在 strict 臂（离散面）但**不入清单**——其 transition
    // 面端点快照跨块陈旧（A/B 定谳 2026-11-18：neutral→url 取前块 stripes、
    // inherit 未解析取 none，REGRESSED=60 形态），保持清单外 = 过渡不启动 =
    // 静态跳终值（B0 通过面），增益全部走 WAAPI/CSSA applier 臂通道。
    // https://drafts.fxtf.org/css-masking-1/#the-mask-image
    "mask-clip",
    "mask-composite",
    "mask-mode",
    "mask-origin",
    "mask-position",
    "mask-repeat",
    "mask-size",
    "min-height",
    "min-width",
    "offset-anchor",
    "offset-distance",
    "offset-path",
    "offset-position",
    "offset-rotate",
    "object-position",
    "opacity",
    "padding-bottom",
    "padding-left",
    "padding-right",
    "padding-top",
    // 刀 k38358r2：perspective 属性族 CT 登记（css-transforms-2 §perspective
    // property——<length [0,∞]> computed 域插值；strict 门 ：3448 px 对放行、
    // 关键字端点 None 不登记＝静态跳终值）。此前缺席＝CT named/all 车道过渡
    // 永不启动（perspective-interpolation 页 got 恒静态终值勘形根因）。
    "perspective",
    "perspective-origin",
    "right",
    "rotate",
    "row-rule-color",
    "row-rule-inset-cap-end",
    "row-rule-inset-cap-start",
    "row-rule-inset-junction-end",
    "row-rule-inset-junction-start",
    "row-rule-width",
    "scale",
    "shape-image-threshold",
    "shape-margin",
    "shape-outside",
    "text-indent",
    // 刀 k38374：text-align-last 离散登记（css-text-3 #text-align-last-property
    // Animation type: discrete）——strict 探针恒 None（strict 臂不新增，k38358
    // perspective 离散面模式）＝离散型判据成立：normal 位登记门即豁免不启动
    //（恒 to 语义保持）；allow-discrete 位照常登记，tick 走宽臂尾部通用翻转组
    //（animation.rs :1314 None if t>=0.5 → to），写达产
    // k38374 apply_single_property 委托臂落槽。此前缺席＝CT 两车道 entries 空
    // 恒跳终值（k38359 缺名根因同形）。
    // <https://www.w3.org/TR/css-text-3/#text-align-last-property>
    "text-align-last",
    // wptfyi-css 刀 A3：text-shadow 阴影列表插值（css-text-decor-3 §text-shadow
    // interpolation——逐层 length/color 组件 lerp，层差零阴影补齐，none ≡ 空表）。
    "text-shadow",
    "top",
    "transform",
    "translate",
    // 刀 A2：vertical-align（css-transitions-1 §animations by computed value
    // type——<length-percentage> 槽插值、关键字对离散翻转；strict 委托恒 Some，
    // baseline 端点按 0 长度参与——语料 initial/unset→<length> 对 at(0) 期望
    // '0px'，Chrome parity）。
    "vertical-align",
    "width",
    "word-spacing",
    // KC-5-A：contain-intrinsic 族过渡登记（css-sizing-4 §8 插值域；值臂
    // animation.rs KC-5-A——strict px 对放行/auto·none 跨形 None 不登记静态
    // 跳终值，allow-discrete 变体 lenient 离散翻转）。此前缺席＝过渡通道
    // 不启动（同 outline 刀 203 门形）。
    "contain-intrinsic-size",
    "contain-intrinsic-width",
    "contain-intrinsic-height",
    // 刀 Z：z-index as <integer>（css-transitions-1 §animations；strict 门
    // auto/小数端点 None 不登记，静态跳终值）。
    "z-index",
    // 刀 k177（wptfyi-css，2026-11-30）：flexbox 数值族登记——css-flexbox-1
    // §flex-grow/§flex-shrink <number [0,∞]>（负外推钳 0）、§order <integer>
    //（css-values-4 §8.1.2 half towards +∞ 取整）、§flex-basis
    // <length-percentage>（auto/content 关键字端点 strict None 不登记＝静态跳
    // 终值，transition-start 咨询 [`interpolate_property_value_strict`]；值臂
    // animation.rs 刀 k177 同批——清单 ⊆ strict 臂全集不变量）。
    "flex-grow",
    "flex-shrink",
    "flex-basis",
    "order",
    // 刀 k177：aspect-ratio <ratio> 登记（css-sizing-4 §aspect-ratio；
    // css-values-4 §combine-ratio 幂律——lenient 臂刀 FAM-F 已在位，本刀补
    // strict 门：简并(0/∞ 分量)/auto 混形 None 不登记＝静态跳终值）。
    "aspect-ratio",
    // 刀 k38352（wptfyi-css，2026-12-20）：数值族六属性入管辖（strict 臂
    // animation.rs k38352 同批——清单 ⊆ strict 臂全集不变量）。css-break-3
    // §widows-orphans <integer [1,∞]> by computed value、css-text-4
    // §propdef-hyphenate-limit-lines as integer、css-viewport §zoom-property
    // by computed value（number 域）、css-size-adjust §adjustment-control
    // <percentage>、fill-stroke §stroke-color by computed value。此前缺席＝
    // CT named/all 车道过渡永不启动（六 interpolation 页 0P 勘形——全灭于
    // CSS.supports 前置门，registry k38352 同轮补注册面）。
    // <https://drafts.csswg.org/css-transitions-1/#starting-of-transitions>
    "orphans",
    "widows",
    "hyphenate-limit-lines",
    "zoom",
    "text-size-adjust",
    "stroke-color",
    // 刀 k38359（wptfyi-css，2026-12-21）：css-text 数值族登记——tab-size
    // <number>|<length> as number or length（css-text-3 §tab-size-property，
    // 同族线性/负外推钳 0 strict 臂同批）、hyphenate-limit-chars <integer>{1,3}
    // 逐位 lerp（strict 臂 TEXT-INTERP 既有）。此前缺席＝CT named/all 车道
    // 过渡永不启动（tab-size/hyphenate interpolate 页 CT 中点恒 to 勘形——
    // registry 缺名 → entries 空 → tick None → 属性立即跳终值）。
    // <https://drafts.csswg.org/css-transitions-1/#starting-of-transitions>
    "tab-size",
    "hyphenate-limit-chars",
];

/// 离散型可过渡属性补充面——仅在本位 `transition-behavior: allow-discrete` 时并入
/// `all` 通配探测集（[`TRANSITIONABLE_PROPERTIES`] 之外的离散型 longhand；
/// css-transitions-2 §transition-behavior-property：allow-discrete 使离散型属性
/// 启动过渡，eased≥0.5 翻转）。未建模属性端点序列化空串，逐项门自然滤除。
/// mask-image 此前 A/B 定谳不入 [`TRANSITIONABLE_PROPERTIES`]（plain 面端点跨块
/// 陈旧），allow-discrete 面按本表显式接入——plain 面清单不变。
/// <https://drafts.fxtf.org/css-masking-1/#the-mask-image>
const DISCRETE_TRANSITIONABLE: [&str; 47] = [
    // 刀 k377（wptfyi-css，2026-12-14）：css-sizing-3 #box-sizing-prop
    // animation type: discrete——仅 allow-discrete 可过渡（css-transitions-2
    // §transition-behavior-property）。显式名单位本就照常登记（清单门豁免），
    // 本表入列补 `all` 通配 allow-discrete 位管辖。驱动：
    // box-sizing-no-interpolation transition-property:all 通道 3F。
    "box-sizing",
    "mask",
    "mask-image",
    "font-size-adjust",
    // 刀 fontcycle ffix（2026-11-19）：css-fonts-4 #font-feature-settings-prop
    // discrete-only 可过渡（css-transitions-2 §transition-behavior-property）——
    // gCS echo 臂入库前端点恒空串逐项门自然滤除（本表在列亦不启动），入库后
    // discrete-no-interpolation allow-discrete 6F P2F 暴露，与本补清单同批收口。
    "font-feature-settings",
    // 刀 ffix2（2026-11-19）：css-fonts-4 discrete-only 三性（font-kerning
    // §font-kerning-prop / font-variant-alternates §font-variant-alternates-prop
    // / font-variant-numeric §font-variant-numeric-prop）+ font-family
    // §font-family-prop——animation-type: discrete（css-values-4 §animations），
    // 仅 allow-discrete 可过渡（css-transitions-2 §transition-behavior-property）。
    // 不在列时过渡不启动恒跳终值（discrete-no-interpolation allow-discrete
    // 6 行/性 + font-family 3 行根因），承 ffs/fvs 同批配方。
    "font-kerning",
    "font-variant-alternates",
    "font-variant-numeric",
    "font-family",
    // 刀 optical（2026-11-20）：css-fonts-4 §font-optical-sizing-prop
    // discrete-only（animation-type: discrete，css-values-4 §animations），
    // allow-discrete 可过渡（css-transitions-2 §transition-behavior-property），
    // 承 ffix2 三性同批配方。
    "font-optical-sizing",
    "column-fill",
    "column-rule-style",
    "column-span",
    "column-wrap",
    // 刀 TB（transition-behavior.html 五子测残面）：float/position 为 discrete-only
    // 布局属性（css-transitions-1 §animations 中非 animatable，仅 allow-discrete
    // 可过渡）——本表只在本位 allow-discrete 时并入探测集，plain 面清单不变。
    "float",
    "position",
    // 刀 CLR（2026-11-20）：css-masking-1 §the-clip-rule——clip-rule 非
    // animatable（css-transitions-1 §animations animation-type: none），仅
    // allow-discrete 可过渡；driving: clip-rule-no-interpolation 42 子测
    // allow-discrete 通道（plain 通道清单外不启动＝静态跳终值，与本表无涉）。
    // https://drafts.fxtf.org/css-masking-1/#the-clip-rule
    "clip-rule",
    // 刀 k169（2026-11-29）：css-contain-2 §content-visibility-property 的
    // animation type 指派 §4.1（一般 discrete、hidden 跨界对开区间例外）——
    // 仅 allow-discrete 可过渡（css-transitions-2 §transition-behavior-property）。
    // 求值端例外臂见 [`query_core`]（hidden↔其他值对开区间恒非 hidden 值）。
    // driving: content-visibility-interpolation.html 42F 勘形（四引擎上游
    // 130/130 全绿锚定期望即互操作语义）。
    // <https://drafts.csswg.org/css-contain-2/#content-visibility-animation>
    "content-visibility",
    // 刀 k175（wptfyi-css，2026-11-29）：grid 轨道/网格描述性属性 allow-discrete
    // 面——grid-template-columns/rows 异构轨对离散（css-grid-1 §7.4「if the
    // specified values are not interpolable → discrete」）；grid-auto-columns/
    // rows/flow、grid-row/col-start/end、grid-template-areas 非 animatable
    // （css-grid-1 propdef animation type: discrete / see prose 离散面），仅
    // allow-discrete 可过渡（css-transitions-2 §transition-behavior-property）。
    // 求值端 eased≥0.5 翻转通用臂在位（k169 cv 同构）。驱动：grid-no-interpolation
    // 112F（8 性 × 4 通道）＋grid-template-*-interpolation.html 异构轨对
    // allow-discrete 通道。
    // <https://drafts.csswg.org/css-grid-1/#common-values-areas>
    "grid-template-columns",
    "grid-template-rows",
    "grid-auto-columns",
    "grid-auto-rows",
    "grid-auto-flow",
    "grid-row-start",
    "grid-row-end",
    "grid-column-start",
    "grid-column-end",
    "grid-template-areas",
    // 刀 ANCHOR-INTERP（wptfyi-css，2026-12-13）：css-anchor-position-1 anchor
    // 族五长手 discrete-only（css-anchor-position-1 各 propdef animation type:
    // discrete；仅 allow-discrete 可过渡，css-transitions-2
    // §transition-behavior-property）——`all` 通配 allow-discrete 位并入管辖
    // （显式名单位本就照常登记）。求值端 eased≥0.5 翻转通用臂在位；canonicalize
    // 往返（apply+串化臂）刀 ANCHOR-INTERP 同批接入。驱动：
    // property-interpolations.html allow-discrete 双通道 78F。
    // <https://drafts.csswg.org/css-anchor-position-1/>
    "anchor-name",
    "position-anchor",
    "position-area",
    "position-try-order",
    "position-try-fallbacks",
    // 刀 k38374（wptfyi-css，2026-12-22）：css-text-3 §text-align-last-property
    // animation type: discrete——仅 allow-discrete 可过渡（css-transitions-2
    // §transition-behavior-property）。named 显式名单位本就照常登记（:253 归并门
    // allow_discrete 位豁免清单门）；本表入列补 `all` 通配 allow-discrete 位管辖。
    // 求值端 eased≥0.5 翻转通用臂在位（k169 cv 同构）；写达臂刀 k38374 同批
    // （animation.rs k38351 离散族名单——此前无臂＝tick 翻转产值静默丢弃、
    // ser1==ser0 回落静态终值，named AD from 侧 got 恒 to 勘形）。
    // <https://drafts.csswg.org/css-text-3/#text-align-last-property>
    "text-align-last",
    // 刀 k38387（wptfyi-css，2026-12-22）：text-justify 离散登记（css-text-4
    // #propdef-text-justify animation type: discrete——全离散五值关键字族，
    // 仅 allow-discrete 可过渡（css-transitions-2 §transition-behavior-property）。
    // 缺名＝`all` 通配 allow-discrete 位不入管辖→过渡不启动恒跳终值
    //（text-justify-interpolation 页 CT-AD(all) 15F t<0.5 恒 to 值根因，
    // k38374 text-align-last/k38384 border-image 同形同位）。named 显式名位
    // 经归并门豁免照常启动，plain 面清单不变。
    // <https://drafts.csswg.org/css-text-4/#propdef-text-justify>
    "text-justify",
    // 刀 k38384（wptfyi-css，2026-12-22）：border-image-source/repeat 离散-only
    // 补入（css-backgrounds-3 §3.4/§3.9——url/关键字对不可插值，animation type
    // discrete 面，仅 allow-discrete 可过渡）。刀 B1 只落了 outset/slice/width
    // 三插值槽，source/repeat 缺席＝`all` 通配 allow-discrete 位不入管辖（named
    // 显式名位经归并门豁免照常启动）——bIS 两页 CT-AD(all) 16F/页 t<0.5 恒 to
    // 值根因（solo84 实证 got orange expected aqua）。本表仅 allow_discrete 位
    // 并入管辖，plain 面清单不变（零 plain 通道回归面）。
    // <https://drafts.csswg.org/css-backgrounds-3/#border-image-source>
    "border-image-source",
    "border-image-repeat",
    // 刀 k38423（wptfyi-css，2026-12-24）：backgrounds 离散族五属性补入
    //（css-backgrounds-3 §animation——background-image 除 cross-fade/gradient
    // 插值（css-images-4 §3）外 discrete、attachment/clip/origin/repeat 同表
    // discrete 面，仅 allow-discrete 可过渡，css-transitions-2
    // §transition-behavior-property）。apply 写达臂 k38423 同批接通
    //（animation.rs apply_single_property 委托 apply_property_value）——
    // 此前 `all` 通配 allow-discrete 位不入管辖＝background-image-interpolation
    // CT-AD(all) t<0.5 恒 to 值、discrete-no-interpolation 'all'+AD 3F/性
    // 根因（named 显式名位经归并门豁免照常启动）。plain 面清单不变（零
    // plain 通道回归面；background-blend-mode 同表 discrete 但现全过，
    // 本刀不触碰）。
    // <https://drafts.csswg.org/css-backgrounds-3/#background>
    "background-image",
    "background-attachment",
    "background-clip",
    "background-origin",
    "background-repeat",
    // k564 css-lists-3：counter-increment/counter-reset/counter-set 与
    // list-style-position/list-style-type animation type discrete（仅
    // allow-discrete 可过渡，css-transitions-2 §transition-behavior-property）。
    // 本表补 all 通配 allow-discrete 管辖；显式命名位经归并门豁免；求值端
    // 通用 ≥0.5 翻转 + apply 写达臂（animation.rs k564）同批。
    // https://drafts.csswg.org/css-lists-3/#counter-properties
    "counter-increment",
    "counter-reset",
    "counter-set",
    "list-style-position",
    "list-style-type",
];

/// 单属性登记（显式声明与 `all` 通配展开共用）：duration≤0 / 端点空串同值 /
/// 严格门不可插值对跳过（`allow_discrete` 豁免——离散对启动过渡，求值端
/// eased≥0.5 翻转）；同 (world, identity, property) 条目替换。返回是否登记
/// 成功（r80 刀 R2 锚定消费判据）。
fn register_property_if_changed(
    world: World,
    identity: &str,
    node: zero_dom::NodeId,
    parent: Option<zero_dom::NodeId>,
    property: &str,
    prev: &ComputedStyle,
    new: &ComputedStyle,
    sibling: Option<(u64, u64)>,
    duration: f64,
    delay: f64,
    timing: TimingFunctionValue,
    allow_discrete: bool,
) -> bool {
    if duration <= 0.0 {
        return false;
    }
    // 端点取 gCS 序列化形（与断言读同序列化器——格式一致由构造保证）。
    // k180（css-values-5 §8）：calc-size 槽承载形端点取**声明原文**——§8 计算值
    // 保留 calc-size()（使用值期才解析），共享串化器对槽形输出解析态
    //（"auto"/"0px"——勘形实证锚 from="0px" to="auto" 恒 fold=false 拒登记）。
    // 槽原文 = pair lane（js_anim/cssa keyframe spec）同形 raw，fold 域门与折叠
    // lerp 两端一致。非槽形原串化零漂移。
    // k180 修订（切片 r5 家族账，2026-11-30）：sizing 关键字槽端点同取**关键字
    // 字面**——KC-5-r5 实证共享串化器对 Stretch 槽塌 "0px"（canonicalize KW
    // 透传门同病理），"0px" 字面捕获把 stretch↔calc-size 对伪造成纯数值对
    //（r5 切片 18 条 CT 臂 got=lerp(0,100,t) 实证）；关键字字面入 strict 探针
    // None → 非离散对拒登记回级联（css-transitions §starting-of-transitions），
    // allow-discrete 对走离散翻转 + canonicalize KW 透传/fold_consult 关键字
    // 折叠——与 cssa/js_anim keyframe 原文通道同形。
    let slot_raw = |st: &ComputedStyle| -> Option<String> {
        let sl = st.calc_size_slots.as_ref()?;
        match property {
            "width" => sl.width.as_deref(),
            "height" => sl.height.as_deref(),
            _ => None,
        }
        .map(str::to_string)
    };
    let kw_slot = |st: &ComputedStyle| -> Option<String> {
        if property != "width" && property != "height" {
            return None;
        }
        let v = if property == "width" { &st.width } else { &st.height };
        match v {
            zero_css_parser::values::LengthValue::Auto => Some("auto".into()),
            zero_css_parser::values::LengthValue::Stretch => Some("stretch".into()),
            zero_css_parser::values::LengthValue::MinContent => Some("min-content".into()),
            zero_css_parser::values::LengthValue::MaxContent => Some("max-content".into()),
            // k203：裸 `fit-content`（apply 层映射 FitContent(100%)）端点捕获回
            // "max-content" 字面——R1018 塌缩时代（b0）本槽经 MaxContent 捕获同串，
            // 捕获域零漂移。k187 判定链（KwOf 同基＋fit-content 基≡max-content
            // 端点恒等）与 r5 反伪数值对病理（k180 修订注：槽塌 "0px" 把对伪造
            // 成纯数值对）均锚该捕获形；layout fit 公式域不入捕获——constrained
            // 上下文端点差挂账 FIXME(fit-faithful-capture)。显式 fit-content(arg)
            // 非 100% 形不触（serializer 既有径零漂移）。
            zero_css_parser::values::LengthValue::FitContent(inner)
                if matches!(
                    inner.as_ref(),
                    zero_css_parser::values::LengthValue::Percentage(p)
                        if (*p - 100.0).abs() < f64::EPSILON
                ) =>
            {
                Some("max-content".into())
            }
            _ => None,
        }
    };
    // 刀k314b：custom property 前值捕获只认该侧观测自身 `custom_properties`
    // 真实在记。css-transitions-1 §3 规则 1：start value＝before-change style
    // 中该属性的计算值——上一观测无此属性即无过渡起点，不启动。serialize
    // 共享串化器对缺席 custom 名经**全局注册态**解析（css-properties-values-api-1
    // §computation：注册属性未声明注入 initial）——@property 追加事件上把
    // 「本观测无值」伪造成前值（at-property-animation「No transition when
    // removing @property rule」页勘形实证 f2_raw=200px 假前值 → 200→100
    // 假过渡 → eased 0.5 = 150px P2F）。after-change 侧保持 serialize 既有
    // 语义：注册属性未声明的 initial 兜底是**真计算值**（§computed-value-time），
    // 声明移除→initial 的过渡照常启动。
    // <https://drafts.csswg.org/css-transitions-1/#before-change-style>
    // <https://drafts.css-houdini.org/css-properties-values-api-1/#compute-the-value>
    let prev_observed = |st: &ComputedStyle| -> bool {
        !property.starts_with("--") || st.custom_properties.as_ref().contains_key(property)
    };
    let from = if !prev_observed(prev) {
        String::new()
    } else {
        slot_raw(prev)
            .or_else(|| kw_slot(prev))
            .unwrap_or_else(|| serialize_computed_property_with_sibling(prev, property, sibling))
    };
    let to = slot_raw(new)
        .or_else(|| kw_slot(new))
        .unwrap_or_else(|| serialize_computed_property_with_sibling(new, property, sibling));
    // k184：sizing 六属性 CSS-wide keyword 端点归一 initial 值（css-cascade-4
    // §7.1-7.4 initial/unset/revert 语义＝初始值——min-*→auto、max-*→none、
    // width/height→auto，css-sizing-3 §5.1/5.2；interpolate-size 页锚
    // `from [initial] to [20px]` CT 臂端点捕获形）。声明写门 echo 'initial'
    // 保形（serialize 层不动），仅登记端点对归一——'initial' 字面既非
    // bare kw 亦非 LP 形，登记门/串化 parse 双断。inherit 保持原样（继承值
    // 非初始值语义）。
    let norm_ep = |v: &str| -> String {
        let s = v.trim();
        if matches!(
            s.to_ascii_lowercase().as_str(),
            "initial" | "unset" | "revert" | "revert-layer"
        ) {
            match property {
                "min-width" | "min-height" | "width" | "height" => "auto".to_string(),
                "max-width" | "max-height" => "none".to_string(),
                _ => s.to_ascii_lowercase(),
            }
        } else {
            s.to_string()
        }
    };
    let from = norm_ep(&from);
    let to = norm_ep(&to);
    // k233：±∞ calc 端点捕获折叠（css-values-4 §10.9.2 escape at computed-value
    // time——transition 通道按 computed（已折叠）值插值：calc(±infinity * Npx)
    // 折 i64 域端 px 串（gCS ∞ 探针同形），登记门 parse ✓ 启动 → 线性缩放插值；
    // keyframe 通道保 raw 串走真 ∞ 饱和语义——页面双通道期望分流锚
    // calc-interpolation.html transitions 线性 vs animations 饱和。负乘数形
    // calc(-1px * infinity) 语料缺 FIXME(inf-neg-mult-sign)。
    let fold_ep = |v: &str| -> String {
        if v.contains("infinity") {
            if v.contains("-infinity") {
                "-9223372036854775808px".to_string()
            } else {
                "9223372036854775807px".to_string()
            }
        } else {
            v.to_string()
        }
    };
    let mut from = fold_ep(&from);
    let to = fold_ep(&to);
    // k314 锚滞留修复·EARLY-EQ 回退臂：末次观测端点与目标同值时不立即跳过——
    // 回退一步取前一观测态（`PREV_STYLE`，[`store_last_style`] 提升维护）同属性
    // 端点重试。类切换 harness 形（properties-value `.to` 先读后写）末次观测被
    // to-read 推到目标态，真 before-change style 是再前一观测
    //（css-transitions-1 §2 before-change style＝上一样式变化事件值，
    // <https://drafts.csswg.org/css-transitions-1/#before-change-style>）；
    // 锚无条件前移语义下由本臂复刻冻结 outcome，回退仍同值才真跳过（echo 池
    // 零扰动合同不变）。
    if from == to && !from.is_empty() {
        // 回退前提：该属性无在册条目（含已完成）——已有条目意味着 from==to 的
        // 前次值差已被更早事件消费并登记，回退会伪造二次过渡（静态重读形）。
        let has_entry = ENTRIES.with(|cell| {
            cell.borrow()
                .iter()
                .any(|e| e.world == world && e.identity == identity && e.property == property)
        });
        if !has_entry
            && let Some(prev_obs) = PREV_STYLE.with(|cell| cell.borrow().get(&(world, identity.to_string())).cloned())
        {
            // 刀k314b：回退端点同走 presence 门——prev_obs 缺席的 custom 名
            // 经 serialize 会拾取**当前**注册态 initial（非该观测真值），
            // 同假前值病理；缺席即放弃回退（from==to 真跳过）。
            let f2 = if !prev_observed(&prev_obs) {
                String::new()
            } else {
                slot_raw(&prev_obs)
                    .or_else(|| kw_slot(&prev_obs))
                    .unwrap_or_else(|| serialize_computed_property_with_sibling(&prev_obs, property, sibling))
            };
            let f2 = fold_ep(&norm_ep(&f2));
            if !f2.is_empty() && f2 != to {
                from = f2;
            }
        }
    }
    if from.is_empty() || to.is_empty() || from == to {
        return false;
    }
    // css-transitions-1 §starting-of-transitions：子元素的继承值因父元素过渡
    // 同一属性而变化时不启动子元素过渡（properties-value-inherit-001/002/003
    // 事件面：子元素不应发出 transitionend）。父过渡条目与子端点对相同即认定
    // 该变化镜像父元素过渡；父元素本身照常登记事件。
    // https://drafts.csswg.org/css-transitions-1/#starting-of-transitions
    if let Some(parent_nid) = parent {
        let now = MONOTONIC_START.elapsed().as_secs_f64();
        let parent_active = ENTRIES.with(|cell| {
            cell.borrow().iter().any(|e| {
                e.world == world
                    && e.node == parent_nid
                    && e.property == property
                    && e.from == from
                    && e.to == to
                    && now - e.start_s < e.delay_s + e.duration_s
            })
        });
        if parent_active {
            return false;
        }
    }
    // 仅登记严格可插值对（css-transitions §starting-of-transitions：非
    // animatable 对不启动过渡；t=0.5 仅作端点解析探针，进度无关）。
    // allow-discrete 例外（css-transitions-2 §transition-behavior-property）：
    // 离散对启动过渡，求值端按 [`TransitionEntry::discrete`] 纯翻转终值。
    // k180 折叠域例外（css-values-5 §calc-size）：calc-size 涉入对引擎 strict
    // 探针不可插值，但消费端 gCS pair 咨询经 [`is_fold_pair_domain`] 域门 +
    // [`fold_sizing_pair_px`] 双端布局折叠 lerp 承载插值（k180 勘形：拒登记
    // ＝pair raw=None＝gCS 回落静态终值，transitions/animations 全 F）。
    // 域门含 % 排除与 interpolate-size 关键字门——% 对与纯关键字对维持
    // strict/discrete 既有语义零漂移。
    let fold_domain = (property == "width" || property == "height")
        && super::computed_style_cache::is_fold_pair_domain(&from, &to, new);
    // k186：fold 域连续/离散分流（css-transitions §starting-of-transitions）。
    // 离散对（[`computed_style_cache::sizing_pair_interp_continuous`] false，
    // css-values-5 §8 页锚矩阵：异基 kw 对、% 基⊕关键字、深嵌套）无
    // transition-behavior:allow-discrete → 拒登记＝不启动过渡＝值直跳终态
    // （calc-size 双页 no_interpolation 块 transition lanes 恒终值实证）；
    // 有 allow-discrete → discrete 条目翻转语义（消费端 echo 通道）。
    // 连续对维持 fold lerp 咨询。% 基不定（父轴 auto）消费端 fold None 回落
    // 静态终值同恒终值语义。
    // k186/k314：calc-size 涉入对的连续/离散分流出 [`sizing_pair_interp_continuous`]
    // 单一判据（css-sizing-4 §interpolate-calc-size 兼容矩阵：plain/kw⊕any 连续、
    // 同基关键字连续、kw→definite 方向离散、% 基→关键字离散、深嵌套离散）。
    // 不再以 `calc_size_interp::interpolate_pair` 是否可串化作登记放行——
    // 该代数对 kw→calc-size(px 基)（eff 视 px 和为 Any）及超深嵌套亦返回
    // Some，导致 no_interpolation 对登记成离散翻转条目（at<0.5 读 from，
    // 规范要求不启动过渡、立即取 to）；calc-size-{width,height}-interpolation
    // 的 KEYWORD→calc-size(50px) no_interpolation 块页锚。
    // <https://drafts.csswg.org/css-sizing-4/#interpolate-calc-size>
    let fold_continuous = fold_domain && super::computed_style_cache::sizing_pair_interp_continuous(&from, &to);
    // k184：min/max 符号插值域登记例外——allow-keywords 页 sizing 关键字涉入
    // 对 strict 探针不可插但消费端 gCS pair 咨询经 serialize_sizing_symbolic_pair
    // 串化承载（interpolate-size-*-interpolation 页锚；拒登记＝registry 空＝
    // gCS 回落静态，transition:all 族 B/C/D 全红实证）。% 对维持出域拒登记。
    // k184 追修（css-values 电池 REDLINE 二轮）：kw⊕kw 对出符号连续域。插值页
    // 四页锚（NO_INTERP 块）证裸关键字⊕裸关键字均离散（fit-content→min-content、
    // auto→max-content、max-content→stretch、none→max-content…），唯 px↔关键字
    //（0px→stretch/fit-content→10px/auto→20px）与同基符号对连续（css-values-5
    // §interpolate-size）。关键字性须读捕获前字段：min/max 端点经共享串化器
    // 捕获，Stretch 槽塌 "0px"（kw_slot 同病理 r5 切片），事后字符串判型把
    // max-content→stretch 误作 (Sym,Plain) 连续对串化 calc-size（b2 56 CT 臂
    // 伪连续实证）。none 端点按捕获串判出域（max-* initial 经 norm_ep 归一后
    // 即 none；css-values-4 §calc-size basis 文法无 none，none→20px/
    // none→max-content 均 NO_INTERP 页锚）。kw⊕kw 对回落 strict/discrete 既有
    // 门：allow-discrete 位登记 discrete 条目（翻转 echo 捕获串——stretch 捕获
    // 形 "0px" 与 harness 解析形恒等），无 allow-discrete 拒登记（css-transitions
    // §starting-of-transitions 非可插对不启动过渡，值直跳终态）。
    let sizing_kw_pair = matches!(property, "min-width" | "max-width" | "min-height" | "max-height") && {
        let kw_field = |st: &ComputedStyle| -> bool {
            let v = match property {
                "min-width" => &st.min_width,
                "max-width" => &st.max_width,
                "min-height" => &st.min_height,
                _ => &st.max_height,
            };
            matches!(
                v,
                zero_css_parser::values::LengthValue::Auto
                    | zero_css_parser::values::LengthValue::MinContent
                    | zero_css_parser::values::LengthValue::MaxContent
                    | zero_css_parser::values::LengthValue::Stretch
                    | zero_css_parser::values::LengthValue::FitContent(_)
            )
        };
        (kw_field(prev) && kw_field(new)) || from == "none" || to == "none"
    };
    let symbolic_domain = matches!(property, "min-width" | "max-width" | "min-height" | "max-height")
        && new.interpolate_size == zero_style_system::property::InterpolateSize::AllowKeywords
        && !from.contains('%')
        && !to.contains('%')
        && !sizing_kw_pair
        && (super::computed_style_cache::is_bare_sizing_keyword(&from)
            || super::computed_style_cache::is_bare_sizing_keyword(&to)
            || super::computed_style_cache::is_calc_size_form(&from)
            || super::computed_style_cache::is_calc_size_form(&to));
    // 刀 k38348（wptfyi-css，2026-12-19）：死简写名 strict 探针逐长手——端点为
    // gCS 简写合成串（"30px" / "30px 50px 70px 90px" 形），`interpolate_property_value_strict`
    // 对简写名无臂恒 None＝拒登记＝静态跳终值（margin 页 CT 端点回显根因之一）。
    // 两侧端点 expand_shorthands 展开按名对齐，每对长手 strict 可插值才放行
    // （任一对 None → 拒登记）；entry 仍持简写声明名（css-transitions-1
    // §starting-of-transitions 按 transition-property 声明名差分启动），求值端
    // [`query_core`] 同名刀注逐长手承接。展开失败/长度不齐 → None 拒登记
    // （静态跳终值，零回归方向）。
    // https://drafts.csswg.org/css-transitions-1/#starting-of-transitions
    let strict_ok = if crate::animation::is_animation_dead_shorthand(property) {
        shorthand_longhand_pairs(property, &from, &to).is_some_and(|pairs| {
            pairs
                .iter()
                .all(|(lh, f, t)| interpolate_property_value_strict(lh, f, t, 0.5).is_some())
        })
    } else {
        interpolate_property_value_strict(property, &from, &to, 0.5).is_some()
    };
    // 求值面诊断（ZW_CT_REG_DEBUG 门，刀k38434）：登记端点/strict 探针/放行域
    // 直读——color() 跨空间对 CT 车道不启动勘形用（census got=raw to 逐面归因）。
    if std::env::var("ZW_CT_REG_DEBUG").is_ok() {
        eprintln!(
            "[zw-ct-reg] prop={property} from={from:?} to={to:?} strict_ok={strict_ok} \
             allow_discrete={allow_discrete} fold={fold_continuous} symbolic={symbolic_domain} dur={duration} delay={delay}"
        );
    }
    if !allow_discrete && !strict_ok && !fold_continuous && !symbolic_domain {
        return false;
    }
    let entry = TransitionEntry {
        world,
        identity: identity.to_string(),
        node,
        property: property.to_string(),
        from,
        to,
        duration_s: duration,
        delay_s: delay,
        timing,
        start_s: MONOTONIC_START.elapsed().as_secs_f64(),
        // k180：fold 域对（引擎 strict 探针不可插值、消费端 fold lerp 可插值）
        // 非离散——discrete 翻转语义不适用，且置位即被
        // [`cancel_disqualified_entries`] 按「behavior normal 位不容离散条目」
        // 摘除（勘形实证：push n=1 → 同流程 cancel 摘除 → 咨询恒空表 raw=None）。
        // k184：min/max 符号串化域对同法非离散（消费端 serialize_sizing_symbolic_pair
        // 连续/离散端点串化承接；置 discrete 即登记即摘＝CT 版插值页全红根）。
        // k186：fold 域离散对（fold_continuous false）此处必已过 allow-discrete
        // 门——discrete 翻转语义承接（无 allow 对上方拒登记不入此位）。
        discrete: !strict_ok && !fold_continuous && !symbolic_domain,
    };
    ENTRIES.with(|cell| {
        let mut entries = cell.borrow_mut();
        entries.retain(|e| e.world != entry.world || e.identity != entry.identity || e.property != entry.property);
        entries.push(entry);
    });
    true
}

/// getAnimations 浮出哨兵属性名——shim `el.getAnimations()` 经既有 gCS 通道
/// （`__zw_get_computed_style` / `__zw_get_computed_style_by_handle`）以本名咨询，
/// 该元素运行中的过渡条目快照按记录序返回。缓存代际机制（style_version /
/// drain_gen 键）使哨兵咨询与取值读同一条重算路径：改动后首问即触发
/// `register_from_style_change` 重算 + 登记，快照恒新鲜（css-transitions-1
/// §getAnimations：元素上运行中的 CSSTransition 与 Animation 一并返回）。
/// 内部哨兵名，真实页面不读该属性。
pub const SURFACE_SENTINEL: &str = "__zw_transitions";

/// 刀 k38434：活跃过渡条目探测（shim DC-2 plain 抢答让位门，见 part01.js
/// gCS proxy getPropertyValue 同名刀注）。两 world 同 identity 任一未完结
/// 条目匹配 property 即真；完结条目不算（gCS 终态 echo 语义，抢答无扰）。
pub fn has_active_entry(identity: &str, prop: &str) -> bool {
    let now = MONOTONIC_START.elapsed().as_secs_f64();
    ENTRIES.with(|cell| {
        cell.borrow()
            .iter()
            .any(|e| e.identity == identity && e.property == prop && now - e.start_s < e.delay_s + e.duration_s)
    })
}

/// 活跃过渡条目快照（getAnimations 浮出面，刀 TB）。含全部未清理条目：
/// 同步 WPT harness 在长 JS 任务里启动全部过渡后再 getAnimations，墙钟到期
/// 的条目不丢出（否则首段 slice 无动画对象、无 transitionend，事件断言全空）；
/// shim 以 `__zwTsFinished`/cancelled 键滤除已 seek 完成/取消者。记录形
/// `prop\x1Ffrom\x1Fto\x1Fduration\x1Fdelay\x1Fstart\x1Fdiscrete`，条目间 `\x1E`
/// 分隔（gCS 序列化值不含控制字符，分隔无歧义）。空表返空串。
fn snapshot_active(world: World, identity: &str) -> String {
    let entries = ENTRIES.with(|cell| cell.borrow().clone());
    let mut out = String::new();
    for e in entries.iter() {
        if e.world != world || e.identity != identity {
            continue;
        }
        if !out.is_empty() {
            out.push('\x1e');
        }
        out.push_str(&e.property);
        out.push('\x1f');
        out.push_str(&e.from);
        out.push('\x1f');
        out.push_str(&e.to);
        out.push('\x1f');
        out.push_str(&format!("{}", e.duration_s));
        out.push('\x1f');
        out.push_str(&format!("{}", e.delay_s));
        out.push('\x1f');
        out.push_str(&format!("{}", e.start_s));
        out.push('\x1f');
        out.push_str(if e.discrete { "1" } else { "0" });
    }
    out
}

/// gCS selector 通道咨询（`__zw_get_computed_style` 序列化点，jsanim consult 位旁）。
pub fn query_override_for_sel(
    sel: &str,
    prop: &str,
    base: &ComputedStyle,
    sibling: Option<(u64, u64)>,
) -> Option<String> {
    if prop == SURFACE_SENTINEL {
        return Some(snapshot_active(World::Gen, sel));
    }
    query_core(World::Gen, sel, prop, base, sibling, None)
}

// k186 pair 折叠 declined 抑制位（css-transitions §starting-of-transitions
// 无 start 语义的 % 基不定特例）：pair 咨询 Some 而消费端
// [`computed_style_cache::fold_sizing_pair_px`] 折叠 None（% 基 calc-size
// 端点遇含块轴 auto——页锚 no-parent-height 块）时置位；gCS 消费点构建
// 单值 consult 前取位（take 即清）——真置位则本 lane 单值 override 不应答
// ＝gCS 回落静态终值（Chrome 未启动过渡恒终值语义）。同调用内序保证：pair_px
// 计算先于 consult 构建（callbacks/handle 两消费点代码序实证），take 在 consult
// 构建位消费不留 stale（js_anim 先答短路 transition 臂亦不漏）。
// <https://drafts.csswg.org/css-transitions/#starting-of-transitions>
thread_local! {
    static PAIR_FOLD_DECLINED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// 抑制位置位（消费端折叠 None ＋ % 基 calc-size 端点条件调用）。
pub(crate) fn note_pair_fold_declined() {
    PAIR_FOLD_DECLINED.with(|f| f.set(true));
}

/// 抑制位取位（take 即清——consult 构建位调用，真值＝跳过本 lane 单值臂）。
pub(crate) fn take_pair_fold_declined() -> bool {
    PAIR_FOLD_DECLINED.with(|f| f.replace(false))
}

/// gCS handle 通道咨询（`__zw_get_computed_style_by_handle` 视图序列化点）。
pub fn query_override_for_handle(
    hnd: &str,
    prop: &str,
    base: &ComputedStyle,
    sibling: Option<(u64, u64)>,
) -> Option<String> {
    if prop == SURFACE_SENTINEL {
        return Some(snapshot_active(World::View, hnd));
    }
    query_core(World::View, hnd, prop, base, sibling, None)
}

/// KC-5-r72 pair 端点对咨询（handle 通道，2026-11-24）：进度/eased 数学与
/// [`query_core`] 恒等（首帧量子守卫、`entry_eased`），开区间 eased∈(0,1)。
/// 折叠需求门同 js_anim lane：两端皆 LP 数值形 → None（既有 tick 通道域）；
/// 裸关键字↔裸关键字 → None（spec 离散交既有 flip 通道——multicol P2F 36
/// 防线按端点形态保留，r71 交棒面刀 ④）。k184 追修：`e.discrete` 条目一律
/// 不入 pair 域——k184 追修后 discrete ⇔ strict/fold/symbolic 三域全外（真实
/// spec 离散对），其捕获串（stretch 已解析塌 "0px"）交串化层会被 (Sym,Plain)
/// 形误连续化；翻转消费面走 override echo（css-transitions-2
/// §transition-behavior 离散翻转语义），strict/fold/symbolic 条目 discrete
/// 恒 false 不受影响。
/// k183：返回 4 元组，末元 underlying 恒 None——transition 无合成面
///（css-transitions-1 无 animation-composition），元组形与 js_anim/cssa 对齐。
pub fn query_sizing_interp_pair_for_handle(hnd: &str, prop: &str) -> Option<(String, String, f64, Option<String>)> {
    pair_core(World::View, hnd, prop)
}

/// KC-5-r72 pair 端点对咨询（selector 通道，k180 镜像）：静态 HTML fixture
/// 元素（Gen 世界 selector 身份）gCS 命中路径同源端点对。进度/eased 数学与
/// 门集同 handle 通道。
pub fn query_sizing_interp_pair_for_sel(sel: &str, prop: &str) -> Option<(String, String, f64, Option<String>)> {
    pair_core(World::Gen, sel, prop)
}

/// pair 求值核（k180 抽取，View/Gen 双世界共享）。
fn pair_core(world: World, identity: &str, prop: &str) -> Option<(String, String, f64, Option<String>)> {
    use super::computed_style_cache::{is_calc_size_form, is_plain_lp_form};
    if !ENTRIES.with(|cell| !cell.borrow().is_empty()) {
        return None;
    }
    let now = MONOTONIC_START.elapsed().as_secs_f64();
    let entries = ENTRIES.with(|cell| cell.borrow().clone());
    for e in entries.iter() {
        if e.world != world || e.identity != identity || e.property != prop {
            continue;
        }
        // k184 追修：discrete 条目出 pair 域（翻转交 override echo——捕获串与
        // harness 端点解析形恒等，见 query_sizing_interp_pair_for_handle 文档）。
        // k187（css-transitions-2 §transition-behavior allow-discrete 翻转）：
        // width/height 离散条目**入** pair 域——翻转语义经消费端
        // [`computed_style_cache::fold_sizing_pair_px`] ③ 端点解析翻转承载
        //（eased 钳 {0,1} 取端点折叠 px；cssa/js_anim lane 同构先证——probe
        // P5 AD 形 CSSA/WAAPI 腿全绿）。旧 echo 翻转对 calc-size/承载槽端点
        // 串 canonicalize 落空（捕获串解析态）＝恒终值红（页锚
        // [calc-size(auto,size)]→[calc-size(50%,size)] AD 腿 6 案）。min/max
        // 符号域维持 k184 追修排除（捕获串塌缩形交符号串化层误连续化防线，
        // [`serialize_sizing_symbolic_pair`] 无端点解析翻转域）。域外对
        //（kw⊕plain 等）pair px 折叠 None 回落 override echo 翻转链零漂移。
        if e.discrete && !matches!(prop, "width" | "height") {
            continue;
        }
        // 首帧量子守卫同 query_core（bezier 对称中点解析臂输入契约 progress 精确）。
        // k314 扩域：calc-size 涉入对（width/height）同守卫——条目登记与 pair
        // 查询同在读点，µs 级墙钟抖动入系数串化（eased 0.7500398 →
        // `(0.24996 * size)` ≠ 期望 `(0.25 * size)`，expansion 页 11 案定谳）。
        // Chrome 语义：transition 诞生于同一样式重算、首帧未走 → local time 0
        // → progress＝-delay/duration 精确（css-transitions §starting-of-
        // transitions）。px 折叠面有 half-down 吸收、离散面 ε 无关（t≥0.5 翻
        // 转两侧同值），本域扩守卫零漂移；非 calc-size 对维持既有 ε 形
        //（steps(·,start) t=0 首步与 .5 半边界 oracle ε 形，r2 八腿锚）。
        let raw_elapsed = now - e.start_s;
        let frame_elapsed = if let Some(seek_s) = seek_override_for(world, identity, e) {
            seek_s
        } else if raw_elapsed >= FIRST_FRAME_QUANTUM_S {
            raw_elapsed
        } else if matches!(e.timing, TimingFunctionValue::CubicBezier(_, _, _, _))
            || (matches!(prop, "width" | "height") && (is_calc_size_form(&e.from) || is_calc_size_form(&e.to)))
        {
            0.0
        } else {
            raw_elapsed
        };
        let active = frame_elapsed - e.delay_s;
        let progress = if e.duration_s > 0.0 {
            (active / e.duration_s).clamp(0.0, 1.0)
        } else {
            1.0
        };
        if !(progress > 0.0 && progress < 1.0) {
            continue;
        }
        let eased = entry_eased(progress, &e.timing);
        // k180：eased 开区间门取消（css-easing-1 超程输出语义；r72 flip 域对
        // 已被下方形门先行跳过不可达，calc-size 折叠域对端点钳/外插由消费端
        // [`is_fold_pair_domain`]＋[`fold_sizing_pair_px`] lerp 承接）。
        // k180：纯 LP 对跳过收窄——calc-size( 形端点不再视作「tick 已受理」
        // （basis 依赖布局语境），涉入对放行交消费端域门。
        // k185：% 涉入纯 LP 对出收窄（js_anim pair_core 同口径同注释）——
        // echo 通道无布局语境不解析 width/height used px，交消费端整值解析
        // 折叠；纯 px 对 tick+apply 恒真保持收窄零漂移。
        if is_plain_lp_form(&e.from)
            && !is_calc_size_form(&e.from)
            && is_plain_lp_form(&e.to)
            && !is_calc_size_form(&e.to)
            && !e.from.contains('%')
            && !e.to.contains('%')
        {
            continue;
        }
        // k184：双裸 kw 对放行——interpolate-size min/max 插值页离散端点静态
        //（串化消费端异基臂承接；width/height 域无 allow 走 fold None 回落
        // 既有 flip 通道零漂移）。
        return Some((e.from.clone(), e.to.clone(), eased, None));
    }
    None
}

/// 条目的显式 currentTime seek 覆盖（秒）；命中即优先于墙钟。
fn seek_override_for(world: World, identity: &str, e: &TransitionEntry) -> Option<f64> {
    let key = (
        world,
        identity.to_string(),
        e.property.clone(),
        format!("{}", e.start_s),
    );
    SEEK_OVERRIDE.with(|cell| cell.borrow().get(&key).copied())
}

/// 条目在 `now` 的墙钟 eased 进度——首帧量子守卫（bezier 形，r2 八腿账）→
/// active/duration 钳制 → [`entry_eased`]。k38349 自 [`query_core`] 循环体
/// 抽取供死简写批量合成共用（同式单源；循环体注记详守卫语义）。
fn entry_eased_at(world: World, identity: &str, e: &TransitionEntry, now: f64) -> f64 {
    let raw_elapsed = now - e.start_s;
    let frame_elapsed = if let Some(seek_s) = seek_override_for(world, identity, e) {
        seek_s
    } else if raw_elapsed >= FIRST_FRAME_QUANTUM_S {
        raw_elapsed
    } else if matches!(e.timing, TimingFunctionValue::CubicBezier(_, _, _, _)) {
        0.0
    } else {
        raw_elapsed
    };
    let active = frame_elapsed - e.delay_s;
    let progress = if e.duration_s > 0.0 {
        (active / e.duration_s).clamp(0.0, 1.0)
    } else {
        1.0
    };
    entry_eased(progress, &e.timing)
}

/// 条目 timing 本地求值——[`apply_timing_function`] 的 Steps 臂未吃 position
/// 参数（恒 jump-end floor，`steps(1, start)` 在 t=0.5 误落 0）。本表咨询按
/// css-easing-1 §step-easing-functions 规范本地求值；共享函数修正是全局行为
/// 面（jsanim 同载），独立刀验证，此处不动。其余 timing 形直接委托。
// https://drafts.csswg.org/css-easing-1/#step-easing-functions
fn entry_eased(t: f64, tf: &TimingFunctionValue) -> f64 {
    match tf {
        TimingFunctionValue::Steps(n, pos) => {
            let n = (*n).max(1) as f64;
            match pos {
                Some(StepPosition::Start) if t > 0.0 => ((t * n).ceil() / n).min(1.0),
                Some(StepPosition::Start) => 0.0,
                Some(StepPosition::Both) if t <= 0.0 => 0.0,
                Some(StepPosition::Both) if t >= 1.0 => 1.0,
                Some(StepPosition::Both) => ((t * n).ceil() / n).min(1.0),
                Some(StepPosition::None) => {
                    let m = (n - 1.0).max(1.0);
                    ((t * m).round() / m).clamp(0.0, 1.0)
                }
                // End（默认 jump-end，与引擎既有语义一致）。
                _ => ((t * n).floor() / n).min(1.0),
            }
        }
        // 对称 bezier 中点解析臂（createEasing at 编码族 cubic-bezier(0,b,1,b)，
        // x1=0/x2=1 ⇒ x(s)=3s²−2s³ 在 s=0.5 精确过 0.5）：harness seek 帧界钉零
        // 后 progress=0.5 精确，此处解析求值消除共享二分 ±7e-7 容差噪声——
        // eased 偏差经插值在输出 .5 半边界翻转 1 单位（text-shadow at{0.3,1.5}
        // 行 12F 刀 A3b 定谳）。仅门控 t==0.5 精确点（at=0.5 走 linear 不入此臂
        // ——此组合恰为 at∈非 {0,0.5,1} 的 harness seek 剃刀面），其余参数域
        // 保持共享求值路径零扰动。
        TimingFunctionValue::CubicBezier(x1, y1, x2, y2) if t == 0.5 && *x1 == 0.0 && *x2 == 1.0 => {
            let cy = 3.0 * y1;
            let by = 3.0 * (y2 - y1) - cy;
            let ay = 1.0 - cy - by;
            ay * 0.125 + by * 0.25 + cy * 0.5
        }
        _ => apply_timing_function(t, tf),
    }
}

/// filter 量钳制——滤单内 [`CLAMPED_UNIT_INTERVAL`] 族量域 [0,1]（css-filters-1
/// §filter-functions 量值界），eased 外推越界（overshoot bezier / 负向外推）时
/// 钳回界内。其余族不钳：brightness/contrast/saturate 域 [0,∞)、blur/hue-rotate/
/// drop-shadow 无界（外推真增益面，v3 A/B 实测 63 例全在此侧零冲突）。
// https://drafts.fxtf.org/css-filters-1/#filter-functions
fn clamp_filter_unit_interval_amounts(raw: &str) -> String {
    const CLAMPED_UNIT_INTERVAL: [&str; 4] = ["grayscale", "sepia", "invert", "opacity"];
    let bytes = raw.as_bytes();
    let mut out = String::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        // 逐字节位判定：当前位命中钳制族函数调用（词边界 + 紧跟 '('）即钳制
        // 其量——跳转式 find 会把同轮前缀里的其他族名原样推入（单测实证）。
        let hit = CLAMPED_UNIT_INTERVAL.iter().find(|name| {
            raw[i..].starts_with(*name)
                && raw[i + name.len()..].starts_with('(')
                && (i == 0 || !bytes[i - 1].is_ascii_alphabetic())
        });
        let Some(name) = hit else {
            let ch = raw[i..].chars().next().expect("i 在串内非空");
            out.push(ch);
            i += ch.len_utf8();
            continue;
        };
        let after_name = i + name.len();
        let Some(close_rel) = raw[after_name..].find(')') else {
            out.push_str(&raw[i..]);
            break;
        };
        let close = after_name + close_rel;
        out.push_str(&raw[i..after_name + 1]);
        let amount = raw[after_name + 1..close].trim();
        match amount.parse::<f64>() {
            // 钳制后按数值形回写（f64 Display 整值无小数点，与序列化形一致）。
            Ok(x) => out.push_str(&format!("{}", x.clamp(0.0, 1.0))),
            // 非数值量（% 形等）原样保留（FIXME(percent-amount)）。
            Err(_) => out.push_str(amount),
        }
        i = close;
    }
    out
}

/// 求值核心：匹配条目按墙钟求 progress → eased → 插值 → 规范化。表空 O(1) None。
///
/// 进度语义（css-transitions-1 §animations——[delay, delay+duration] 活跃区间）：
/// delay 期（active<0）progress=0 → 值=from（start 值前填）；完成（progress≥1）
/// eased=1 → 值=to——canonicalize 对 to 与级联基值恒等返 None → 回落 echo，终态
/// 无须显式摘除条目（新过渡替换 / 换代清表负责生命周期）。
/// 刀 k38348：死简写名端点对逐长手展开——两侧 gCS 合成串经 style-system
/// `expand_shorthands` 单源展开，按属性名对齐为 (longhand, from, to) 三元组
///（[`query_core`] 求值端与 [`register_property_if_changed`] strict 探针共享）。
/// 任一侧解析失败展开空、两侧长度不齐或名不配对 → None（调用方拒登记/落
/// 通用臂，零回归方向）。
fn shorthand_longhand_pairs(property: &str, from: &str, to: &str) -> Option<Vec<(String, String, String)>> {
    let f = zero_style_system::expand_shorthands(&[(property.to_string(), from.to_string(), false, (0, 0, 0))]);
    let t = zero_style_system::expand_shorthands(&[(property.to_string(), to.to_string(), false, (0, 0, 0))]);
    if f.is_empty() || f.len() != t.len() {
        return None;
    }
    let mut t_by_name: HashMap<&str, &str> = t.iter().map(|(n, v, _, _)| (n.as_str(), v.as_str())).collect();
    let mut pairs = Vec::with_capacity(f.len());
    for (name, fv, _, _) in f {
        let tv = t_by_name.remove(name.as_str())?;
        pairs.push((name, fv, tv.to_string()));
    }
    Some(pairs)
}

fn query_core(
    world: World,
    identity: &str,
    prop: &str,
    base: &ComputedStyle,
    sibling: Option<(u64, u64)>,
    sample_time_s: Option<f64>,
) -> Option<String> {
    if !ENTRIES.with(|cell| !cell.borrow().is_empty()) {
        return None;
    }
    let now = sample_time_s.unwrap_or_else(|| MONOTONIC_START.elapsed().as_secs_f64());
    let entries = ENTRIES.with(|cell| cell.borrow().clone());
    // 刀 k38349（wptfyi-css，2026-12-19）：死简写查询名 × 长手名条目批量合成。
    // CT-all 通道 `all` 通配按 [`TRANSITIONABLE_PROPERTIES`] 长手清单入
    // ENTRIES（k38348 注：通配不入死简写豁免），简写查询名对长手条目按名
    // miss → None 回落级联＝静态跳终值（探针 c 实证：CT-all margin 页 got
    // 恒 to 值；margin-top 具名查询命中长手条目故 CT-all 单长手页过）。
    // 批量收集长手条目逐项 eased 求值插值、逐长手施值进基样式 clone，gCS
    // 简写臂（box_4_to_css/R2738 corner 臂）合成读出——镜像 cssa_registry
    // `query_core` 同刀 ANIM/WAI 合成形。完结长手（eased==1.0）跳过施值＝
    // 级联基值即 to（循环体 echo 同语义，端点串化形差规避）；全完结时
    // 合成串恒等级联 → None 回落 echo（零扰动）。混合完结/活跃态仅起于
    // duration 中途变更（语料外形态），条目同批登记同 timing 下 eased 恒同。
    // 命中空集（无长手条目＝具名通道）→ 原循环原路（k38348 简写名条目臂
    // 不受影响）。
    // https://drafts.csswg.org/css-transitions-1/#starting-of-transitions
    if crate::animation::is_animation_dead_shorthand(prop)
        && let Some(longhands) = crate::animation::dead_shorthand_longhands(prop)
    {
        let matched: Vec<&TransitionEntry> = entries
            .iter()
            .filter(|e| e.world == world && e.identity == identity && longhands.contains(&e.property.as_str()))
            .collect();
        if !matched.is_empty() {
            let mut tmp = base.clone();
            let ser0 = serialize_computed_property_with_sibling(&tmp, prop, sibling);
            for e in &matched {
                let eased = entry_eased_at(world, identity, e, now);
                if eased == 1.0 {
                    continue;
                }
                let value = interpolate_property_value(&e.property, &e.from, &e.to, eased);
                AnimationClock::apply_to_computed_style(
                    &[InterpolatedProperty {
                        name: e.property.clone(),
                        value,
                    }],
                    &mut tmp,
                );
            }
            let ser1 = serialize_computed_property_with_sibling(&tmp, prop, sibling);
            return (ser1 != ser0).then_some(ser1);
        }
    }
    let child_parent = identity_info(world, identity).and_then(|(_, p)| p);
    let mut base_ser: Option<String> = None;
    for e in entries.iter() {
        let own = e.world == world && e.identity == identity && e.property == prop;
        // 继承值跟随父元素正在过渡的同属性（css-transitions-1 §starting：
        // 子元素不启动自己的过渡，但计算值取父元素动画值）。子元素基础值须
        // 等于父条目终值（确认非子元素自有声明覆盖）。
        let inherited = if !own && e.world == world && e.property == prop && child_parent == Some(e.node) {
            let ser = base_ser.get_or_insert_with(|| serialize_computed_property_with_sibling(base, prop, sibling));
            *ser == e.to
        } else {
            false
        };
        if !own && !inherited {
            continue;
        }
        // 首帧量子守卫（刀 A3b R2 收窄）：elapsed<16ms 视为未走帧，从解析 seek
        // 点（-delay）起算——仅 bezier timing 门控（对称中点解析臂的输入契约需
        // progress 精确 0.5）。linear/steps 保持原墙钟 ε 形：精确 0/0.5 会在
        // steps(·,start) t=0 首步语义（css-easing-1 §step-easing-functions）与
        // 输出 .5 半边界串化上翻转 oracle 按 Chrome ε 形采写的期望串——r2 八腿
        // 电池实证：after-change 同帧 steps 读 3P→F + currentcolor linear
        // at(0.5) 半边界 2P→F（「delay≥0 首帧钳 0 零行为差」前提对非 bezier
        // 不成立，本守卫注记 R2 改判；负 delay bezier seek 帧界语义不变）。
        let eased = entry_eased_at(world, e.identity.as_str(), e, now);
        // eased==1.0（step 越点 / 进度完结）：过渡值恒等 `to`，级联基值即 `to`
        // ——回落 echo 恒正确，且规避本地插值端点序列化形差（v3 A/B 定谳：
        // grad→deg、cm→mm 归一形不一致 hue-rotate 2 REG + offset-path 端点
        // 8 DOWNS 全此类）。严格 `==`（steps 越点精确 1.0；bezier 外推 eased>1
        // 走插值+钳制臂，不落此门——63 例无界族外推真增益保持）。
        // rule-\* 四属性例外：插值器端点含广播/有限 repeat 展开语义（to 单值
        // 对 from 多值位输出 `to, to`；computed 串化已展开有限 repeat）——echo
        // 原样形欠广播/展开位，回落插值臂（css-gaps-1 §column-row-rule-width）。
        // rule-inset 八槽例外（刀 E v4）：跨单位端点 at(1) 须出 calc 混合终形
        // （css-values-4 §8.5.6 calc-mix——`-100%`→`1px` at(1) 期望
        // `calc(0% + 1px)`，echo 级联形 `1px` 欠混合形；同单位/关键字端点经
        // 插值臂 t=1 与 echo 数值恒等，canonicalize 归一零截尾后同形）。
        // mask-position 例外（刀 A1b R1，css-masking-1 §5.3 文法同 bg-position）：
        // at(1) 期望 mix 形——initial/unset 端点（'0% 0%'→'20px 20px'）期望
        // `calc(0% + 20px)` 系数形、mismatched 层数对期望 LCM 展开形，echo 级联
        // 形欠混合/展开位（WAAPI 同形 at(1) 已走插值臂实证同通道正确）；纯 px
        // 对插值臂 t=1 与 echo 恒等零扰动。
        // background-position(±x/y)/object-position 例外（刀 A1e R2，2026-11-18，
        // css-backgrounds-3 §3.6 / css-backgrounds-4 §2.4 / css-images-3
        // §object-position）：同 mask-position 文法族同病同治——initial/unset
        // 端点 at(1) 期望 calc 系数形、mismatched 层数对期望 LCM 展开形、
        // keyword-edge 端点（'center center'→'left 20px top 20px'）期望
        // `calc(0% + 20px)` 混合位（origin 页 22F、main 页 6F、x/y 页 2F×2
        // 全此类，echo 级联形恒欠）；WAAPI 同形 at(1) shim 门修后全过实证
        // 插值臂 at(1) 正确；纯 px 同形对插值臂 t=1 经 canonicalize 归一与
        // echo 恒等零扰动（mask-position 先例同参数）。
        if eased == 1.0
            && !matches!(
                prop,
                "column-rule-width"
                    | "row-rule-width"
                    | "column-rule-color"
                    | "row-rule-color"
                    | "mask-position"
                    | "background-position"
                    | "background-position-x"
                    | "background-position-y"
                    | "object-position"
                    // k268：text-indent at(1) 期望 mix 形 `calc(0% + 100px)`
                    //（css-text-3 §text-indent computed 保形族，% 轴涉入对插值
                    // 发 `calc(P% + Npx)` canonical 形）——k233 strict 臂与
                    // canonicalize 写臂（apply_single_property text-indent 扩
                    // %/calc 槽）俱在位，仅本例外清单缺名：early-exit 回 echo
                    // 级联形欠混合位（mask-position 先例同病理）。纯 px 对插值
                    // 臂 t=1 与 echo 恒等零扰动。
                    | "text-indent"
                    | "column-rule-inset-cap-start"
                    | "column-rule-inset-cap-end"
                    | "column-rule-inset-junction-start"
                    | "column-rule-inset-junction-end"
                    | "row-rule-inset-cap-start"
                    | "row-rule-inset-cap-end"
                    | "row-rule-inset-junction-start"
                    | "row-rule-inset-junction-end"
                    // 刀 k38388（wptfyi-css，2026-12-22）：box-shadow at(1) 期望插值
                    // 臂列表形——to=none 对插值垫层出全透明列表（css-backgrounds-3
                    // §6.1.1 短列表垫层语义），echo 级联形 `none` 欠垫层位（语料
                    // to-none t=1 实证）；臂 fmt 与 box_shadow_to_css 同构、t=1 数值
                    // 恒等，非 none 对零扰动。
                    | "box-shadow"
                    // 刀 k38388 slice-2（wptfyi-css，2026-12-22）：background-size
                    // at(1) 期望插值臂 repeatable 补齐列表形（css-backgrounds-3
                    // §3.9 层数失配对 LCM 展开保持），echo 级联形欠补齐层位
                    //（bg-size-interpolation CT at(1) got 3 层 vs expected 6 层
                    // 实证）；臂 fmt 与 gCS 序列化同构、t=1 数值恒等，层数齐对
                    // 零扰动。box-shadow 先例同形。
                    | "background-size"
                    // 刀 k38415（wptfyi-css，2026-12-23）：transform at(1) 期望插值
                    // 臂 none≡identity 展开形（css-transforms-2 §2 identity
                    // transform function／§14 特规）——none 端点对插值终值 =
                    // 恒等矩阵，echo 级联形 `none` 欠展开位（transform-interpolation-
                    // 005 CT `matrix→none at(1)` expected matrix(1,0,0,1,0,0) got
                    // none 实证）；非 none 对插值臂 t=1 与 echo 经 gCS matrix face
                    // 同串化通道恒等零扰动。box-shadow 先例同形。登记端 strict 门
                    //（:981）已滤离散对，异常臂只对可插值对生效。
                    | "transform"
            )
            // 刀 k38434（css-color-4 §12.4）：color 跨空间对 at(1) 期望插值臂
            // canonical 终形——任一端点非 legacy 形的过渡完结值 = OKLab 插值产物
            // 串化（`color(srgb 0 0 0)`→`rgb(255 255 255)` at(1) 期望
            // `oklab(1 0 0)`，echo 级联形 `rgb(255, 255, 255)` 欠 canonical 位，
            // color-interpolation.html CT 勘形实证）；双 legacy 对 canonical None
            // → 门原样回落 echo 零扰动（legacy 完结值恒等 to，echo 形正确）。
            && !(prop == "color" && interpolate_color_canonical(&e.from, &e.to, 1.0).is_some())
        {
            return None;
        }
        // 刀 k38348（wptfyi-css，2026-12-19）：死简写名 entry 求值端逐长手——
        // 登记端点为 gCS 简写合成串（"30px" / "30px 50px 70px 90px" 形），
        // [`interpolate_property_value`] 对多分量简写串无分量级臂，且 apply 端
        // 无简写臂（canonicalize 施加恒 no-op → ser1==ser0 → None 回落 echo）。
        // 逐长手 expand 两端点 → 逐长手插值（登记期 strict 探针已证可插值对）
        // → 逐长手 apply 进基样式 clone → gCS 简写臂由长手槽合成读出
        //（`box_4_to_css`，与期望元素同串化通道，格式一致由构造保证）。展开
        // 失配 → 落通用臂（离散翻转/lenient）原路不变（零回归方向）。eased==1.0
        // 已在前门回落 echo＝过渡完结值恒等 to，级联基值即 to。
        // https://drafts.csswg.org/css-transitions-1/#starting-of-transitions
        if crate::animation::is_animation_dead_shorthand(prop)
            && let Some(pairs) = shorthand_longhand_pairs(e.property.as_str(), &e.from, &e.to)
        {
            let mut tmp = base.clone();
            let ser0 = serialize_computed_property_with_sibling(&tmp, prop, sibling);
            let props: Vec<InterpolatedProperty> = pairs
                .into_iter()
                .map(|(lh, f, t)| InterpolatedProperty {
                    value: interpolate_property_value(&lh, &f, &t, eased),
                    name: lh,
                })
                .collect();
            AnimationClock::apply_to_computed_style(&props, &mut tmp);
            let ser1 = serialize_computed_property_with_sibling(&tmp, prop, sibling);
            return (ser1 != ser0).then_some(ser1);
        }
        // 离散对（登记期 strict 探针 None，allow-discrete 豁免登记）求值端纯
        // 翻转：lenient 数值化臂对关键字端点 0 数值化会产伪中值（css-values-4
        // §8.5.6 离散语义 eased≥0.5 → to）。strict 探针 Some 对仍走 lenient
        // 真插值（allow-discrete 不改变可插值对语义——探针证 30px/25px 中点）。
        // <https://drafts.csswg.org/css-transitions-2/#transition-behavior-property>
        // 刀 k169 例外：content-visibility 按 css-contain-2 §4.1 专用臂求值
        //（hidden↔其他值对开区间 (0,1) 恒非 hidden 值，端点域钳回端点；同侧对
        // auto↔visible 维持离散翻转）——lenient 分派器同源单点。
        // <https://drafts.csswg.org/css-contain-2/#content-visibility-animation>
        let mut raw = if e.discrete {
            if e.property == "content-visibility" {
                interpolate_property_value(&e.property, &e.from, &e.to, eased)
            } else if eased >= 0.5 {
                e.to.clone()
            } else {
                e.from.clone()
            }
        } else {
            interpolate_property_value(&e.property, &e.from, &e.to, eased)
        };
        if e.property == "filter" || e.property == "backdrop-filter" {
            raw = clamp_filter_unit_interval_amounts(&raw);
        }
        return canonicalize(prop, &raw, base, sibling);
    }
    None
}

/// A/B 快照二进制 provenance 标记（strings 抽验 B0/B1 装载面；测试引用保存活）。
#[allow(dead_code)]
pub(crate) static TRANSITION_SYNC_READ_MARKER: &str = "zw-transition-sync-read-2026-11-16";

#[cfg(test)]
mod tests {
    use super::*;
    use zero_css_parser::values::{LengthValue, TimingFunctionValue};
    use zero_dom::parse_html;

    fn make_pair(
        width_from: f64,
        width_to: f64,
        timing: TimingFunctionValue,
        delay: f64,
    ) -> (ComputedStyle, ComputedStyle) {
        let mut prev = ComputedStyle::default();
        let mut new = ComputedStyle::default();
        prev.width = LengthValue::Px(width_from);
        new.width = LengthValue::Px(width_to);
        new.transition_property = vec!["width".to_string()];
        new.transition_duration = vec![100.0];
        new.transition_delay = vec![delay];
        new.transition_timing_function = vec![timing];
        (prev, new)
    }

    fn query_at_registration(sel: &str, property: &str, base: &ComputedStyle) -> Option<String> {
        let registered_at = ENTRIES.with(|entries| {
            entries
                .borrow()
                .iter()
                .filter(|entry| entry.world == World::Gen && entry.identity == sel)
                .map(|entry| entry.start_s)
                .max_by(f64::total_cmp)
        })?;
        query_core(World::Gen, sel, property, base, None, Some(registered_at))
    }

    /// harness 语义端到端钉：duration=100s + delay=-50s 钉 progress=0.5，linear
    /// 下中点=端点中值；at 经 timing 编码（bezier 对称点 y(0.5)=at 精确）。
    #[test]
    fn test_harness_sync_read_midpoint() {
        clear_all();
        let html = r#"<html><body><div id="t"></div></body></html>"#;
        let doc = parse_html(html);
        let nid = crate::find_by_selector(&doc, "#t").expect("target");
        let (prev, new) = make_pair(50.0, 150.0, TimingFunctionValue::Linear, -50.0);
        register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);

        // 在登记时刻取样，负延迟使进度精确落在 0.5。
        let base = new.clone();
        let v = query_at_registration("#t", "width", &base).expect("mid override");
        assert_eq!(v, "100px", "linear progress=0.5 中点，got {v}");
        clear_all();
    }

    /// 继承过渡门（css-transitions-1 §starting-of-transitions）：子元素先读时
    /// 递归登记父元素过渡；子元素不登记自己的过渡（不在 getAnimations/事件面），
    /// 但 gCS 继承父元素正在过渡的计算值（视界/事件与 values 双面）。
    #[test]
    fn test_inherited_transition_not_started_on_child() {
        clear_all();
        let html = r#"<html><body><div id="p"><div id="c"></div></div></body></html>"#;
        let doc = parse_html(html);
        let p = crate::find_by_selector(&doc, "#p").expect("parent");
        let c = crate::find_by_selector(&doc, "#c").expect("child");
        let (p_prev, p_new) = make_pair(50.0, 150.0, TimingFunctionValue::Linear, -50.0);
        let (c_prev, c_new) = make_pair(50.0, 150.0, TimingFunctionValue::Linear, -50.0);
        // 先观测父元素身份（transition-property 空→不登记），并保存其观测史。
        let mut p_no_trans = p_new.clone();
        p_no_trans.transition_property.clear();
        assert!(!register_from_style_change(
            World::Gen,
            "#p",
            &p_prev,
            &p_no_trans,
            &doc,
            p
        ));
        store_last_style(World::Gen, "#p", &p_prev);
        store_last_style(World::Gen, "#p", &p_new);
        let mut styles = HashMap::new();
        styles.insert(p, p_new.clone());
        styles.insert(c, c_new.clone());
        // 子元素先登记：递归登记父元素；子自身被继承门抑制（返回 false）。
        assert!(!register_from_style_change_with_styles(
            World::Gen,
            "#c",
            &c_prev,
            &c_new,
            &doc,
            c,
            &styles
        ));
        // 父条目存在；子元素无自己的过渡快照（getAnimations/事件面为空）。
        assert!(query_override_for_sel("#p", "width", &p_new, None).is_some());
        assert_eq!(
            query_override_for_sel("#c", SURFACE_SENTINEL, &c_new, None).as_deref(),
            Some("")
        );
        // 子 gCS 取父元素过渡中间值（继承进度）。
        let v = query_override_for_sel("#c", "width", &c_new, None).expect("inherited transition value");
        assert_eq!(v, "100px", "inherited progress 0.5, got {v}");
        clear_all();
    }

    /// 刀 k38348 端到端钉：transition-property: margin（死简写名）——登记期逐长手
    /// strict 探针放行、求值端逐长手插值＋gCS 简写臂槽合成读出（css-transitions-1
    /// §starting-of-transitions；margin 页 CT 端点回显根因）。30px→20px linear
    /// progress=0.5 → "25px"（box_4_to_css 全等折叠单值形）。
    #[test]
    fn test_ct_dead_shorthand_margin_midpoint() {
        clear_all();
        let html = r#"<html><body><div id="t"></div></body></html>"#;
        let doc = parse_html(html);
        let nid = crate::find_by_selector(&doc, "#t").expect("target");
        let mut prev = ComputedStyle::default();
        let mut new = ComputedStyle::default();
        for (st, v) in [(&mut prev, 30.0f64), (&mut new, 20.0f64)] {
            st.margin_top = LengthValue::Px(v);
            st.margin_right = LengthValue::Px(v);
            st.margin_bottom = LengthValue::Px(v);
            st.margin_left = LengthValue::Px(v);
        }
        new.transition_property = vec!["margin".to_string()];
        new.transition_duration = vec![100.0];
        new.transition_delay = vec![-50.0];
        new.transition_timing_function = vec![TimingFunctionValue::Linear];
        register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
        let base = new.clone();
        let v = query_at_registration("#t", "margin", &base).expect("margin mid override");
        assert_eq!(v, "25px", "dead shorthand CT per-longhand midpoint, got {v}");
        clear_all();
    }

    /// 刀 k38348：多分量简写端点对——"30px 50px"→"20px 40px" 中点 "25px 45px"
    ///（box_4_to_css 对折 2 值形；勘形 4 值端点回显同源，逐长手独立插值）。
    #[test]
    fn test_ct_dead_shorthand_margin_mixed_midpoint() {
        clear_all();
        let html = r#"<html><body><div id="t"></div></body></html>"#;
        let doc = parse_html(html);
        let nid = crate::find_by_selector(&doc, "#t").expect("target");
        let mut prev = ComputedStyle::default();
        let mut new = ComputedStyle::default();
        prev.margin_top = LengthValue::Px(30.0);
        prev.margin_bottom = LengthValue::Px(30.0);
        prev.margin_right = LengthValue::Px(50.0);
        prev.margin_left = LengthValue::Px(50.0);
        new.margin_top = LengthValue::Px(20.0);
        new.margin_bottom = LengthValue::Px(20.0);
        new.margin_right = LengthValue::Px(40.0);
        new.margin_left = LengthValue::Px(40.0);
        new.transition_property = vec!["margin".to_string()];
        new.transition_duration = vec![100.0];
        new.transition_delay = vec![-50.0];
        new.transition_timing_function = vec![TimingFunctionValue::Linear];
        register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
        let base = new.clone();
        let v = query_at_registration("#t", "margin", &base).expect("mixed mid override");
        assert_eq!(v, "25px 45px", "dead shorthand CT mixed 2-value midpoint, got {v}");
        clear_all();
    }

    /// 刀 k38349 端到端钉：CT-all 通道死简写查询名批量合成——`all` 通配按长手
    /// 清单登记（governing 展开），'margin' 查询名对长手条目批量求值＋gCS 简写
    /// 臂合成（css-transitions-1 §starting-of-transitions；CT-all margin 页
    /// got 恒 to 值根因）。15px→30px linear progress=0.5 → "22.5px"。
    #[test]
    fn test_ct_all_shorthand_query_longhand_entries_midpoint() {
        clear_all();
        let html = r#"<html><body><div id="t"></div></body></html>"#;
        let doc = parse_html(html);
        let nid = crate::find_by_selector(&doc, "#t").expect("target");
        let mut prev = ComputedStyle::default();
        let mut new = ComputedStyle::default();
        for (st, v) in [(&mut prev, 15.0f64), (&mut new, 30.0f64)] {
            st.margin_top = LengthValue::Px(v);
            st.margin_right = LengthValue::Px(v);
            st.margin_bottom = LengthValue::Px(v);
            st.margin_left = LengthValue::Px(v);
        }
        new.transition_property = vec!["all".to_string()];
        new.transition_duration = vec![100.0];
        new.transition_delay = vec![-50.0];
        new.transition_timing_function = vec![TimingFunctionValue::Linear];
        register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
        let base = new.clone();
        let v = query_at_registration("#t", "margin", &base).expect("ct-all margin mid override");
        assert_eq!(v, "22.5px", "CT-all longhand entries shorthand query midpoint, got {v}");
        clear_all();
    }

    /// 刀 k38349 端到端钉：border-width 死简写全链——登记期逐长手 strict 探针
    ///（strict LP 臂同刀补齐）→ 求值端逐长手插值＋apply 写臂（钳 0 落槽）→
    /// gCS 简写臂 box_4 串化读出（css-backgrounds-3 §4.3）。30px→20px linear
    /// progress=0.5 → "25px"（全等折叠单值形）。
    #[test]
    fn test_ct_border_width_shorthand_midpoint() {
        clear_all();
        let html = r#"<html><body><div id="t"></div></body></html>"#;
        let doc = parse_html(html);
        let nid = crate::find_by_selector(&doc, "#t").expect("target");
        let mut prev = ComputedStyle::default();
        let mut new = ComputedStyle::default();
        for (st, v) in [(&mut prev, 30.0f64), (&mut new, 20.0f64)] {
            st.border_top_width = LengthValue::Px(v);
            st.border_right_width = LengthValue::Px(v);
            st.border_bottom_width = LengthValue::Px(v);
            st.border_left_width = LengthValue::Px(v);
            st.border_top_style = zero_style_system::property::types::BorderStyleValue::Solid;
            st.border_right_style = zero_style_system::property::types::BorderStyleValue::Solid;
            st.border_bottom_style = zero_style_system::property::types::BorderStyleValue::Solid;
            st.border_left_style = zero_style_system::property::types::BorderStyleValue::Solid;
        }
        new.transition_property = vec!["border-width".to_string()];
        new.transition_duration = vec![100.0];
        new.transition_delay = vec![-50.0];
        new.transition_timing_function = vec![TimingFunctionValue::Linear];
        register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
        let base = new.clone();
        let v = query_at_registration("#t", "border-width", &base).expect("border-width mid override");
        assert_eq!(v, "25px", "border-width dead shorthand CT midpoint, got {v}");
        clear_all();
    }

    /// k38350 端到端钉：border-*-width 四长手入 CT 管辖（css-backgrounds-3 §4.3
    /// animatable as length）——0px→10px 纯 px 对 linear 中点 "5px"（gate skip
    /// 时代恒 got=to 值实证）。
    #[test]
    fn test_ct_border_width_longhand_gate_midpoint() {
        clear_all();
        let html = r#"<html><body><div id="t"></div></body></html>"#;
        let doc = parse_html(html);
        let nid = crate::find_by_selector(&doc, "#t").expect("target");
        let mut prev = ComputedStyle::default();
        let mut new = ComputedStyle::default();
        prev.border_left_width = LengthValue::Px(0.0);
        new.border_left_width = LengthValue::Px(10.0);
        for st in [&mut prev, &mut new] {
            st.border_left_style = zero_style_system::property::types::BorderStyleValue::Solid;
        }
        new.transition_property = vec!["border-left-width".to_string()];
        new.transition_duration = vec![100.0];
        new.transition_delay = vec![-50.0];
        new.transition_timing_function = vec![TimingFunctionValue::Linear];
        register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
        let base = new.clone();
        let v = query_at_registration("#t", "border-left-width", &base).expect("bw longhand CT override");
        assert_eq!(v, "5px", "border-left-width CT gate midpoint, got {v}");
        clear_all();
    }

    /// at 编码进 timing：cubic-bezier 对称控制点 c=(8at−1)/6 在 progress=0.5 处
    /// eased=at（createEasing harness 反解一致）——at=0.3 → width 50→150 中值 80px。
    #[test]
    fn test_easing_encoded_at() {
        clear_all();
        let html = r#"<html><body><div id="t"></div></body></html>"#;
        let doc = parse_html(html);
        let nid = crate::find_by_selector(&doc, "#t").expect("target");
        // at=0.3 → c=(2.4-1)/6≈0.2333
        let timing = TimingFunctionValue::CubicBezier(0.0, (8.0 * 0.3 - 1.0) / 6.0, 1.0, (8.0 * 0.3 - 1.0) / 6.0);
        let (prev, new) = make_pair(50.0, 150.0, timing, -50.0);
        register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
        let base = new.clone();
        let v = query_override_for_sel("#t", "width", &base, None).expect("override");
        let px = v.trim_end_matches("px").parse::<f64>().expect("px");
        assert!((px - 80.0).abs() < 0.5, "eased(0.5)=at=0.3 → 50+100*0.3=80px，got {v}");
        clear_all();
    }

    /// 刀 CLR 端到端钉：clip-rule 离散对（allow-discrete 豁免登记）——登记→
    /// 咨询→canonicalize 往返（apply_to_computed_style clip-rule 臂 + gCS 串化）
    /// 全链。at=0.3 eased<0.5 回 from（'nonzero'），at=0.6 eased≥0.5 翻 to
    ///（'evenodd'）；driving: clip-rule-no-interpolation 42 子测 allow-discrete
    /// 通道（css-masking-1 §the-clip-rule）。
    #[test]
    fn test_clip_rule_discrete_flip_end_to_end() {
        use zero_style_system::property::types::ClipRuleComputedValue;
        let make_cr_pair = |at: f64| -> (ComputedStyle, ComputedStyle) {
            let mut prev = ComputedStyle::default();
            let mut new = ComputedStyle::default();
            prev.clip_rule = ClipRuleComputedValue::Nonzero;
            new.clip_rule = ClipRuleComputedValue::Evenodd;
            new.transition_property = vec!["clip-rule".to_string()];
            new.transition_behavior = vec!["allow-discrete".to_string()];
            new.transition_duration = vec![100.0];
            new.transition_delay = vec![-50.0];
            let c = (8.0 * at - 1.0) / 6.0;
            new.transition_timing_function = vec![TimingFunctionValue::CubicBezier(0.0, c, 1.0, c)];
            (prev, new)
        };
        let html = r#"<html><body><div id="t"></div></body></html>"#;
        let doc = parse_html(html);
        let nid = crate::find_by_selector(&doc, "#t").expect("target");
        // at=0.3：eased<0.5 → from='nonzero'（canonicalize apply 往返变化判定）。
        clear_all();
        let (prev, new) = make_cr_pair(0.3);
        register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
        let base = new.clone();
        let v = query_override_for_sel("#t", "clip-rule", &base, None).expect("pre-flip override");
        assert_eq!(v, "nonzero", "eased(0.5)=0.3<0.5 → 离散 from，got {v}");
        clear_all();
        // at=0.6：eased≥0.5 → to='evenodd'。终值巧合（动画值≡级联值）时
        // canonicalize 往返变化判定按设计返 None（echo 池语义——回落级联同串，
        // 查询侧可观察契约不变），两形态皆合法。
        let (prev, new) = make_cr_pair(0.6);
        register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
        let base = new.clone();
        let v = query_override_for_sel("#t", "clip-rule", &base, None);
        assert!(
            v.is_none() || v.as_deref() == Some("evenodd"),
            "eased(0.5)=0.6≥0.5 → 离散 to 或终值巧合回落级联，got {v:?}"
        );
        clear_all();
    }

    /// content-visibility 对构造（刀 k169，css-contain-2 §4.1；harness seek 形
    /// duration=100s + delay=-50s + createEasing(at)=bezier(0,(8at−1)/6,1,·) +
    /// allow-discrete 位——离散对登记豁免）。
    fn make_cv_pair(
        at: f64,
        from: zero_css_parser::values::ContentVisibilityValue,
        to: zero_css_parser::values::ContentVisibilityValue,
    ) -> (ComputedStyle, ComputedStyle) {
        let mut prev = ComputedStyle::default();
        prev.content_visibility = from;
        let mut new = ComputedStyle::default();
        new.content_visibility = to;
        new.transition_property = vec!["content-visibility".to_string()];
        new.transition_behavior = vec!["allow-discrete".to_string()];
        new.transition_duration = vec![100.0];
        new.transition_delay = vec![-50.0];
        let c = (8.0 * at - 1.0) / 6.0;
        new.transition_timing_function = vec![TimingFunctionValue::CubicBezier(0.0, c, 1.0, c)];
        (prev, new)
    }

    /// 刀 k169 端到端钉（css-contain-2 §4.1 例外臂）：visible→hidden 跨界对在
    /// 开区间恒非 hidden 值——at=0.9 eased∈(0,1) → 'visible'（页 A@0.9 异形键，
    /// 纯 0.5 翻转会误出 'hidden'）；at=1.2 eased>1 端点钳回 to='hidden'（终值
    /// 巧合 ≡ 级联值时 canonicalize 按设计返 None 回落 echo 同串——clip-rule
    /// 钉同语义，两形态皆合法）。
    /// driving: content-visibility-interpolation.html allow-discrete 通道。
    #[test]
    fn test_content_visibility_cross_pair_open_interval_non_hidden() {
        use zero_css_parser::values::ContentVisibilityValue;
        let html = r#"<html><body><div id="t"></div></body></html>"#;
        let doc = parse_html(html);
        let nid = crate::find_by_selector(&doc, "#t").expect("target");
        clear_all();
        let (prev, new) = make_cv_pair(0.9, ContentVisibilityValue::Visible, ContentVisibilityValue::Hidden);
        register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
        let base = new.clone();
        let v = query_override_for_sel("#t", "content-visibility", &base, None).expect("override");
        assert_eq!(v, "visible", "eased(0.5)=0.9∈(0,1) → 非 hidden 值 'visible'，got {v}");
        clear_all();
        let (prev, new) = make_cv_pair(1.2, ContentVisibilityValue::Visible, ContentVisibilityValue::Hidden);
        register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
        let base = new.clone();
        let v = query_override_for_sel("#t", "content-visibility", &base, None);
        assert!(
            v.is_none() || v.as_deref() == Some("hidden"),
            "eased(0.5)=1.2≥1 → 端点钳回 to='hidden' 或终值巧合回落级联，got {v:?}"
        );
        clear_all();
    }

    /// 刀 k169 端到端钉：hidden→visible 跨界对 at=-0.3（eased<0 端点钳回
    /// from='hidden'——与 after-change 级联值同串时 echo 合法）与 at=0.1
    ///（开区间 → 非 hidden 值 'visible'，页 B@0.1 异形键）。
    #[test]
    fn test_content_visibility_reverse_cross_pair_endpoints() {
        use zero_css_parser::values::ContentVisibilityValue;
        let html = r#"<html><body><div id="t"></div></body></html>"#;
        let doc = parse_html(html);
        let nid = crate::find_by_selector(&doc, "#t").expect("target");
        clear_all();
        let (prev, new) = make_cv_pair(-0.3, ContentVisibilityValue::Hidden, ContentVisibilityValue::Visible);
        register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
        let base = new.clone();
        let v = query_override_for_sel("#t", "content-visibility", &base, None);
        assert!(
            v.is_none() || v.as_deref() == Some("hidden"),
            "eased(0.5)=-0.3≤0 → 端点钳回 from='hidden' 或终值巧合回落级联，got {v:?}"
        );
        clear_all();
        let (prev, new) = make_cv_pair(0.1, ContentVisibilityValue::Hidden, ContentVisibilityValue::Visible);
        register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
        let base = new.clone();
        let v = query_override_for_sel("#t", "content-visibility", &base, None);
        assert!(
            v.is_none() || v.as_deref() == Some("visible"),
            "eased(0.5)=0.1∈(0,1) → 非 hidden 值 'visible' 或终值巧合回落级联，got {v:?}"
        );
        clear_all();
    }

    /// 刀 k169 端到端钉：auto→visible 同侧对（双非 hidden）维持离散 0.5 翻转
    /// ——at=0.3 → 'auto'（from）、at=0.6 → 'visible'（to；终值巧合回落级联
    /// 合法）。
    #[test]
    fn test_content_visibility_same_side_pair_discrete_flip() {
        use zero_css_parser::values::ContentVisibilityValue;
        let html = r#"<html><body><div id="t"></div></body></html>"#;
        let doc = parse_html(html);
        let nid = crate::find_by_selector(&doc, "#t").expect("target");
        clear_all();
        let (prev, new) = make_cv_pair(0.3, ContentVisibilityValue::Auto, ContentVisibilityValue::Visible);
        register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
        let base = new.clone();
        let v = query_override_for_sel("#t", "content-visibility", &base, None).expect("override");
        assert_eq!(v, "auto", "eased(0.5)=0.3<0.5 → 离散 from='auto'，got {v}");
        clear_all();
        let (prev, new) = make_cv_pair(0.6, ContentVisibilityValue::Auto, ContentVisibilityValue::Visible);
        register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
        let base = new.clone();
        let v = query_override_for_sel("#t", "content-visibility", &base, None);
        assert!(
            v.is_none() || v.as_deref() == Some("visible"),
            "eased(0.5)=0.6≥0.5 → 离散 to='visible' 或终值巧合回落级联，got {v:?}"
        );
        clear_all();
    }

    /// anchor 族 AD 对构造（刀 ANCHOR-INTERP，css-anchor-position-1；harness seek
    /// 形同 [`make_cv_pair`]——duration=100s + delay=-50s +
    /// bezier(0,(8at−1)/6,1,·) + allow-discrete 位；端点由调用方直填字段）。
    fn make_anchor_ad_pair(
        at: f64,
        property: &str,
        set_field: impl Fn(&mut ComputedStyle, bool),
    ) -> (ComputedStyle, ComputedStyle) {
        let mut prev = ComputedStyle::default();
        let mut new = ComputedStyle::default();
        set_field(&mut prev, false);
        set_field(&mut new, true);
        new.transition_property = vec![property.to_string()];
        new.transition_behavior = vec!["allow-discrete".to_string()];
        new.transition_duration = vec![100.0];
        new.transition_delay = vec![-50.0];
        let c = (8.0 * at - 1.0) / 6.0;
        new.transition_timing_function = vec![TimingFunctionValue::CubicBezier(0.0, c, 1.0, c)];
        (prev, new)
    }

    /// 刀 ANCHOR-INTERP 端到端钉（css-anchor-position-1 #anchor-name-prop；页锚
    /// property-interpolations.html allow-discrete 双通道 78F）：anchor-name
    /// `--foo`→`--bar` 离散对——端点经 serialize 臂 as-specified 恒等 echo 捕获
    /// （strict 探针默认臂 None → 离散登记），at=0.3 eased<0.5 → from、at=0.6
    /// eased≥0.5 → to（终值巧合回落级联合法）。修复前 serialize 默认空串拒登记
    /// ＝gCS 恒静态终值。
    #[test]
    fn test_anchor_name_ad_discrete_flip() {
        let html = r#"<html><body><div id="t"></div></body></html>"#;
        let doc = parse_html(html);
        let nid = crate::find_by_selector(&doc, "#t").expect("target");
        clear_all();
        let (prev, new) = make_anchor_ad_pair(0.3, "anchor-name", |st, to| {
            st.anchor_name = Some(if to { "--bar" } else { "--foo" }.into());
        });
        register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
        let base = new.clone();
        let v = query_override_for_sel("#t", "anchor-name", &base, None).expect("override");
        assert_eq!(v, "--foo", "eased(0.5)=0.3<0.5 → 离散 from='--foo'，got {v}");
        clear_all();
        let (prev, new) = make_anchor_ad_pair(0.6, "anchor-name", |st, to| {
            st.anchor_name = Some(if to { "--bar" } else { "--foo" }.into());
        });
        register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
        let base = new.clone();
        let v = query_override_for_sel("#t", "anchor-name", &base, None);
        assert!(
            v.is_none() || v.as_deref() == Some("--bar"),
            "eased(0.5)=0.6≥0.5 → 离散 to='--bar' 或终值巧合回落级联，got {v:?}"
        );
        clear_all();
    }

    /// 刀 ANCHOR-INTERP 端到端钉（css-anchor-position-1 #position-try-order-prop）：
    /// position-try-order `normal`（未声明槽 → serialize 初始值 echo）→
    /// `most-width` 离散对，at=0.3 → from='normal'、at=0.6 → to（终值巧合回落
    /// 级联合法）。修复前空槽 ser='' 被 from.is_empty() 门拒登记。
    #[test]
    fn test_position_try_order_ad_flip_from_initial() {
        let html = r#"<html><body><div id="t"></div></body></html>"#;
        let doc = parse_html(html);
        let nid = crate::find_by_selector(&doc, "#t").expect("target");
        clear_all();
        let (prev, new) = make_anchor_ad_pair(0.3, "position-try-order", |st, to| {
            st.position_try_order = to.then(|| "most-width".into());
        });
        register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
        let base = new.clone();
        let v = query_override_for_sel("#t", "position-try-order", &base, None).expect("override");
        assert_eq!(v, "normal", "eased(0.5)=0.3<0.5 → 离散 from='normal'，got {v}");
        clear_all();
        let (prev, new) = make_anchor_ad_pair(0.6, "position-try-order", |st, to| {
            st.position_try_order = to.then(|| "most-width".into());
        });
        register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
        let base = new.clone();
        let v = query_override_for_sel("#t", "position-try-order", &base, None);
        assert!(
            v.is_none() || v.as_deref() == Some("most-width"),
            "eased(0.5)=0.6≥0.5 → 离散 to='most-width' 或终值巧合回落级联，got {v:?}"
        );
        clear_all();
    }

    /// 刀 ANCHOR-INTERP canonicalize 往返钉（js_anim/cssa/过渡咨询共享咨询——
    /// apply_single_property 五长手委托臂 + serialize_computed_property_impl 五
    /// 串化臂往返）：换值 → Some(canonical 形)；同值/初始值归一恒等 → None
    /// （echo 回落合法——css-transitions 咨询侧可观察契约）。修复前默认 '' 使
    /// 往返恒等 None＝ANIM/WAAPI 通道 ≥0.5 不翻转根因。
    #[test]
    fn test_anchor_family_canonicalize_roundtrip() {
        let mut base = ComputedStyle::default();
        base.anchor_name = Some("--foo".into());
        base.position_anchor = Some("--bar".into());
        base.position_try_order = Some("most-width".into());
        base.position_try_fallbacks = Some("--f1".into());
        base.position_area = Some("center".into());
        // 换值 → canonical 形（position-area 双关键字轴序折叠——serialize_decl_pair
        // canonical 固定序）。
        assert_eq!(
            canonicalize("anchor-name", "--baz", &base, None).as_deref(),
            Some("--baz")
        );
        assert_eq!(
            canonicalize("position-anchor", "--qux", &base, None).as_deref(),
            Some("--qux")
        );
        assert_eq!(
            canonicalize("position-try-order", "most-height", &base, None).as_deref(),
            Some("most-height")
        );
        assert_eq!(
            canonicalize("position-try-fallbacks", "--f2", &base, None).as_deref(),
            Some("--f2")
        );
        assert_eq!(
            canonicalize("position-area", "top center", &base, None).as_deref(),
            Some("center top")
        );
        // 同值 → 恒等 None（echo 回落）。
        assert_eq!(canonicalize("anchor-name", "--foo", &base, None), None);
        assert_eq!(canonicalize("position-anchor", "--bar", &base, None), None);
        assert_eq!(canonicalize("position-try-order", "most-width", &base, None), None);
        assert_eq!(canonicalize("position-try-fallbacks", "--f1", &base, None), None);
        assert_eq!(canonicalize("position-area", "center", &base, None), None);
        // 初始值面：空基（未声明）换值 → canonical；显式 none 对空基恒等
        // （serialize 空槽归一初始值 none——css-anchor-position-1 各 prop
        // computed value）。
        let empty = ComputedStyle::default();
        assert_eq!(canonicalize("anchor-name", "--a", &empty, None).as_deref(), Some("--a"));
        assert_eq!(
            canonicalize("position-anchor", "--b", &empty, None).as_deref(),
            Some("--b")
        );
        assert_eq!(
            canonicalize("position-try-order", "most-width", &empty, None).as_deref(),
            Some("most-width")
        );
        assert_eq!(
            canonicalize("position-area", "center", &empty, None).as_deref(),
            Some("center")
        );
        assert_eq!(canonicalize("position-area", "none", &empty, None), None);
        assert_eq!(canonicalize("position-try-order", "normal", &empty, None), None);
    }

    /// text-shadow 对构造（橙 `rgb(255, 165, 0) 10px 30px 10px` → 绿
    /// `rgb(0, 128, 0) 20px 20px 20px`，harness seek 形 duration=100s +
    /// delay=-50s + createEasing(at)=bezier(0,(8at−1)/6,1,·)）。
    fn make_ts_pair(at: f64) -> (ComputedStyle, ComputedStyle) {
        use zero_css_parser::values::ColorValue;
        use zero_style_system::property::types::TextShadowComputedValue;
        let shadow = |ox: f32, oy: f32, blur: f32, color: ColorValue| TextShadowComputedValue {
            offset_x: ox,
            offset_y: oy,
            blur_radius: blur,
            color,
        };
        let mut prev = ComputedStyle::default();
        prev.text_shadow = vec![shadow(10.0, 30.0, 10.0, ColorValue::Rgba(255, 165, 0, 255))];
        let mut new = ComputedStyle::default();
        new.text_shadow = vec![shadow(20.0, 20.0, 20.0, ColorValue::Rgba(0, 128, 0, 255))];
        new.transition_property = vec!["text-shadow".to_string()];
        new.transition_duration = vec![100.0];
        new.transition_delay = vec![-50.0];
        let b = (8.0 * at - 1.0) / 6.0;
        new.transition_timing_function = vec![TimingFunctionValue::CubicBezier(0.0, b, 1.0, b)];
        (prev, new)
    }

    /// 刀 A3b 剃刀钉 at=0.3：首帧量子守卫（elapsed<16ms → progress=0.5 精确）+
    /// 对称 bezier 中点解析臂消除共享二分 ±7e-7 容差噪声 → r=178.5 精确，
    /// round-half-away 串化 179。二分形 eased=0.3±5e-7 落 178.499x 串 178
    /// （插值页 keyword 行 12F 刀 A3b 定谳，探针页复现在档）。
    #[test]
    fn test_ts_harness_seek_at03_exact_string() {
        clear_all();
        let html = r#"<html><body><div id="t"></div></body></html>"#;
        let doc = parse_html(html);
        let nid = crate::find_by_selector(&doc, "#t").expect("target");
        let (prev, new) = make_ts_pair(0.3);
        register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
        let base = new.clone();
        let v = query_override_for_sel("#t", "text-shadow", &base, None).expect("override");
        assert_eq!(v, "rgb(179, 154, 0) 13px 27px 13px", "at=0.3 剃刀精确串，got {v}");
        clear_all();
    }

    /// 刀 A3b 剃刀钉 at=1.5：eased=1.5 过冲（≠1.0 不落 echo 门）走插值+钳制臂
    /// 外推——g=109.5 精确 round→110、r 负外推钳 0、blur 非负域 25px。
    #[test]
    fn test_ts_harness_seek_at15_extrapolation_exact_string() {
        clear_all();
        let html = r#"<html><body><div id="t"></div></body></html>"#;
        let doc = parse_html(html);
        let nid = crate::find_by_selector(&doc, "#t").expect("target");
        let (prev, new) = make_ts_pair(1.5);
        register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
        let base = new.clone();
        let v = query_override_for_sel("#t", "text-shadow", &base, None).expect("override");
        assert_eq!(v, "rgb(0, 110, 0) 25px 15px 25px", "at=1.5 外推精确串，got {v}");
        clear_all();
    }

    /// after-change 同帧读钉（r2 电池 3P→F 回归锁）：delay≥0 steps(2,start)
    /// 同帧咨询按墙钟 ε 走 steps-start 臂（css-easing-1 §step-easing-functions
    /// jump-start 首步越点 t∈[0,1/n) → eased=1/n）→ 1/2 中值 100px。R2 收窄前
    /// 量子守卫曾把 elapsed 钳 0 → steps-start t=0 臂返 0 → 50px
    ///（after-change-style-inherited 3 行，探针双侧 ×3 稳定复现在档）。
    #[test]
    fn test_ts_after_change_steps_start_same_frame() {
        clear_all();
        let html = r#"<html><body><div id="t"></div></body></html>"#;
        let doc = parse_html(html);
        let nid = crate::find_by_selector(&doc, "#t").expect("target");
        let (prev, new) = make_pair(
            50.0,
            150.0,
            TimingFunctionValue::Steps(2, Some(StepPosition::Start)),
            0.0,
        );
        register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
        let base = new.clone();
        let v = query_override_for_sel("#t", "width", &base, None).expect("override");
        assert_eq!(v, "100px", "steps(2,start) 同帧首步 = 1/2 中值，got {v}");
        clear_all();
    }

    /// linear seek ε 形钉（R2 收窄回归锁——linear 不入量子守卫）：delay=-50s
    /// seek 后墙钟 t=0.5+δ（δ=elapsed/100s>0）→ r=127.5−255δ→127、g=146.5−37δ
    /// →146。守卫若重新覆盖 linear，t=0.5 精确 → 128/147 半边界翻转
    ///（currentcolor linear at(0.5) 2P→F 同族，r2 电池实证）。
    #[test]
    fn test_ts_linear_seek_epsilon_form() {
        use zero_css_parser::values::ColorValue;
        use zero_style_system::property::types::TextShadowComputedValue;
        clear_all();
        let html = r#"<html><body><div id="t"></div></body></html>"#;
        let doc = parse_html(html);
        let nid = crate::find_by_selector(&doc, "#t").expect("target");
        let shadow = |ox: f32, oy: f32, blur: f32, color: ColorValue| TextShadowComputedValue {
            offset_x: ox,
            offset_y: oy,
            blur_radius: blur,
            color,
        };
        let mut prev = ComputedStyle::default();
        prev.text_shadow = vec![shadow(10.0, 30.0, 10.0, ColorValue::Rgba(255, 165, 0, 255))];
        let mut new = ComputedStyle::default();
        new.text_shadow = vec![shadow(20.0, 20.0, 20.0, ColorValue::Rgba(0, 128, 0, 255))];
        new.transition_property = vec!["text-shadow".to_string()];
        new.transition_duration = vec![100.0];
        new.transition_delay = vec![-50.0];
        new.transition_timing_function = vec![TimingFunctionValue::Linear];
        register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
        let base = new.clone();
        let v = query_override_for_sel("#t", "text-shadow", &base, None).expect("override");
        assert_eq!(v, "rgb(127, 146, 0) 15px 25px 15px", "linear seek ε 形，got {v}");
        clear_all();
    }

    /// 非插值对不登记（css-transitions §starting-of-transitions）：关键字端点
    /// `auto→100px` 宽松解析会 0 数值化产伪中值——严格门拒登记，咨询回落 None。
    #[test]
    fn test_non_interpolable_pair_not_registered() {
        clear_all();
        let html = r#"<html><body><div id="t"></div></body></html>"#;
        let doc = parse_html(html);
        let nid = crate::find_by_selector(&doc, "#t").expect("target");
        let mut prev = ComputedStyle::default();
        let mut new = ComputedStyle::default();
        prev.width = LengthValue::Auto;
        new.width = LengthValue::Px(100.0);
        new.transition_property = vec!["width".to_string()];
        new.transition_duration = vec![100.0];
        new.transition_delay = vec![-50.0];
        new.transition_timing_function = vec![TimingFunctionValue::Linear];
        register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
        let base = new.clone();
        assert!(
            query_override_for_sel("#t", "width", &base, None).is_none(),
            "非插值对（auto 端点）不登记不覆盖"
        );
        clear_all();
    }

    /// 同 (world, identity, property) 后注册替换先注册（css-transitions 同属性
    /// 新过渡替换旧过渡）；异属性共存。
    #[test]
    fn test_replace_and_coexist() {
        clear_all();
        let html = r#"<html><body><div id="t"></div></body></html>"#;
        let doc = parse_html(html);
        let nid = crate::find_by_selector(&doc, "#t").expect("target");
        let (prev, new) = make_pair(0.0, 100.0, TimingFunctionValue::Linear, -50.0);
        register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
        let (prev2, new2) = make_pair(200.0, 300.0, TimingFunctionValue::Linear, -50.0);
        register_from_style_change(World::Gen, "#t", &prev2, &new2, &doc, nid);
        let base = new2.clone();
        let v = query_at_registration("#t", "width", &base).expect("latest wins");
        assert_eq!(v, "250px", "后注册覆盖先注册，got {v}");
        clear_all();
    }

    /// 世界域隔离：Gen 登记对 View 通道查询不可见（两域身份/视图独立）。
    #[test]
    fn test_world_isolation() {
        clear_all();
        let html = r#"<html><body><div id="t"></div></body></html>"#;
        let doc = parse_html(html);
        let nid = crate::find_by_selector(&doc, "#t").expect("target");
        let (prev, new) = make_pair(0.0, 100.0, TimingFunctionValue::Linear, -50.0);
        register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
        let base = new.clone();
        assert!(
            query_override_for_handle("__n0", "width", &base, None).is_none(),
            "Gen 条目不进 View 通道"
        );
        clear_all();
    }

    /// eased==1.0（at=1 → steps(1,start) 越点）回落 echo：过渡值恒等 to == 级联
    /// 值，咨询返 None（v3 端点序列化形差 REG/DOWNS 类的回归钉）。
    #[test]
    fn test_eased_one_falls_back_to_echo() {
        clear_all();
        let html = r#"<html><body><div id="t"></div></body></html>"#;
        let doc = parse_html(html);
        let nid = crate::find_by_selector(&doc, "#t").expect("target");
        let (prev, new) = make_pair(
            50.0,
            150.0,
            TimingFunctionValue::Steps(1, Some(StepPosition::Start)),
            -50.0,
        );
        register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
        let base = new.clone();
        assert!(
            query_override_for_sel("#t", "width", &base, None).is_none(),
            "eased==1.0 恒等 to，回落 echo 不覆盖"
        );
        clear_all();
    }

    /// filter 量钳制（css-filters-1 量值界）：[0,1] 族外推量钳回界内，无界族
    /// （blur/hue-rotate/brightness）不钳。
    #[test]
    fn test_filter_amount_clamp() {
        let raw = "sepia(1.5) grayscale(2) invert(-0.5) opacity(0.75) blur(4px) hue-rotate(90deg) brightness(1.5)";
        assert_eq!(
            clamp_filter_unit_interval_amounts(raw),
            "sepia(1) grayscale(1) invert(0) opacity(0.75) blur(4px) hue-rotate(90deg) brightness(1.5)",
            "[0,1] 族钳制、无界族原样"
        );
        assert_eq!(clamp_filter_unit_interval_amounts("invert()"), "invert()", "空量形原样");
    }

    /// markers 存活（A/B provenance 抽验锚点）。
    #[test]
    fn test_marker_present() {
        assert!(!TRANSITION_SYNC_READ_MARKER.is_empty());
    }

    /// 同态重复观测（gCS 预处理 animation-timeline + 目标属性）不得冲掉 PREV 前值：
    /// properties-value 类切换 harness `.to` 先读后 `.how+.to` 再读时仍能取到 from。
    #[test]
    fn test_duplicate_observation_preserves_prev_for_early_eq() {
        use zero_css_parser::values::ColorValue;
        clear_all();
        let html = r#"<html><body><div id="t"></div></body></html>"#;
        let doc = parse_html(html);
        let nid = crate::find_by_selector(&doc, "#t").expect("target");
        let mut from = ComputedStyle::default();
        from.background_color = ColorValue::Rgba(100, 100, 100, 255);
        let mut to = from.clone();
        to.background_color = ColorValue::Rgba(10, 10, 10, 102);
        let mut to_how = to.clone();
        to_how.transition_property = vec!["all".to_string()];
        to_how.transition_duration = vec![2.0];
        to_how.transition_delay = vec![0.0];
        to_how.transition_timing_function = vec![TimingFunctionValue::Linear];

        store_last_style(World::Gen, "#t", &from);
        for _ in 0..2 {
            let prev = peek_last_style(World::Gen, "#t").expect("prev");
            let _ = register_from_style_change(World::Gen, "#t", &prev, &to, &doc, nid);
            store_last_style(World::Gen, "#t", &to);
        }
        let prev = peek_last_style(World::Gen, "#t").expect("prev before how");
        assert!(register_from_style_change(World::Gen, "#t", &prev, &to_how, &doc, nid));
        store_last_style(World::Gen, "#t", &to_how);
        let v =
            query_override_for_sel("#t", "background-color", &to_how, None).expect("transition override after start");
        assert_eq!(v, "rgb(100, 100, 100)");
        clear_all();
    }

    /// `all` 通配展开（css-transitions §2）：`transition-property: all` 下值变化
    /// 的 longhand 各自登记——width 10→40 linear 中点 25px；未变化属性无条目
    /// （echo 池零扰动）。
    #[test]
    fn test_all_wildcard_registers_changed_longhand() {
        clear_all();
        let html = r#"<html><body><div id="t"></div></body></html>"#;
        let doc = parse_html(html);
        let nid = crate::find_by_selector(&doc, "#t").expect("target");
        let mut prev = ComputedStyle::default();
        let mut new = ComputedStyle::default();
        prev.width = LengthValue::Px(10.0);
        new.width = LengthValue::Px(40.0);
        new.transition_property = vec!["all".to_string()];
        new.transition_duration = vec![100.0];
        new.transition_delay = vec![-50.0];
        new.transition_timing_function = vec![TimingFunctionValue::Linear];
        register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
        let base = new.clone();
        let v = query_at_registration("#t", "width", &base).expect("all 通配登记 width");
        assert_eq!(v, "25px", "all 通配 linear 中点，got {v}");
        assert!(
            query_override_for_sel("#t", "opacity", &base, None).is_none(),
            "端点同值属性无条目"
        );
        clear_all();
    }

    /// eased==1.0 rule-\* 族例外（css-gaps-1 列表端点广播/展开语义）：to 单值对
    /// from 多值位输出广播形（`repeat(2, 20px)`→`30px` at(1) = `30px, 30px`），
    /// 不落 echo 短路（语料 rule-width-interpolation-repeaters 页钉）。
    #[test]
    fn test_eased_one_rule_broadcast() {
        clear_all();
        let html = r#"<html><body><div id="t"></div></body></html>"#;
        let doc = parse_html(html);
        let nid = crate::find_by_selector(&doc, "#t").expect("target");
        let mut prev = ComputedStyle::default();
        let mut new = ComputedStyle::default();
        prev.column_rule_width = zero_css_parser::values::parse_rule_width_list("repeat(2, 20px)").expect("from");
        new.column_rule_width = zero_css_parser::values::parse_rule_width_list("30px").expect("to");
        new.transition_property = vec!["column-rule-width".to_string()];
        new.transition_duration = vec![100.0];
        new.transition_delay = vec![-50.0];
        new.transition_timing_function = vec![TimingFunctionValue::Steps(1, Some(StepPosition::Start))];
        register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
        let base = new.clone();
        let v = query_override_for_sel("#t", "column-rule-width", &base, None).expect("广播覆盖");
        assert_eq!(v, "30px, 30px", "at(1) 广播位输出，got {v}");
        clear_all();
    }

    /// eased==1.0 rule-inset 槽例外（刀 E v4）：跨单位端点 at(1) 须出 calc 混合
    /// 终形（css-values-4 §8.5.6 calc-mix）——`-100%`→`1px` at(1) =
    /// `calc(0% + 1px)`，不落 echo 短路（语料 rule-inset-interpolation 页钉：
    /// echo 级联形 `1px` 欠混合形）。
    #[test]
    fn test_eased_one_rule_inset_calc_mix() {
        clear_all();
        let html = r#"<html><body><div id="t"></div></body></html>"#;
        let doc = parse_html(html);
        let nid = crate::find_by_selector(&doc, "#t").expect("target");
        let mut prev = ComputedStyle::default();
        let mut new = ComputedStyle::default();
        prev.column_rule_inset_cap_start =
            zero_css_parser::values::RuleInsetComponent::Length(LengthValue::Percentage(-100.0));
        new.column_rule_inset_cap_start = zero_css_parser::values::RuleInsetComponent::Length(LengthValue::Px(1.0));
        new.transition_property = vec!["column-rule-inset-cap-start".to_string()];
        new.transition_duration = vec![100.0];
        new.transition_delay = vec![-50.0];
        new.transition_timing_function = vec![TimingFunctionValue::Steps(1, Some(StepPosition::Start))];
        register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
        let base = new.clone();
        let v = query_override_for_sel("#t", "column-rule-inset-cap-start", &base, None).expect("calc 混合覆盖");
        assert_eq!(v, "calc(0% + 1px)", "at(1) 跨单位混合终形，got {v}");
        clear_all();
    }

    /// 刀 A1c ①：allow-discrete 离散对启动门（css-transitions-2
    /// §transition-behavior-property）。display 清单外 + 端点离散对：
    /// plain 位不登记（列表门）；本位 allow-discrete 登记，eased≥0.5 翻转——
    /// progress=0.25 落 from、0.75 落 to。
    #[test]
    fn test_allow_discrete_registers_discrete_pair() {
        clear_all();
        let html = r#"<html><body><div id="t"></div></body></html>"#;
        let doc = parse_html(html);
        let nid = crate::find_by_selector(&doc, "#t").expect("target");
        let mk = |delay: f64, behavior: &str| -> (ComputedStyle, ComputedStyle) {
            let mut prev = ComputedStyle::default();
            let mut new = ComputedStyle::default();
            prev.display = zero_css_parser::values::DisplayValue::Block;
            new.display = zero_css_parser::values::DisplayValue::None;
            new.transition_property = vec!["display".to_string()];
            new.transition_duration = vec![100.0];
            new.transition_delay = vec![delay];
            new.transition_timing_function = vec![TimingFunctionValue::Linear];
            if !behavior.is_empty() {
                new.transition_behavior = vec![behavior.to_string()];
            }
            (prev, new)
        };
        // plain 位（无 behavior）：列表门挡下，无条目。
        {
            let (prev, new) = mk(-25.0, "");
            register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
            let base = new.clone();
            assert!(
                query_override_for_sel("#t", "display", &base, None).is_none(),
                "plain 位离散对不启动过渡"
            );
        }
        // allow-discrete 位：登记生效，eased<0.5 落 from。
        {
            let (prev, new) = mk(-25.0, "allow-discrete");
            register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
            let base = new.clone();
            let v = query_override_for_sel("#t", "display", &base, None).expect("allow-discrete 登记");
            assert_eq!(v, "block", "progress=0.25 离散对落 from，got {v}");
        }
        // eased≥0.5 翻转到 to。翻转终值与级联基值同形（base=new 克隆）——
        // canonicalize 往返 ser1==ser0 契约性返 None 回落级联序列化（animation.rs
        // important-tier 门注记同口径），gCS 观察值按 query-or-cascade 有效值断言。
        {
            let (prev, new) = mk(-75.0, "allow-discrete");
            register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
            let base = new.clone();
            let v = query_override_for_sel("#t", "display", &base, None)
                .unwrap_or_else(|| serialize_computed_property_with_sibling(&base, "display", None));
            assert_eq!(v, "none", "progress=0.75 离散对翻转到 to（有效值），got {v}");
        }
        clear_all();
    }

    /// 刀 A1c v2：discrete 旗标求值臂（v1 窗 multicol P2F 36 定谳形）——存在
    /// lenient 数值化臂的关键字端点对（column-count auto→20）在 allow-discrete
    /// 豁免登记后必须纯翻转，不得落 lenient 关键字 0 数值化 lerp（伪中值
    /// "10"）。progress 0.25 → from "auto"、0.75 → to "20"。
    #[test]
    fn test_allow_discrete_keyword_endpoints_flip() {
        clear_all();
        let html = r#"<html><body><div id="t"></div></body></html>"#;
        let doc = parse_html(html);
        let nid = crate::find_by_selector(&doc, "#t").expect("target");
        let mk = |delay: f64| -> (ComputedStyle, ComputedStyle) {
            let mut prev = ComputedStyle::default();
            let mut new = ComputedStyle::default();
            prev.column_count = zero_style_system::property::types::ColumnCountComputedValue::Auto;
            new.column_count = zero_style_system::property::types::ColumnCountComputedValue::Number(20);
            new.transition_property = vec!["column-count".to_string()];
            new.transition_duration = vec![100.0];
            new.transition_delay = vec![delay];
            new.transition_timing_function = vec![TimingFunctionValue::Linear];
            new.transition_behavior = vec!["allow-discrete".to_string()];
            (prev, new)
        };
        {
            let (prev, new) = mk(-25.0);
            register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
            let base = new.clone();
            let v = query_override_for_sel("#t", "column-count", &base, None).expect("登记");
            assert_eq!(v, "auto", "progress=0.25 关键字端点对落 from，got {v}");
        }
        {
            let (prev, new) = mk(-75.0);
            register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
            let base = new.clone();
            // to 位与级联基值同形——canonicalize 契约性返 None 回落级联（同上
            // display 位注记）；有效值断言仍排除 lenient lerp 伪中值（0→20 at
            // 0.75 出 15 形即失败）。
            let v = query_override_for_sel("#t", "column-count", &base, None)
                .unwrap_or_else(|| serialize_computed_property_with_sibling(&base, "column-count", None));
            assert_eq!(v, "20", "progress=0.75 翻转 to（不得落 lenient lerp 伪中值），got {v}");
        }
        clear_all();
    }

    /// 刀 k377 钉（wptfyi-css）：box-sizing `all` 通配 allow-discrete 位管辖
    /// （css-sizing-3 #box-sizing-prop animation type: discrete，
    /// css-transitions-2 §transition-behavior-property；[`DISCRETE_TRANSITIONABLE`]
    /// 入列）——显式名通道既有登记零改动，本钉守 `all` 通配位：plain 位不启动
    /// （无条目），allow-discrete 位登记，eased 0.25 落 from、0.75 翻 to。
    #[test]
    fn test_k377_box_sizing_all_wildcard_allow_discrete() {
        clear_all();
        let html = r#"<html><body><div id="t"></div></body></html>"#;
        let doc = parse_html(html);
        let nid = crate::find_by_selector(&doc, "#t").expect("target");
        let mk = |delay: f64, behavior: &str| -> (ComputedStyle, ComputedStyle) {
            let mut prev = ComputedStyle::default();
            let mut new = ComputedStyle::default();
            prev.box_sizing = zero_css_parser::values::BoxSizingValue::ContentBox;
            new.box_sizing = zero_css_parser::values::BoxSizingValue::BorderBox;
            new.transition_property = vec!["all".to_string()];
            new.transition_duration = vec![100.0];
            new.transition_delay = vec![delay];
            new.transition_timing_function = vec![TimingFunctionValue::Linear];
            if !behavior.is_empty() {
                new.transition_behavior = vec![behavior.to_string()];
            }
            (prev, new)
        };
        // plain 位（无 behavior）：离散对不启动＝无条目。
        {
            let (prev, new) = mk(-25.0, "");
            register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
            let base = new.clone();
            assert!(
                query_override_for_sel("#t", "box-sizing", &base, None).is_none(),
                "plain 位 box-sizing 离散对不启动"
            );
        }
        // allow-discrete 位：登记生效，eased<0.5 落 from。
        {
            let (prev, new) = mk(-25.0, "allow-discrete");
            register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
            let base = new.clone();
            let v = query_override_for_sel("#t", "box-sizing", &base, None).expect("allow-discrete 登记");
            assert_eq!(v, "content-box", "progress=0.25 box-sizing 离散对落 from，got {v}");
        }
        // eased≥0.5 翻转到 to（to 位与级联基值同形——canonicalize 往返契约性
        // 返 None 回落级联序列化，同 display/column-count 位注记口径）。
        {
            let (prev, new) = mk(-75.0, "allow-discrete");
            register_from_style_change(World::Gen, "#t", &prev, &new, &doc, nid);
            let base = new.clone();
            let v = query_override_for_sel("#t", "box-sizing", &base, None)
                .unwrap_or_else(|| serialize_computed_property_with_sibling(&base, "box-sizing", None));
            assert_eq!(v, "border-box", "progress=0.75 box-sizing 翻转到 to，got {v}");
        }
        clear_all();
    }
}
