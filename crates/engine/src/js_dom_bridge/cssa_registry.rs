//! CSS Animations 声明式 @keyframes 的 gCS 同步读咨询注册表（wptfyi-css 刀 E，
//! 2026-11-17）。
//!
//! **断点**：渲染管线 `AnimationClock` 的插值只进渲染层 styles 副本
//!（`apply_animation_overrides` 泵帧路径），且 gCS 桥层重建 computed 时独立级联。
//! corpus CSSA 测试（interpolation-testcommon.js `CSS Animations` 方法）在**同一
//! 脚本轮次**内追加 `@keyframes` 文本 + 写 `animation-name/duration/delay/-timing-
//! function` → gCS 断言读——泵帧不介入，声明式动画对 gCS 零效果（8 个 rule-inset
//! interpolation 槽 CSSA 通道 312F 全挂、got 恒类底层值的根因）。
//!
//! **解法**（transition_registry 十轮刀已证模式镜像）：gCS 两通道（selector/
//! handle）读点维护 **per-identity 动画状态**（thread_local `AnimationClock`）。
//! keyframes 经 [`super::computed_style_cache`] 代际重建喂入（`@keyframes` 文本在
//! stylesheet 解析产物内）；元素动画配置从 ComputedStyle `animation-*` 字段读取，
//! **首咨询锚 start**——k333 两级：管线已真实启动的动画（[`REAL_STARTS`] 注册
//! 表，`start_from_computed_style` 落点写入）按真实 start 锚（异步页
//! animationend 读点 elapsed≥duration → fill 终态）；查无回落咨询时刻 `now`
//!（harness `duration=100s, delay=-50s` 钉死 progress≈0.5；同步轮次内
//! start→read 间隔微秒级，eased(0.5)=at 精确）。tick 产出经
//! [`super::js_anim_registry::canonicalize`] 施于基样式 clone 过 gCS
//! 序列化器。渲染管线 `AnimationClock`/事件派发零触及（独立 thread_local 实例，
//! 导航换代清表——transition_registry 同约束）。
//!
//! **零干扰**：`animation-name` 空的元素 O(1) None；keyframes 未注册（动画名不在
//! 喂入面）None 回落级联序列化。CSSA 语料外的声明式动画（真站 @keyframes 渲染）
//! 走管线泵帧路径不变——本注册表只在 gCS 读点**叠加**咨询，返回 None 时行为与
//! 刀前逐位一致。
//!
//! spec：css-animations-1 §animations（active interval/delay 负值 seek）、
//! css-values-4 §8.5.6（离散插值）、css-easing-4（timing 求值）。
//! https://drafts.csswg.org/css-animations-1/

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Instant;

use zero_style_system::ComputedStyle;

use super::js_anim_registry::canonicalize;
use super::transition_registry::World;
use crate::animation::{AnimationClock, AnimationConfig, InterpolatedProperty};
use zero_css_parser::values::{AnimationCompositionValue, AnimationDirectionValue, AnimationFillModeValue};

/// 进程起点（单调墙钟锚——running 动画求值时基；corpus 同轮次 start→read elapsed≈0）。
static MONOTONIC_START: std::sync::LazyLock<Instant> = std::sync::LazyLock::new(Instant::now);

#[derive(Debug, Clone)]
struct CssaEntry {
    /// 当前动画名（style.animation_name 逐名对位；名变即换代重锚）。
    anim_name: String,
    /// 影响时序的样式签名（duration/delay/easing/iterations/direction/fill/composition）。
    /// 仅 animation-play-state 变化时签名不变，保留动画时钟进度以支持暂停/续播。
    style_sig: String,
    /// AnimationClock 内的动画键（per-entry 独立 clock_id，互不串扰）。
    clock_id: u64,
}

thread_local! {
    /// 声明式动画时钟（keyframes registry + active animations；喂入面唯一写者）。
    static CLOCK: RefCell<AnimationClock> = RefCell::new(AnimationClock::new());

    /// per-(world, identity) 当前动画条目列表（按 animation-name 列表索引对位）——
    /// 每个动画名独立锚定/推进；名单项缺位或同名换内容则对应槽重锚。
    static ENTRIES: RefCell<HashMap<(World, String), Vec<Option<CssaEntry>>>> =
        RefCell::new(HashMap::new());

    /// k333：管线真实 start 注册表（animation name → 记录瞬间本侧时间基秒
    /// [`MONOTONIC_START`] elapsed）。渲染管线 `start_from_computed_style`
    /// fresh start 成功落点写入（[`note_real_start`]，同名重启动覆盖——R347
    /// display:none 重启/换代重喂取最新 start）；首咨询锚定优先查表
    ///（[`real_start_of`]）、查无回落咨询时刻 `now`（同步 corpus 零漂移：
    /// CSSOM 注入动画管线不启动，setup→read 同轮与刀前恒等）。失效只在
    /// [`invalidate_real_starts_on_feed`]（同名 keyframes 内容换代）与
    /// [`clear_all`]（导航换代）——重建重喂同内容不清（testharness DOM 噪声
    /// 触发的代际重建不得抹掉异步页 load 时刻记录；管线已活跃同名跳过＝
    /// 记录抹掉后不可再生）。
    /// <https://drafts.csswg.org/css-animations-1/#animations>
    static REAL_STARTS: RefCell<HashMap<String, f64>> = RefCell::new(HashMap::new());

    /// k333：上次喂入的 per-name keyframes 内容指纹（DefaultHasher）。喂入时
    /// 逐名比对：内容变化的名字失效其真实 start 记录（sync harness 每 at 同名
    /// 重注入＝内容换代，at-1 的旧记录不得毒化 at-2 锚定——否则重锚 elapsed
    /// 巨大、-50s/100s 钉死的 progress 0.5 形全漂）；重建重喂同内容＝指纹恒等，
    /// 记录幸存。首见名不失效（保守——喂入序晚于管线 start 的页不丢记录）。
    static FEED_HASHES: RefCell<HashMap<String, u64>> = RefCell::new(HashMap::new());

    static NEXT_CLOCK_ID: std::cell::Cell<u64> = const { std::cell::Cell::new(1) };
}

/// 页面换代清表（`clear_generation_cache` 同点调用——导航/新 WebView 装新快照，
/// 旧页声明式动画不跨文档泄漏；与 js_anim/transition registry 同约束）。
pub fn clear_all() {
    CLOCK.with(|cell| *cell.borrow_mut() = AnimationClock::new());
    ENTRIES.with(|cell| cell.borrow_mut().clear());
    REAL_STARTS.with(|cell| cell.borrow_mut().clear());
    FEED_HASHES.with(|cell| cell.borrow_mut().clear());
}

/// 清除活跃动画锚定条目（保留 keyframes 注册表）——CSS animation-trigger 初始
/// 未触发暂停时重置引擎时钟进度，下一次 gCS 查询按 paused 样式以当前时刻重锚。
pub fn clear_entries() {
    ENTRIES.with(|cell| cell.borrow_mut().clear());
}

/// 刀 k38434：元素动画条目在场探测（shim DC-2 plain 抢答让位门，见
/// part01.js gCS proxy getPropertyValue 同名刀注）。两 world 同 identity 键
/// 任一在场即真。
/// CSSAnimation.currentTime setter 同步：按 (sel/handle, idx) 找到 CSSA 条目并
/// 将其动画时钟 seek 到局部毫秒（见 [`AnimationClock::seek_local_time`]）。
pub fn seek_current_time(sel: &str, handle: &str, idx: usize, local_ms: f64) -> bool {
    let local_s = local_ms / 1000.0;
    let try_one = |world: World, id: &str| -> bool {
        if id.is_empty() {
            return false;
        }
        let clock_id = ENTRIES.with(|entries| {
            entries
                .borrow()
                .get(&(world, id.to_string()))
                .and_then(|list| list.get(idx))
                .and_then(|e| e.as_ref())
                .map(|e| e.clock_id)
        });
        let Some(cid) = clock_id else { return false };
        CLOCK.with(|clock| clock.borrow_mut().seek_local_time(cid, local_s))
    };
    try_one(World::Gen, sel) || try_one(World::View, handle)
}

pub fn has_entry_for(identity: &str) -> bool {
    ENTRIES.with(|cell| {
        let entries = cell.borrow();
        let has = |w: World| {
            entries
                .get(&(w, identity.to_string()))
                .is_some_and(|v| v.iter().any(|e| e.is_some()))
        };
        has(World::Gen) || has(World::View)
    })
}

/// k333：喂入驱动的真实 start 失效——逐名内容指纹比对，内容换代的名字移除其
/// 记录（sync harness 每 at 同名重注入锚回 now；pump 级重建重喂同内容零动作，
/// 异步页 load 时刻记录幸存）。首见名不失效（喂入序晚于管线 start 的页不丢）。
fn invalidate_real_starts_on_feed(rules: &[zero_css_parser::ast::KeyframesRule]) -> Vec<String> {
    let mut changed: Vec<String> = Vec::new();
    FEED_HASHES.with(|cell| {
        let mut hashes = cell.borrow_mut();
        for kf in rules {
            let v = keyframes_content_hash(kf);
            let stale = matches!(hashes.get(&kf.name), Some(old) if *old != v);
            hashes.insert(kf.name.clone(), v);
            if stale {
                changed.push(kf.name.clone());
            }
        }
    });
    if !changed.is_empty() {
        REAL_STARTS.with(|cell| {
            let mut starts = cell.borrow_mut();
            for name in &changed {
                starts.remove(name);
            }
        });
    }
    changed
}

/// k333：keyframes 规则内容指纹——Debug 结构串 DefaultHasher（AST 类型含 f64
/// 未派生 Hash；稳定性仅限本进程内比对，喂入面同源即可，不跨进程）。
fn keyframes_content_hash(kf: &zero_css_parser::ast::KeyframesRule) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    format!("{:?}", kf).hash(&mut h);
    h.finish()
}

/// k333：渲染管线 fresh start 落点记录（animation.rs
/// `start_from_computed_style` 调用，`start_animation_with_underlying` 成功后）。
/// 记录值 = 本注册表时间基（[`MONOTONIC_START`] elapsed 秒）在**记录瞬间**的读数
/// ——管线 AnimationClock 自身时间基为 runner 泵传入值（UNIX epoch 秒），两基异源，
/// 故在本侧换算而非透传管线值。同名覆盖（重启/换代后重启动取最新 start）。
pub(crate) fn note_real_start(name: &str) {
    let t = MONOTONIC_START.elapsed().as_secs_f64();
    REAL_STARTS.with(|cell| {
        cell.borrow_mut().insert(name.to_string(), t);
    });
}

/// k333：真实 start 查询（首咨询锚定用；`note_real_start` 在案返回记录值）。
pub(crate) fn real_start_of(name: &str) -> Option<f64> {
    REAL_STARTS.with(|cell| cell.borrow().get(name).copied())
}

/// stylesheet 产物喂入（computed_style_cache 代际重建两分支调用——
/// `compute_document_styles_with_inline_overrides_css` 产出的 sheets 即当前代际
/// 权威 stylesheet 集）。`register_from_stylesheets` 按规则名 insert-or-replace，
/// 同名重喂幂等；默认 MediaContext（corpus 面无条件包裹 @keyframes，条件块支持
/// 由管线 R3881 面承担——FIXME(cssa-conditional)：gCS 咨询面 @media 内 keyframes
/// 未跟管线条件评估对齐）。
pub fn note_stylesheets(stylesheets: &[zero_css_parser::Stylesheet]) {
    let media_ctx = zero_css_parser::media_query::MediaContext::new(1280.0, 720.0);
    CLOCK.with(|cell| {
        cell.borrow_mut().register_from_stylesheets(stylesheets, &media_ctx);
    });
    // keyframes 内容换代失效条目：活跃 AnimationState 持 start 时克隆的旧帧表，
    // 同名换内容（harness 每 at 重注入 @keyframes）不换名——ENTRIES 不清则永远
    // 跑旧帧。清条目强制下次咨询重锚（新内容新 start；corpus 面重锚即本轮，
    // elapsed≈0 progress 恒 0.5 不漂移）。REAL_STARTS 不随 feed 全清（k333）：
    // testharness DOM 噪声触发的代际重建会抹掉 load 时刻记录且管线已活跃
    // 同名跳过＝记录不可再生→锚定回落 now＝异步负 delay 页锚定错位复发；
    // 改按名内容指纹失效（同内容重喂＝记录幸存，内容换代才失效该名）。
    // k333 性能门：仅 CLOCK 有注册 keyframes 才收集失效——flatten_conditional_rules
    // 整树克隆，零动画页每 feed 白付全量克隆（该页零 keyframes＝零失效需求，
    // 直通）。OPTIMIZATION：注记 work-avoidance 门，css-fonts/test_font_family_parsing
    // 60s 电池窗超时与克隆无关（b0 电池同页 RC=124 同形——页面 70-85s CPU 超
    // 窗本身，双侧 VOID 复跑取代，见 k333 收账）。
    let has_keyframes = CLOCK.with(|cell| !cell.borrow().registered_keyframe_names().is_empty());
    let keyframes: Vec<_> = if has_keyframes {
        crate::pipeline::flatten_conditional_rules(stylesheets, &media_ctx)
            .into_iter()
            .filter_map(|rule| match rule {
                zero_css_parser::ast::Rule::Keyframes(kf) => Some(kf),
                _ => None,
            })
            .collect()
    } else {
        Vec::new()
    };
    let changed = if keyframes.is_empty() {
        Vec::new()
    } else {
        invalidate_real_starts_on_feed(&keyframes)
    };
    ENTRIES.with(|cell| {
        let mut entries = cell.borrow_mut();
        if keyframes.is_empty() {
            entries.clear();
        } else {
            entries.retain(|_, list| {
                for slot in list.iter_mut() {
                    let keep = slot.as_ref().is_some_and(|e| {
                        keyframes.iter().any(|kf| kf.name == e.anim_name) && !changed.iter().any(|n| n == &e.anim_name)
                    });
                    if !keep {
                        *slot = None;
                    }
                }
                list.iter().any(|e| e.is_some())
            });
        }
    });
}

/// k157：shadow 作用域 `@keyframes` 喂入——声明值已由 style-system 注册站
/// 字面化（[compute_styles_for_doc 共汇点] 逐 scope 求值），此处只注册。
/// registry.insert 按名幂等（同内容重复喂零扰）；ENTRIES 清表换代重锚
/// 与 [`note_stylesheets`] 同语义。文档级表喂点（`note_stylesheets`）不
/// 含 shadow 表——shadow keyframes 唯本入口（断点1 gCS 面修复）。
pub fn note_keyframes_literalized(rules: &[zero_css_parser::ast::KeyframesRule]) {
    CLOCK.with(|cell| {
        let mut clock = cell.borrow_mut();
        for kf in rules {
            clock.register_keyframes(kf);
        }
    });
    ENTRIES.with(|cell| cell.borrow_mut().clear());
    // k333：REAL_STARTS 按名内容指纹失效（语义同 [`note_stylesheets`] 注释——
    // shadow 表喂入同样会因 DOM 噪声重建重放，全清抹掉不可再生的 load 记录）。
    let _changed = invalidate_real_starts_on_feed(rules);
}

/// selector 通道咨询（callbacks.rs gCS per-selector 命中/重算两路径）。
/// `parent`：父元素 computed（刀 K1——关键帧 'inherit' 端点解析源，
/// css-cascade-4 §inheritance；None 回落 initial 同式解析）。`sibling`：
/// 源元素兄弟序（k240——tick 端点/咨询串 tree-counting 预折 ctx；None
/// fail-closed 保原串）。
pub(crate) fn query_override_for_sel(
    sel: &str,
    prop: &str,
    style: &ComputedStyle,
    parent: Option<&ComputedStyle>,
    sibling: Option<(u64, u64)>,
) -> Option<String> {
    query_core(World::Gen, sel, prop, style, parent, sibling)
}

/// handle 通道咨询（computed_style_cache.rs 动态元素 gCS 路径）。
pub(crate) fn query_override_for_handle(
    handle: &str,
    prop: &str,
    style: &ComputedStyle,
    parent: Option<&ComputedStyle>,
    sibling: Option<(u64, u64)>,
) -> Option<String> {
    query_core(World::View, handle, prop, style, parent, sibling)
}

/// 咨询核：元素有 animation-name 时逐名保证动画已锚（首咨询 start、elapsed 自
/// 锚点推进），tick 产出匹配属性 → canonicalize（apply + gCS 串化往返，applier
/// 未覆盖/恒等 None 回落）。keyframes 未注册（`start_animation_with_underlying`
/// 返 false）→ 无条目无产出。
fn cyc_idx(len: usize, idx: usize) -> Option<usize> {
    if len == 0 { None } else { Some(idx % len) }
}

fn query_core(
    world: World,
    identity: &str,
    prop: &str,
    style: &ComputedStyle,
    parent: Option<&ComputedStyle>,
    sibling: Option<(u64, u64)>,
) -> Option<String> {
    if style.animation_name.is_empty() {
        return None;
    }
    if prop.starts_with("animation-") || prop.starts_with("__zw_") {
        return None;
    }
    let now = MONOTONIC_START.elapsed().as_secs_f64();
    CLOCK.with(|clock_cell| {
        ENTRIES.with(|entries_cell| {
            let mut clock = clock_cell.borrow_mut();
            let mut entries = entries_cell.borrow_mut();
            let mut all_tick: Vec<InterpolatedProperty> = Vec::new();
            let mut any = false;
            for (idx, name_os) in style.animation_name.iter().enumerate() {
                if name_os.is_empty() || name_os.as_str() == "none" {
                    continue;
                }
                let Some(clock_id) = ensure_anchored(
                    &mut clock,
                    &mut entries,
                    world,
                    identity,
                    idx,
                    name_os.as_str(),
                    style,
                    parent,
                    now,
                ) else {
                    continue;
                };
                any = true;
                let paused = cyc_idx(style.animation_play_state.len(), idx).is_some_and(|i| {
                    matches!(
                        style.animation_play_state.get(i),
                        Some(zero_css_parser::values::AnimationPlayStateValue::Paused)
                    )
                });
                clock.reconcile_play_state(clock_id, name_os.as_str(), paused, now);
                let tick = clock.tick_ctx(clock_id, now, sibling);
                all_tick.extend(tick);
            }
            let key = (world, identity.to_string());
            let mut empty = false;
            if let Some(list) = entries.get_mut(&key) {
                list.truncate(style.animation_name.len());
                while list.last().is_some_and(|e| e.is_none()) {
                    list.pop();
                }
                empty = list.is_empty();
            }
            if empty {
                entries.remove(&key);
            }
            if !any {
                return None;
            }
            if crate::animation::is_animation_dead_shorthand(prop)
                && let Some(longhands) = crate::animation::dead_shorthand_longhands(prop)
            {
                let hits: Vec<InterpolatedProperty> = all_tick
                    .iter()
                    .filter(|p| longhands.contains(&p.name.as_str()))
                    .cloned()
                    .collect();
                if !hits.is_empty() {
                    let mut tmp = style.clone();
                    let ser0 = super::computed_style::serialize_computed_property_with_sibling(&tmp, prop, sibling);
                    let props = hits
                        .into_iter()
                        .map(|mut p| {
                            p.value = super::tree_counting::resolve_tree_counting_str(&p.value, sibling)
                                .unwrap_or_else(|| p.value.clone());
                            p
                        })
                        .collect::<Vec<_>>();
                    AnimationClock::apply_to_computed_style(&props, &mut tmp);
                    let ser1 = super::computed_style::serialize_computed_property_with_sibling(&tmp, prop, sibling);
                    return (ser1 != ser0).then_some(ser1);
                }
            }
            for p in all_tick.iter().rev() {
                if p.name != prop {
                    continue;
                }
                let raw = super::tree_counting::resolve_tree_counting_str(&p.value, sibling)
                    .unwrap_or_else(|| p.value.clone());
                if let Some(v) = canonicalize(prop, &raw, style, sibling) {
                    return Some(v);
                }
            }
            None
        })
    })
}

/// 首咨询锚定辅助（r72 抽取，2026-11-24；多动画列表按 idx 独立条目）：
/// 按 style.animation_* 字段逐项循环取值 start、同名同配置不重锚（elapsed 自然
/// 推进）；动画名或该索引时序字段变化即换代重锚。keyframes 未注册 → None。
fn ensure_anchored(
    clock: &mut AnimationClock,
    entries: &mut HashMap<(World, String), Vec<Option<CssaEntry>>>,
    world: World,
    identity: &str,
    idx: usize,
    name: &str,
    style: &ComputedStyle,
    parent: Option<&ComputedStyle>,
    now: f64,
) -> Option<u64> {
    let dur = cyc_idx(style.animation_duration.len(), idx)
        .map(|i| style.animation_duration[i])
        .unwrap_or(0.0);
    let delay = cyc_idx(style.animation_delay.len(), idx)
        .map(|i| style.animation_delay[i])
        .unwrap_or(0.0);
    let timing = cyc_idx(style.animation_timing_function.len(), idx)
        .and_then(|i| style.animation_timing_function.get(i).cloned())
        .unwrap_or(zero_css_parser::values::TimingFunctionValue::Ease);
    let iter_count = cyc_idx(style.animation_iteration_count.len(), idx)
        .and_then(|i| style.animation_iteration_count.get(i).copied().flatten());
    let direction = cyc_idx(style.animation_direction.len(), idx)
        .and_then(|i| style.animation_direction.get(i).cloned())
        .unwrap_or(AnimationDirectionValue::Normal);
    let fill_mode = cyc_idx(style.animation_fill_mode.len(), idx)
        .and_then(|i| style.animation_fill_mode.get(i).cloned())
        .unwrap_or(AnimationFillModeValue::None);
    let composition = cyc_idx(style.animation_composition.len(), idx)
        .and_then(|i| style.animation_composition.get(i).cloned())
        .unwrap_or(AnimationCompositionValue::Replace);
    let style_sig =
        format!("{idx}|{dur:?}|{delay:?}|{timing:?}|{iter_count:?}|{direction:?}|{fill_mode:?}|{composition:?}");
    let key = (world, identity.to_string());
    let list = entries.entry(key).or_default();
    if list.len() <= idx {
        list.resize(idx + 1, None);
    }
    let need_start = match list.get(idx).and_then(|e| e.as_ref()) {
        Some(e) => e.anim_name != name || e.style_sig != style_sig,
        None => true,
    };
    if need_start {
        let clock_id = NEXT_CLOCK_ID.with(|cell| {
            let v = cell.get();
            cell.set(v + 1);
            v
        });
        let initially_paused = cyc_idx(style.animation_play_state.len(), idx).is_some_and(|i| {
            matches!(
                style.animation_play_state.get(i),
                Some(zero_css_parser::values::AnimationPlayStateValue::Paused)
            )
        });
        let config = AnimationConfig {
            iteration_composite: false,
            name: name.to_string(),
            duration: dur,
            delay,
            timing_function: timing,
            iteration_count: iter_count,
            direction,
            fill_mode,
            current_time: if initially_paused {
                now
            } else {
                real_start_of(name).unwrap_or(now)
            },
            composition,
            underlying_values: std::collections::HashMap::new(),
        };
        if !clock.start_animation_with_underlying(clock_id, &config, Some(style), parent) {
            if let Some(slot) = list.get_mut(idx) {
                *slot = None;
            }
            return None;
        }
        list[idx] = Some(CssaEntry {
            anim_name: name.to_string(),
            style_sig,
            clock_id,
        });
    }
    list.get(idx).and_then(|e| e.as_ref()).map(|e| e.clock_id)
}

/// KC-5-r72 pair 端点对咨询（handle 通道，2026-11-24）：锚定与 [`query_core`]
/// 幂等共享（[`ensure_anchored`]），端点对自 clock 注册态纯读
///（`peek_sizing_interp_pair`——零状态写，学习 2026-11-15）。折叠需求门同
/// js_anim/transition lane：两端皆 LP 数值形 → None；裸关键字↔裸关键字 →
/// None（spec 离散交既有 flip 通道）。
pub(crate) fn query_sizing_interp_pair_for_handle(
    handle: &str,
    prop: &str,
    style: &ComputedStyle,
    parent: Option<&ComputedStyle>,
) -> Option<(String, String, f64, Option<String>)> {
    pair_core(World::View, handle, prop, style, parent)
}

/// KC-5-r72 pair 端点对咨询（selector 通道，k180 镜像）：静态 HTML fixture
/// 元素（Gen 世界 selector 身份）gCS 命中路径同源端点对。锚定/t-math 与门集
/// 同 handle 通道。
pub(crate) fn query_sizing_interp_pair_for_sel(
    sel: &str,
    prop: &str,
    style: &ComputedStyle,
    parent: Option<&ComputedStyle>,
) -> Option<(String, String, f64, Option<String>)> {
    pair_core(World::Gen, sel, prop, style, parent)
}

/// pair 求值核（k180 抽取，View/Gen 双世界共享）。
fn pair_core(
    world: World,
    identity: &str,
    prop: &str,
    style: &ComputedStyle,
    parent: Option<&ComputedStyle>,
) -> Option<(String, String, f64, Option<String>)> {
    use super::computed_style_cache::{is_bare_sizing_keyword, is_calc_size_form, is_plain_lp_form};
    if style.animation_name.is_empty() {
        return None;
    }
    let now = MONOTONIC_START.elapsed().as_secs_f64();
    let (first_idx, name) = style
        .animation_name
        .iter()
        .enumerate()
        .find(|(_, n)| !n.is_empty() && n.as_str() != "none")
        .map(|(i, n)| (i, n.clone()))?;
    CLOCK
        .with(|clock_cell| {
            ENTRIES.with(|entries| {
                let mut clock = clock_cell.borrow_mut();
                let mut entries = entries.borrow_mut();
                let anchored = ensure_anchored(
                    &mut clock,
                    &mut entries,
                    world,
                    identity,
                    first_idx,
                    &name,
                    style,
                    parent,
                    now,
                );
                let clock_id = anchored?;
                clock.peek_sizing_interp_pair(clock_id, prop, now)
            })
        })
        .and_then(|(from, to, eased, u)| {
            // k180：纯 LP 对跳过收窄——calc-size( 形端点不再视作「tick 已受理」
            // （basis 依赖布局语境），涉入对放行交消费端域门。
            // k183：合成面（u 在场）不受门——组合端点代数（consumer 层）重写
            // 先于域判，kw 涉入组合对需先过重写（js_anim pair_core 同口径）。
            // k184 追修：none 涉入对出 pair 域——none 非 calc-size 基
            //（css-values-4 §calc-size basis 文法），离散对；串化层字面 echo
            // 与 override 解析形分歧（stretch 捕获字面 "stretch" vs harness
            // 端点解析 "0px"，interpolation max-width 页 CSA stretch→none
            // 3 臂实证），回落 override 解析通道（b1 恒等）。
            // k185：% 涉入 u=None 纯 LP 对出收窄（js_anim pair_core 同口径
            // 同注释）——echo 通道无布局语境不解析 width/height used px，
            // 交消费端整值解析折叠；纯 px 对保持收窄零漂移。
            let kwish = |v: &str| is_bare_sizing_keyword(v) || v == "none";
            let both_plain_lp = is_plain_lp_form(&from)
                && !is_calc_size_form(&from)
                && is_plain_lp_form(&to)
                && !is_calc_size_form(&to)
                && !from.contains('%')
                && !to.contains('%');
            if u.is_none()
                && (both_plain_lp
                    || (is_bare_sizing_keyword(&from) && is_bare_sizing_keyword(&to))
                    || (kwish(&from) && kwish(&to)))
            {
                None
            } else {
                Some((from, to, eased, u))
            }
        })
}
