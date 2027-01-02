//! `register_dom_callbacks` —— 向 V8 sandbox 注册全部 `__zw_*` DOM 桥接回调。从 js_dom_bridge.rs
//! 拆出（R2976，文件大小治理 slice 4）。连接 [`generate_js_dom_shim`] 产生的 JS shim 与宿主侧
//! DomMutation 收集器：JS 侧 `__zw_*` 扁平回调翻译为 DomMutation / 从 dom_html 快照查询。
//! `use super::*` 复用父模块全部类型与 helper（find_by_selector / compute_document_styles /
//! apply_dom_mutations / crypto_* / canvas_context_op / element_matches_test_selector 等，经
//! pub use 重导出 + 祖先私有项可见）。pub register_dom_callbacks 经 `pub use callbacks::*` 重导出。

use super::*;
use std::cell::RefCell;
use std::rc::Rc;

thread_local! {
    /// 查询视图缓存（R-baidu3 文档直读 + O(1) 命中键）。
    ///
    /// `view_doc` 承载**已应用视图的解析文档**：查询闭包直接在它上执行，消掉
    /// 字符串视图的每步 `outer_html` serialize + `parse_html` re-parse 往返。
    /// 内容恒等式 = `parse(snap)` + 队列 `[0..count)` 内全部 InsertAdjacentHtml
    /// 烘焙（与 R57 字符串路径同一 [`apply_dom_mutations`] applier，只省序列化
    /// 往返）。单条目——文档换代/队列清空即整体换血，无跨视图污染。
    ///
    /// **thread_local 而非共享 `Arc<Mutex>`**：`zero_dom::Document` 非 Send
    ///（tendril NonAtomic / observer `dyn Fn`），进不得 sandbox 回调的 Send 捕获
    /// 边界；而同 epoch 视图文档只被创建它的 V8 线程读写（回调与注册同线程，
    /// 与 [`LIVE_QUERY_DOC`] 同一约束面），thread_local 即正确归属。
    ///
    /// 命中键 = `(dom_arc, mut_arc, count, drain_gen, view_gen)`——registration epoch 内
    /// `dom_html` 内容不可变（写入点只有注册时初值与 R348 重绑，两者都安装
    /// **新 Arc**），`mutations` 只增不减 ⇒ 键相同 ⇒ 查询视图输入逐字节相同
    ///（R-baidu2 的 `src == *snap` 全文比较被此恒等式取代，baidu 类 436KB 页面
    /// 每回调省一次 O(html_len) memcmp）。**键存 Arc 克隆而非 `Arc::as_ptr`**——
    /// 条目持有引用使旧 epoch 的分配地址不可能被复用（ABA 免疫；裸指针键在跨
    /// 注册地址复用时会服务 stale 视图）。
    static VIEW_DOC_CACHE:
        RefCell<TlsMemo<(ViewDocKey, zero_dom::Document)>> = const { RefCell::new(std::mem::ManuallyDrop::new(None)) };

    /// 刀178：attr_fresh 模式（[`with_query_view_doc_attr_fresh`]——qSA/matches 查询
    /// 通道，重放集含属性级 SetAttr/RemoveAttr）的**独立**缓存槽。键不含模式字段，
    /// 与 [`VIEW_DOC_CACHE`] 共槽会让 attr_fresh 构建的视图（属性已重放）经 O(1)
    /// 命中臂供给原模式通道（attr map/MO/oldvalue 捕获等 live 臂语义依赖方）——
    /// 属性重放泄漏即 p116/r45 形回归；分槽后命中/链增量/stale 判定天然模式内闭合。
    static VIEW_DOC_CACHE_FRESH:
        RefCell<TlsMemo<(ViewDocKey, zero_dom::Document)>> = const { RefCell::new(std::mem::ManuallyDrop::new(None)) };
}

/// T13 S4：清空当前线程的查询视图文档缓存槽（文档代际复位收口调用）。
///
/// 条目持有 `(dom_arc, mut_arc)` Arc 克隆 + 整棵解析视图 `Document`，滞留至同线程
/// 下次同键查询前；导航复位时显式置空提前释放（单槽 cache 语义不变，下次查询重建）。
pub fn clear_view_doc_cache() {
    VIEW_DOC_CACHE.with(|slot| {
        **slot.borrow_mut() = None;
    });
    VIEW_DOC_CACHE_FRESH.with(|slot| {
        **slot.borrow_mut() = None;
    });
}

/// [`VIEW_DOC_CACHE`] 条目键（命中判定字段 + 增量链前提）。
struct ViewDocKey {
    dom_arc: Arc<std::sync::Mutex<String>>,
    mut_arc: Arc<std::sync::Mutex<Vec<DomMutation>>>,
    count: usize,
    /// 条目构建时的 drain 代际（[`MUT_DRAIN_GEN`]）——增量链的成立前提。
    drain_gen: usize,
    /// 条目构建时的快照换代代际（[`DOM_VIEW_GEN`]）——就地换代后旧条目/旧链作废。
    view_gen: usize,
    /// Batch 3 楔死收口（R5206 链资格 O(1) 化）：`[0..count)` 内 `SetInnerHtml`
    /// 出现次数。链资格判定原为每次视图调用对 `[0..key.count)` 全量线性扫
    ///（gethtml.html ShadowRoot 句柄读每测试落视图路径 → 每调用 O(N)、总量二次，
    /// Q1 队列加速 11× 互证）；条目构建/链步时增量维护本计数后判定降为
    /// `sih_prefix == 0`，语义逐位一致（同前缀、同谓词，见 [`with_query_view_doc`]）。
    sih_prefix: usize,
}

/// R57（FV M3）：查询前把 pending mutations 应用到**快照副本**——同批 mutation
///（insertAdjacentHTML 等）未应用时查询快照 stale（form-requestsubmit 的
/// insertAdjacentHTML 后 querySelector 返回 null）。**不修改存储快照、不清队列**：
/// 队列由 host 在脚本运行结束后统一读取+清空并应用到活 DOM（查询时清空会丢失
/// latest-wins 兜底数据——radio 组 valueMissing 的 .checked= 同批查询回归）；
/// apply 失败回落未应用快照（当前元素属性由 `__zw_has_attr_lw` latest-wins 兜底）。
///
/// s143：重放区间 = 队列**未应用尾** `[applied..count)`（[`MUT_APPLIED_CURSOR`]）——
/// 共享队列注册站的基座为最新 cached_html（已含已应用前缀的落地效果），自 0 重放即
/// 双计；私有队列注册站游标恒 0，`[0..count)` 全为本脚本 pending，语义不变。
///
/// **应用范围 = 结构级 mutation only**（InsertAdjacentHtml/SetInnerHtml/SetOuterHtml/
/// Remove）：
/// - 属性级（SetAttr/RemoveAttr/SetStyle/SetFormValue/SetAttrOnHandle…）**不应用**——
///   属性读取经 latest-wins 队列（`__zw_has_attr_lw`/`__zw_get_attr_lw`）已覆盖，且
///   部分既有测试断言「查询反映 pending 前」语义（R3190 `[data-x]` 存在性选择器）；
///   刀178 勘定：attr map wire（`__zw_get_attr_map_lw` elem 解析）、MO attributeOldValue
///   写前捕获（`__zw_get_attr_lw('#old')` 按调用侧 sel 解析）、attributes 集合 NS
///   registry 合并、checked/label 转发激活读链均依赖 **live 臂特有逻辑**，属性重放
///   进本模式即 p116/r45/r155/r116 形回归——这些通道恒走本函数（原模式）；
/// - handle 链（CreateElement/AppendChild/SetAttrOnHandle…）**不应用**——pending 元素
///   由 shim 侧本地 registry 回落（R51c：querySelector('#fresh') === el 须同一 proxy
///   身份——host 命中会包成 sel-based proxy 破坏 `===`）；id/name 属性变更同理
///   （见 [`with_query_view_doc_attr_fresh`]）；
/// - Remove/SetInnerHtml/SetOuterHtml 不应用（R3029/R47：被移除/替换子树元素的
///   proxy 读须回落快照；remove 后 querySelector 仍命中钉面；IAH 的重置窗/基座
///   去重筛减见下方 `structural` 构建处）。
///
/// R-baidu3 文档直读形态：在缓存条目维护的**已应用视图文档**上执行查询闭包
/// `f`（消字符串视图的 serialize + re-parse 往返）。`live_ok` = 队列无 pending
/// structural mutations（js-dom M1 L2 R102：live_ok 时查询可直读已发布的 live
/// doc，见 [`with_query_doc_live_aware`]）。
///
/// 重入约束：`f` 在持有 cache 锁期间执行——`f` 必须是纯文档遍历（不得再入
/// `__zw_*` 查询回调；与 [`with_query_doc`] 的 thread_local 借用同一约束面）。
pub(crate) fn with_query_view_doc<R>(
    html: &Arc<std::sync::Mutex<String>>,
    mutations: &Arc<std::sync::Mutex<Vec<DomMutation>>>,
    f: impl FnOnce(&zero_dom::Document, bool) -> R,
) -> R {
    with_query_view_doc_mode(html, mutations, false, f)
}

/// 刀178 attr_fresh 查询模式——`with_query_view_doc` 的属性级重放变体，**仅供选择器
/// 匹配通道**（`__zw_query_all`/`__zw_matches`；`__zw_closest`/`__zw_query_match` 因
/// s81 补偿链与 handle 链身份钉面保持原模式）。差异两点：
///
/// - `live_ok` 追加属性级门（pending 尾含 SetAttr/RemoveAttr 即落视图）——live doc
///   不含未 drain 属性态，伪类（:disabled/:checked 等）与属性选择器匹配面同样陈旧
///   （disabled.html 动态六案实证；latest-wins 读通道只覆盖属性**读取**，不覆盖
///   选择器**匹配**）；
/// - 重放集扩入 SetAttr/RemoveAttr，但**排除身份属性 id/name**——身份属性变更有
///   shim 侧补偿链权威（s81 `_zwSelIdConstraint` 拉真/R125 gEBI 表/named access
///   取值算法，前提 = host 对改名后寻址 miss 而回落 live 语义）；视图若含改名，
///   host 命中包成 sel-based proxy 即破 `===` 身份（englib s81/P26/paren-depth/r5279
///   四簇实证）。value 属性（disabled/checked/required/readonly/class/data-*）无此
///   前提，重放安全。
///
/// 缓存走 [`VIEW_DOC_CACHE_FRESH`] 独立槽（模式隔离，见该槽注）。
pub(crate) fn with_query_view_doc_attr_fresh<R>(
    html: &Arc<std::sync::Mutex<String>>,
    mutations: &Arc<std::sync::Mutex<Vec<DomMutation>>>,
    f: impl FnOnce(&zero_dom::Document, bool) -> R,
) -> R {
    with_query_view_doc_mode(html, mutations, true, f)
}

/// [`with_query_view_doc`]/[`with_query_view_doc_attr_fresh`] 共享主体；`attr_fresh`
/// 切换 live_ok 谓词、重放集与缓存槽（差异面见两包装 doc）。
fn with_query_view_doc_mode<R>(
    html: &Arc<std::sync::Mutex<String>>,
    mutations: &Arc<std::sync::Mutex<Vec<DomMutation>>>,
    attr_fresh: bool,
    f: impl FnOnce(&zero_dom::Document, bool) -> R,
) -> R {
    // uievents-compat 尾簇 13：视图基座**钉定**在首见时点 html（按 drain_gen 代际——
    // 导航清史即重钉）。dom_html Arc 存在换代写入点（R55 dispatch_event 每次重注册
    // 换新 Arc = 最新 cached_html、user_actions 批末内容更新、R348 重绑）——换代后
    // 基座已含「已 apply 的落地拷贝」（InsertAdjacentHtml 物化结果），而重放区间
    // [0..count) 仍含同一 op → **双计**（WPT image-map img-resized 双案：视图残留
    // 已移除 area → hit test 命中幽灵、宿主派发回落 img）。钉定后基座恒为首见快照
    // + [0..count] 重放 = R100 原始设计语义（dom_html 不可变 + 队列全史）；native
    // 写/live 读经 live-first 路径（publish_live_query_doc）覆盖，不依赖视图基座。
    let count = mutations.lock().unwrap_or_else(|e| e.into_inner()).len();
    // s143：重放/live_ok 的队列区间起点 = 已应用前缀（见 [`MUT_APPLIED_CURSOR`]）——
    // 基座（最新 cached_html）已含 `[0..applied)` 的落地效果，重放自 applied 起。
    let applied = MUT_APPLIED_CURSOR.with(|cursor| cursor.get()).min(count);
    // live_ok 判定：队列 pending 区间 [applied..count) 无 structural mutations——与
    // R57 字符串路径的 structural.is_empty()/base_live 传播逐点一致（结构性插入一旦
    // 入队即 false；全空即 true）。true 且 live doc 已发布 → 闭包直读 live（js-dom
    // M1 L2 R102，[`with_query_doc_live_aware`] 同语义），视图文档根本不用建。
    // 刀178 attr_fresh 模式：属性级 op（SetAttr/RemoveAttr）同判 false——live doc
    // 不含未 drain 属性态（伪类/属性选择器匹配面同样陈旧），落视图路径经属性重放
    // 取现值。原模式只看 structural（属性级 op 不触发视图——live 臂逻辑依赖方语义不变）。
    let live_ok = {
        let mut_guard = mutations.lock().unwrap_or_else(|e| e.into_inner());
        // R342 返修（PR #77 双审查 D1）：count（:84 锁外读）与本锁之间队列可能被
        // 旁路清零——与本函数下方 structural 切片同一竞窗类，且本判定先执行。
        // len < count 即「队列被清」→「无 pending structural」字面成立，live_ok
        // 取 true（live doc 即宿主现行态），不切片越界。
        if mut_guard.len() < count {
            true
        } else {
            // Batch 3 楔死收口：pending 尾 InsertAdjacentHtml 存在性判定 O(1) 化。
            // 原实现每调用对 `[applied..count)` 全量线性扫——同步脚本内 applied
            // 恒 0、count 随脚本推进 → 每调用 O(N)、总量二次（gethtml.html
            // ShadowRoot 域每测试 setHTMLUnsafe 落视图路径的实测斜率载体，
            // Q1 队列加速 11× 互证）。增量扫描状态语义逐位一致（同区间同谓词）。
            let drain_gen = MUT_DRAIN_GEN.load(std::sync::atomic::Ordering::Relaxed);
            if attr_fresh {
                tail_attr_pending(mutations, &mut_guard, drain_gen, applied, count)
            } else {
                tail_iah_pending(mutations, &mut_guard, drain_gen, applied, count)
            }
        }
    };
    // FnOnce 单次调用：live 命中即消费；miss 时经 Option 还回落。
    let mut f = Some(f);
    if live_ok {
        let live_hit = LIVE_QUERY_DOC.with(|slot| {
            slot.borrow()
                .as_ref()
                .and_then(|rc| {
                    // M2-S196：live doc 同步按压态槽（可变借用于同步后即释放——
                    // 查询闭包仍走不可变借用，重入约束面不变）。借用冲突回落视图
                    // 路径，与原 `try_borrow().ok()` miss 同型。
                    let mut w = rc.try_borrow_mut().ok()?;
                    sync_active_state(&mut w);
                    drop(w);
                    rc.try_borrow().ok()
                })
                .and_then(|doc| f.take().map(|f| f(&doc, false)))
        });
        if let Some(r) = live_hit {
            return r;
        }
    }
    let f = f.expect("live miss path: f not consumed");
    let view_gen = DOM_VIEW_GEN.load(std::sync::atomic::Ordering::Relaxed);
    // R-baidu3 增量视图维护（文档直读形态）：同 epoch（Arc 身份相同）且队列只增长
    //（count > 上一条目的 count，drain 代际未变）时，从**上一条目的 view_doc**原地
    // 只应用新增区间 [prev_count, count) 的 structural mutations。baidu 加载期
    // loader 每次插入推进 count，字符串路径每步 parse(732KB)+serialize 全量重放
    // × 数百步 = 宿主侧 15s 重解析风暴主力（V8 GC 风暴清零后的残余 CPU 自旋）；
    // 文档路径每步只 parse 插入片段本身。顺序应用可结合 ⇒ 结果与全量重放逐节点
    // 一致。队列清空（drain_gen 递增）或换 epoch → 全量重建基座。
    //
    // O(1) 命中：epoch Arc 身份 + 队列长度唯一决定视图输入（见 [`VIEW_DOC_CACHE`]
    // 文档的不变式）。Arc::ptr_eq 对着条目持有的克隆比较——旧 epoch 的条目活着
    // 时地址不可能被新 Arc 复用（ABA 免疫）。借用跨 `f`：同 [`with_query_doc`]
    // 的 thread_local 约束面（`f` 纯文档遍历，不得再入查询回调）。
    // 刀178：双模式分槽（[`VIEW_DOC_CACHE_FRESH`] 注——键无模式字段，共槽即泄漏）。
    let cache_slot = if attr_fresh {
        &VIEW_DOC_CACHE_FRESH
    } else {
        &VIEW_DOC_CACHE
    };
    cache_slot.with(|slot| {
        let mut cache_guard = slot.borrow_mut();
        let hit = cache_guard.as_ref().is_some_and(|(key, _)| {
            Arc::ptr_eq(&key.dom_arc, html)
                && Arc::ptr_eq(&key.mut_arc, mutations)
                && key.count == count
                && key.drain_gen == MUT_DRAIN_GEN.load(std::sync::atomic::Ordering::Relaxed)
                && key.view_gen == view_gen
        });
        if hit {
            // M2-S196：缓存条目跨查询复用，而按压态可随键盘/指针事件在无 DOM 突变
            // 时翻转——命中臂同样先注入再执行查询（[`sync_active_state`] 幂等覆盖）。
            // served_stale=false：身份校验命中即现行视图，非 stale 服务（t-p126 DEF-2）。
            let (_, doc) = cache_guard.as_mut().expect("hit implies entry");
            sync_active_state(doc);
            return f(doc, false);
        }
        let prev_count = {
            let mut_guard = mutations.lock().unwrap_or_else(|e| e.into_inner());
            cache_guard
                .as_ref()
                .and_then(|(key, _)| {
                    (Arc::ptr_eq(&key.dom_arc, html)
                        && Arc::ptr_eq(&key.mut_arc, mutations)
                        && count > key.count
                        && key.drain_gen == MUT_DRAIN_GEN.load(std::sync::atomic::Ordering::Relaxed)
                        && key.view_gen == view_gen
                        // R5206：链段含重置（SetInnerHtml 不应用、链基座缺重置语义，
                        // 新窗口也看不到它）即退全量重建，让 latest-wins 在全窗口生效。
                        // Batch 3 楔死收口：资格判定由「每调用对 `[0..key.count)` 全量
                        // 线性扫」改为条目内 `sih_prefix` 计数（构建/链步时增量维护，
                        // 语义同前缀同谓词逐位一致）——ShadowRoot 句柄 sel 选择器空间
                        // 恒缺席 → 每测试读落本路径，扫描即 O(N)/调用、总量二次。
                        && mut_guard.len() >= key.count
                        && key.sih_prefix == 0)
                        .then_some(key.count)
                })
                .unwrap_or(0)
        };
        let chain_hit = prev_count > 0;
        // s143：重放区间起点——链步 = 上一条目 count（其基座已含 [0..prev) 的重放
        // 效果，续段自 prev 起）；全量重建 = 已应用前缀 applied（基座 = 最新
        // cached_html，已含 [0..applied) 的落地效果——见 [`MUT_APPLIED_CURSOR`]）。
        let replay_start = if chain_hit { prev_count } else { applied };
        // 结构级 mutation 子集（见 register_dom_callbacks 处 R57 文档——属性级/handle
        // 链/Remove/SetInnerHtml 不应用）。Remove 排除：被移除元素的 proxy 属性读取
        //（old.id / removedNodes[].tagName——R3029/replace_child_e2e）须回落快照；且
        // R47 断言 remove 后 querySelector 仍命中。SetInnerHtml/SetOuterHtml 排除同理
        //（R3029：innerHTML= 替换后 removedNodes[] 的 tagName 读旧子）；form-
        // requestsubmit 的需求（同批 insertAdjacentHTML 后 querySelector 命中）由
        // InsertAdjacentHtml 覆盖。
        // 增量步：条目已归我们所有（take 出来原地改，零 clone）；否则全新 parse 基座。
        // t-p126 S1（R-baidu2 同款预算）：全量重建是软导航后查询风暴的燃烧主力
        //（github 3.6k 元素档单次 parse 2-6s；drain/view_gen 换代后首个查询必触发，
        // 页面持续派发 ⇒ 无限重建，v10/v11 双归因 Arc 55）。预算耗尽且退避未到期
        // 时服务上一条目文档（有界过期，与 [`with_query_doc`] 同一权衡面；
        // https://dom.spec.whatwg.org/#dom-parentelement-queryselector 要求查询反映
        // 当前 DOM，此处是「冻结 vs 有界过期」的显式选择，仅病理页面触达——小文档
        // parse ≪ 预算 ⇒ decide 恒 Parse，零行为变化）。O(1)/链增量路径不设防
        //（成本 = 分片段解析，量级无关）。
        // Batch 3 楔死收口：链步新条目的 `sih_prefix` 续接旧条目计数（+ 新段增量，
        // 存储步计），全量重建自 0 起算。
        let mut prev_sih = 0usize;
        let mut doc = if chain_hit {
            let (chain_key, chain_doc) = cache_guard.take().expect("chain_hit implies entry");
            prev_sih = chain_key.sih_prefix;
            chain_doc
        } else {
            let miss_at = std::time::Instant::now();
            let stale_hit = QUERY_REPARSE.with(|slot| {
                let decision = match slot.borrow_mut().as_mut() {
                    Some(g) => g.decide(miss_at),
                    // 首次重解析：无旧文档可回退，必须解析。
                    None => ReparseDecision::Parse,
                };
                match decision {
                    ReparseDecision::Parse => false,
                    ReparseDecision::Stale => {
                        // t-p126 返修 DEF-2：stale 服务与 O(1)/chain 两臂同键校验
                        //（epoch Arc 身份 + drain/view 代）——只允许「同视图内 count
                        // 漂移」的有界过期；webview 宿主导航不清 VIEW_DOC_CACHE（全仓
                        // clear 仅 renderer Reset 臂两处），退避窗跨导航时残留旧条目
                        // 必须拒绝服务并落到全量解析，否则页 B 首查被页 A 文档服务。
                        if let Some((key, _)) = cache_guard.as_ref()
                            && Arc::ptr_eq(&key.dom_arc, html)
                            && Arc::ptr_eq(&key.mut_arc, mutations)
                            && key.drain_gen == MUT_DRAIN_GEN.load(std::sync::atomic::Ordering::Relaxed)
                            && key.view_gen == view_gen
                        {
                            true
                        } else {
                            // 无旧文档或条目非当前视图（跨 epoch/导航）：记零成本后
                            // 强制解析（正确性优先于退避；真实成本由下方 parse 路径
                            // record）。
                            if let Some(g) = slot.borrow_mut().as_mut() {
                                g.record(miss_at, Duration::ZERO);
                            }
                            false
                        }
                    }
                }
            });
            if stale_hit {
                // 旧条目保持旧键（不换代）：下次查询重新判定，退避到期即刷新。
                // 第二参 = stale 服务标记（t-p126 返修 DEF-1）：memo/index 走隔离
                // 键域，stale 期写入不污染 fresh 代。
                let (_, stale_doc) = cache_guard.as_ref().expect("stale_hit implies entry");
                return f(stale_doc, true);
            }
            let parse_start = std::time::Instant::now();
            let base = html.lock().unwrap_or_else(|e| e.into_inner()).clone();
            // 刀k522：视图 re-parse 走 selectedcontent 回退面关闭变体（判据见
            // [`zero_dom::parse_html_query_view`]——活树 sc 终态已落盘序列化，
            // 回退面重施会在 AAA/瞬态形态清空 sc 使视图与活树相悖）。
            let doc = zero_dom::parse_html_query_view(&base);
            let cost = parse_start.elapsed();
            QUERY_REPARSE.with(|slot| {
                slot.borrow_mut()
                    .get_or_insert_with(|| QueryReparseGuard::new(parse_start))
                    .record(parse_start, cost)
            });
            doc
        };
        let structural: Vec<DomMutation> = {
            let mut_guard = mutations.lock().unwrap_or_else(|e| e.into_inner());
            // R342：count（本函数入口锁外读）与本锁之间队列可能被清（脚本执行前
            // 归账 clear——`clear_mutations_fresh` 补 bump 后窗已收窄到纳秒级交错，
            // 但防御不可省：未来任何旁路 bump 的清零点都复发）。len < count 即
            // 「只增长」前提破——空集降级（doc 分支已选 parse/基座，重放集本就只取
            // InsertAdjacentHtml＋属性级子集），不越界。
            if mut_guard.len() < count {
                Vec::new()
            } else {
                // R5206 同 turn 重置覆盖（窗口内 latest-wins）：SetInnerHtml(S) 语义上
                // 抹掉其前同容器全部结构插入——R5001 document.write 流每步
                // `body.innerHTML = baseline` + `insertAdjacentHTML(累计缓冲)`，全量重放
                // 会把 N 个截断分片子树堆上基座（ambiguous-ampersand 160 divs、
                // probe-write 19 个 written div 实证）。只重放最后一次重置之后的插入：
                // 写流的最终态 = 基座（重置基线 = 写前 body 内容）+ 最终满缓冲，与活
                // 文档一致。R5001 基线恒等写前内容 ⇒ 本筛减对写流精确；基线 ≠ 基座
                // 内容的一般 SIH 形态不在本次修复面（重置本体仍不应用，R3029 语义
                // 保持）。
                let last_reset: HashMap<&str, usize> = mut_guard[replay_start..count]
                    .iter()
                    .enumerate()
                    .filter_map(|(i, m)| match m {
                        DomMutation::SetInnerHtml { selector, .. } => Some((selector.as_str(), i)),
                        _ => None,
                    })
                    .collect();
                // 刀178（attr_fresh 模式 only）：重放集扩入属性级 SetAttr/RemoveAttr
                //（按队列序与 IAH 交织——分批会丢改名后结构插入的选择器解析，R45 批内
                // 追链按队列序重放即天然生效）。spec 查询须反映现行 DOM：伪类
                //（:disabled/:checked 等）与属性选择器匹配读视图 doc 属性态，
                // latest-wins 读通道（`__zw_has_attr_lw`）不覆盖匹配面（disabled.html
                // 动态六案实证；https://dom.spec.whatwg.org/#dom-parentnode-queryselector）。
                // 身份属性 id/name 排除：其变更有 shim 侧补偿链权威（s81 拉真/R125
                // gEBI 表/named access 取值算法，前提 = host miss 回落 live 语义）；
                // 视图含改名 → host 命中包成 sel-based proxy 破 `===` 身份（englib
                // s81/P26/paren-depth/r5279 四簇实证）。名字按入队小写契约，ASCII
                // 大小写不敏感兜底（setAttribute('ID') 引擎层已小写，防御非契约）。
                let kept: Vec<usize> = mut_guard[replay_start..count]
                    .iter()
                    .enumerate()
                    .filter(|(i, m)| match m {
                        DomMutation::InsertAdjacentHtml { selector, .. } => {
                            last_reset.get(selector.as_str()).is_none_or(|&r| r < *i)
                        }
                        // 属性级 op 不受 SIH 重置窗筛减（属性作用在容器元素自身，子树
                        // 重置不影响其属性态）；下臂基座去重筛亦仅作用于 IAH。
                        DomMutation::SetAttr { name, .. } | DomMutation::RemoveAttr { name, .. } => {
                            attr_fresh && !name.eq_ignore_ascii_case("id") && !name.eq_ignore_ascii_case("name")
                        }
                        _ => false,
                    })
                    .filter(|(_, m)| {
                        // uievents-compat 尾簇 13：**基座已反映去重**——dom_html 存在换代
                        // 写入点（R55 dispatch_event 每次重注册换新 Arc = 最新 cached_html、
                        // user_actions 批末更新），基座可能已含「已 apply 的落地拷贝」；
                        // 全量重放再插一次即双计（WPT image_map img-resized 双案：视图
                        // 幽灵 → hit test 命中残影）。fragment 首元素带 id 且基座已有同
                        // id → 视该 op 已反映，跳过；无 id 片段照旧重放（无法判重，保守）。
                        if let DomMutation::InsertAdjacentHtml { html: frag, .. } = *m
                            && let Some(start) = frag.find("id=")
                        {
                            // R5206：`id=` 是 3 字节——曾 `start + 4` 双重越界面：分片在
                            // `id=` 处截断时 panic（byte index out of bounds，char-by-char
                            // document.write 探针实证）；带引号 id（`id="foo"`）rest 首字节
                            // 恰越过开引号，strip_prefix('"') 恒 miss，去重从未生效。
                            let rest = &frag[start + 3..];
                            let id = rest.strip_prefix('"').and_then(|r| r.find('"').map(|i| &r[..i]));
                            if let Some(id) = id
                                && !id.is_empty()
                            {
                                let has = doc.query_selector(doc.root(), &format!("#{}", id)).is_some();
                                return !has;
                            }
                        }
                        true
                    })
                    .map(|(i, _)| i)
                    .collect();
                kept.into_iter().map(|i| mut_guard[replay_start + i].clone()).collect()
            }
        };
        if !structural.is_empty() {
            // apply 失败回落：增量步保留旧基座（缺新增插入——字符串路径
            // `unwrap_or(base)` 同型；全量步回落未应用 parse——`unwrap_or_else(|_| snap)`
            // 同型）。属性级重放（刀178，attr_fresh 模式）经 `apply_dom_mutations`
            // lenient 臂——失配 selector warn+跳过；属性读通道 `__zw_has_attr_lw`
            // latest-wins 语义不变。
            let _ = apply_dom_mutations(&mut doc, &structural);
        }
        // M2-S196：视图产物（解析基座 + 结构重放）不含运行时事件态——落缓存与
        // 执行查询前注入按压态（live/命中臂各自注入，此处覆盖 rebuild+链增量臂）。
        sync_active_state(&mut doc);
        // Batch 3 楔死收口：新条目 `sih_prefix` 增量维护——链步 = 旧条目计数 +
        // `[prev_count..count)` 新段扫描（该段本就随 structural 重放加锁遍历，量级
        // = 新增 mutation，摊销 O(1)）；全量重建 = `[0..count)` 单次全扫（重建本身
        // 已是重操作，代内罕见）。R342 同窗清零防线：切片前 min(len) 收口。
        let sih_prefix = if chain_hit {
            prev_sih + {
                let seg_guard = mutations.lock().unwrap_or_else(|e| e.into_inner());
                // R342 同窗清零：prev_count 相对当前 len 可能越界（资格检查与
                // 本锁之间队列被旁路清）——start 收口 min(end)，空段降级零增量
                //（sih_prefix 过量保守仅退化为更多全量重建，正确性安全）。
                let end = count.min(seg_guard.len());
                let start = prev_count.min(end);
                seg_guard[start..end]
                    .iter()
                    .filter(|m| matches!(**m, DomMutation::SetInnerHtml { .. }))
                    .count()
            }
        } else {
            let full_guard = mutations.lock().unwrap_or_else(|e| e.into_inner());
            full_guard[..count.min(full_guard.len())]
                .iter()
                .filter(|m| matches!(**m, DomMutation::SetInnerHtml { .. }))
                .count()
        };
        **cache_guard = Some((
            ViewDocKey {
                dom_arc: Arc::clone(html),
                mut_arc: Arc::clone(mutations),
                count,
                drain_gen: MUT_DRAIN_GEN.load(std::sync::atomic::Ordering::Relaxed),
                view_gen,
                sih_prefix,
            },
            doc,
        ));
        f(&cache_guard.as_ref().expect("entry stored").1, false)
    })
}

// Batch 3 楔死收口：`with_query_view_doc_mode` live_ok 判定的增量扫描状态——
// `(mut_arc, drain_gen, lo, hi, iah, attrs)`，`iah`/`attrs` = 队列 `[lo..hi)` 内
// `InsertAdjacentHtml` / 属性级 op（`SetAttr`/`RemoveAttr`）出现次数。同 drain 代内
// 队列只增不减 ⇒ `hi` 只增（右侧增量扫新段）；applied 游标只在脚本间推进
//（[`MUT_APPLIED_CURSOR`] 注）⇒ `lo` 左侧剔除每代摊销 O(1)；队列换代（Arc 身份或
// drain_gen 变、或区间失配）整体重建。刀178：双谓词（[`tail_iah_pending`] 原模式
// 只看 `iah`／[`tail_attr_pending`] attr_fresh 看双计数）**共享同一增量状态**——
// 计数维护与谓词取值解耦，两模式交替调用零 thrash（按谓词分槽会让每次切换整体
// 重建 O(N)）。
thread_local! {
    static TAIL_IAH_SCAN:
        RefCell<TlsMemo<(Arc<std::sync::Mutex<Vec<DomMutation>>>, usize, usize, usize, usize, usize)>> =
        const { RefCell::new(std::mem::ManuallyDrop::new(None)) };
}

/// live_ok 谓词的共享增量计数底座：维护并返回 `(iah, attrs)`——队列 pending 尾
/// `[applied..count)` 内 `InsertAdjacentHtml` / 属性级 op（`SetAttr`/`RemoveAttr`）
/// 出现次数。调用方须已持有队列锁（`guard` 为其切片视图）。
fn tail_scan_counts(
    mutations: &Arc<std::sync::Mutex<Vec<DomMutation>>>,
    guard: &[DomMutation],
    drain_gen: usize,
    applied: usize,
    count: usize,
) -> (usize, usize) {
    TAIL_IAH_SCAN.with(|slot| {
        let mut st = slot.borrow_mut();
        let valid = st.as_ref().is_some_and(|(arc, dgen, lo, hi, ..)| {
            Arc::ptr_eq(arc, mutations) && *dgen == drain_gen && *lo <= applied && *hi <= guard.len()
        });
        if !valid {
            **st = Some((Arc::clone(mutations), drain_gen, applied, applied, 0, 0));
        }
        let (_, _, lo, hi, iah, attrs) = st.as_mut().expect("tracker set above");
        // 左侧：applied 推进——剔除 `[lo..applied)` 段计数（一次性补扫，摊销 O(1)）。
        if applied > *lo {
            for m in &guard[*lo..applied] {
                match m {
                    DomMutation::InsertAdjacentHtml { .. } => *iah = iah.saturating_sub(1),
                    DomMutation::SetAttr { .. } | DomMutation::RemoveAttr { .. } => {
                        *attrs = attrs.saturating_sub(1);
                    }
                    _ => {}
                }
            }
            *lo = applied;
        }
        // 右侧：队列增长——增量并入新段。
        if count > *hi {
            for m in &guard[*hi..count] {
                match m {
                    DomMutation::InsertAdjacentHtml { .. } => *iah += 1,
                    DomMutation::SetAttr { .. } | DomMutation::RemoveAttr { .. } => *attrs += 1,
                    _ => {}
                }
            }
            *hi = count;
        }
        (*iah, *attrs)
    })
}

/// live_ok 谓词（原模式）：pending 尾 `[applied..count)` 无 `InsertAdjacentHtml`。
/// 调用方须已持有队列锁；语义与逐次 any 扫描逐位一致，仅扫描量降为每代摊销
/// O(新增段)。属性级 op 不入本谓词——live 臂逻辑依赖方（attr map wire/MO
/// oldvalue 捕获/attributes NS 合并）语义不变。
fn tail_iah_pending(
    mutations: &Arc<std::sync::Mutex<Vec<DomMutation>>>,
    guard: &[DomMutation],
    drain_gen: usize,
    applied: usize,
    count: usize,
) -> bool {
    tail_scan_counts(mutations, guard, drain_gen, applied, count).0 == 0
}

/// live_ok 谓词（刀178 attr_fresh）：pending 尾无 `InsertAdjacentHtml` **且**无属性级
/// op（`SetAttr`/`RemoveAttr`）——live doc 不含未 drain 属性态，伪类/属性选择器匹配
/// 须落视图路径经属性重放取现值（disabled.html 动态六案实证）。调用方须已持有
/// 队列锁。
fn tail_attr_pending(
    mutations: &Arc<std::sync::Mutex<Vec<DomMutation>>>,
    guard: &[DomMutation],
    drain_gen: usize,
    applied: usize,
    count: usize,
) -> bool {
    let (iah, attrs) = tail_scan_counts(mutations, guard, drain_gen, applied, count);
    iah == 0 && attrs == 0
}

// 刀121（wptfyi-dom s10k141 翻转窗，2026-12-02）：SIH pending 存在性判定的增量
// 扫描状态——与 [`TAIL_IAH_SCAN`] 同构（同代内队列只增不减、applied 只推进），
// 谓词换 `SetInnerHtml` 计数。查询回调以「队列 pending 尾存在 SIH」为 stale 过滤
// 门（见 [`pending_sih_stale_ids`]）：无 SIH 窗口走零扫描快路径，全语料零额外成本。
thread_local! {
    static TAIL_SIH_SCAN:
        RefCell<TlsMemo<(Arc<std::sync::Mutex<Vec<DomMutation>>>, usize, usize, usize, usize)>> =
        const { RefCell::new(std::mem::ManuallyDrop::new(None)) };
}

/// 刀121 stale 过滤门谓词：pending 尾 `[applied..count)` 存在 `SetInnerHtml`。
/// 扫描结构与摊销语义同 [`tail_iah_pending`]（同区间同谓词，仅换谓词与返回方向；
/// 增量底座独立成槽，与 [`tail_scan_counts`] 计数器互不共享）；调用方须已持有队列锁。
fn tail_sih_present(
    mutations: &Arc<std::sync::Mutex<Vec<DomMutation>>>,
    guard: &[DomMutation],
    drain_gen: usize,
    applied: usize,
    count: usize,
) -> bool {
    TAIL_SIH_SCAN.with(|slot| {
        let mut st = slot.borrow_mut();
        let valid = st.as_ref().is_some_and(|(arc, dgen, lo, hi, _)| {
            Arc::ptr_eq(arc, mutations) && *dgen == drain_gen && *lo <= applied && *hi <= guard.len()
        });
        if !valid {
            **st = Some((Arc::clone(mutations), drain_gen, applied, applied, 0));
        }
        let (_, _, lo, hi, sih) = st.as_mut().expect("tracker set above");
        // 左侧：applied 推进——剔除 `[lo..applied)` 段计数（一次性补扫，摊销 O(1)）。
        if applied > *lo {
            let drop = guard[*lo..applied]
                .iter()
                .filter(|m| matches!(**m, DomMutation::SetInnerHtml { .. }))
                .count();
            *sih -= drop.min(*sih);
            *lo = applied;
        }
        // 右侧：队列增长——增量并入新段。
        if count > *hi {
            let add = guard[*hi..count]
                .iter()
                .filter(|m| matches!(**m, DomMutation::SetInnerHtml { .. }))
                .count();
            *sih += add;
            *hi = count;
        }
        *sih > 0
    })
}

/// 刀121：pending SIH 窗口旧子树的 stale 节点 id 集——**仅** `__zw_query_match_sih`/
/// `__zw_query_all_sih` 变体回调的命中过滤面（刀121b 分派门：shim setter 旗标
/// `__zwSihLocalView` on 才启用，页面可见 qS/qSA 两出口；其余读点零变化）。
///
/// 机制（翻转窗定谳，zz-k121a-qsroute-probe 52 dump 实证）：`innerHTML=` 写入以
/// [`DomMutation::SetInnerHtml`] 入 journal，apply 在脚本批间落地；窗口内
/// [`with_query_view_doc`] 的 `live_ok` 谓词只数 InsertAdjacentHtml、R57 重放面同样
/// 排除 SIH（R3029 removedNodes 读旧子语义依赖该排除）→ 查询直读 apply 前旧树：
/// qS 命中**上一代**子树（第 3/4/5 轮 trap 翻转、qSA 新旧双计 form0=2）。本函数在
/// 服务 doc（live 或视图）内解析每个 pending SIH 的目标，把其**现存子树全体元素**
/// 标 stale；查询命中点 ∈ 集即剔除 → host 返回 miss → shim pending plain 臂
///（R51c/R145/R3902b）以本地解析视图回退——与页面 innerHTML 本地视图同代同身份
///（k120 plain face 提交管线直达）。新子不在 host 视图内（本函数不物化 SIH），
/// 故残余命中只可能来自 SIH 目标子树之外的 live 真实元素——canonical 选择器
/// 下游可解析性不变。
///
/// 边界保持：定位读通道（`_realTag`/`__zw_get_tag`/`__zw_get_attr`/tagged 批量
/// 枚举）不过滤（R3029 removedNodes.tagName 读旧子）；`Remove`/`SetOuterHtml`
/// 不入集（R47 remove 后 querySelector 仍命中；FIXME(k121): SetOuterHtml 旧体
/// 过滤待挂账）；apply 落地后游标推进 → 窗口空 → 既有语义逐位恢复。
/// https://dom.spec.whatwg.org/#dom-parentnode-innerhtml
fn pending_sih_stale_ids(doc: &zero_dom::Document, mutations: &Arc<std::sync::Mutex<Vec<DomMutation>>>) -> Vec<u64> {
    let mut out = Vec::new();
    // R342 同窗竞防（与 [`with_query_view_doc`] 头部同型）：count 与本锁之间队列
    // 可能被旁路清零——len < count 即窗口失义，空集返回（过滤降级为不过滤，正确性
    // 安全：apply 落地后查询本就应直读 live）。
    let count = mutations.lock().unwrap_or_else(|e| e.into_inner()).len();
    if count == 0 {
        return out;
    }
    let applied = MUT_APPLIED_CURSOR.with(|cursor| cursor.get()).min(count);
    {
        let g = mutations.lock().unwrap_or_else(|e| e.into_inner());
        if g.len() < count {
            return out;
        }
        let drain_gen = MUT_DRAIN_GEN.load(std::sync::atomic::Ordering::Relaxed);
        if !tail_sih_present(mutations, &g, drain_gen, applied, count) {
            return out;
        }
    }
    let g = mutations.lock().unwrap_or_else(|e| e.into_inner());
    let end = count.min(g.len());
    let start = applied.min(end);
    for m in &g[start..end] {
        if let DomMutation::SetInnerHtml { selector, .. } = m {
            // SIH 目标解析失败（目标自身被更早窗口移除等）→ 跳过该条；shim 本地
            // latest-wins 视图兜底语义不受影响。journal 选择器为 unique_selector
            // 生成面（在快照内唯一定位），首命中即目标。
            if let Some(t) = doc.query_selector(doc.root(), selector) {
                collect_stale_subtree_ids(doc, t, &mut out);
            }
        }
    }
    out
}

/// 刀121：`node` 现存子树的全部元素 id（不含 node 本体——`innerHTML=` 替换的是
/// 子代，目标容器自身对 `#container` 形态查询仍有效命中）。命中过滤只需
/// 「命中点 ∈ 集」单查：子树内每个元素都已入集，无须祖先链上行。
fn collect_stale_subtree_ids(doc: &zero_dom::Document, node: zero_dom::NodeId, out: &mut Vec<u64>) {
    for c in doc.child_nodes(node) {
        if matches!(doc.get(c).map(|n| &n.kind), Some(zero_dom::NodeKind::Element(_))) {
            out.push(crate::hit_test::node_id_to_u64(c));
        }
        collect_stale_subtree_ids(doc, c, out);
    }
}

/// 测试播种（part94 stale 臂钉专用，t-p126 返修 DEF-1/DEF-2）：向 [`QUERY_REPARSE`]
/// 入账一次指定成本的解析——`window_spent` 一击穿透预算且 `backoff = cost`（封顶
/// 4s），使窗口内后续 `decide` 稳定返回 `Stale`；仅测试构建可见。
#[cfg(test)]
pub(crate) fn seed_query_reparse_cost_for_test(cost: std::time::Duration) {
    let now = std::time::Instant::now();
    QUERY_REPARSE.with(|slot| {
        slot.borrow_mut()
            .get_or_insert_with(|| QueryReparseGuard::new(now))
            .record(now, cost);
    });
}

/// R-baidu3：注册代际计数器——`register_dom_callbacks` 每次（每 execute 重注册）递增。
/// 视图戳的 ABA 防御项：旧 epoch 的 dom_html Arc 释放后新 Arc 落到同地址时，
/// (ptr, count) 可能碰撞；epoch 项保证跨注册永不碰撞（见 `__zw_dom_view_stamp`）。
static REG_EPOCH: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// R-baidu3：mutations 队列 drain 代际——队列排空站点（渲染进程 js_worker、
/// webview user_actions、renderer page_scripts `apply_recorded_mutations` 等，
/// [`bump_mut_drain_gen`] 调用点为权威清单）时递增。drain ⇒ bump 是全视图缓存
/// 键（[`VIEW_DOC_CACHE`]/TAG_MEMO/TAGGED_ALL_CACHE/`__zw_dom_view_stamp`）的
/// 不变式前提：drain 后同批重新增长回旧 count 时 (ptr, count) 键会被误判为
/// 「只增长」/「精确命中」，没有 gen 项会把 pre-drain 视图端出（错视图）。
/// 未配对 view_gen 换代的 drain 站点（不推快照的排空路径）必须直接 bump 本代际。
///
/// 历史例外（PR #94 审查 D1 已收口）：`zero-webview` 文档换代曾对 `shared_mutations`
/// 就地 clear 且不 bump——视图缓存靠每次重注册装新 dom_html Arc 免疫，但任何只键
/// 队列的消费方（如 t8c HANDLE_TAG_MEMO）会水位失明（换页后 detached tagName 恒猜
/// DIV）。现 load_html 已改走 clear+bump 范式；队列消费方另备水位回缩守卫（见
/// [`HANDLE_TAG_MEMO`]）防未来同类的非配对截断。
pub static MUT_DRAIN_GEN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// mutations 队列 drain 站点调用（见 [`MUT_DRAIN_GEN`]）。
pub fn bump_mut_drain_gen() {
    MUT_DRAIN_GEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

// s143（html-semantics M2）：共享队列**已应用前缀长度**——webview `applied_mutations`
// 游标的桥侧镜像（thread_local，webview JS 线程私有）。查询视图的重放区间起点：
// 共享队列 append-only 全史 + 读回调基座「最新 cached_html」（R55/R348 每次注册换新
// Arc）组合下，重放 `[0..count)` 会把**已应用进基座**的 InsertAdjacentHtml 再插一次
//（uievents-compat 尾簇 13 的 id 去重只覆盖带 id 片段——WPT implicit-submission 的
// `<iframe><form>` 无 id 片段在 R348 重绑后的异步续延查询里双计：`__zw_query_all`
// 返 nth-child(2)+nth-child(4) 双份同 target 表单 → qSA 2 个 wrapper →
// form.submitButton 2 元素集合 vs event.submitter 单元素断言翻红）。重放自
// `applied` 起（基座已含 `[0..applied)` 的落地效果）；live_ok 同步只扫
// `[applied..count)` 的 pending 尾。发布点 = 共享队列注册站（run_page_scripts /
// execute_script_with_dom / dispatch_dom_event_inner / execute_dom_script 的 R348
// 重绑，发布 webview 游标值）；私有队列注册站发布 0（其 `[0..count)` 全为本脚本
// pending，重放自 0 起即正确）。游标仅在脚本间推进，且推进后必经重注册（新 Arc 键）
// 才再有查询——视图缓存 O(1)/链键无须加游标项。未发布的宿主（renderer 直连等）恒 0
// = 既有 `[0..count)` 语义，零行为变化。
thread_local! {
    static MUT_APPLIED_CURSOR: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// webview 共享队列注册站发布已应用前缀（私有队列注册站发布 0，见
/// [`MUT_APPLIED_CURSOR`]）。
pub fn publish_mut_applied_cursor(applied: usize) {
    MUT_APPLIED_CURSOR.with(|cursor| cursor.set(applied));
}

/// 读取当前已应用前缀游标（rect 桥 pending 判定消费：`queue.len() > cursor` 即存在
/// 未应用尾。未发布的宿主（renderer 直连等）恒 0，同 [`MUT_APPLIED_CURSOR`] 注）。
pub fn applied_mutations_cursor() -> usize {
    MUT_APPLIED_CURSOR.with(|cursor| cursor.get())
}

/// pending 样式 mutation 窗口是否非空（`queue.len() > applied_cursor`）。
pub fn pending_style_mutations_active(mutations_len: usize) -> bool {
    mutations_len > applied_mutations_cursor()
}

/// pending 视图现算 selector 的 scrollable overflow（scrollWidth/Height 真值面）。
/// 同 turn style mutation 后 render 快照尚未刷新时由 scroll overflow 回调调用；
/// 视图槽与 gCS/gBCR pending 臂同源，增量重放 pending 区间后现算布局并聚合。
pub fn pending_scroll_overflow_for_selector(
    html: &str,
    mutations: &[DomMutation],
    selector: &str,
) -> Option<(f32, f32)> {
    let style_version = mutations.len();
    let applied = applied_mutations_cursor().min(style_version);
    let drain_gen = MUT_DRAIN_GEN.load(std::sync::atomic::Ordering::Relaxed);
    let view_gen = DOM_VIEW_GEN.load(std::sync::atomic::Ordering::Relaxed);
    super::computed_style_cache::pending_view_selector_scroll_overflow(
        html,
        drain_gen,
        style_version,
        view_gen,
        applied,
        selector,
        |from| mutations[from.min(style_version)..].to_vec(),
    )
}

/// R358/R3243：dom_html 快照**就地换代**代际——快照写入点（renderer `SetDomSnapshot`
/// 的 `*snap = html`、webview user_actions 批末 `*dom_html.lock() = cached_html`、R348
/// 重绑刷新）调用 [`bump_dom_view_gen`]。快照 Arc 被回调闭包捕获（Box<dyn Fn> 不可达
/// ⇒ 无法换装新 Arc），内容更新只能就地写 ⇒ `(dom_arc, count)` 键对换代视而不见：
/// 换代后同 count 查询命中换代前解析的视图（R358 `children[0].id` 读到旧 span、
/// R3243 insertRow 行数取自旧视图）。代际项进全部宿主侧视图/备忘缓存键（视图文档、
/// TAG_MEMO、TAGGED_ALL_CACHE、NS_MEMO、`__zw_dom_view_stamp`），换代即整体失效。
pub static DOM_VIEW_GEN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// dom_html 快照就地写入站点调用（见 [`DOM_VIEW_GEN`]）。
pub fn bump_dom_view_gen() {
    DOM_VIEW_GEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

/// 泵量子刀（wptfyi-network，2026-12-26）：几何读旗——runner 探测泵按需渲染门。
/// `__zw_getBoundingClientRect` 宿主回调置位（shim gBCR/gCR/offset*/命中回退/
/// IO schedule/focus scroll 的共同几何汇点），webview `drain_async_callbacks`
/// 的逐拍 iframe 收集+全量重绘按本旗门控。sticky 不清零：首个几何读后恢复
/// 旧行为（读几何页面零变化），不读几何页面（CSP 纯 async 断言页）拍内零渲染。
/// 仅 webview 探测泵消费（浏览器 tab_worker / renderer 事件循环不走该入口）。
static GEOM_READ_PENDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// 几何读旗置位（`__zw_getBoundingClientRect` 回调入口调用）。
pub fn mark_geom_read_pending() {
    GEOM_READ_PENDING.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// 几何读旗读取（webview 探测泵 drain 门控侧调用）。
pub fn geom_read_pending() -> bool {
    GEOM_READ_PENDING.load(std::sync::atomic::Ordering::Relaxed)
}

/// 几何读旗复位——页边界调用（runner 每页入口）。sticky 旗跨页残留会以
/// 「前序页读几何→本页门恒开」形态把整轮后续页退回逐拍重绘（dir20-seg 判例：
/// from-initiator 前序 history 族读几何后本页 sw_poll med 57ms/拍 vs solo ~10ms）。
pub fn reset_geom_read_pending() {
    GEOM_READ_PENDING.store(false, std::sync::atomic::Ordering::Relaxed);
}

/// t-p126 S1c：worker 热查询回调的物化 memo 上下文——html `Arc` 指针 + 变更数 +
/// drain/view 两代计数 + 文档节点数指纹（S1d，见 [`UniqSelCtx`] 文档），与
/// TAGGED_ALL_CACHE 键同模式（同 token ⇒ `with_query_view_doc` 单条目视图缓存服务
/// 同一 Document 内容，memo 命中与重算逐值等价）。在 `with_query_view_doc` 闭包内
/// 调用（需视图 doc 读 `node_count`）。
fn uniq_sel_ctx(
    html: &Arc<Mutex<String>>,
    _m: &Arc<Mutex<Vec<DomMutation>>>,
    doc: &zero_dom::Document,
    served_stale: bool,
) -> UniqSelCtx {
    // 刀127：token = (html Arc 指针, doc 实例号, drain/view 代, 内容代际)——
    // 队列长度/slab 总数退出键域（逐变异翻新曾致唯一性索引逐查询 O(n) 重建，
    // 见 [`UniqSelCtx`] 文档）；内容代际由 zero-dom 失效契约精确 bump。
    let (html_ptr, doc_instance, drain_gen, view_gen, doc_rev) = (
        Arc::as_ptr(html) as usize,
        doc.instance_id(),
        MUT_DRAIN_GEN.load(Ordering::Relaxed) as u64,
        DOM_VIEW_GEN.load(Ordering::Relaxed) as u64,
        doc.content_rev(),
    );
    // stale 服务走隔离键域（t-p126 返修 DEF-1，见 [`UniqSelCtx`] 文档）。
    if served_stale {
        UniqSelCtx::new_stale_served(html_ptr, doc_instance, drain_gen, view_gen, doc_rev)
    } else {
        UniqSelCtx::new(html_ptr, doc_instance, drain_gen, view_gen, doc_rev)
    }
}

thread_local! {
    /// 刀k407（wptfyi-html）：sel 域 `removeAttribute('id')` 的**旧 id 值**提示表
    /// （selector → 移除前值；shim `_k405RmId` 捕获，`__zw_note_id_removal` 同步
    /// 登记）。消费点＝[`apply_dom_mutations_full`] 的 `RemoveAttr{id}` 臂——journal
    /// 以**位置 selector**（apply-ack 时点冻结键，如 `html:1>body:2>div:13`）寻址，
    /// 同 turn 结构性移动（popover.remove+appendChild）使 apply 时刻解析 miss 或
    /// 误中无 id 占位节点 → `doc.remove_attribute` 未达 → id_map 条目永生（host
    /// byId 索引 stale，qSA('#id') ghost——C 病根链第 4 层）。提示值让 apply 侧在
    /// 寻址破损时**按值** sweep id_map 残余 carrier，与 part05/overrides/pending
    /// 三层同语义（值域对账不受位置漂移影响）。
    ///
    /// **thread_local 归属**：shim 回调与 journal apply 在同一 `&mut self` 调用栈
    /// （`execute_script_with_dom` / `apply_pending_shared_mutations` 同线程顺序执
    /// 行；`Document` 非 Send 边界同 VIEW_DOC_CACHE），登记与消费天然同线程。
    /// **apply 尾清残留**（[`clear_removed_id_hints`]，两步路径 structure/styles
    /// 分批各自收尾）：attr op 恒落 structure 子批、先于 styles 子批消费——残留
    /// 只可能是「journal 条目被门禁丢弃」的孤儿，跨批滞留会误伤后续同 selector
    /// 的 miss sweep，批尾清空即边界。
    static REMOVED_ID_HINTS: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new());
}

thread_local! {
    /// 刀k407：快照/重放深度门——[`apply_dom_mutations`] 包装器（throwaway doc
    /// 重放：视图重建 callbacks:439、pending 查询 helpers、`apply_mutations_to_html*`
    /// 镜像 apply、测试）内的 `apply_dom_mutations_full` 不得消费/批尾清 hint 表：
    /// 这类 apply 可发生在脚本执行中途（qSA → 视图重建），中途消费会把 live journal
    /// apply 的对账输入偷走（live 臂 miss → sweep 缺席 → ghost 残留）。live 路径
    ///（pipeline `render_with_dom_mutations{,_persistent}` 直驱 full）不经包装器，
    /// 深度恒 0。嵌套安全（深度计数）。
    static REMOVED_ID_REPLAY_DEPTH: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// 重放深度 +1（[`apply_dom_mutations`] 包装器进入时；调用方负责配对退出）。
pub(crate) fn removed_id_replay_enter() {
    REMOVED_ID_REPLAY_DEPTH.with(|d| d.set(d.get().saturating_add(1)));
}

/// 重放深度 −1（配对 [`removed_id_replay_enter`]；下溢饱和为 0 防御）。
pub(crate) fn removed_id_replay_exit() {
    REMOVED_ID_REPLAY_DEPTH.with(|d| d.set(d.get().saturating_sub(1)));
}

/// 是否处于快照/重放 apply 上下文（live apply 臂批尾清口的门）。
pub(crate) fn removed_id_replay_in_flight() -> bool {
    REMOVED_ID_REPLAY_DEPTH.with(|d| d.get() > 0)
}

/// 取走（pop）某 selector 的旧 id 值提示——**定位成功**（命中节点携带旧值）时的
/// 精确消费；寻址破损面不走本函数（先 peek 判向，破损即 drain 全域——pop 在前
/// 会把值从表里吃掉使后续 drain 排空，K407 钉测实证）。
/// 重放上下文恒 None（重放不得偷走 live 对账输入，见 [`REMOVED_ID_REPLAY_DEPTH`]）。
pub(crate) fn pop_removed_id_hint(selector: &str) -> Option<String> {
    if removed_id_replay_in_flight() {
        return None;
    }
    REMOVED_ID_HINTS.with(|t| t.borrow_mut().remove(selector))
}

/// 非消费读取某 selector 的旧 id 值提示（`RemoveAttr{id}` 臂判向用：命中节点携带
/// 该值＝定位成功走 pop 直摘；不携带＝寻址破损走 drain 全域）。重放上下文恒 None。
pub(crate) fn peek_removed_id_hint(selector: &str) -> Option<String> {
    if removed_id_replay_in_flight() {
        return None;
    }
    REMOVED_ID_HINTS.with(|t| t.borrow().get(selector).cloned())
}

/// 排空提示表并返回**去重值集**——`RemoveAttr{id}` 寻址破损（miss/误中他节点）
/// 或 live apply 批尾的全域对账输入。值域而非 selector 键配对是刻意的：戳记
/// SetAttr 与清理 RemoveAttr 可经不同 proxy 落 journal（冻结 selector 互异——
/// K407 fix2 实测 div:13 miss 条目零同键 hint，值域 'popover-id' 恒同），同批
/// pending 提示值集＝页面正在拆除的 id 全集，carrier 即 ghost 域。
/// 重放上下文恒空（同 [`pop_removed_id_hint`]）。
pub(crate) fn drain_removed_id_hints() -> Vec<String> {
    if removed_id_replay_in_flight() {
        return Vec::new();
    }
    REMOVED_ID_HINTS.with(|t| {
        let mut map = t.borrow_mut();
        let mut values: Vec<String> = Vec::with_capacity(map.len());
        for v in map.values() {
            if !values.contains(v) {
                values.push(v.clone());
            }
        }
        map.clear();
        values
    })
}

/// 清空提示表残留（镜像 drain 收口——throwaway doc 不 sweep，只防跨页滞留）。
pub(crate) fn clear_removed_id_hints() {
    REMOVED_ID_HINTS.with(|t| t.borrow_mut().clear());
}

/// 测试播种（k407 值域对账钉专用）：直填 [`REMOVED_ID_HINTS`]，绕过 sandbox 回调
/// 注册（apply 层单测无 V8 面）。仅测试构建可见。
#[cfg(test)]
pub(crate) fn note_removed_id_hint_for_test(selector: &str, value: &str) {
    REMOVED_ID_HINTS.with(|t| {
        t.borrow_mut().insert(selector.to_string(), value.to_string());
    });
}

/// 向 V8 sandbox 注册全部 `__zw_*` DOM 桥接回调。
///
/// 将 [`generate_js_dom_shim`] 产生的 JS shim 与宿主侧 [`DomMutation`] 收集器连接：
/// JS 侧 `document.querySelector`/`setAttribute`/`createElement` 等操作经
/// `__zw_*` 扁平回调翻译为 `DomMutation`，推入共享 `mutations` 向量；查询类回调
/// （`__zw_get_attr`/`__zw_get_text`/`__zw_query_*`）则从 `dom_html` 快照读取。
///
/// `dom_html` / `page_url` 用 `Arc<Mutex<String>>` 共享，使宿主能在脚本执行前
/// 经 [`V8Sandbox::execute`] 切换快照（与 browser/renderer/reftest 三处共用一致语义）。
///
/// 该函数从 renderer/browser 两个 JS worker 中抽取为共享实现，避免第三份拷贝
/// （reftest harness 也复用，见 `tests/wpt-runner`）。
pub fn register_dom_callbacks(
    sandbox: &mut dyn Sandbox,
    mutations: &Arc<std::sync::Mutex<Vec<DomMutation>>>,
    dom_html: &Arc<std::sync::Mutex<String>>,
    page_url: &Arc<std::sync::Mutex<String>>,
    canvas_registry: &Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>>,
    rect_snapshot_opt: Option<&crate::rect_bridge::LayoutRectSnapshot>,
) {
    // E14：注册装新快照/新沙箱 → 清 getComputedStyle per-generation TLS 槽（旧代际
    // 一律不复用；覆盖 webview 文档换代就地 clear 不 bump MUT_DRAIN_GEN 的例外与
    // 同线程先后多沙箱隔离，见 computed_style_cache 模块注释）。
    crate::js_dom_bridge::clear_generation_cache();
    // WAAPI JS 动画注册表随代际槽同生命周期（导航/新 WebView 装新快照，旧页
    // 动画不跨文档泄漏；同页多次注册不清——动画跨 execute/timer 存活语义）。
    crate::js_dom_bridge::js_anim_registry::clear_all();
    // CSS Transition 同步读注册表同生命周期（wptfyi-css Transition 通道刀，2026-11-16）
    // ——导航/新 WebView 装新快照清表，旧页过渡不跨文档泄漏。
    crate::js_dom_bridge::transition_registry::clear_all();
    // CSS Animations 声明式同步读注册表同生命周期（刀 E）——同清表约束；注意
    // keyframes registry 在 CLOCK 内，同点清零（新页 stylesheet 重建重喂）。
    crate::js_dom_bridge::cssa_registry::clear_all();
    // CSS.registerProperty 运行时注册表同生命周期（css-properties-values-api-1 刀，
    // 2026-11-17）——文档作用域注册（spec §register-a-custom-property），旧页注册
    // 不跨导航泄漏。
    crate::js_dom_bridge::registered_properties::clear_all();
    // 刀k233（wptfyi-html）：收养四表清空**不挂本函数**——register_dom_callbacks 在
    // run_page_scripts / execute_script_with_dom / dispatch_event 各自触发（每 execute/
    // 事件泵 tick 反复进入），而收养表是 per-page 状态（页面内必须存活）；清空挂
    // webview 文档换代站点（与 reset_sticky_query 同点）。本表残跨页会把新页同串
    // 位置章误归一旧页冻结章（fresh 反查错发旧页坐标）——由文档换代清空兜住。
    // k285：style-system JS 注册镜像桥同生命周期清空（与上方注册表
    // clear_all 成对——旧页注册不跨导航泄漏，compute 期注册视图同步归零）。
    zero_style_system::clear_js_registered_properties();
    // js-dom M3 R100：handle 计数器改 thread-local 单调持久——旧版每次
    // `register_dom_callbacks`（run_page_scripts / execute_script_with_dom / dispatch_event
    // 各自注册）都从 0 重启，跨注册的 `__zw_create_element` 返回碰撞的 `__n0`——
    // `_wrapHandle` 经 `_proxyCache['@__n0']` 返回**旧元素 proxy**，后续 execute 中
    // 恢复的异步框架链（lit performUpdate 的 awaited continuation 在 execute 的
    // microtask checkpoint 处恢复）新建的节点错挂到旧 registry 条目（lit e2e 首渲染
    // 插值丢失实证：p-text "Hello, !" 缺 `${name}`）。单调计数保证 handle 名在页面
    // 生命周期内唯一（导航换页由 `__zw_reset_form_state` 侧 JS 态负责，host 侧计数
    // 复用无害——旧页 handle 不再被引用）。
    // R57（FV M3）：查询视图缓存（同一 execute 内共享——dom_html Arc + 队列同源）。

    // js-dom M4 R55：注册即 dom_html 换代（dispatch_event 每次重注册拿最新 cached_html 的快照
    // Arc）→ JS 侧基底缓存全量失效（childNodes `_zwChildBaseCache` / sibling `_zwSiblingBaseCache`，
    // part05/part04）。幂等 no-op 脚本（函数不存在时静默——shim 未装的首注册先于 shim 执行，
    // 此时尚无缓存可失效）。
    let _ = sandbox.execute(
        "if (typeof _zwChildBaseInvalidateAll === 'function') _zwChildBaseInvalidateAll();\
         if (typeof _zwSiblingBaseInvalidateAll === 'function') _zwSiblingBaseInvalidateAll();",
    );

    let url = Arc::clone(page_url);
    sandbox.register_callback(
        "__zw_get_page_url",
        Box::new(move |_args| url.lock().unwrap_or_else(|e| e.into_inner()).clone()),
    );

    // M2-S4P3（navigation-compat）：同文档导航的 host page_url 同步 setter——shim
    // `_zwSyncDocUrl` 在内存 URL 变更 chokepoint 调用（hash-setter/href/pushState 等），
    // 使 `__zw_get_page_url` 消费面（navigateerror filename / referrer / location fallback）
    // 与 shim location.href 一致（含空 fragment 形如 `page#`——WPT
    // navigation-back-same-document-preventDefault「e.filename === location.href」）。
    let set_url = Arc::clone(page_url);
    sandbox.register_callback(
        "__zw_set_page_url",
        Box::new(move |args: &[String]| {
            if let Some(u) = args.first() {
                *set_url.lock().unwrap_or_else(|e| e.into_inner()) = u.clone();
            }
            String::new()
        }),
    );

    // s151（html-semantics M2 切片 151）：headless 通道 `document.compatMode` 真值化——
    // 此前 shim 常量 'CSS1Compat' 遮蔽解析期 doctype 判定（part06 回落形态），quirks
    // 语料的 CSS 适配色判定（link-style-error-quirks 判式 `compatMode === 'CSS1Compat'`
    // 宽容分支）与 scrollingElement 语义面拿不到真值。经 live Document `quirks_mode`
    // 求值（dom_bindings native_compat_mode_getter 同源）：Quirks → "BackCompat"，
    // NoQuirks / LimitedQuirks → "CSS1Compat"。DOM 源缺席（裸 sandbox 管路测试）回落
    // CSS1Compat（与 shim getter 的桥缺席回落同口径）。
    // https://html.spec.whatwg.org/multipage/dom.html#dom-document-compatmode
    sandbox.register_callback("__zw_get_compat_mode", compat_mode_callback());

    // `performance.now()`——DOMHighResTimeStamp（ms，单调时钟，自 time origin 起，子毫秒精度）。
    // analytics / 动画计时 / rAF timestamp 高频查询。time origin = 回调注册时刻（页面/脚本启动近似），
    // 回调返 elapsed ms（f64 串）。Instant 单调且 Send+Sync，闭包仅借 &origin 故为 Fn。
    // js-dom M4 R138：origin 提为线程本地共享（`shared_perf_origin`）——native Event.timeStamp
    //（dom_bindings event.rs `perf_now_ms`）此前用**自有 origin**（首次构造 Event 时 Instant::now），
    // 与 performance.now() 的 origin 独立 → WPT Event-timestamp-high-resolution 断言
    // `ev.timeStamp >= before = performance.now()` 恒 false（native timeStamp 从更晚的 origin
    // 起算，数值远小）。共享 origin 后两钟同源（spec「same time origin as performance.now()」）。
    let perf_origin = shared_perf_origin();
    sandbox.register_callback(
        "__zw_performance_now",
        Box::new(move |_args| format!("{}", perf_origin.elapsed().as_secs_f64() * 1000.0)),
    );

    // `console.*` 桥接（R3256，Console Standard）——page console.log/info/warn/error/debug/trace/dir/dirxml/table
    // 经 shim `_zwConsoleEmit` 序列化 args 后调本回调，转发到宿主 `tracing` 日志（便于排障 + WPT console 断言
    // 可见）。level→tracing 宏映射：error→error / warn→warn / (info,log,table)→info / 其余→debug。返空串
    //（shim 不读返值）。失败不 panic（best-effort，console 不应阻断页面）。
    sandbox.register_callback(
        "__zw_console_log",
        Box::new(|args: &[String]| -> String {
            let level = args.first().map(String::as_str).unwrap_or("log");
            let msg = args.get(1).map(String::as_str).unwrap_or("");
            match level {
                "error" => tracing::error!("[console] {msg}"),
                "warn" => tracing::warn!("[console] {msg}"),
                "info" | "log" | "table" => tracing::info!("[console] {msg}"),
                _ => tracing::debug!("[console.{level}] {msg}"),
            }
            String::new()
        }),
    );

    // `new URL(url, base)`——WHATWG URL 解析（protocol/host/hostname/port/pathname/search/hash/origin/
    // href）。location.href 操纵 / fetch 相对 URL / 链接解析高频。委托 [`parse_url_to_json`]（spec-correct
    // via `url` crate）；解析失败返空串（shim 抛 TypeError，spec 一致）。
    sandbox.register_callback(
        "__zw_parse_url",
        Box::new(|args: &[String]| -> String {
            let input = args.first().map(String::as_str).unwrap_or("");
            let base = args.get(1).map(String::as_str);
            parse_url_to_json(input, base)
        }),
    );

    // URL 属性 setter——组件可写（protocol/host/hostname/port/pathname/search/hash/username/password/
    // href）。委托 [`set_url_part`]（spec-correct via `url` crate 的 Url setters）；失败返空串（shim 抛
    // TypeError，spec）。`__zw_parse_url` 已注册时本回调方有意义（shim URL setter 依赖两者）。
    sandbox.register_callback(
        "__zw_set_url_part",
        Box::new(|args: &[String]| -> String {
            let prev = args.first().map(String::as_str).unwrap_or("");
            let part = args.get(1).map(String::as_str).unwrap_or("");
            let value = args.get(2).map(String::as_str).unwrap_or("");
            set_url_part(prev, part, value)
        }),
    );

    // `window.matchMedia(query)`——响应式设计 / viewport 查询高频。委托 [`match_media_to_json`]（spec-correct
    // via `zero_css_parser::media_query`，含 min/max-width/height、orientation、prefers-color-scheme）。
    // JS 侧传 query + viewport 宽高（innerWidth/innerHeight）；返 `{"matches","media"}` JSON。
    sandbox.register_callback(
        "__zw_match_media",
        Box::new(|args: &[String]| -> String {
            let query = args.first().map(String::as_str).unwrap_or("");
            let width = args.get(1).and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0);
            let height = args.get(2).and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0);
            match_media_to_json(query, width, height)
        }),
    );

    // `CSS.supports(prop, val?)`——CSS 特性检测（modern progressive enhancement 高频）。委托 [`css_supports`]
    //（known-property gate + apply_property_value_with_quirks；两参声明 / 单参条件 not/括号/声明）。
    // 返 "1"/"0"（shim 转 bool）。
    sandbox.register_callback(
        "__zw_css_supports",
        Box::new(|args: &[String]| -> String {
            let prop = args.first().map(String::as_str).unwrap_or("");
            let value = args.get(1).map(String::as_str);
            if css_supports(prop, value) {
                "1".into()
            } else {
                "0".into()
            }
        }),
    );

    // js-dom R150（M4）：`__zw_getBoundingClientRect(selector)`——进程内 gBCR。rect 从
    // 共享 layout snapshot（webview render 后刷新的 `LayoutRectSnapshot`，注册方传入）
    // 读取；selector→NodeId 经 LIVE_QUERY_DOC（live doc 优先，回落查询快照 re-parse）。
    // 多进程路径的 renderer js_worker 自带 rect_bridge 版注册（同回调名，先注册者生效
    // ——进程内 webview 不走 renderer，无冲突）。返 "x,y,w,h"；miss → 空串（shim 回落零 rect）。
    let rect_snapshot = rect_snapshot_opt
        .cloned()
        .unwrap_or_else(|| std::sync::Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())));
    let rs_html = Arc::clone(dom_html);
    let rs_mut = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_getBoundingClientRect",
        Box::new(move |args: &[String]| -> String {
            // 泵量子刀：几何读旗（见 [`GEOM_READ_PENDING`]——runner 探测泵按需渲染
            // 门的置位点，sticky 不清零）。
            mark_geom_read_pending();
            let sel = args.first().map(String::as_str).unwrap_or("");
            if sel.is_empty() {
                return String::new();
            }
            // 刀k519 W2（wptfyi-dom shadow-dom caretPositionFromPoint）：path 身份
            // （`@p:<stepsJson>`——shadow 穿越 parser 产物，shim `__zwK505DeriveSel`
            // climb 遇 SR 边界产出，见 part01 同刀注）。pending 窗口内走视图槽现算
            //（[`computed_style_cache::pending_view_path_rect`]——s423 同门形，视图
            // doc 含 shadow 森林，'s' 段入根）；drain 后走 live doc / 查询视图 walk +
            // 渲染后快照 rect（与 selector 臂同几何源）。守卫（img/CV 排除、代际键
            // 互验）在臂内。双臂皆 miss 返空串 = 旧行为零回归。
            // https://drafts.csswg.org/cssom-view/#ref-for-getboundingclientrect
            if let Some(steps_json) = sel.strip_prefix("@p:") {
                let style_version = rs_mut.lock().map(|l| l.len()).unwrap_or(0);
                let applied_cursor = MUT_APPLIED_CURSOR.with(|cursor| cursor.get()).min(style_version);
                let showing_stale = super::computed_style_cache::runner_showing_rect_face_stale();
                if style_version > applied_cursor || showing_stale {
                    let html_guard = rs_html.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some((x, y, w, h)) = super::computed_style_cache::pending_view_path_rect(
                        &html_guard,
                        MUT_DRAIN_GEN.load(Ordering::Relaxed),
                        style_version,
                        DOM_VIEW_GEN.load(Ordering::Relaxed),
                        applied_cursor,
                        steps_json,
                        |from| {
                            let g = rs_mut.lock().unwrap_or_else(|e| e.into_inner());
                            g[from.min(g.len())..].to_vec()
                        },
                    ) {
                        return format!("{x},{y},{w},{h}");
                    }
                }
                let node_id = LIVE_QUERY_DOC.with(|slot| {
            if std::env::var("ZW_SUBTREE_HASH_TRACE").is_ok() {
                eprintln!("[k229-chain] pending-arm MISS → generation path sel={}", sel);
            }
            if std::env::var("ZW_SUBTREE_HASH_TRACE").is_ok() {
                eprintln!("[k229-chain] pending-arm MISS → generation path sel={}", sel);
            }
                    slot.borrow()
                        .as_ref()
                        .and_then(|rc| rc.try_borrow().ok())
                        .and_then(|doc| {
                            super::computed_style_cache::walk_view_path(&doc, steps_json)
                                .map(crate::hit_test::node_id_to_u64)
                        })
                });
                let node_id = match node_id {
                    Some(id) => Some(id),
                    None => with_query_view_doc(&rs_html, &rs_mut, |doc, _| {
                        super::computed_style_cache::walk_view_path(doc, steps_json)
                            .map(crate::hit_test::node_id_to_u64)
                    }),
                };
                if let Some(nid) = node_id {
                    let hit = rect_snapshot
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .get(&nid)
                        .map(|(x, y, w, h)| format!("{x},{y},{w},{h}"));
                    if let Some(out) = hit {
                        return out;
                    }
                }
                return String::new();
            }
            // s421：handle 身份（`__n{n}` 裸 handle——createElement 产物，s395
            // `_zwRectIdent` 无 id 动态元素恒落此）pending 臂。load/async 事件经
            // `_defer` 于同 turn 派发（先于宿主 apply+重渲染），动态元素在事件
            // handler 里的 offsetWidth/getBoundingClientRect 此前恒 0（快照无该
            // 元素 rect；CSSOM View：rect 读须先 update the style and layout
            // steps）——pending 窗口内经 handle 视图（基座重放 pending 区间）现算
            // 布局取真几何（[`computed_style_cache::pending_view_handle_rect`]）。
            // drain 后不解析（跨批 handle 返 None 回落空串 = 旧行为）——s284
            // clone-img attr 期望面雷区刻意不点亮：drain 后 img 几何仍由 selector
            // 路径快照承载，本臂只在 pending 窗口生效。
            // https://drafts.csswg.org/cssom-view/#ref-for-getboundingclientrect
            if sel.starts_with("__n") {
                let snap_guard = rs_html.lock().unwrap_or_else(|e| e.into_inner());
                let mlist_guard = rs_mut.lock().unwrap_or_else(|e| e.into_inner());
                let style_version = mlist_guard.len();
                let drain_gen = MUT_DRAIN_GEN.load(Ordering::Relaxed);
                let view_gen = DOM_VIEW_GEN.load(Ordering::Relaxed);
                let applied = MUT_APPLIED_CURSOR.with(|cursor| cursor.get()).min(style_version);
                if style_version > applied
                    && let Some((x, y, w, h)) = super::computed_style_cache::pending_view_handle_rect(
                        &snap_guard,
                        drain_gen,
                        style_version,
                        view_gen,
                        applied,
                        sel,
                        || (*mlist_guard).clone(),
                    )
                {
                    return format!("{x},{y},{w},{h}");
                }
                // 刀k512 C 组：drain 后 stale 视图回落（shadow-internal 身份回收，
                // 见 handle_view_stale_rect 注——范围门/img/CV 排除在函数内）。None
                // = 旧行为空串零回归。
                if let Some((x, y, w, h)) = super::computed_style_cache::handle_view_stale_rect(sel) {
                    return format!("{x},{y},{w},{h}");
                }
                return String::new();
            }
            // s423：selector 身份 pending 臂——mutation pending 窗口（队列长 > applied
            // 游标）内，基座既有元素的 rect 走有效视图现算布局（
            // [`computed_style_cache::pending_view_selector_rect`]）。CSSOM View：rect
            // 读须先 update the style and layout steps——旧 selector 路径只读渲染后
            // 快照，testharness 单脚本 turn 内 `el.style.X = v` → 同 turn
            // offsetWidth/offsetLeft/gBCR 全体读到写前几何（css-anchor-position
            // position-area 族 ~190F 根因：write→read 同 turn，drain 只在 execute_script
            // 尾）。miss 回落快照旧行为（零回归）。
            // k229：门全开——pending 窗口非空即走视图现算（族别限制撤除）。沿革：
            // s423 原门收窄 inline style 族（等值性当时无实证，保守不扩大暴露面）；
            // k229 判别链实证逐级放宽——attr 族（classList/dataset 收敛 SetAttr/
            // RemoveAttr 变体，k229-arm-probe：纯 class 窗读链全 50）仍被
            // checkLayout 页真形关死（`cloneNode(true)`＋`after()` 结构变更与
            // class/dataset 混窗——011 script 序 clone → class → dataset → after
            // → 读）。全开依据：视图重放走与 drain **同一权威 applier**
            // （`apply_dom_mutations_full`，bug 同源非近似），D2 无门臂全族重放
            // 生产先例在册（insets 语料动态元素群）；窗口空（drain 后）回落快照
            // 旧行为零扰动。P2F 风险（重放失配页伪翻）交电池账本仲裁。
            // len 直读免大队列 clone——仅 pending 窗口内才 clone 重放。
            // https://drafts.csswg.org/cssom-view/#ref-for-getboundingclientrect
            let style_version = rs_mut.lock().map(|l| l.len()).unwrap_or(0);
            let applied_cursor = MUT_APPLIED_CURSOR.with(|cursor| cursor.get()).min(style_version);
            let style_family_only = style_version > applied_cursor;
            // 刀k215：showing 快照滞后面——无 DOM mutation 的 popover show/hide，
            // pending 窗口恒空（style_family_only false），showing 态只在 shim 栈；
            // 门开走视图现算（视图 doc 经 ensure_handle_view_slot 注入 runner
            // showing 集），showPopover 同 turn 的 gBCR 读到开态几何。webview
            // `refresh_runtime_state` 后门关（mark_runner_showing_snapshot_synced
            // ——快照恢复权威）。
            let showing_stale = super::computed_style_cache::runner_showing_rect_face_stale();
            if style_family_only || showing_stale {
            if std::env::var("ZW_SUBTREE_HASH_TRACE").is_ok() {
                eprintln!("[k229-chain] s423-arm enter: style_version={} applied={} family_only={} showing_stale={} sel={}",
                    style_version, applied_cursor, style_family_only, showing_stale, sel);
            }
            if std::env::var("ZW_SUBTREE_HASH_TRACE").is_ok() {
                eprintln!("[k229-chain] s423-arm enter: style_version={} applied={} family_only={} showing_stale={} sel={}",
                    style_version, applied_cursor, style_family_only, showing_stale, sel);
            }
                let html_guard = rs_html.lock().unwrap_or_else(|e| e.into_inner());
                if let Some((x, y, w, h)) = super::computed_style_cache::pending_view_selector_rect(
                    &html_guard,
                    MUT_DRAIN_GEN.load(Ordering::Relaxed),
                    style_version,
                    DOM_VIEW_GEN.load(Ordering::Relaxed),
                    applied_cursor,
                    sel,
                    |from| {
                        let g = rs_mut.lock().unwrap_or_else(|e| e.into_inner());
                        g[from.min(g.len())..].to_vec()
                    },
                    // gCS 通道无 renderer 快照解析节点——身份传递面仅 rect 桥启用
                    None,
                ) {
                                    if std::env::var("ZW_SUBTREE_HASH_TRACE").is_ok() {
                    eprintln!("[k229-chain] pending-arm HIT sel={} rect={},{},{},{}", sel, x, y, w, h);
                }
                if std::env::var("ZW_SUBTREE_HASH_TRACE").is_ok() {
                    eprintln!("[k229-chain] pending-arm HIT sel={} rect={},{},{},{}", sel, x, y, w, h);
                }
return format!("{x},{y},{w},{h}");
                }
            }
            // selector → NodeId：live doc 优先（进程内 webview 常驻发布），
            // miss 回落查询快照 re-parse（与 __zw_query_match 同源逻辑）。
            // 刀k512 C 组：两臂 find_by_selector 后接 shadow 穿透（
            // find_by_selector_piercing——shadow-internal '#id' 身份的文档级封装
            // 门 miss 回收；身份通道内部寻址，接口封装语义不变）。
            let node_id = LIVE_QUERY_DOC.with(|slot| {
                slot.borrow()
                    .as_ref()
                    .and_then(|rc| rc.try_borrow().ok())
                    .and_then(|doc| {
                        crate::js_dom_bridge::find_by_selector_piercing(&doc, sel).map(crate::hit_test::node_id_to_u64)
                    })
            });
            let node_id = match node_id {
                Some(id) => id,
                None => {
                    let hit = with_query_view_doc(&rs_html, &rs_mut, |doc, _| {
                        crate::js_dom_bridge::find_by_selector_piercing(doc, sel).map(crate::hit_test::node_id_to_u64)
                    });
                    match hit {
                        Some(id) => id,
                        None => {
                            // D2（CSSOM-INSETS-USEDECHO 刀，2026-11-22）：双路径解析
                            // 皆 miss + pending 窗口 → handle 视图现算 rect（
                            // [`computed_style_cache::pending_view_selector_rect`]，不
                            // 带 style_family_only 门）。本臂只服务「无处解析」人群——
                            // 动态构建元素（insets 语料页面 DOM 全为 createElement 产
                            // 物）渲染快照/live doc/查询视图皆无从承载，旧行为空串 →
                            // shim 本地 definite 兜底/0；快照在册元素（含
                            // css-anchor-position 陈旧读伪通过群）走上方命中面/既有
                            // s423 门，零扰动。img 面由 [`pending_view_selector_rect`]
                            // 内 s437 排除（s284 雷区保形）；drain 后窗口门关闭回落空
                            // 串旧行为。
                            // https://drafts.csswg.org/cssom-view/#ref-for-getboundingclientrect
                            let style_version = rs_mut.lock().map(|l| l.len()).unwrap_or(0);
                            let applied_cursor = MUT_APPLIED_CURSOR.with(|cursor| cursor.get()).min(style_version);
                            if style_version > applied_cursor {
                                let html_guard = rs_html.lock().unwrap_or_else(|e| e.into_inner());
                                if let Some((x, y, w, h)) = super::computed_style_cache::pending_view_selector_rect(
                                    &html_guard,
                                    MUT_DRAIN_GEN.load(Ordering::Relaxed),
                                    style_version,
                                    DOM_VIEW_GEN.load(Ordering::Relaxed),
                                    applied_cursor,
                                    sel,
                                    |from| {
                                        let g = rs_mut.lock().unwrap_or_else(|e| e.into_inner());
                                        g[from.min(g.len())..].to_vec()
                                    },
                                    None,
                                ) {
                                    return format!("{x},{y},{w},{h}");
                                }
                            }
                            return String::new();
                        }
                    }
                }
            };
            let snap_hit = {
                let map = rect_snapshot.lock().unwrap_or_else(|e| e.into_inner());
                map.get(&node_id).map(|(x, y, w, h)| format!("{x},{y},{w},{h}"))
            };
            if let Some(out) = snap_hit {
                return out;
            }
            String::new()
        }),
    );

    // d56r（input-events ①(b) 刀，2026-11-19）：`__zw_node_id(key)`——key→NodeId 桥，
    // shim 监听器注册/派发面的节点 id 桶调和用（part04 元素臂双写、part03
    // `_dispatchToListeners` 合并，见该两处 d56r 注记）。key 与 `_elKey` 产物同形：
    // sel 串——canonical 串与原始查询串同为该节点的引擎可反查定位串（d56 轮定谳：
    // 两族 wrapper 同指一节点）。解析与 gBCR 同源：LIVE_QUERY_DOC 优先、miss 回落
    // 查询快照 re-parse；handle 键（'@' 前缀）不解析（detach 世界无双写需求，返空串
    // = 注册面不双写、派发面不合并，零行为变化）。未命中返空串。
    let nid_html = Arc::clone(dom_html);
    let nid_mut = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_node_id",
        Box::new(move |args: &[String]| -> String {
            let key = args.first().map(String::as_str).unwrap_or("");
            if key.is_empty() || key.starts_with('@') {
                return String::new();
            }
            let node_id = LIVE_QUERY_DOC.with(|slot| {
                slot.borrow()
                    .as_ref()
                    .and_then(|rc| rc.try_borrow().ok())
                    .and_then(|doc| {
                        crate::js_dom_bridge::find_by_selector(&doc, key).map(crate::hit_test::node_id_to_u64)
                    })
            });
            let node_id = match node_id {
                Some(id) => id,
                None => {
                    let hit = with_query_view_doc(&nid_html, &nid_mut, |doc, _| {
                        crate::js_dom_bridge::find_by_selector(doc, key).map(crate::hit_test::node_id_to_u64)
                    });
                    match hit {
                        Some(id) => id,
                        None => return String::new(),
                    }
                }
            };
            node_id.to_string()
        }),
    );

    // s284（html-semantics M2）：handle→selector 正置表查询——img 机具 shim 侧
    //（lazy 视口判定 / being-rendered / sizes auto 臂）对 script 创建 img
    //（identity = handle `__n{n}`）自解析 identity 后走既有 selector 面 rect
    // 查询。刻意不并入 `__zw_getBoundingClientRect`：该回调是全 shim 共享
    // 面（s283 IDL rendered 臂等），全局点亮会让 clone img 的真实 rect 泄入
    // attr 期望面（naturalWidth 族 30 行 REGRESSED，勘根 2026-11-04）——
    // 渲染缺口（density 校正/SVG 纵横比填充）归 rendering 域，此回调把
    // 解析面收窄到 img 机具调用点。未命中返空串。
    sandbox.register_callback(
        "__zw_resolve_handle_selector",
        Box::new(move |args: &[String]| -> String {
            let handle = args.first().map(String::as_str).unwrap_or("");
            if handle.is_empty() {
                return String::new();
            }
            let map = sel_handle_map_snapshot();
            let m = map.lock().unwrap_or_else(|e| e.into_inner());
            m.get(handle).cloned().unwrap_or_default()
        }),
    );

    let html = Arc::clone(dom_html);
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_query_match",
        Box::new(move |args| {
            let sel = args.first().map(String::from).unwrap_or_default();
            with_query_view_doc(&html, &m, |doc, served_stale| {
                let ctx = uniq_sel_ctx(&html, &m, doc, served_stale);
                query_match_selector_doc_cached(doc, ctx, &sel)
            })
        }),
    );

    // 刀121b（wptfyi-dom s10k141 续）：SIH stale 过滤**变体**回调。刀121 曾把过
    // 滤直接接进 `__zw_query_match`，r155 红测定谳其价值前提是「新代可回退」：
    // plain SetInnerHtml 生产方＝setter/replaceChildren 管道（恒登记 `_ihAdded`/
    // `_zwSelPendingParent` 本地视图），journal 直接埋入的宿主 harness 态无回退
    // 面，过滤造「活元素不可查询」洞。shim 侧按 setter 旗标 `__zwSihLocalView`
    // 分派（part06 document.querySelector/querySelectorAll 注记）——本回调只在
    // 旗标 on 时被调用；`__zw_query_match` 本体与内部调用方（canonical 解析/
    // TreeWalker body 解析/枚举面）恒原语义零变化。
    let html = Arc::clone(dom_html);
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_query_match_sih",
        Box::new(move |args| {
            let sel = args.first().map(String::from).unwrap_or_default();
            with_query_view_doc(&html, &m, |doc, served_stale| {
                let ctx = uniq_sel_ctx(&html, &m, doc, served_stale);
                // 刀121：SIH pending 窗口旧子树 stale 过滤（见
                // [`pending_sih_stale_ids`]）——空集快路径与既有通道逐位一致。
                let stale = pending_sih_stale_ids(doc, &m);
                query_match_selector_doc_cached_sih(doc, ctx, &sel, &stale)
            })
        }),
    );

    // d63 刀（wptfyi-editing）：D3 caret 重锚域 fresh 查询通道——跳过粘性 canonical
    // memo 直接重算（见 [`query_match_selector_doc_fresh`]）。页面可见 querySelector
    // 仍走 `__zw_query_match`（粘性身份域零变化）。
    let html = Arc::clone(dom_html);
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_query_match_fresh",
        Box::new(move |args| {
            let sel = args.first().map(String::from).unwrap_or_default();
            with_query_view_doc(&html, &m, |doc, _served_stale| {
                query_match_selector_doc_fresh(doc, &sel)
            })
        }),
    );

    let html = Arc::clone(dom_html);
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_query_all",
        Box::new(move |args| {
            let sel = args.first().map(String::from).unwrap_or_default();
            // 刀178：attr_fresh 查询模式——qSA 是伪类/属性选择器匹配面的主通道
            //（disabled.html 动态六案实证），属性级 pending 重放取现值；id/name
            // 排除保 s81 补偿链身份（见 [`with_query_view_doc_attr_fresh`]）。
            // E2-二分临时：回原模式验证 s46。
            with_query_view_doc_attr_fresh(&html, &m, |doc, served_stale| {
                let ctx = uniq_sel_ctx(&html, &m, doc, served_stale);
                query_all_selector_list_doc_cached(doc, ctx, &sel)
            })
        }),
    );

    // 刀k233（wptfyi-html）：结构路径 key 身份通道两回调——查询返回点收养注册与
    // fresh 坐标反查。消费点见 shim `_zwQueryWrapIdentity`（注册臂）与 get/set trap
    // 载体（坐标注入）；方案定谳 knife228 案卷，状态机械见 js_dom_bridge 收养模块。
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_adopt_sel_identity",
        Box::new(move |args| {
            let sel = args.first().map(String::from).unwrap_or_default();
            // 刀k320：注册点直绑——查询返回时刻冻结章刚在活 doc 命中，此刻经
            // LIVE_QUERY_DOC 现解析的 NodeId 构造正确（免疫注册→drain 窗兄弟结构
            // 变更后的位次错绑：find_by_selector 按挪位后树解析＝占位元素）。live
            // doc 未发布 / 选择器在活 doc miss（pending 结构变更未落盘的动态元素）
            // → None 回落 drain 时解析旧形，lenient 零回归。
            let (node, doc_instance) = LIVE_QUERY_DOC
                .with(|slot| (**slot.borrow()).clone())
                .map_or((None, 0), |doc| {
                    let doc = doc.borrow();
                    (crate::js_dom_bridge::find_by_selector(&doc, &sel), doc.instance_id())
                });
            crate::js_dom_bridge::adopt_register_sel(&m, &sel, node, doc_instance)
        }),
    );
    sandbox.register_callback(
        "__zw_adopt_fresh_sel",
        Box::new(move |args| {
            let sel = args.first().map(String::from).unwrap_or_default();
            crate::js_dom_bridge::adopt_fresh_sel_for(&sel)
        }),
    );
    // 刀k320：NodeId 锚定现算（shim `_zwPvAdoptLiveSel` 咽喉消费）——注册直绑节点
    // 在 live doc 现算 canonical，单一时域替代捕获 sel/fresh 表/pending-attr 三域分歧。
    sandbox.register_callback(
        "__zw_adopt_live_sel_for_handle",
        Box::new(move |args| {
            let handle = args.first().map(String::from).unwrap_or_default();
            crate::js_dom_bridge::adopt_live_sel_for_handle(&handle)
        }),
    );
    sandbox.register_callback(
        "__zw_adopt_frozen_sel",
        Box::new(move |args| {
            let sel = args.first().map(String::from).unwrap_or_default();
            crate::js_dom_bridge::adopt_frozen_sel_for_fresh(&sel)
        }),
    );

    let html = Arc::clone(dom_html);
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_script_selector_at",
        Box::new(move |args| {
            let Some(index) = args.first().and_then(|s| s.trim().parse::<usize>().ok()) else {
                return String::new();
            };
            // OPTIMIZATION：pending 队列为空时视图 = 已应用快照，直接复用 worker
            // 快照换代时已解析的原生 DOM 源（refresh_worker_native_dom_source），
            // 免 with_query_view_doc_attr_fresh 每次快照换代重 parse 170KB HTML
            //（bilibili 16 个 classic 脚本 set_current_script 约 20ms 主源）。
            let pending_empty = m.lock().map(|g| g.is_empty()).unwrap_or(false);
            if pending_empty {
                #[cfg(feature = "v8")]
                {
                    if let Some(sel) = crate::dom_bindings::with_native_dom(|doc| {
                        let ctx = uniq_sel_ctx(&html, &m, doc, false);
                        crate::js_dom_bridge::script_selector_at_doc_cached(doc, ctx, index)
                    }) {
                        return sel;
                    }
                }
            }
            with_query_view_doc_attr_fresh(&html, &m, |doc, served_stale| {
                let ctx = uniq_sel_ctx(&html, &m, doc, served_stale);
                crate::js_dom_bridge::script_selector_at_doc_cached(doc, ctx, index)
            })
        }),
    );
    // DPU 无模板快判（part15c `_dpuEnsureCollected` 热路径）：pending 为空时在已解析
    // 原生 DOM 源上查 `<template>` 存在性——避免每 script 边界 `__zw_query_all('template')`
    // 在视图代际换代后重 parse 整页 HTML。返回 "1"/"0"；pending 非空/原生绑定缺席返回空串
    // 由调用方回落既有视图查询（语义逐位一致）。
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_has_template_fast",
        Box::new(move |_args| {
            let pending_empty = m.lock().map(|g| g.is_empty()).unwrap_or(false);
            if pending_empty {
                #[cfg(feature = "v8")]
                {
                    // 刀k553（wptfyi-html）：shadow 树内 template[for] 存在性——
                    // light 域查询对 shadow root 子树盲（DPU 收集 walk shadowMode='all'
                    // 下探面可达，存在性门漏判 '0' 使 walk 从未执行＝template-for-shadow
                    // 族三页 shadow 内 patch 永不应用）。换 shadow 包含查询
                    //（light 先查 + 逐 shadow root 子树，复用既有封装面）。
                    // https://github.com/WICG/declarative-partial-updates
                    if let Some(has) = crate::dom_bindings::with_native_dom(|doc| {
                        doc.query_selector_including_shadow("template").is_some()
                    }) {
                        return if has { "1".to_string() } else { "0".to_string() };
                    }
                }
            }
            String::new()
        }),
    );

    // 刀k553：shadow 包含的 template 存在性（三值："1"有/"0"无/""native 缺席回落）
    //——part15c 收集 fallback 门（`__zw_query_all` light 视图查询盲区）补测面。
    // 不读 pending（原生源存在性与变更批无关；pending 非空窗内 shim 侧新挂
    // shadow 未 apply 的窄滞后由逐边界重收集兜底）。
    sandbox.register_callback(
        "__zw_has_template_shadow",
        Box::new(move |_args| {
            #[cfg(feature = "v8")]
            {
                if let Some(has) = crate::dom_bindings::with_native_dom(|doc| {
                    doc.query_selector_including_shadow("template").is_some()
                }) {
                    return if has { "1".to_string() } else { "0".to_string() };
                }
            }
            String::new()
        }),
    );

    // 刀k553：shadow root 宿主唯一选择器清单（`\x1f` 分隔）——part15c 收集尾的
    // shadow 树内 template[for] 直取臂：light 收集域对 shadow 树盲、walk 下探面
    // 依赖 R2928 惰性镜像触发时序（zz-k553-probe5/6 半镜像实证两态皆漏），而
    // 页面查询域 host.proxy → shadowRoot → querySelector('template[for]') 全链
    // 可达（zz-k553-probe7 实证 + scoped 应用 consumed=true）。宿主 light 节点
    // 用既有唯一选择器生成（歧义回落 nth-child 结构路径，查询域可回查）。
    // native 绑定缺席返回空串 → shim 跳过本臂零变化。
    sandbox.register_callback(
        "__zw_shadow_root_host_sels",
        Box::new(move |_args| {
            #[cfg(feature = "v8")]
            {
                if let Some(sels) = crate::dom_bindings::with_native_dom(|doc| {
                    let mut out: Vec<String> = Vec::new();
                    for (host, _sid) in doc.shadow_root_host_pairs() {
                        if let Some(sel) = crate::js_dom_bridge::unique_selector_for_node(doc, host) {
                            out.push(sel);
                        }
                    }
                    out.join("\u{1f}")
                }) {
                    return sels;
                }
            }
            String::new()
        }),
    );

    // 刀121b：同 [`__zw_query_match_sih`] 的 qSA 过滤变体（消「新旧双计」形态；
    // 分派门同 part06 注记）。
    let html = Arc::clone(dom_html);
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_query_all_sih",
        Box::new(move |args| {
            let sel = args.first().map(String::from).unwrap_or_default();
            with_query_view_doc(&html, &m, |doc, served_stale| {
                let ctx = uniq_sel_ctx(&html, &m, doc, served_stale);
                let stale = pending_sih_stale_ids(doc, &m);
                query_all_selector_list_doc_cached_sih(doc, ctx, &sel, &stale)
            })
        }),
    );

    // R-baidu3：`__zw_query_all` 的批量 tag 形态——`getElementsByTagName('*')` 全文档
    // 枚举（jQuery/Sizzle）逐元素读 tagName 原本打一次 `__zw_get_tag` 宿主回调
    //（baidu 页单事件 6 万+ 次往返 → exec 超时风暴）；本回调一次往返返回
    // `sel\x1ftag|…`，shim 侧建 sel→tag 缓存（`_realTag` 命中零往返）。payload 按视图
    // 键单条目缓存——同视图内重复枚举零重算（jQuery 每事件多次 gETN('*')）。
    let html = Arc::clone(dom_html);
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_query_all_tagged",
        Box::new(move |args| {
            let sel = args.first().map(String::from).unwrap_or_default();
            let count = m.lock().unwrap_or_else(|e| e.into_inner()).len();
            let drain_gen = MUT_DRAIN_GEN.load(Ordering::Relaxed);
            let view_gen = DOM_VIEW_GEN.load(Ordering::Relaxed);
            if let Some(hit) = TAGGED_ALL_CACHE.with(|slot| {
                slot.borrow()
                    .as_ref()
                    .filter(|(k, _)| {
                        Arc::ptr_eq(&k.0, &html)
                            && Arc::ptr_eq(&k.1, &m)
                            && k.2 == count
                            && k.3 == drain_gen
                            && k.4 == view_gen
                            && k.5 == sel
                    })
                    .map(|(_, payload)| payload.clone())
            }) {
                return hit;
            }
            let payload = with_query_view_doc(&html, &m, |doc, served_stale| {
                // 刀127：ctx 键域与 uniq_sel_ctx 同步换 (doc 实例号, 内容代际)。
                let (html_ptr, doc_instance, doc_rev) =
                    (Arc::as_ptr(&html) as usize, doc.instance_id(), doc.content_rev());
                let ctx = if served_stale {
                    // stale 服务走隔离键域（t-p126 返修 DEF-1）；外层 TAGGED_ALL_CACHE
                    // 键为 PR #33 既有面（无内容代际维度），维持不动。
                    UniqSelCtx::new_stale_served(html_ptr, doc_instance, drain_gen as u64, view_gen as u64, doc_rev)
                } else {
                    UniqSelCtx::new(html_ptr, doc_instance, drain_gen as u64, view_gen as u64, doc_rev)
                };
                query_all_tagged_list_doc_cached(doc, ctx, &sel)
            });
            TAGGED_ALL_CACHE.with(|slot| {
                **slot.borrow_mut() = Some((
                    (Arc::clone(&html), Arc::clone(&m), count, drain_gen, view_gen, sel),
                    payload.clone(),
                ));
            });
            payload
        }),
    );

    // t-g2b impl-006：元素级资源事件派发的批量属性读——`__zw_dispatch_element_event`
    // （shim part06）原每臂逐元素 `__zw_get_attr` + 相对 URL 逐条 `__zw_parse_url`，
    // 真实大页（github 主页 link ×115）放大成 O(N) host 往返（每臂 4.2s，×10 link 臂
    // + 13 script 臂连续占主线程，T+35s automation eval 插队被饿）。本回调一次往返
    // 返回 `sel\x1fabsUrl|…`（`|` 元素分隔同 `__zw_query_all` 惯例；空 attr 跳过；
    // 相对 URL 经 `parse_url_to_json` 同底层解析取 href，失败保留原值——镜像 shim 端
    // `JSON.parse` catch 后 resolved=rawVal 的行为）。列表源/属性读/applied view 与
    // `__zw_query_all` / `__zw_get_attr` 逐点同源。
    let html = Arc::clone(dom_html);
    let m = Arc::clone(mutations);
    let url = Arc::clone(page_url);
    sandbox.register_callback(
        "__zw_get_tag_attrs_resolved",
        Box::new(move |args: &[String]| -> String {
            let tag = args.first().map(String::as_str).unwrap_or("");
            let attr = args.get(1).map(String::as_str).unwrap_or("");
            if tag.is_empty() || attr.is_empty() {
                return String::new();
            }
            let page_url = url.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let mut parts: Vec<String> = Vec::new();
            with_query_view_doc(&html, &m, |doc, served_stale| {
                let ctx = uniq_sel_ctx(&html, &m, doc, served_stale);
                // 刀k577：枚举串**旁路收养章**（[`crate::js_dom_bridge::adopt_normalized_report`]）。
                // 收养章按铸代位次冻结、为 shim proxy 键域身份稳定服务；本回调是宿主
                // 内部派发链（`__zw_dispatch_element_event` wire 臂），消费串的目的＝
                // 解析回真节点读 attr 后按 resolved src 比对派发——换代后无新 apply
                // 批尾重建反查表时，章串位次漂移命中挪位占位元素（load-error-events
                // 同签名 TO：t1 冻结章 nth-child(7) 解析到 t4 → src miss → 元素 load
                // 永不派发）。无漂移时章串＝铸时 raw，旁路零行为变化面。
                let list = crate::js_dom_bridge::query_all_selector_list_doc_cached_skip_adopt(doc, ctx, tag);
                for sel in list.split('|').filter(|s| !s.is_empty()) {
                    let ctx = uniq_sel_ctx(&html, &m, doc, served_stale);
                    let raw = query_attr_from_html_doc_cached(doc, ctx, sel, attr);
                    if raw.is_empty() {
                        continue;
                    }
                    let resolved = if raw.contains("://") || page_url.is_empty() {
                        raw.clone()
                    } else {
                        match serde_json::from_str::<serde_json::Value>(&parse_url_to_json(&raw, Some(&page_url)))
                            .ok()
                            .and_then(|v| v.get("href").and_then(|h| h.as_str()).map(String::from))
                        {
                            Some(href) if !href.is_empty() => href,
                            _ => raw.clone(),
                        }
                    };
                    parts.push(format!("{sel}\u{1f}{resolved}"));
                }
            });
            parts.join("|")
        }),
    );

    // `DOMParser.parseFromString(str, type)`（R2790）——解析**任意 HTML 串**为只读 Document。
    // 与 `__zw_query_*`（基于 dom_html 快照）不同：html 从 arg[0] 取（DOMParser 解析的是传入串，
    // 非当前页面快照），selector 从 arg[1]，all 标志从 arg[2]（"1"=全部）。返 JSON 元素快照数组。
    // shim 包成 `_zwParsedDoc` + 只读 element-proxy（querySelector/getElementById/body/textContent/...）。
    sandbox.register_callback(
        "__zw_parse_html_query",
        Box::new(|args: &[String]| -> String {
            let html = args.first().map(String::as_str).unwrap_or("");
            let sel = args.get(1).map(String::as_str).unwrap_or("");
            let all = args.get(2).map(|s| s == "1").unwrap_or(false);
            // R160：arg[3] 可选 URL（iframe 子文档的 `:target` fragment 判定）。
            // R161：arg[4] 可选 filter_synthetic（元素子树查询剔合成 html/body 容器）。
            // 刀k554：shim 无缺省参形态，url 缺省位传 `''` 曾被翻成 Some("") 改走
            // 物化分支（k402 XML face 同款翻转坑）——inert 树（DOMParser/
            // createHTMLDocument）查询视图把 `<template shadowrootmode>` 吃掉
            //（opt-in 页 DP/CH/CW 断言面）。空串归 None；arg[5] 可选物化档位覆盖
            //（"1"=物化/"0"=不物化/缺省按 url 有无）。
            let url = args.get(3).map(String::as_str).filter(|s| !s.is_empty());
            let filter_syn = args.get(4).map(|s| s == "1").unwrap_or(false);
            let mat_override = args.get(5).map(|s| s == "1");
            parse_html_element_json_full(html, sel, all, url, filter_syn, mat_override)
        }),
    );

    // 刀k402：XML mime face qS/qSA 查询通道——qualified 拆分变体
    //（[`parse_html_element_json_qualified`]：url 恒 None 走 unmaterialized parse
    // 与既有 XML face 逐点恒等；限定名 tag/attr local 拆分匹配）。独立注册而非
    // `__zw_parse_html_query` 加旗参：该桥 url 槽在 arg[3]、旗参须排 arg[5]，
    // 而 JS 侧跳槽位无缺省参形态（宿主桥 filter_map 序列化）——显式传 `''` 会把
    // url 翻成 Some("") 改 parse 分支，违反 XML face 逐点恒等。
    sandbox.register_callback(
        "__zw_parse_html_query_xml",
        Box::new(|args: &[String]| -> String {
            let html = args.first().map(String::as_str).unwrap_or("");
            let sel = args.get(1).map(String::as_str).unwrap_or("");
            let all = args.get(2).map(|s| s == "1").unwrap_or(false);
            parse_html_element_json_qualified(html, sel, all, None, false)
        }),
    );

    // R156（js-dom M4）：选择器有效性判定——`element.matches(selector)` /
    // `querySelector` 的 spec 语义是非法选择器抛 SyntaxError DOMException（WPT
    // Element-matches invalidSelectors 簇：Unknown pseudo-class / Undeclared
    // namespace / Invalid combinator 等 33 形态）。查询回调对非法输入静默返空，
    // 无法区分「无匹配」与「非法」——本探针返 "1"/"0" 供 shim matches 先验后抛。
    sandbox.register_callback(
        "__zw_selector_valid",
        Box::new(|args: &[String]| -> String {
            let sel = args.first().map(String::as_str).unwrap_or("");
            if zero_dom::selector_is_valid(sel) {
                "1".into()
            } else {
                "0".into()
            }
        }),
    );

    // 刀k402：XML mime face 严格有效性门——querySelector 的 spec 语义按
    // forgiving `:is()`/`:where()` 实参语义判非法（selectors-4 §4.5：非法条目
    // 丢弃、全非法也合法零匹配），而主 face `__zw_selector_valid` 的词法层对
    // 实参域内 `ns|` 前缀无括号感知（`:is(cp|tag)` 误判非法）。返 "1"/"0"，
    // 仅供 XML mime `_zwParsedDoc` qS/qSA 先验后抛消费；主 face 既有 6 处
    // throw 面零变化。
    sandbox.register_callback(
        "__zw_selector_valid_strict",
        Box::new(|args: &[String]| -> String {
            let sel = args.first().map(String::as_str).unwrap_or("");
            if zero_dom::selector_is_valid_dom_strict(sel) {
                "1".into()
            } else {
                "0".into()
            }
        }),
    );

    // s373：模态 dialog selector 集合同步（runner 面 gCS 通道）——shim
    // showModal()/close()/reset 同步点全量推送 `_zwDialogModalAllSels()` 现值；
    // gCS 代际槽 compute 前消费（apply_runner_modal_state，computed_style_cache）。
    // 同步推送的原因（WPT test() 同 turn gCS 断言、拍间轮询恒 stale）见
    // RUNNER_MODAL_SELECTORS 注记。
    sandbox.register_callback(
        "__zw_set_modal_state",
        Box::new(|args: &[String]| -> String {
            crate::js_dom_bridge::set_runner_modal_dialog_selectors(args.first().map(String::as_str).unwrap_or(""));
            "1".into()
        }),
    );

    // 刀k215：popover showing selector 集合同步（runner 面 gCS 通道）——shim
    // showPopover()/hidePopover()/reset 同步点全量推送 `_zwPopShowingAllSels()` 现值；
    // gCS 代际槽 compute 前消费（apply_runner_popover_showing_state，
    // computed_style_cache）。menulist 关态 UA display:none 的同步真相源，机制同上。
    sandbox.register_callback(
        "__zw_set_popover_showing_state",
        Box::new(|args: &[String]| -> String {
            crate::js_dom_bridge::set_runner_popover_showing_selectors(args.first().map(String::as_str).unwrap_or(""));
            "1".into()
        }),
    );

    // 刀k509：select picker 开合同步（runner 面 gCS/查询通道）——shim picker 状态机
    // `_zwSelPickerSetOpen` 同步点推送开启中 select 的 selector（`__zwK505DeriveSel`
    // 产出；空串 = 全闭态）；gCS 代际槽 compute 前消费
    //（apply_runner_select_open_state，computed_style_cache）。`:open`/`:closed`
    // SELECT 臂的同步真相源，机制同上。
    sandbox.register_callback(
        "__zw_set_select_open_state",
        Box::new(|args: &[String]| -> String {
            let raw = args.first().map(String::as_str).unwrap_or("");
            // k509：单回调双通道写——gCS 计算面槽（runner 代际注入）+ 查询面槽
            //（sync_active_state 单漏斗），两通道同值保持查询/样式一致。
            crate::js_dom_bridge::set_runner_select_open_selector(raw);
            crate::js_dom_bridge::set_doc_select_open_selector(raw);
            "1".into()
        }),
    );

    // R5001 M3 片 a 收口（html-syntax-compat）：`Range.createContextualFragment`——
    // markup 从 arg[0]，context tag 从 arg[1]（spec §8.5.7 的 context 元素），scripting
    // 从 arg[2]（'0' = inert 文档）。返片段顶层子 JSON（`__zw_parse_html_child_nodes`
    // foreign 分支同形态）。
    sandbox.register_callback(
        "__zw_parse_fragment_children",
        Box::new(|args: &[String]| -> String {
            let html = args.first().map(String::as_str).unwrap_or("");
            let ctx_tag = args.get(1).map(String::as_str).unwrap_or("body");
            let scripting = args.get(2).map(|s| s != "0").unwrap_or(true);
            fragment_children_json(html, ctx_tag, scripting)
        }),
    );

    // HTML §13.2 XHTML/MathML DOCTYPE 命名字符引用表查询（仅当 XML 文档声明了规范列出的
    // XHTML/MathML DTD PUBLIC ID 时由 part02 _zwXmlWf114 调用；无 DOCTYPE 的 XML 文档仍
    // 严格拒绝未声明命名实体）。
    // https://html.spec.whatwg.org/multipage/xhtml.html#parsing-xhtml-documents
    sandbox.register_callback(
        "__zw_ent_ref_known",
        Box::new(|args: &[String]| -> String {
            if zero_dom::html5_named_entity_ref_known(args.first().map(String::as_str).unwrap_or("")) {
                "1".into()
            } else {
                "0".into()
            }
        }),
    );

    // `document.implementation.createHTMLDocument().body.childNodes`（R3016）——DOMPurify.sanitize 递归 walk
    // 的核心阻塞。与 `__zw_parse_html_query` 对称：html 从 arg[0]（detached 串，非 dom_html 快照），
    // elem_sel 从 arg[1]。返 child_nodes_json（element→{k:E,s:selector} / text→{k:T,v} / comment→{k:C,v}）。
    sandbox.register_callback(
        "__zw_parse_html_child_nodes",
        Box::new(|args: &[String]| -> String {
            let html = args.first().map(String::as_str).unwrap_or("");
            let sel = args.get(1).map(String::as_str).unwrap_or("");
            // R5000 片 b：arg[2] 可选 context namespace（foreign context 的本地视图
            // 解析面——createElementNS 容器 innerHTML 的 CDATA/插入模式按 context）。
            // R5001 M3 片 a：arg[3] 可选 scripting（'0' = detached/inert 文档——
            // DOMParser/createHTMLDocument 本地视图，noscript 按 markup 解析）。
            let ctx_ns = args.get(2).map(String::as_str).filter(|s| !s.is_empty());
            let scripting = args.get(3).map(|s| s != "0").unwrap_or(true);
            child_nodes_json_full(html, sel, ctx_ns, scripting)
        }),
    );

    // 单次解析整子树深 JSON（encoding-legacy-mb DC-2）——shim `_zwMBuildBodyTree`
    // 深臂数据源，消旧浅路径每元素两次全文档重解析的 O(元素数 × 文档大小) 二次
    // 建树。arg[1] elem_sel 定位取子（HTML ns 全文档解析）；arg[2] ctx_ns /
    // arg[3] scripting（'0' = inert）语义与 `__zw_parse_html_child_nodes` 相同。
    // arg[4] ctx_tag（宿主元素 local name，s10k60 innerHTML 视图同 context 面）
    // 有值时走真实 context 片段解析。arg[5] quirks（刀k395，'1' = Quirks——
    // context 文档 compatMode 传播，quirks 下 in-body `<table>` 不闭 p）。
    // 条目形态 `deep_entry_json`（template contents 内联为 children）。
    sandbox.register_callback(
        "__zw_parse_html_subtree",
        Box::new(|args: &[String]| -> String {
            let html = args.first().map(String::as_str).unwrap_or("");
            let sel = args.get(1).map(String::as_str).unwrap_or("");
            let ctx_ns = args.get(2).map(String::as_str).filter(|s| !s.is_empty());
            let scripting = args.get(3).map(|s| s != "0").unwrap_or(true);
            let ctx_tag = args.get(4).map(String::as_str).filter(|s| !s.is_empty());
            let quirks = args.get(5).map(|s| s == "1").unwrap_or(false);
            parse_html_subtree_deep_json(html, sel, ctx_ns, scripting, ctx_tag, quirks)
        }),
    );

    // s180/gethtml（M3 Batch 2）：物化变体——setHTMLUnsafe 视图构建数据源，元素
    // 条目带 `sr` 字段（声明式根 mode + d/c/s 状态位 + shadow 子深 JSON）。
    // arg[4] ctx_tag（宿主元素 local name，M3 清单 1）——HTML ns 有值时走真实
    // context 片段解析，避免全文档路径丢弃宿主祖先的误物化。arg[5] quirks
    //（刀k395，同 `__zw_parse_html_subtree`——setHTMLUnsafe 物化臂同 quirks 继承面）。
    // 刀k400：arg[6] rwc 目标表 JSON（part13 `_zwSanRwcTargetsJson` 线格式，资格
    // 门通过才传；缺席/空＝常规解析）——视图深解析与写链同源带 rwc（路由＋splice
    // 形一致；raw 视图＝视图/引擎分裂，探针 P2 实证形）。
    sandbox.register_callback(
        "__zw_parse_html_subtree_unsafe",
        Box::new(|args: &[String]| -> String {
            let html = args.first().map(String::as_str).unwrap_or("");
            let sel = args.get(1).map(String::as_str).unwrap_or("");
            let ctx_ns = args.get(2).map(String::as_str).filter(|s| !s.is_empty());
            let scripting = args.get(3).map(|s| s != "0").unwrap_or(true);
            let ctx_tag = args.get(4).map(String::as_str).filter(|s| !s.is_empty());
            let quirks = args.get(5).map(|s| s == "1").unwrap_or(false);
            let san_unwrap = args
                .get(6)
                .filter(|s| !s.is_empty())
                .and_then(|s| super::parse_san_unwrap_targets(s));
            parse_html_subtree_deep_json_unsafe(html, sel, ctx_ns, ctx_tag, scripting, quirks, san_unwrap)
        }),
    );

    // k358（wptfyi-dom）：流式解析会话四回调——跨 write 持久解析器状态（html5ever
    // Parser 跨 feed 存活）的 shim 通道。旧流式写链逐批全新解析＝批界即 EOF，
    // stream-fragment-context C1-C6 族勘根（跨 chunk 开元素重创建/foster 上下文
    // 丢失/文本不合并/RAWTEXT 持留/quirks 不传播）。语义：
    //   create  args[ctx_ns, ctx_tag, scripting('0'=inert), quirks('1'=Quirks)] → sid
    //   feed    args[sid, chunk] → 增量 op 流 `{"ops":[..],"pop":[..]}`
    //   close   args[sid] → 终轮 op 流（EOF 弹栈＋未闭 RAWTEXT 落位）
    //   drop    args[sid]（abort 回收，无返回消费）
    sandbox.register_callback(
        "__zw_html_stream_create",
        Box::new(|args: &[String]| -> String {
            let ctx_ns = args
                .first()
                .map(String::as_str)
                .unwrap_or("http://www.w3.org/1999/xhtml");
            let ctx_tag = args.get(1).map(String::as_str).unwrap_or("div");
            let scripting = args.get(2).map(|s| s != "0").unwrap_or(false);
            let quirks = args.get(3).map(|s| s == "1").unwrap_or(false);
            crate::js_dom_bridge::html_stream_create(ctx_ns, ctx_tag, scripting, quirks).to_string()
        }),
    );
    sandbox.register_callback(
        "__zw_html_stream_feed",
        Box::new(|args: &[String]| -> String {
            let sid = args.first().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
            let chunk = args.get(1).map(String::as_str).unwrap_or("");
            crate::js_dom_bridge::html_stream_feed(sid, chunk)
        }),
    );
    sandbox.register_callback(
        "__zw_html_stream_close",
        Box::new(|args: &[String]| -> String {
            let sid = args.first().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
            crate::js_dom_bridge::html_stream_close(sid)
        }),
    );
    sandbox.register_callback(
        "__zw_html_stream_drop",
        Box::new(|args: &[String]| -> String {
            let sid = args.first().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
            crate::js_dom_bridge::html_stream_drop(sid);
            String::new()
        }),
    );

    // 刀k324（wptfyi-html）：document.write 源码尾合并双回调——会话臂以「写脚本
    // 后源尾切片重喂」补 tokenizer 级合并语义（静态解析已完整消费源，扣留回挂
    // 拼不出半截标记）。tail：args[probe（写脚本体）] → 原文块扫描 probe 全文
    // first-match 后的源尾切片（未命中回空串 fail-closed——序号空间与再序列化
    // 交付形不保证对齐，probe 匹配免序）；suppress：args[ord] → 交付抑制界
    //（≥ ord 的解析脚本跳过投递，防断言脚本双执行 async_test done() ×2）。
    sandbox.register_callback(
        "__zw_page_source_tail_after_probe",
        Box::new(|args: &[String]| -> String {
            let probe = args.first().map(String::as_str).unwrap_or("");
            crate::js_dom_bridge::page_source_tail_after_probe(probe).unwrap_or_default()
        }),
    );
    sandbox.register_callback(
        "__zw_docwrite_suppress_from",
        Box::new(|args: &[String]| -> String {
            if let Some(ord) = args.first().and_then(|s| s.parse::<u32>().ok()) {
                crate::js_dom_bridge::docwrite_session_suppress_from(ord);
            }
            String::new()
        }),
    );

    // k120（wptfyi-html，2026-12-02）：文档级深 JSON——iframe text/html 载荷的
    // 文档级树构建（DOCTYPE + 文档层子；html5lib url-flavor serializeTree 数据源，
    // body 寻址的 `__zw_parse_html_subtree` 不含 DOCTYPE/文档层形态）。条目形态 =
    // deep_entry_json + 文档级 `k:"D"` DOCTYPE 条目。arg[1] scripting（'0' = inert）
    // 语义同 `__zw_parse_html_subtree`。
    sandbox.register_callback(
        "__zw_parse_html_document_deep",
        Box::new(|args: &[String]| -> String {
            let html = args.first().map(String::as_str).unwrap_or("");
            let scripting = args.get(1).map(|s| s != "0").unwrap_or(true);
            parse_html_document_deep_json(html, scripting)
        }),
    );

    // 诊断日志桥（ZW_DBG_LOG=1 时输出 stderr）——页面/shim 打点定位长尾案的分段
    // 耗时与硬终止死点（结果 all-or-nothing 时的观测窗口）。
    sandbox.register_callback(
        "__zw_dbg_log",
        Box::new(|args: &[String]| -> String {
            if std::env::var("ZW_DBG_LOG").as_deref() == Ok("1") {
                eprintln!("[dbg] {}", args.first().map(String::as_str).unwrap_or(""));
            }
            String::new()
        }),
    );

    // WC-M2：参数化 html 串的 template contents children（iframe/detached shim 文档的 JS 树
    // 构建数据源——html 是文档自身串，非主文档快照；与 __zw_template_contents 的主文档域区分）。
    // 深形态（children 嵌套）——contents 子非文档树节点，selector 二次定位不可达。
    sandbox.register_callback(
        "__zw_parse_template_contents",
        Box::new(|args: &[String]| -> String {
            let html = args.first().map(String::as_str).unwrap_or("");
            let sel = args.get(1).map(String::as_str).unwrap_or("");
            parse_template_contents_deep_json(html, sel)
        }),
    );

    // `crypto.subtle.digest(algo, data)`（R2793）——SHA-1/256/384/512 哈希。algo 从 arg[0]（串），
    // 字节从 arg[1]（逗号分隔十进制串）。返逗号分隔十进制 hash 串（unsupported → 空，shim reject）。
    sandbox.register_callback(
        "__zw_crypto_subtle_digest",
        Box::new(|args: &[String]| -> String {
            let algo = args.first().map(String::as_str).unwrap_or("");
            let bytes = args.get(1).map(String::as_str).unwrap_or("");
            crypto_subtle_digest(algo, bytes)
        }),
    );

    // `crypto.getRandomValues` / `randomUUID` OS 随机源（R2960）——arg[0]=字节数。返逗号分隔十进制随机字节串。
    sandbox.register_callback(
        "__zw_crypto_get_random_values",
        Box::new(|args: &[String]| -> String {
            let n: usize = args.first().and_then(|s| s.parse().ok()).unwrap_or(0);
            crypto_random_bytes(n)
        }),
    );

    // CompressionStream/DecompressionStream 流式 host 面（compression-compat M2，
    // 2026-10-15——R2986 一次性 compress/decompress 桥替换为 handle 状态机；模块 doc
    // 记手工帧校验与错误语义）。new(format) 返 handle 十进制串（unsupported → 空，
    // shim 抛 TypeError）；update(handle, 字节 csv) / finish(handle) 返 JSON
    // {"out":csv,"err":msg}（err 非空 = 终态错误；out/err 可并存）。
    sandbox.register_callback(
        "__zw_compress_new",
        Box::new(|args: &[String]| -> String { compress_new(args.first().map(String::as_str).unwrap_or("")) }),
    );
    sandbox.register_callback(
        "__zw_compress_update",
        Box::new(|args: &[String]| -> String {
            let handle: u64 = args.first().and_then(|s| s.parse().ok()).unwrap_or(0);
            compress_update(handle, args.get(1).map(String::as_str).unwrap_or(""))
        }),
    );
    sandbox.register_callback(
        "__zw_compress_finish",
        Box::new(|args: &[String]| -> String {
            compress_finish(args.first().and_then(|s| s.parse().ok()).unwrap_or(0))
        }),
    );
    sandbox.register_callback(
        "__zw_decompress_new",
        Box::new(|args: &[String]| -> String { decompress_new(args.first().map(String::as_str).unwrap_or("")) }),
    );
    sandbox.register_callback(
        "__zw_decompress_update",
        Box::new(|args: &[String]| -> String {
            let handle: u64 = args.first().and_then(|s| s.parse().ok()).unwrap_or(0);
            decompress_update(handle, args.get(1).map(String::as_str).unwrap_or(""))
        }),
    );
    sandbox.register_callback(
        "__zw_decompress_finish",
        Box::new(|args: &[String]| -> String {
            decompress_finish(args.first().and_then(|s| s.parse().ok()).unwrap_or(0))
        }),
    );

    // `new TextDecoder(label)`（encoding-compat M2）——labels 标签匹配 + legacy 编码解码
    // host 面（encoding_rs WHATWG tables；模块 doc 记架构）。encoding_of 返规范名
    // （未知 → 空串 shim RangeError；"replacement" → shim 拒绝构造，XHR 解码面照用）。
    // decoder_new 建有状态 decoder 返 handle（跨 decode({stream}) 调用驻留半截多字节
    // lead / iso-2022-jp ESC 模式机）；decoder_decode 字节 csv → JSON {text, err}
    // （err = fatal malformed，shim 抛 TypeError）。未注册时（engine/reftest/polyfill
    // 无 script-runtime 或 shim 先于注册）shim 留守 utf-8 纯 JS 路径，零回归。
    sandbox.register_callback(
        "__zw_text_encoding_of",
        Box::new(|args: &[String]| -> String { text_encoding_of(args.first().map(String::as_str).unwrap_or("")) }),
    );
    sandbox.register_callback(
        "__zw_text_decoder_new",
        Box::new(|args: &[String]| -> String {
            let label = args.first().map(String::as_str).unwrap_or("");
            let ignore_bom = args.get(1).map(String::as_str) == Some("1");
            text_decoder_new(label, ignore_bom)
        }),
    );
    sandbox.register_callback(
        "__zw_text_decoder_decode",
        Box::new(|args: &[String]| -> String {
            let handle: u64 = args.first().and_then(|s| s.parse().ok()).unwrap_or(0);
            let data = args.get(1).map(String::as_str).unwrap_or("");
            let fatal = args.get(2).map(String::as_str) == Some("1");
            let last = args.get(3).map(String::as_str) != Some("0"); // 缺省 flush
            text_decoder_decode(handle, data, fatal, last)
        }),
    );

    // form/urlencoded 提交编码 encode 桥（form-url-encoding-compat M1）——legacy
    // 提交编码逐 scalar fresh 编码 + URL standard percent-encode after encoding
    //（mode="form"：urlencoded set + 空格 '+'；mode="query"：special-query set，
    // M2 href 面预留）。arg[0]=label（shim `_zwEncodingFromLabel` 归一的规范名），
    // arg[1]=text，arg[2]=mode。返百分号编码 ASCII 串（未知 label → 空串）。
    // 未注册时 shim 留守 `_encPair` 纯 JS UTF-8 路径，零回归。
    sandbox.register_callback(
        "__zw_text_encode_percent",
        Box::new(|args: &[String]| -> String {
            let label = args.first().map(String::as_str).unwrap_or("");
            let text = args.get(1).map(String::as_str).unwrap_or("");
            let mode = args.get(2).map(String::as_str).unwrap_or("form");
            text_encode_percent(label, text, mode)
        }),
    );

    // S184（html-semantics M2）：form 提交编码字节化桥——text/plain body 与
    // multipart name/value/filename 头域按提交编码（accept-charset 面，shim
    // `_fSubmitEnc` 归一规范名）逐 scalar 编码 + unmappable 落 HTML NCR
    // `&#NNN;`（HTML §4.10.22.4/§4.10.22.5；WPT forms/form-submission-0
    // text-plain/multipart-formdata windows-1252 钉态）。返 csv 十进制字节
    //（shim `_zwDecodeBytesPrefix`/`__zw_bytes:` wire 对称）；UTF-8/桥缺席路径
    // shim 留守既有纯 JS 字节组装零变化。
    sandbox.register_callback(
        "__zw_text_encode_form_bytes",
        Box::new(|args: &[String]| -> String {
            let label = args.first().map(String::as_str).unwrap_or("");
            let text = args.get(1).map(String::as_str).unwrap_or("");
            text_encode_form_bytes(label, text)
        }),
    );

    // `crypto.subtle.sign/verify("HMAC", ...)`（R2955）——HMAC-SHA-1/256/384/512。
    // arg[0]=hash 名（"SHA-256"），arg[1]=key 字节 csv，arg[2]=data 字节 csv。返 MAC csv（unsupported → 空）。
    sandbox.register_callback(
        "__zw_crypto_subtle_hmac",
        Box::new(|args: &[String]| -> String {
            let hash = args.first().map(String::as_str).unwrap_or("");
            let key = args.get(1).map(String::as_str).unwrap_or("");
            let data = args.get(2).map(String::as_str).unwrap_or("");
            crypto_subtle_hmac(hash, key, data)
        }),
    );

    // `crypto.subtle.sign/verify("KMAC128"/"KMAC256", ...)`（webcrypto-compat-v3
    // D1 拍板 2026-11-02）——KMAC（SP 800-185）。arg[0]=算法名，arg[1]=key 字节
    // csv，arg[2]=data 字节 csv，arg[3]=输出 bit 数（shim 已解析缺省并校验非零），
    // arg[4]=customization 字节 csv（空 ≡ 缺席）。返 MAC csv（unsupported/超限 → 空）。
    sandbox.register_callback(
        "__zw_crypto_subtle_kmac",
        Box::new(|args: &[String]| -> String {
            let get = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
            let out_bits: u32 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(0);
            crypto_subtle_kmac(get(0), get(1), get(2), out_bits, get(4))
        }),
    );

    // `crypto.subtle.deriveBits("PBKDF2", ...)`（R2956）——PBKDF2-HMAC-SHA-1/256/384/512。
    // arg[0]=hash 名，arg[1]=password csv，arg[2]=salt csv，arg[3]=iterations，arg[4]=dklen（字节）。返派生密钥 csv。
    sandbox.register_callback(
        "__zw_crypto_subtle_pbkdf2",
        Box::new(|args: &[String]| -> String {
            let hash = args.first().map(String::as_str).unwrap_or("");
            let password = args.get(1).map(String::as_str).unwrap_or("");
            let salt = args.get(2).map(String::as_str).unwrap_or("");
            let iterations: u32 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(0);
            let dklen: usize = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(0);
            crypto_subtle_pbkdf2(hash, password, salt, iterations, dklen)
        }),
    );

    // `crypto.subtle.wrapKey/unwrapKey("AES-KW", ...)`（webcrypto M3b）——RFC 3394 封装。
    // arg[0]=mode("wrap"/"unwrap")，arg[1]=key csv，arg[2]=data csv。返 csv（error → 空）。
    sandbox.register_callback(
        "__zw_crypto_subtle_aes_kw",
        Box::new(|args: &[String]| -> String {
            let mode = args.first().map(String::as_str).unwrap_or("");
            let key = args.get(1).map(String::as_str).unwrap_or("");
            let data = args.get(2).map(String::as_str).unwrap_or("");
            crypto_subtle_aes_kw(mode, key, data)
        }),
    );

    // `crypto.subtle.encrypt/decrypt("AES-OCB", ...)`（webcrypto-compat-v3 域切片）——AES-OCB
    // （RFC 7253）。arg[0]=mode("encrypt"/"decrypt")，arg[1]=key csv，arg[2]=iv csv，
    // arg[3]=data csv，arg[4]=aad csv，arg[5]=tagLength 位（缺省 128）。返 csv（error → 空）。
    sandbox.register_callback(
        "__zw_crypto_subtle_aes_ocb",
        Box::new(|args: &[String]| -> String {
            let mode = args.first().map(String::as_str).unwrap_or("");
            let key = args.get(1).map(String::as_str).unwrap_or("");
            let iv = args.get(2).map(String::as_str).unwrap_or("");
            let data = args.get(3).map(String::as_str).unwrap_or("");
            let aad = args.get(4).map(String::as_str).unwrap_or("");
            let tag_len: u32 = args.get(5).and_then(|s| s.parse().ok()).unwrap_or(128);
            crypto_subtle_aes_ocb(mode, key, iv, data, aad, tag_len)
        }),
    );

    // `crypto.subtle.encrypt/decrypt("ChaCha20-Poly1305", ...)`（webcrypto-compat-v3 域切片）
    // ——AEAD_CHACHA20_POLY1305（RFC 8439）。arg[0]=mode，arg[1]=key csv，arg[2]=iv csv，
    // arg[3]=data csv，arg[4]=aad csv。tag 恒 128 位。返 csv（error → 空）。
    sandbox.register_callback(
        "__zw_crypto_subtle_chacha20_poly1305",
        Box::new(|args: &[String]| -> String {
            let mode = args.first().map(String::as_str).unwrap_or("");
            let key = args.get(1).map(String::as_str).unwrap_or("");
            let iv = args.get(2).map(String::as_str).unwrap_or("");
            let data = args.get(3).map(String::as_str).unwrap_or("");
            let aad = args.get(4).map(String::as_str).unwrap_or("");
            crypto_subtle_chacha20_poly1305(mode, key, iv, data, aad)
        }),
    );

    // `crypto.subtle.deriveBits("Argon2*", ...)`（webcrypto-compat-v3 域切片）——Argon2d/i/id
    // 密码基派生（RFC 9106）。arg[0]=类型（ARGON2D/I/ID），arg[1]=password csv，
    // arg[2]=nonce csv，arg[3]=secret csv（空 ≡ 缺席），arg[4]=associatedData csv，
    // arg[5]=parallelism，arg[6]=memory（KiB），arg[7]=passes，arg[8]=输出字节数。
    // 返派生位 csv（error → 空）。
    sandbox.register_callback(
        "__zw_crypto_subtle_argon2",
        Box::new(|args: &[String]| -> String {
            let type_str = args.first().map(String::as_str).unwrap_or("");
            let password = args.get(1).map(String::as_str).unwrap_or("");
            let nonce = args.get(2).map(String::as_str).unwrap_or("");
            let secret = args.get(3).map(String::as_str).unwrap_or("");
            let ad = args.get(4).map(String::as_str).unwrap_or("");
            let parallelism: u32 = args.get(5).and_then(|s| s.parse().ok()).unwrap_or(0);
            let memory: u32 = args.get(6).and_then(|s| s.parse().ok()).unwrap_or(0);
            let passes: u32 = args.get(7).and_then(|s| s.parse().ok()).unwrap_or(0);
            let out_len: usize = args.get(8).and_then(|s| s.parse().ok()).unwrap_or(0);
            crypto_subtle_argon2(
                type_str,
                password,
                nonce,
                secret,
                ad,
                parallelism,
                memory,
                passes,
                out_len,
            )
        }),
    );

    // `crypto.subtle.digest` XOF 扩展域（webcrypto-compat-v3 域切片）——SHA-3 家族 +
    // SHAKE/cSHAKE/KT/TurboSHAKE（RFC 9861 / SP 800-185 / FIPS 202）。**hex wire**
    // （XOF 语料最大输入 24,137,569 字节，csv wire 在 QuickJS 案预算内不保）：arg[0]=
    // 归一算法名，arg[1]=输入 hex，arg[2]=输出 bit 数（shim 已解析缺省），arg[3]=
    // customization hex（cSHAKE/KT，空 ≡ 缺席），arg[4]=domainSeparation 字节
    // （TurboSHAKE，0 ≡ 缺席）。返输出 hex（合法空输出 → "," 哨兵；error → 空）。
    sandbox.register_callback(
        "__zw_crypto_subtle_xof_digest",
        Box::new(|args: &[String]| -> String {
            let algo = args.first().map(String::as_str).unwrap_or("");
            let input_hex = args.get(1).map(String::as_str).unwrap_or("");
            let output_bits: u32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
            let param_hex = args.get(3).map(String::as_str).unwrap_or("");
            let param_num: u32 = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(0);
            crypto_subtle_xof_digest(algo, input_hex, output_bits, param_hex, param_num)
        }),
    );

    // `crypto.subtle.encrypt/decrypt("AES-GCM", ...)`（R2957；M3a 矩阵）——AES-128/192/256-GCM。
    // arg[0]=mode("encrypt"/"decrypt")，arg[1]=key csv，arg[2]=iv csv，arg[3]=data csv，arg[4]=aad csv，
    // arg[5]=tagLength 位（缺省 128）。返 csv（error → 空）。
    sandbox.register_callback(
        "__zw_crypto_subtle_aes_gcm",
        Box::new(|args: &[String]| -> String {
            let mode = args.first().map(String::as_str).unwrap_or("");
            let key = args.get(1).map(String::as_str).unwrap_or("");
            let iv = args.get(2).map(String::as_str).unwrap_or("");
            let data = args.get(3).map(String::as_str).unwrap_or("");
            let aad = args.get(4).map(String::as_str).unwrap_or("");
            let tag_len: u32 = args.get(5).and_then(|s| s.parse().ok()).unwrap_or(128);
            crypto_subtle_aes_gcm(mode, key, iv, data, aad, tag_len)
        }),
    );

    // `crypto.subtle.encrypt/decrypt("AES-CBC"/"AES-CTR", ...)`（webcrypto M2b）——AES-128/192/256
    // CBC/CTR。arg[0]=mode("encrypt"/"decrypt")，arg[1]=key csv，arg[2]=iv/counter csv，arg[3]=data csv。
    // 返 csv（error → 空）。
    sandbox.register_callback(
        "__zw_crypto_subtle_aes_cbc",
        Box::new(|args: &[String]| -> String {
            let mode = args.first().map(String::as_str).unwrap_or("");
            let key = args.get(1).map(String::as_str).unwrap_or("");
            let iv = args.get(2).map(String::as_str).unwrap_or("");
            let data = args.get(3).map(String::as_str).unwrap_or("");
            crypto_subtle_aes_block("cbc", mode, key, iv, data)
        }),
    );
    sandbox.register_callback(
        "__zw_crypto_subtle_aes_ctr",
        Box::new(|args: &[String]| -> String {
            let mode = args.first().map(String::as_str).unwrap_or("");
            let key = args.get(1).map(String::as_str).unwrap_or("");
            let counter = args.get(2).map(String::as_str).unwrap_or("");
            let data = args.get(3).map(String::as_str).unwrap_or("");
            crypto_subtle_aes_block("ctr", mode, key, counter, data)
        }),
    );

    // `crypto.subtle.deriveBits("HKDF", ...)`（R2958）——HKDF-SHA-1/256/384/512（RFC 5869）。
    // arg[0]=hash 名，arg[1]=ikm csv，arg[2]=salt csv，arg[3]=info csv，arg[4]=dklen（字节）。返派生密钥 csv。
    sandbox.register_callback(
        "__zw_crypto_subtle_hkdf",
        Box::new(|args: &[String]| -> String {
            let hash = args.first().map(String::as_str).unwrap_or("");
            let ikm = args.get(1).map(String::as_str).unwrap_or("");
            let salt = args.get(2).map(String::as_str).unwrap_or("");
            let info = args.get(3).map(String::as_str).unwrap_or("");
            let dklen: usize = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(0);
            crypto_subtle_hkdf(hash, ikm, salt, info, dklen)
        }),
    );

    // `crypto.subtle.generateKey({name:"RSA-*", ...})`（webcrypto M4a）——RSA 生成。
    // arg[0]=modulusLength 位，arg[1]=publicExponent 大端字节 csv。返 pkcs8 DER csv（error → 空）。
    sandbox.register_callback(
        "__zw_crypto_subtle_rsa_generate",
        Box::new(|args: &[String]| -> String {
            let bits: u32 = args.first().and_then(|s| s.parse().ok()).unwrap_or(0);
            let e = args.get(1).map(String::as_str).unwrap_or("");
            crypto_subtle_rsa_generate(bits, e)
        }),
    );

    // RSA spki/pkcs8 导入——解析后规范化再编码。arg[0]="spki"/"pkcs8"，arg[1]=DER csv。
    // 返规范化 DER csv（error → 空）。
    sandbox.register_callback(
        "__zw_crypto_subtle_rsa_import",
        Box::new(|args: &[String]| -> String {
            let fmt = args.first().map(String::as_str).unwrap_or("");
            let der = args.get(1).map(String::as_str).unwrap_or("");
            crypto_subtle_rsa_import(fmt, der)
        }),
    );

    // RSA jwk 分量导入。arg[0..5]=n/e/d/p/q 大端字节 csv（d 空 = 公钥）。返 pkcs8（私）/
    // spki（公）DER csv（error → 空）。
    sandbox.register_callback(
        "__zw_crypto_subtle_rsa_jwk_import",
        Box::new(|args: &[String]| -> String {
            let get = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
            crypto_subtle_rsa_jwk_import(get(0), get(1), get(2), get(3), get(4))
        }),
    );

    // RSA 密钥属性。arg[0]=DER csv（spki/pkcs8 自动识别）。返 "<modulus bits>,<e 大端
    // 字节 csv>"（error → 空）。
    sandbox.register_callback(
        "__zw_crypto_subtle_rsa_key_attrs",
        Box::new(|args: &[String]| -> String {
            let der = args.first().map(String::as_str).unwrap_or("");
            crypto_subtle_rsa_key_attrs(der)
        }),
    );

    // RSA DER 转换。arg[0]=密钥 DER csv（spki/pkcs8 自动识别），arg[1]="spki"（私钥导
    // 公钥，公钥透传）/"pkcs8"（仅私钥）。返 DER csv（error → 空）。
    sandbox.register_callback(
        "__zw_crypto_subtle_rsa_export_der",
        Box::new(|args: &[String]| -> String {
            let der = args.first().map(String::as_str).unwrap_or("");
            let fmt = args.get(1).map(String::as_str).unwrap_or("");
            crypto_subtle_rsa_export_der(der, fmt)
        }),
    );

    // RSA jwk 导出。arg[0]=DER csv，arg[1]="1" 私钥 /"0" 公钥。返 `;` 分隔字段串
    // （公 n;e，私 n;e;d;p;q;dp;dq;qi；各字段为大端字节 csv）（error → 空）。
    sandbox.register_callback(
        "__zw_crypto_subtle_rsa_export_jwk",
        Box::new(|args: &[String]| -> String {
            let der = args.first().map(String::as_str).unwrap_or("");
            let want_private = args.get(1).map(String::as_str) == Some("1");
            crypto_subtle_rsa_export_jwk(der, want_private)
        }),
    );

    // `crypto.subtle.encrypt/decrypt("RSA-OAEP", ...)`。arg[0]=hash 名，arg[1]=mode
    // ("encrypt"/"decrypt")，arg[2]=key DER csv，arg[3]=label csv（可空），arg[4]=data csv。
    // 返密文/明文 csv（error → 空）。
    sandbox.register_callback(
        "__zw_crypto_subtle_rsa_oaep",
        Box::new(|args: &[String]| -> String {
            let hash = args.first().map(String::as_str).unwrap_or("");
            let mode = args.get(1).map(String::as_str).unwrap_or("");
            let key = args.get(2).map(String::as_str).unwrap_or("");
            let label = args.get(3).map(String::as_str).unwrap_or("");
            let data = args.get(4).map(String::as_str).unwrap_or("");
            crypto_subtle_rsa_oaep(hash, mode, key, label, data)
        }),
    );

    // `crypto.subtle.sign("RSA-PSS"/"RSASSA-PKCS1-v1_5", ...)`。arg[0]=hash 名，
    // arg[1]="pss"/"pkcs1v15"，arg[2]=saltLength（PSS），arg[3]=pkcs8 DER csv，
    // arg[4]=data csv。返签名 csv（error → 空）。
    sandbox.register_callback(
        "__zw_crypto_subtle_rsa_sign",
        Box::new(|args: &[String]| -> String {
            let hash = args.first().map(String::as_str).unwrap_or("");
            let pad = args.get(1).map(String::as_str).unwrap_or("");
            let salt: u32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
            let key = args.get(3).map(String::as_str).unwrap_or("");
            let data = args.get(4).map(String::as_str).unwrap_or("");
            crypto_subtle_rsa_sign(hash, pad, salt, key, data)
        }),
    );

    // `crypto.subtle.verify(...)`。arg[0]=hash 名，arg[1]="pss"/"pkcs1v15"，arg[2]=
    // saltLength，arg[3]=key DER csv（spki/pkcs8），arg[4]=签名 csv，arg[5]=data csv。
    // 返 "1"/"0"（key/参数 error → 空）。
    sandbox.register_callback(
        "__zw_crypto_subtle_rsa_verify",
        Box::new(|args: &[String]| -> String {
            let hash = args.first().map(String::as_str).unwrap_or("");
            let pad = args.get(1).map(String::as_str).unwrap_or("");
            let salt: u32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
            let key = args.get(3).map(String::as_str).unwrap_or("");
            let sig = args.get(4).map(String::as_str).unwrap_or("");
            let data = args.get(5).map(String::as_str).unwrap_or("");
            crypto_subtle_rsa_verify(hash, pad, salt, key, sig, data)
        }),
    );

    // `crypto.subtle.generateKey({name:"ECDSA"/"ECDH", namedCurve})`（webcrypto M4b）
    // ——EC 生成。arg[0]=namedCurve。返 pkcs8 DER csv（error → 空）。
    sandbox.register_callback(
        "__zw_crypto_subtle_ec_generate",
        Box::new(|args: &[String]| -> String {
            crypto_subtle_ec_generate(args.first().map(String::as_str).unwrap_or(""))
        }),
    );

    // EC spki/pkcs8 导入——解析后规范化再编码（OID 与曲线不匹配拒绝）。arg[0]=
    // namedCurve，arg[1]="spki"/"pkcs8"，arg[2]=DER csv。返规范化 DER csv（error → 空）。
    sandbox.register_callback(
        "__zw_crypto_subtle_ec_import",
        Box::new(|args: &[String]| -> String {
            let get = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
            crypto_subtle_ec_import(get(0), get(1), get(2))
        }),
    );

    // EC jwk 分量导入。arg[0]=namedCurve，arg[1]=x，arg[2]=y，arg[3]=d（空 = 公钥，
    // 各为大端字节 csv）。返 spki（公）/pkcs8（私）DER csv（error → 空）。
    sandbox.register_callback(
        "__zw_crypto_subtle_ec_jwk_import",
        Box::new(|args: &[String]| -> String {
            let get = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
            crypto_subtle_ec_jwk_import(get(0), get(1), get(2), get(3))
        }),
    );

    // EC DER 转换。arg[0]=namedCurve，arg[1]=密钥 DER csv（spki/pkcs8 自动识别），
    // arg[2]="spki"（私钥导公钥，公钥透传）/"pkcs8"（仅私钥）。返 DER csv（error → 空）。
    sandbox.register_callback(
        "__zw_crypto_subtle_ec_export_der",
        Box::new(|args: &[String]| -> String {
            let get = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
            crypto_subtle_ec_export_der(get(0), get(1), get(2))
        }),
    );

    // EC jwk 导出。arg[0]=namedCurve，arg[1]=DER csv，arg[2]="1" 私钥 /"0" 公钥。返
    // `;` 分隔字段串（公 x;y，私 x;y;d；各字段为大端字节 csv）（error → 空）。
    sandbox.register_callback(
        "__zw_crypto_subtle_ec_export_jwk",
        Box::new(|args: &[String]| -> String {
            let get = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
            crypto_subtle_ec_export_jwk(get(0), get(1), get(2) == "1")
        }),
    );

    // `crypto.subtle.sign("ECDSA", ...)`。arg[0]=namedCurve，arg[1]=pkcs8 DER csv，
    // arg[2]=prehash csv（shim 预算）。返 r||s 签名 csv（error → 空）。
    sandbox.register_callback(
        "__zw_crypto_subtle_ecdsa_sign",
        Box::new(|args: &[String]| -> String {
            let get = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
            crypto_subtle_ecdsa_sign(get(0), get(1), get(2))
        }),
    );

    // `crypto.subtle.verify("ECDSA", ...)`。arg[0]=namedCurve，arg[1]=spki DER csv，
    // arg[2]=prehash csv，arg[3]=签名 csv。返 "1"/"0"（key error → 空）。
    sandbox.register_callback(
        "__zw_crypto_subtle_ecdsa_verify",
        Box::new(|args: &[String]| -> String {
            let get = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
            crypto_subtle_ecdsa_verify(get(0), get(1), get(2), get(3))
        }),
    );

    // `crypto.subtle.deriveBits({name:"ECDH"}, ...)` 原语。arg[0]=namedCurve，
    // arg[1]=私钥 pkcs8 DER csv，arg[2]=对方公钥 spki DER csv。返共享点 x 坐标 csv
    // （error → 空）。
    sandbox.register_callback(
        "__zw_crypto_subtle_ecdh",
        Box::new(|args: &[String]| -> String {
            let get = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
            crypto_subtle_ecdh(get(0), get(1), get(2))
        }),
    );

    // OKP 家族（Ed25519/X25519，webcrypto M5）原语。arg[0] 恒算法名（kind）；
    // 字节桥同 EC——csv 十进制串，多字段 `;` 分隔。密钥材料零 tracing（零日志纪律）。
    // `crypto.subtle.generateKey({name:"Ed25519"|"X25519"}, ...)`：返 "raw 公钥
    // csv;pkcs8 DER csv"（error → 空）。
    sandbox.register_callback(
        "__zw_crypto_subtle_okp_generate",
        Box::new(|args: &[String]| -> String {
            crypto_subtle_okp_generate(args.first().map(String::as_str).unwrap_or(""))
        }),
    );
    // importKey spki/raw/pkcs8：arg[0]=kind，arg[1]=fmt，arg[2]=DER csv。返规范化
    // raw 公钥 / pkcs8 私钥 csv（error → 空）。
    sandbox.register_callback(
        "__zw_crypto_subtle_okp_import",
        Box::new(|args: &[String]| -> String {
            let get = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
            crypto_subtle_okp_import(get(0), get(1), get(2))
        }),
    );
    // importKey jwk 分量：arg[0]=kind，arg[1]=x csv，arg[2]=d csv（公钥空）。返 raw /
    // pkcs8 csv（d/x 失配或长度错 → 空）。
    sandbox.register_callback(
        "__zw_crypto_subtle_okp_jwk_import",
        Box::new(|args: &[String]| -> String {
            let get = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
            crypto_subtle_okp_jwk_import(get(0), get(1), get(2))
        }),
    );
    // exportKey spki/raw/pkcs8：arg[0]=kind，arg[1]=存储 csv，arg[2]=fmt。返 DER/raw
    // csv（error → 空）。
    sandbox.register_callback(
        "__zw_crypto_subtle_okp_export_der",
        Box::new(|args: &[String]| -> String {
            let get = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
            crypto_subtle_okp_export_der(get(0), get(1), get(2))
        }),
    );
    // exportKey jwk 分量：arg[0]=kind，arg[1]=存储 csv，arg[2]=want_private。返
    // "x csv"（公）/"x csv;d csv"（私）（error → 空）。
    sandbox.register_callback(
        "__zw_crypto_subtle_okp_export_jwk",
        Box::new(|args: &[String]| -> String {
            let get = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
            crypto_subtle_okp_export_jwk(get(0), get(1), get(2) == "1")
        }),
    );
    // `crypto.subtle.sign({name:"Ed25519"}, ...)`：arg[0]=私钥 pkcs8 csv，arg[1]=消息
    // csv。返 R||S 64 字节 csv（error → 空）。
    sandbox.register_callback(
        "__zw_crypto_subtle_ed25519_sign",
        Box::new(|args: &[String]| -> String {
            let get = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
            crypto_subtle_ed25519_sign(get(0), get(1))
        }),
    );
    // `crypto.subtle.verify({name:"Ed25519"}, ...)`：arg[0]=raw 公钥 csv，arg[1]=消息
    // csv，arg[2]=签名 csv。返 "1"/"0"（坏签名同 "0"——spec verify 无 reject 路径）。
    sandbox.register_callback(
        "__zw_crypto_subtle_ed25519_verify",
        Box::new(|args: &[String]| -> String {
            let get = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
            crypto_subtle_ed25519_verify(get(0), get(1), get(2))
        }),
    );
    // `crypto.subtle.sign({name:"Ed448", context?}, ...)`：arg[0]=私钥 pkcs8 csv，
    // arg[1]=消息 csv，arg[2]=context csv（<=255 字节）。返 114 字节 R||S csv。
    sandbox.register_callback(
        "__zw_crypto_subtle_ed448_sign",
        Box::new(|args: &[String]| -> String {
            let get = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
            crypto_subtle_ed448_sign(get(0), get(1), get(2))
        }),
    );
    // `crypto.subtle.verify({name:"Ed448", context?}, ...)`：arg[0]=raw 公钥 csv，
    // arg[1]=消息 csv，arg[2]=签名 csv，arg[3]=context csv。返 "1"/"0"。
    sandbox.register_callback(
        "__zw_crypto_subtle_ed448_verify",
        Box::new(|args: &[String]| -> String {
            let get = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
            crypto_subtle_ed448_verify(get(0), get(1), get(2), get(3))
        }),
    );
    // `crypto.subtle.deriveBits({name:"X25519"}, ...)`：arg[0]=私钥 pkcs8 csv，
    // arg[1]=对方 raw 公钥 csv。返共享 u 坐标 32 字节 csv（全零结果/解析失败 → 空）。
    sandbox.register_callback(
        "__zw_crypto_subtle_x25519",
        Box::new(|args: &[String]| -> String {
            let get = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
            crypto_subtle_x25519(get(0), get(1))
        }),
    );
    // `crypto.subtle.deriveBits({name:"X448"}, ...)`：arg[0]=私钥 pkcs8 csv，
    // arg[1]=对方 raw 公钥 csv。返共享 u 坐标 56 字节 csv（小阶点/全零结果/解析
    // 失败 → 空 ≡ OperationError；webcrypto-compat-v3 D1 拍板 2026-11-02）。
    sandbox.register_callback(
        "__zw_crypto_subtle_x448",
        Box::new(|args: &[String]| -> String {
            let get = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
            crypto_subtle_x448(get(0), get(1))
        }),
    );

    // ML 家族（ML-KEM/ML-DSA，webcrypto-compat-v3 D1 域切片）原语。arg[0] 恒算法
    // 名；字节桥同 OKP——csv 十进制串，多字段 `;` 分隔。密钥材料零 tracing（零日
    // 志纪律）。
    // `crypto.subtle.generateKey({name:"ML-KEM-*"|"ML-DSA-*"}, ...)`：返 "raw 公钥
    // csv;种子 csv"（error → 空）。
    sandbox.register_callback(
        "__zw_crypto_subtle_mlkem_generate",
        Box::new(|args: &[String]| -> String {
            crypto_subtle_mlkem_generate(args.first().map(String::as_str).unwrap_or(""))
        }),
    );
    // importKey spki/raw-public/pkcs8/raw-seed：arg[0]=算法名，arg[1]=fmt，
    // arg[2]=DER/raw csv。返 raw ek / 种子 csv（error → 空）。
    sandbox.register_callback(
        "__zw_crypto_subtle_mlkem_import",
        Box::new(|args: &[String]| -> String {
            let get = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
            crypto_subtle_mlkem_import(get(0), get(1), get(2))
        }),
    );
    // exportKey spki/pkcs8/raw-public/raw-seed：arg[0]=算法名，arg[1]=存储 csv，
    // arg[2]=fmt。返 DER/raw csv（error → 空）。
    sandbox.register_callback(
        "__zw_crypto_subtle_mlkem_export_der",
        Box::new(|args: &[String]| -> String {
            let get = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
            crypto_subtle_mlkem_export_der(get(0), get(1), get(2))
        }),
    );
    // `crypto.subtle.encapsulateBits({name:"ML-KEM-*"}, ...)`：arg[0]=算法名，
    // arg[1]=ek csv。返 "ct csv;ss csv"（error → 空）。
    sandbox.register_callback(
        "__zw_crypto_subtle_mlkem_encapsulate",
        Box::new(|args: &[String]| -> String {
            let get = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
            crypto_subtle_mlkem_encapsulate(get(0), get(1))
        }),
    );
    // `crypto.subtle.decapsulateBits({name:"ML-KEM-*"}, ...)`：arg[0]=算法名，
    // arg[1]=种子 csv，arg[2]=ct csv。返 ss csv（error → 空）。
    sandbox.register_callback(
        "__zw_crypto_subtle_mlkem_decapsulate",
        Box::new(|args: &[String]| -> String {
            let get = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
            crypto_subtle_mlkem_decapsulate(get(0), get(1), get(2))
        }),
    );
    // getPublicKey / jwk 配对校验：arg[0]=算法名，arg[1]=种子 csv。返 raw ek csv
    // （error → 空）。
    sandbox.register_callback(
        "__zw_crypto_subtle_mlkem_public_from_seed",
        Box::new(|args: &[String]| -> String {
            let get = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
            crypto_subtle_mlkem_public_from_seed(get(0), get(1))
        }),
    );
    sandbox.register_callback(
        "__zw_crypto_subtle_mldsa_generate",
        Box::new(|args: &[String]| -> String {
            crypto_subtle_mldsa_generate(args.first().map(String::as_str).unwrap_or(""))
        }),
    );
    sandbox.register_callback(
        "__zw_crypto_subtle_mldsa_import",
        Box::new(|args: &[String]| -> String {
            let get = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
            crypto_subtle_mldsa_import(get(0), get(1), get(2))
        }),
    );
    sandbox.register_callback(
        "__zw_crypto_subtle_mldsa_export_der",
        Box::new(|args: &[String]| -> String {
            let get = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
            crypto_subtle_mldsa_export_der(get(0), get(1), get(2))
        }),
    );
    // importKey jwk 分量：arg[0]=算法名，arg[1]=pub csv，arg[2]=priv csv（公钥
    // 空）。返 pk / 种子 csv（配对失配/长度错 → 空）。
    sandbox.register_callback(
        "__zw_crypto_subtle_mldsa_jwk_import",
        Box::new(|args: &[String]| -> String {
            let get = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
            crypto_subtle_mldsa_jwk_import(get(0), get(1), get(2))
        }),
    );
    sandbox.register_callback(
        "__zw_crypto_subtle_mldsa_public_from_seed",
        Box::new(|args: &[String]| -> String {
            let get = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
            crypto_subtle_mldsa_public_from_seed(get(0), get(1))
        }),
    );
    // `crypto.subtle.sign({name:"ML-DSA-*"}, ...)`：arg[0]=种子 csv，arg[1]=消息
    // csv，arg[2]=context csv（缺省空）。返 sigEncode csv（error → 空）。
    sandbox.register_callback(
        "__zw_crypto_subtle_mldsa_sign",
        Box::new(|args: &[String]| -> String {
            let get = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
            crypto_subtle_mldsa_sign(get(0), get(1), get(2), get(3))
        }),
    );
    // `crypto.subtle.verify({name:"ML-DSA-*"}, ...)`：arg[0]=pk csv，arg[1]=消息
    // csv，arg[2]=签名 csv，arg[3]=context csv。返 "1"/"0"（坏签名同 "0"——spec
    // verify 无 reject 路径）。
    sandbox.register_callback(
        "__zw_crypto_subtle_mldsa_verify",
        Box::new(|args: &[String]| -> String {
            let get = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
            crypto_subtle_mldsa_verify(get(0), get(1), get(2), get(3), get(4))
        }),
    );

    // `element.matches(selector)` / `element.closest(selector)`——元素查询 API（直接消费选择器引擎，
    // 含组合器）。elem_sel = 元素唯一选择器（proxy 持有），test_sel = 待测选择器。
    // 刀178：matches 改接 attr_fresh 视图路径（同 `__zw_query_all`）——原字符串路径
    // 对同 turn 属性写恒陈旧（伪类 :checked/:required 等无 JS 特判补偿臂——
    // s212/:focus/:modal/:defined/R4200 臂已补偿的面经本臂前各臂先行，不受影响）；
    // qSA(':checked') length=1 而 matches(':checked') false 的双通道分歧（探针
    // zz-diag-k178 d2/d3 实证）即本臂陈旧所致。id/name 重放排除保身份（见
    // [`with_query_view_doc_attr_fresh`]）。closest 保持字符串路径——s82 handle 链
    // 爬升钉面依赖「host miss → shim registry 回落」前提，视图命中改写返回 sel
    // 即破链（englib handle_element_closest_s82 实证），且无已知匹配面收益。
    let html = Arc::clone(dom_html);
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_matches",
        Box::new(move |args| {
            let elem_sel = args.first().map(String::from).unwrap_or_default();
            let test_sel = args.get(1).map(String::from).unwrap_or_default();
            with_query_view_doc_attr_fresh(&html, &m, |doc, _| {
                if element_matches_test_selector_doc(doc, &elem_sel, &test_sel) {
                    "1".into()
                } else {
                    "0".into()
                }
            })
        }),
    );

    // `CSSStyleSheet.cssRules` 读（R2808）——解析 `<style>` 元素文本 → StyleRule 序列化为
    // `\x1f`（规则间）/`\x1e`（selectorText·cssText）wire。供 shim document.styleSheets[].cssRules。
    // k147（css-mixins function-invalidation『Prepending a rule』）：wire 读面 pending 变更
    // 叠加——flushToOwner/cleanup 的写（SetText、createElement+replaceChild 结构换元）drain
    // 前不入快照，冷缓存 cssRules 读拿到旧元素文本 → flush 混入陈旧规则 → 同名 @function
    // collect 后扫胜（css-mixins-1 §2.1.1）裁决翻转。队列空零开销走原快照路径；非空走
    // [`query_style_text_from_pending_mutations`]（apply 按批序消费；叠加后元素不存在回落
    // 快照——只修「在但文本陈旧」，移除面语义不变）。
    let html = Arc::clone(dom_html);
    let mwire = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_style_rules",
        Box::new(move |args| {
            let sel = args.first().map(String::from).unwrap_or_default();
            let list = mwire.lock().unwrap_or_else(|e| e.into_inner());
            if list.is_empty() {
                drop(list);
                let snap = html.lock().unwrap_or_else(|e| e.into_inner());
                return style_rules_wire(&snap, &sel);
            }
            let snap = html.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(text) = query_style_text_from_pending_mutations(&snap, &list, &sel) {
                return style_rules_text(&text);
            }
            style_rules_wire(&snap, &sel)
        }),
    );

    // k147：sheet client cache 失效谓词（shim getRules 暖缓存校验）——pending 变更
    // apply 后会改写本 selector 元素文本（flush SetText / cleanup 结构换元）或结构
    // 类变异在场（元素换代，文本恒等时文本差分看不到——diag6/probe5『Deleting a
    // rule』实证）时返 '1'，shim 据此弃缓存重建（`__zw_style_rules` 读面 pending
    // 叠加保文本新鲜）。病灶：id 全局绑定按换代快照（NPO backing drain 换代刷新），
    // cleanup replaceChild 后 bare id 仍绑旧元素 wrapper → 同一 sheet 对象暖缓存
    // 短路（`if (rulesCache) return`）→ flushToOwner 按混入陈旧规则的缓存重建文本
    // → 同名 @function 后扫胜裁决翻转（css-mixins-1 §2.1.1）。队列空/'0' 恒快路径，
    // 既有行为零变化。
    // k148（css-mixins function-invalidation『Deleting a rule』）：**applied 漂移臂**
    // ——drain 后（gen bump）队列恒空，pending/结构双臂恒 '0'，而暖缓存内容（t2/t3
    // 的 CSSOM 写累积）≠ 快照当代元素（cleanup replaceChild 同 id 换元后快照＝原文）
    // → deleteRule 作用错代规则集（rules.n=2 删 0 剩 10px 实证）。shim 携**活缓存现
    // 序列化**（arg[1]，flushToOwner 同式 filter+join——构建期 wire 戳在 insertRule
    // 改缓存后≠缓存现态，判据页 t3 假阴性实证）作比对基准：host 双侧 canonical 化
    // 后 wire 比对，恒等 ⇔ 缓存内容即当前元素内容（同文本换元构造性同 wire＝无需
    // 失效），漂移即弃缓存重建。gen 门在 shim 侧（代际未变零回调 parse——R-baidu2
    // 重解析风暴预算守卫同口径）。
    let html = Arc::clone(dom_html);
    let mstale = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_style_rules_stale",
        Box::new(move |args| {
            let sel = args.first().map(String::from).unwrap_or_default();
            let cache_text = args.get(1);
            let list = mstale.lock().unwrap_or_else(|e| e.into_inner());
            if list.is_empty() && cache_text.is_none() {
                return "0".into();
            }
            let snap = html.lock().unwrap_or_else(|e| e.into_inner());
            if style_rules_stale_for(&snap, &list, &sel, cache_text.map(|s| s.as_str())) {
                "1".into()
            } else {
                "0".into()
            }
        }),
    );

    // R5114（P9-9 切片 2）：外部样式表（引擎合并 blob，ambient external css）规则 wire——
    // 供 shim document.styleSheets 的外部表条目读 cssRules（级联源同款 StyleRule 序列化）。
    // 空外部 CSS 返空串（shim 据此省略条目：无外部 CSS 的文档 styleSheets 语义逐位不变）。
    // DF-4（R5114 返修）：shim 的 styleSheets getter 每次访问都调本回调——wire 按精确
    // css 文本单槽记忆化（镜像 computed_style_cache 的 EXTERNAL_CSS_SHEET_MEMO 形态），
    // 同版本访问零重 parse；css 换版键失配即重算，无 stale 面。
    thread_local! {
        static EXTERNAL_STYLE_RULES_WIRE_MEMO: RefCell<TlsMemo<(std::sync::Arc<str>, std::sync::Arc<String>)>> =
            const { RefCell::new(std::mem::ManuallyDrop::new(None)) };
    }
    sandbox.register_callback(
        "__zw_style_rules_external",
        Box::new(|_args: &[String]| {
            let css = crate::js_dom_bridge::active_external_css();
            if css.is_empty() {
                return String::new();
            }
            EXTERNAL_STYLE_RULES_WIRE_MEMO.with(|cell| {
                if let Some((key, wire)) = cell.borrow().as_ref()
                    && **key == *css
                {
                    return (**wire).clone();
                }
                let wire = std::sync::Arc::new(style_rules_text(&css));
                **cell.borrow_mut() = Some((std::sync::Arc::clone(&css), std::sync::Arc::clone(&wire)));
                (*wire).clone()
            })
        }),
    );

    // s163（html-semantics M2）：原始 CSS 文本 → 规则 wire（`style_rules_text`）——
    // per-sheet styleSheets 通道（part03 `_zwSsExtSheetEntries`）的取回文本是 fetch
    // 原文（非 wire），part06 `_makeStyleSheet` 消费前经此转换（R5114 blob 通道的
    // `__zw_style_rules_external` 已在引擎侧转换，per-sheet 入口缺等价桥）。
    sandbox.register_callback(
        "__zw_style_rules_text",
        Box::new(|args: &[String]| {
            let css = args.first().map(String::as_str).unwrap_or_default();
            style_rules_text(css)
        }),
    );

    // js-dom M4 R113：`CSSStyleSheet.cssRules` 的 handle 版——createElement('style') 后 append 入
    // head 的 CSS-in-JS / WPT prefixed-animation 形态（无 selector，owner 是 handle）。规则源 =
    // mutation 历史（CreateElement 后的 SetTextOnHandle / SetInnerHtmlOnHandle latest-wins），
    // 经既有 `query_inner_html_from_mutations` 取文本 + `style_rules_text` 解析。
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_style_rules_handle",
        Box::new(move |args| {
            let handle = args.first().map(String::from).unwrap_or_default();
            let mut text = shared_state_inner_html(&m, &handle).unwrap_or_default();
            if text.is_empty() {
                text = query_history_text(&handle);
            }
            if text.is_empty() {
                return String::new();
            }
            style_rules_text(&text)
        }),
    );

    let html = Arc::clone(dom_html);
    sandbox.register_callback(
        "__zw_closest",
        Box::new(move |args| {
            let elem_sel = args.first().map(String::from).unwrap_or_default();
            let test_sel = args.get(1).map(String::from).unwrap_or_default();
            let snap = html.lock().unwrap_or_else(|e| e.into_inner());
            closest_matching_selector(&snap, &elem_sel, &test_sel)
        }),
    );

    // Constructable stylesheets（CSSOM）：shim `document.adoptedStyleSheets` /
    // `ShadowRoot.adoptedStyleSheets` 汇总规则文本下发——装 [`crate::js_dom_bridge::
    // ACTIVE_ADOPTED_CSS`] 进程级共享槽（js worker 线程写、渲染线程 collect 读，
    // R-t2qq 返修 D1），collect_stylesheets 在 document `<style>` 表之后级联。
    // shim 全量重推（非增量），无条件覆盖。
    sandbox.register_callback(
        "__zw_set_adopted_css",
        Box::new(|args: &[String]| {
            crate::js_dom_bridge::set_active_adopted_css(args.first().map(String::as_str).unwrap_or_default());
            String::new()
        }),
    );

    // s158（html-semantics M2）：shim link rel/href 状态变化后的外链 CSS 活链路——
    // shim 以 `_zwSsRecomputeExt` 按当前 live stylesheet link 集（helper 取回的表文本
    // overlay）重算合并文本全量下发，装 [`crate::js_dom_bridge::ACTIVE_EXTERNAL_CSS`]
    // 同槽（P9-9 快照臂装填点不变，此处是页面期反应面）。css 变化经 gCS 代际缓存键
    // 分量（computed_style_cache P9-9）驱动级联重收集。生产 renderer 多进程路径的
    // SetDomSnapshot 恢复臂目前只覆盖 adopted 槽——外链槽的反应面更新与快照恢复的
    // 组合语义未建模（FIXME，runner/headless 通道先落地）。
    sandbox.register_callback(
        "__zw_set_external_css",
        Box::new(|args: &[String]| {
            crate::js_dom_bridge::set_active_external_css(args.first().map(String::as_str).unwrap_or_default());
            String::new()
        }),
    );

    // s167（html-semantics M2）：外链 overlay 的结构化条目通道——shim `_zwSsRecomputeExt`
    // 以 wire（`\u{1}` 分记录、`\u{0}` 分 selector/text）下发按源序收集的 (selector,
    // 表文本) 条目，装 [`crate::js_dom_bridge::ACTIVE_EXTERNAL_CSS_ENTRIES`] 槽（内部
    // 同步派生 blob 文本，legacy 通道字节同构）。回调缺失（旧 shim）回落
    // `__zw_set_external_css` blob 通道，语义同现状。
    sandbox.register_callback(
        "__zw_set_external_css_entries",
        Box::new(|args: &[String]| {
            let wire = args.first().map(String::as_str).unwrap_or_default();
            let entries: Vec<(String, String)> = wire
                .split('\u{1}')
                .filter(|rec| !rec.is_empty())
                .filter_map(|rec| {
                    let mut fields = rec.splitn(2, '\u{0}');
                    let sel = fields.next()?.to_string();
                    let text = fields.next()?.to_string();
                    (!sel.is_empty()).then_some((sel, text))
                })
                .collect();
            crate::js_dom_bridge::set_active_external_css_entries(entries);
            String::new()
        }),
    );

    // s168（html-semantics M2）：shadow 作用域外链条目通道——shim `_zwSsRecomputeExt`
    // 逐 shadow root 枚举 link（rel 令牌 + href 非空 + overlay 表文本在册），wire
    //（`\u{1}` 分记录、`\u{0}` 分 host 键/sel/text）下发，装
    // [`crate::js_dom_bridge::ACTIVE_SHADOW_CSS_ENTRIES`] 槽。CSS Scoping：shadow 表
    // 只作用本树，独立于文档表通道（不掺 blob 派生）。回调缺失（旧 shim）静默——
    // shadow 级联整体缺位，与 commit 1 空表语义一致。
    sandbox.register_callback(
        "__zw_set_shadow_css_entries",
        Box::new(|args: &[String]| {
            let wire = args.first().map(String::as_str).unwrap_or_default();
            let entries: Vec<(String, String, String)> = wire
                .split('\u{1}')
                .filter(|rec| !rec.is_empty())
                .filter_map(|rec| {
                    let mut fields = rec.splitn(3, '\u{0}');
                    let host = fields.next()?.to_string();
                    let sel = fields.next()?.to_string();
                    let text = fields.next()?.to_string();
                    (!host.is_empty()).then_some((host, sel, text))
                })
                .collect();
            crate::js_dom_bridge::set_active_shadow_css_entries(entries);
            String::new()
        }),
    );

    // R-t2qq 二轮返修 D2：恢复钩子 host 侧——worker SetDomSnapshot 臂以 shim
    // `__zw_adopted_restore_text()` 的返回文本调用，把**当前页面真值**装回
    // [`crate::js_dom_bridge::ACTIVE_ADOPTED_CSS`]（SetDomSnapshot = 恢复而非清空，
    // 防回归注释见 apps/renderer/src/js_worker.rs SetDomSnapshot 臂——生产每帧发快照，
    // 清空挂本回调会令 adopted 最多存活一帧）。空参数（shim 缺恢复文本钩子：旧 shim /
    // eval 失败）→ 空串保守清空。
    sandbox.register_callback(
        "__zw_adopted_restore",
        Box::new(|args: &[String]| {
            crate::js_dom_bridge::set_active_adopted_css(args.first().map(String::as_str).unwrap_or_default());
            String::new()
        }),
    );

    // `element.querySelector(selector)` / `element.querySelectorAll(selector)`——元素**子树**作用域
    // （spec：仅后代，不含元素自身）。elem_sel = 元素唯一选择器，区别于文档作用域的 query_match/all。
    let html = Arc::clone(dom_html);
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_query_match_sub",
        Box::new(move |args| {
            let elem_sel = args.first().map(String::from).unwrap_or_default();
            let sel = args.get(1).map(String::from).unwrap_or_default();
            // js-dom M1 L2 R103：helper 类查询 live 化（_doc 变体）。
            // k353（wptfyi-dom）：子树查询接刀178 attr_fresh 模式——同 turn
            // removeAttribute 后元素 qS 恒返旧值元素（WPT
            // ParentNode-querySelector-attribute-change "change attribute" 六组
            // 定谳：`div.querySelector("[class]")` 期望 null 得旧命中）。文档级
            // qSA/matches 刀178 已接本模式（spec：查询反映现行 DOM；id/name 仍
            // 排除——身份属性补偿链权威不变，s81 拉真照常工作）。qS/qSA 子树
            // 两通道同切保持 spec「qS = qSA 首项」面内一致。
            // https://dom.spec.whatwg.org/#dom-parentnode-queryselector
            with_query_view_doc_attr_fresh(&html, &m, |doc, _| query_match_in_subtree_doc(doc, &elem_sel, &sel))
        }),
    );

    let html = Arc::clone(dom_html);
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_query_all_sub",
        Box::new(move |args| {
            let elem_sel = args.first().map(String::from).unwrap_or_default();
            let sel = args.get(1).map(String::from).unwrap_or_default();
            // OPTIMIZATION：同视图代际下重复的子树 querySelectorAll（bilibili 装载期
            // `head.getElementsByTagName('meta')` 的 308 次探测占 50ms）按
            // (视图键, elem_sel, sel) 记忆；键与 178 attr_fresh 视图同源
            // （dom_arc/mut_arc/count/drain_gen/view_gen/applied），任一变化即整体换代，
            // 结果与现算逐字节一致。
            let count = m.lock().unwrap_or_else(|e| e.into_inner()).len();
            let drain_gen = MUT_DRAIN_GEN.load(Ordering::Relaxed);
            let view_gen = DOM_VIEW_GEN.load(Ordering::Relaxed);
            let applied = MUT_APPLIED_CURSOR.with(|cursor| cursor.get());
            let mut hit: Option<String> = None;
            SUB_QUERY_ALL_MEMO.with(|slot| {
                let mut guard = slot.borrow_mut();
                let fresh = guard.as_ref().is_some_and(|(k, _)| {
                    Arc::ptr_eq(&k.0, &html)
                        && Arc::ptr_eq(&k.1, &m)
                        && k.2 == count
                        && k.3 == drain_gen
                        && k.4 == view_gen
                        && k.5 == applied
                });
                if !fresh {
                    **guard = Some((
                        (Arc::clone(&html), Arc::clone(&m), count, drain_gen, view_gen, applied),
                        std::collections::HashMap::new(),
                    ));
                }
                if let Some((_, map)) = guard.as_ref() {
                    hit = map.get(&elem_sel).and_then(|inner| inner.get(&sel)).cloned();
                }
            });
            if let Some(v) = hit {
                return v;
            }
            // k353：attr_fresh 同上（qSA 子树通道与 qS 子树通道视图一致）。
            let value =
                with_query_view_doc_attr_fresh(&html, &m, |doc, _| query_all_in_subtree_doc(doc, &elem_sel, &sel));
            SUB_QUERY_ALL_MEMO.with(|slot| {
                if let Some((_, map)) = slot.borrow_mut().as_mut() {
                    map.entry(elem_sel.clone())
                        .or_default()
                        .insert(sel.clone(), value.clone());
                }
            });
            value
        }),
    );

    // Form-associated listed controls，按 form owner 过滤并保持文档序。
    let html = Arc::clone(dom_html);
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_form_controls",
        Box::new(move |args| {
            let form = args.first().map(String::from).unwrap_or_default();
            with_query_view_doc(&html, &m, |doc, _| form_control_selectors_doc(doc, &form).join("|"))
        }),
    );

    // 解析期 form 元素指针关联（HTML §13.2.4.4）——控件 owner form 的唯一选择器
    // （无关联返空）。shim `.form` getter 的指针位兜底（本地 form 属性/祖先两路
    // 落空后调用；foster-parented form 与隐式闭合指针残留祖行走不可达）。
    let html = Arc::clone(dom_html);
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_parse_form_owner",
        Box::new(move |args| {
            let control = args.first().map(String::from).unwrap_or_default();
            with_query_view_doc(&html, &m, |doc, _| parse_form_owner_selector_doc(doc, &control))
        }),
    );

    // 解析期 parent 唯一选择器（HTML §4.10.18.3 form owner）——shim 指针关联的
    // reset-on-move 门：控件 live parent 选择器与本桥返回值不一致即指针关联已被
    // insertion/removing/moving steps 重置（foster 非祖先关联不满足早退条件）。
    let html = Arc::clone(dom_html);
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_parse_form_parent",
        Box::new(move |args| {
            let control = args.first().map(String::from).unwrap_or_default();
            with_query_view_doc(&html, &m, |doc, _| parse_form_parent_selector_doc(doc, &control))
        }),
    );

    // 元素遍历/导航 API：children/firstElementChild/lastElementChild/childElementCount（子列表）、
    // previousElementSibling/nextElementSibling（兄弟对）、contains（后代判定）。
    let html = Arc::clone(dom_html);
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_element_children",
        Box::new(move |args| {
            let elem_sel = args.first().map(String::from).unwrap_or_default();
            with_query_view_doc(&html, &m, |doc, _| element_children_selectors_doc(doc, &elem_sel))
        }),
    );

    let html = Arc::clone(dom_html);
    sandbox.register_callback(
        "__zw_element_siblings",
        Box::new(move |args| {
            let elem_sel = args.first().map(String::from).unwrap_or_default();
            let snap = html.lock().unwrap_or_else(|e| e.into_inner());
            with_query_doc_live_aware(&snap, true, |doc| element_sibling_selectors_doc(doc, &elem_sel))
        }),
    );

    // WC-M2（web-components goal）：template contents 视图——shim template.content 的
    // 子节点数据源（contents fragment 的 children，非 template 的 children——后者解析后
    // 恒空）。深形态 JSON（children 嵌套——contents 子 selector 二次定位不可达）。
    let html = Arc::clone(dom_html);
    sandbox.register_callback(
        "__zw_template_contents_deep",
        Box::new(move |args| {
            let elem_sel = args.first().map(String::from).unwrap_or_default();
            let snap = html.lock().unwrap_or_else(|e| e.into_inner());
            with_query_doc_live_aware(&snap, true, |doc| template_contents_json_doc(doc, &elem_sel))
        }),
    );

    // 主文档浅版（保留兼容命名；消费面已切深版）。
    let html = Arc::clone(dom_html);
    sandbox.register_callback(
        "__zw_template_contents",
        Box::new(move |args| {
            let elem_sel = args.first().map(String::from).unwrap_or_default();
            let snap = html.lock().unwrap_or_else(|e| e.into_inner());
            with_query_doc_live_aware(&snap, true, |doc| template_contents_json_doc(doc, &elem_sel))
        }),
    );

    // s173（html-semantics M2）：parse 物化声明式 shadow root 的深 JSON（mode +
    // deep_entry_json 子树）——shim shadowRoot getter 首读镜像登记的数据源
    //（`_shadowRoots` 只登记 attachShadow 调用，声明式根此前 JS 视图不可见）。
    let html = Arc::clone(dom_html);
    sandbox.register_callback(
        "__zw_declarative_shadow_deep",
        Box::new(move |args| {
            let elem_sel = args.first().map(String::from).unwrap_or_default();
            let snap = html.lock().unwrap_or_else(|e| e.into_inner());
            with_query_doc_live_aware(&snap, true, |doc| declarative_shadow_deep_json_doc(doc, &elem_sel))
        }),
    );

    // 节点级遍历 API（含文本/注释节点）：childNodes/firstChild/lastChild（子列表）、
    // previousSibling/nextSibling（兄弟对）。JSON 序列化（文本内容含任意字符）。
    let html = Arc::clone(dom_html);
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_child_nodes",
        Box::new(move |args| {
            let elem_sel = args.first().map(String::from).unwrap_or_default();
            let snap = html.lock().unwrap_or_else(|e| e.into_inner());
            // js-dom R52：DOM 遍历族回调接 `with_query_doc` 缓存（旧每次全文档 re-parse，
            // `body.firstChild` 实测 1.2ms/次——testharness mega-case per-op 主成本）。
            // R5206（html-syntax-compat）：**raw 缺席 sel 回落查询视图**——属性/文本/tag
            // 族已走视图回放（R57：同批插入元素的 attr/text 可见），子视图独走 raw 快照；
            // document.write 流（R5001）每写步经 innerHTML/IAH 新建的容器 sel 在 raw 快照
            // 恒缺席，其 childNodes 恒空（ambiguous-ampersand written div k0）。存在性判定
            // 与子列表读共用同一 `with_query_doc` 缓存文档（解析命中缓存，增量为一次
            // selector 游走）；已存在节点保持 raw 读——identity/稳定语义不变。
            let raw_absent = with_query_doc_live_aware(&snap, true, |doc| !element_exists_doc(doc, &elem_sel));
            if raw_absent {
                // R3028 同款锁纪律：snap guard 须在查询视图构建（会再锁 html）前释放。
                drop(snap);
                return with_query_view_doc(&html, &m, |doc, _| child_nodes_json_doc(doc, &elem_sel));
            }
            with_query_doc_live_aware(&snap, true, |doc| child_nodes_json_doc(doc, &elem_sel))
        }),
    );

    // 文档根的前导注释（R317）——spec：doctype/文档元素前的 comment/PI 是 document 子节点。
    // 供 part06 `document.childNodes` getter 合成 [comments..., doctype, html]。
    // 文档 doctype 元数据（R317）——host 解析树真实 name/publicId/systemId。
    let html = Arc::clone(dom_html);
    sandbox.register_callback(
        "__zw_doc_doctype_json",
        Box::new(move |_args| {
            let snap = html.lock().unwrap_or_else(|e| e.into_inner());
            with_query_doc_live_aware(&snap, true, doc_doctype_json_doc)
        }),
    );

    let html = Arc::clone(dom_html);
    sandbox.register_callback(
        "__zw_doc_comments",
        Box::new(move |_args| {
            let snap = html.lock().unwrap_or_else(|e| e.into_inner());
            with_query_doc_live_aware(&snap, true, doc_top_level_comments_json_doc)
        }),
    );

    let html = Arc::clone(dom_html);
    sandbox.register_callback(
        "__zw_sibling_nodes",
        Box::new(move |args| {
            let elem_sel = args.first().map(String::from).unwrap_or_default();
            let snap = html.lock().unwrap_or_else(|e| e.into_inner());
            with_query_doc_live_aware(&snap, true, |doc| sibling_nodes_json_doc(doc, &elem_sel))
        }),
    );

    let html = Arc::clone(dom_html);
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_contains",
        Box::new(move |args| {
            let container_sel = args.first().map(String::from).unwrap_or_default();
            let other_sel = args.get(1).map(String::from).unwrap_or_default();
            if with_query_view_doc(&html, &m, |doc, served_stale| {
                let ctx = uniq_sel_ctx(&html, &m, doc, served_stale);
                element_contains_doc_cached(doc, ctx, &container_sel, &other_sel)
            }) {
                "1".into()
            } else {
                "0".into()
            }
        }),
    );

    // `element.parentNode` / `parentElement`——元素父唯一选择器（修正旧 stub 恒返 body）。
    let html = Arc::clone(dom_html);
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_parent",
        Box::new(move |args| {
            let _t_cb = crate::rect_bridge::rect_timing::RTimer::start("parent_time");
            let elem_sel = args.first().map(String::from).unwrap_or_default();
            crate::rect_bridge::rect_timing::count("parent");
            with_query_view_doc(&html, &m, |doc, served_stale| {
                let ctx = uniq_sel_ctx(&html, &m, doc, served_stale);
                parent_selector_for_doc_cached(doc, ctx, &elem_sel)
            })
        }),
    );

    // impl-010 follow：__zw_parent_site 位点计数（popover/command/visibility 三
    // shim 走查位点的归因数据；独立静态量）。
    static PARENT_SITE_POPOVER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static PARENT_SITE_COMMAND: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static PARENT_SITE_VISIBILITY: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static PARENT_SITE_OTHER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    // impl-010 follow（bundle RFC 路径 2 前置）：per-site 计数 + 批量祖先链。
    // `__zw_parent_site(site, sel)`——与 __zw_parent 同逻辑，按 shim 调用位点
    // 计数（位点归因数据）。
    // `__zw_parent_chain(sel, max_depth)`——一次往返返回最多 max_depth 层的祖先
    // 身份链（`|` 分隔；根元素落裸名 `html`；空段=链断）。bundle RFC 路径 2：
    // popovertarget/commandfor 祖先走查批量化（可见性链走查的 display/gCS 面
    // 需 style system，本原型只供身份链，后续扩展）。
    let html = Arc::clone(dom_html);
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_parent_site",
        Box::new(move |args| {
            let site = args.first().map(String::from).unwrap_or_default();
            let elem_sel = args.get(1).map(String::from).unwrap_or_default();
            let counter: &'static std::sync::atomic::AtomicU64 = match site.as_str() {
                "popover" => &PARENT_SITE_POPOVER,
                "command" => &PARENT_SITE_COMMAND,
                "visibility" => &PARENT_SITE_VISIBILITY,
                _ => &PARENT_SITE_OTHER,
            };
            counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            crate::rect_bridge::rect_timing::count(match site.as_str() {
                "popover" => "parent_site/popover",
                "command" => "parent_site/command",
                "visibility" => "parent_site/visibility",
                _ => "parent_site/other",
            });
            with_query_view_doc(&html, &m, |doc, served_stale| {
                let ctx = uniq_sel_ctx(&html, &m, doc, served_stale);
                parent_selector_for_doc_cached(doc, ctx, &elem_sel)
            })
        }),
    );
    let html = Arc::clone(dom_html);
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_parent_chain",
        Box::new(move |args| {
            let elem_sel = args.first().map(String::from).unwrap_or_default();
            let max_depth = args.get(1).and_then(|s| s.parse::<usize>().ok()).unwrap_or(0).min(64);
            crate::rect_bridge::rect_timing::count("parent_chain");
            with_query_view_doc(&html, &m, |doc, served_stale| {
                let ctx = uniq_sel_ctx(&html, &m, doc, served_stale);
                parent_chain_for_doc_cached(doc, ctx, &elem_sel, max_depth)
            })
        }),
    );
    let html = Arc::clone(dom_html);
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_find_ancestor_with_attr",
        Box::new(move |args| {
            let site = args.first().map(String::from).unwrap_or_default();
            let elem_sel = args.get(1).map(String::from).unwrap_or_default();
            let attr = args.get(2).map(String::from).unwrap_or_default();
            let max_depth = args.get(3).and_then(|s| s.parse::<usize>().ok()).unwrap_or(0).min(64);
            let counter: &'static std::sync::atomic::AtomicU64 = match site.as_str() {
                "popover" => &PARENT_SITE_POPOVER,
                "command" => &PARENT_SITE_COMMAND,
                _ => &PARENT_SITE_OTHER,
            };
            counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            crate::rect_bridge::rect_timing::count(match site.as_str() {
                "popover" => "find_ancestor/popover",
                "command" => "find_ancestor/command",
                _ => "find_ancestor/other",
            });
            with_query_view_doc(&html, &m, |doc, served_stale| {
                let ctx = uniq_sel_ctx(&html, &m, doc, served_stale);
                find_ancestor_with_attr_for_doc_cached(doc, ctx, &elem_sel, &attr, max_depth)
            })
        }),
    );

    // HTML 规范「Window 上的命名属性访问」：带 id 的元素与四 name-able 元素（embed/
    // form/img/object 非空 name——slice28 RP-1 建；iframe 不入本面，其名走 child
    // navigable 通道由 R139 `__zwRegisterNamedIframes` 委托 contentWindow 值，
    // slice33 I-1 曾误收、缺陷轮 B-1 撤出）作为全局变量可访问
    // （`<div id="container">` → JS 裸标识符 `container`）。shim 据此在脚本执行前
    // 安装 `globalThis[id] = getElementById(id)`（仅合法标识符、不覆盖已存在全局）。
    // https://html.spec.whatwg.org/multipage/window-object.html#named-access-on-the-window-object
    let html = Arc::clone(dom_html);
    sandbox.register_callback(
        "__zw_collect_ids",
        Box::new(move |_args| {
            let snap = html.lock().unwrap_or_else(|e| e.into_inner());
            with_query_doc_live_aware(&snap, true, collect_element_ids_doc)
        }),
    );
    // slice30（RP-1 同名多命中面）：多命中名清单（≥2 named object 同名，树序首现）。
    // shim `_installNamedAccess` 对这些名安装 HTMLCollection（spec 取值算法多命中返
    // 集合）；单命中名仍走 `__zw_collect_ids` 元素路径。
    // https://html.spec.whatwg.org/multipage/window-object.html#named-access-on-the-window-object
    let html = Arc::clone(dom_html);
    sandbox.register_callback(
        "__zw_collect_ids_multi",
        Box::new(move |_args| {
            let snap = html.lock().unwrap_or_else(|e| e.into_inner());
            with_query_doc_live_aware(&snap, true, collect_element_ids_multi_doc)
        }),
    );
    let _ = sandbox.execute("if (typeof __zwInstallNamedAccess === 'function') __zwInstallNamedAccess();");

    let html = Arc::clone(dom_html);
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_get_attr",
        Box::new(move |args| {
            if args.len() < 2 {
                return String::new();
            }
            // R57（FV M3）：快照读用 applied view——同批插入（insertAdjacentHTML 等）的
            // 元素属性可见（type/required 等约束读取；SetFormValue 在 apply 中 no-op——
            // .value= 不脏污 defaultValue 语义保持）。
            with_query_view_doc(&html, &m, |doc, served_stale| {
                let ctx = uniq_sel_ctx(&html, &m, doc, served_stale);
                query_attr_from_html_doc_cached(doc, ctx, &args[0], &args[1])
            })
        }),
    );

    // R2995：sel-based `getAttribute` 专用 latest-wins 变体。区别于 `__zw_get_attr`（纯快照，供 defaultValue /
    // role / aria / value 懒初始化等反射 getter，须稳定读快照避免 .value= 脏污 defaultValue——SetFormValue 在
    // apply 中 no-op，applied view 同样稳定），本回调先 consult 变更列表（同批 setAttribute/removeAttribute
    // 在 render apply 前不入快照），命中 SetAttr→新值 / RemoveAttr→空串（absent）；无命中回落 **applied view**
    //（R57 FV M3：同批插入元素的结构属性可见）。闭合 removeAttribute 后 getAttribute 仍返旧值的 stale gap（R2993）。
    // OP-139：热路径经 [`resolved_attr_lw`] 共享备忘（TAG_MEMO 同键族），override/快查语义不变。
    let html = Arc::clone(dom_html);
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_get_attr_lw",
        Box::new(move |args| {
            if args.len() < 2 {
                return String::new();
            }
            resolved_attr_lw(&html, &m, &args[0], &args[1]).unwrap_or_default()
        }),
    );

    // P1a form input：真实 tag 名查询（shim `_tagFromSel` 对 id-only 选择器等仅启发式猜测，
    // `__zw_text_input` 需真实 tag 判 INPUT/TEXTAREA）。
    // R-baidu3：`__zw_get_tag` 是 jQuery/Sizzle 风暴的最热回调（单事件 6 万+ 次），
    // 走两层 O(1) 化——TAG_MEMO 备忘（同视图键 sel 直接命中）→ with_query_view_doc
    // （epoch 键 O(1) 视图文档命中 + live 直读）。
    let html = Arc::clone(dom_html);
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_get_tag",
        Box::new(move |args| {
            let sel = args.first().map(String::from).unwrap_or_default();
            let count = m.lock().unwrap_or_else(|e| e.into_inner()).len();
            let drain_gen = MUT_DRAIN_GEN.load(Ordering::Relaxed);
            let view_gen = DOM_VIEW_GEN.load(Ordering::Relaxed);
            if let Some(tag) = TAG_MEMO.with(|slot| {
                slot.borrow()
                    .as_ref()
                    .filter(|(k, _)| {
                        Arc::ptr_eq(&k.0, &html)
                            && Arc::ptr_eq(&k.1, &m)
                            && k.2 == count
                            && k.3 == drain_gen
                            && k.4 == view_gen
                    })
                    .and_then(|(_, map)| map.get(&sel).cloned())
            }) {
                return tag;
            }
            let tag = with_query_view_doc(&html, &m, |doc, served_stale| {
                let ctx = uniq_sel_ctx(&html, &m, doc, served_stale);
                find_by_selector_cached(doc, ctx, &sel)
                    .map(|node| element_local_name(doc, node))
                    .unwrap_or_default()
                    .to_owned()
            });
            TAG_MEMO.with(|slot| {
                let mut guard = slot.borrow_mut();
                let stale = guard
                    .as_ref()
                    .map(|(k, _)| {
                        !(Arc::ptr_eq(&k.0, &html)
                            && Arc::ptr_eq(&k.1, &m)
                            && k.2 == count
                            && k.3 == drain_gen
                            && k.4 == view_gen)
                    })
                    .unwrap_or(true);
                if stale {
                    **guard = Some((
                        (Arc::clone(&html), Arc::clone(&m), count, drain_gen, view_gen),
                        HashMap::new(),
                    ));
                }
                guard.as_mut().expect("entry ensured").1.insert(sel, tag.clone());
            });
            tag
        }),
    );

    // R185（js-dom M4）：sel 元素的 namespace 查询（svg/MathML 等非 HTML ns 的
    // namespaceURI getter + cloneNode ns 保留）。
    // R-baidu3：NS_MEMO 备忘 + 快照零拷贝借用（原实现每次 436KB clone——风暴路径
    // getPrototypeOf 8 万次/事件的内存 churn 主力之一）。
    // R-baidu3 视图戳：`__zw_dom_view_stamp` → "epoch:ptr:count:drain:gen" 小字符串，
    // 同视图恒同串。shim 侧全树枚举（baidu scanAndDoRender 每次 resolve 重扫）以它为
    // 缓存键：戳不变 ⇒ 视图未变 ⇒ 直接复用上次枚举的代理数组/tag 表，**免 400KB
    // payload 调用与 2 万代理重建**（V8 主 GC 风暴——MarkCompact 100% CPU 自旋百秒
    // 级——的分配源头）。ptr 项 = dom_html Arc 身份（同注册内换代必换 Arc）；count 项
    // = mutations 尾长；epoch 项 = REG_EPOCH（跨注册 Arc 地址复用 ABA 防御）；drain 项
    // = MUT_DRAIN_GEN（drain 后重长回同 count 内容可不同——与视图缓存精确命中键同
    // 族，缺项会把 pre-drain 枚举当同视图复用）；gen 项 = DOM_VIEW_GEN（就地换代必
    // 换——R358/R3243，Arc 身份对 `*snap = html` 视而不见）。
    {
        let html = Arc::clone(dom_html);
        let m = Arc::clone(mutations);
        let epoch = REG_EPOCH.fetch_add(1, Ordering::Relaxed);
        sandbox.register_callback(
            "__zw_dom_view_stamp",
            Box::new(move |_args| {
                let ptr = Arc::as_ptr(&html) as usize;
                let count = m.lock().unwrap_or_else(|e| e.into_inner()).len();
                let drain_gen = MUT_DRAIN_GEN.load(Ordering::Relaxed);
                let view_gen = DOM_VIEW_GEN.load(Ordering::Relaxed);
                format!("{epoch:x}:{ptr:x}:{count}:{drain_gen:x}:{view_gen}")
            }),
        );
    }
    let html = Arc::clone(dom_html);
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_get_ns",
        Box::new(move |args| {
            let sel = args.first().map(String::from).unwrap_or_default();
            let count = m.lock().unwrap_or_else(|e| e.into_inner()).len();
            let drain_gen = MUT_DRAIN_GEN.load(Ordering::Relaxed);
            let view_gen = DOM_VIEW_GEN.load(Ordering::Relaxed);
            if let Some(ns) = NS_MEMO.with(|slot| {
                slot.borrow()
                    .as_ref()
                    .filter(|(k, _)| {
                        Arc::ptr_eq(&k.0, &html)
                            && Arc::ptr_eq(&k.1, &m)
                            && k.2 == count
                            && k.3 == drain_gen
                            && k.4 == view_gen
                    })
                    .and_then(|(_, map)| map.get(&sel).cloned())
            }) {
                return ns;
            }
            // 视图文档权威（与 __zw_get_tag 同源）：pending IAH/innerHTML 插入的 SVG/
            // MathML 元素在静态快照不可见，视图重放后按真实 ns 返回。历史「live 视图
            // 构建消费 mutation 队列」副作用已由 with_query_view_doc 缓存/重放语义
            // 消解；TAG/QUERY 共用同一条查询路径。
            let ns = with_query_view_doc(&html, &m, |doc, _| query_ns_from_html_doc(doc, &sel));
            NS_MEMO.with(|slot| {
                let mut guard = slot.borrow_mut();
                let stale = guard
                    .as_ref()
                    .map(|(k, _)| {
                        !(Arc::ptr_eq(&k.0, &html)
                            && Arc::ptr_eq(&k.1, &m)
                            && k.2 == count
                            && k.3 == drain_gen
                            && k.4 == view_gen)
                    })
                    .unwrap_or(true);
                if stale {
                    **guard = Some((
                        (Arc::clone(&html), Arc::clone(&m), count, drain_gen, view_gen),
                        HashMap::new(),
                    ));
                }
                guard.as_mut().expect("entry ensured").1.insert(sel, ns.clone());
            });
            ns
        }),
    );

    // R5000 片 c（html-syntax-compat P5）：`document.characterSet`——dom_html 快照的
    // encoding_label（解析期 `<meta charset>` 预扫描产物，spec encoding sniffing meta
    // prescan 片段）经 encoding_rs 归一为编码名。shim 主文档视图的旧常量 'UTF-8'
    // 遮蔽原生 getter（part06）——shim 改读本回调。s122：无标签回落**空串**（falsy
    // 让位）——shim 侧 head innerHTML meta 嗅探回退（runner/testharness 通道 harness
    // 前导注入会把 meta 挤出解析期 prescan 窗，快照 label 缺失但 head 内 meta 仍在；
    // script-charset-02 判据面），嗅探仍落空由 shim 兜底 'UTF-8'。回调返 truthy 值
    // 时 shim 直读（R5000 判据面零变化）。
    let html = Arc::clone(dom_html);
    sandbox.register_callback(
        "__zw_get_character_set",
        Box::new(move |_args: &[String]| -> String {
            let snap_guard = html.lock().unwrap_or_else(|e| e.into_inner());
            with_query_doc(&snap_guard, |doc| {
                doc.encoding_label()
                    .and_then(|l| encoding_rs::Encoding::for_label(l.as_bytes()))
                    .map(|e| e.name().to_string())
                    .unwrap_or_default()
            })
        }),
    );

    // `getComputedStyle(el).getPropertyValue(prop)`——计算样式（display/position/visibility/
    // opacity + 颜色族）。**per-snapshot + per-drain-generation + per-style-version 缓存**：
    // (html_key, drain_gen, style_version) → (selector → ComputedStyle)。Document 非 Send（含
    // observer/listener 闭包 + html5ever tendril `Cell`），不能入 `Send + Sync` 闭包；故只缓存
    // `ComputedStyle`（纯值类型，Send）。同 html 同 selector 命中 → 仅 serialize（O(1)）；新
    // selector → 经 `with_cached_document_styles`
    //（E14 per-generation TLS 缓存，parsed doc 按 (html, drain_gen, style_version) 代际复用）
    // 提取并存入。html 变（新 snapshot）/ drain 前进 / inline style mutation 变 → 换代重算。
    let html = Arc::clone(dom_html);
    let m = Arc::clone(mutations);
    // P9-9/R5107：键并入外部 CSS（Arc<str>）——同 html 同代但 css 换代（快照臂重装）
    // 时 per-selector 短路不得返旧代样式。
    // R-t2qq：键并入 adopted CSS（constructable stylesheets，页面 setter 全量重推）——
    // 同理，短路线不含 adopted 键会返 stale 旧代样式。
    // s167：键并入外链条目表（结构化 overlay 槽）——派生 blob 字节巧合相等时仍须
    // 换代，理由同 computed_style_cache 键分量。
    let cs_cache: Arc<
        Mutex<
            Option<(
                String,
                usize,
                usize,
                Arc<str>,
                Arc<str>,
                Arc<Vec<(String, String)>>,
                Arc<Vec<(String, String, String)>>,
                // k509：视图代际分量——select picker 开合态经
                // RUNNER_SELECT_OPEN_SELECTOR 变化 bump DOM_VIEW_GEN（开合无 DOM
                // mutation，无既有失效源），per-selector 短路键不含该分量会在开合
                // 翻转后返 stale（`:open` 级联 + `::picker(select)` 外观槽双双依赖
                // 本失效面——appearance 变化关 picker 的懒校验读 gCS 前必换代）。
                usize,
                // g19：值附 sibling 位（CSS Values 5 §tree-counting）——命中复用通道
                // 同样以 sibling ctx 序列化（tree-counting 页 #test 连续多次查询，
                // 仅 populate 次带 ctx 会让后续查询 fail-soft ''）。
                HashMap<String, (ComputedStyle, Option<(u64, u64)>)>,
            )>,
        >,
    > = Arc::new(Mutex::new(None));
    sandbox.register_callback(
        "__zw_get_computed_style",
        Box::new(move |args| {
            if args.len() < 2 {
                return String::new();
            }
            let sel = &args[0];
            let prop = &args[1];
            // 刀k436（wptfyi-html）：第四参 = id 重锚 lookup 键（可缺省）。shim 侧
            // gCS 入口在章键（`__zwSelector` 冻结形）与元素现 id 漂移且 overlay
            // qSA 唯一时传 `#新id`——consult/echo/动画三表全通道保持章键（注册键
            // 未随改名迁移，换键会丢 consult 命中），仅 per-selector 值缓存与
            // cascade find 走新键（槽 doc 重放后 canonical sel 已换 `#新id`，章键
            // 恒 miss → 回落 inline/UA 链——id-attribute「CSS association is via
            // the new ID」双案根因）。缺省/空串 = 未重锚，逐位旧行为。
            let lookup_sel = args
                .get(3)
                .map(|s| s.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or(sel.as_str());
            // kc5r105 刀 ε gen2：第三参 `'floor'`＝CSM 通道 floor 截断形（part10
            // computedStyleMap width/height 面直呼；gCS 串通道两参恒 half-down 形，
            // 双通道双形语义见 computed_style_cache::used_size_from_border_box 尾注）。
            let floor_form = args.get(2).map(|s| s == "floor").unwrap_or(false);
            // k377：第三参 `'cascade'`＝WAAPI underlying 预读专用口径（shim
            // part03 und 构造对 sizing 六属性透传）——跳过动画三 consult、
            // pair/单值 fold、width/height/margin/inset/grid used-value echo
            // 全链，直读 computed 串化（保 %/auto/min-content 形；gCS 默认
            // 口径的 used 折叠把 `height:10%` 折成布局 px、auto 折成 0px，
            // WAAPI 预合成域据此做端点代数会静默丢 % 项/把 neutral 底值
            // 折 0px——height-composition 16F、height-interpolation neutral
            // 3F 根因）。与 'floor'（CSM 截断形）、伪元素形互斥同参位。
            let cascade_form = args.get(2).map(|s| s == "cascade").unwrap_or(false);
            // k38406：第三参 `'csm'`＝computedStyleMap computed 面口径（part10
            // Typed OM transform 臂直呼）——动画 consult 串保函数列表形（
            // css-transforms-2 computed value = as specified；不走 k239 gCS
            // matrix 升形——gCS resolved 口径 matrix 形不合 Typed OM reify），
            // 静态侧落 computed 串化。与 'floor'/'cascade' 同参位互斥。
            // https://drafts.css-houdini.org/css-typed-om-1/#reify-a-stylepropertyvalue
            let csm_form = args.get(2).map(|s| s == "csm").unwrap_or(false);
            // k133（CSSOM-1 §dom-window-getcomputedstyle 第二参透传）：第三参伪元素形
            // 与 kc5r105 'floor' 形互斥双语义分派。命中名单 → 读取 originating
            // element 伪元素存储槽投影（serialize_pseudo_element_property），其余伪
            // 元素不透传，保持本体回落行为。k134 起与 handle 通道同归一同名单。
            // k133 第三参伪元素归一；k136 扩面：first-line/first-letter 存储槽 +
            // 异种槽表（backdrop/details-content/file-selector-button/grammar-error/
            // highlight(name)/search-text/spelling-error/target-text）＋highlight()
            // 实参归一——归一逻辑单点在
            // [`super::computed_style::normalize_pseudo_element_arg`]（两通道同口径）。
            let pseudo_elt = args
                .get(2)
                .map(|s| s.as_str())
                .and_then(super::computed_style::normalize_pseudo_element_arg);
            // M2-S2a：动画查询覆盖先于级联与缓存（整体替代——与 compositor「干净基线上
            // 采样」镜像，RFC §2.1）。命中即返回采样值（动画属性零底层计算）；未命中
            // （flag 关 / 属性未导出）回落既有级联路径零干扰。k178：伪元素读形跳过
            //（伪样式不参与宿主动画采样导出——k134 handle 通道同口径，伪元素投影
            // 先于元素级通道）。
            if pseudo_elt.is_none()
                && let Some(value) = super::computed_style_cache::query_style_override(sel, prop)
            {
                return value;
            }
            let snap = html.lock().unwrap_or_else(|e| e.into_inner());
            // R3030：style_version = mutations.len()（脚本内单调递增，单调反映 inline style 变更）。
            // 与快照一同作 cache key：任一变化 → 重算时把 inline style mutation 子集顺序 apply 到
            // parsed doc 后再 cascade（latest-wins，语义同 render），闭合 `el.style.X=` 后 gCS 读 stale。
            let style_version = m.lock().unwrap_or_else(|e| e.into_inner()).len();
            // E14：drain 代际并入 doc 缓存键——mutation 队列 drain 后重长回同 len 但内容
            // 可不同（与视图缓存精确命中键同理由，见 MUT_DRAIN_GEN 注）。
            let doc_drain_gen = MUT_DRAIN_GEN.load(std::sync::atomic::Ordering::Relaxed);
            // P9-9：当前代外部 CSS（快照臂装填，同代内稳定）。
            let css = crate::js_dom_bridge::active_external_css();
            // R-t2qq：当前代 adopted 规则文本（shim `__zw_set_adopted_css` 重推）。
            let adopted = crate::js_dom_bridge::active_adopted_css();
            // s167：当前代外链条目表（结构化 overlay 槽，与 blob 非同源更新）。
            let entries = crate::js_dom_bridge::active_external_css_entries();
            // s168：当前代 shadow 作用域条目表——下层代际缓存已作键分量，本 map 不
            // 并键会在 shadow 条目单独变化时返 stale（同 entries 分量理由）。
            let shadow_entries = crate::js_dom_bridge::active_shadow_css_entries();
            // k509：当前视图代际（select picker 开合 bump，见 cs_cache 键注）。
            let cur_view_gen = DOM_VIEW_GEN.load(std::sync::atomic::Ordering::Relaxed);
            let mut cache = cs_cache.lock().unwrap_or_else(|e| e.into_inner());
            // html 变 / drain 前进 / style_version 变 / 外部 CSS 变 / adopted 变 /
            // 外链条目表变 / shadow 条目表变 → 清空 per-selector 缓存，重置 key。
            // drain_gen 并键（PR #83 复核遗留收口）：drain 后队列重长回同 len 但内容
            // 可不同，已缓存 selector 走本 map 短路先于 doc 级代际缓存，键不含
            // drain_gen 则返 stale。
            let need_reset = cache.as_ref().is_none_or(|(h, g, v, c, a, e, se, vg, _)| {
                h != &*snap
                    || *g != doc_drain_gen
                    || *v != style_version
                    || *c != css
                    || *a != adopted
                    || **e != *entries
                    || **se != *shadow_entries
                    || *vg != cur_view_gen
            });
            if need_reset {
                *cache = Some((
                    (*snap).clone(),
                    doc_drain_gen,
                    style_version,
                    css,
                    adopted,
                    entries,
                    shadow_entries,
                    cur_view_gen,
                    HashMap::new(),
                ));
            }
            let (_, _, _, _, _, _, _, _, map) = cache.as_mut().expect("cs cache populated");
            // 同 selector 命中 → 直接 serialize（O(1)）——g19：带 populate 时缓存的
            // sibling 位（同元素多次查询逐次带 ctx，tree-counting 叶不 fail-soft）。
            if let Some((style, sibling)) = map.get(lookup_sel) {
                // k178（CSSOM-1 §dom-window-getcomputedstyle 第二参）：伪元素读形
                // 先于动画/echo 元素级通道投影——伪样式不参与 WAAPI/transition/
                // CSSA 咨询、used-value echo、min-auto、insets、grid resolved 等
                // 元素级通道（k134 handle 通道同口径，其投影位在 consult 前实证）。
                // 此前投影位在 echo 门后：伪元素 width/height 读形被宿主 used
                // echo 拦截恒返宿主 rect 值（勘形四探针实证 `::before` height
                // 恒宿主 used 0px 而 display 落投影 'block'——门序违本通道
                // k133 注释声明口径）。伪元素无布局 rect（view 通道无伪盒），
                // 槽计算值串化即正确投影。
                // https://drafts.csswg.org/cssom-1/#dom-window-getcomputedstyle
                if let Some(pseudo) = &pseudo_elt {
                    return serialize_pseudo_element_property(style, pseudo, prop, *sibling).unwrap_or_default();
                }
                // k377：cascade 口径早退——computed 直读（见上方第三参注）。
                if cascade_form {
                    return super::computed_style::serialize_computed_property_with_sibling(style, prop, *sibling);
                }
                // WAAPI JS 动画注册表咨询（wptfyi-css 动画值进 gCS 刀，2026-11-15）
                // ——命中返回插值覆盖值（缓存基样式零污染）；表空 O(1) None 落
                // 既有级联序列化零干扰。位置同 M2-S2a query_style_override 镜像：
                // 动画值整体替代该属性，不与底层级联混合。KC-5-r5 K-fold：命中串
                // 为折叠集关键字 ∩ width/height → 假想值折叠 used px（序不变，
                // 折叠 None 回落下方 echo 静态通道）。
                // k180 端点对折叠（r74 K-FOLD-EXIT，selector 通道前置）：三 lane
                // 端点对 → 域门 → 双端布局折叠 px lerp；开区间中点值归本臂，
                // 端点钳（t≤0/t≥1 单值链 raw calc-size 串）由下方单值 post-fold
                // 折叠域臂承责。域外/折叠 None 回落单值链零漂移。
                let pair_px = super::computed_style_cache::fold_sizing_pair_for_selector(
                    sel,
                    prop,
                    style,
                    snap.as_str(),
                    doc_drain_gen,
                    style_version,
                    || m.lock().unwrap_or_else(|e| e.into_inner()).clone(),
                    floor_form,
                );
                // k186：pair 折叠 declined 抑制位 take（consult 构建位消费，
                // js_anim 先答短路亦不漏）——真置位跳过本 lane 单值臂（% 基
                // 不定未启动过渡恒终值，gCS 回落静态终值）。
                let transition_declined = super::transition_registry::take_pair_fold_declined();
                // 刀 k38434：parent=None（下方 cssa 命中臂同口径——本 lane 不持
                // 父 computed，端点解析走 base 同式近似）。
                let consult = super::js_anim_registry::query_override_for_sel(sel, prop, style, None, *sibling)
                    .or_else(|| {
                        // CSS Transition 咨询（wptfyi-css Transition 通道刀，2026-11-16）——同
                        // jsanim consult 位镜像：活跃过渡条目按墙钟插值覆盖，表空 O(1) None。
                        if transition_declined {
                            None
                        } else {
                            super::transition_registry::query_override_for_sel(sel, prop, style, *sibling)
                        }
                    })
                    .or_else(|| {
                        // CSS Animations 声明式咨询（wptfyi-css 刀 E，2026-11-17）——
                        // @keyframes + animation-* 的同步读通道（cssa_registry 模块注释）；
                        // 无 animation-name 元素 O(1) None 零干扰。parent=None（刀 K1）：
                        // animation-name 写入 bump style_version 清 per-selector map，start
                        // 锚定恒落下方 miss 路径（doc+styles 在场传父 computed）；本命中
                        // 臂 ENTRIES 已锚 start 不再消费 parent。
                        super::cssa_registry::query_override_for_sel(sel, prop, style, None, *sibling)
                    });
                // k38406：'csm' 口径早退——动画 consult 串保函数列表形，静态侧
                // 落 computed 串化（computedStyleMap computed 面，见上方第三参注）。
                if csm_form {
                    return consult
                        .or_else(|| {
                            Some(super::computed_style::serialize_computed_property_with_sibling(
                                style, prop, *sibling,
                            ))
                        })
                        .unwrap_or_default();
                }
                // k239：transform 咨询串 gCS 读面 matrix 升形（分通道补面）。
                let consult = super::computed_style::gcs_face_transform_override(prop, consult);
                // k268：动画 consult 串 % 涉 inset（定位元素）used 绝对化——
                // 门（inset 四属性 ∧ 定位 ∧ 含 '%'）外直通零漂移；门内解析不出
                // 回落 None→下方既有 echo 链。
                // https://drafts.csswg.org/cssom-1/#resolved-value-special-case-property-like-top
                let consult = super::computed_style_insets::consult_inset_used_for_selector(
                    prop,
                    consult,
                    style,
                    sel,
                    snap.as_str(),
                    doc_drain_gen,
                    style_version,
                    || m.lock().unwrap_or_else(|e| e.into_inner()).clone(),
                );
                // k282：动画 consult 串 origin 族盒解析升形——cssa/waapi keyframe
                // 与 transition 采纳串是 %/calc 保形，而计算值百分比相对自身
                // border box、Chromium gCS 全形解析 px（期望侧静态读经 K280/K281
                // echo 已是 px 形）；门集与回落语义见
                // computed_style_perspective_origin::consult_origin_box_resolve_for_selector。
                // https://drafts.csswg.org/css-transforms-1/#transform-origin-property
                let consult = super::computed_style_perspective_origin::consult_origin_box_resolve_for_selector(
                    sel,
                    prop,
                    consult,
                    style,
                    snap.as_str(),
                    doc_drain_gen,
                    style_version,
                    || m.lock().unwrap_or_else(|e| e.into_inner()).clone(),
                );
                let chosen = pair_px.or_else(|| {
                    super::computed_style_cache::fold_consult_for_selector(
                        consult,
                        sel,
                        prop,
                        style,
                        snap.as_str(),
                        doc_drain_gen,
                        style_version,
                        || m.lock().unwrap_or_else(|e| e.into_inner()).clone(),
                    )
                });
                if let Some(v) = chosen {
                    return v;
                }
                // gCS width/height used-value echo（CALC-SIZE-RESOLVED-S1，
                // 2026-11-21）——CSSOM-1 §resolved value：非 inline/none 元素
                // width/height resolved value = used value。动画三咨询未命中后、
                // 静态级联串化前按布局 rect 回填 used px（门集与回落语义见
                // computed_style_cache::used_size_for_selector）。
                // https://drafts.csswg.org/cssom-1/#resolved-value-special-case-property-width-height
                if let Some(v) = super::computed_style_cache::used_size_for_selector(
                    sel,
                    prop,
                    style,
                    snap.as_str(),
                    doc_drain_gen,
                    style_version,
                    || m.lock().unwrap_or_else(|e| e.into_inner()).clone(),
                    floor_form,
                ) {
                    return v;
                }
                // gCS min-width/min-height 'auto' resolved 0px 门（CALC-SIZE-RESOLVED-S3，
                // 2026-11-21）——cssom §resolved value + csswg #11716：computed `auto`
                // 默认 0px，aspect-ratio 指定/flex·grid item 保 `auto`，display:none
                // 自身或祖先恒 0px（门序见 computed_style_cache::min_size_auto_resolved_for_selector）。
                if let Some(v) = super::computed_style_cache::min_size_auto_resolved_for_selector(
                    sel,
                    prop,
                    style,
                    snap.as_str(),
                    doc_drain_gen,
                    style_version,
                    || m.lock().unwrap_or_else(|e| e.into_inner()).clone(),
                ) {
                    return v;
                }
                // gCS inset 族 resolved-value echo（CSSOM-INSETS-USEDECHO v1，
                // 2026-11-22）——CSSOM-1 §resolved value：定位元素 top/right/bottom/
                // left resolved = used（布局 rect 读回）。门集与回落语义见
                // computed_style_insets::resolved_inset_for_selector。
                // https://drafts.csswg.org/cssom-1/#resolved-value-special-case-property-like-top
                if let Some(v) = super::computed_style_insets::resolved_inset_for_selector(
                    sel,
                    prop,
                    style,
                    snap.as_str(),
                    doc_drain_gen,
                    style_version,
                    || m.lock().unwrap_or_else(|e| e.into_inner()).clone(),
                ) {
                    return v;
                }
                // gCS margin 族/width resolved-value echo（CSSOM-MARGIN-USEDECHO
                // k237＋k302 width 扩展）——CSSOM-1 §resolved value：margin 四
                // 属性与 width resolved = used（块流语境 Calc 形按父 content 宽
                // 求值；width 负值 clamp 0）。门集与回落语义见
                // computed_style_margins::resolved_used_length_for_selector。
                // https://drafts.csswg.org/cssom-1/#resolved-values
                if let Some(v) = super::computed_style_margins::resolved_used_length_for_selector(
                    sel,
                    prop,
                    style,
                    snap.as_str(),
                    doc_drain_gen,
                    style_version,
                    || m.lock().unwrap_or_else(|e| e.into_inner()).clone(),
                ) {
                    return v;
                }
                // gCS grid-template-* subgrid 声明值 resolved 通道（刀 k380）——
                // css-grid-2 §grid-subgrid-children：非 grid 容器回落原文回显；
                // grid 容器父非 grid 归 "none"；lanes 轴按 span 展开线名。咨询位
                // 在 used-px 通道（刀 A'）前——subgrid 声明值不得落 taffy 轨道串。
                // https://drafts.csswg.org/css-grid-2/#grid-subgrid-children
                if let Some(v) = super::computed_style_cache::grid_subgrid_resolved_for_selector(
                    sel,
                    prop,
                    style,
                    snap.as_str(),
                    doc_drain_gen,
                    style_version,
                    || m.lock().unwrap_or_else(|e| e.into_inner()).clone(),
                ) {
                    return v;
                }
                // gCS grid-template-columns/rows resolved used-value echo（刀 A'，
                // css-grid 81 页盘子）——CSSOM resolved value special case + CSS
                // Grid §7.2.6：生成 grid 容器盒的元素 resolved = used 轨道 px 串
                //（隐式轨在内）；非 grid/display:none resolved = computed 回落静
                // 态串化。门集与缓存见 computed_style_cache::grid_resolved_for_selector。
                // https://drafts.csswg.org/css-grid-1/#resolved-track-list
                if let Some(v) = super::computed_style_cache::grid_resolved_for_selector(
                    sel,
                    prop,
                    style,
                    snap.as_str(),
                    doc_drain_gen,
                    style_version,
                    || m.lock().unwrap_or_else(|e| e.into_inner()).clone(),
                ) {
                    return v;
                }
                // gCS perspective-origin resolved-value echo（K280，2026-12-05）——
                // cssom §resolved value + css-transforms-2 §perspective-origin-
                // property：计算值百分比相对自身 border box，Chromium gCS 全形
                // 解析 px。门集与回落语义见
                // computed_style_perspective_origin::resolved_perspective_origin_for_selector。
                // https://drafts.csswg.org/css-transforms-2/#perspective-origin-property
                if let Some(v) = super::computed_style_perspective_origin::resolved_perspective_origin_for_selector(
                    sel,
                    prop,
                    style,
                    snap.as_str(),
                    doc_drain_gen,
                    style_version,
                    || m.lock().unwrap_or_else(|e| e.into_inner()).clone(),
                ) {
                    return v;
                }
                // k133：伪元素读取投影已前移至命中臂首（k178——echo 门序修正，
                // 此处仅剩本体 serialize）。k239：gCS 读面分通道（transform
                // matrix face）。
                return super::computed_style::serialize_gcs_property_with_sibling(style, prop, *sibling);
            }
            // 未命中：E14 per-generation 缓存（parsed doc + 全文档样式按 (html, drain_gen,
            // style_version) 代际复用，同代际新 selector 仅 O(节点) 查找——真站每 tick 几十
            // 个新 selector 不再各触发一次全量 parse+cascade）内提取该 selector 的
            // ComputedStyle 并入 per-selector map，再 serialize。P104：变更队列按需 clone
            //（[`with_cached_document_styles_lazy`]）——代际命中时主函数不消费 mutations，
            // 热 path 不再每 miss 付全队列 clone；换代分支闭包内 clone 后即释放锁，
            // 重算不持 mutation 锁（语义同前）。
            let compute_lookup = |doc: &zero_dom::Document,
                                  styles: &std::collections::HashMap<
                zero_dom::NodeId,
                zero_style_system::ComputedStyle,
            >| {
                // 刀k436：cascade find 走重锚键（同第四参注——章键在改名后恒
                // miss，槽 doc 重放已把 id 落盘到新键）。
                find_by_selector(doc, lookup_sel).and_then(|node| {
                    styles.get(&node).map(|style| {
                        let sibling = Some(zero_style_system::sibling_position(doc, node));
                        // CSS Transition 登记（wptfyi-css Transition 通道刀，
                        // 2026-11-16）：前值取 per-identity 最近 gCS 观测
                        //（css-transitions §2 before-change style；per-selector
                        // map 换代即清，会被 harness 两阶段穿插读清掉前值——
                        // per-identity 快照只在本元素读点更新，穿插写零干扰）。
                        // 登记期严格门过滤非插值对，echo 池零扰动。
                        // r80 刀 R2 锚定保留读（View 通道同批）→ 刀k314 锚滞留
                        // 修复收口：锚**无条件**前移（每次观测＝样式变化事件，
                        // css-transitions-1 §2 before-change style＝上一事件值，
                        // <https://drafts.csswg.org/css-transitions-1/#before-change-style>）。
                        // 机制未确立读保留的旧判据（tp 空冻结）由 registry
                        // EARLY-EQ 回退臂复刻 outcome（末次观测被 to-read 推到
                        // 目标态时回退 PREV_STYLE 前一观测；properties-value
                        // 「must not be target value after start」防线不破），
                        // calc-size 锚滞留形（discard 观测被冻结丢弃 → from
                        // 错代）由前移臂修复。首次读存种子。
                        if let Some(prev) =
                            super::transition_registry::peek_last_style(super::transition_registry::World::Gen, sel)
                        {
                            let _ = super::transition_registry::register_from_style_change_with_styles(
                                super::transition_registry::World::Gen,
                                sel,
                                &prev,
                                style,
                                doc,
                                node,
                                styles,
                            );
                        }
                        super::transition_registry::store_last_style(
                            super::transition_registry::World::Gen,
                            sel,
                            style,
                        );
                        (
                            // k133：伪元素读取投影同命中路径口径。
                            if let Some(pseudo) = &pseudo_elt {
                                serialize_pseudo_element_property(style, pseudo, prop, sibling).unwrap_or_default()
                            } else {
                                // k239：gCS 读面分通道（transform matrix face）。
                                super::computed_style::serialize_gcs_property_with_sibling(style, prop, sibling)
                            },
                            (style.clone(), sibling),
                            // 刀 K1：父元素 computed 快照（animation-name 写入
                            // bump style_version 清 map → start 锚定恒落本
                            // miss 路径，此处 doc+styles 在场可解析）。
                            doc.parent_node(node).and_then(|pid| styles.get(&pid)).cloned(),
                        )
                    })
                })
            };
            let applied_cursor = MUT_APPLIED_CURSOR.with(|cursor| cursor.get()).min(style_version);
            let hit = if style_version > applied_cursor {
                match super::computed_style_cache::try_with_pending_view_styles(
                    &snap,
                    doc_drain_gen,
                    style_version,
                    cur_view_gen,
                    applied_cursor,
                    |from| {
                        let full = m.lock().unwrap_or_else(|e| e.into_inner()).clone();
                        if from == 0 {
                            full
                        } else {
                            full[from.min(full.len())..].to_vec()
                        }
                    },
                    &compute_lookup,
                ) {
                    Some(fast) => fast,
                    None => with_cached_document_styles_lazy(
                        &snap,
                        doc_drain_gen,
                        style_version,
                        || m.lock().unwrap_or_else(|e| e.into_inner()).clone(),
                        |doc, styles| compute_lookup(doc, styles),
                    ),
                }
            } else {
                with_cached_document_styles_lazy(
                    &snap,
                    doc_drain_gen,
                    style_version,
                    || m.lock().unwrap_or_else(|e| e.into_inner()).clone(),
                    |doc, styles| compute_lookup(doc, styles),
                )
            };
            let Some((value, entry, parent_style)) = hit else {
                return String::new();
            };
            // k377：cascade 口径早退——填充串即 computed 口径
            //（serialize_gcs_property_with_sibling＝transform face + computed
            // 直读），下方 consult/fold/echo 链全部跳过（同命中臂早退语义）。
            if cascade_form {
                return value;
            }
            // WAAPI JS 动画注册表咨询（同 cache-hit 臂）——以新算基样式查覆盖值，
            // 条目照常入缓存（基样式缓存零污染）。
            // 刀 k38434：父 computed（下方 cssa 刀 K1 同款——'inherit' 端点解析源）。
            let anim_override =
                super::js_anim_registry::query_override_for_sel(sel, prop, &entry.0, parent_style.as_ref(), entry.1);
            // CSS Transition 咨询（同 cache-hit 臂镜像）——以新算基样式查覆盖值。
            let trans_override = super::transition_registry::query_override_for_sel(sel, prop, &entry.0, entry.1);
            // CSS Animations 声明式咨询（同 cache-hit 臂镜像，刀 E）；刀 K1 传父
            // computed（'inherit' 端点解析源）。k240：sibling ctx（entry.1 咨询点
            // 既有值，同 js_anim 臂口径）。
            let cssa_override =
                super::cssa_registry::query_override_for_sel(sel, prop, &entry.0, parent_style.as_ref(), entry.1);
            // KC-5-r5 K-fold（2026-11-23）：三咨询首命中折叠集关键字 ∩ width/height
            // → 假想值折叠 used px（entry move 前消费基样式；序=原三臂返回序）。
            // 折叠 None 回落下方 used-size echo 静态通道。
            // k180 端点对折叠（同 cache-hit 臂镜像，selector 通道前置）：三 lane
            // 端点对 → 域门 → 双端布局折叠 px lerp；开区间中点值归本臂，端点钳由
            // 下方单值 post-fold 折叠域臂承责。域外/折叠 None 回落单值链零漂移。
            let pair_px = super::computed_style_cache::fold_sizing_pair_for_selector(
                sel,
                prop,
                &entry.0,
                snap.as_str(),
                doc_drain_gen,
                style_version,
                || m.lock().unwrap_or_else(|e| e.into_inner()).clone(),
                floor_form,
            );
            let consult = pair_px.or_else(|| {
                // k186：pair 折叠 declined 抑制位 take（miss 臂 trans_override
                // 先于 pair_px 计算——取位在 consult 构建位消费）——真置位剔除
                // 本 lane 单值臂（% 基不定未启动过渡恒终值，gCS 回落静态）。
                let trans_override = if super::transition_registry::take_pair_fold_declined() {
                    None
                } else {
                    trans_override
                };
                super::computed_style_cache::fold_consult_for_selector(
                    anim_override.or(trans_override).or(cssa_override),
                    sel,
                    prop,
                    &entry.0,
                    snap.as_str(),
                    doc_drain_gen,
                    style_version,
                    || m.lock().unwrap_or_else(|e| e.into_inner()).clone(),
                )
            });
            // k38406：'csm' 口径早退（cache-miss 臂镜像，语义同 cache-hit 臂注）。
            if csm_form {
                return consult
                    .or_else(|| {
                        Some(super::computed_style::serialize_computed_property_with_sibling(
                            &entry.0, prop, entry.1,
                        ))
                    })
                    .unwrap_or_default();
            }
            // k239：transform 咨询串 gCS 读面 matrix 升形（分通道补面）。
            let consult = super::computed_style::gcs_face_transform_override(prop, consult);
            // k268：动画 consult 串 % 涉 inset（定位元素）used 绝对化（同
            // cache-hit 臂镜像）——门外直通零漂移；门内解析不出回落 None→
            // 下方既有 echo 链。
            // https://drafts.csswg.org/cssom-1/#resolved-value-special-case-property-like-top
            let consult = super::computed_style_insets::consult_inset_used_for_selector(
                prop,
                consult,
                &entry.0,
                sel,
                snap.as_str(),
                doc_drain_gen,
                style_version,
                || m.lock().unwrap_or_else(|e| e.into_inner()).clone(),
            );
            // k282：动画 consult 串 origin 族盒解析升形（同 cache-hit 臂镜像）。
            // https://drafts.csswg.org/css-transforms-1/#transform-origin-property
            let consult = super::computed_style_perspective_origin::consult_origin_box_resolve_for_selector(
                sel,
                prop,
                consult,
                &entry.0,
                snap.as_str(),
                doc_drain_gen,
                style_version,
                || m.lock().unwrap_or_else(|e| e.into_inner()).clone(),
            );
            // gCS width/height used-value echo（CALC-SIZE-RESOLVED-S1，同 cache-hit
            // 臂镜像）——静态串化 `value` 返回前按布局 rect 回填 used px。先算后
            // 返：entry 在 map.insert 被 move，echo 咨询须在 move 前消费 &entry.0；
            // 返回位仍在动画三咨询后（spec 序：动画覆盖整体替代先于 used 回填）。
            let used_size_echo = super::computed_style_cache::used_size_for_selector(
                sel,
                prop,
                &entry.0,
                snap.as_str(),
                doc_drain_gen,
                style_version,
                || m.lock().unwrap_or_else(|e| e.into_inner()).clone(),
                floor_form,
            );
            // gCS min-width/min-height 'auto' resolved 0px 门（CALC-SIZE-RESOLVED-S3，
            // 同 cache-hit 臂镜像）——先算后返：entry 在 map.insert 被 move，咨询须在
            // move 前消费 &entry.0；返回位仍在动画三咨询与 S1 echo 后（spec 序不扰）。
            let min_size_echo = super::computed_style_cache::min_size_auto_resolved_for_selector(
                sel,
                prop,
                &entry.0,
                snap.as_str(),
                doc_drain_gen,
                style_version,
                || m.lock().unwrap_or_else(|e| e.into_inner()).clone(),
            );
            // gCS inset 族 resolved-value echo（CSSOM-INSETS-USEDECHO v1，同
            // cache-hit 臂镜像）——先算后返：entry 在 map.insert 被 move，咨询须在
            // move 前消费 &entry.0；返回位在动画三咨询与 S1/S3 echo 后（spec 序不扰）。
            let insets_echo = super::computed_style_insets::resolved_inset_for_selector(
                sel,
                prop,
                &entry.0,
                snap.as_str(),
                doc_drain_gen,
                style_version,
                || m.lock().unwrap_or_else(|e| e.into_inner()).clone(),
            );
            // gCS margin 族/width resolved-value echo（CSSOM-MARGIN-USEDECHO
            // k237＋k302 width 扩展，同 cache-hit 臂镜像）——先算后返：entry 在
            // map.insert 被 move，咨询须在 move 前消费 &entry.0；返回位在动画三
            // 咨询与 S1/S3/insets echo 后（spec 序不扰）。
            // https://drafts.csswg.org/cssom-1/#resolved-values
            let margin_echo = super::computed_style_margins::resolved_used_length_for_selector(
                sel,
                prop,
                &entry.0,
                snap.as_str(),
                doc_drain_gen,
                style_version,
                || m.lock().unwrap_or_else(|e| e.into_inner()).clone(),
            );
            // gCS grid-template-* subgrid 声明值 resolved 通道（刀 k380，同
            // cache-hit 臂镜像）——先算后返：entry 在 map.insert 被 move，咨询
            // 须在 move 前消费 &entry.0；咨询位在 used-px 通道前。
            // https://drafts.csswg.org/css-grid-2/#grid-subgrid-children
            let subgrid_echo = super::computed_style_cache::grid_subgrid_resolved_for_selector(
                sel,
                prop,
                &entry.0,
                snap.as_str(),
                doc_drain_gen,
                style_version,
                || m.lock().unwrap_or_else(|e| e.into_inner()).clone(),
            );
            // gCS grid-template-columns/rows resolved used-value echo（刀 A'，同
            // cache-hit 臂镜像）——先算后返：entry 在 map.insert 被 move，咨询须
            // 在 move 前消费 &entry.0；返回位在三咨询与 S1/S3/insets echo 后
            //（spec 序不扰）。
            // https://drafts.csswg.org/css-grid-1/#resolved-track-list
            let grid_echo = super::computed_style_cache::grid_resolved_for_selector(
                sel,
                prop,
                &entry.0,
                snap.as_str(),
                doc_drain_gen,
                style_version,
                || m.lock().unwrap_or_else(|e| e.into_inner()).clone(),
            );
            // gCS perspective-origin resolved-value echo（K280，同 cache-hit 臂
            // 镜像）——先算后返：entry 在 map.insert 被 move，咨询须在 move 前
            // 消费 &entry.0；返回位在三咨询与 S1/S3/insets/margin/grid echo 后
            //（spec 序不扰）。
            // https://drafts.csswg.org/css-transforms-2/#perspective-origin-property
            let origin_echo = super::computed_style_perspective_origin::resolved_perspective_origin_for_selector(
                sel,
                prop,
                &entry.0,
                snap.as_str(),
                doc_drain_gen,
                style_version,
                || m.lock().unwrap_or_else(|e| e.into_inner()).clone(),
            );
            // 刀k436：entry 按重锚键入缓存（同代际后续属性读短路线命中；章键旧条
            // 目随 need_reset 换代清空，无串档面——重锚验证 qSA count===1 保证
            // 同代际同键唯一归属）。
            map.insert(lookup_sel.to_string(), entry);
            // k178（同 cache-hit 臂口径）：伪元素读形闭包内已投影终值，宿主级
            // consult/echo 通道（动画/transition/CSSA/used/min-auto/insets/grid）
            // 全部以宿主 style/rect 为源——不消费，防宿主 used 值截胡投影。
            if pseudo_elt.is_some() {
                return value;
            }
            if let Some(v) = consult {
                return v;
            }
            if let Some(v) = used_size_echo {
                return v;
            }
            if let Some(v) = min_size_echo {
                return v;
            }
            if let Some(v) = insets_echo {
                return v;
            }
            if let Some(v) = margin_echo {
                return v;
            }
            if let Some(v) = subgrid_echo {
                return v;
            }
            if let Some(v) = grid_echo {
                return v;
            }
            if let Some(v) = origin_echo {
                return v;
            }
            value
        }),
    );

    // 刀k210（wptfyi-dom）：iframe-doc 作用域 gCS 通道——`__zw_iframe_computed_style(
    // docHtml, sel, prop, tablesJson[, markup])`（k210b：第 5 只 markup = shim 文档
    // 源流，quirks 模式推导——见尾部分派）。iframe srcdoc 文档只在 shim JS 侧解析（R255/
    // R220 双树），engine 主快照不含其树与 `<style>`——`__zw_get_computed_style`
    // 主快照通道对 iframe 字面量元素恒 ''（k117i 转发仅消抛，值仍空；
    // pseudo-class-defined 族 29F 根因）。本通道把 shim 序列化的文档 HTML 作为
    // 独立快照重放 [`computed_style_property`]，并按 `tablesJson` 注入 zero-dom
    // `:defined` registry 表（`DefinedTables`：autonomous 名 + customized
    // `(is, localName)` 对——`w.customElements.define` 升级态经 shim
    // `_zwCeDefTables` 取自 per-realm registry）跨 cascade 与 selector 定位两面
    // 生效。无缓存逐次重放（corpus 文档小；FIXME(k210+): per-doc html 键缓存同
    // E14 代际模型）。守卫 RAII 复位；解析失败返 ''（同 miss 口径）。
    // https://drafts.csswg.org/cssom-1/#dom-window-getcomputedstyle
    sandbox.register_callback(
        "__zw_iframe_computed_style",
        Box::new(|args| {
            if args.len() < 4 {
                return String::new();
            }
            let tables = match serde_json::from_str::<serde_json::Value>(&args[3]) {
                Ok(v) => zero_dom::DefinedTables {
                    auto: v
                        .get("auto")
                        .and_then(|a| a.as_array())
                        .map(|a| a.iter().filter_map(|n| n.as_str().map(String::from)).collect())
                        .unwrap_or_default(),
                    custom: v
                        .get("custom")
                        .and_then(|c| c.as_array())
                        .map(|c| {
                            c.iter()
                                .filter_map(|p| {
                                    let arr = p.as_array()?;
                                    Some((arr.first()?.as_str()?.to_string(), arr.get(1)?.as_str()?.to_string()))
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                },
                Err(_) => zero_dom::DefinedTables::default(),
            };
            let _guard = zero_dom::with_defined_tables(tables);
            // k210：第 5 参 = shim 侧文档源 markup（`_zwMarkup` || `_zwWriteStreamAll`）。
            // 旧 shim（4 参）不传——走无旗标路径（恒 NoQuirks），行为不变。
            if args.len() >= 5 {
                let base = args.get(5).map(String::as_str).unwrap_or("");
                let css = if base.is_empty() {
                    String::new()
                } else {
                    super::iframe_document_scroll::iframe_document_linked_css(&args[0], base)
                };
                super::computed_style::computed_style_property_with_mode_and_css(
                    &args[0], &args[1], &args[2], &args[4], &css,
                )
            } else {
                super::computed_style::computed_style_property(&args[0], &args[1], &args[2])
            }
        }),
    );

    // iframe 文档不进主页面布局。shim 读 html/body 的 scrollHeight 时把序列化文档
    // 交给本回调单独排版。返回 "width,height"；失败返回空串，shim 按 0 处理。
    // https://drafts.csswg.org/cssom-view/#dom-element-scrollheight
    sandbox.register_callback(
        "__zw_iframe_document_scroll_size",
        Box::new(|args| {
            if args.len() < 4 {
                return String::new();
            }
            let mut width = args[2].parse::<f32>().unwrap_or(0.0);
            let height = args[3].parse::<f32>().unwrap_or(0.0);
            // mutation 沙箱的 innerWidth 仍是 shim 默认 1280。渲染 viewport 已同步时，
            // 用它限制 iframe 文档布局宽度，避免评论区按更宽视口排版。
            let (host_w, _) = super::computed_style_cache::gcs_viewport_dims();
            if host_w > 0.0 && (width <= 0.0 || width > host_w as f32) {
                width = host_w as f32;
            }
            match super::iframe_document_scroll::iframe_document_scroll_size(&args[0], &args[1], width, height) {
                Some((scroll_width, scroll_height)) => format!("{scroll_width:.3},{scroll_height:.3}"),
                None => String::new(),
            }
        }),
    );

    // iframe 文档不进主页面布局：按需独立排版取元素几何（WebDriver 帧内元素 rect /
    // Actions origin 坐标）。返回 "x,y,w,h"；失败返回空串。
    sandbox.register_callback(
        "__zw_iframe_element_rect",
        Box::new(|args| {
            if args.len() < 5 {
                return String::new();
            }
            let width = args[3].parse::<f32>().unwrap_or(0.0);
            let height = args[4].parse::<f32>().unwrap_or(0.0);
            match super::iframe_document_scroll::iframe_document_element_rect(
                &args[0], &args[1], &args[2], width, height,
            ) {
                Some((x, y, w, h)) => format!("{x:.3},{y:.3},{w:.3},{h:.3}"),
                None => String::new(),
            }
        }),
    );

    // t-g2b R6：innerText 批量样式通道——子树全元素 display/visibility 一次往返
    // （`innertext_bulk_styles_doc` 记录流约定见其文档）。与 `__zw_get_computed_style`
    // 同一 (html, drain_gen, style_version, css/adopted/entries/shadow_entries) 代际
    // 键与同一 [`with_cached_document_styles_lazy`] 汇点——批量值与逐元素查询逐位
    // 一致（含四层覆盖 consult 镜像：query_style_override/js_anim/transition/cssa +
    // transition 观测登记）；不动 per-selector `cs_cache`（本通道零消费，后续逐元素
    // 查询仍走其代际命中短路）。重入契约同 gCS：`f` 体无 JS/宿主回流。
    let html = Arc::clone(dom_html);
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_innertext_styles",
        Box::new(move |args| {
            if args.is_empty() || args[0].is_empty() {
                return String::new();
            }
            let root_sel = &args[0];
            let snap = html.lock().unwrap_or_else(|e| e.into_inner());
            let style_version = m.lock().unwrap_or_else(|e| e.into_inner()).len();
            let doc_drain_gen = MUT_DRAIN_GEN.load(std::sync::atomic::Ordering::Relaxed);
            // t-g2b impl-010：回调级 hit/miss+total 诊断（ZW_INNERTEXT_STAGE_MS 门控，
            // OnceLock 边界快照——learning #9 稳定开关禁热路径逐次 getenv）。hit=
            // generation_cache_matches 预检（同代际命中=轻臂）；total 含 lazy 预检
            // clone 分支与换代臂全链，g30 live 分段归因用。
            static CB_DIAG: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
            let diag = CB_DIAG.get_or_init(|| std::env::var("ZW_INNERTEXT_STAGE_MS").is_ok());
            let hit = if *diag {
                Some(super::computed_style_cache::generation_cache_matches(
                    &snap,
                    doc_drain_gen,
                    style_version,
                ))
            } else {
                None
            };
            let t_diag = std::time::Instant::now();
            let out = super::computed_style_cache::with_cached_document_styles_lazy(
                &snap,
                doc_drain_gen,
                style_version,
                || m.lock().unwrap_or_else(|e| e.into_inner()).clone(),
                |doc, styles| {
                    // t-g2b impl-009：bulk 遍历唯一性门接 S1c cached 变体（无 memo 版
                    // 每元素 query_selector_all 全文档扫描 O(n²)，g28 live 定谳主项）。
                    // bulk 遍历内 doc 与代际恒定 ⇒ ctx 稳定；stale 恒 false（快照直连
                    // 路径，不服务退避窗 stale 快照）。
                    let ctx = uniq_sel_ctx(&html, &m, doc, false);
                    super::computed_style::innertext_bulk_styles_doc(doc, styles, root_sel, ctx)
                },
            );
            if *diag {
                eprintln!(
                    "[innertext-stage] cb hit={} total_ms={} wire_len={}",
                    hit.unwrap_or(false),
                    t_diag.elapsed().as_millis(),
                    out.len()
                );
            }
            out
        }),
    );

    // WAAPI JS 动画注册表回调（wptfyi-css 动画值进 gCS 刀，2026-11-15）——shim
    // `Animation` 播放态引擎侧登记（part03 _makeAnimation/currentTime/pause/play/
    // cancel 通知），gCS 两通道咨询见上方 `__zw_get_computed_style` 序列化点与
    // computed_style_cache handle 通道。表空时全部 O(1) 零干扰。
    // spec：Web Animations §5.5 Element.animate / §5.1 Animation。
    // https://drafts.csswg.org/web-animations-1/
    sandbox.register_callback(
        "__zw_js_anim_register",
        Box::new(move |args| {
            if args.len() < 3 {
                return String::new();
            }
            let id = super::js_anim_registry::register(
                if args[0].is_empty() {
                    None
                } else {
                    Some(args[0].as_str())
                },
                if args[1].is_empty() {
                    None
                } else {
                    Some(args[1].as_str())
                },
                &args[2],
            );
            id.to_string()
        }),
    );
    sandbox.register_callback(
        "__zw_js_anim_seek",
        Box::new(move |args| {
            if args.len() < 2 {
                return String::new();
            }
            let Ok(id) = args[0].parse::<u64>() else {
                return String::new();
            };
            super::js_anim_registry::seek(id, &args[1]);
            String::new()
        }),
    );
    sandbox.register_callback(
        "__zw_js_anim_playpause",
        Box::new(move |args| {
            if args.len() < 3 {
                return String::new();
            }
            let Ok(id) = args[0].parse::<u64>() else {
                return String::new();
            };
            super::js_anim_registry::play_pause(id, &args[1], &args[2]);
            String::new()
        }),
    );
    sandbox.register_callback(
        "__zw_js_anim_cancel",
        Box::new(move |args| {
            if let Some(id) = args.first().and_then(|s| s.parse::<u64>().ok()) {
                super::js_anim_registry::cancel(id);
            }
            String::new()
        }),
    );
    sandbox.register_callback(
        "__zw_css_anim_reset",
        Box::new(move |_args| {
            super::cssa_registry::clear_entries();
            String::new()
        }),
    );
    sandbox.register_callback(
        "__zw_css_anim_seek",
        Box::new(move |args| {
            if args.len() < 4 {
                return String::new();
            }
            let idx = args[2].parse::<usize>().unwrap_or(0);
            let local_ms = args[3].parse::<f64>().unwrap_or(0.0);
            if super::cssa_registry::seek_current_time(&args[0], &args[1], idx, local_ms) {
                "1".to_string()
            } else {
                String::new()
            }
        }),
    );
    // k321/R6911（wptfyi-css，2026-12-06）：KeyframeEffect.setKeyframes 换帧重登记
    //——shim 传 (id, kfSpecJSON)，同注册表槽换 clock 面活跃实例 keyframes 克隆。
    // 返回 '1' = 已换帧；空串 = 未登记/构建失败（shim 维持 JS 面更新）。
    // spec：web-animations-1 §dom-keyframeeffect-setkeyframes。
    sandbox.register_callback(
        "__zw_js_anim_set_keyframes",
        Box::new(move |args| {
            if args.len() < 2 {
                return String::new();
            }
            let Ok(id) = args[0].parse::<u64>() else {
                return String::new();
            };
            if super::js_anim_registry::set_keyframes(id, &args[1]) {
                "1".to_string()
            } else {
                String::new()
            }
        }),
    );

    // `CSS.registerProperty(desc)`——css-properties-values-api-1 刀（2026-11-17）。
    // shim 完成字典转换（TypeError 面 + WebIDL syntax 缺省 '*'）后传六参：name /
    // syntax（空串保真——parse 失败即 SyntaxError）/ inherits_present / inherits /
    // initial_present / initial。Rust 侧 spec 校验+存储；Ok 返空串，Err 返
    // `kind|message`（shim 映射 DOMException/TypeError）。
    // 消费面：gCS `--` 分支串化 + 动画插值 `--` 臂（registered_properties 模块文档）。
    // https://drafts.css-houdini.org/css-properties-values-api-1/#the-registerproperty-method
    sandbox.register_callback(
        "__zw_register_property",
        Box::new(|args: &[String]| -> String {
            if args.len() < 6 {
                return "TypeError|not enough arguments".into();
            }
            let syntax = Some(args[1].as_str());
            let ip = args[2] == "1";
            let inh = args[3] == "1";
            let pp = args[4] == "1";
            let initial = if args[5].is_empty() {
                None
            } else {
                Some(args[5].as_str())
            };
            match super::registered_properties::register(&args[0], syntax, ip, inh, pp, initial) {
                Ok(()) => {
                    // k285：注册真值单向推送 style-system 镜像桥（compute 期
                    // 注册视图第二通道——注册表重建点并入；文档重置成对清空
                    // 见本文件 registered_properties::clear_all 调用点）。
                    // 归一 syntax 回取（刚注册成功必有）。
                    zero_style_system::note_js_registered_property(
                        args[0].clone(),
                        super::registered_properties::syntax_of(&args[0]),
                        inh,
                        initial.map(str::to_string),
                    );
                    String::new()
                }
                Err((kind, msg)) => format!(
                    "{}|{}",
                    match kind {
                        super::registered_properties::RegErrorKind::Type => "TypeError",
                        super::registered_properties::RegErrorKind::Syntax => "SyntaxError",
                        super::registered_properties::RegErrorKind::InvalidModification => {
                            "InvalidModificationError"
                        }
                    },
                    msg
                ),
            }
        }),
    );

    // 刀 TD1（css-properties-values-api-1 × css-typed-om-1 StylePropertyMap 面）：
    // 注册表查询通道——syntax 描述符串（shim computed typed 重ify 分型 + registered
    // append 门判据；未注册返空串）与注册名 JSON 清单（computedStyleMap iteration
    // 枚举）。thread_local 直读（与 __zw_register_property 同代际同线程），无 doc 借用。
    // https://drafts.css-houdini.org/css-properties-values-api-1/#register-a-custom-property
    sandbox.register_callback(
        "__zw_registered_property_syntax",
        Box::new(|args: &[String]| -> String {
            args.first()
                .and_then(|n| super::registered_properties::syntax_of(n))
                .unwrap_or_default()
        }),
    );
    sandbox.register_callback(
        "__zw_registered_property_names",
        Box::new(|_args: &[String]| -> String { super::registered_properties::names_json() }),
    );

    // s161（html-semantics M2）：动态元素 handle gCS 通道——`getComputedStyle(el)` 对
    // `createElement` 产物（`__zwHandle` 身份，无 `__zwSelector`）的路由面。shim 侧
    // 刀 k38434：动画 consult 活跃探测（shim DC-2 plain 抢答让位门）——inline
    // 现代色形声明 + 运行中 transition/animation 时宿主 gCS 答案 = 插值产物
    //（css-color-4 §12.4 canonical 串化），shim plain 静态重算 = 级联终值会
    // 遮蔽动画值（color-interpolation CT color() 对 got=raw to 勘形实证）。
    // js_anim/cssa 条目在场（身份级）或 transition 未完结条目匹配属性即真。
    // 宿主未注册（polyfill/WebView）→ 空串让 shim 保持既有抢答（零漂移）。
    sandbox.register_callback(
        "__zw_anim_consult_active",
        Box::new(|args| {
            let Some(id) = args.first().map(String::as_str) else {
                return String::new();
            };
            let Some(prop) = args.get(1).map(String::as_str) else {
                return String::new();
            };
            let active = super::js_anim_registry::has_entry_for(id)
                || super::cssa_registry::has_entry_for(id)
                || super::transition_registry::has_active_entry(id, prop);
            if active { "1".to_string() } else { String::new() }
        }),
    );

    // 无 sel 有 handle 时走本回调：host 在 handle 视图槽（[`HANDLE_VIEW_CACHE`]，键
    // 同查询视图代际 + applied 游标 + css/adopted）内 parse 基座 + 权威全量 applier
    // 重放 pending 区间 `[applied..count)`（s143 同窗）后级联查值。s166/R51c：跨批
    // handle（前批已物化进基座）经正置表 selector 回落在视图 doc 回定位；仍 miss
    // （表外/selector 漂移）返空串回落 shim fallback 链（inline style → UA 表）。
    let html = Arc::clone(dom_html);
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_transition_seek",
        Box::new(move |args| {
            if args.len() < 5 {
                return String::new();
            }
            let sel = args[0].as_str();
            let handle = args[1].as_str();
            let property = args[2].as_str();
            let start_key = args[3].as_str();
            let ms_raw = args[4].as_str();
            let current_time_ms = if ms_raw.is_empty() {
                None
            } else {
                ms_raw.parse::<f64>().ok()
            };
            if !sel.is_empty() {
                super::transition_registry::set_seek_override(
                    super::transition_registry::World::Gen,
                    sel,
                    property,
                    start_key,
                    current_time_ms,
                );
            } else if !handle.is_empty() {
                super::transition_registry::set_seek_override(
                    super::transition_registry::World::View,
                    handle,
                    property,
                    start_key,
                    current_time_ms,
                );
            }
            String::new()
        }),
    );

    sandbox.register_callback(
        "__zw_get_computed_style_by_handle",
        Box::new(move |args| {
            if args.len() < 2 {
                return String::new();
            }
            // k134（CSSOM-1 §dom-window-getcomputedstyle 第二参透传）：第三参伪元素形
            // 与 selector 通道（`__zw_get_computed_style`）同归一同名单——shim handle
            // 臂透传后在此分派投影（cssom-1 §pseudo-element 参数归一口径）。
            // k133 第三参伪元素归一；k136 扩面：first-line/first-letter 存储槽 +
            // 异种槽表（backdrop/details-content/file-selector-button/grammar-error/
            // highlight(name)/search-text/spelling-error/target-text）＋highlight()
            // 实参归一——归一逻辑单点在
            // [`super::computed_style::normalize_pseudo_element_arg`]（两通道同口径）。
            let pseudo_elt = args
                .get(2)
                .map(|s| s.as_str())
                .and_then(super::computed_style::normalize_pseudo_element_arg);
            // k377：第三参 'cascade' 形（selector 通道同款语义，WAAPI und 预读
            // sizing 六属性）——normalize_pseudo_element_arg 名单制不收该串，
            // 与伪元素形天然互斥。
            let cascade_form = args.get(2).map(|s| s == "cascade").unwrap_or(false);
            // k38406：第三参 'csm' 形（computedStyleMap computed 面，part10
            // transform 臂）——语义见 [`computed_style_by_handle`] csm 参数注。
            let csm_form = args.get(2).map(|s| s == "csm").unwrap_or(false);
            // k135（css-shadow innerHTML 物化子元素 gCS 读形）：第四参 shadow 地址
            //（`"<rootHandle>:<childOrdinal>"` 单跳，shim handle 臂随读上传；伪元素
            // 无参读形以空串占位第三参）——shim innerHTML 物化产物是 detached 双子
            // handle（t8r，正置表/forward 均无 in-tree 绑定），视图槽按地址解析真树
            // 节点。解析语义见 [`computed_style_cache::computed_style_by_handle`]。
            let shadow_addr = args.get(3).map(|s| s.as_str()).filter(|s| !s.is_empty());
            let snap = html.lock().unwrap_or_else(|e| e.into_inner());
            // R3030：style_version = mutations.len()（同 `__zw_get_computed_style` 键
            // 契约——inline style 变更单调换代）。
            let style_version = m.lock().unwrap_or_else(|e| e.into_inner()).len();
            let drain_gen = MUT_DRAIN_GEN.load(std::sync::atomic::Ordering::Relaxed);
            let view_gen = DOM_VIEW_GEN.load(std::sync::atomic::Ordering::Relaxed);
            let applied = MUT_APPLIED_CURSOR.with(|cursor| cursor.get()).min(style_version);
            // s166/R51c：跨批 handle 回落源——宿主 apply merge 后发布的正置
            // handle→selector 表（与 `__zw_get_tag_handle` 同源；未发布/文档换代
            // 后为空表，miss 走原空串回落）。
            let forward = sel_handle_map_snapshot();
            super::computed_style_cache::computed_style_by_handle(
                &snap,
                drain_gen,
                style_version,
                view_gen,
                applied,
                &args[0],
                &args[1],
                pseudo_elt.as_deref(),
                shadow_addr,
                Some(&*forward),
                |from| {
                    let g = m.lock().unwrap_or_else(|e| e.into_inner());
                    g[from.min(g.len())..].to_vec()
                },
                cascade_form,
                csm_form,
            )
        }),
    );

    // P1a checkbox：属性存在性查询（boolean 属性 checked/disabled 靠存在性；getAttribute 返空串
    // 无法区分存在与空值，故 `el.checked` getter / toggle 判定用本回调）。返 "1"/"0"。applied view
    // 读（R57 FV M3：同批插入元素的属性存在性可见；checked/defaultChecked 的稳定语义同
    // __zw_get_attr——SetFormValue no-op），latest-wins 见 `__zw_has_attr_lw`（hasAttribute 专用）。
    let html = Arc::clone(dom_html);
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_has_attr",
        Box::new(move |args| {
            if args.len() < 2 {
                return "0".to_string();
            }
            if with_query_view_doc(&html, &m, |doc, _| {
                crate::rect_bridge::rect_timing::count("has_attr");
                find_by_selector(doc, &args[0])
                    .map(|n| doc.get_attribute(n, &args[1]).is_some())
                    .unwrap_or(false)
            }) {
                "1".into()
            } else {
                "0".into()
            }
        }),
    );

    // R2995：sel-based `hasAttribute` 专用 latest-wins 变体（区别于纯快照 `__zw_has_attr`，理由同
    // `__zw_get_attr_lw`）。先 consult 变更列表：命中 SetAttr→"1" / RemoveAttr→"0"；无命中回落
    // **applied view**（R57 FV M3：同批插入元素的属性存在性可见）。闭合 removeAttribute 后
    // hasAttribute 恒 true 的 stale gap（R2993 latent）。
    // OP-139：热路径经 [`resolved_attr_lw`] 共享备忘（TAG_MEMO 同键族），override/快查语义不变。
    let html = Arc::clone(dom_html);
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_has_attr_lw",
        Box::new(move |args| {
            let _t_cb = crate::rect_bridge::rect_timing::RTimer::start("has_attr_lw_time");
            if args.len() < 2 {
                return "0".to_string();
            }
            if resolved_attr_lw(&html, &m, &args[0], &args[1]).is_some() {
                crate::rect_bridge::rect_timing::count("has_attr_lw");
                "1".into()
            } else {
                "0".into()
            }
        }),
    );

    // 刀k406（wptfyi-html）：journal 显式意见三态探测——`resolved_attr_lw` 的
    // tri-state 把「override RemoveAttr 命中」与「无条目＋视图 absent / 元素不存在」
    // 同打平为 None（`__zw_get_attr_lw`→""、`__zw_has_attr_lw`→"0" 二义）。本回调
    // 只读变更列表、不回落视图：SetAttr/RemoveAttr（sel 键）与 SetAttrOnHandle/
    // RemoveAttrOnHandle（handle 键）latest-wins 命中→"set"/"removed"、无条目→
    // "none"。双域同扫因同一元素 set/remove 可经不同域 proxy 落 journal（跨域
    // remove 对另一域回放不可见——k405 C 病 px stale 根）。消费面＝s81 id 约束
    // 复验 k257 覆盖臂（part05）：cur 空值时仅 "removed" 才落 lw 权威拒绝 px 覆
    // 写，"none" 维持快照覆写原案（k405 corner 3F 根因防御）。仅 contested 形消
    // 费，不走 ATTR_LW_MEMO（热路径零增）。
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_attr_lw_op",
        Box::new(move |args| {
            if args.len() < 2 {
                return "none".to_string();
            }
            let list = m.lock().unwrap_or_else(|e| e.into_inner());
            for mt in list.iter().rev() {
                match mt {
                    DomMutation::SetAttr {
                        selector: s, name: n, ..
                    } if s == &args[0] && n.eq_ignore_ascii_case(&args[1]) => return "set".into(),
                    DomMutation::RemoveAttr { selector: s, name: n }
                        if s == &args[0] && n.eq_ignore_ascii_case(&args[1]) =>
                    {
                        return "removed".into();
                    }
                    DomMutation::SetAttrOnHandle { handle: h, name: n, .. }
                        if h == &args[0] && n.eq_ignore_ascii_case(&args[1]) =>
                    {
                        return "set".into();
                    }
                    DomMutation::RemoveAttrOnHandle { handle: h, name: n }
                        if h == &args[0] && n.eq_ignore_ascii_case(&args[1]) =>
                    {
                        return "removed".into();
                    }
                    _ => {}
                }
            }
            "none".into()
        }),
    );

    // 刀k407（wptfyi-html）：sel 域 id 注销旧值登记——shim removeAttribute 在推
    // journal `RemoveAttr{selector, "id"}` 的同一时点调用（`_k405RmId` 值已有现成
    // 捕获，k405 A 刀同源）。消费点与 sweep 语义见 [`REMOVED_ID_HINTS`]。仅 sel 域
    //（handle 域寻址不走位置 selector，无漂移面）；空值不入表（空串本就不注册
    // id_map，无 ghost 面）。
    sandbox.register_callback(
        "__zw_note_id_removal",
        Box::new(|args| {
            if args.len() >= 2 && !args[1].is_empty() {
                REMOVED_ID_HINTS.with(|t| {
                    t.borrow_mut().insert(args[0].clone(), args[1].clone());
                });
            }
            String::new()
        }),
    );

    // t-g2b impl-008：sel 元素全属性映射一次往返——页面 JS 全文档审计/水合逐条
    // `__zw_get_attr_lw`/`__zw_has_attr_lw` 探测洪峰（g26：link 臂窗 265,903 次
    // ×~24µs≈2.5-6.5s/臂）的快照取数底座。wire = JSON `[["name","value"],…]`
    // （present 名值对，absent 名不入列——R3190 缺省返 null 由调用点从「名不在列」
    // 推导，宿主 get 返 `''`/has 返 `'0'` 契约不变）。基底经 [`with_query_view_doc`]
    // （与 `__zw_get_attr_lw` 回落路径同源、视图文档缓存 O(1) 命中），pending 单遍
    // 正序应用与 [`sel_attr_override`] 同底（锁序：视图闭包内部自锁 m，闭包返回后
    // 再锁 list——不得持 m 锁进 with_query_view_doc，重入死锁面同 get_attr_lw 的
    // drop(list) 纪律）。
    let html = Arc::clone(dom_html);
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_get_attr_map_lw",
        Box::new(move |args| {
            let sel = args.first().map(String::from).unwrap_or_default();
            let mut base: Vec<(String, String)> = Vec::new();
            with_query_view_doc(&html, &m, |doc, _| {
                base = element_attr_base_doc(doc, &sel);
            });
            let list = m.lock().unwrap_or_else(|e| e.into_inner());
            apply_attr_map_overrides(&mut base, &list, &sel);
            serde_json::to_string(&base).unwrap_or_else(|_| "[]".to_string())
        }),
    );

    // 元素全部属性名（`|` 分隔）→ shim `getAttributeNames`/`hasAttributes`/`dataset` 枚举。R3002：latest-wins
    // ——在快照基底上应用 pending SetAttr/RemoveAttr（同 sel），反映同批 setAttribute/removeAttribute/dataset 设删
    // （旧纯快照 → stale，R2995 限制 ③）。
    let html = Arc::clone(dom_html);
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_attr_names",
        Box::new(move |args| {
            let sel = args.first().map(String::from).unwrap_or_default();
            let snap = html.lock().unwrap_or_else(|e| e.into_inner());
            let mlock = m.lock().unwrap_or_else(|e| e.into_inner());
            // k405：本回调禁走 live 直读（a030ddf0f 曾改 with_query_doc_live_aware）
            // ——attr 读语义 = 快照基底 + pending override 叠加（R3002 latest-wins）。
            // 回归机制（定谳）：live doc 含 pipeline 运行期直注的 ZW-PSEUDO wrapper
            // 及其 data-zw-pseudo 内部标记（绕过 journal 与 cached_html 同步，快照域
            // 恒不可见），live 直读把该内部标记泄漏进页面可见 getAttributeNames；
            // check-layout-th.js checkDataKeys 按固定白名单校验全部枚举出的 data-* 名
            // → 每伪元素标记位翻出「data-zw-pseudo is a valid data attribute」失败，
            // css-align abspos 翻转页塌方（対端 232→4；机制单页 16 子测恒等、仅
            // .item 8/16 两笔白名单断言翻转，修复臂同页复原 2 pass；probe62
            // 226/228/父锚 228 双环境复现，见 evidence/k405-attr-channel/）。
            // https://dom.spec.whatwg.org/#dom-element-getattributenames
            // with_query_doc 键 = html 文本、未变复用解析，保留 a030 的 editing/run
            // 去逐次 parse_html 收益。
            with_query_doc(&snap, |doc| element_attribute_names_lw_doc(doc, &mlock, &sel))
        }),
    );

    // editing-compat（insertParagraph 轮归因，2026-10-31）：**pending 属性变更判定**——
    // journal 内 selector 键属性类变更（SetAttr/RemoveAttr/SetStyle/RemoveStyle）的
    // 去重 sel 清单，供 shim 融合序列化门（R380 `_zwFusedInnerHtmlSel` / R3254-E2
    // outerHTML sel 分支）纳入纯属性变更：attr 读路径 latest-wins（`__zw_attr_names`）
    // pending 感知，而门对纯 attr 变更不开 → 回落基树快照 stale（语料
    // insertparagraph-in-inline-editing-host 880F 的唯一 delta 根因）。
    // journal 即 pending 集（边界 drain 清空），无需 JS 侧盖章。返回
    // `"len|sel1|sel2…"`——首字段为 journal 长度版本戳，JS 侧以（apply 代际，len）
    // 缓存扫描结果（journal turn 内只增，drain 后 len 复位由代际区分）。
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_pending_attr_sels",
        Box::new(move |_args| {
            let list = m.lock().unwrap_or_else(|e| e.into_inner());
            // 只扫**未应用尾** `[applied..)`：共享队列 append-only、drain 只推游标不删
            // 条目（导航才整体清空）——全队列扫描会把早已 apply 进基树的 SetAttr 当
            // pending，attr 门对整页后续每次序列化读恒开（语料 inline-host 子跑内从
            // 首个 setAttribute 起每读走融合路径：per-read 开销膨胀 + 已应用内容被
            // overlay 重并成倍增串）。
            let applied = MUT_APPLIED_CURSOR.with(|cursor| cursor.get()).min(list.len());
            let mut sels: Vec<&str> = Vec::new();
            for mm in list[applied..].iter() {
                let s = match mm {
                    DomMutation::SetAttr { selector, .. }
                    | DomMutation::RemoveAttr { selector, .. }
                    | DomMutation::SetStyle { selector, .. }
                    | DomMutation::RemoveStyle { selector, .. } => selector.as_str(),
                    _ => continue,
                };
                if !sels.contains(&s) {
                    sels.push(s);
                }
            }
            // 版本戳 = `len:cursor`——队列 append-only，drain 只动 cursor 不动 len，
            // 单 len 区分不了「apply 后未应用尾变空」，缓存会钉住 stale 清单。
            let mut out = format!("{}:{}", list.len(), applied);
            for s in sels {
                out.push('|');
                out.push_str(s);
            }
            out
        }),
    );

    // P1a select：读 `<select>` 当前选中 option 的 value（HTML spec 语义：首个 selected option，
    // 无则首 option）。shim `select.value` getter 对 tag=SELECT 调此（非 value 属性）。R3000：先 consult
    // 最新 `SelectOption` mutation（`select.value=` 编程选中），无则回落快照（旧不 consult → stale）。
    let html = Arc::clone(dom_html);
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_select_value",
        Box::new(move |args| {
            let sel = args.first().map(String::from).unwrap_or_default();
            let mlock = m.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(v) = latest_select_option_value(&mlock, &sel) {
                return v.to_string();
            }
            drop(mlock);
            let snap = html.lock().unwrap_or_else(|e| e.into_inner());
            select_value_from_html(&snap, &sel)
        }),
    );

    // P1a select：读选中 option 的索引（shim `select.selectedIndex` getter）。R3000：先 consult 最新
    // `SelectOption` mutation → 匹配 option 的索引；无 SelectOption / 无匹配 → 回落快照。
    let html = Arc::clone(dom_html);
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_select_index",
        Box::new(move |args| {
            let sel = args.first().map(String::from).unwrap_or_default();
            // 先取最新编程选中值（owned，drop mutation 锁后再锁 html，避免持双锁）。
            let opt_val: Option<String> = {
                let mlock = m.lock().unwrap_or_else(|e| e.into_inner());
                latest_select_option_value(&mlock, &sel).map(str::to_owned)
            };
            if let Some(v) = opt_val {
                let snap = html.lock().unwrap_or_else(|e| e.into_inner());
                let idx = option_index_for_value(&snap, &sel, &v);
                if idx >= 0 {
                    return idx.to_string();
                }
            }
            let snap = html.lock().unwrap_or_else(|e| e.into_inner());
            select_index_from_html(&snap, &sel).to_string()
        }),
    );

    // R3000：读 option 的 selected 态（shim `option.selected` getter sel 路径调此）。consult pending mutations
    // （SetAttr/RemoveAttr{selected} latest-wins + SelectOption 关联 option↔所属 select，最新适用胜出），无 → 回落
    // 快照（selected 属性存在性）。区别于通用 `__zw_has_attr_lw`：本回调感知 SelectOption（编程选中）。
    let html = Arc::clone(dom_html);
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_option_selected",
        Box::new(move |args| {
            let sel = args.first().map(String::from).unwrap_or_default();
            let snap = html.lock().unwrap_or_else(|e| e.into_inner());
            let mlock = m.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(b) = option_selected_resolved(&snap, &mlock, &sel) {
                return if b { "1".into() } else { "0".into() };
            }
            drop(mlock);
            // 快照回落：selected 属性**存在性**（非值——boolean 属性 selected 无值，query_attr_from_html
            // 返空串，须用 has_attribute 区分 absent vs present-empty）。
            if has_attribute(&snap, &sel, "selected") {
                "1".into()
            } else {
                "0".into()
            }
        }),
    );

    // P1a select：编程设 `select.value = value`——记录 SelectOption mutation（apply 时 mark
    // 匹配 option selected + deselect 兄弟）。匹配浏览器语义：编程设值不自动派 change。
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_select_option",
        Box::new(move |args| {
            if args.len() >= 2 {
                m.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(DomMutation::SelectOption {
                        selector: args[0].clone(),
                        value: args[1].clone(),
                    });
            }
            "ok".into()
        }),
    );

    let html = Arc::clone(dom_html);
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_get_text",
        Box::new(move |args| {
            let sel = args.first().map(String::from).unwrap_or_default();
            // R57（FV M3）：applied view——同批插入元素的结构文本可见。
            with_query_view_doc(&html, &m, |doc, _| query_text_from_html_doc(doc, &sel))
        }),
    );

    // R3028：sel-based `textContent` getter 专用 latest-wins 变体。区别于 `__zw_get_text`（纯快照，供
    // output.defaultValue / textarea 初始 value 等反射 getter，须稳定读快照避免 `textContent=` 脏污
    // 默认值），本回调先 consult 变更列表（同批 `textContent=` 在 render apply 前不入快照），命中
    // SetText→新文本；无命中回落快照。闭合 `textContent=` 后 getter 仍返旧值的 stale gap + 供
    // MutationObserver characterDataOldValue mutate 前 old-value 读（镜像 `__zw_get_attr_lw`）。
    let html = Arc::clone(dom_html);
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_get_text_lw",
        Box::new(move |args| {
            let sel = args.first().map(String::from).unwrap_or_default();
            let list = m.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(t) = sel_text_override(&list, &sel) {
                return t;
            }
            {
                // 作用域收窄：snap guard（html 锁）须在查询视图构建（会再锁 html——
                // std Mutex 非重入，持锁调用即自死锁——FV M3 实测 textContent= 后
                // getter 挂起）前释放。
                let snap = html.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(text) = query_text_from_pending_mutations(&snap, &list, &sel) {
                    return text;
                }
            }
            drop(list);
            // R57（FV M3）：applied view——同批插入元素的结构文本可见。
            with_query_view_doc(&html, &m, |doc, _| query_text_from_html_doc(doc, &sel))
        }),
    );

    let m = Arc::clone(mutations);
    // slice48：当前批 miss → MUTATION_HISTORY 重放（R100 text/tag 同构第 2 层）——handle
    // 元素不在 HTML 快照（无 sel 面的 applied-view 回落），apply 批次边界 drain 后当前批
    // 恒空，属性读落空（spec：属性是元素状态，https://dom.spec.whatwg.org/#dom-element-getattribute
    // ——属性面无 NodeList alive 概念）。批序 [history…, current] 单调，逆序 latest-wins
    // 先见当前批、再见历史，批间覆盖序正确。attr 读侧回落机制就此就绪；R100 契约的宿主
    // 半边（apply 前 append_mutation_history）生产未接线——webview/renderer apply 链均无
    // append 调用方，text/tag/attr 三面同债，残余在册（交付卡残留申报）。
    let html = Arc::clone(dom_html);
    sandbox.register_callback(
        "__zw_get_attr_handle",
        Box::new(move |args| {
            if args.len() < 2 {
                return String::new();
            }
            // t8c 泛化：当前批走增量索引（原全队列逆序扫在结构操作循环下 O(n²)）。
            if let Some(v) = shared_state_attr(&m, &args[0], &args[1]) {
                return v.unwrap_or_default();
            }
            // 缺陷2：drain 后当前批空，先收宿主已应用批进历史再回落（否则 handle 属性
            // 读跨 apply 恒落空——probe7 实证 dataset.seq 同任务读旧值翻转 null）。
            sync_mutation_history_inbox();
            if let Some(v) = history_state_attr(&args[0], &args[1]) {
                return v.unwrap_or_default();
            }
            // 刀k233 第 3 层：静态 markup 收养元素的 doc 回落——journal/history 只记
            // 变更，markup 属性（如 popover/class）无记录，无本层则收养句柄属性读恒空
            // （showPopover 资格判定 "not a popover element" 实证）。handle → 逐调用
            // 正置表 → selector → live/快照 doc 读（同 `__zw_get_text_handle` 口径；
            // 逐调用取表防注册期捕获冻结 boot 批）。
            let attr_sel_map = sel_handle_map_snapshot();
            if let Some(sel) = attr_sel_map.lock().unwrap_or_else(|e| e.into_inner()).get(&args[0]) {
                let sel = sel.clone();
                let name = args[1].clone();
                let snap = html.lock().unwrap_or_else(|e| e.into_inner());
                return with_query_doc_live_aware(&snap, true, |doc| {
                    find_by_selector(doc, &sel)
                        .and_then(|id| doc.get_attribute(id, &name))
                        .unwrap_or_default()
                });
            }
            String::new()
        }),
    );

    // 刀k198 编辑引擎读回契约面：`_zwVaSetStyleProp`（part01d :373-424）写核验以
    // **attr 真值**为权威（同函数头注——读回若见投影值即误判声明已落 attr 而跳过
    // attr 合并，载体 span 丢 style：fs_br/fs-T+fc-T 双载体实证）。`__zw_get_attr_handle`
    // 刀k198 起 style 读投影（reactions actualValue 面必需），故编辑引擎专用 raw 面：
    // style 不投影恒 attrs 真值，历史层本就 attrs-only 无需分叉。
    let m = Arc::clone(mutations);
    let raw_html = Arc::clone(dom_html);
    sandbox.register_callback(
        "__zw_get_attr_handle_raw",
        Box::new(move |args| {
            if args.len() < 2 {
                return String::new();
            }
            if let Some(v) = shared_state_attr_raw(&m, &args[0], &args[1]) {
                return v.unwrap_or_default();
            }
            sync_mutation_history_inbox();
            if let Some(v) = history_state_attr(&args[0], &args[1]) {
                return v.unwrap_or_default();
            }
            // 刀k233 第 3 层：doc 真值回落（doc 读本就无投影＝raw 契约面同语义），
            // 同 `__zw_get_attr_handle` 口径。
            let raw_sel_map = sel_handle_map_snapshot();
            if let Some(sel) = raw_sel_map.lock().unwrap_or_else(|e| e.into_inner()).get(&args[0]) {
                let sel = sel.clone();
                let name = args[1].clone();
                let snap = raw_html.lock().unwrap_or_else(|e| e.into_inner());
                return with_query_doc_live_aware(&snap, true, |doc| {
                    find_by_selector(doc, &sel)
                        .and_then(|id| doc.get_attribute(id, &name))
                        .unwrap_or_default()
                });
            }
            String::new()
        }),
    );

    // create 句柄元素的属性存在性（`new Option()` 创建的句柄 option `.selected`/`.defaultSelected`
    // 读——句柄元素不在 HTML 快照，sel-based `__zw_has_attr` 对其恒 false）。返 "1"/"0"。
    let m = Arc::clone(mutations);
    let has_html = Arc::clone(dom_html);
    // slice48：当前批 miss → MUTATION_HISTORY 重放（同 `__zw_get_attr_handle` 第 2 层注）。
    sandbox.register_callback(
        "__zw_has_attr_handle",
        Box::new(move |args| {
            let _t_cb = crate::rect_bridge::rect_timing::RTimer::start("has_attr_handle_time");
            if args.len() < 2 {
                return "0".to_string();
            }
            // t8c 泛化：当前批增量索引（语义同原逆序扫 latest-wins）。
            crate::rect_bridge::rect_timing::count("has_attr_handle");
            if let Some(record) = shared_state_attr(&m, &args[0], &args[1]) {
                return if record.is_some() {
                    "1".to_string()
                } else {
                    "0".to_string()
                };
            }
            // 缺陷2：同 `__zw_get_attr_handle`——先收宿主已应用批再回落历史。
            sync_mutation_history_inbox();
            if let Some(record) = history_state_attr(&args[0], &args[1]) {
                return if record.is_some() {
                    "1".to_string()
                } else {
                    "0".to_string()
                };
            }
            // 刀k233 第 3 层：markup 属性存在性 doc 回落（同 `__zw_get_attr_handle`）。
            let has_sel_map = sel_handle_map_snapshot();
            if let Some(sel) = has_sel_map.lock().unwrap_or_else(|e| e.into_inner()).get(&args[0]) {
                let sel = sel.clone();
                let name = args[1].clone();
                let snap = has_html.lock().unwrap_or_else(|e| e.into_inner());
                return with_query_doc_live_aware(&snap, true, |doc| {
                    if find_by_selector(doc, &sel).is_some_and(|id| doc.get_attribute(id, &name).is_some()) {
                        "1"
                    } else {
                        "0"
                    }
                    .to_string()
                });
            }
            "0".to_string()
        }),
    );

    // create 句柄元素的全部属性名（`|` 分隔，变更序）——供 handle 元素 `el.dataset` 枚举（ownKeys）等
    // 遍历属性名场景。句柄元素不在 HTML 快照，属性名仅来自 SetAttrOnHandle/RemoveAttrOnHandle
    //（正序 latest-wins，无快照基底）。R3196：闭合 R3195 限制①（旧 handle dataset 枚举恒返 []）。
    // 缺陷2：drain 后当前批空——先收宿主已应用批进历史，再当前批+历史合并正序 replay
    //（批序 [history…, current] 单调，同 `__zw_get_attr_handle` 第 2 层注）。
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_attr_names_handle",
        Box::new(move |args| {
            let handle = args.first().map(String::from).unwrap_or_default();
            sync_mutation_history_inbox();
            // t8c 泛化：双层终态索引合并替代全历史 clone + 正序 replay（原实现每次
            // 调用 clone 整个历史 Vec——结构操作循环下 O(n²) 且带大分配）。层序语义：
            // [history…, current] 单调，per-name 由 current 层终态覆盖 history 层。
            let hist_names: Vec<String> =
                with_history_state_index(|idx| idx.attr_order.get(&handle).cloned().unwrap_or_default());
            with_shared_state_index(&m, |idx| {
                let cur_order = idx.attr_order.get(&handle).cloned().unwrap_or_default();
                let cur_attrs = idx.attrs.get(&handle);
                let mut names: Vec<String> = hist_names
                    .into_iter()
                    .filter(|n| match cur_attrs.and_then(|c| c.get(n)) {
                        // current 层终态覆盖：重设保留、真移除剔除、无记录沿用 history 层。
                        Some(Some(_)) => true,
                        Some(None) => false,
                        None => true,
                    })
                    .collect();
                for n in cur_order {
                    let present = cur_attrs.and_then(|c| c.get(&n)).map(|p| p.is_some()).unwrap_or(false);
                    // FIXME: 同 current 层批内 remove 后重设同名属性，序落 history 层
                    // 位置而非正序 replay 的尾追加（dataset 枚举序边缘，语料无钉面）。
                    if present && !names.iter().any(|x| x == &n) {
                        names.push(n);
                    }
                }
                names.join("|")
            })
        }),
    );

    // create 句柄元素的属性**真移除**（`el.removeAttribute(name)` on handle 元素——区别于 `__zw_set_attr_handle`
    // 空值残留；布尔/存在性属性须移除才 unset；R2993 闭合 hasAttribute-after-remove + CE post-remove old=null）。
    // 记 [`DomMutation::RemoveAttrOnHandle`]；query/has 函数 latest-wins 据此判 absent。
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_remove_attr_handle",
        Box::new(move |args| {
            if args.len() >= 2 {
                m.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(DomMutation::RemoveAttrOnHandle {
                        handle: args[0].clone(),
                        name: args[1].clone(),
                    });
            }
            "ok".into()
        }),
    );

    let m = Arc::clone(mutations);
    // R100：跨 execute 读回落（同 `__zw_get_tag_handle`——当前批记录 miss 的旧 handle
    // 经持久正置表锚回 selector，从查询快照读 textContent）。
    let txt_html = Arc::clone(dom_html);
    sandbox.register_callback(
        "__zw_get_text_handle",
        Box::new(move |args| {
            let handle = args.first().map(String::from).unwrap_or_default();
            // t8c 泛化：当前批增量索引（Some("") = 批内有记录但值为空——保留原扫
            // 「记录存在但空值视作 miss 落回落链」语义）。
            if let Some(text) = shared_state_text(&m, &handle)
                && !text.is_empty()
            {
                return text;
            }
            // R100：当前批 miss → 线程本地已应用历史（跨注册 latest-wins 重放）。
            let hist = query_history_text(&handle);
            if !hist.is_empty() {
                return hist;
            }
            // 刀k233：正置表每批整体换代（`merge_handle_selectors` 发布新 Arc），快照
            // 须逐调用取——注册期捕获冻结 boot 批映射，收养句柄 apply 尾逐批重锚后
            // 读到旧位次（挪位 rot，同 `__zw_resolve_handle_selector` 的逐调用口径）。
            let txt_sel_map = sel_handle_map_snapshot();
            if let Some(sel) = txt_sel_map.lock().unwrap_or_else(|e| e.into_inner()).get(&handle) {
                let sel = sel.clone();
                let snap = txt_html.lock().unwrap_or_else(|e| e.into_inner());
                return with_query_doc_live_aware(&snap, true, |doc| {
                    find_by_selector(doc, &sel)
                        .and_then(|id| doc.text_content(id))
                        .unwrap_or_default()
                });
            }
            String::new()
        }),
    );

    // detached createElement 句柄元素的真实 tag 名（shim `tagName`/`nodeName` 对 handle-only
    // 元素原走 `_tagFromSel` 恒猜 DIV；本回调从 CreateElement 记录取真实 tag）。
    // t8c：增量 handle→tag 备忘优先（见 [`HANDLE_TAG_MEMO`]）——get trap 每属性读热点，
    // 全队列线性扫在结构操作循环下 O(n²)。备忘 miss = 当前队列无此 handle 的 create
    // 记录，等价于 `query_tag_from_mutations` 返空，直接落旧回落链（历史/反查）。
    // js-dom M3 R100：当前批记录 miss（跨 execute 引用的旧 handle——本批 mutations 不含
    // 其 CreateElement）时，经持久 selector→handle 反查表锚回 selector，从查询快照读 tag
    //（闭包捕获 dom_html Arc）。两处都 miss → 空串（shim fallback，原行为）。
    let m = Arc::clone(mutations);
    let tag_html = Arc::clone(dom_html);
    sandbox.register_callback(
        "__zw_get_tag_handle",
        Box::new(move |args| {
            let handle = args.first().map(String::from).unwrap_or_default();
            if let Some(tag) = handle_tag_from_memo(&m, &handle) {
                return tag;
            }
            // R100：当前批 miss → 线程本地已应用历史。
            let hist = query_history_tag(&handle);
            if !hist.is_empty() {
                return hist;
            }
            // R100 持久反查：handle → selector → 快照 tag。刀k233：逐调用取快照
            // （同 `__zw_get_text_handle`——注册期捕获冻结 boot 批映射致挪位 rot）。
            let tag_sel_map = sel_handle_map_snapshot();
            if let Some(sel) = tag_sel_map.lock().unwrap_or_else(|e| e.into_inner()).get(&handle) {
                let sel = sel.clone();
                let snap = tag_html.lock().unwrap_or_else(|e| e.into_inner());
                return with_query_doc_live_aware(&snap, true, |doc| query_tag_selector_doc(doc, &sel));
            }
            String::new()
        }),
    );

    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_set_attr",
        Box::new(move |args| {
            if args.len() >= 3 {
                m.lock().unwrap_or_else(|e| e.into_inner()).push(DomMutation::SetAttr {
                    selector: args[0].clone(),
                    name: args[1].clone(),
                    value: args[2].clone(),
                });
            }
            "ok".into()
        }),
    );

    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_set_form_value",
        Box::new(move |args| {
            if args.len() >= 2 {
                m.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(DomMutation::SetFormValue {
                        selector: args[0].clone(),
                        value: args[1].clone(),
                    });
            }
            "ok".into()
        }),
    );

    // R3254-M7'：页面 `element.focus()`/`blur()` —— shim 已在 V8 内派发 focus 事件，
    // 宿主仅同步 retained 焦点状态（不写 DOM）。selector 为空串表示 blur。
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_focus_changed",
        Box::new(move |args| {
            let selector = args.first().map(String::from).filter(|s| !s.is_empty());
            m.lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(DomMutation::FocusChanged { selector });
            "ok".into()
        }),
    );

    // 45 号 shadow-dom-rendering M1：shadow 树内 focus()（handle-only proxy 无 sel 域）
    // 地址上报——shim 按容器链回溯 shadow 根 handle + 元素序路径，apply 臂铸造 s176
    // zwsh 定位选择器（[`FOCUS_SELECTOR_KEY`] 保留键出表）。
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_focus_changed_shadow_child",
        Box::new(move |args| {
            if args.len() >= 2 {
                m.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(DomMutation::FocusChangedInShadow {
                        root_handle: args[0].clone(),
                        child_path: args[1].clone(),
                    });
            }
            "ok".into()
        }),
    );

    // M2-S196（html-semantics focus 时序域，2026-11-01）：`:active` 按压态写通道——
    // shim trusted UA 按压面（键盘 Space 激活族 / 指针 down 序列，label 路由后在
    // shim 侧算好最终目标 selector）写入字符串槽（空串 = 清除：pointerup/Space
    // keyup/焦点迁移终结）。与 `__zw_focus_changed` 的 mutation 队列不同：焦点有
    // renderer 侧 retained 状态消费面，按压态无（渲染样式面挂账，见 dom
    // `active_element` 注记）。查询面无 retained Document 可直写——qSA/matches 的
    // Document 均查询期临时构建，故经 [`DOC_ACTIVE_SELECTOR`] 槽 +
    // [`sync_active_state`] 在查询构建点注入（渲染面 `inject_focus_state` 同型）。
    // https://html.spec.whatwg.org/multipage/interaction.html#selector-active
    sandbox.register_callback(
        "__zw_set_doc_active",
        Box::new(|args| {
            let selector = args.first().map(String::from).unwrap_or_default();
            DOC_ACTIVE_SELECTOR.with(|slot| *slot.borrow_mut() = selector);
            "ok".into()
        }),
    );

    // k184（wptfyi-html，2026-12-05）：`document.designMode` 写通道——shim setter
    // （part06 `_zwDesignMode`，R3261）把 'on'/'off' 归一为 '1'/'0' 写入
    // [`DOC_DESIGN_MODE`] 槽，查询面经 [`sync_active_state`] 单漏斗注入。查询面无
    // retained Document 可直写，`__zw_set_doc_active` 同型。spec：designMode on 使
    // html（Document 子元素）成为 editing host → 整树 `:read-write`。
    // https://html.spec.whatwg.org/multipage/semantics-other.html#selector-read-write
    sandbox.register_callback(
        "__zw_set_doc_design_mode",
        Box::new(|args| {
            let on = args.first().map(|v| v == "1").unwrap_or(false);
            DOC_DESIGN_MODE.with(|slot| *slot.borrow_mut() = on);
            "ok".into()
        }),
    );

    // s326（html-semantics M2 切片 326）：`:filtered` 过滤态写通道——shim 过滤算法
    // （filterable select，whatwg/html #12050 谱系）在输入值变化重算后写入被滤
    // option 唯一选择器的 `\u001f` 连接串（空串 = 无过滤态；选择器是 CSS
    // ident/class/structural token，不含控制字符，病态含 \x1f 的选择器经解析 miss
    // 降级）。查询面无 retained Document 可直写，经 [`DOC_FILTERED_SELECTORS`] 槽 +
    // [`sync_filtered_state`] 在查询构建点注入（`__zw_set_doc_active` 同型）。
    // https://github.com/whatwg/html/issues/12050
    sandbox.register_callback(
        "__zw_set_doc_filtered",
        Box::new(|args| {
            let raw = args.first().map(String::from).unwrap_or_default();
            let list: Vec<String> = if raw.is_empty() {
                Vec::new()
            } else {
                raw.split('\u{1f}').map(String::from).collect()
            };
            DOC_FILTERED_SELECTORS.with(|slot| **slot.borrow_mut() = list);
            "ok".into()
        }),
    );

    // `element.removeAttribute(name)` / `delete el.dataset.x` —— 真移除属性（区别于 SetAttr 空值；
    // 布尔/存在性属性须移除才 unset）。记 `DomMutation::RemoveAttr`。
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_remove_attr",
        Box::new(move |args| {
            if args.len() >= 2 {
                m.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(DomMutation::RemoveAttr {
                        selector: args[0].clone(),
                        name: args[1].clone(),
                    });
            }
            "ok".into()
        }),
    );

    // `element.toggleAttribute(name, force?)`——R3192：**enqueue-时解析**决策（旧 apply-时解析使连续
    // toggle 返值 stale——shim 无法预测 apply 结果）。本回调计算 latest-wins presence（pending SetAttr/
    // RemoveAttr 经 [`sel_attr_override`] + 快照 [`has_attribute`]），决定 want，入队**具体** SetAttr/
    // RemoveAttr（非 ToggleAttribute），返 `"1"`/`"0"`（post-toggle presence）。enqueue-时解析使所有 lw
    // 读（getAttribute/hasAttribute/后续 toggle）经既有 sel_attr_override 一致反映——闭合 R3191 连续 toggle
    // 返值 stale 限制。force：`"1"` 强加、`"0"` 强移、缺省切换。注意锁序：先释放 m 锁再取 html 锁（避死锁）。
    let m = Arc::clone(mutations);
    let html = Arc::clone(dom_html);
    sandbox.register_callback(
        "__zw_toggle_attribute",
        Box::new(move |args| {
            if args.len() < 2 {
                return "0".into();
            }
            let force = if args.len() >= 3 {
                match args[2].as_str() {
                    "1" => Some(true),
                    "0" => Some(false),
                    _ => None,
                }
            } else {
                None
            };
            // latest-wins presence：pending SetAttr/RemoveAttr 优先（逆序首命中），无命中回落快照。
            let present = {
                let list = m.lock().unwrap_or_else(|e| e.into_inner());
                match sel_attr_override(&list, &args[0], &args[1]) {
                    Some(ov) => ov.is_some(),
                    None => {
                        drop(list);
                        let snap = html.lock().unwrap_or_else(|e| e.into_inner());
                        has_attribute(&snap, &args[0], &args[1])
                    }
                }
            };
            let want = force.unwrap_or(!present);
            let mut list = m.lock().unwrap_or_else(|e| e.into_inner());
            if want && !present {
                list.push(DomMutation::SetAttr {
                    selector: args[0].clone(),
                    name: args[1].clone(),
                    value: String::new(),
                });
            } else if !want && present {
                list.push(DomMutation::RemoveAttr {
                    selector: args[0].clone(),
                    name: args[1].clone(),
                });
            }
            drop(list);
            if want { "1".into() } else { "0".into() }
        }),
    );

    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_style_flush_barrier",
        Box::new(move |_args| {
            // 刀72：gCS 强制样式更新（style change event 边界）入队口——队列尾非
            // barrier 才插 [`DomMutation::StyleFlushBarrier`]（同一 drain 窗内连续
            // 属性读只落一个标记；热路径：gCS 每属性读一次锁检＋尾元素检，R3030
            // style_version 同锁级成本）。不用「自上界 barrier 起新增条数」判定：
            // drain 清空重长后 len 与陈旧界撞相等（len==prev）时会静默吞掉整个
            // drain 窗的边界（EventListener-invoke-legacy run4 T6 实证）。队列为空
            // （drain 刚清空）时尾为 None → 照插：空段 apply 早退、边界快照取当
            // 前 cached_styles，正是该窗后续变更的正确 before-change vintage。泵
            // apply 按 barrier 切段保留 before-change 基线（webview
            // apply_pending_shared_mutations 分段路径）。
            // https://drafts.csswg.org/cssom-1/#ref-for-force-a-style-update
            let mut list = m.lock().unwrap_or_else(|e| e.into_inner());
            if !matches!(list.last(), Some(DomMutation::StyleFlushBarrier)) {
                list.push(DomMutation::StyleFlushBarrier);
            }
            drop(list);
            "ok".into()
        }),
    );

    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_set_style",
        Box::new(move |args| {
            if args.len() >= 3 {
                m.lock().unwrap_or_else(|e| e.into_inner()).push(DomMutation::SetStyle {
                    selector: args[0].clone(),
                    property: args[1].clone(),
                    value: args[2].clone(),
                });
            }
            "ok".into()
        }),
    );

    // `el.style.removeProperty(prop)` — 真移除 style 声明（SetStyle 空值仍 push，不移除）。
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_remove_style",
        Box::new(move |args| {
            if args.len() >= 2 {
                m.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(DomMutation::RemoveStyle {
                        selector: args[0].clone(),
                        property: args[1].clone(),
                    });
            }
            "ok".into()
        }),
    );

    // R3194：`__zw_get_style_lw(sel)`——element inline style **latest-wins** 读（闭合 R3193 已知限制①：
    // sync set→read stale）。snapshot style 为基底，顺序 replay 同 sel 的 pending style-affecting mutation：
    // SetAttr('style',v) 整体覆盖 / RemoveAttr('style') 清空 / SetStyle per-prop merge / RemoveStyle per-prop
    // 移除。**保留 SetStyle/RemoveStyle 变体**（pipeline `is_paint_only_mutation` 依赖 property 粒度跳过
    // relayout——若 enqueue-时解析为 SetAttr('style',merged) 会丢 property 信息致 paint-only 优化失效）。
    let m = Arc::clone(mutations);
    let html = Arc::clone(dom_html);
    sandbox.register_callback(
        "__zw_get_style_lw",
        Box::new(move |args| {
            if args.is_empty() {
                return String::new();
            }
            let selector = &args[0];
            // 完整顺序 replay：基底为 snapshot style，顺序应用同 sel 的全部 style-affecting mutation
            //（SetAttr/RemoveAttr on 'style' 整体覆盖/清空，SetStyle/RemoveStyle per-prop merge/remove）。
            // 后 apply 自然覆盖先 apply（含 cssText SetAttr 覆盖此前 per-prop SetStyle）——latest-wins。
            // handle 变体（SetStyleOnHandle 等）key 不同，跳过。
            let mut style = {
                let snap = html.lock().unwrap_or_else(|e| e.into_inner());
                with_query_doc_live_aware(&snap, true, |doc| query_attr_from_html_doc(doc, selector, "style"))
            };
            let list = m.lock().unwrap_or_else(|e| e.into_inner());
            for mt in list.iter() {
                match mt {
                    DomMutation::SetAttr {
                        selector: s,
                        name,
                        value,
                    } if s == selector && name.eq_ignore_ascii_case("style") => {
                        style = value.clone();
                    }
                    DomMutation::RemoveAttr { selector: s, name }
                        if s == selector && name.eq_ignore_ascii_case("style") =>
                    {
                        style.clear();
                    }
                    DomMutation::SetStyle {
                        selector: s,
                        property,
                        value,
                    } if s == selector => {
                        // r2320（CSS Values 4 §10.11）：声明值 specified 折叠——与
                        // [`style_from_mutations_lw`] handle 臂同形（mutation log 保留
                        // 原文，sel 读出视图折叠）。WPT css-values serialize 桶解析
                        // 元素 #target 走本 sel 臂（sin-cos-tan-serialize 驱动）。
                        let folded = zero_css_parser::values::fold_decl_specified(property, value)
                            .unwrap_or_else(|| value.clone());
                        style = merge_style_property(&style, property, &folded);
                    }
                    DomMutation::RemoveStyle { selector: s, property } if s == selector => {
                        style = remove_style_property(&style, property);
                    }
                    _ => {}
                }
            }
            drop(list);
            style
        }),
    );

    // R3199：`__zw_get_style_lw_handle(handle)`——handle 元素 inline style **latest-wins** 读（闭合 R3194 已知
    // 限制①：handle style sync set→read stale）。句柄元素无快照基底（不在 HTML），正序 replay 同 handle 的
    // style-affecting 变更（SetAttrOnHandle/RemoveAttrOnHandle on 'style' 整体覆盖/清空，SetStyleOnHandle/
    // RemoveStyleOnHandle per-prop merge/remove）——与 `__zw_get_style_lw` 同算法（R3194），区别是无快照基底
    // + 用 *OnHandle 变体。保留 SetStyleOnHandle/RemoveStyleOnHandle 变体（pipeline `is_paint_only_mutation`
    // 依赖 property 粒度跳过 relayout——同 R3194 理由）。
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_get_style_lw_handle",
        Box::new(move |args| {
            let handle = args.first().map(String::from).unwrap_or_default();
            // OPTIMIZATION: 全队列正序 replay → 增量索引投影（t8c 同型）。原实现每读
            // O(全队列) 扫描 + 逐 op 折叠，编辑命令风格读风暴下每读全批扫描把
            // multitest-ab 单连续执行页（628 夹具）推过 300s 引擎脚本门（Exp A 撤臂
            // 完走 10092 行定谳热源唯此回调）。投影语义与 [`style_from_mutations_lw`]
            // 逐构造恒等（同 merge/remove 折叠函数正序跨调用持版，折叠成本移至水位
            // 推进每 op 恰一次），水位增量 + drain 代际失效同 [`with_shared_state_index`]。
            shared_state_style(&m, &handle)
        }),
    );

    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_has_style_record_handle",
        Box::new(move |args| {
            let handle = args.first().map(String::from).unwrap_or_default();
            if with_shared_state_index(&m, |idx| idx.styles.contains_key(&handle)) {
                "1".into()
            } else {
                "0".into()
            }
        }),
    );

    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_set_text",
        Box::new(move |args| {
            if args.len() >= 2 {
                m.lock().unwrap_or_else(|e| e.into_inner()).push(DomMutation::SetText {
                    selector: args[0].clone(),
                    text: args[1].clone(),
                });
            }
            "ok".into()
        }),
    );

    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_remove",
        Box::new(move |args| {
            if let Some(sel) = args.first() {
                m.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(DomMutation::Remove { selector: sel.clone() });
            }
            "ok".into()
        }),
    );

    let m = Arc::clone(mutations);
    let c = HANDLE_COUNTER.with(|h| h.clone());
    sandbox.register_callback(
        "__zw_create_element",
        Box::new(move |args| {
            let tag = args.first().map(String::from).unwrap_or_else(|| "div".into());
            let n = c.fetch_add(1, Ordering::Relaxed);
            let handle = format!("__n{n}");
            m.lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(DomMutation::CreateElement {
                    handle: handle.clone(),
                    tag,
                });
            handle
        }),
    );

    // `__zw_create_element_ns(namespace, qualifiedName)`——document.createElementNS（js-dom M4 / R18）。
    // 区别 `__zw_create_element`：经 `DomMutation::CreateElementNS` → `doc.create_element_ns`，**大小写敏感**
    // 保留原 qualified name（spec createElementNS 不小写），且记录 namespace 供 `namespaceURI` getter。
    // shim `createElementNS` 调本回调，并把句柄记入 `_nsHandles`（存原 qualified name + ns），
    // 使 `tagName`/`prefix`/`localName`/`namespaceURI` getter 返大小写敏感正确值。
    let m = Arc::clone(mutations);
    let c = HANDLE_COUNTER.with(|h| h.clone());
    sandbox.register_callback(
        "__zw_create_element_ns",
        Box::new(move |args| {
            let namespace = args.first().map(String::from).unwrap_or_default();
            let qualified = args.get(1).map(String::from).unwrap_or_else(|| "div".into());
            let n = c.fetch_add(1, Ordering::Relaxed);
            let handle = format!("__n{n}");
            m.lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(DomMutation::CreateElementNS {
                    handle: handle.clone(),
                    namespace,
                    qualified_name: qualified,
                });
            handle
        }),
    );

    let m = Arc::clone(mutations);
    let c = HANDLE_COUNTER.with(|h| h.clone());
    sandbox.register_callback(
        "__zw_create_text",
        Box::new(move |args| {
            let text = args.first().map(String::from).unwrap_or_default();
            let n = c.fetch_add(1, Ordering::Relaxed);
            let handle = format!("__n{n}");
            m.lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(DomMutation::CreateTextNode {
                    handle: handle.clone(),
                    text,
                });
            handle
        }),
    );

    // `__zw_create_comment(text)`——document.createComment（R2816）。镜像 `__zw_create_text`（注释 nodeType 8）。
    let m = Arc::clone(mutations);
    let c = HANDLE_COUNTER.with(|h| h.clone());
    sandbox.register_callback(
        "__zw_create_comment",
        Box::new(move |args| {
            let text = args.first().map(String::from).unwrap_or_default();
            let n = c.fetch_add(1, Ordering::Relaxed);
            let handle = format!("__n{n}");
            m.lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(DomMutation::CreateComment {
                    handle: handle.clone(),
                    text,
                });
            handle
        }),
    );

    // `__zw_create_processing_instruction(target, data)`——document.createProcessingInstruction（js-dom M4，
    // spec `dom-document-createprocessinginstruction`）。PI 节点 nodeType 7。镜像 `__zw_create_comment`。
    // spec 校验（非法 target Name / data 含 `?>`）已在 JS 桥（shim）同步抛 DOMException，此处仅收合法值。
    let m = Arc::clone(mutations);
    let c = HANDLE_COUNTER.with(|h| h.clone());
    sandbox.register_callback(
        "__zw_create_processing_instruction",
        Box::new(move |args| {
            let target = args.first().map(String::from).unwrap_or_default();
            let data = args.get(1).map(String::from).unwrap_or_default();
            let n = c.fetch_add(1, Ordering::Relaxed);
            let handle = format!("__n{n}");
            m.lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(DomMutation::CreateProcessingInstruction {
                    handle: handle.clone(),
                    target,
                    data,
                });
            handle
        }),
    );

    let m = Arc::clone(mutations);
    let c = HANDLE_COUNTER.with(|h| h.clone());
    sandbox.register_callback(
        "__zw_create_document_fragment",
        Box::new(move |_args| {
            let n = c.fetch_add(1, Ordering::Relaxed);
            let handle = format!("__n{n}");
            m.lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(DomMutation::CreateDocumentFragment { handle: handle.clone() });
            handle
        }),
    );

    // s173（html-semantics M2）：**给定句柄**的 fragment 绑定——shim 本地句柄（声明式
    // shadow root register 面的 `__ds{n}`，无 engine 身份）在惰性镜像构建时一次性
    // 补 engine 绑定（CreateDocumentFragment 给定句柄臂），后续 AppendChildByHandle
    // 镜像批 parent 正常解析。与自 mint 版的差异仅在句柄来源。
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_declare_fragment",
        Box::new(move |args| {
            if let Some(handle) = args.first().filter(|handle| !handle.is_empty()) {
                m.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(DomMutation::CreateDocumentFragment { handle: handle.clone() });
            }
            "ok".into()
        }),
    );

    // s168（html-semantics M2）：attachShadow 物化通道——宿主按身份分双回调（镜像
    // append_child / append_child_handle 对偶）。mode 枚举与二次 attach 校验在 shim
    // 侧（spec attach a shadow root 步骤），engine 收到即物化。
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_attach_shadow",
        Box::new(move |args| {
            if args.len() >= 3 {
                // s180/gethtml：args[3..] 为 init 状态位（"1"/"0"；旧 shim 调用
                // 不传时按 false——兼容窗口内零行为变化）。45 号 M3 手动臂起
                // args[6] 为 slotAssignment manual 位（"1" = manual）。
                m.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(DomMutation::AttachShadow {
                        host_selector: args[0].clone(),
                        root_handle: args[1].clone(),
                        mode: args[2].clone(),
                        delegates_focus: args.get(3).map(|s| s == "1").unwrap_or(false),
                        clonable: args.get(4).map(|s| s == "1").unwrap_or(false),
                        serializable: args.get(5).map(|s| s == "1").unwrap_or(false),
                        slot_assignment: args.get(6).map(|s| s == "1").unwrap_or(false),
                    });
            }
            "ok".into()
        }),
    );

    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_attach_shadow_handle",
        Box::new(move |args| {
            if args.len() >= 3 {
                m.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(DomMutation::AttachShadowOnHandle {
                        host_handle: args[0].clone(),
                        root_handle: args[1].clone(),
                        mode: args[2].clone(),
                        delegates_focus: args.get(3).map(|s| s == "1").unwrap_or(false),
                        clonable: args.get(4).map(|s| s == "1").unwrap_or(false),
                        serializable: args.get(5).map(|s| s == "1").unwrap_or(false),
                        slot_assignment: args.get(6).map(|s| s == "1").unwrap_or(false),
                    });
            }
            "ok".into()
        }),
    );

    // 45 号 shadow-dom-rendering M3 手动臂：`HTMLSlotElement.assign()` 渲染镜像
    // 通道——args[0] 为 slot 引用（句柄优先，回落选择器），args[1..] 为手动分配
    // 节点引用（顺序保留 = 渲染序；无参 assign() = 空列表 = 清表）。spec 参数
    // 校验（非节点 TypeError）与跨 slot 抢占 victim 同步在 shim 侧。
    // https://dom.spec.whatwg.org/#dom-slot-assign
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_slot_assign",
        Box::new(move |args| {
            if !args.is_empty() {
                m.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(DomMutation::SlotAssign {
                        slot_ref: args[0].clone(),
                        nodes: args[1..].to_vec(),
                    });
            }
            "ok".into()
        }),
    );

    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_append_fragment_children",
        Box::new(move |args| {
            if args.len() >= 2 {
                m.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(DomMutation::AppendFragmentChildren {
                        parent_selector: args[0].clone(),
                        fragment_handle: args[1].clone(),
                    });
            }
            "ok".into()
        }),
    );

    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_append_fragment_children_handle",
        Box::new(move |args| {
            if args.len() >= 2 {
                m.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(DomMutation::AppendFragmentChildrenByHandle {
                        parent_handle: args[0].clone(),
                        fragment_handle: args[1].clone(),
                    });
            }
            "ok".into()
        }),
    );

    // t8i（site-compat bilibili-20261002-r1）：fragment flatten 到 create 句柄 ref 前
    //（comment 锚形态——lit commit / Vue insertStaticContent；子可能为 M 域解析代理
    // 无 handle，故以 fragment 句柄整体 wire，host 侧 move_fragment_children 平展）。
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_insert_fragment_children_before_handle",
        Box::new(move |args| {
            if args.len() >= 3 {
                m.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(DomMutation::InsertFragmentChildrenBeforeHandle {
                        parent_handle: args[0].clone(),
                        fragment_handle: args[1].clone(),
                        ref_handle: args[2].clone(),
                    });
            }
            "ok".into()
        }),
    );

    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_insert_fragment_before",
        Box::new(move |args| {
            if args.len() >= 3 {
                m.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(DomMutation::InsertFragmentBefore {
                        parent_selector: args[0].clone(),
                        fragment_handle: args[1].clone(),
                        ref_selector: args[2].clone(),
                    });
            }
            "ok".into()
        }),
    );

    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_insert_fragment_before_handle",
        Box::new(move |args| {
            if args.len() >= 3 {
                m.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(DomMutation::InsertFragmentBeforeByHandle {
                        parent_handle: args[0].clone(),
                        fragment_handle: args[1].clone(),
                        ref_selector: args[2].clone(),
                    });
            }
            "ok".into()
        }),
    );

    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_append_child",
        Box::new(move |args| {
            if args.len() >= 2 {
                m.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(DomMutation::AppendChild {
                        parent_selector: args[0].clone(),
                        child_handle: args[1].clone(),
                    });
            }
            "ok".into()
        }),
    );

    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_append_child_handle",
        Box::new(move |args| {
            if args.len() >= 2 {
                m.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(DomMutation::AppendChildByHandle {
                        parent_handle: args[0].clone(),
                        child_handle: args[1].clone(),
                    });
            }
            "ok".into()
        }),
    );

    // 45 号 shadow-dom-rendering M3：sel 子挂容器 handle 的 append 接线（R97 noWire
    // 缺口补全——shadow 容器 appendChild(selChild) 的 engine 落树，变体 doc 记语义）。
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_append_child_handle_sel",
        Box::new(move |args| {
            if args.len() >= 2 {
                m.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(DomMutation::AppendChildByHandleSel {
                        parent_handle: args[0].clone(),
                        child_selector: args[1].clone(),
                    });
            }
            "ok".into()
        }),
    );

    // t7（js-dom P15 修复）：plain 祖先 append 的路径寻址回调——path 由 shim 以
    // 逗号连接的 child-index 串传入（如 "0,2,1"），此处解析为 Vec<u32>。
    let parse_child_path =
        |s: &str| -> Vec<u32> { s.split(',').filter_map(|p| p.trim().parse::<u32>().ok()).collect() };
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_append_child_handle_path",
        Box::new(move |args| {
            if args.len() >= 3 {
                m.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(DomMutation::AppendChildByHandlePath {
                        parent_handle: args[0].clone(),
                        path: parse_child_path(&args[1]),
                        child_handle: args[2].clone(),
                    });
            }
            "ok".into()
        }),
    );

    // r80（properties-value clone-gcs 修复，2026-11-24）：clone 重解析子树的 handle
    // 视图重绑回调——宿主已经 SetInnerHtmlOnHandle 物化真实子树，shim 重建臂铸的
    // handle 需重绑到物化 attached 节点（语义见 [`DomMutation::BindHandleByPath`]）。
    // path 口径同 `__zw_append_child_handle_path`（逗号连接 child-index 串）。
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_bind_handle_by_path",
        Box::new(move |args| {
            if args.len() >= 3 {
                m.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(DomMutation::BindHandleByPath {
                        anchor_handle: args[0].clone(),
                        path: parse_child_path(&args[1]),
                        handle: args[2].clone(),
                    });
            }
            "ok".into()
        }),
    );

    // Bind the shim wrapper to the element created by the earlier innerHTML write.
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_bind_handle_to_selector",
        Box::new(move |args| {
            if let [selector, handle] = args {
                m.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(DomMutation::BindHandleToSel {
                        selector: selector.clone(),
                        handle: handle.clone(),
                    });
            }
            "ok".into()
        }),
    );

    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_append_child_sel_path",
        Box::new(move |args| {
            if args.len() >= 3 {
                m.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(DomMutation::AppendChildBySelPath {
                        parent_selector: args[0].clone(),
                        path: parse_child_path(&args[1]),
                        child_handle: args[2].clone(),
                    });
            }
            "ok".into()
        }),
    );

    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_insert_before",
        Box::new(move |args| {
            if args.len() >= 3 {
                m.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(DomMutation::InsertBefore {
                        parent_selector: args[0].clone(),
                        child_handle: args[1].clone(),
                        ref_selector: args[2].clone(),
                    });
            }
            "ok".into()
        }),
    );

    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_insert_before_handle",
        Box::new(move |args| {
            if args.len() >= 3 {
                m.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(DomMutation::InsertBeforeByHandle {
                        parent_handle: args[0].clone(),
                        child_handle: args[1].clone(),
                        ref_selector: args[2].clone(),
                    });
            }
            "ok".into()
        }),
    );

    // js-dom M3 R101：全 handle 形态 insertBefore（父/子/ref 都是 create 句柄）——
    // Vue v-for 的 li 挂接形态（anchor comment 无 selector 可翻译）。
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_insert_before_handle_handle",
        Box::new(move |args| {
            if args.len() >= 3 {
                m.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(DomMutation::InsertBeforeByHandleHandle {
                        parent_handle: args[0].clone(),
                        child_handle: args[1].clone(),
                        ref_handle: args[2].clone(),
                    });
            }
            "ok".into()
        }),
    );

    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_set_attr_handle",
        Box::new(move |args| {
            if args.len() >= 3 {
                m.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(DomMutation::SetAttrOnHandle {
                        handle: args[0].clone(),
                        name: args[1].clone(),
                        value: args[2].clone(),
                    });
            }
            "ok".into()
        }),
    );

    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_set_style_handle",
        Box::new(move |args| {
            if args.len() >= 3 {
                m.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(DomMutation::SetStyleOnHandle {
                        handle: args[0].clone(),
                        property: args[1].clone(),
                        value: args[2].clone(),
                    });
            }
            "ok".into()
        }),
    );

    // `el.style.removeProperty(prop)` 的 handle 版（detached createElement 元素）。
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_remove_style_handle",
        Box::new(move |args| {
            if args.len() >= 2 {
                m.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(DomMutation::RemoveStyleOnHandle {
                        handle: args[0].clone(),
                        property: args[1].clone(),
                    });
            }
            "ok".into()
        }),
    );

    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_set_text_handle",
        Box::new(move |args| {
            if args.len() >= 2 {
                m.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(DomMutation::SetTextOnHandle {
                        handle: args[0].clone(),
                        text: args[1].clone(),
                    });
            }
            "ok".into()
        }),
    );

    let m = Arc::clone(mutations);
    sandbox.register_callback(
        // js-dom M4 R48：parsed 文本/注释子节点的 CharacterData 编辑——按父 sel + child 索引定位。
        "__zw_set_child_text",
        Box::new(move |args| {
            if args.len() >= 3
                && let Ok(idx) = args[1].parse::<usize>()
            {
                m.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(DomMutation::SetChildText {
                        parent_selector: args[0].clone(),
                        child_index: idx,
                        text: args[2].clone(),
                    });
            }
            "ok".into()
        }),
    );

    // siteopt slice24：parsed 非元素子节点（文本/注释/PI）移除——`Node.removeChild`
    // sel-based 路径的 host 真相同步（与 `__zw_set_child_text` 同「父 sel + child 索引」
    // 定位口径；此前四条移除分支均只认 handle/sel 身份，parsed CharacterData 静默穿透，
    // baidu san 水合的 s-data 注释移除失效即此形态）。kill-switch：`ZW_REMOVE_CHILD_AT=0`
    // 回退（off 臂不注册回调，shim 分支的 typeof guard 落回旧形态），照
    // `ZW_MO_HOST_TRIGGER` 先例。
    // https://dom.spec.whatwg.org/#dom-node-removechild
    if std::env::var("ZW_REMOVE_CHILD_AT").as_deref() != Ok("0") {
        let m = Arc::clone(mutations);
        sandbox.register_callback(
            "__zw_remove_child_at",
            Box::new(move |args| {
                if args.len() >= 2
                    && let Ok(idx) = args[1].parse::<usize>()
                {
                    m.lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .push(DomMutation::RemoveChildAt {
                            parent_selector: args[0].clone(),
                            child_index: idx,
                        });
                }
                "ok".into()
            }),
        );
    }

    // editing-compat 嵌套簇 B1（2026-11-12）：sel 父 + handle 子 + bare 文本 ref 的带位
    // 插入——`__zw_insert_child_at(parentSel, childIndex, childHandle)`（与
    // `__zw_set_child_text`/`__zw_remove_child_at` 同「父 sel + child 索引」定位口径；
    // bare ref 无 selector 可寻址，[`DomMutation::InsertBefore`] 覆盖不了）。
    // kill-switch：`ZW_INSERT_CHILD_AT=0` 回退（off 臂不注册回调，shim 新臂的 typeof
    // guard 落回旧静默形态），照 `ZW_REMOVE_CHILD_AT` 先例。
    if std::env::var("ZW_INSERT_CHILD_AT").as_deref() != Ok("0") {
        let m = Arc::clone(mutations);
        sandbox.register_callback(
            "__zw_insert_child_at",
            Box::new(move |args| {
                if args.len() >= 3
                    && let Ok(idx) = args[1].parse::<usize>()
                {
                    m.lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .push(DomMutation::InsertChildAt {
                            parent_selector: args[0].clone(),
                            child_index: idx,
                            child_handle: args[2].clone(),
                        });
                }
                "ok".into()
            }),
        );
    }

    // editing-compat D1（marker 语料管线）：sel 域 innerHTML= 解析子树的 CharacterData
    // 写/移除持久化——定位 = 锚 sel + child-index 下行路径（解析子树中间层元素无唯一
    // selector，单级 child_index 不够；路径由 shim 自目标节点上行收集）。kill-switch：
    // `ZW_SEL_PATH_MUTATION=0` 回退（off 臂不注册回调，shim stamping 的 typeof guard
    // 整体关闭——写回本地快照旧行为，caret 重锚登记表不建立），照 `ZW_REMOVE_CHILD_AT`
    // 先例。
    // https://dom.spec.whatwg.org/#concept-node-pre-insert
    if std::env::var("ZW_SEL_PATH_MUTATION").as_deref() != Ok("0") {
        let m = Arc::clone(mutations);
        sandbox.register_callback(
            "__zw_set_child_text_path",
            Box::new(move |args| {
                if args.len() >= 3
                    && let Some(path) = parse_child_index_path(&args[1])
                {
                    m.lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .push(DomMutation::SetChildTextByPath {
                            anchor_selector: args[0].clone(),
                            path,
                            text: args[2].clone(),
                        });
                }
                "ok".into()
            }),
        );
        let m = Arc::clone(mutations);
        sandbox.register_callback(
            "__zw_remove_child_at_path",
            Box::new(move |args| {
                if args.len() >= 2
                    && let Some(path) = parse_child_index_path(&args[1])
                {
                    m.lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .push(DomMutation::RemoveChildAtPath {
                            anchor_selector: args[0].clone(),
                            path,
                        });
                }
                "ok".into()
            }),
        );
        // editing goal d23（B1 切片 3）：sel-path 定位 insertAdjacentHTML（plain 域
        // 选区锚的结构面宿主落地——变体文档见 [`DomMutation::InsertAdjacentHtmlByPath`]）。
        let m = Arc::clone(mutations);
        sandbox.register_callback(
            "__zw_insert_adjacent_html_path",
            Box::new(move |args| {
                if args.len() >= 4
                    && let Some(path) = parse_child_index_path(&args[1])
                {
                    m.lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .push(DomMutation::InsertAdjacentHtmlByPath {
                            anchor_selector: args[0].clone(),
                            path,
                            position: args[2].clone(),
                            html: args[3].clone(),
                        });
                }
                "ok".into()
            }),
        );
    }

    let html = Arc::clone(dom_html);
    let muts_ih = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_get_inner_html",
        Box::new(move |args| {
            let sel = args.first().map(String::from).unwrap_or_default();
            // R5002 M3 片 b（html-syntax-compat）：读链切**查询视图文档**——旧
            // live-aware 直读 live doc，同 turn InsertAdjacentHtml 烘焙的子树（含
            // template contents）缺席（查询面 view doc 有、读链 live 无 → 查询命中
            // 元素的 innerHTML/子树读恒空，WPT template.html 两断言 + ambiguous-
            // ampersand 写入子树读链根因）。视图文档无 pending structural mutations
            // 时走同一 live fast path（with_query_view_doc 的 live_ok 臂），空闲期
            // 零行为/零成本变化；Remove/SetInnerHtml 仍按 R57/R3029 约定排除在
            // 烘焙范围外（removed 子树读回落快照语义不变）。
            with_query_view_doc(&html, &muts_ih, |doc, _| query_inner_html_from_html_doc(doc, &sel))
        }),
    );

    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_set_inner_html",
        Box::new(move |args| {
            if args.len() >= 2 {
                m.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(DomMutation::SetInnerHtml {
                        selector: args[0].clone(),
                        html: args[1].clone(),
                    });
            }
            "ok".into()
        }),
    );

    let html = Arc::clone(dom_html);
    sandbox.register_callback(
        "__zw_get_outer_html",
        Box::new(move |args| {
            let sel = args.first().map(String::from).unwrap_or_default();
            let snap = html.lock().unwrap_or_else(|e| e.into_inner());
            with_query_doc_live_aware(&snap, true, |doc| query_outer_html_from_html_doc(doc, &sel))
        }),
    );

    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_set_outer_html",
        Box::new(move |args| {
            if args.len() >= 2 {
                m.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(DomMutation::SetOuterHtml {
                        selector: args[0].clone(),
                        html: args[1].clone(),
                    });
            }
            "ok".into()
        }),
    );

    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_get_inner_html_handle",
        Box::new(move |args| {
            let handle = args.first().map(String::from).unwrap_or_default();
            // t8c 泛化：增量索引（原每次全队列逆序扫——gethtml 语料热点 10 读/子测试）。
            shared_state_inner_html(&m, &handle).unwrap_or_default()
        }),
    );

    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_set_inner_html_handle",
        Box::new(move |args| {
            if args.len() >= 2 {
                m.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(DomMutation::SetInnerHtmlOnHandle {
                        handle: args[0].clone(),
                        html: args[1].clone(),
                    });
            }
            "ok".into()
        }),
    );

    // s180/gethtml（M3 Batch 2）：setHTMLUnsafe 物化通道（sel / handle 对偶，镜像
    // __zw_set_inner_html 注册面）。物化语义在 apply 侧 replace_inner_html_unsafe。
    // 刀k400：第 3 参＝rwc 路由面目标表 JSON（part13 资格门通过才传；缺席 None）。
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_set_inner_html_unsafe",
        Box::new(move |args| {
            if args.len() >= 2 {
                m.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(DomMutation::SetInnerHtmlUnsafe {
                        selector: args[0].clone(),
                        html: args[1].clone(),
                        rwc_targets: args.get(2).cloned(),
                    });
            }
            "ok".into()
        }),
    );

    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_set_inner_html_handle_unsafe",
        Box::new(move |args| {
            if args.len() >= 2 {
                m.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(DomMutation::SetInnerHtmlOnHandleUnsafe {
                        handle: args[0].clone(),
                        html: args[1].clone(),
                        rwc_targets: args.get(2).cloned(),
                    });
            }
            "ok".into()
        }),
    );

    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_insert_adjacent_html",
        Box::new(move |args| {
            if args.len() >= 3 {
                m.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(DomMutation::InsertAdjacentHtml {
                        selector: args[0].clone(),
                        position: args[1].clone(),
                        html: args[2].clone(),
                    });
            }
            "ok".into()
        }),
    );

    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_insert_adjacent_text",
        Box::new(move |args| {
            if args.len() >= 3 {
                m.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(DomMutation::InsertAdjacentText {
                        selector: args[0].clone(),
                        position: args[1].clone(),
                        text: args[2].clone(),
                    });
            }
            "ok".into()
        }),
    );

    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_insert_adjacent_element",
        Box::new(move |args| {
            if args.len() >= 3 {
                m.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(DomMutation::InsertAdjacentElement {
                        selector: args[0].clone(),
                        position: args[1].clone(),
                        child_handle: args[2].clone(),
                    });
            }
            "ok".into()
        }),
    );

    // R182（js-dom M4）：sel 子形态 insertAdjacentElement（静态页面元素移动）。
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_insert_adjacent_sel_element",
        Box::new(move |args| {
            if args.len() >= 3 {
                m.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(DomMutation::InsertAdjacentSelElement {
                        selector: args[0].clone(),
                        position: args[1].clone(),
                        child_selector: args[2].clone(),
                    });
            }
            "ok".into()
        }),
    );

    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_remove_handle",
        Box::new(move |args| {
            if let Some(handle) = args.first() {
                m.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(DomMutation::RemoveHandle { handle: handle.clone() });
            }
            "ok".into()
        }),
    );

    // dc2-s10k33（刀㉝）：handle-only 元素 insertAdjacentHTML（变体文档见
    // [`DomMutation::InsertAdjacentHtmlOnHandle`]）——apply 侧复用
    // [`insert_adjacent_html`] 核心（position 规范化/context element/兄弟位
    // parent 遍历与 sel 面同一函数路径）。
    // https://w3c.github.io/dom/#dom-element-insertadjacenthtml
    let m = Arc::clone(mutations);
    sandbox.register_callback(
        "__zw_insert_adjacent_html_on_handle",
        Box::new(move |args| {
            if args.len() >= 3 {
                m.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(DomMutation::InsertAdjacentHtmlOnHandle {
                        handle: args[0].clone(),
                        position: args[1].clone(),
                        html: args[2].clone(),
                    });
            }
            "ok".into()
        }),
    );

    // `HTMLCanvasElement.getContext('2d')`（R2795，canvas slice 1）——host 持 CanvasRegistry（上下文表 + 渐变表），
    // `__zw_canvas_op(handle, op, ...args)` 串参派发（详见 [`canvas_context_op`]）。getContext2d 创建
    // 上下文返 id；getImageData 返 "w:h;r,g,b,a,..."；其余 op 返 "ok"。host 未注册 → shim no-throw 回落。
    // R3268：registry 由调用方创建并传入——painter 需要同一 registry 把 canvas 内容
    // 桥接为显示图元（canvas 显示链路）。
    let canvas_reg = Arc::clone(canvas_registry);
    sandbox.register_callback(
        "__zw_canvas_op",
        Box::new(move |args: &[String]| -> String {
            let handle = args.first().map(String::as_str).unwrap_or("0");
            let op = args.get(1).map(String::as_str).unwrap_or("");
            let rest = if args.len() > 2 { &args[2..] } else { &[] };
            let mut reg = canvas_reg.lock().unwrap_or_else(|e| e.into_inner());
            canvas_context_op(&mut reg, handle, op, rest)
        }),
    );

    // S183（html-semantics M2）：`input type=color` 值清洗算法的 CSS `<color>` 解析臂
    //（HTML §4.10.5.1.19 color state；WPT forms/the-input-element/color.html 钉态）。
    // 入参为 shim 已 strip newlines + trim 的原串；复用 canvas 同源解析
    //（[`super::canvas::try_parse_canvas_color`]：zero_css_parser parse_color →
    // render Color，覆盖关键词/3-8 位 hex/rgb()/hsl()/color(display-p3)/系统颜色/
    // transparent/currentColor）。成功返 "r,g,b,a"（0-255 u8 sRGB），失败/空返空串
    //（shim 判空回落 '#000000'）。纯函数，无 DOM 状态。
    sandbox.register_callback(
        "__zw_parse_color_rgba",
        Box::new(|args: &[String]| -> String {
            let raw = args.first().map(String::as_str).unwrap_or("");
            match super::canvas::try_parse_canvas_color(raw) {
                Some(c) => format!("{},{},{},{}", c.r, c.g, c.b, c.a),
                None => String::new(),
            }
        }),
    );

    // T54（cssom-1 §CSSStyleDeclaration 属性写 + css-values-4 文法校验）：inline
    // style 写面值校验——`el.style.rotate = 'asin()'` 非法形整体拒绝（WPT invalid
    // 面驱动）。裁决委托 [`zero_style_system::validate_decl_value`]（白名单口径：
    // 表外属性放行，兼容面零回退）；返 "true"/"false"。纯函数，无 DOM 状态。
    sandbox.register_callback(
        "__zw_validate_decl_value",
        Box::new(|args: &[String]| -> String {
            let prop = args.first().map(String::as_str).unwrap_or("");
            let value = args.get(1).map(String::as_str).unwrap_or("");
            if zero_style_system::validate_decl_value(prop, value) {
                "true".to_string()
            } else {
                "false".to_string()
            }
        }),
    );

    // wptfyi-css knife-fv1（css-fonts-4 §font-feature-values-cssom）：@font-feature-values
    // 单规则解析 + canonical cssText——shim `_ruleFromText` FFV 写面分支裁决：空返 =
    // 整条非法（shim 抛 SyntaxError DOMException，cssom-1 insertRule 非法规则文本语义，
    // 语料 invalid:true 形钉）；非空返 JSON `{cssText, families, defs}` 供 type-14
    // 规则物化 + 六类 CSSFontFeatureValuesMap。解析/串化单源 [`zero_css_parser`]
    // （lexer 转义解码 `\6e` 形、族名文法、值定义个数上限——insertRule 与 stylesheet
    // 两通道同文法）。纯函数，无 DOM 状态。
    // https://drafts.csswg.org/css-fonts-4/#font-feature-values-cssom
    sandbox.register_callback(
        "__zw_parse_ffv_rule",
        Box::new(|args: &[String]| -> String {
            let text = args.first().map(String::as_str).unwrap_or("");
            let sheet = zero_css_parser::Parser::parse_stylesheet(text);
            let Some(zero_css_parser::ast::Rule::FontFeatureValues(rule)) = sheet.rules.first() else {
                return String::new();
            };
            let kinds = [
                (zero_css_parser::ast::FontFeatureValueKind::Styleset, "styleset"),
                (zero_css_parser::ast::FontFeatureValueKind::Stylistic, "stylistic"),
                (
                    zero_css_parser::ast::FontFeatureValueKind::CharacterVariant,
                    "character-variant",
                ),
                (zero_css_parser::ast::FontFeatureValueKind::Swash, "swash"),
                (zero_css_parser::ast::FontFeatureValueKind::Ornaments, "ornaments"),
                (zero_css_parser::ast::FontFeatureValueKind::Annotation, "annotation"),
            ];
            let mut defs = serde_json::Map::new();
            for (kind, name) in kinds {
                let items: Vec<serde_json::Value> = rule
                    .definitions
                    .iter()
                    .filter(|d| d.kind == kind)
                    .map(|d| serde_json::json!([d.name, d.values]))
                    .collect();
                defs.insert(name.to_string(), serde_json::Value::Array(items));
            }
            serde_json::json!({
                "cssText": zero_css_parser::serialize::serialize_font_feature_values_css_text(rule),
                "families": rule.families.join(", "),
                "defs": defs,
            })
            .to_string()
        }),
    );

    // wptfyi-css 刀 ATP：@property 规则 wire 物化单源回调（css-properties-values-api-1
    // §at-property-rule + cssom-1 CSSPropertyRule——shim CSSPropertyRule.name/syntax/
    // inherits/initialValue/cssText 读面 + insertRule 写面共用，fv1 `__zw_parse_ffv_rule`
    // 单实现双通道同型）。解析/串化单源 [`zero_css_parser`]（描述符有效门 + canonical
    // cssText 固定序）。纯函数，无 DOM 状态。
    // https://drafts.css-houdini.org/css-properties-values-api-1/
    sandbox.register_callback(
        "__zw_parse_property_rule",
        Box::new(|args: &[String]| -> String {
            let text = args.first().map(String::as_str).unwrap_or("");
            let sheet = zero_css_parser::Parser::parse_stylesheet(text);
            let Some(zero_css_parser::ast::Rule::Property(rule)) = sheet.rules.first() else {
                return String::new();
            };
            let syntax_content =
                zero_css_parser::parser::syntax_string_content(&rule.syntax).unwrap_or_else(|| rule.syntax.clone());
            serde_json::json!({
                "cssText": zero_css_parser::serialize::serialize_property_rule_css_text(rule),
                "name": rule.name,
                "syntax": syntax_content,
                "inherits": rule.inherits,
                "initialValue": rule.initial_value,
            })
            .to_string()
        }),
    );

    // wptfyi-css 刀 KF：@keyframes 规则 wire 物化单源回调（css-animations-1
    // §at-ruledef-keyframes + cssom-1 CSSKeyframesRule——shim cssRules 读面
    // wire cssText 再解析 + insertRule 写面共用，`__zw_parse_property_rule`
    // 单实现双通道同型）。解析/串化单源 [`zero_css_parser`]（名 <custom-ident>
    // | <string> 文法门在解析站裁决——CSS-wide 关键字/none/空串拒）。纯函数，
    // 无 DOM 状态。
    // https://drafts.csswg.org/css-animations-1/#at-ruledef-keyframes
    sandbox.register_callback(
        "__zw_parse_keyframes_rule",
        Box::new(|args: &[String]| -> String {
            let text = args.first().map(String::as_str).unwrap_or("");
            let sheet = zero_css_parser::Parser::parse_stylesheet(text);
            let Some(zero_css_parser::ast::Rule::Keyframes(rule)) = sheet.rules.first() else {
                return String::new();
            };
            serde_json::json!({
                "cssText": zero_css_parser::serialize::serialize_keyframes_css_text(rule),
                "name": rule.name,
                "keyframes": rule
                    .keyframes
                    .iter()
                    .map(|kf| serde_json::json!({
                        "keyText": zero_css_parser::serialize::serialize_keyframe_selectors(&kf.selectors),
                        "cssText": format!(
                            "{} {{ {} }}",
                            zero_css_parser::serialize::serialize_keyframe_selectors(&kf.selectors),
                            kf.declarations
                                .iter()
                                .map(|d| if d.important {
                                    format!("{}: {} !important;", d.property, d.value)
                                } else {
                                    format!("{}: {};", d.property, d.value)
                                })
                                .collect::<Vec<_>>()
                                .join(" ")
                        ),
                    }))
                    .collect::<Vec<_>>(),
            })
            .to_string()
        }),
    );

    // wptfyi-css 刀 k114＋k115：@function 规则文法＋CSSOM 结构化面单源回调
    //（css-mixins-1 §2.1.1 `<function-parameter-list>` 严格文法＋§3
    // CSSFunctionRule 接口面——shim 构造表 replaceSync 空体保留门＋insertRule
    // 写面＋_makeFnRule 结构化物化共用，`__zw_parse_property_rule` 单实现双
    // 通道同型）。shim 两种调用形：整规则与仅 prelude（replaceSync `}` 切分器
    // 产形）——后者补 ` {}` 成整规则文（文法门只看 prelude）。非法返空串
    //（调用方裁决语义：replaceSync 空体丢弃形恒同 / insertRule 抛 SyntaxError）。
    // k115 canonical 序列化域：type() 剥壳展开（`type(<length> | auto)` →
    // `<length> | auto`，None/`type(*)` → `*`——getParameters/returnType/cssText
    // 共用单源）；body 折叠（首现位置＋末值，css-mixins-1 §4 后者胜）；canonical
    // cssText（css-syntax-3 #serialize-an-identifier escape 重编码——AST decoded
    // 名经 escape_css_ident 保留转义痕迹 `\9 ` 形）；prelude/body 分离（shim
    // mutation 重建 rule.cssText 拼装用）。纯函数，无 DOM 状态。
    // https://drafts.csswg.org/css-mixins-1/#function-rule
    sandbox.register_callback(
        "__zw_parse_function_rule",
        Box::new(|args: &[String]| -> String {
            // k147：canonical 域（type() 剥壳展开＋prelude 拼装＋body 折叠）移出
            // 共享 [`super::css_wire::function_rule_canon`]——wire `@function` 臂
            // 同源（cssText canonical 形 WPT at-function-cssom 键域：联合形保壳/
            // 单分量形剥壳/`*` 整段略去；getParameters/returnType 接口面恒剥壳）。
            // k146：@supports 条件轻序列化（css-conditional-4 §support-definition
            // ——WPT at-function-cssom 不钉 conditionText 形）。k167：委托
            // css-parser serialize 单源 supports_condition_canon（at-rule() 特征
            // canonical ＋ at-keyword escape 重编码同源）。
            fn supports_cond_text(c: &zero_css_parser::ast::SupportsCondition) -> String {
                zero_css_parser::serialize::supports_condition_canon(c)
            }
            // k146：body 条目树节点序列化（css-mixins-1 §conditional-rules CSSOM
            // 物化——shim `_makeFnBodyTree` 树形物化臂共用单源）。折叠面
            // decls/cssText 键不动（上方折叠只取平面 Decl，零回归）；supports
            // 臂物化，media/container skip FIXME(k146+)。
            fn fn_body_item_json(item: &zero_css_parser::ast::FunctionBodyItem) -> serde_json::Value {
                match item {
                    zero_css_parser::ast::FunctionBodyItem::Decl(d) => serde_json::json!({
                        "type": "decl",
                        "name": d.name,
                        "value": d.value,
                    }),
                    zero_css_parser::ast::FunctionBodyItem::Conditional(g) => match &g.kind {
                        zero_css_parser::ast::FunctionCondKind::Supports(c) => serde_json::json!({
                            "type": "cond",
                            "kind": "supports",
                            "condition": supports_cond_text(c),
                            "children": g
                                .children
                                .iter()
                                .map(fn_body_item_json)
                                .collect::<Vec<_>>(),
                        }),
                        // FIXME(k146+): @media/@container 组 CSSOM 物化（wire
                        // 条件组臂未建模——skip 节点 shim 端省略不物化）。
                        _ => serde_json::json!({ "type": "skip" }),
                    },
                }
            }
            let text = args.first().map(String::as_str).unwrap_or("");
            let trimmed = text.trim_end();
            let owned;
            let rule_text = if trimmed.ends_with('}') {
                trimmed
            } else {
                owned = format!("{trimmed} {{}}");
                owned.as_str()
            };
            let sheet = zero_css_parser::Parser::parse_stylesheet(rule_text);
            let Some(zero_css_parser::ast::Rule::Function(rule)) = sheet.rules.first() else {
                return String::new();
            };
            // k147：canonical 域单源（wire `@function` 臂同款）。k124：折叠面只取
            // 平面声明项（条件组不进 decls/cssText）。k146：条件组改由 bodyItems
            // 树供 shim 物化（`@supports` 臂 → CSSSupportsRule 子规则——
            // §conditional-rules CSSOM 面），折叠形保持 k124 语义零回归。
            let canon = super::css_wire::function_rule_canon(rule);
            let body = if canon.style_text.is_empty() {
                "{ }".to_string()
            } else {
                format!("{{ {} }}", canon.style_text)
            };
            serde_json::json!({
                "name": rule.name,
                "params": canon
                    .params
                    .iter()
                    .map(|(n, t, d)| serde_json::json!([n, t, d]))
                    .collect::<Vec<_>>(),
                "returns": canon.returns_canon,
                "decls": canon
                    .folded
                    .iter()
                    .map(|(n, v)| serde_json::json!([n, v]))
                    .collect::<Vec<_>>(),
                "bodyItems": rule
                    .body
                    .iter()
                    .map(fn_body_item_json)
                    .collect::<Vec<_>>(),
                "prelude": canon.prelude,
                "styleText": canon.style_text,
                "cssText": format!("{} {}", canon.prelude, body),
            })
            .to_string()
        }),
    );

    // wptfyi-css 刀 k167：@supports 条件 canonical 化单源回调（css-conditional-5
    // §supports-at-rule＋cssom-1 CSSSupportsRule；shim replaceSync 空体保留门＋
    // insertRule 写面共用——`__zw_parse_function_rule` 单实现双通道同型）。
    // prelude 交 [`parse_supports_condition`]（at-rule() 特征已入 AST）＋
    // serialize `supports_condition_canon` 单源（at-keyword escape 重编码）。
    // 非法返空串（调用方裁决语义：replaceSync 空体丢弃形恒同 / insertRule 落
    // 通用保形臂不抛——写面校验语义不变零回归）。纯函数，无 DOM 状态。
    // https://drafts.csswg.org/css-conditional-5/#supports-at-rule
    sandbox.register_callback(
        "__zw_parse_supports_rule",
        Box::new(|args: &[String]| -> String {
            let prelude = args.first().map(String::as_str).unwrap_or("");
            let Some(cond) = zero_css_parser::parse_supports_condition(prelude) else {
                return String::new();
            };
            serde_json::json!({
                "condition": zero_css_parser::serialize::supports_condition_canon(&cond),
            })
            .to_string()
        }),
    );

    // wptfyi-css 刀 k117：@mixin 规则 CSSOM 结构化面单源回调（css-mixins-1 §cssom
    // CSSMixinRule/CSSResultRule 物化＋shim insertRule 写面共用——k115
    // __zw_parse_function_rule 单实现双通道同型）。canonical cssText＋cssRules
    // 物化树从 raw body tokens 单源重建（[`mixin_css::parse_mixin_rule`]——编译
    // AST「裸声明合成 &」与显式 & 块同构歧义不进来）。非法返空串（调用方裁决
    // 语义：insertRule 抛 SyntaxError；wire 失配不发射）。纯函数，无 DOM 状态。
    // https://drafts.csswg.org/css-mixins-1/#cssom
    sandbox.register_callback(
        "__zw_parse_mixin_rule",
        Box::new(|args: &[String]| -> String {
            fn child_json(c: &super::mixin_css::MixinChild) -> serde_json::Value {
                serde_json::json!({
                    "kind": c.kind,
                    "selectorText": c.selector_text,
                    "styleText": c.style_text,
                    "cssText": c.css_text,
                    "synthetic": c.synthetic,
                    "rules": c.children.iter().map(child_json).collect::<Vec<_>>(),
                })
            }
            let text = args.first().map(String::as_str).unwrap_or("");
            let Some(parts) = super::mixin_css::parse_mixin_rule(text) else {
                return String::new();
            };
            serde_json::json!({
                "name": parts.name,
                "paramsText": parts.params_text,
                "cssText": parts.css_text,
                "rules": parts.children.iter().map(child_json).collect::<Vec<_>>(),
            })
            .to_string()
        }),
    );

    // wptfyi-css css-gaps 刀 D inline 站（cssom-1 §CSSStyleDeclaration 简写展开 +
    // 简写 serialization——shim T50/M face 双通道单源，grid `__zw_grid_normalize_decl`
    // 同型）：gap-rule/inset 简写家族写面展开——返 JSON 名单 longhand `(名, 值)`
    // 列表（canonical 文本：裸零折 0px / 单侧复制 / `/` 全形；css-wide 逐 longhand
    // 透传）；空值返 `(名, "")` remove 列表；非家族简写名 / 展开失败返空串（shim
    // 判空回落通用写路径零漂移，position-try split 臂同约定）。实现委托
    // [`dom_bindings::css_style_declaration::gap_rule_shorthand_expand_json`]
    // （与 native 绑定 setter 单实现双通道）。纯函数，无 DOM 状态。
    sandbox.register_callback(
        "__zw_style_shorthand_expand",
        Box::new(|args: &[String]| -> String {
            let prop = args.first().map(String::as_str).unwrap_or("");
            let value = args.get(1).map(String::as_str).unwrap_or("");
            // `dom_bindings` 为 v8 门控（lib.rs）；quickjs 腿回落空串（shim 判空
            // 回落通用写路径，本回调自身契约），与 grid `__zw_grid_normalize_decl`
            // 「双引擎缺席回落同口径」先例一致（R5334）。
            #[cfg(feature = "v8")]
            {
                crate::dom_bindings::css_style_declaration::gap_rule_shorthand_expand_json(prop, value)
            }
            #[cfg(not(feature = "v8"))]
            {
                let _ = (prop, value);
                String::new()
            }
        }),
    );

    // 刀 D inline 站读重组（[`gap_rule_shorthand_expand_json`] 对偶面）：从 style
    // 声明串（`n: v; ...` attribute 原文域）重组 gap-rule/inset 家族简写 specified
    // 串（`10px 20px / 10px 20px` 全形 / 全等塌缩单值 / 双轴等值模型）。缺任一
    // longhand / 不可重组 / 非家族名返空串（shim 判空回落空值语义）。委托
    // [`gap_rule_shorthand_reconstruct_from_style`]。刀 N 三期：`font` 名分派
    // [`css_style_declaration::font_shorthand_reconstruct_from_style`]（shim
    // readProp font 旁路臂同回调——防逐出裁决 + canonical 串化单点）。纯函数，
    // 无 DOM 状态。
    sandbox.register_callback(
        "__zw_style_shorthand_reconstruct",
        Box::new(|args: &[String]| -> String {
            let raw = args.first().map(String::as_str).unwrap_or("");
            let prop = args.get(1).map(String::as_str).unwrap_or("");
            // `dom_bindings` 为 v8 门控（lib.rs）；quickjs 腿回落空串（shim 判空
            // 回落空值语义），与 grid `__zw_grid_normalize_decl`「双引擎缺席回落
            // 同口径」先例一致（R5334）。
            #[cfg(feature = "v8")]
            {
                let gap =
                    crate::dom_bindings::css_style_declaration::gap_rule_shorthand_reconstruct_from_style(raw, prop);
                if !gap.is_empty() {
                    return gap;
                }
                // 刀 GRID-PLACE-EXPAND：placement 简写读重组（gap 臂对偶面，font
                // 名分派臂同型——展开落长手后简写名无本名声明，valid 页
                // `getPropertyValue('grid-area')` 断言通道）。
                let grid = crate::dom_bindings::css_style_declaration::grid_placement_reconstruct_from_style(raw, prop);
                if !grid.is_empty() {
                    return grid;
                }
                // 刀 GRID-TEMPLATE-EXPAND：grid/grid-template 简写读重组（placement
                // 臂对偶面——serialization/valid 页 `style.grid` 断言通道）。
                let gt = crate::dom_bindings::css_style_declaration::grid_template_reconstruct_from_style(raw, prop);
                if !gt.is_empty() {
                    return gt;
                }
                // 刀 GRID-LANES-REGISTER：grid-lanes 简写读重组（template 臂对偶面
                // ——serialization 页 `style.gridLanes` 断言通道）。
                let gl = crate::dom_bindings::css_style_declaration::grid_lanes_reconstruct_from_style(raw, prop);
                if !gl.is_empty() {
                    return gl;
                }
                // 刀 CSZ-SER：size 简写家族读重组（grid-lanes 臂对偶面——
                // size-shorthand-serialization 页 `getPropertyValue('size')`
                // 断言通道）。
                let sz = crate::dom_bindings::css_style_declaration::size_shorthand_reconstruct_from_style(raw, prop);
                if !sz.is_empty() {
                    return sz;
                }
                if prop.eq_ignore_ascii_case("font") {
                    return crate::dom_bindings::css_style_declaration::font_shorthand_reconstruct_from_style(raw);
                }
                // 刀 k38412：border 家族简写读重组（background 臂对偶面——
                // shorthand/valid/invalid 页 `getPropertyValue('border[-width|
                // -style|-color|-side]')` 断言通道；组件折叠 + 初值分量省略 +
                // css-wide/var 裁决 + 非法残形空值语义单源
                // [`dom_bindings::border_cssom`]）。
                let bd = crate::dom_bindings::border_cssom::border_family_reconstruct_from_style(raw, prop);
                if !bd.is_empty() {
                    return bd;
                }
                String::new()
            }
            #[cfg(not(feature = "v8"))]
            {
                let _ = (raw, prop);
                String::new()
            }
        }),
    );

    // 刀k38444（css-flexbox-1 §7.2 `<'flex-basis'> = content | <'width'>`）：
    // flex-basis 写面文法门＋canonical——shim setProperty/IDL 双通道单源（grid
    // `__zw_grid_normalize_decl` 臂同型）。'null' 哨兵=拒（赋值忽略保留原值，
    // T47 DF-3 同语义）；CSS-wide 小写 / var() 保形 / 裸零 '0px' canonical /
    // 其余保形 echo 在 [`dom_bindings::css_style_declaration::flex_basis_normalize_decl`]
    // 收口（k38443 shim 裸零归一臂语义收编单源）。回调返空串 = 引擎腿缺席
    //（shim 判空回落原文零漂移）。纯函数，无 DOM 状态。
    // https://drafts.csswg.org/css-flexbox-1/#flex-basis-property
    sandbox.register_callback(
        "__zw_flex_basis_normalize_decl",
        Box::new(|args: &[String]| -> String {
            let value = args.first().map(String::as_str).unwrap_or("");
            #[cfg(feature = "v8")]
            {
                crate::dom_bindings::css_style_declaration::flex_basis_normalize_decl(value)
            }
            #[cfg(not(feature = "v8"))]
            {
                let _ = value;
                String::new()
            }
        }),
    );

    // S194（html-semantics M2）：`input type=email` 值清洗的域部 IDN 转换臂
    //（HTML §4.10.5.5 E-mail state；WPT forms/the-input-element/email-value-idn.html
    // 钉态）。入参为 email 值最后一个 '@' 之后的域部原串；合成 http:// 前缀
    // 经 url crate 整体解析复用同源 IDNA（[`super::url_idna`] 同依赖面）取
    // host——非 ASCII 域转 punycode、大写折叠。解析结果形状校验（无端口/
    // 路径/查询/片段）——'b:8080'/'b/c' 类非法域串视为转换失败返空串
    //（shim 判空原样保留：spec 清洗算法不淘汰非法值，仅规范化可转换域）。
    // 成功返 ASCII 域串，失败/空返空串。纯函数，无 DOM 状态。
    sandbox.register_callback(
        "__zw_domain_to_ascii",
        Box::new(|args: &[String]| -> String {
            let raw = args.first().map(String::as_str).unwrap_or("");
            let parsed = if raw.is_empty() {
                None
            } else {
                url::Url::parse(&format!("http://{raw}")).ok()
            };
            match parsed {
                Some(u) if u.port().is_none() && u.path() == "/" && u.query().is_none() && u.fragment().is_none() => {
                    u.host_str().unwrap_or("").to_string()
                }
                _ => String::new(),
            }
        }),
    );

    // wptfyi-css DC-2 grid 批次（G1 shim 面）：grid 家族声明值 canonical 化整值
    // 委托（shim `_zwNormalizeDeclValue` grid 臂消费——非法整值返 "null"（拒，
    // T47 DF-3 同语义），合法返 canonical 串；CSS 全局关键字放行 echo 小写）。
    // 实现复用 [`crate::dom_bindings::grid_cssom::canonicalize_grid_decl`]（与
    // native 绑定 setter 同源——单实现双通道）。camelCase 名先折叠 kebab（IDL
    // 写形 `style.gridArea` 经 Proxy set trap 传原名）。纯函数，无 DOM 状态。
    sandbox.register_callback(
        "__zw_grid_normalize_decl",
        Box::new(|args: &[String]| -> String {
            let prop = args.first().map(String::as_str).unwrap_or("");
            let value = args.get(1).map(String::as_str).unwrap_or("");
            // `dom_bindings` 为 v8 门控（lib.rs）；quickjs 腿回落 "null"（拒写），
            // 与 compat_mode 桥「双引擎缺席回落同口径」先例一致（R5334）。
            #[cfg(feature = "v8")]
            {
                match crate::dom_bindings::grid_cssom::canonicalize_grid_decl(&camel_to_kebab_name(prop), value) {
                    Some(v) => v,
                    None => "null".to_string(),
                }
            }
            #[cfg(not(feature = "v8"))]
            {
                let _ = (prop, value);
                "null".to_string()
            }
        }),
    );

    // wptfyi-css 刀 APC（css-ui-4 §appearance-switching + CSSOM-1 §setproperty）：
    // appearance 族声明门（shim `_zwNormalizeDeclValue` appearance 臂消费）。值域
    // [`zero_css_parser::values::parse_extended_visual::parse_appearance`] 单源
    //（14 值 = none | auto | <compat-auto> 9 | <compat-special> 2）；厂商前缀形
    //（非 canonical/-webkit- 别名）非 supported 属性 → "null" 拒（setProperty 不
    // 落库）；CSS-wide keyword 放行 echo 小写（Cascading 4 §7.1-7.4）；合法保形
    // echo（reject-only）。camelCase 名先折叠 kebab（IDL 写形经 Proxy set trap
    // 传原名）。纯函数，无 DOM 状态。
    sandbox.register_callback(
        "__zw_appearance_normalize_decl",
        Box::new(|args: &[String]| -> String {
            let prop = args.first().map(String::as_str).unwrap_or("");
            let value = args.get(1).map(String::as_str).unwrap_or("");
            #[cfg(feature = "v8")]
            {
                let kebab = camel_to_kebab_name(prop);
                if kebab != "appearance" && kebab != "-webkit-appearance" {
                    return "null".to_string();
                }
                let core = value.trim();
                if matches!(
                    core.to_ascii_lowercase().as_str(),
                    "inherit" | "initial" | "unset" | "revert" | "revert-layer"
                ) {
                    return core.to_ascii_lowercase();
                }
                // APC-2 cssom-write-gate（appearance-cssom-001 oracle 快照）：CSSOM
                // setProperty 写门拒收页判 invalid 三值——parse_appearance/渲染管线
                // 保留（css-ui-4 compat-special 关键字，paint/text.rs 按钮绘制消费，
                // 语料全集仅 appearance-cssom-001 消费此三值），仅 CSSOM 写通道
                // 与页口径一致（Invalid 环 specified ''+computed initial 天然成立）。
                if matches!(
                    core.to_ascii_lowercase().as_str(),
                    "push-button" | "slider-horizontal" | "square-button"
                ) {
                    return "null".to_string();
                }
                match zero_css_parser::values::parse_extended_visual::parse_appearance(core) {
                    Some(_) => core.to_string(),
                    None => "null".to_string(),
                }
            }
            #[cfg(not(feature = "v8"))]
            {
                let _ = (prop, value);
                "null".to_string()
            }
        }),
    );

    // wptfyi-css 刀 k238（css-display-3 §display-property/§serialization +
    // CSSOM-1 §setproperty）：display 声明写门（shim `_zwNormalizeDeclValue`
    // display 臂消费）。文法＋canonical 序列化单源
    // [`zero_css_parser::values::parse_display_canonical`]：组合文法槽位校验
    //（outside || inside || list-item 互斥、box/internal/legacy 独占类单词整值）
    // ＋canonical 等价短形折叠（`block flow`→`block`、`inline flex`→`inline-flex`、
    // `block flow-root list-item`→`flow-root list-item`）；非法组合返 "null" 拒
    //（赋值忽略保留原值，T47 DF-3 同语义——此前整值原文回显：invalid 组合
    // 55 形全受理）。尾部 !important 由 shim 臂剥离后传入（appearance 臂同款
    // 协议）；CSS-wide keyword 放行 echo 小写（Cascading 4 §7.1-7.4）；var() 保形
    // 放行（替换后声明路径再校验）。纯函数，无 DOM 状态。
    // https://drafts.csswg.org/css-display-3/
    sandbox.register_callback(
        "__zw_display_normalize_decl",
        Box::new(|args: &[String]| -> String {
            let value = args.first().map(String::as_str).unwrap_or("");
            let core = value.trim();
            let lower = core.to_ascii_lowercase();
            if matches!(
                lower.as_str(),
                "inherit" | "initial" | "unset" | "revert" | "revert-layer"
            ) {
                return lower;
            }
            if core.contains("var(") {
                return core.to_string();
            }
            // !important 尾巴已由 shim 臂剥离后传入（appearance 臂同款协议）
            match zero_css_parser::values::parse_display_canonical(core) {
                Some((s, _)) => s,
                None => "null".to_string(),
            }
        }),
    );

    // wptfyi-css 刀 SIZING-GRAMMAR（css-sizing-3 §5.1 min-width/§5.2 max-width
    // ＋CSSOM-1 §setproperty）：min-*/max-* 尺寸四属性声明写门（shim
    // `_zwNormalizeDeclValue` sizing 臂消费）。值域裁决单点
    // [`sizing_decl_normalize`]——非法返 "null" 拒（setProperty 不落库，T47
    // DF-3 同语义）；合法返 canonical 串（`0`→`0px` CSSOM-1 serialize 唯一
    // 重写点；CSS-wide echo 小写；其余保形）。JS 臂按 kebab 属性名精确匹配，
    // 宿主无 camelCase 面（grid 臂防御折叠先例不适用）。纯函数，无 DOM 状态。
    sandbox.register_callback(
        "__zw_sizing_normalize_decl",
        Box::new(|args: &[String]| -> String {
            let prop = args.first().map(String::as_str).unwrap_or("");
            let value = args.get(1).map(String::as_str).unwrap_or("");
            match sizing_decl_normalize(prop, value) {
                Some(v) => v,
                None => "null".to_string(),
            }
        }),
    );

    // wptfyi-css 刀 k38365（css-text-4 §white-space-property + CSSOM-1
    // §setproperty）：white-space 组件文法四属性声明写门＋canonical 序列化
    //（shim `_zwNormalizeDeclValue` white-space 臂消费）。文法/串化单源
    // [`zero_style_system::property::parse_white_space_shorthand`]/三长手
    // parse·serialize（与写面 validate/apply 臂、gCS computed、shim 展开·
    // 重组同点）——简写 canonical 形折叠 legacy 像/默认分量省略/trim 文法序
    //（`nowrap preserve` → `pre`、`discard-after discard-before` →
    // `discard-before discard-after`）；非法返 "null" 拒（setProperty 不落库
    //，T47 DF-3 同语义——white-space-invalid/collapse-invalid/trim-invalid
    // 页判官形）；CSS-wide echo 小写（Cascading 4 §7.1-7.4）；var()/env()
    // 保形放行（display 臂同口径，替换后声明路径再校验）。camelCase 名先
    // 折叠 kebab（IDL 写形）。纯函数，无 DOM 状态。
    // https://drafts.csswg.org/css-text-4/#propdef-white-space
    sandbox.register_callback(
        "__zw_ws_normalize_decl",
        Box::new(|args: &[String]| -> String {
            let prop = args.first().map(String::as_str).unwrap_or("");
            let value = args.get(1).map(String::as_str).unwrap_or("");
            #[cfg(feature = "v8")]
            {
                match ws_decl_normalize(prop, value) {
                    Some(v) => v,
                    None => "null".to_string(),
                }
            }
            #[cfg(not(feature = "v8"))]
            {
                let _ = (prop, value);
                "null".to_string()
            }
        }),
    );

    // wptfyi-css 刀 k38368（css-text-4 §8 text-autospace 族写门，shim
    // `_zwNormalizeDeclValue` tas 臂消费）：两属性声明值整值委托宿主
    // [`tas_decl_normalize`] 单点——非法返 "null" 拒（setProperty 不落库）；
    // 合法返 canonical 串（autospace 组件重排＋size calc 壳折值）。
    // https://drafts.csswg.org/css-text-4/#propdef-text-autospace
    sandbox.register_callback(
        "__zw_tas_normalize_decl",
        Box::new(|args: &[String]| -> String {
            let prop = args.first().map(String::as_str).unwrap_or("");
            let value = args.get(1).map(String::as_str).unwrap_or("");
            #[cfg(feature = "v8")]
            {
                match tas_decl_normalize(prop, value) {
                    Some(v) => v,
                    None => "null".to_string(),
                }
            }
            #[cfg(not(feature = "v8"))]
            {
                let _ = (prop, value);
                "null".to_string()
            }
        }),
    );

    // wptfyi-css 刀 k38370（css-text-4 §9.3/§9.4 text-spacing 族写门，shim
    // `_zwNormalizeDeclValue` ts 臂消费）：两属性声明值整值委托宿主
    // [`ts_decl_normalize`] 单点——非法返 "null" 拒（setProperty 不落库）；
    // 合法返 canonical 串（trim 先序＋normal 分量省略＋none 别名折叠）。
    // https://drafts.csswg.org/css-text-4/#text-spacing-property
    sandbox.register_callback(
        "__zw_ts_normalize_decl",
        Box::new(|args: &[String]| -> String {
            let prop = args.first().map(String::as_str).unwrap_or("");
            let value = args.get(1).map(String::as_str).unwrap_or("");
            #[cfg(feature = "v8")]
            {
                match ts_decl_normalize(prop, value) {
                    Some(v) => v,
                    None => "null".to_string(),
                }
            }
            #[cfg(not(feature = "v8"))]
            {
                let _ = (prop, value);
                "null".to_string()
            }
        }),
    );

    // wptfyi-css 刀 k38371（css-text-4 §text-wrap-property/§text-wrap-style 简写
    // 族写门，shim `_zwNormalizeDeclValue` tw 臂消费）：两属性声明值整值委托宿主
    // [`tw_decl_normalize`] 单点——非法返 "null" 拒（setProperty 不落库）；
    // 合法返 canonical 串（mode 前 style 后＋双初值分量省略＋全初值折叠 `wrap`）。
    // https://drafts.csswg.org/css-text-4/#text-wrap-property
    sandbox.register_callback(
        "__zw_tw_normalize_decl",
        Box::new(|args: &[String]| -> String {
            let prop = args.first().map(String::as_str).unwrap_or("");
            let value = args.get(1).map(String::as_str).unwrap_or("");
            #[cfg(feature = "v8")]
            {
                match tw_decl_normalize(prop, value) {
                    Some(v) => v,
                    None => "null".to_string(),
                }
            }
            #[cfg(not(feature = "v8"))]
            {
                let _ = (prop, value);
                "null".to_string()
            }
        }),
    );

    // wptfyi-css 刀 k38372（css-text 家族 15 属性写门，shim
    // `_zwNormalizeDeclValue` kd 臂消费）：word-break/line-break/text-justify/
    // text-align/-all/-last/hyphens/overflow-wrap/word-wrap/word-space-transform/
    // hyphenate-character/hyphenate-limit-chars/letter-spacing/word-spacing/
    // text-transform 声明值整值委托宿主 [`kd_decl_normalize`] 单点——非法返
    // "null" 拒（setProperty 不落库）；合法返 canonical 串（text-transform
    // 重排/limit-chars 尾槽折叠/letter·word-spacing 0→0px＋calc 重排）。
    // https://drafts.csswg.org/css-text-4/
    sandbox.register_callback(
        "__zw_kd_normalize_decl",
        Box::new(|args: &[String]| -> String {
            let prop = args.first().map(String::as_str).unwrap_or("");
            let value = args.get(1).map(String::as_str).unwrap_or("");
            #[cfg(feature = "v8")]
            {
                match kd_decl_normalize(prop, value) {
                    Some(v) => v,
                    None => "null".to_string(),
                }
            }
            #[cfg(not(feature = "v8"))]
            {
                let _ = (prop, value);
                "null".to_string()
            }
        }),
    );

    // wptfyi-css 刀 KC-3（css-sizing-4 §8 contain-intrinsic-size 族写门，shim
    // `_zwNormalizeDeclValue` cis 臂消费）：五属性声明值整值委托宿主
    // [`cis_decl_normalize`] 单点——非法返 "null" 拒（setProperty 不落库）；
    // 合法 reject-only echo（canonical 折叠挂 KC-4）；CSS-wide echo 小写；
    // var()/math 透传。非 v8 腿回落 "null"（拒写，sizing R5334 同口径）。
    sandbox.register_callback(
        "__zw_cis_normalize_decl",
        Box::new(|args: &[String]| -> String {
            let prop = args.first().map(String::as_str).unwrap_or("");
            let value = args.get(1).map(String::as_str).unwrap_or("");
            #[cfg(feature = "v8")]
            {
                match cis_decl_normalize(prop, value) {
                    Some(v) => v,
                    None => "null".to_string(),
                }
            }
            #[cfg(not(feature = "v8"))]
            {
                let _ = (prop, value);
                "null".to_string()
            }
        }),
    );

    // wptfyi-css DC-2 组 F 批（css-anchor-position-1）：`position-area` 声明值
    // canonical 化整值委托（shim `_zwNormalizeDeclValue` 臂消费——非法整值返 "null"
    // 拒写，合法返 canonical 串；CSS-wide 归小写、var() 原文保形）。实现复用
    // [`crate::dom_bindings::position_area::canonicalize_decl`]（与 native 绑定
    // setter 同源——单实现双通道）。纯函数，无 DOM 状态。
    sandbox.register_callback(
        "__zw_position_area_normalize_decl",
        Box::new(|args: &[String]| -> String {
            let value = args.first().map(String::as_str).unwrap_or("");
            #[cfg(feature = "v8")]
            {
                match crate::dom_bindings::position_area::canonicalize_decl(value) {
                    Some(v) => v,
                    None => "null".to_string(),
                }
            }
            #[cfg(not(feature = "v8"))]
            {
                let _ = value;
                "null".to_string()
            }
        }),
    );

    // wptfyi-css 刀 k168（css-contain-3 §container-shorthand + CSSOM-1
    // §setproperty）：container 简写声明门（shim `_zwNormalizeDeclValue`
    // container 臂消费）——文法校验＋canonical 序列化整值委托（grid/
    // position_area G1 单实现双通道同型）。单源
    // [`zero_style_system::container_shorthand_canonical`]（parse_container_name/
    // parse_container_type_computed 双 oracle 复用，与样式表 expand 简写展开
    // 同判据）；非法整值返 'null' 拒（赋值忽略保留原值，T47 DF-3 同语义）；
    // CSS-wide keyword echo 小写在 Rust 侧收口。回调未注册（兜底链）不校验
    // 零漂移。纯函数，无 DOM 状态。
    sandbox.register_callback(
        "__zw_container_normalize_decl",
        Box::new(|args: &[String]| -> String {
            let value = args.first().map(String::as_str).unwrap_or("");
            #[cfg(feature = "v8")]
            {
                match zero_style_system::container_shorthand_canonical(value) {
                    Some(v) => v,
                    None => "null".to_string(),
                }
            }
            #[cfg(not(feature = "v8"))]
            {
                let _ = value;
                "null".to_string()
            }
        }),
    );

    // 组 F 批：`position-area` computed 值折叠委托（shim part01 gCS plain 臂消费——
    // declared canonical 串 → computed 串：逻辑 long→short、span-all 轴消解、center
    // 槽位归位；输入非法 echo 防御）。实现
    // [`crate::dom_bindings::position_area::computed_value`]。
    sandbox.register_callback(
        "__zw_position_area_computed",
        Box::new(|args: &[String]| -> String {
            let decl = args.first().map(String::as_str).unwrap_or("");
            #[cfg(feature = "v8")]
            {
                crate::dom_bindings::position_area::computed_value(decl)
            }
            #[cfg(not(feature = "v8"))]
            {
                let _ = decl;
                "none".to_string()
            }
        }),
    );

    // wptfyi-css DC-2 组 F 批（css-anchor-position-1）：anchor 族七属性声明值
    // canonical 化整值委托（shim `_zwNormalizeDeclValue` 臂消费——非法整值返
    // "null" 拒写，合法返 canonical 串；CSS-wide 归小写、var()/ident() 原文保形；
    // position-try 简写返 canonical 简写串）。实现复用
    // [`crate::dom_bindings::anchor_props::canonicalize_decl`]（与 `CSS.supports`
    // decl_supported 臂同源——单实现双通道）。纯函数，无 DOM 状态。
    sandbox.register_callback(
        "__zw_anchor_normalize_decl",
        Box::new(|args: &[String]| -> String {
            let prop = args.first().map(String::as_str).unwrap_or("");
            let value = args.get(1).map(String::as_str).unwrap_or("");
            #[cfg(feature = "v8")]
            {
                match crate::dom_bindings::anchor_props::canonicalize_decl(prop, value) {
                    Some(v) => v,
                    None => "null".to_string(),
                }
            }
            #[cfg(not(feature = "v8"))]
            {
                let _ = (prop, value);
                "null".to_string()
            }
        }),
    );

    // g41（css-images-4 §serializing-gradients）：background-image 渐变声明值
    // canonical 串化整值委托（shim `_zwNormalizeDeclValue` 臂消费，grid_cssom
    // G1 单实现双通道同型）。实现
    // [`zero_css_parser::values::canonicalize_background_image_specified`]——
    // 非渐变面（none/url/image-set/filter/light-dark/多层混合）Rust 侧原文
    // passthrough。g43 补拒写语义：渐变前缀但文法 invalid（
    // [`zero_css_parser::values::background_image_decl_invalid`]）返 "null"
    // 哨兵，shim 臂丢弃赋值（grid/anchor 同款约定）——invalid 不再回显原文。
    // 纯函数，无 DOM 状态。
    sandbox.register_callback(
        "__zw_gradient_normalize_decl",
        Box::new(|args: &[String]| -> String {
            let prop = args.first().map(String::as_str).unwrap_or("");
            let value = args.get(1).map(String::as_str).unwrap_or("");
            #[cfg(feature = "v8")]
            {
                // g45：cursor 文法无 <image>（css-ui-4 #cursor：
                // `[ <url> [ <x> <y> ]? , ]* [ auto | … ]`），值含 image-set
                // 恒拒收（shim 门同款子串判定后传 prop，混列形同拒）。
                if prop == "cursor" {
                    return if value.to_ascii_lowercase().contains("image-set(") {
                        "null".to_string()
                    } else {
                        value.to_string()
                    };
                }
                // g47：object-position 文法 = <position> 全谱（css-backgrounds-3
                // #object-position / css-values-4 #position），写值语法失败拒收
                //（shim 写面此前零校验，object-position-invalid 组 13 案全接受），
                // 合法值 canonical 序列化（水平先行、缺省轴补 center；sound 数组
                // 语料钉 `bottom right`→`right bottom`、`10%`→`10% center`）。
                // var() 声明期不校验（替换后语义）；CSS-wide 关键字放行（与
                // background-image 臂同型透传）。
                if prop == "object-position" {
                    let lower = value.trim().to_ascii_lowercase();
                    if lower.contains("var(")
                        || matches!(
                            lower.as_str(),
                            "inherit" | "initial" | "unset" | "revert" | "revert-layer"
                        )
                    {
                        return value.to_string();
                    }
                    return match zero_css_parser::values::canonicalize_position_decl(value) {
                        Some(s) => s,
                        None => "null".to_string(),
                    };
                }
                if zero_css_parser::values::background_image_decl_invalid(value) {
                    return "null".to_string();
                }
                zero_css_parser::values::canonicalize_background_image_specified(value)
                    .unwrap_or_else(|| value.to_string())
            }
            #[cfg(not(feature = "v8"))]
            {
                let _ = prop;
                value.to_string()
            }
        }),
    );

    // 组 F 批：anchor 族 computed 值委托（shim part01 gCS plain 臂消费——declared
    // canonical 串恒等 echo，空声明返属性初始值：position-anchor normal /
    // position-visibility anchors-visible / position-try-order normal /
    // position-try-fallbacks·anchor-name·anchor-scope none）。实现
    // [`crate::dom_bindings::anchor_props::computed_value`]。
    sandbox.register_callback(
        "__zw_anchor_computed",
        Box::new(|args: &[String]| -> String {
            let prop = args.first().map(String::as_str).unwrap_or("");
            let decl = args.get(1).map(String::as_str).unwrap_or("");
            #[cfg(feature = "v8")]
            {
                crate::dom_bindings::anchor_props::computed_value(prop, decl)
            }
            #[cfg(not(feature = "v8"))]
            {
                let _ = (prop, decl);
                String::new()
            }
        }),
    );

    // 组 F 批：`position-try` 简写拆分委托（shim part03 element style setProp 臂
    // 消费——canonical 简写串 → (order, fallbacks) 长手对，U+001F 分隔单串返回；
    // 非法返 "null"）。实现 [`crate::dom_bindings::anchor_props::split_position_try`]。
    sandbox.register_callback(
        "__zw_anchor_try_split",
        Box::new(|args: &[String]| -> String {
            let value = args.first().map(String::as_str).unwrap_or("");
            #[cfg(feature = "v8")]
            {
                match crate::dom_bindings::anchor_props::split_position_try(value) {
                    Some((o, f)) => format!("{o}\u{1f}{f}"),
                    None => "null".to_string(),
                }
            }
            #[cfg(not(feature = "v8"))]
            {
                let _ = value;
                "null".to_string()
            }
        }),
    );

    // 组 F 批：anchor()/anchor-size() 函数值校验委托（shim `_zwNormalizeDeclValue`
    // 通用属性臂消费——值含 anchor 调用时属性域 + 参数文法拒面判定，返 "true"/
    // "false"；合法/无调用值保形放行不重写）。实现
    // [`crate::dom_bindings::anchor_props::anchor_funcs_valid`]。
    sandbox.register_callback(
        "__zw_anchor_func_check",
        Box::new(|args: &[String]| -> String {
            let prop = args.first().map(String::as_str).unwrap_or("");
            let value = args.get(1).map(String::as_str).unwrap_or("");
            #[cfg(feature = "v8")]
            {
                if crate::dom_bindings::anchor_props::anchor_funcs_valid(prop, value) {
                    "true".to_string()
                } else {
                    "false".to_string()
                }
            }
            #[cfg(not(feature = "v8"))]
            {
                let _ = (prop, value);
                "true".to_string()
            }
        }),
    );

    // wptfyi-css DC-2 grid 批次（G1 shim 面）：CSSStyleDeclaration supported
    // property names 支持面清单查询（shim `_zwMStyleProxy` has trap 消费——
    // `'prop in style'` 对 Proxy 名此前恒 false，grid-layout-properties 等语料
    // 127 子测试在门）。清单 [`crate::dom_bindings::grid_cssom::SUPPORTED_STYLE_
    // PROPS`]（grid 家族 + 核心簇）；camelCase 名折叠 kebab 后比对；custom
    // `--*` 由 shim 侧直接放行不进本回调。返 "true"/"false"。
    sandbox.register_callback(
        "__zw_style_supported_prop",
        Box::new(|args: &[String]| -> String {
            let name = args.first().map(String::as_str).unwrap_or("");
            // `dom_bindings` 为 v8 门控（lib.rs）；quickjs 腿回落 "false"（has 不命中），
            // 同 normalize 回调回落口径。
            #[cfg(feature = "v8")]
            {
                // k162：并集引擎全量支持面 [`zero_style_system::PropertyRegistry::
                // known_properties`]（registry 单源——与 `CSS.supports(prop,
                // css-wide keyword)` 置顶臂 [`decl_supported`] 同清单），收口两
                // 通道支持性一致性：CSS-supports-CSSStyleDeclaration 语料全谱
                // `assert_equals(CSS.supports(p, "inherit"), p in style)` 依赖
                // 两侧同源，此前本回调仅窄清单（grid 家族+核心簇，DC-2 grid
                // 批次），`in` 对清单外引擎支持属性恒 false → supports true ≠
                // in false 全谱挂。camelCase→kebab 折叠后双清单并集比对（窄
                // 清单补充面保持——known_properties 表外项）。vendor 前缀属性
                // 双清单皆不含 → in false = supports false 恒等（页
                // `_webkit_cased` assert_false 键语义保持）。
                // <https://www.w3.org/TR/cssom-1/#cssstyledeclaration-supported-property-names>
                let kebab = camel_to_kebab_name(name);
                if crate::dom_bindings::grid_cssom::SUPPORTED_STYLE_PROPS.contains(&kebab.as_str())
                    || zero_style_system::PropertyRegistry::known_properties().contains(&kebab.as_str())
                {
                    "true".to_string()
                } else {
                    "false".to_string()
                }
            }
            #[cfg(not(feature = "v8"))]
            {
                let _ = (name,);
                "false".to_string()
            }
        }),
    );

    // M3-S1a（compositor-animation-continuity RFC §2.1/§3）：真线程 worker 宿主命令
    // 通道 `__zw_worker_host_op(op, ...args)`。ZW_THREADED_WORKERS flag **注册期**读取
    //（R3858：本函数每次 execute 重入，测试可 set_var 后重注册；进程内 flag 翻转随
    // 下次注册生效），flag 关不注册 → shim `typeof` 守卫回落 same-realm worker
    //（零行为，workers-compat 钉住）。桥本体按**调用期**动态解析（worker_bridge 槽，
    // renderer worker_host 装填）：注册早于 runtime 构造器 `worker_host::install`
    //（js_worker 线程启动即注册，快照 Arc 会把装填前空槽固化成恒不可用——生产
    // runtime 全路径 S1a 从未生效的时序缺陷），构造期闭包捕获 Arc → 每次调用读槽，
    // 槽空回 `err:host-unavailable` → shim 侧仍回落 same-realm。
    if zero_runtime_config::enabled_when_true("ZW_THREADED_WORKERS") {
        sandbox.register_callback(
            "__zw_worker_host_op",
            Box::new(|args: &[String]| -> String {
                match crate::worker_bridge::worker_host_op() {
                    Some(op) => op(args),
                    None => "err:host-unavailable".into(),
                }
            }),
        );
        // SAB 跨 isolate 导出（test262 `$262.agent` 面）：主 isolate 侧 token id 发放
        // ——宿主回调实参只传字符串（Plain/Scoped 形态一致），SAB 对象由 JS 侧暂存
        // `globalThis.__zwSabExports[key]` 后传 key，此处经调用窗 scope 读回并提取
        // backing store 落 script-sandbox 进程级 registry（worker 派发侧按 id 物化）。
        // JS 克隆分支 `typeof __zw_sab_export === 'function'` 守卫与本注册同 flag 门
        // ——flag 关时维持 SAB clone DataCloneError（structured-clone battery 钉面）。
        #[cfg(feature = "v8")]
        let _ = sandbox.register_scoped_callback(
            "__zw_sab_export",
            Box::new(|scope, args| -> String {
                zero_script_sandbox::sab_export_by_key(scope, args.first().map(String::as_str).unwrap_or(""))
                    .to_string()
            }),
        );
    }

    // R5254（html-semantics M2 切片 50，2026-10-24）：主文档初始 HTML 的 details
    // parser-open toggle 补偿两段式。spec attribute change steps 随 parser 逐元素
    // 运行——解析器添加 `open` 也排 toggle task；innerHTML/createElement-HTML/包装
    // 世界解析面已在各自解析点调 `__zwDetailsScan4100(…, true)`，唯主文档初始属性
    // 由 host 解析直建、不经任何 JS 写路径。注册期（页面脚本前）标记初始 open 身份
    // 集 + DOMContentLoaded（解析完成点，页面脚本必已跑完）只对「初始 open 且当前
    // 仍 open」补派——单段直扫的两难见 part03 函数注记。
    let _ = sandbox.execute(
        "try { if (typeof __zwDetailsInitOpenMark5254 === 'function') __zwDetailsInitOpenMark5254(); if (typeof document !== 'undefined' && document && typeof document.addEventListener === 'function') document.addEventListener('DOMContentLoaded', function () { try { if (typeof __zwDetailsInitOpenFire5254 === 'function') __zwDetailsInitOpenFire5254(); } catch (_eR5254d) {} }, true); } catch (_eR5254) {}",
    );
}

/// `__zw_get_compat_mode` 桥闭包按脚本引擎 feature 组合取求值源（R5334：quickjs 腿
/// `--no-default-features --features quickjs` 编译面——`dom_bindings` 为 v8 门控，
/// quickjs 构建经 [`crate::quickjs_dom_bindings::document_compat_mode_string`] 同语义
/// twin 求值；双引擎缺席回落常量 "CSS1Compat"，与 DOM 源缺席回落同口径）。
fn compat_mode_callback() -> Box<dyn Fn(&[String]) -> String + Send + Sync> {
    #[cfg(feature = "v8")]
    {
        Box::new(|_args: &[String]| crate::dom_bindings::document_compat_mode_string())
    }
    #[cfg(all(feature = "quickjs", not(feature = "v8")))]
    {
        Box::new(|_args: &[String]| crate::quickjs_dom_bindings::document_compat_mode_string())
    }
    #[cfg(not(any(feature = "v8", feature = "quickjs")))]
    {
        Box::new(|_args: &[String]| String::from("CSS1Compat"))
    }
}

thread_local! {
    /// js-dom M4 R138：performance.now() 与 native Event.timeStamp 的**共享 time origin**
    ///（spec DOM：Event timeStamp 与 performance.now() 同 time origin——WPT
    /// Event-timestamp-high-resolution 断言 `ev.timeStamp >= performance.now()` 取自
    /// 创建前）。`shared_perf_origin()` 懒初始化（进程级近似：两消费者 whichever first）。
    static SHARED_PERF_ORIGIN: std::cell::OnceCell<std::time::Instant> = const { std::cell::OnceCell::new() };
    /// js-dom M3 R100：已应用 mutation 的线程本地历史（read 回调跨注册回落源）。
    ///
    /// 旧架构下 `run_page_scripts` 注册的回调闭包持有**未清空**的 mutations Vec，后续
    /// `execute_script`（无重注册）的读回调仍能从中查到历史 CreateElement/TextNode/
    /// SetTextOnHandle 记录；`execute_script_with_dom` 引入按次重注册后，新回调绑空
    /// Vec，旧 handle 的读（lit 插值文本 `data`、tagName 等）全空。webview 在每次
    /// apply 前把该批 `recorded` append 进本历史，读回调在当前批 miss 时查询此处
    /// ——语义等价 HEAD 的「未清空 Vec」，且显式、可换代清理（load_html 清）。
    static MUTATION_HISTORY: std::cell::RefCell<std::mem::ManuallyDrop<Vec<DomMutation>>> =
        const { std::cell::RefCell::new(std::mem::ManuallyDrop::new(Vec::new())) };
    /// JS 查询回调的 (html, Document) 解析缓存。
    ///
    /// JS 交互时每次 DOM 查询（__zw_query_match/__zw_get_attr 等）都 parse_html(dom_html
    /// 快照) 全文档重解析（medium 页面 ~1ms/次，动画/交互页面每帧多次）。缓存键 = html
    /// 文本——mutation 应用 / load_html 后快照文本变化 → 自动失效，无需外部失效点。
    /// Document 含 Cell（非 Send，见错误 `std::cell::Cell<usize> cannot be shared`——
    /// 事件监听器/observer 存储）→ 只能 thread_local（JS 执行线程内复用，跨线程各自
    /// 缓存；回调闭包 'static 可直接访问静态）。
    static QUERY_DOC_CACHE: std::cell::RefCell<TlsMemo<(Arc<String>, zero_dom::Document)>> =
        const { std::cell::RefCell::new(std::mem::ManuallyDrop::new(None)) };
    /// R-baidu2 查询重解析风暴预算（见 [`query_reparse_guard`]）。
    static QUERY_REPARSE: std::cell::RefCell<Option<QueryReparseGuard>> = const { std::cell::RefCell::new(None) };
    /// js-dom M1 L2（R102）：查询回调的 **live Document** 源——pipeline
    /// `cached_doc` 共享句柄（webview 每次 execute/apply 前发布最新；load_html 换代
    /// 发布 None）。发布后无 pending structural mutation 的查询**直接读 live doc**
    ///（只读 borrow），消 `parse_html(dom_html)` 全文档 re-parse——L2「polyfill 桥读
    /// live Document」的查询层落点。镜像 dom_bindings gc.rs 的 DOM_SOURCE 模式。
    static LIVE_QUERY_DOC: std::cell::RefCell<TlsMemo<Rc<RefCell<zero_dom::Document>>>> =
        const { std::cell::RefCell::new(std::mem::ManuallyDrop::new(None)) };
    /// js-dom M3 R100：跨 `register_dom_callbacks` 持久的 handle 计数器（见注册处
    /// 文档——防跨注册 `__n{n}` 名碰撞）。`Arc` 承载（AtomicU64 非 Clone，闭包捕获
    /// 需 'static + 每注册共享同一实例）。
    static HANDLE_COUNTER: Arc<AtomicU64> = Arc::new(AtomicU64::new(0));
    /// js-dom M3 R100：**正置** handle→selector 持久表（webview `selector_handle_map`
    /// 的正置镜像——`__zw_handle_for_selector` 注册的倒置表方向相反，host 侧回调
    /// （如 `__zw_get_tag_handle` 的跨 execute 回落）需要正置查询）。生产方
    /// [`publish_forward_handle_map`]（webview 每次 mutation 应用 merge 后发布）。
    /// `RefCell<Option<..>>` 承载（thread_local 值语义不可变，需换柄发布）。
    static FORWARD_HANDLE_MAP: std::cell::RefCell<TlsMemo<Arc<Mutex<HashMap<String, String>>>>> =
        const { std::cell::RefCell::new(std::mem::ManuallyDrop::new(None)) };
}

/// 刀k233（wptfyi-html）：收养句柄分配（`adopt_register_sel` 消费）——同源
/// HANDLE_COUNTER 保证 `__n{n}` 名与 runtime create 句柄全页唯一（两域共用
/// ephemeral/persistent handle 键空间，跨源计数会碰撞错绑）。
pub(crate) fn next_bridge_handle() -> String {
    let n = HANDLE_COUNTER.with(|h| h.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    format!("__n{n}")
}

/// js-dom M4 R138：performance.now() 回调与 native Event.timeStamp 的共享 time origin
///（懒初始化，两消费者 whichever first 锁定）。spec DOM 要求 Event timeStamp 与
/// performance.now() **同 time origin**（WPT Event-timestamp-high-resolution 断言
/// `ev.timeStamp >= performance.now()` 取自创建前——独立 origin 时 native timeStamp
/// 从更晚起点算，数值恒小于 performance.now() 而断言失败）。
pub fn shared_perf_origin() -> std::time::Instant {
    SHARED_PERF_ORIGIN.with(|slot| *slot.get_or_init(std::time::Instant::now))
}

/// js-dom M3 R100：发布正置 handle→selector 表（webview 在 mutation 应用后调用；传
/// `None` 清空——文档换代）。同线程（JS 执行线程）内 publish/读共享同一 Arc。
pub fn publish_forward_handle_map(map: Option<Arc<Mutex<HashMap<String, String>>>>) {
    FORWARD_HANDLE_MAP.with(|slot| {
        **slot.borrow_mut() = Some(map.unwrap_or_else(|| Arc::new(Mutex::new(HashMap::new()))));
    });
}

/// js-dom M1 L2（R102）：发布查询回调的 live Document 源（webview 在沙箱注册/apply
/// 前调用——pipeline `cached_doc_shared()`；`None` = 文档换代清空）。发布后无 pending
/// structural mutation 的查询读 live（消 re-parse），未发布/有 pending 走原快照路径。
pub fn publish_live_query_doc(doc: Option<Rc<RefCell<zero_dom::Document>>>) {
    LIVE_QUERY_DOC.with(|slot| **slot.borrow_mut() = doc);
}

/// 刀k320：live doc 槽快照（[`publish_live_query_doc`] 发布的同一 Rc 句柄；None =
/// 未发布/文档换代清空）。收养 NodeId 锚定现算（`adopt_live_sel_for_handle`）与
/// 注册点直绑（`__zw_adopt_sel_identity` 臂）消费——与查询回调同源单通道，发布
/// 生命周期天然一致。
pub(crate) fn live_query_doc_snapshot() -> Option<Rc<RefCell<zero_dom::Document>>> {
    LIVE_QUERY_DOC.with(|slot| (**slot.borrow()).clone())
}

/// js-dom M3 R100：把一批已应用的 mutations append 进线程本地历史（webview apply 前调用）。
pub fn append_mutation_history(batch: &[DomMutation]) {
    MUTATION_HISTORY.with(|h| h.borrow_mut().extend(batch.iter().cloned()));
}

/// camelCase→kebab 折叠（`dom_bindings::css_style_declaration::camel_to_kebab`
/// 同语义镜像：`cssFloat`/`styleFloat`→`float` 特例 + 逐大写字母加连字符小写；
/// 该 fn 私有于 dom_bindings，宿主回调侧独立同形实现避免跨模块扩面）。grid 批次
/// `__zw_grid_normalize_decl`/`__zw_style_supported_prop` 名参归一用。
/// 仅 v8 消费臂引用（同 `dom_bindings` 门），非 v8 腿不编译防 dead_code。
#[cfg(feature = "v8")]
fn camel_to_kebab_name(name: &str) -> String {
    if name == "cssFloat" || name == "styleFloat" {
        return "float".into();
    }
    let mut out = String::with_capacity(name.len() + 2);
    for c in name.chars() {
        if c.is_ascii_uppercase() {
            out.push('-');
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// wptfyi-css 刀 SIZING-GRAMMAR：min-*/max-* 尺寸四属性声明写门值域裁决
/// （[`__zw_sizing_normalize_decl`] 回调体）。合法返 canonical 串，非法返
/// None（宿主转 "null" 拒写）。
///
/// 值域（css-sizing-3 §5.1/§5.2）：`<length [0,∞]> | <percentage [0,∞]> |
/// calc()/数学函数 | auto（min-* 专属）| none（max-* 专属）| min-content |
/// max-content | fit-content | fit-content(<length-percentage [0,∞]>)`。
/// CSS-wide keyword 放行 echo 小写（Cascading 4 §7.1-7.4，APC 臂同口径）；
/// var()/env()（替换期裁决）、anchor()/anchor-size()（shim anchor-func 臂
/// 前置校验，本臂在其后 fall-through 序）、calc-size()（apply 期
/// `apply_calc_size_definite` 裁决）、random()（替换＋apply 期裁决）透传。
/// thin/medium/thick 显式拒——parse_length 借道 border-width 关键字面映射
/// Px(1/3/5)，尺寸文法无此关键字（`sizing_length_is_valid` 同口径先例）。
/// `0`→`0px` 为 CSSOM-1 §serialize 的 canonical 唯一重写点（valid 语料
/// serialization 期望靶）。
fn sizing_decl_normalize(prop: &str, raw: &str) -> Option<String> {
    let is_min = prop == "min-width" || prop == "min-height";
    let is_max = prop == "max-width" || prop == "max-height";
    let core = raw.trim();
    if core.is_empty() {
        return Some(String::new());
    }
    let lower = core.to_ascii_lowercase();
    // 替换期/专臂裁决函数形：原文透传（有效性由 var 替换、anchor-func 臂、
    // apply_calc_size_definite、random 替换＋apply 通道各自持有）——共享臂
    // 置顶（对八 fail-open 属性 echo 恒等零漂移；stretch(var(--x)) 混合形
    // 解析时真，先于下方 stretch 文法门）。
    if ["var(", "env(", "anchor(", "anchor-size(", "calc-size(", "random("]
        .iter()
        .any(|f| core.contains(f))
    {
        return Some(core.to_string());
    }
    // 刀 STRETCH-FUNC（css-sizing-4 §funcdef-width-stretch）：尺寸十二属性
    // `stretch( <length-percentage [0,∞]> )` 文法门（shim 网关属性清单同步
    // 扩 4→12——width/height/logical 八属性此前不经本门 fail-open 存储，
    // 非法 stretch 形原文回显即 invalid 页 Fail；本臂合法 echo 保形/非法
    // None 拒，其余值对八属性维持既有 fail-open echo 零漂移）。
    // <https://drafts.csswg.org/css-sizing-4/#funcdef-width-stretch>
    if lower.starts_with("stretch(") && core.ends_with(')') {
        let inner = core["stretch(".len()..core.len() - 1].trim();
        if zero_style_system::stretch_func_inner_valid(inner) {
            return Some(core.to_string());
        }
        return None;
    }
    if !is_min && !is_max {
        // width/height/logical 八属性：fail-open echo 保形（既有通道零漂移
        // ——仅 stretch() 形被上方臂截流裁决）。
        return Some(core.to_string());
    }
    // CSS-wide keyword：echo 小写（上下文无关，Cascading 4 §7.1-7.4）
    if matches!(
        lower.as_str(),
        "initial" | "inherit" | "unset" | "revert" | "revert-layer"
    ) {
        return Some(lower);
    }
    // 属性专属关键字：auto 仅 min-*（css-sizing-3 §5.1）、none 仅 max-*
    //（§5.2——max-invalid 语料 auto 拒收靶；min-* none 拒）。
    if lower == "auto" {
        return is_min.then(|| core.to_string());
    }
    if lower == "none" {
        return is_max.then(|| core.to_string());
    }
    // 共享 intrinsic 关键字（裸 fit-content 槽语义由 apply 侧
    // map_bare_fit_content_avail 承载，写门 echo 保形）。
    if matches!(lower.as_str(), "min-content" | "max-content" | "fit-content") {
        return Some(core.to_string());
    }
    // border-width 关键字借道面（parse_length 映 Px(1/3/5)）显式拒。
    if matches!(lower.as_str(), "thin" | "medium" | "thick") {
        return None;
    }
    // fit-content(<length-percentage [0,∞]>)：内参独立非负文法——负值/
    // border-width 关键字/截断片段（括号不平衡，parse_basic B 臂同守卫）拒。
    if lower.starts_with("fit-content(") && core.ends_with(')') {
        let inner = core["fit-content(".len()..core.len() - 1].trim();
        let inner_lower = inner.to_ascii_lowercase();
        if inner.is_empty()
            || inner.starts_with('-')
            || matches!(inner_lower.as_str(), "thin" | "medium" | "thick")
            || inner.matches('(').count() != inner.matches(')').count()
        {
            return None;
        }
        if zero_css_parser::values::parse_length(inner).is_none()
            && zero_css_parser::values::parse_math_function(inner).is_none()
        {
            return None;
        }
        return Some(core.to_string());
    }
    // 裸负值拒（-10% / -0.5em——单位族数值叶子在字符串层判，parse_length
    // 单位变体数十个不在 Rust 侧逐一展开枚举）。
    if core.starts_with('-') {
        return None;
    }
    // `0`→`0px`（CSSOM-1 §serialize a css value：长度零 canonical px 形；
    // 裸零 parse_length 已收）。
    if core == "0" {
        return Some("0px".to_string());
    }
    // <length-percentage> 词面 / calc() 数学函数（负结果 parse 期合法——
    // computed 期钳零由 gCS sizing_length_to_css 承担）。
    if zero_css_parser::values::parse_length(core).is_some()
        || zero_css_parser::values::parse_math_function(core).is_some()
    {
        return Some(core.to_string());
    }
    None
}

/// wptfyi-css 刀 k38365：white-space 组件文法四属性声明写门＋canonical 序列化
///（[`__zw_ws_normalize_decl`] 回调体，css-text-4 §white-space-property）。合法
/// 返 canonical 串（简写 legacy 像折叠/默认分量省略/trim before-after-inner
/// 文法序——与 gCS computed、shim 展开读重组同一序列化单源），非法返 None
///（宿主转 "null" 拒写，T47 DF-3 同语义）。CSS-wide echo 小写（Cascading 4
/// §7.1-7.4）；var()/env() 原文透传（display 臂同口径，替换后声明路径再校验）。
/// prop 参 camelCase 形折叠 kebab（IDL 写形，grid 臂防御折叠同款）。纯函数，
/// 无 DOM 状态。
/// https://drafts.csswg.org/css-text-4/#propdef-white-space
#[cfg(feature = "v8")]
fn ws_decl_normalize(prop: &str, raw: &str) -> Option<String> {
    use zero_style_system::property::{
        parse_text_wrap_mode, parse_white_space_collapse, parse_white_space_shorthand, parse_white_space_trim,
        serialize_text_wrap_mode, serialize_white_space_collapse, serialize_white_space_shorthand,
        serialize_white_space_trim,
    };
    let kebab = camel_to_kebab_name(prop);
    let core = raw.trim();
    if core.is_empty() {
        return Some(String::new());
    }
    let lower = core.to_ascii_lowercase();
    // CSS-wide keyword 放行 echo 小写。
    if matches!(
        lower.as_str(),
        "inherit" | "initial" | "unset" | "revert" | "revert-layer" | "revert-rule"
    ) {
        return Some(lower);
    }
    // var()/env() 替换形保形放行。
    if lower.contains("var(") || lower.contains("env(") {
        return Some(core.to_string());
    }
    match kebab.as_str() {
        "white-space" => parse_white_space_shorthand(core)
            .map(|ws| serialize_white_space_shorthand(&ws.collapse, &ws.wrap, &ws.trim)),
        "white-space-collapse" => parse_white_space_collapse(core).map(|v| serialize_white_space_collapse(&v)),
        "text-wrap-mode" => parse_text_wrap_mode(core).map(|v| serialize_text_wrap_mode(&v)),
        "white-space-trim" => parse_white_space_trim(core).map(|v| serialize_white_space_trim(&v)),
        _ => None,
    }
}

/// wptfyi-css 刀 KC-3（css-sizing-4 §8 contain-intrinsic-size 族写门）：五属性
/// 声明值裁决单点（shim `_zwNormalizeDeclValue` cis 臂经
/// `__zw_cis_normalize_decl` 消费）。per-axis ＝ `none | auto <length [0,∞]> |
/// <length [0,∞)>`，简写 1–2 轴（`auto` 吸附后随长度 token 组成单轴）、长手
/// `[auto ](none | <length [0,∞]>)`（`auto none` 按 apply 臂
/// `parse_cis_longhand` 现行为放行——engine/门一致性优先）。非法返 `None`
///（宿主转 "null" 拒写，T47 DF-3 同语义）；合法 echo 保形（reject-only；
/// canonical 折叠与 gCS 聚合挂 KC-4）。CSS-wide keyword echo 小写；
/// var()/env()/anchor()/anchor-size()/calc-size()/random() 原文透传（sizing
/// 臂同口径）。文法按上游 contain-intrinsic-size-{invalid,valid}.html 双
/// census 反推（40 拒收＋24 保形恰集）。纯函数，无 DOM 状态。
/// https://drafts.csswg.org/css-sizing-4/#intrinsic-size-override
#[cfg(feature = "v8")]
fn cis_decl_normalize(prop: &str, raw: &str) -> Option<String> {
    let is_shorthand = prop == "contain-intrinsic-size";
    let is_longhand = matches!(
        prop,
        "contain-intrinsic-width"
            | "contain-intrinsic-height"
            | "contain-intrinsic-block-size"
            | "contain-intrinsic-inline-size"
    );
    if !is_shorthand && !is_longhand {
        return None;
    }
    let core = raw.trim();
    if core.is_empty() {
        return Some(String::new());
    }
    let lower = core.to_ascii_lowercase();
    // CSS-wide keyword：echo 小写（上下文无关，Cascading 4 §7.1-7.4，sizing 臂同口径）
    if matches!(
        lower.as_str(),
        "initial" | "inherit" | "unset" | "revert" | "revert-layer"
    ) {
        return Some(lower);
    }
    // 替换期/专臂裁决函数形：原文透传（有效性由 var 替换、anchor-func 臂、
    // apply_calc_size_definite、random 替换＋apply 通道各自持有）。
    if ["var(", "env(", "anchor(", "anchor-size(", "calc-size(", "random("]
        .iter()
        .any(|f| core.contains(f))
    {
        return Some(core.to_string());
    }
    if is_shorthand {
        // 简写 1–2 轴循环：`auto` 吸附后随长度 token（裸 auto / auto 吸附
        // 非 length——`auto`、`auto legacy`、`1px auto auto`、`1px 1px auto`
        // 句尾裸 auto——全拒）；`none` 独立单轴 token。
        // KC-4：逐轴收集 token 原文（单空格 join），双轴 token 级等值
        //（大小写不敏感）→ 折叠返回首轴（css-sizing-4 §8 简写序列化，
        // `5px 5px`→"5px"、`auto 1px auto 1px`→"auto 1px"）。
        let tokens = cis_split_top_level(core)?;
        let mut axes: Vec<String> = Vec::new();
        let mut i = 0usize;
        while i < tokens.len() {
            let (axis, step) = if tokens[i].eq_ignore_ascii_case("auto") {
                let next = tokens.get(i + 1)?;
                if !cis_axis_value_ok(next) {
                    return None;
                }
                ([tokens[i], next].join(" "), 2usize)
            } else {
                if !(tokens[i].eq_ignore_ascii_case("none") || cis_axis_value_ok(tokens[i])) {
                    return None;
                }
                (tokens[i].to_string(), 1usize)
            };
            axes.push(axis);
            if axes.len() > 2 {
                return None;
            }
            i += step;
        }
        if axes.is_empty() {
            return None;
        }
        if axes.len() == 2 && axes[0].eq_ignore_ascii_case(&axes[1]) {
            return Some(axes.remove(0));
        }
    } else {
        // 长手：可选独立 `auto` 前缀（字节级判与 apply 臂 parse_cis_longhand
        // 同界——`auto` 后须空白），剥后整值单轴校验。
        let trimmed = core.trim_start();
        let rest = if trimmed.len() >= 5
            && trimmed.as_bytes()[..4].eq_ignore_ascii_case(b"auto")
            && trimmed.as_bytes()[4].is_ascii_whitespace()
        {
            trimmed[4..].trim_start()
        } else {
            trimmed
        };
        if !(rest.eq_ignore_ascii_case("none") || cis_axis_value_ok(rest)) {
            return None;
        }
    }
    Some(core.to_string())
}

/// KC-3：单轴值合法性＝非负 <length>（含 math 形）。border-width 关键字借道
///（parse_length 映 Px(1/3/5)）与 intrinsic/stretch keyword 显式拒；百分比
///（token 尾 `%`）与裸负值拒（<length [0,∞]> 非负域）；math 形整体
/// <length-percentage> ＋常量值非负（R3751 同界，apply 臂
/// contain_intrinsic_length_is_valid 镜像）。
#[cfg(feature = "v8")]
fn cis_axis_value_ok(token: &str) -> bool {
    let tl = token.trim().to_ascii_lowercase();
    if matches!(
        tl.as_str(),
        "thin" | "medium" | "thick" | "auto" | "min-content" | "max-content" | "fit-content" | "stretch" | "none"
    ) {
        return false;
    }
    if token.trim_start().starts_with('-') || token.ends_with('%') {
        return false;
    }
    // 字符串级 keyword/百分比预滤后，parse_length 余下命中均为真实长度单位
    //（含单位零）。math 分支：整体 <length-percentage> ＋常量非负（非常量
    // var 混形已在上文透传臂放行，不达此处）。
    if zero_css_parser::values::parse_length(token).is_some() {
        return true;
    }
    match zero_css_parser::values::parse_math_function(token) {
        Some(expr) => {
            zero_css_parser::values::calc_expr_is_length_percentage(&expr)
                && zero_css_parser::values::eval_calc(&expr, None).is_none_or(|v| v.is_finite() && v >= 0.0)
        }
        None => false,
    }
}

/// KC-3：顶层空白切分（括号深度零时切分——math 函数内部空白非组件边界，
/// apply 臂 R3751 同守卫；`)` 过多（深度 <0）返 None）。
#[cfg(feature = "v8")]
fn cis_split_top_level(value: &str) -> Option<Vec<&str>> {
    let mut tokens = Vec::new();
    let mut depth: i32 = 0;
    let mut start: Option<usize> = None;
    for (i, ch) in value.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth < 0 {
                    return None;
                }
            }
            c if c.is_ascii_whitespace() && depth == 0 => {
                if let Some(s) = start.take() {
                    tokens.push(&value[s..i]);
                }
                continue;
            }
            _ => {}
        }
        if start.is_none() {
            start = Some(i);
        }
    }
    if let Some(s) = start {
        tokens.push(&value[s..]);
    }
    Some(tokens)
}

/// wptfyi-css 刀 k38368：text-autospace 族两属性声明写门＋canonical 序列化
///（[`__zw_tas_normalize_decl`] 回调体，css-text-4 §8）。合法返 canonical 串
///（autospace 组件序 alpha→numeric→punctuation＋插入关键字殿后——页 oracle
/// `"insert ideograph-alpha"`→`"ideograph-alpha insert"`；size `<number>`
/// calc 形保壳折 6 位小数 `"calc(1 / 7)"`→`"calc(0.142857)"`、裸数原形），
/// 非法返 None（宿主转 "null" 拒写，ws 臂同语义）。CSS-wide echo 小写
///（Cascading 4 §7.1-7.4）；var()/env() 原文透传（ws 臂同口径，替换后声明
/// 路径再校验）。prop 参 camelCase 形折叠 kebab（IDL 写形，grid 臂防御折叠
/// 同款）。纯函数，无 DOM 状态。
/// https://drafts.csswg.org/css-text-4/#propdef-text-autospace
#[cfg(feature = "v8")]
fn tas_decl_normalize(prop: &str, raw: &str) -> Option<String> {
    use zero_style_system::property::{
        parse_text_autospace, parse_text_autospace_size, serialize_text_autospace, serialize_text_autospace_size,
    };
    let kebab = camel_to_kebab_name(prop);
    let core = raw.trim();
    if core.is_empty() {
        return Some(String::new());
    }
    let lower = core.to_ascii_lowercase();
    // CSS-wide keyword：echo 小写（Cascading 4 §7.1-7.4，ws 臂同口径）。
    if matches!(
        lower.as_str(),
        "initial" | "inherit" | "unset" | "revert" | "revert-layer"
    ) {
        return Some(lower);
    }
    // 替换期裁决函数形：原文透传（有效性由 var 替换、apply 通道持有，ws 臂同口径）。
    if ["var(", "env(", "random("].iter().any(|f| core.contains(f)) {
        return Some(core.to_string());
    }
    match kebab.as_str() {
        "text-autospace" => parse_text_autospace(&lower).map(|v| serialize_text_autospace(&v)),
        // size 通道大小写敏感数值原文（`calc(1 / 7)` 原壳串 parse 折值存）。
        "text-autospace-size" => parse_text_autospace_size(core).map(|v| serialize_text_autospace_size(&v)),
        _ => None,
    }
}

/// wptfyi-css 刀 k38370：text-spacing 族两属性声明写门＋canonical 序列化
///（[`__zw_ts_normalize_decl`] 回调体，css-text-4 §9.3/§9.4）。合法返
/// canonical 串（trim 先序＋normal 分量省略＋none 别名折叠——页 oracle
/// `"no-autospace trim-start"`→`"trim-start no-autospace"`、`"normal
/// trim-start"`→`"trim-start"`、`"space-all no-autospace"`→`"none"`），
/// 非法返 None（宿主转 "null" 拒写，tas 臂同语义）。CSS-wide echo 小写
///（Cascading 4 §7.1-7.4）；var()/env() 原文透传（tas 臂同口径）。prop 参
/// camelCase 形折叠 kebab（IDL 写形，tas 臂同款）。纯函数，无 DOM 状态。
/// https://drafts.csswg.org/css-text-4/#text-spacing-property
#[cfg(feature = "v8")]
fn ts_decl_normalize(prop: &str, raw: &str) -> Option<String> {
    use zero_style_system::property::{
        parse_text_spacing, parse_text_spacing_trim, serialize_text_spacing, serialize_text_spacing_trim,
    };
    let kebab = camel_to_kebab_name(prop);
    let core = raw.trim();
    if core.is_empty() {
        return Some(String::new());
    }
    let lower = core.to_ascii_lowercase();
    // CSS-wide keyword：echo 小写（Cascading 4 §7.1-7.4，tas 臂同口径）。
    if matches!(
        lower.as_str(),
        "initial" | "inherit" | "unset" | "revert" | "revert-layer"
    ) {
        return Some(lower);
    }
    // 替换期裁决函数形：原文透传（有效性由 var 替换、apply 通道持有，tas 臂同口径）。
    if ["var(", "env(", "random("].iter().any(|f| core.contains(f)) {
        return Some(core.to_string());
    }
    match kebab.as_str() {
        "text-spacing" => parse_text_spacing(&lower).map(|v| serialize_text_spacing(&v)),
        "text-spacing-trim" => parse_text_spacing_trim(&lower).map(|v| serialize_text_spacing_trim(&v)),
        _ => None,
    }
}

///（[`__zw_tw_normalize_decl`] 回调体，css-text-4 §text-wrap-property/
/// §text-wrap-style）。合法返 canonical 串（mode 前 style 后＋mode 初值
/// wrap/style 初值 auto 分量省略＋双初值折叠 `wrap`——页 oracle
/// `"balance nowrap"`→`"nowrap balance"`、`"wrap auto"`→`"wrap"`、
/// `"auto"`→`"wrap"`），非法返 None（宿主转 "null" 拒写，ts 臂同语义）。
/// CSS-wide echo 小写（Cascading 4 §7.1-7.4）；var()/env() 原文透传（ts 臂
/// 同口径）。prop 参 camelCase 形折叠 kebab（IDL 写形，ts 臂同款）。纯函数，
/// 无 DOM 状态。
/// https://drafts.csswg.org/css-text-4/#text-wrap-property
#[cfg(feature = "v8")]
fn tw_decl_normalize(prop: &str, raw: &str) -> Option<String> {
    use zero_style_system::property::{
        parse_text_wrap_shorthand, parse_text_wrap_style, serialize_text_wrap_shorthand, serialize_text_wrap_style,
    };
    let kebab = camel_to_kebab_name(prop);
    let core = raw.trim();
    if core.is_empty() {
        return Some(String::new());
    }
    let lower = core.to_ascii_lowercase();
    // CSS-wide keyword：echo 小写（Cascading 4 §7.1-7.4，ts 臂同口径）。
    if matches!(
        lower.as_str(),
        "initial" | "inherit" | "unset" | "revert" | "revert-layer"
    ) {
        return Some(lower);
    }
    // 替换期裁决函数形：原文透传（有效性由 var 替换、apply 通道持有，ts 臂同口径）。
    if ["var(", "env(", "random("].iter().any(|f| core.contains(f)) {
        return Some(core.to_string());
    }
    match kebab.as_str() {
        "text-wrap" => parse_text_wrap_shorthand(&lower).map(|v| serialize_text_wrap_shorthand(&v.mode, &v.style)),
        "text-wrap-style" => parse_text_wrap_style(&lower).map(|v| serialize_text_wrap_style(&v)),
        _ => None,
    }
}

/// wptfyi-css 刀 k38372：css-text 家族 15 属性声明写门＋canonical 序列化
///（[`__zw_kd_normalize_decl`] 回调体，css-text-3/-4 parsing 页）。三形：
/// canonical 串化形（text-transform 组合重排＋math-auto——parse 单源
/// `to_css_string` 文法序 case→full-width→full-size-kana；hyphenate-limit-chars
/// 尾槽去重折叠——[`hyphenate_limit_slots_to_css`] computed 单源复用；
/// letter-spacing/word-spacing 裸 `0`→`0px`＋calc 重排——[`fold_math_specified`]
/// Length 位）、echo 形（word-break/line-break/text-justify/text-align 族/
/// hyphens/overflow-wrap/word-wrap/word-space-transform/hyphenate-character
/// 单关键字小写回显——valid 页 oracle 即 echo 断言）、非法返 None（宿主转
/// "null" 拒写，tw 臂同语义）。CSS-wide echo 小写（Cascading 4 §7.1-7.4）；
/// var()/env() 原文透传（tw 臂同口径）。prop 参 camelCase 形折叠 kebab（IDL
/// 写形，tw 臂同款）。纯函数，无 DOM 状态。
/// https://drafts.csswg.org/css-text-4/
#[cfg(feature = "v8")]
fn kd_decl_normalize(prop: &str, raw: &str) -> Option<String> {
    use zero_css_parser::values::{MathFoldKind, fold_math_specified, parse_hyphens, parse_overflow_wrap};
    use zero_style_system::property::{
        HyphenateCharacterValue, HyphenateLimitCharsValue, hyphenate_limit_slots_to_css,
        letter_spacing_length_is_valid, parse_hanging_punctuation, parse_hyphenate_character,
        parse_hyphenate_limit_chars, parse_length_or_math, parse_line_break, parse_text_align, parse_text_align_last,
        parse_text_fit, parse_text_justify, parse_text_transform, parse_word_break, parse_word_space_transform,
        parse_wrap_inside, serialize_hanging_punctuation, serialize_text_fit, text_indent_length_is_valid,
    };
    let kebab = camel_to_kebab_name(prop);
    let core = raw.trim();
    if core.is_empty() {
        return Some(String::new());
    }
    let lower = core.to_ascii_lowercase();
    // CSS-wide keyword：echo 小写（Cascading 4 §7.1-7.4，tw 臂同口径）。
    if matches!(
        lower.as_str(),
        "initial" | "inherit" | "unset" | "revert" | "revert-layer"
    ) {
        return Some(lower);
    }
    // 替换期裁决函数形：原文透传（有效性由 var 替换、apply 通道持有，tw 臂同口径）。
    if ["var(", "env(", "random("].iter().any(|f| core.contains(f)) {
        return Some(core.to_string());
    }
    match kebab.as_str() {
        "text-transform" => parse_text_transform(&lower).map(|v| v.to_css_string()),
        "hyphenate-limit-chars" => parse_hyphenate_limit_chars(&lower).map(|v| match v {
            HyphenateLimitCharsValue::Auto => "auto".to_string(),
            HyphenateLimitCharsValue::Integers(slots) => hyphenate_limit_slots_to_css(&slots),
        }),
        "letter-spacing" | "word-spacing" => {
            if lower == "normal" {
                return Some("normal".to_string());
            }
            // 有效性门（validate 臂同源）：裸 number/关键字形拒。
            let lv = parse_length_or_math(&lower)?;
            let valid = if kebab == "letter-spacing" {
                letter_spacing_length_is_valid(&lower, &lv)
            } else {
                text_indent_length_is_valid(&lower, &lv)
            };
            if !valid {
                return None;
            }
            // canonical：calc 族折叠（percent-first 重排，serialize_math 单源）；
            // 裸 `0`→`0px`（CSSOM 长度槽零值口径，页 oracle）；其余长度/百分比
            // 原文回显（已是 canonical 形）。
            if let Some(s) = fold_math_specified(&lower, MathFoldKind::Length) {
                return Some(s);
            }
            if lower.parse::<f64>().map(|n| n == 0.0).unwrap_or(false) {
                return Some("0px".to_string());
            }
            Some(lower)
        }
        "word-break" => parse_word_break(&lower).map(|_| lower.clone()),
        "line-break" => parse_line_break(&lower).map(|_| lower.clone()),
        "text-justify" => parse_text_justify(&lower).map(|_| lower.clone()),
        "text-align" | "text-align-all" => parse_text_align(&lower).map(|_| lower.clone()),
        "text-align-last" => parse_text_align_last(&lower).map(|_| lower.clone()),
        "hyphens" => parse_hyphens(&lower).map(|_| lower.clone()),
        "overflow-wrap" | "word-wrap" => parse_overflow_wrap(&lower).map(|_| lower.clone()),
        "word-space-transform" => parse_word_space_transform(&lower).map(|_| lower.clone()),
        // hyphenate-character canonical：unescape 反转义（`"\1400"`→U+1400，
        // 页 oracle valid canonical 断言）；`"`/`\` 重转义最小发射。
        "hyphenate-character" => parse_hyphenate_character(&lower).map(|v| match v {
            HyphenateCharacterValue::Auto => "auto".to_string(),
            HyphenateCharacterValue::Str(s) => {
                format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
            }
        }),
        // 刀 k38373：D2 四属性声明写门。wrap-inside/hanging-punctuation 走
        // serialize canonical 形——小写折叠后串化恒等输入（valid 页 oracle
        // 单关键字/乱序组合形已 canonical，echo 语义同源）；text-fit 序贯文法
        // canonical（percent 整值省小数位）；text-group-align 复用 css-parser
        // 单关键字文法仅 echo（registry/apply/gCS 全链见 k38373 落点）。非法
        // 返 None（宿主转 "null" 拒写，tw 臂同语义）。
        "wrap-inside" => parse_wrap_inside(&lower).map(|_| lower.clone()),
        "hanging-punctuation" => parse_hanging_punctuation(&lower).map(|v| serialize_hanging_punctuation(&v)),
        "text-fit" => parse_text_fit(&lower).map(|v| serialize_text_fit(&v)),
        "text-group-align" => zero_css_parser::values::parse_text_group_align(&lower).map(|_| lower.clone()),
        _ => None,
    }
}

/// js-dom M3 R100：清空 mutation 历史（文档换代——`load_html` 调用；旧页记录在新页无效）。
pub fn clear_mutation_history() {
    MUTATION_HISTORY.with(|h| h.borrow_mut().clear());
    // t8c 泛化：历史清队同步失效历史状态 memo（水位 ≤ len 兜底只覆盖「清后未重长跨
    // 旧水位」；导航 clear 后同线程静默重长跨旧水位的查询须靠本显式失效）。
    HISTORY_STATE_MEMO.with(|slot| **slot.borrow_mut() = None);
}

// R100 宿主半边接线（缺陷2，2026-11-04）：renderer automation apply 在 renderer 主线程
// drain（`apply_recorded_mutations`），handle 属性读回调在 js_worker 线程执行——主线程
// 直接调 [`append_mutation_history`] 写的是错误线程的 thread_local。收件箱桥：worker
// 启动时发布本 worker 的收件箱 Arc（每 worker 一份，多 tab 互不可见），宿主 apply 前
// append 进收件箱，读回调入口经 [`sync_mutation_history_inbox`] 搬运进本线程历史。
// 未发布宿主（webview 路径 apply 与 JS 同线程、引擎测试）恒 None = 零行为变化。
thread_local! {
    static MUTATION_HISTORY_INBOX: std::cell::RefCell<TlsMemo<Arc<std::sync::Mutex<Vec<DomMutation>>>>> =
        const { std::cell::RefCell::new(std::mem::ManuallyDrop::new(None)) };
}

/// 发布本 JS 线程的 mutation 历史收件箱（renderer js_worker 启动时调用，同线程注册站）。
pub fn publish_mutation_history_inbox(inbox: Arc<std::sync::Mutex<Vec<DomMutation>>>) {
    MUTATION_HISTORY_INBOX.with(|slot| **slot.borrow_mut() = Some(inbox));
}

/// 把收件箱中宿主已 append 的应用批搬运进本线程历史（读回调回落前调用；无收件箱或
/// 空箱即 no-op）。锁不嵌套：先独占搬空收件箱再入历史 RefCell。
fn sync_mutation_history_inbox() {
    let batch = MUTATION_HISTORY_INBOX.with(|slot| {
        slot.borrow().as_ref().and_then(|inbox| {
            let mut guard = inbox.lock().unwrap_or_else(|e| e.into_inner());
            if guard.is_empty() {
                None
            } else {
                Some(std::mem::take(&mut *guard))
            }
        })
    });
    if let Some(batch) = batch {
        append_mutation_history(&batch);
    }
}

/// editing-compat D1（2026-10-30）：逗号分隔 child-index 链解析（`"0,2,1"` →
/// `[0, 2, 1]`）；任一段非数字或整串为空 → `None`（回调侧静默丢弃，与
/// `__zw_set_child_text` 的 idx parse 失败口径一致）。
fn parse_child_index_path(csv: &str) -> Option<Vec<u32>> {
    let path: Option<Vec<u32>> = csv.split(',').map(|seg| seg.trim().parse::<u32>().ok()).collect();
    let path = path?;
    if path.is_empty() { None } else { Some(path) }
}

/// js-dom M3 R100：读回调的跨注册回落——当前批 miss 时查历史批（CreateElement/TextNode/
/// SetTextOnHandle 等 latest-wins 重放语义与 HEAD 的未清空 Vec 一致）。缺陷2：先收
/// 宿主已应用批进历史（renderer automation drain 在主线程，收件箱桥见
/// [`sync_mutation_history_inbox`]），否则跨 apply 的 handle text/tag 读恒落空。
/// t8c 泛化：历史读走 [`HISTORY_STATE_MEMO`] 增量索引（原全历史逆序扫，跨 apply 页面
/// O(n²) 半边）。
fn query_history_text(handle: &str) -> String {
    sync_mutation_history_inbox();
    history_state_text(handle).unwrap_or_default()
}

/// [`query_history_text`] 的 tag 版。
fn query_history_tag(handle: &str) -> String {
    sync_mutation_history_inbox();
    history_state_tag(handle)
}
pub(super) fn sel_handle_map_snapshot() -> Arc<Mutex<HashMap<String, String>>> {
    FORWARD_HANDLE_MAP.with(|slot| {
        (**slot.borrow())
            .clone()
            .unwrap_or_else(|| Arc::new(Mutex::new(HashMap::new())))
    })
}

/// js-dom M3 R100：selector → 快照文档中该元素的 tag 名（小写 local name——与
/// `query_tag_from_mutations` 返回形态一致，shim `_zwAsciiUpper` 后呈现）。
/// selector 失配 → 空串（调用方 fallback）。
fn query_tag_selector_doc(doc: &zero_dom::Document, selector: &str) -> String {
    find_by_selector(doc, selector)
        .and_then(|id| {
            let node = doc.get(id)?;
            match &node.kind {
                zero_dom::NodeKind::Element(e) => Some(e.local_name().to_string()),
                _ => None,
            }
        })
        .unwrap_or_default()
}

/// 查询重解析风暴预算守卫（R-baidu2）。
///
/// baidu 类页面以「mutation + query 交替」高频运行：每个 mutation 都使
/// [`QUERY_DOC_CACHE`] 失效，后续每次查询触发**全文档 `parse_html`**，单脚本
/// 执行被拖到分钟级；页面脚本在 renderer 主循环上同步执行（`run_page_scripts`
/// 的 mpmc recv 等待），整条 IPC 管线（自动化响应/子资源推进/绘制发布）随之
/// 冻结。V8 watchdog 的 `terminate_execution` 无法打断宿主回调内的原生解析，
/// 故在解析入口做**预算**：
///
/// - 滚动窗口（5s）内累计重解析耗时 < [`QUERY_REPARSE_BUDGET`]：正常重解析，
///   零语义变化（小文档/常规交互页永远不会触达预算）。
/// - 预算耗尽：进入指数退避（100ms 起，×2 封顶 4s；退避下限挂钩单次解析
///   成本，见 [`Self::record`]）——退避到期的那次查询仍刷新文档，期间的查询
///   **服务上一次解析的文档**（有界过期快照）。
///   https://dom.spec.whatwg.org/#dom-parentelement-queryselector 要求查询
///   反映当前 DOM；此处是「冻结 vs 有界过期」的显式权衡，仅病理页面触达。
#[derive(Debug)]
struct QueryReparseGuard {
    window_start: std::time::Instant,
    window_spent: std::time::Duration,
    backoff: std::time::Duration,
    last_parse: std::time::Instant,
}

#[derive(Debug, PartialEq, Eq)]
enum ReparseDecision {
    /// 全量重解析（缓存键未变或预算内）。
    Parse,
    /// 服务上一次解析的文档（预算耗尽 + 退避未到期）。
    Stale,
}

const QUERY_REPARSE_WINDOW: std::time::Duration = Duration::from_secs(5);
const QUERY_REPARSE_BUDGET: std::time::Duration = Duration::from_millis(1200);
const QUERY_REPARSE_BACKOFF_START: std::time::Duration = Duration::from_millis(100);
/// 封顶取 4s：成本挂钩下限（t-p126 S1）需要容纳「单次解析 2-6s」档（github 软导航
/// 3.6k 元素），2s 封顶会让下限被截断、病理页 duty 回到 ~65%。
const QUERY_REPARSE_BACKOFF_MAX: std::time::Duration = Duration::from_secs(4);
use std::time::Duration;

impl QueryReparseGuard {
    fn new(now: std::time::Instant) -> Self {
        Self {
            window_start: now,
            window_spent: Duration::ZERO,
            backoff: Duration::ZERO,
            last_parse: now,
        }
    }

    /// 缓存 miss 时的决策：`Parse`（随后必须 [`Self::record`]）或 `Stale`。
    fn decide(&mut self, now: std::time::Instant) -> ReparseDecision {
        if now.duration_since(self.window_start) >= QUERY_REPARSE_WINDOW {
            self.window_start = now;
            self.window_spent = Duration::ZERO;
            self.backoff = Duration::ZERO;
        }
        if self.window_spent < QUERY_REPARSE_BUDGET {
            return ReparseDecision::Parse;
        }
        // 预算耗尽：退避到期放行一次刷新（并阶梯加倍），否则服务有界过期快照。
        if now.duration_since(self.last_parse) >= self.backoff {
            self.backoff = (self.backoff * 2)
                .max(QUERY_REPARSE_BACKOFF_START)
                .min(QUERY_REPARSE_BACKOFF_MAX);
            ReparseDecision::Parse
        } else {
            ReparseDecision::Stale
        }
    }

    fn record(&mut self, now: std::time::Instant, cost: Duration) {
        if now.duration_since(self.window_start) >= QUERY_REPARSE_WINDOW {
            self.window_start = now;
            self.window_spent = Duration::ZERO;
        }
        self.window_spent += cost;
        self.last_parse = now;
        // t-p126 S1：退避下限挂钩单次解析成本（倍增仍归 [`Self::decide`]，此处
        // 只抬下限）。预算是前置判定、成本是事后入账——大文档单次全量解析
        // （github 软导航 3.6k 元素档 2-6s）一击穿透 1200ms 预算后，常数退避
        // （100ms 起）形同虚设：解析 3s + 退让 100ms ⇒ ~97% 占空比燃烧。下一次
        // 重解析至少等价于上一次的成本（封顶 [`QUERY_REPARSE_BACKOFF_MAX`]），
        // 把病理页 duty 压到 ≤50% 并随 decide 倍增继续衰减；零/小成本记录
        // （常规页面与 WPT 用例）退避序列逐位不变（max(ZERO) 恒等）。
        self.backoff = self.backoff.max(cost).min(QUERY_REPARSE_BACKOFF_MAX);
    }
}

/// 在查询 doc（html → Document 缓存解析结果）上执行闭包。
///
/// 缓存键 = html 文本（mutation 应用 / load_html 后快照变化 → 自动失效）；快照相同
/// 复用解析结果（省每次查询全文档 parse_html）。RefMut 无法逃逸 thread_local::with，
/// 故查询逻辑经闭包在 with 内执行。
///
/// R-baidu2：缓存 miss 时先问 [`QUERY_REPARSE`] 预算——超预算且退避未到期的
/// 查询服务上一次解析的文档（`f` 收到的 doc 落后于 `html`，有界过期）。
fn with_query_doc<R>(html: &str, f: impl FnOnce(&zero_dom::Document) -> R) -> R {
    QUERY_DOC_CACHE.with(|cache| {
        let mut guard = cache.borrow_mut();
        if guard.as_ref().map(|(h, _)| h.as_str()) != Some(html) {
            let miss_at = std::time::Instant::now();
            let stale_doc = QUERY_REPARSE.with(|slot| {
                let decision = match slot.borrow_mut().as_mut() {
                    Some(g) => g.decide(miss_at),
                    // 首次查询：无旧文档可回退，必须解析。
                    None => ReparseDecision::Parse,
                };
                match decision {
                    ReparseDecision::Parse => None,
                    ReparseDecision::Stale => {
                        if guard.as_ref().is_some() {
                            Some(())
                        } else {
                            // 无旧文档（不应发生：decide 首查即 Parse），强制解析。
                            if let Some(g) = slot.borrow_mut().as_mut() {
                                g.record(miss_at, Duration::ZERO);
                            }
                            None
                        }
                    }
                }
            });
            if stale_doc.is_none() {
                let parse_start = std::time::Instant::now();
                let doc = parse_html(html);
                let cost = parse_start.elapsed();
                QUERY_REPARSE.with(|slot| {
                    slot.borrow_mut()
                        .get_or_insert_with(|| QueryReparseGuard::new(parse_start))
                        .record(parse_start, cost)
                });
                **guard = Some((Arc::new(html.to_string()), doc));
            }
        }
        let doc = &guard.as_ref().expect("cache populated").1;
        f(doc)
    })
}

/// js-dom M1 L2（R102）：live 感知的查询执行——`live_ok`（= 本查询视图无 pending
/// structural mutations，`with_query_view_doc` 判定）且 live doc 已发布时直接读
/// live（消 re-parse），否则原快照路径。查询语义等价前提：apply 后 webview 同步
/// `cached_html` 与 live（`apply_pending_shared_mutations` 的 outer_html 快照），
/// 无 pending 时两者内容一致。
fn with_query_doc_live_aware<R>(html: &str, live_ok: bool, f: impl FnOnce(&zero_dom::Document) -> R) -> R {
    // FnOnce 单次调用：live 命中即消费；miss 时经 Option 还回落（闭包 move 进 with，
    // 用 Some(f) 包装 + take 保证两条路径恰用一次）。
    let mut f = Some(f);
    if live_ok {
        let live_hit = LIVE_QUERY_DOC.with(|slot| {
            slot.borrow()
                .as_ref()
                .and_then(|rc| rc.try_borrow().ok())
                .and_then(|doc| f.take().map(|f| f(&doc)))
        });
        if let Some(r) = live_hit {
            return r;
        }
    }
    with_query_doc(html, f.expect("live miss path: f not consumed"))
}

// __zw_get_tag 热路径备忘缓存（R-baidu3）：`(视图键, sel) → tag`。视图键 =
// (dom_arc, mut_arc, count, drain_gen, view_gen)（与 QueryViewEntry 命中键同一
// 恒等式）——键内 sel→tag 是查询视图的纯函数。jQuery/Sizzle 每次选择器操作经
// getElementsByTagName('*') 全文档枚举，每个元素 proxy 属性读（tagName/localName/…）
// 都打一次 __zw_get_tag 宿主回调；备忘把重复 sel 的宿主往返（含 find_by_selector
// 文档遍历）塌缩为每视图一次。R348 重绑换 dom_html Arc / mutation 追加 → 键变化
// → 旧表整体作废（无跨视图污染）。键存 Arc 克隆（非裸指针）——条目持有引用
// 使旧 epoch 地址不可复用（ABA 免疫，见 QueryViewEntry 文档）。
//
// TLS memo 去 Drop 包装：值类型含 Arc/HashMap（needs_drop=true）会使 thread_local!
// 项带线程退出 dtor——Android 上该 dtor 注册（std LazyKey lazy_init →
// __cxa_thread_atexit_impl）在 V8 引擎线程首访 TAG_MEMO 时失败即 SIGABRT
//（2026-12-26 模拟器 welcome 页实崩，crash 栈 lazy_init → process::abort）。
// memo 是线程本地单槽缓存，线程 ≈ 页面生命周期，退出泄漏可接受：ManuallyDrop
// 使 needs_drop=false，const-init TLS 走纯静态路径（不分配 key、不注册 dtor），
// 读写语义不变（as_ref/as_mut 经 Deref 链直达 Option，赋值处需两层解引用）。
type TlsMemo<T> = std::mem::ManuallyDrop<Option<T>>;

thread_local! {
    static TAG_MEMO: std::cell::RefCell<
        TlsMemo<(
            (Arc<std::sync::Mutex<String>>, Arc<std::sync::Mutex<Vec<DomMutation>>>, usize, usize, usize),
            std::collections::HashMap<String, String>,
        )>,
    > = const { std::cell::RefCell::new(std::mem::ManuallyDrop::new(None)) };

    /// [`__zw_query_all_sub`] 视图代际子树查询备忘：`(视图键, elem_sel→sel→结果)`。
    /// 键 = `(dom_arc, mut_arc, count, drain_gen, view_gen, applied)`（与 TAG_MEMO 同
    /// 恒等式 + 已应用游标）；任一变化即整表作废，单槽有界。
    static SUB_QUERY_ALL_MEMO: std::cell::RefCell<
        TlsMemo<(
            (
                Arc<std::sync::Mutex<String>>,
                Arc<std::sync::Mutex<Vec<DomMutation>>>,
                usize,
                usize,
                usize,
                usize,
            ),
            std::collections::HashMap<String, std::collections::HashMap<String, String>>,
        )>,
    > = const { std::cell::RefCell::new(std::mem::ManuallyDrop::new(None)) };
}

// `__zw_get_attr_lw` / `__zw_has_attr_lw` 共享热路径备忘（OP-139，T87 bilibili 归因：
// 怪物跳墙钟 70-75% 为宿主桥接、属性读族占 77%+——get_attr_lw 38.9% + has_attr_lw
// 38.4% + handle 变体 5.8%，单怪物跳 88.3 万次调用）。`(视图键, sel) → (attr → 值)`
// 二层嵌套：值 = lw 解析 tri-state `Option<String>`（`Some(v)`=属性存在值 v；`None`=
// absent——override RemoveAttr、快照无属性、元素不存在三种 absent 在两个回调渲染同
// 值：get→''、has→'0'，故两回调共享同一 tri-state）。外层 sel→内层 attr 二层查免查
// 询键分配（`HashMap<String,_>::get(&str)` 走 Borrow）。视图键同 [`TAG_MEMO`] 五元组
//（dom_arc/mut_arc/count/drain_gen/view_gen，与 QueryViewEntry 命中键同一恒等式）：
// override 是队列纯函数（Arc+len+drain 决定）、视图查询是视图纯函数（Arc+gens 决定）
// ⇒ 同键下 (sel,attr) 的 lw 值确定，备忘命中与重算逐值等价。队列追加/drain/快照就
// 地换代（view_gen）任一变化即整体失效（无跨视图污染）；键存 Arc 克隆——ABA 免疫
// 同 [`TAG_MEMO`]。
thread_local! {
    static ATTR_LW_MEMO: std::cell::RefCell<
        TlsMemo<(
            (
                Arc<std::sync::Mutex<String>>,
                Arc<std::sync::Mutex<Vec<DomMutation>>>,
                usize,
                usize,
                usize,
            ),
            std::collections::HashMap<String, std::collections::HashMap<String, Option<String>>>,
        )>,
    > = const { std::cell::RefCell::new(std::mem::ManuallyDrop::new(None)) };
}

/// [`ATTR_LW_MEMO`] 消费：`__zw_get_attr_lw`/`__zw_has_attr_lw` 共享的 lw 属性值解
/// 析——备忘命中免 override 全列逆序扫 + 视图文档查询；未命中解析并写入备忘。返回
/// tri-state：`Some(v)` = 属性存在值 `v`（override SetAttr 或快照命中），`None` =
/// absent（override RemoveAttr / 快照无属性 / 元素不存在）。
// OPTIMIZATION: bilibili 反应波对同 (sel,attr) 重复读为主（初始化潮 jQuery/框架模
// 式），备忘把每次 O(列长) override 扫 + O(树) 选择器定位塌缩为每视图键一次。
/// S-B.0（native-dom-routing-rfc §5.1 B-0）：selector 域 pending-aware attr 读——
/// attr-fresh 视图（`with_query_view_doc_attr_fresh`：基座 + 结构与属性 pending
/// 重放，排除 id/name 身份属性）内重解析选择器后读属性。原生 accessor（dom_bindings
/// `read_reflected_attr`）经源注入消费（`dom_bindings::set_pending_attr_read_source`），
/// 零字符串 marshaling 保 R3030 读后写语义。None = 属性不存在（reflected 缺省）；
/// 选择器在视图中漂移（结构 pending 改变位次）时同样返缺省——保守方向。
// 唯一调用方 dom_bindings（`#[cfg(feature = "v8")]` 模块树）——v8 关（如 quickjs 腿）时
// 本模块仍随 script-runtime 编入，函数合法 dead。
#[cfg_attr(not(feature = "v8"), allow(dead_code))]
pub(crate) fn attr_fresh_attr_read(
    html: &Arc<std::sync::Mutex<String>>,
    m: &Arc<std::sync::Mutex<Vec<DomMutation>>>,
    sel: &str,
    attr: &str,
) -> Option<String> {
    with_query_view_doc_attr_fresh(html, m, |doc, _| {
        crate::js_dom_bridge::find_by_selector(doc, sel).and_then(|node| doc.get_attribute(node, attr))
    })
}

fn resolved_attr_lw(
    html: &Arc<std::sync::Mutex<String>>,
    m: &Arc<std::sync::Mutex<Vec<DomMutation>>>,
    sel: &str,
    attr: &str,
) -> Option<String> {
    let count = m.lock().unwrap_or_else(|e| e.into_inner()).len();
    let drain_gen = MUT_DRAIN_GEN.load(Ordering::Relaxed);
    let view_gen = DOM_VIEW_GEN.load(Ordering::Relaxed);
    let key_fresh = |k: &(
        Arc<std::sync::Mutex<String>>,
        Arc<std::sync::Mutex<Vec<DomMutation>>>,
        usize,
        usize,
        usize,
    )| {
        Arc::ptr_eq(&k.0, html) && Arc::ptr_eq(&k.1, m) && k.2 == count && k.3 == drain_gen && k.4 == view_gen
    };
    // OPTIMIZATION: 同视图键（dom_arc/mut_arc/drain_gen/view_gen）下队列仅追加
    // SetAttr/RemoveAttr 时，增量推进 ATTR_LW_MEMO 至当前 count，只扫新增区间
    // `[prev_count..count)` 并更新对应 (selector, name) 项，消除单 turn 高频
    // setAttribute + getAttribute/hasAttribute 的 O(N²) 逆序全表扫描（如 WPT
    // svg/interact/scripted/pointer-events-fill-stroke-hittest.html 8,910 子测）。
    // `resolved_attr_lw` 的文档回落走 `with_query_view_doc`（不重放 SetAttr/RemoveAttr），
    // 故增量更新与全量重算对所有 selector/attr 严格逐值等价。
    let mut advanced_hit: Option<Option<String>> = None;
    let mut need_full_resolve = true;
    ATTR_LW_MEMO.with(|slot| {
        let mut guard = slot.borrow_mut();
        if let Some((k, map)) = guard.as_mut()
            && Arc::ptr_eq(&k.0, html)
            && Arc::ptr_eq(&k.1, m)
            && k.3 == drain_gen
            && k.4 == view_gen
        {
            if k.2 == count {
                if let Some(v) = map.get(sel).and_then(|inner| inner.get(attr)).cloned() {
                    advanced_hit = Some(v);
                    need_full_resolve = false;
                }
            } else if k.2 < count {
                let list = m.lock().unwrap_or_else(|e| e.into_inner());
                if list.len() >= count {
                    let delta = &list[k.2..count];
                    let only_attr_ops = delta
                        .iter()
                        .all(|mt| matches!(mt, DomMutation::SetAttr { .. } | DomMutation::RemoveAttr { .. }));
                    if only_attr_ops {
                        for mt in delta {
                            match mt {
                                DomMutation::SetAttr { selector, name, value } => {
                                    let entry = map.entry(selector.clone()).or_default();
                                    if name.eq_ignore_ascii_case("style") {
                                        entry.retain(|ek, _| !ek.eq_ignore_ascii_case("style"));
                                        if name == "style" {
                                            entry.insert(name.clone(), Some(value.clone()));
                                        }
                                    } else {
                                        entry.insert(name.clone(), Some(value.clone()));
                                    }
                                }
                                DomMutation::RemoveAttr { selector, name } => {
                                    let entry = map.entry(selector.clone()).or_default();
                                    if name.eq_ignore_ascii_case("style") {
                                        entry.retain(|ek, _| !ek.eq_ignore_ascii_case("style"));
                                        if name == "style" {
                                            entry.insert(name.clone(), None);
                                        }
                                    } else {
                                        entry.insert(name.clone(), None);
                                    }
                                }
                                _ => {}
                            }
                        }
                        k.2 = count;
                        if let Some(v) = map.get(sel).and_then(|inner| inner.get(attr)).cloned() {
                            advanced_hit = Some(v);
                            need_full_resolve = false;
                        }
                    }
                }
            }
        }
    });
    if !need_full_resolve {
        return advanced_hit.unwrap_or(None);
    }
    let resolved = {
        let list = m.lock().unwrap_or_else(|e| e.into_inner());
        // 刀k198：style 内容属性读投影（cssom-1 update-style-attribute 同步可见面）
        // ——per-prop 变更（SetStyle/RemoveStyle）折进 latest whole-value 基底，pending
        // 读与批后 apply 状态恒等（同一 merge/remove 折叠函数）。旧只认 SetAttr/
        // RemoveAttr：IDL 声明写（`el.style.setProperty`）后 getAttribute(NS)/
        // hasAttribute(NS) 读回写前旧值/absent——custom-elements reactions
        // CSSStyleDeclaration.html actualValue 13F 根因（assert_attribute_log_entry
        // 的 actualValue = getAttributeNS(null,'style')）。whole-value op 在 per-prop
        // 之前时以其为基底（cssText 整体写覆盖此前 per-prop——`__zw_get_style_lw`
        // 同算法）；无 whole-value 时以视图文档 attr 为基底（快照同批 SetStyle 不入
        // 视图）。net 形恒 present（apply `set_attribute('style', merged)` 同形——
        // decl-block test4 removeProperty 尾 getAttribute('style') === '' 判官形）。
        // https://drafts.csswg.org/cssom-1/#update-style-attribute
        if attr.eq_ignore_ascii_case("style") {
            let mut base: Option<String> = None;
            let mut base_absent = false;
            let mut start = list.len();
            for (i, mt) in list.iter().enumerate().rev() {
                match mt {
                    DomMutation::SetAttr {
                        selector: s,
                        name: n,
                        value: v,
                    } if s == sel && n.eq_ignore_ascii_case("style") => {
                        base = Some(v.clone());
                        start = i + 1;
                        break;
                    }
                    DomMutation::RemoveAttr { selector: s, name: n } if s == sel && n.eq_ignore_ascii_case("style") => {
                        base_absent = true;
                        start = i + 1;
                        break;
                    }
                    _ => {}
                }
            }
            let per_prop: Vec<DomMutation> = list[start..]
                .iter()
                .filter(|mt| {
                    matches!(
                        mt,
                        DomMutation::SetStyle { selector: s, .. } | DomMutation::RemoveStyle { selector: s, .. }
                            if s == sel
                    )
                })
                .cloned()
                .collect();
            // absent 基底后无 per-prop 跟随 ⇒ 属性 absent（RemoveAttr 语义），落回
            // 旧路径 `Some(None)`，不得折成 present-empty。
            let has_opinion = base.is_some() || base_absent || !per_prop.is_empty();
            if has_opinion && !(base_absent && per_prop.is_empty()) {
                let mut cur = if base_absent {
                    String::new()
                } else if let Some(v) = base {
                    v
                } else {
                    // 锁序纪律（同下方既有回落）：不得持 m 锁进 with_query_view_doc。
                    drop(list);
                    with_query_view_doc(html, m, |doc, _| {
                        find_by_selector(doc, sel)
                            .and_then(|n| doc.get_attribute(n, attr))
                            .unwrap_or_default()
                    })
                };
                for mt in &per_prop {
                    match mt {
                        DomMutation::SetStyle { property, value, .. } => {
                            cur = merge_style_property(&cur, property, value);
                        }
                        DomMutation::RemoveStyle { property, .. } => {
                            cur = remove_style_property(&cur, property);
                        }
                        _ => {}
                    }
                }
                Some(cur)
            } else if let Some(ov) = sel_attr_override(&list, sel, attr) {
                ov
            } else {
                drop(list);
                with_query_view_doc(html, m, |doc, _| {
                    find_by_selector(doc, sel).and_then(|n| doc.get_attribute(n, attr))
                })
            }
        } else if let Some(ov) = sel_attr_override(&list, sel, attr) {
            ov
        } else {
            drop(list);
            with_query_view_doc(html, m, |doc, _| {
                find_by_selector(doc, sel).and_then(|n| doc.get_attribute(n, attr))
            })
        }
    };
    ATTR_LW_MEMO.with(|slot| {
        let mut guard = slot.borrow_mut();
        let stale = guard.as_ref().map(|(k, _)| !key_fresh(k)).unwrap_or(true);
        if stale {
            **guard = Some((
                (Arc::clone(html), Arc::clone(m), count, drain_gen, view_gen),
                std::collections::HashMap::new(),
            ));
        }
        guard
            .as_mut()
            .expect("entry ensured")
            .1
            .entry(sel.to_string())
            .or_default()
            .insert(attr.to_string(), resolved.clone());
    });
    resolved
}

// `__zw_get_tag_handle` 的增量 handle→tag 备忘（t8c，TAG_MEMO 的 handle 对偶）：
// get trap 每属性读经 shim `_realTag` 打本查询，底源 `query_tag_from_mutations`
// 全队列逆序线性扫——队列随结构操作只增 ⇒ 每次 O(len)，append/remove 循环 O(n²)
//（沙箱实测 200 append 触发 44 万次查询、占 831ms/1098ms）。sel 侧 R-baidu3 已
// O(1) 化而 handle 侧漏改，本备忘补齐对称。
// 键 = (mutations epoch Arc, drain 代际, 注册代际)——tag 是**队列纯函数**（不依赖
// 快照视图，无 view_gen）；同键下队列只追加 ⇒ 水位 `scanned` 增量扫 [scanned,
// count)，CreateElement/NS 正序 insert 覆写与逆序首中同为 latest-wins。drain（代际
// 递增，队列清空）或换 epoch → 全量重建。reg_epoch 项非 ABA 必需（本图持强 Arc
// 克隆，身份比较无地址复用暴露；handle 又线程本地单调不复用，陈旧条目不可达），
// 取其键族一致（视图缓存键族同构，见 [`MUT_DRAIN_GEN`] 注）+ 按注册重置封顶陈旧
// 图跨注册存续——PR #94 复核订正。epoch 内**就地截断**（不 bump 代际的清队站点）
// 由水位守卫兜底：队列
// 长度回缩到水位之下 ⇒ 旧水位非法，全量重建（PR #94 审查 D1：webview load_html 曾
// 就地 clear 不 bump，键失明致换页后 detached tagName 恒猜 DIV——该站点已改走
// clear+bump 范式）。守卫覆盖「截断后、静默重长跨旧水位之前」的查询主形；截断后
// 不查询即重长跨水位的残余窗不可由长度检测，依赖 clear+bump 范式（非配对截断即
// 清队站点自身 bug，见 [`MUT_DRAIN_GEN`] 不变式）。
thread_local! {
    static HANDLE_TAG_MEMO: std::cell::RefCell<
        TlsMemo<(
            (Arc<std::sync::Mutex<Vec<DomMutation>>>, usize, usize, usize),
            std::collections::HashMap<String, String>,
        )>,
    > = const { std::cell::RefCell::new(std::mem::ManuallyDrop::new(None)) };
}

/// [`HANDLE_TAG_MEMO`] 查询：队列源命中返 `Some(tag)`；`None` = 当前队列无此
/// handle 的 create 记录（调用方走 history/R100 回落，语义同直查）。
fn handle_tag_from_memo(m: &Arc<std::sync::Mutex<Vec<DomMutation>>>, handle: &str) -> Option<String> {
    let count = m.lock().unwrap_or_else(|e| e.into_inner()).len();
    let drain_gen = MUT_DRAIN_GEN.load(std::sync::atomic::Ordering::Relaxed);
    let reg_epoch = REG_EPOCH.load(std::sync::atomic::Ordering::Relaxed);
    HANDLE_TAG_MEMO.with(|slot| {
        let mut guard = slot.borrow_mut();
        let mut valid = guard
            .as_ref()
            .is_some_and(|(k, _)| Arc::ptr_eq(&k.0, m) && k.1 == drain_gen && k.2 == reg_epoch);
        if valid {
            // 就地截断检测：不 bump 代际的清队使队列回缩到水位之下，旧增量水位
            // 对新队列失明（新 create 记录落在旧水位之下永不入图）——全量重建。
            if count < guard.as_ref().expect("memo ensured").0.3 {
                valid = false;
            }
        }
        if !valid {
            **guard = Some((
                (Arc::clone(m), drain_gen, reg_epoch, 0),
                std::collections::HashMap::new(),
            ));
        }
        let entry = guard.as_mut().expect("memo ensured");
        if entry.0.3 < count {
            let queue = m.lock().unwrap_or_else(|e| e.into_inner());
            // R342 竞窗同类防御：水位与队列长度取 min（旁路清零不越界）。
            let scanned = entry.0.3.min(queue.len());
            for rec in &queue[scanned..] {
                match rec {
                    DomMutation::CreateElement { handle: h, tag } => {
                        entry.1.insert(h.clone(), tag.clone());
                    }
                    DomMutation::CreateElementNS {
                        handle: h,
                        qualified_name,
                        ..
                    } => {
                        entry.1.insert(h.clone(), qualified_name.clone());
                    }
                    _ => {}
                }
            }
            entry.0.3 = queue.len();
        }
        entry.1.get(handle).cloned()
    })
}

/// t8c（[`HANDLE_TAG_MEMO`] 泛化）：handle 域 latest-wins 读状态的增量索引——text /
/// innerHTML / 属性值·存在性 / 属性名序。此前对应读回调每次全队列逆序/正序扫（gethtml
/// 语料实证：每子测试约 75 次 native 读 × O(队列长) → 页面级 O(n²)，4,500 子测试页在
/// 240s 预算内只跑到 ~2,300 行）。索引懒同步增量扫：每条 mutation 至多被扫一次，单读
/// O(1)；验证键（Arc 身份 + drain 代际 + 注册代际 + 水位回缩检测）与 [`HANDLE_TAG_MEMO`]
/// 同款。
#[derive(Default)]
struct HandleStateIndex {
    /// handle → 最新 text（CreateTextNode / CreateComment / CreateProcessingInstruction /
    /// SetTextOnHandle，latest-wins）。
    text: std::collections::HashMap<String, String>,
    /// handle → 最新 tag（CreateElement / CreateElementNS——历史层 tag 读的索引对偶，
    /// 当前层 tag 读走 [`HANDLE_TAG_MEMO`]）。
    tag: std::collections::HashMap<String, String>,
    /// handle → 最新 innerHTML 候选（SetInnerHtmlOnHandle + 上行 4 个 text arm——
    /// `query_inner_html_from_mutations` 的同构集合：该扫描不区分记录种类，最新任一命中）。
    inner_html: std::collections::HashMap<String, String>,
    /// handle → (name → Some(值) | None = 已移除 tombstone)。latest-wins。
    attrs: std::collections::HashMap<String, std::collections::HashMap<String, Option<String>>>,
    /// handle → 属性名首现序（`attribute_names_from_mutations` 顺序语义：Remove 即从
    /// 序列摘除，重设按新名尾追加——正序 replay 等价）。
    attr_order: std::collections::HashMap<String, Vec<String>>,
    /// handle → 累积 inline style（`__zw_get_style_lw_handle` 投影：[`style_from_mutations_lw`]
    /// 正序 replay 的增量对偶——同 merge/remove 折叠函数跨调用持版，语义逐构造恒等；
    /// 缺席 = 无 style-affecting 记录，空串 = 有记录净空）。
    styles: std::collections::HashMap<String, String>,
}

impl HandleStateIndex {
    fn apply(&mut self, m: &DomMutation) {
        match m {
            DomMutation::CreateTextNode { handle, text }
            | DomMutation::CreateComment { handle, text }
            | DomMutation::CreateProcessingInstruction { handle, data: text, .. }
            | DomMutation::SetTextOnHandle { handle, text } => {
                self.text.insert(handle.clone(), text.clone());
                self.inner_html.insert(handle.clone(), text.clone());
            }
            DomMutation::CreateElement { handle, tag } => {
                self.tag.insert(handle.clone(), tag.clone());
            }
            DomMutation::CreateElementNS {
                handle, qualified_name, ..
            } => {
                self.tag.insert(handle.clone(), qualified_name.clone());
            }
            DomMutation::SetInnerHtmlOnHandle { handle, html } => {
                self.inner_html.insert(handle.clone(), html.clone());
            }
            DomMutation::SetAttrOnHandle { handle, name, value } => {
                self.attrs
                    .entry(handle.clone())
                    .or_default()
                    .insert(name.clone(), Some(value.clone()));
                let order = self.attr_order.entry(handle.clone()).or_default();
                if !order.iter().any(|n| n == name) {
                    order.push(name.clone());
                }
                // style 投影整体覆盖（`el.style.cssText=` / `setAttribute('style')`——
                // cssom-1 update-style-attribute 可见面对偶，与 replay 臂同语义）。
                if name.eq_ignore_ascii_case("style") {
                    self.styles.insert(handle.clone(), value.clone());
                }
            }
            DomMutation::RemoveAttrOnHandle { handle, name } => {
                // tombstone 必须落图（原扫描语义：Remove 是一等记录——同批无前序
                // Set 时依旧即时 absent，覆盖「Set 在已 drain 历史」的形态）。
                self.attrs.entry(handle.clone()).or_default().insert(name.clone(), None);
                if let Some(order) = self.attr_order.get_mut(handle) {
                    order.retain(|n| n != name);
                }
                // style 投影移除 entry（`removeAttribute('style')` → absent——刀k198
                // 读面 styles entry 存在即 present，空串 entry 会被判 present-empty）。
                if name.eq_ignore_ascii_case("style") {
                    self.styles.remove(handle);
                }
            }
            DomMutation::SetStyleOnHandle {
                handle,
                property,
                value,
            } => {
                // r2320 折叠 + merge 同 [`style_from_mutations_lw`] SetStyle 臂同形
                //（折叠在此处一次完成，读侧零解析）。
                let folded =
                    zero_css_parser::values::fold_decl_specified(property, value).unwrap_or_else(|| value.clone());
                let cur = self.styles.entry(handle.clone()).or_default();
                *cur = merge_style_property(cur.as_str(), property, &folded);
            }
            DomMutation::RemoveStyleOnHandle { handle, property } => {
                let cur = self.styles.entry(handle.clone()).or_default();
                *cur = remove_style_property(cur.as_str(), property);
            }
            _ => {}
        }
    }
}

thread_local! {
    /// 共享队列（当前批）的 [`HandleStateIndex`] memo。键 (mut Arc, drain 代际,
    /// 注册代际, 已扫水位)——语义同 [`HANDLE_TAG_MEMO`]。
    static HANDLE_STATE_MEMO: std::cell::RefCell<
        TlsMemo<(
            (Arc<std::sync::Mutex<Vec<DomMutation>>>, usize, usize, usize),
            HandleStateIndex,
        )>,
    > = const { std::cell::RefCell::new(std::mem::ManuallyDrop::new(None)) };
    /// 线程本地已应用历史 [`MUTATION_HISTORY`] 的 [`HandleStateIndex`] memo，
    /// 键为已扫水位（历史只 append / 导航 clear——clear 站点同步置 None 失效）。
    static HISTORY_STATE_MEMO: std::cell::RefCell<TlsMemo<(usize, HandleStateIndex)>> =
        const { std::cell::RefCell::new(std::mem::ManuallyDrop::new(None)) };
}

/// 共享队列 memo 校验 + 增量同步（同 [`handle_tag_from_memo`] 的代际/回缩防御），
/// 返回调用方的索引读取结果。调用方读图即 clone 返回，不跨调用持借用。
fn with_shared_state_index<R>(
    m: &Arc<std::sync::Mutex<Vec<DomMutation>>>,
    read: impl FnOnce(&HandleStateIndex) -> R,
) -> R {
    let count = m.lock().unwrap_or_else(|e| e.into_inner()).len();
    let drain_gen = MUT_DRAIN_GEN.load(std::sync::atomic::Ordering::Relaxed);
    let reg_epoch = REG_EPOCH.load(std::sync::atomic::Ordering::Relaxed);
    HANDLE_STATE_MEMO.with(|slot| {
        let mut guard = slot.borrow_mut();
        let mut valid = guard
            .as_ref()
            .is_some_and(|(k, _)| Arc::ptr_eq(&k.0, m) && k.1 == drain_gen && k.2 == reg_epoch);
        if valid {
            // 就地截断检测：同 [`HANDLE_TAG_MEMO`]——不 bump 代际的清队使队列回缩到
            // 水位之下，旧增量水位对新队列失明，全量重建。
            if count < guard.as_ref().expect("memo ensured").0.3 {
                valid = false;
            }
        }
        if !valid {
            **guard = Some(((Arc::clone(m), drain_gen, reg_epoch, 0), HandleStateIndex::default()));
        }
        let entry = guard.as_mut().expect("memo ensured");
        if entry.0.3 < count {
            let queue = m.lock().unwrap_or_else(|e| e.into_inner());
            // R342 竞窗同类防御：水位与队列长度取 min（旁路清零不越界）。
            let scanned = entry.0.3.min(queue.len());
            for rec in &queue[scanned..] {
                entry.1.apply(rec);
            }
            entry.0.3 = queue.len();
        }
        read(&entry.1)
    })
}

/// 历史 memo 校验 + 增量同步（水位只增；导航 clear 由 [`clear_mutation_history`] 置
/// None 失效，水位 ≤ len 作回缩兜底）。
fn with_history_state_index<R>(read: impl FnOnce(&HandleStateIndex) -> R) -> R {
    let count = MUTATION_HISTORY.with(|h| h.borrow().len());
    HISTORY_STATE_MEMO.with(|slot| {
        let mut guard = slot.borrow_mut();
        if !guard.as_ref().is_some_and(|(wm, _)| *wm <= count) {
            **guard = Some((0, HandleStateIndex::default()));
        }
        let entry = guard.as_mut().expect("memo ensured");
        if entry.0 < count {
            let scanned = entry.0;
            MUTATION_HISTORY.with(|h| {
                let hist = h.borrow();
                for rec in hist[scanned.min(hist.len())..].iter() {
                    entry.1.apply(rec);
                }
            });
            entry.0 = count;
        }
        read(&entry.1)
    })
}

/// 当前批 handle text 读（索引版 [`query_text_from_mutations`]）。Some = 批内该
/// handle 有 text 族记录（值可能空串）；None = 无记录（调用方走历史/快照回落）。
fn shared_state_text(m: &Arc<std::sync::Mutex<Vec<DomMutation>>>, handle: &str) -> Option<String> {
    with_shared_state_index(m, |idx| idx.text.get(handle).cloned())
}

/// 当前批 handle tag 读（索引版 [`query_tag_from_mutations`] 的历史层对偶）。
fn history_state_tag(handle: &str) -> String {
    with_history_state_index(|idx| idx.tag.get(handle).cloned().unwrap_or_default())
}

/// 历史层 handle text 读（索引版 [`query_text_from_mutations`] 的历史半边）。
fn history_state_text(handle: &str) -> Option<String> {
    with_history_state_index(|idx| idx.text.get(handle).cloned())
}

/// 当前批 handle innerHTML 读（索引版 [`query_inner_html_from_mutations`]）。
fn shared_state_inner_html(m: &Arc<std::sync::Mutex<Vec<DomMutation>>>, handle: &str) -> Option<String> {
    with_shared_state_index(m, |idx| idx.inner_html.get(handle).cloned())
}

/// 当前批 handle 属性读。Some(Some(值)) = 设值 / Some(None) = 已移除 / None = 无记录
///（层间回落判定同 [`attr_value_from_mutations_opt`] 的 Option 语义）。
fn shared_state_attr(m: &Arc<std::sync::Mutex<Vec<DomMutation>>>, handle: &str, name: &str) -> Option<Option<String>> {
    with_shared_state_index(m, |idx| {
        // 刀k198：style 属性读投影（cssom-1 update-style-attribute 同步可见面对偶）
        // ——per-prop 变更只落 [`HandleStateIndex.styles`] 投影不落 attrs tombstone，
        // 读侧不投影则 handle 元素 getAttribute(NS)/hasAttribute(NS) 恒回写前值/absent
        // （custom-elements reactions CSSStyleDeclaration.html actualValue 13F 根因）。
        // styles entry 存在即权面（apply 按队列序 chronologically 折叠整体值覆盖与
        // per-prop，净文含 '' present-empty——css-style-attr-decl-block test4
        // removeProperty 尾 `getAttribute('style') === ''` 判官形）；absent 语义由
        // attrs tombstone 承担（`removeAttribute('style')` 的 apply 臂移除 entry，
        // 读面回落 attrs None）。无 entry 才落整体值面（现批无 style 轨迹）。
        // https://drafts.csswg.org/cssom-1/#update-style-attribute
        if name.eq_ignore_ascii_case("style")
            && let Some(text) = idx.styles.get(handle)
        {
            return Some(Some(text.clone()));
        }
        idx.attrs.get(handle).and_then(|names| names.get(name).cloned())
    })
}

/// 当前批 handle raw 属性读（style 不投影——`__zw_get_attr_handle_raw` 契约面，
/// 编辑引擎 `_zwVaSetStyleProp` 写核验专用；语义＝刀k198 前 [`shared_state_attr`]）。
fn shared_state_attr_raw(
    m: &Arc<std::sync::Mutex<Vec<DomMutation>>>,
    handle: &str,
    name: &str,
) -> Option<Option<String>> {
    with_shared_state_index(m, |idx| {
        idx.attrs.get(handle).and_then(|names| names.get(name).cloned())
    })
}

/// 当前批 handle inline style 读（索引投影版 [`style_from_mutations_lw`]）。空串 =
/// 无 style-affecting 记录或净空——与全扫 replay 返回值恒等（等价性由
/// `handle_state_style_projection_tests` 钉测：随机 op 序列任意前缀逐案全等）。
fn shared_state_style(m: &Arc<std::sync::Mutex<Vec<DomMutation>>>, handle: &str) -> String {
    with_shared_state_index(m, |idx| idx.styles.get(handle).cloned().unwrap_or_default())
}

/// 历史层 handle 属性读（同 [`shared_state_attr`] 语义）。
fn history_state_attr(handle: &str, name: &str) -> Option<Option<String>> {
    with_history_state_index(|idx| idx.attrs.get(handle).and_then(|names| names.get(name).cloned()))
}

// __zw_query_all_tagged 的 payload 单条目缓存（R-baidu3）：(dom_arc, mut_arc, count,
// drain_gen, view_gen, sel) → payload。视图键恒等式同 QueryViewEntry（epoch Arc 身份 + 队列长度
// + drain 代际唯一决定视图输入——drain 后重长到同 count 内容可不同，缺 drain_gen 会
// 命中 pre-drain 条目）；sel 或视图变化即换条目。jQuery/Sizzle 每事件多次
// getElementsByTagName('*')，同视图重枚举免 O(匹配数) 的重复 sel+tag 构建。
thread_local! {
    static TAGGED_ALL_CACHE: std::cell::RefCell<
        TlsMemo<((Arc<std::sync::Mutex<String>>, Arc<std::sync::Mutex<Vec<DomMutation>>>, usize, usize, usize, String), String)>,
    > = const { std::cell::RefCell::new(std::mem::ManuallyDrop::new(None)) };
}

// __zw_get_ns 的 sel→ns 备忘（R-baidu3）：键 = 视图输入（dom_html Arc、mutations Arc、
// count、drain_gen、view_gen）——与 TAG_MEMO 同族。pending 视图重放的新增元素（IAH
// 插入的 SVG/MathML）namespace 由视图文档权威提供；只按 epoch 键会命中「快照谱系」
// 或跨 pending 复用错误 HTML ns。风暴路径：proxy getPrototypeOf 每元素属性读触发 ns
// 查询，仍由该备忘 O(1) 服务。键存 Arc 克隆（ABA 免疫）。
thread_local! {
    static NS_MEMO: std::cell::RefCell<TlsMemo<((Arc<std::sync::Mutex<String>>, Arc<std::sync::Mutex<Vec<DomMutation>>>, usize, usize, usize), std::collections::HashMap<String, String>)>> =
        const { std::cell::RefCell::new(std::mem::ManuallyDrop::new(None)) };
}

#[cfg(test)]
mod handle_tag_memo_tests {
    use super::*;

    /// t8c 主钉：增量水位——队列增长只扫新增区间，既有条目保持；latest-wins
    ///（同 handle 二次 create 覆写，与逆序首中语义一致）；CreateElementNS 记录
    /// qualified_name 原样；drain（代际递增 + 队列清空）全量重置。
    #[test]
    fn memo_incremental_watermark_latest_wins_and_drain_reset() {
        let m: Arc<std::sync::Mutex<Vec<DomMutation>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
        // 空队列：miss（历史/反查回落由调用方处理）。
        assert_eq!(handle_tag_from_memo(&m, "__h1"), None);
        // 追加 create → 命中。
        m.lock().unwrap().push(DomMutation::CreateElement {
            handle: "__h1".into(),
            tag: "span".into(),
        });
        assert_eq!(handle_tag_from_memo(&m, "__h1").as_deref(), Some("span"));
        // 再追加新 handle → 增量扫命中新条目，旧条目经水位保持（不重扫全队列）。
        m.lock().unwrap().push(DomMutation::CreateElement {
            handle: "__h2".into(),
            tag: "div".into(),
        });
        assert_eq!(handle_tag_from_memo(&m, "__h2").as_deref(), Some("div"));
        assert_eq!(handle_tag_from_memo(&m, "__h1").as_deref(), Some("span"));
        // 未记录 handle → miss（≠ 空串，区分回落链）。
        assert_eq!(handle_tag_from_memo(&m, "__nope"), None);
        // NS 记录：qualified_name 原样（含 prefix）。
        m.lock().unwrap().push(DomMutation::CreateElementNS {
            handle: "__h3".into(),
            namespace: "http://www.w3.org/1999/xhtml".into(),
            qualified_name: "p:l".into(),
        });
        assert_eq!(handle_tag_from_memo(&m, "__h3").as_deref(), Some("p:l"));
        // 同 handle 重复 create：正序覆写 = latest-wins。
        m.lock().unwrap().push(DomMutation::CreateElement {
            handle: "__h1".into(),
            tag: "em".into(),
        });
        assert_eq!(handle_tag_from_memo(&m, "__h1").as_deref(), Some("em"));
        // drain：代际递增 + 队列清空 → 备忘全量重置（miss → 调用方走历史回落）。
        MUT_DRAIN_GEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        m.lock().unwrap().clear();
        assert_eq!(handle_tag_from_memo(&m, "__h1"), None);
        assert_eq!(handle_tag_from_memo(&m, "__h2"), None);
        // 重置后新 epoch 重新增量积累。
        m.lock().unwrap().push(DomMutation::CreateElement {
            handle: "__h4".into(),
            tag: "section".into(),
        });
        assert_eq!(handle_tag_from_memo(&m, "__h4").as_deref(), Some("section"));
    }

    /// PR #94 审查 D1 钉：**就地截断**（清队不 bump 代际——webview load_html 历史
    /// 形态）下水位守卫必须全量重建。修复前：键 (Arc, drain_gen) 不变、水位残留，
    /// 新队列 create 记录落在旧水位之下永不入图 → miss → 调用方回落链（换页后同点
    /// 被清）→ shim 恒猜 DIV。修复后：count 回缩到水位之下 → 重建 → 新页 tag 正确。
    #[test]
    fn memo_in_place_truncation_rebuilds_without_drain_bump() {
        let m: Arc<std::sync::Mutex<Vec<DomMutation>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
        // 旧页：积累两个记录，水位 = 2。
        for (h, t) in [("__h1", "span"), ("__h2", "div")] {
            m.lock().unwrap().push(DomMutation::CreateElement {
                handle: h.into(),
                tag: t.into(),
            });
            assert_eq!(handle_tag_from_memo(&m, h).as_deref(), Some(t));
        }
        // 换页（D1 形态）：就地 clear，**不 bump** MUT_DRAIN_GEN，同注册窗口。
        m.lock().unwrap().clear();
        // 新页首个 create：必须经水位回缩守卫重建后命中（修复前 miss → None）。
        m.lock().unwrap().push(DomMutation::CreateElement {
            handle: "__new1".into(),
            tag: "section".into(),
        });
        assert_eq!(
            handle_tag_from_memo(&m, "__new1").as_deref(),
            Some("section"),
            "t8c D1：就地截断不 bump 代际，新页 create 必须仍可解析（水位守卫重建）"
        );
        // 旧页条目不得跨截断存活（其记录已不在队列，陈旧图服务即串 tag 面）。
        assert_eq!(handle_tag_from_memo(&m, "__h1"), None);
        assert_eq!(handle_tag_from_memo(&m, "__h2"), None);
    }

    /// t8c 泛化：handle 状态索引（text / innerHTML / attr 值·存在性·名序）的
    /// latest-wins 与层间 Option 语义。
    #[test]
    fn handle_state_memo_latest_wins_layers() {
        let m: Arc<std::sync::Mutex<Vec<DomMutation>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
        // 空队列：全 miss（区分回落链）。
        assert_eq!(shared_state_text(&m, "__t1"), None);
        assert_eq!(shared_state_inner_html(&m, "__t1"), None);
        assert_eq!(shared_state_attr(&m, "__h1", "id"), None);
        // text 族：CreateTextNode 记录 latest-wins，innerHTML 候选同源（扫描同构集合）。
        m.lock().unwrap().push(DomMutation::CreateTextNode {
            handle: "__t1".into(),
            text: "abc".into(),
        });
        assert_eq!(shared_state_text(&m, "__t1").as_deref(), Some("abc"));
        assert_eq!(shared_state_inner_html(&m, "__t1").as_deref(), Some("abc"));
        // 同 handle 重复记录：后写覆盖。
        m.lock().unwrap().push(DomMutation::SetTextOnHandle {
            handle: "__t1".into(),
            text: "xy".into(),
        });
        assert_eq!(shared_state_text(&m, "__t1").as_deref(), Some("xy"));
        // 元素 handle 的 innerHTML 独立记录：text 读仍 miss（面分离）。
        m.lock().unwrap().push(DomMutation::SetInnerHtmlOnHandle {
            handle: "__h1".into(),
            html: "<b>x</b>".into(),
        });
        assert_eq!(shared_state_inner_html(&m, "__h1").as_deref(), Some("<b>x</b>"));
        assert_eq!(shared_state_text(&m, "__h1"), None);
        // 属性：设值 / 追加名序 / 真移除 tombstone。
        m.lock().unwrap().push(DomMutation::SetAttrOnHandle {
            handle: "__h2".into(),
            name: "id".into(),
            value: "a".into(),
        });
        m.lock().unwrap().push(DomMutation::SetAttrOnHandle {
            handle: "__h2".into(),
            name: "class".into(),
            value: "c".into(),
        });
        assert_eq!(shared_state_attr(&m, "__h2", "id"), Some(Some("a".into())));
        assert_eq!(shared_state_attr(&m, "__h2", "class"), Some(Some("c".into())));
        assert_eq!(shared_state_attr(&m, "__h2", "data-x"), None);
        // 名序 = 首现序（attribute_names_from_mutations 语义）。
        m.lock().unwrap().push(DomMutation::RemoveAttrOnHandle {
            handle: "__h2".into(),
            name: "id".into(),
        });
        assert_eq!(shared_state_attr(&m, "__h2", "id"), Some(None));
        // 重设同名：名序尾追加（原序列已摘除）。
        m.lock().unwrap().push(DomMutation::SetAttrOnHandle {
            handle: "__h2".into(),
            name: "id".into(),
            value: "b".into(),
        });
        assert_eq!(shared_state_attr(&m, "__h2", "id"), Some(Some("b".into())));
        // 增量水位：后追加记录即时可见（不重扫全队列的行为等价面）。
        m.lock().unwrap().push(DomMutation::SetAttrOnHandle {
            handle: "__h2".into(),
            name: "class".into(),
            value: "late".into(),
        });
        assert_eq!(shared_state_attr(&m, "__h2", "class"), Some(Some("late".into())));
    }

    /// 刀k198：style 属性读投影的 presence 语义（[`shared_state_attr`] styles
    /// entry 权面）——per-prop 折叠净文（含 `''` present-empty）即属性当前值，
    /// absent 仅由 `removeAttribute('style')` 的 attrs tombstone 承担。判官形取
    /// css-style-attr-decl-block test4（SetAttr 后 per-prop 全删读回 `''`，
    /// 非旧整体值）与 reactions actualValue（removeProperty 后读 absent 链）。
    #[test]
    fn handle_state_style_attr_projection_presence() {
        let m: Arc<std::sync::Mutex<Vec<DomMutation>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
        // 纯 per-prop 写：无 style attr 基底 → 属性 present 带折叠文。
        m.lock().unwrap().push(DomMutation::SetStyleOnHandle {
            handle: "__s1".into(),
            property: "color".into(),
            value: "red".into(),
        });
        let want = merge_style_property("", "color", "red");
        assert_eq!(shared_state_attr(&m, "__s1", "style"), Some(Some(want.clone())));
        assert_eq!(shared_state_style(&m, "__s1"), want);
        // per-prop 全删净空：entry 仍在 ⇒ present-empty（非 attrs 旧值回落）。
        m.lock().unwrap().push(DomMutation::RemoveStyleOnHandle {
            handle: "__s1".into(),
            property: "color".into(),
        });
        assert_eq!(shared_state_attr(&m, "__s1", "style"), Some(Some(String::new())));
        assert_eq!(shared_state_style(&m, "__s1"), "");
        // removeAttribute('style')：entry 移除 + attrs tombstone ⇒ absent。
        m.lock().unwrap().push(DomMutation::RemoveAttrOnHandle {
            handle: "__s1".into(),
            name: "style".into(),
        });
        assert_eq!(shared_state_attr(&m, "__s1", "style"), Some(None));
        assert_eq!(shared_state_style(&m, "__s1"), "");
        // absent 后重写：entry 重建 ⇒ present（`style_from_mutations_lw` 同序折叠）。
        m.lock().unwrap().push(DomMutation::SetStyleOnHandle {
            handle: "__s1".into(),
            property: "margin".into(),
            value: "1px".into(),
        });
        let want2 = merge_style_property("", "margin", "1px");
        assert_eq!(shared_state_attr(&m, "__s1", "style"), Some(Some(want2.clone())));
        assert_eq!(style_from_mutations_lw(&m.lock().unwrap(), "__s1"), want2);
        // test4 margin 臂形：整体值写后 per-prop 全删 ⇒ 读回 `''`（非旧整体值）。
        m.lock().unwrap().push(DomMutation::SetAttrOnHandle {
            handle: "__s2".into(),
            name: "style".into(),
            value: "z-index: 42;".into(),
        });
        assert_eq!(
            shared_state_attr(&m, "__s2", "style"),
            Some(Some("z-index: 42;".into()))
        );
        m.lock().unwrap().push(DomMutation::RemoveStyleOnHandle {
            handle: "__s2".into(),
            property: "z-index".into(),
        });
        assert_eq!(shared_state_attr(&m, "__s2", "style"), Some(Some(String::new())));
        assert_eq!(style_from_mutations_lw(&m.lock().unwrap(), "__s2"), "");
        // 非 style 名不受投影影响（id tombstone 链原语义）。
        m.lock().unwrap().push(DomMutation::SetAttrOnHandle {
            handle: "__s2".into(),
            name: "id".into(),
            value: "a".into(),
        });
        assert_eq!(shared_state_attr(&m, "__s2", "id"), Some(Some("a".into())));
    }

    /// t8c 泛化：就地截断（清队不 bump 代际）下状态 memo 全量重建——旧页属性面
    /// 不得跨截断存活（同 [`memo_in_place_truncation_rebuilds_without_drain_bump`]）。
    #[test]
    fn handle_state_memo_in_place_truncation_rebuilds() {
        let m: Arc<std::sync::Mutex<Vec<DomMutation>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
        m.lock().unwrap().push(DomMutation::SetAttrOnHandle {
            handle: "__h1".into(),
            name: "data-seq".into(),
            value: "1".into(),
        });
        assert_eq!(shared_state_attr(&m, "__h1", "data-seq"), Some(Some("1".into())));
        // 换页就地 clear（webview load_html 历史形态，不 bump 代际）。
        m.lock().unwrap().clear();
        assert_eq!(shared_state_attr(&m, "__h1", "data-seq"), None);
        // 新页重积累：同名属性新值可读。
        m.lock().unwrap().push(DomMutation::SetAttrOnHandle {
            handle: "__h1".into(),
            name: "data-seq".into(),
            value: "2".into(),
        });
        assert_eq!(shared_state_attr(&m, "__h1", "data-seq"), Some(Some("2".into())));
    }

    /// t8c 泛化：历史层（MUTATION_HISTORY）状态索引——append 后可读、clear 后失效。
    #[test]
    fn handle_state_history_layer_append_and_clear() {
        clear_mutation_history();
        append_mutation_history(&[DomMutation::CreateTextNode {
            handle: "__ht".into(),
            text: "hist".into(),
        }]);
        assert_eq!(history_state_text("__ht").as_deref(), Some("hist"));
        // 层间语义：历史层记录经同一 Option 形态暴露。
        append_mutation_history(&[DomMutation::SetAttrOnHandle {
            handle: "__hh".into(),
            name: "data-seq".into(),
            value: "9".into(),
        }]);
        assert_eq!(history_state_attr("__hh", "data-seq"), Some(Some("9".into())));
        assert_eq!(history_state_attr("__hh", "absent"), None);
        // 导航 clear：历史清空且 memo 显式失效（重长跨旧水位的窗口不服务陈旧图）。
        clear_mutation_history();
        assert_eq!(history_state_text("__ht"), None);
        assert_eq!(history_state_attr("__hh", "data-seq"), None);
    }
}

#[cfg(test)]
mod query_reparse_tests {
    use super::*;

    /// 预算内：miss 一律重解析（零语义变化——常规页面永不触达预算）。
    #[test]
    fn budget_not_tripped_allows_every_reparse() {
        let t0 = std::time::Instant::now();
        let mut g = QueryReparseGuard::new(t0);
        assert_eq!(g.decide(t0), ReparseDecision::Parse);
        g.record(t0 + Duration::from_millis(5), Duration::from_millis(5));
        // 每轮 miss → parse(5ms) × 100 = 累计 500ms < 1200ms 预算，全部放行。
        for i in 1..=100 {
            let now = t0 + Duration::from_millis(5 + i * 10);
            assert_eq!(g.decide(now), ReparseDecision::Parse);
            g.record(now, Duration::from_millis(5));
        }
    }

    /// 预算耗尽：进入指数退避——退避内服务过期快照，到期放行一次刷新并加倍退避。
    #[test]
    fn budget_exhausted_escalates_backoff_with_periodic_refresh() {
        let t0 = std::time::Instant::now();
        let mut g = QueryReparseGuard::new(t0);
        // 打满预算（单窗口 1200ms）。直设 window_spent 而非 record(BUDGET)——
        // t-p126 S1 起大成本记录会同步抬退避下限（见 backoff_floors_to_last_parse_cost），
        // 该语义由专项测试覆盖，此处只验证倍增序列。
        g.window_spent = QUERY_REPARSE_BUDGET;
        // 预算刚好耗尽后的首次 miss：退避尚未设置（0）→ 立即放行一次刷新，退避升至 START。
        assert_eq!(g.decide(t0 + Duration::from_millis(2)), ReparseDecision::Parse);
        g.record(t0 + Duration::from_millis(2), Duration::ZERO);
        assert_eq!(g.backoff, QUERY_REPARSE_BACKOFF_START);
        // 退避窗口内 → 过期快照。
        assert_eq!(g.decide(t0 + Duration::from_millis(60)), ReparseDecision::Stale);
        // 退避到期 → 放行刷新，退避翻倍。
        assert_eq!(g.decide(t0 + Duration::from_millis(105)), ReparseDecision::Parse);
        g.record(t0 + Duration::from_millis(105), Duration::ZERO);
        assert_eq!(g.backoff, QUERY_REPARSE_BACKOFF_START * 2);
        assert_eq!(g.decide(t0 + Duration::from_millis(250)), ReparseDecision::Stale);
        assert_eq!(g.decide(t0 + Duration::from_millis(310)), ReparseDecision::Parse);
        g.record(t0 + Duration::from_millis(310), Duration::ZERO);
        assert_eq!(g.backoff, QUERY_REPARSE_BACKOFF_START * 4);
        // 同一窗口内（<5s）继续：退避到期逐次放行并翻倍，直至封顶
        //（4s 封顶由 backoff_floors_to_last_parse_cost 覆盖——纯倍增序列触及
        // 4s 需越出 5s 窗口）。
        assert_eq!(g.decide(t0 + Duration::from_millis(560)), ReparseDecision::Stale);
        assert_eq!(g.decide(t0 + Duration::from_millis(810)), ReparseDecision::Parse);
        g.record(t0 + Duration::from_millis(810), Duration::ZERO);
        assert_eq!(g.backoff, QUERY_REPARSE_BACKOFF_START * 8);
        assert_eq!(g.decide(t0 + Duration::from_millis(1610)), ReparseDecision::Parse);
        g.record(t0 + Duration::from_millis(1610), Duration::ZERO);
        assert_eq!(g.backoff, QUERY_REPARSE_BACKOFF_START * 16);
        // 再翻倍至 3200ms（START*32）。4s 封顶在纯倍增序列里需再等 3.2s，先滚过
        // 5s 窗口——由 backoff_floors_to_last_parse_cost 经成本下限覆盖。
        assert_eq!(g.decide(t0 + Duration::from_millis(3220)), ReparseDecision::Parse);
        g.record(t0 + Duration::from_millis(3220), Duration::ZERO);
        assert_eq!(g.backoff, QUERY_REPARSE_BACKOFF_START * 32);
        // 封顶后（仍在窗口内）：退避未到期 → 过期快照。
        assert_eq!(g.decide(t0 + Duration::from_millis(4220)), ReparseDecision::Stale);
        // 窗口滚过（≥5s）：预算与退避复位 → 恢复正常重解析语义。
        assert_eq!(g.decide(t0 + Duration::from_millis(5230)), ReparseDecision::Parse);
        assert_eq!(g.window_spent, Duration::ZERO);
        assert_eq!(g.backoff, Duration::ZERO);
    }

    /// t-p126 S1：退避下限挂钩单次解析成本——大成本记录后 backoff ≥ cost
    /// （封顶 [`QUERY_REPARSE_BACKOFF_MAX`]）；零成本记录不改变 decide 的倍增序列
    /// （R-baidu2 语义保持，见 budget_exhausted_escalates_backoff_with_periodic_refresh）。
    #[test]
    fn backoff_floors_to_last_parse_cost() {
        let t0 = std::time::Instant::now();
        let mut g = QueryReparseGuard::new(t0);
        // 单次 3s 解析（github 软导航 3.6k 元素档）一击穿透 1200ms 预算。
        g.record(t0, Duration::from_secs(3));
        assert_eq!(g.backoff, Duration::from_secs(3));
        // 退避到期放行：decide 倍增 3s→6s，被 4s 封顶截断。
        assert_eq!(g.decide(t0 + Duration::from_secs(3)), ReparseDecision::Parse);
        assert_eq!(g.backoff, QUERY_REPARSE_BACKOFF_MAX);
        // 超大成本（9s）记录：下限抬到 9s 后同样被封顶截断。
        g.record(t0 + Duration::from_secs(3), Duration::from_secs(9));
        assert_eq!(g.backoff, QUERY_REPARSE_BACKOFF_MAX);
    }

    /// 滚动窗口：窗口滚过后预算与退避复位（风暴平息后自动恢复正常语义）。
    #[test]
    fn window_roll_resets_budget_and_backoff() {
        let t0 = std::time::Instant::now();
        let mut g = QueryReparseGuard::new(t0);
        // 直设 window_spent 打满预算（record(BUDGET) 会同步抬退避下限，见
        // budget_exhausted_escalates_backoff_with_periodic_refresh 处说明）。
        g.window_spent = QUERY_REPARSE_BUDGET;
        assert_eq!(g.decide(t0 + Duration::from_millis(2)), ReparseDecision::Parse);
        assert!(g.backoff >= QUERY_REPARSE_BACKOFF_START);
        // 窗口（5s）过期后的第一次 decide：spent/backoff 复位。
        assert_eq!(
            g.decide(t0 + QUERY_REPARSE_WINDOW + Duration::from_millis(10)),
            ReparseDecision::Parse
        );
        assert_eq!(g.window_spent, Duration::ZERO);
        assert_eq!(g.backoff, Duration::ZERO);
    }

    /// 集成路径：预算耗尽时 `with_query_doc` 服务过期文档（查询结果落后于最新 html），
    /// 退避到期后恢复刷新。操纵 QUERY_REPARSE thread_local 以确定性触达预算。
    #[test]
    fn with_query_doc_serves_stale_doc_while_budget_tripped() {
        let html_a = "<html><body><div id=\"a\"></div></body></html>";
        let html_b = "<html><body><div id=\"a\"></div><div id=\"b\"></div></body></html>";
        let count_divs = |doc: &zero_dom::Document| {
            // `query_all_selector_list_doc` 返回「唯一选择器 | 串」——div 数 = 段数。
            crate::js_dom_bridge::query_all_selector_list_doc(doc, "div")
                .split('|')
                .filter(|s| !s.is_empty())
                .count()
        };
        // 首查填充缓存（html_a）。
        let seen_a = with_query_doc(html_a, count_divs);
        assert_eq!(seen_a, 1);
        // 打满预算 + 刚解析过（backoff 窗口内）→ html_b 的查询服务 html_a 的旧文档。
        QUERY_REPARSE.with(|slot| {
            let mut g = slot.borrow_mut();
            let now = std::time::Instant::now();
            let guard = g.get_or_insert_with(|| QueryReparseGuard::new(now));
            guard.window_spent = QUERY_REPARSE_BUDGET;
            guard.last_parse = now;
            guard.backoff = QUERY_REPARSE_BACKOFF_MAX;
        });
        let seen_stale = with_query_doc(html_b, count_divs);
        assert_eq!(seen_stale, 1, "budget-tripped miss must serve the stale cached doc");
        // 退避到期 → 刷新到 html_b。
        QUERY_REPARSE.with(|slot| {
            if let Some(g) = slot.borrow_mut().as_mut() {
                g.backoff = Duration::ZERO;
            }
        });
        let seen_fresh = with_query_doc(html_b, count_divs);
        assert_eq!(seen_fresh, 2, "post-backoff miss must reparse to the fresh doc");
    }

    /// t-p126 S1 集成（返修 DEF-2 后语义）：stale 服务臂与 O(1)/chain 两臂同键
    /// 校验——view_gen bump（R358 就地换代 / webview 导航 sync，二者同签名）后
    /// 旧条目拒绝 stale 服务，退避窗内也强制解析到新基座；同视图内 count 漂移
    /// 的有界过期由 s1r2_stale_served_memo_isolated_from_fresh_rebuild 钉住。
    /// 操纵 QUERY_REPARSE thread_local 以确定性触达预算。
    #[test]
    fn with_query_view_doc_refuses_stale_after_view_gen_bump() {
        let count_divs = |doc: &zero_dom::Document| {
            crate::js_dom_bridge::query_all_selector_list_doc(doc, "div")
                .split('|')
                .filter(|s| !s.is_empty())
                .count()
        };
        let html = Arc::new(std::sync::Mutex::new(
            "<html><body><div id=\"a\"></div></body></html>".to_string(),
        ));
        let mutations: Arc<std::sync::Mutex<Vec<DomMutation>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
        // 首查填充条目（基座 = 换代前快照，1 个 div）。
        assert_eq!(with_query_view_doc(&html, &mutations, |doc, _| count_divs(doc)), 1);
        // 就地换代（R358 范式）：基座换 2-div 快照 + view_gen bump。
        *html.lock().unwrap_or_else(|e| e.into_inner()) =
            "<html><body><div id=\"a\"></div><div id=\"b\"></div></body></html>".to_string();
        bump_dom_view_gen();
        // 打满预算 + 刚解析过（退避窗内）→ stale 臂键校验失败（view_gen 已换代）
        // → 强制解析到新基座（2 个 div），不服务换代前旧条目。
        QUERY_REPARSE.with(|slot| {
            let mut g = slot.borrow_mut();
            let now = std::time::Instant::now();
            let guard = g.get_or_insert_with(|| QueryReparseGuard::new(now));
            guard.window_spent = QUERY_REPARSE_BUDGET;
            guard.last_parse = now;
            guard.backoff = QUERY_REPARSE_BACKOFF_MAX;
        });
        let mut served_stale_q2 = false;
        let n2 = with_query_view_doc(&html, &mutations, |doc, stale| {
            served_stale_q2 = stale;
            count_divs(doc)
        });
        assert_eq!(
            n2, 2,
            "budget-tripped rebuild after view-gen bump must reparse the fresh base"
        );
        assert!(!served_stale_q2, "换代后旧条目必须拒绝 stale 服务（DEF-2 同键校验）");
        // 退避到期 → 全量重建刷新到新基座（2 个 div）。
        QUERY_REPARSE.with(|slot| {
            if let Some(g) = slot.borrow_mut().as_mut() {
                g.backoff = Duration::ZERO;
            }
        });
        assert_eq!(
            with_query_view_doc(&html, &mutations, |doc, _| count_divs(doc)),
            2,
            "post-backoff rebuild must reparse to the fresh base"
        );
    }
}

#[cfg(test)]
mod view_doc_replay_tests {
    use super::*;

    /// R5206 离一回归：IAH 分片在 `id=` 处截断（`<div id=`——char-by-char
    /// document.write 的真实切边形态）曾 `&frag[start + 4..]` 越界 panic
    /// （byte index out of bounds，runner 整体 abort）。`id=` 是 3 字节。
    #[test]
    fn iah_fragment_ending_at_id_attr_does_not_panic() {
        let html = Arc::new(std::sync::Mutex::new("<html><body></body></html>".to_string()));
        let mutations: Arc<std::sync::Mutex<Vec<DomMutation>>> =
            Arc::new(std::sync::Mutex::new(vec![DomMutation::InsertAdjacentHtml {
                selector: "body".into(),
                position: "beforeend".into(),
                html: "<div id=".into(),
            }]));
        // 不 panic 即达标（截断分片解析产物允许为空）。
        let ran = with_query_view_doc(&html, &mutations, |_doc, _| true);
        assert!(ran);
    }

    /// R5206：带引号 id 去重激活——曾 `start + 4` 越过开引号使 `strip_prefix('"')`
    /// 恒 miss，R342 去重对 `id="x"` 形态从未生效。基座已含同 id 的分片跳过
    ///（防换代双计），异 id / 无引号形态照旧应用（无引号保守不判重）。
    #[test]
    fn iah_quoted_id_dedup_against_pinned_base() {
        let html = Arc::new(std::sync::Mutex::new(
            "<html><body><div id=\"a\"></div><div id=\"c\"></div></body></html>".to_string(),
        ));
        let mutations: Arc<std::sync::Mutex<Vec<DomMutation>>> = Arc::new(std::sync::Mutex::new(vec![
            // 基座已有 #a（带引号）→ 视已反映，跳过。
            DomMutation::InsertAdjacentHtml {
                selector: "body".into(),
                position: "beforeend".into(),
                html: "<div id=\"a\">dup</div>".into(),
            },
            // #b 新 id → 应用。
            DomMutation::InsertAdjacentHtml {
                selector: "body".into(),
                position: "beforeend".into(),
                html: "<div id=\"b\">new</div>".into(),
            },
            // 无引号 id=a → 保守不判重，照旧应用（双计容忍优先于误丢）。
            DomMutation::InsertAdjacentHtml {
                selector: "body".into(),
                position: "beforeend".into(),
                html: "<div id=a>unquoted</div>".into(),
            },
        ]));
        let div_count = with_query_view_doc(&html, &mutations, |doc, _| {
            crate::js_dom_bridge::query_all_selector_list_doc(doc, "div")
                .split('|')
                .filter(|s| !s.is_empty())
                .count()
        });
        // 基座 a、c + 应用 b + 无引号 a 副本 = 4（quoted a 被 dedup 掉）。
        assert_eq!(div_count, 4);
    }

    /// R5206 latest-wins：窗口内同容器 SetInnerHtml 重置抹掉其前全部结构插入——
    /// R5001 document.write 流每步 `innerHTML = 基线` + `insertAdjacentHTML(累计
    /// 缓冲)`，全量重放曾把 N 个截断分片子树堆上视图（ambiguous-ampersand 160
    /// divs 实证）。只重放最后一次重置之后的插入。
    #[test]
    fn iah_after_innerhtml_reset_latest_wins() {
        let html = Arc::new(std::sync::Mutex::new("<html><body></body></html>".to_string()));
        let mutations: Arc<std::sync::Mutex<Vec<DomMutation>>> = Arc::new(std::sync::Mutex::new(vec![
            DomMutation::SetInnerHtml {
                selector: "body".into(),
                html: "<p>base</p>".into(),
            },
            DomMutation::InsertAdjacentHtml {
                selector: "body".into(),
                position: "beforeend".into(),
                html: "<div id=\"one\"></div>".into(),
            },
            // 第二次重置：#one 已被语义抹掉。
            DomMutation::SetInnerHtml {
                selector: "body".into(),
                html: "<p>base</p>".into(),
            },
            DomMutation::InsertAdjacentHtml {
                selector: "body".into(),
                position: "beforeend".into(),
                html: "<div id=\"two\"></div>".into(),
            },
        ]));
        let (one, two) = with_query_view_doc(&html, &mutations, |doc, _| {
            let sel_list = |sel: &str| {
                crate::js_dom_bridge::query_all_selector_list_doc(doc, sel)
                    .split('|')
                    .any(|s| !s.is_empty())
            };
            (sel_list("#one"), sel_list("#two"))
        });
        assert!(!one, "IAH before the last SetInnerHtml reset must not replay");
        assert!(two, "IAH after the last SetInnerHtml reset must replay");
    }
}

#[cfg(test)]
mod subtree_deep_json_unsafe_tests {
    use crate::js_dom_bridge::parse_html_subtree_deep_json_unsafe;

    /// M3 清单 1 主钉（attachment 170F 勘根）：`sr` 字段必须落在元素对象**内**——
    /// Batch 2 起拼在闭括号外产出非法 JSON，shim `JSON.parse` 静默回退未物化臂，
    /// 视图物化自 Batch 2 起未生效。消费面等价断言：宿主携带合法 `sr`（mode/d/
    /// c/s/nodes），声明式 template 已消费（不再出现）、shadow 子不进 children。
    #[test]
    fn sr_field_nests_inside_element_object_and_parses() {
        let out = parse_html_subtree_deep_json_unsafe(
            "<div><template shadowrootmode=open><span>hi</span></template></div>",
            "body",
            None,
            None,
            true,
            false,
            None,
        );
        let v: serde_json::Value = serde_json::from_str(&out).expect("元素条目 + sr 字段 = 合法 JSON");
        let div = v.as_array().expect("顶层数组").first().expect("div 条目");
        assert_eq!(div["tag"], "div");
        let sr = div.get("sr").expect("宿主携带 sr 字段");
        assert_eq!(sr["m"], "open");
        assert_eq!(sr["d"], false, "delegatesFocus 缺省 false");
        assert_eq!(sr["nodes"][0]["tag"], "span", "shadow 子进 sr.nodes");
        assert_eq!(
            div["children"].as_array().map(Vec::len),
            Some(0),
            "template 已消费、shadow 子剥离后 children 为空"
        );
    }

    /// 无声明式根时无 `sr` 键、输出整体合法。
    #[test]
    fn no_sr_key_without_declarative_root() {
        let out = parse_html_subtree_deep_json_unsafe("<p>plain</p>", "body", None, None, true, false, None);
        let v: serde_json::Value = serde_json::from_str(&out).expect("无 sr 输出 = 合法 JSON");
        assert_eq!(v[0]["tag"], "p");
        assert!(v[0].get("sr").is_none());
    }

    /// context 透传（arg[4] 宿主 local name）：HTML ns 有 context 时走真实 context
    /// 物化片段解析——全文档路径把内容重挂 body（∈ valid 名单）致宿主祖先丢弃面
    /// 误物化；td context 下 div 宿主照常物化且条目形态一致（td ∉ 名单，div ∈）。
    #[test]
    fn context_local_fragment_path_materializes_inline_host() {
        let out = parse_html_subtree_deep_json_unsafe(
            "<div><template shadowrootmode=open><span>s</span></template></div>",
            "body",
            Some("http://www.w3.org/1999/xhtml"),
            Some("td"),
            true,
            false,
            None,
        );
        let v: serde_json::Value = serde_json::from_str(&out).expect("context 路径输出 = 合法 JSON");
        let arr = v.as_array().expect("顶层数组");
        assert_eq!(arr.len(), 1, "td context 单条目");
        assert_eq!(arr[0]["tag"], "div");
        assert_eq!(arr[0]["sr"]["m"], "open", "context 路径物化同态");
    }
}

/// k278（wptfyi-html，2026-12-11）：foreign context 集成点透传钉测——bridge 深臂
/// 此前对 foreign ns context 硬编码 local "body"，html5ever adjusted_current_node
/// 集成点判定全灭：MathML text integration point（mi/mo/mn/ms/mtext）与 SVG
/// HTML integration point（foreignObject/desc/title）context 的 HTML token 被
/// 按 foreign content 解析（innerHTML='<figure>' 落 math ns），与引擎写链
///（[`replace_inner_html`] 传真名）视图分叉。html5lib foreign-fragment 17F 勘根。
/// https://html.spec.whatwg.org/multipage/parsing.html#html-integration-point
#[cfg(test)]
mod foreign_integration_point_context_tests {
    use crate::js_dom_bridge::parse_html_subtree_deep_json;

    const MATHML_NS: &str = "http://www.w3.org/1998/Math/MathML";
    const SVG_NS: &str = "http://www.w3.org/2000/svg";

    /// math ms（MathML text integration point）context：`<figure>` 按 HTML 规则解析
    /// ——HTML ns 条目不发 ns 字段。shim ctxTag 是 tagName 大写形；html5lib 驱动
    /// `createElementNS(math, "math:ms")` 限定名形（tagName 含前缀 "MATH:MS"）同面。
    #[test]
    fn mathml_text_integration_point_context_yields_html_figure() {
        for tag_form in ["MS", "MATH:MS"] {
            let out = parse_html_subtree_deep_json(
                "<figure></figure>",
                "body",
                Some(MATHML_NS),
                true,
                Some(tag_form),
                false,
            );
            let v: serde_json::Value = serde_json::from_str(&out).expect("合法 JSON");
            assert_eq!(v[0]["tag"], "figure", "tag 形 {tag_form}");
            assert!(
                v[0].get("ns").is_none(),
                "HTML ns 集成点解析不发 ns 字段（tag 形 {tag_form}）"
            );
        }
    }

    /// mglyph/malignmark 逃逸面：ms context 下 HTML token 流中 mglyph/malignmark
    /// 仍按 foreign content 规则落 MathML ns（spec integration point 例外清单），
    /// 其余 HTML token 走 HTML 规则。
    #[test]
    fn mglyph_malignmark_escape_to_mathml_in_integration_point_context() {
        let out = parse_html_subtree_deep_json(
            "<b></b><mglyph/><i></i><malignmark/><u></u><ms/>X",
            "body",
            Some(MATHML_NS),
            true,
            Some("MS"),
            false,
        );
        let v: serde_json::Value = serde_json::from_str(&out).expect("合法 JSON");
        let tags: Vec<(&str, bool)> = v
            .as_array()
            .expect("顶层数组")
            .iter()
            .map(|e| (e["tag"].as_str().unwrap_or(""), e.get("ns").is_some()))
            .collect();
        assert_eq!(
            tags,
            vec![
                ("b", false),
                ("mglyph", true),
                ("i", false),
                ("malignmark", true),
                ("u", false),
                ("ms", false),
            ],
            "mglyph/malignmark 落 MathML ns、其余 HTML ns（末位 ms 是 HTML 元素含 X 文本）"
        );
        assert_eq!(v[5]["children"][0]["v"], "X", "文本落 HTML ms 内");
    }

    /// svg foreignObject（SVG HTML integration point）context：HTML 规则解析；
    /// ctxTag 大写形归一回 camelCase（小写形不命中 html5ever 精确匹配）。
    #[test]
    fn svg_foreign_object_context_yields_html_figure() {
        let out = parse_html_subtree_deep_json(
            "<figure></figure>",
            "body",
            Some(SVG_NS),
            true,
            Some("FOREIGNOBJECT"),
            false,
        );
        let v: serde_json::Value = serde_json::from_str(&out).expect("合法 JSON");
        assert_eq!(v[0]["tag"], "figure");
        assert!(v[0].get("ns").is_none(), "foreignObject 集成点解析产 HTML ns");
    }

    /// 边界保持：无 ctxTag（旧调用面）回落 "body"——非集成点 foreign content 模式
    /// 与既有行为逐位一致（<figure> 落 context ns）。
    #[test]
    fn foreign_context_without_ctx_tag_keeps_body_fallback() {
        let out = parse_html_subtree_deep_json("<figure></figure>", "body", Some(MATHML_NS), true, None, false);
        let v: serde_json::Value = serde_json::from_str(&out).expect("合法 JSON");
        assert_eq!(v[0]["tag"], "figure");
        assert_eq!(v[0]["ns"], MATHML_NS, "body 回落 = foreign content 模式（MathML ns）");
    }
}

#[cfg(test)]
mod handle_state_style_projection_tests {
    use super::*;

    /// 投影主钉：随机 op 序列**任意前缀**上，增量投影与 [`style_from_mutations_lw`]
    /// 全扫 replay 逐案全等（`__zw_get_style_lw_handle` 索引化改写的等价性闭合——
    /// 读侧零漂移的形式化证据）。覆盖四类 style-affecting 记录 + 非 style attr 干扰
    /// + 多 handle 交错。
    #[test]
    fn projection_equals_full_replay_on_every_prefix() {
        // xorshift64 确定性伪随机（不引 rand 依赖，种子固定可复现）。
        let mut s: u64 = 0x9E3779B97F4A7C15;
        let mut next = move || {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            s
        };
        let handles = ["h1", "h2", "h3"];
        let props = ["color", "background-color", "margin-left", "font-size", "opacity"];
        let values = ["red", "blue", "1px", "2em", "0.5", "calc(1px + 2px)"];
        let m: Arc<std::sync::Mutex<Vec<DomMutation>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
        for step in 0..300 {
            let h = handles[(next() as usize) % handles.len()];
            let p = props[(next() as usize) % props.len()];
            let v = values[(next() as usize) % values.len()];
            let op = match (next() as usize) % 7 {
                0 => DomMutation::SetStyleOnHandle {
                    handle: h.into(),
                    property: p.into(),
                    value: v.into(),
                },
                1 => DomMutation::RemoveStyleOnHandle {
                    handle: h.into(),
                    property: p.into(),
                },
                2 => DomMutation::SetAttrOnHandle {
                    handle: h.into(),
                    name: "style".into(),
                    value: format!("{p}:{v}"),
                },
                3 => DomMutation::RemoveAttrOnHandle {
                    handle: h.into(),
                    name: "style".into(),
                },
                // 非 style attr 干扰：投影不得受扰动。
                4 => DomMutation::SetAttrOnHandle {
                    handle: h.into(),
                    name: "id".into(),
                    value: v.into(),
                },
                5 => DomMutation::RemoveAttrOnHandle {
                    handle: h.into(),
                    name: "id".into(),
                },
                _ => DomMutation::SetStyleOnHandle {
                    handle: h.into(),
                    property: p.into(),
                    value: String::new(),
                },
            };
            m.lock().unwrap_or_else(|e| e.into_inner()).push(op);
            // 任意前缀不变式：每 push 后，三 handle 投影 == 全扫 replay。
            //（投影读与全扫读互斥分句——索引内部会短锁 m，不得持手锁跨调用，
            // std Mutex 不可重入，同 #38 形态禁令。）
            for handle in handles {
                let proj = with_shared_state_index(&m, |idx| idx.styles.get(handle).cloned().unwrap_or_default());
                let full = style_from_mutations_lw(&m.lock().unwrap_or_else(|e| e.into_inner()), handle);
                assert_eq!(proj, full, "step {step} handle {handle} 投影漂移");
            }
        }
    }

    /// 定形序列钉：cssText 覆盖 / removeAttribute 清空 / removeProperty 净空 /
    /// `STYLE` 大小写不敏感——每形态终值逐案断言（不只依赖随机序列碰面）。
    #[test]
    fn shaped_sequences_end_values() {
        let run = |ops: Vec<DomMutation>| {
            let m: Arc<std::sync::Mutex<Vec<DomMutation>>> = Arc::new(std::sync::Mutex::new(ops));
            shared_state_style(&m, "h")
        };
        // per-prop merge → cssText 整体覆盖。
        assert_eq!(
            run(vec![
                DomMutation::SetStyleOnHandle {
                    handle: "h".into(),
                    property: "color".into(),
                    value: "red".into()
                },
                DomMutation::SetStyleOnHandle {
                    handle: "h".into(),
                    property: "opacity".into(),
                    value: "0.5".into()
                },
                DomMutation::SetAttrOnHandle {
                    handle: "h".into(),
                    name: "style".into(),
                    value: "color:blue".into()
                },
            ]),
            style_from_mutations_lw(
                &[
                    DomMutation::SetStyleOnHandle {
                        handle: "h".into(),
                        property: "color".into(),
                        value: "red".into()
                    },
                    DomMutation::SetStyleOnHandle {
                        handle: "h".into(),
                        property: "opacity".into(),
                        value: "0.5".into()
                    },
                    DomMutation::SetAttrOnHandle {
                        handle: "h".into(),
                        name: "style".into(),
                        value: "color:blue".into()
                    },
                ],
                "h"
            )
        );
        // merge 后 removeAttribute('style') 净空。
        assert_eq!(
            run(vec![
                DomMutation::SetStyleOnHandle {
                    handle: "h".into(),
                    property: "color".into(),
                    value: "red".into()
                },
                DomMutation::RemoveAttrOnHandle {
                    handle: "h".into(),
                    name: "style".into()
                },
            ]),
            ""
        );
        // merge 后 removeProperty 净空（有记录净空 ≠ 无记录缺席，同返 ""）。
        assert_eq!(
            run(vec![
                DomMutation::SetStyleOnHandle {
                    handle: "h".into(),
                    property: "color".into(),
                    value: "red".into()
                },
                DomMutation::RemoveStyleOnHandle {
                    handle: "h".into(),
                    property: "color".into()
                },
            ]),
            ""
        );
        // 无 style-affecting 记录（仅非 style attr）→ ""。
        assert_eq!(
            run(vec![DomMutation::SetAttrOnHandle {
                handle: "h".into(),
                name: "id".into(),
                value: "x".into()
            }]),
            ""
        );
        // `STYLE` 大小写不敏感（replay 臂 eq_ignore_ascii_case 对偶）。
        assert_eq!(
            run(vec![DomMutation::SetAttrOnHandle {
                handle: "h".into(),
                name: "STYLE".into(),
                value: "color:red".into()
            }]),
            "color:red"
        );
    }
}

/// 刀 k38365：white-space 族声明归一化回调钉测（shim `_zwNormalizeDeclValue`
/// ws 臂消费）——简写折叠/长手 canonical/重排/拒形/css-wide/var() 口径。
/// 回调体 v8-gated（[`ws_decl_normalize`] 同门），非 v8 构建不出钉测。
#[cfg(all(test, feature = "v8"))]
mod ws_normalize_decl_tests {
    use super::*;

    #[test]
    fn ws_normalize_shorthand_folds_and_reorders() {
        // legacy 像折叠（页矩阵 `nowrap preserve` → `pre`）。
        assert_eq!(
            ws_decl_normalize("white-space", "nowrap preserve").as_deref(),
            Some("pre")
        );
        assert_eq!(ws_decl_normalize("white-space", "collapse").as_deref(), Some("normal"));
        assert_eq!(ws_decl_normalize("white-space", "wrap").as_deref(), Some("normal"));
        // trim 非空禁折叠＋trim 分量 canonical 重排。
        assert_eq!(
            ws_decl_normalize("white-space", "discard-after discard-before").as_deref(),
            Some("discard-before discard-after")
        );
        assert_eq!(
            ws_decl_normalize("white-space", "preserve nowrap discard-inner").as_deref(),
            Some("preserve nowrap discard-inner")
        );
    }

    #[test]
    fn ws_normalize_shorthand_rejects() {
        // 未知词元 / legacy 混用 / 同族重复（页矩阵 invalid 组）。
        assert_eq!(ws_decl_normalize("white-space", "balance"), None);
        assert_eq!(ws_decl_normalize("white-space", "normal discard-before"), None);
        assert_eq!(ws_decl_normalize("white-space", "discard-before discard-before"), None);
        assert_eq!(ws_decl_normalize("white-space", "collapse preserve"), None);
    }

    #[test]
    fn ws_normalize_longhands_and_passthrough() {
        assert_eq!(
            ws_decl_normalize("white-space-collapse", "preserve-breaks").as_deref(),
            Some("preserve-breaks")
        );
        assert_eq!(ws_decl_normalize("white-space-collapse", "balance"), None);
        assert_eq!(ws_decl_normalize("text-wrap-mode", "NOWRAP").as_deref(), Some("nowrap"));
        assert_eq!(ws_decl_normalize("text-wrap-mode", "balance"), None);
        assert_eq!(
            ws_decl_normalize("white-space-trim", "discard-inner discard-before").as_deref(),
            Some("discard-before discard-inner")
        );
        assert_eq!(ws_decl_normalize("white-space-trim", "none discard-before"), None);
        // CSS-wide echo 小写（camelCase 名折叠 kebab 分派）。
        assert_eq!(ws_decl_normalize("whiteSpace", "INHERIT").as_deref(), Some("inherit"));
        assert_eq!(ws_decl_normalize("whiteSpaceTrim", "unset").as_deref(), Some("unset"));
        // var()/env() 保形放行。
        assert_eq!(
            ws_decl_normalize("white-space", "var(--ws)").as_deref(),
            Some("var(--ws)")
        );
        assert_eq!(
            ws_decl_normalize("white-space-trim", "env(ws)").as_deref(),
            Some("env(ws)")
        );
    }
}

/// 刀 k38368 K-A：text-autospace / text-autospace-size 声明归一化回调钉测
/// （shim `_zwNormalizeDeclValue` tas 臂消费）——组件 canonical 重排/插入
/// 殿后/拒形/css-wide/var() 口径/size 双通道折值。回调体 v8-gated
/// （[`tas_decl_normalize`] 同门），非 v8 构建不出钉测。
#[cfg(all(test, feature = "v8"))]
mod tas_normalize_decl_tests {
    use super::*;

    #[test]
    fn tas_normalize_autospace_canonical() {
        // 组件序重排＋插入关键字殿后（页 oracle）。
        assert_eq!(
            tas_decl_normalize("text-autospace", "insert ideograph-alpha").as_deref(),
            Some("ideograph-alpha insert")
        );
        assert_eq!(
            tas_decl_normalize("text-autospace", "punctuation ideograph-alpha").as_deref(),
            Some("ideograph-alpha punctuation")
        );
        assert_eq!(
            tas_decl_normalize("text-autospace", "insert punctuation ideograph-alpha ideograph-numeric").as_deref(),
            Some("ideograph-alpha ideograph-numeric punctuation insert")
        );
        // 关键字形 echo＋大小写折叠。
        assert_eq!(
            tas_decl_normalize("text-autospace", "NORMAL").as_deref(),
            Some("normal")
        );
        assert_eq!(
            tas_decl_normalize("text-autospace", "no-autospace").as_deref(),
            Some("no-autospace")
        );
        // 拒形：关键字 × 组件混用 / 未知词元 / 同族重复。
        assert_eq!(tas_decl_normalize("text-autospace", "normal ideograph-alpha"), None);
        assert_eq!(tas_decl_normalize("text-autospace", "auto insert"), None);
        assert_eq!(tas_decl_normalize("text-autospace", "bogus"), None);
        assert_eq!(
            tas_decl_normalize("text-autospace", "ideograph-alpha ideograph-alpha"),
            None
        );
    }

    #[test]
    fn tas_normalize_autospace_size_dual_channel() {
        // size specified 通道：calc 保壳折 6 位小数（页 oracle）＋裸数原形。
        assert_eq!(
            tas_decl_normalize("text-autospace-size", "calc(1 / 7)").as_deref(),
            Some("calc(0.142857)")
        );
        assert_eq!(tas_decl_normalize("text-autospace-size", "0").as_deref(), Some("0"));
        assert_eq!(
            tas_decl_normalize("text-autospace-size", "-0.25").as_deref(),
            Some("-0.25")
        );
        // 拒形（页 invalid 矩阵）。
        for bad in ["normal", "none", "10%", "10px", "calc(1em / 3)"] {
            assert_eq!(tas_decl_normalize("text-autospace-size", bad), None, "reject {bad}");
        }
    }

    #[test]
    fn tas_normalize_camel_csswide_passthrough() {
        // camelCase 名折叠 kebab 分派。
        assert_eq!(
            tas_decl_normalize("textAutospace", "insert ideograph-alpha").as_deref(),
            Some("ideograph-alpha insert")
        );
        assert_eq!(
            tas_decl_normalize("textAutospaceSize", "calc(1 / 4)").as_deref(),
            Some("calc(0.25)")
        );
        // CSS-wide echo 小写。
        assert_eq!(
            tas_decl_normalize("text-autospace", "INHERIT").as_deref(),
            Some("inherit")
        );
        assert_eq!(
            tas_decl_normalize("text-autospace-size", "unset").as_deref(),
            Some("unset")
        );
        // var()/env()/random() 原文透传。
        assert_eq!(
            tas_decl_normalize("text-autospace", "var(--tas)").as_deref(),
            Some("var(--tas)")
        );
        assert_eq!(
            tas_decl_normalize("text-autospace-size", "env(tas)").as_deref(),
            Some("env(tas)")
        );
        assert_eq!(
            tas_decl_normalize("text-autospace", "random(tas)").as_deref(),
            Some("random(tas)")
        );
        // 域外属性名不劫持（交给既有声明通道）。
        assert_eq!(tas_decl_normalize("color", "red"), None);
    }
}

/// 刀 k38370 K-B：text-spacing / text-spacing-trim 声明归一化回调钉测
/// （shim `_zwNormalizeDeclValue` ts 臂消费）——trim 先序/normal 分量省略/
/// none 别名折叠/拒形/css-wide/var() 口径。回调体 v8-gated
///（[`ts_decl_normalize`] 同门），非 v8 构建不出钉测。
#[cfg(all(test, feature = "v8"))]
mod ts_normalize_decl_tests {
    use super::*;

    #[test]
    fn ts_normalize_spacing_canonical() {
        // 单关键字 echo（页 oracle valid 前 6 形）。
        for (raw, want) in [
            ("normal", "normal"),
            ("none", "none"),
            ("auto", "auto"),
            ("no-autospace", "no-autospace"),
            ("trim-start", "trim-start"),
            ("space-all", "space-all"),
        ] {
            assert_eq!(
                ts_decl_normalize("text-spacing", raw).as_deref(),
                Some(want),
                "single {raw}"
            );
        }
        // 组合 canonical：trim 先序＋normal 分量省略（页 oracle）。
        assert_eq!(
            ts_decl_normalize("text-spacing", "normal normal").as_deref(),
            Some("normal")
        );
        assert_eq!(
            ts_decl_normalize("text-spacing", "normal trim-start").as_deref(),
            Some("trim-start")
        );
        assert_eq!(
            ts_decl_normalize("text-spacing", "trim-start normal ").as_deref(),
            Some("trim-start")
        );
        assert_eq!(
            ts_decl_normalize("text-spacing", "no-autospace normal").as_deref(),
            Some("no-autospace")
        );
        assert_eq!(
            ts_decl_normalize("text-spacing", "normal no-autospace").as_deref(),
            Some("no-autospace")
        );
        assert_eq!(
            ts_decl_normalize("text-spacing", "no-autospace trim-start").as_deref(),
            Some("trim-start no-autospace")
        );
        assert_eq!(
            ts_decl_normalize("text-spacing", "trim-start no-autospace").as_deref(),
            Some("trim-start no-autospace")
        );
        // none 别名折叠（双向同串化）。
        assert_eq!(
            ts_decl_normalize("text-spacing", "no-autospace space-all").as_deref(),
            Some("none")
        );
        assert_eq!(
            ts_decl_normalize("text-spacing", "space-all no-autospace").as_deref(),
            Some("none")
        );
    }

    #[test]
    fn ts_normalize_spacing_rejects() {
        // none/auto 单关键字独占——组合语境整拒（页 invalid 矩阵全集）。
        for bad in [
            "none none",
            "none no-autospace",
            "no-autospace none",
            "none space-first",
            "space-first none",
            "auto auto",
            "auto no-autospace",
            "no-autospace auto",
            "auto space-first",
            "space-first auto",
            "normal normal no-autospace",
        ] {
            assert_eq!(ts_decl_normalize("text-spacing", bad), None, "reject {bad}");
        }
        // trim 长手：多 token/未知关键字整拒（页 trim-invalid 矩阵）。
        for bad in [
            "none",
            "normal space-all",
            "normal space-first",
            "auto space-all",
            "auto space-first",
            "allow-end",
            "trim-auto",
            "allow-end space-first",
            "space-first allow-end",
        ] {
            assert_eq!(ts_decl_normalize("text-spacing-trim", bad), None, "reject {bad}");
        }
        // trim 长手单关键字 echo（页 trim-valid 七形）。
        for kw in [
            "normal",
            "auto",
            "space-all",
            "trim-both",
            "trim-all",
            "trim-start",
            "space-first",
        ] {
            assert_eq!(
                ts_decl_normalize("text-spacing-trim", kw).as_deref(),
                Some(kw),
                "trim {kw}"
            );
        }
    }

    #[test]
    fn ts_normalize_camel_csswide_passthrough() {
        // camelCase 名折叠 kebab 分派。
        assert_eq!(
            ts_decl_normalize("textSpacing", "no-autospace trim-start").as_deref(),
            Some("trim-start no-autospace")
        );
        assert_eq!(
            ts_decl_normalize("textSpacingTrim", "TRIM-ALL").as_deref(),
            Some("trim-all")
        );
        // CSS-wide echo 小写。
        assert_eq!(ts_decl_normalize("text-spacing", "INHERIT").as_deref(), Some("inherit"));
        assert_eq!(
            ts_decl_normalize("text-spacing-trim", "unset").as_deref(),
            Some("unset")
        );
        // var()/env()/random() 原文透传。
        assert_eq!(
            ts_decl_normalize("text-spacing", "var(--ts)").as_deref(),
            Some("var(--ts)")
        );
        assert_eq!(
            ts_decl_normalize("text-spacing-trim", "env(ts)").as_deref(),
            Some("env(ts)")
        );
        assert_eq!(
            ts_decl_normalize("text-spacing", "random(ts)").as_deref(),
            Some("random(ts)")
        );
        // 域外属性名不劫持（交给既有声明通道）。
        assert_eq!(ts_decl_normalize("color", "red"), None);
    }
}

#[cfg(all(test, feature = "v8"))]
mod tw_normalize_decl_tests {
    use super::*;

    #[test]
    fn tw_normalize_shorthand_canonical() {
        // 单 mode/style 关键字 echo（text-wrap-valid 页 oracle）。
        for (raw, want) in [
            ("wrap", "wrap"),
            ("nowrap", "nowrap"),
            ("balance", "balance"),
            ("pretty", "pretty"),
            ("stable", "stable"),
        ] {
            assert_eq!(
                tw_decl_normalize("text-wrap", raw).as_deref(),
                Some(want),
                "single {raw}"
            );
        }
        // 组合 canonical：mode 先 style 后；双初值分量省略折叠 "wrap"（页 oracle）。
        assert_eq!(
            tw_decl_normalize("text-wrap", "nowrap balance").as_deref(),
            Some("nowrap balance")
        );
        assert_eq!(
            tw_decl_normalize("text-wrap", "balance nowrap").as_deref(),
            Some("nowrap balance")
        );
        assert_eq!(
            tw_decl_normalize("text-wrap", "nowrap stable").as_deref(),
            Some("nowrap stable")
        );
        // 语境归族：孤立 auto 归 style 族 → 与初值 mode 折叠 legacy 单关键字 "wrap"。
        assert_eq!(tw_decl_normalize("text-wrap", "auto").as_deref(), Some("wrap"));
        assert_eq!(tw_decl_normalize("text-wrap", "wrap auto").as_deref(), Some("wrap"));
        // auto 与 balance 同属 style 族（`||` 组件至多一次）→ 双 style 整拒。
        assert_eq!(tw_decl_normalize("text-wrap", "auto balance"), None);
    }

    #[test]
    fn tw_normalize_shorthand_rejects() {
        // `||` 两族各至多一次；未知关键字整拒（text-wrap-invalid 矩阵）。
        for bad in [
            "wrap nowrap",
            "pretty balance",
            "auto auto",
            "nowrap nowrap",
            "delicious wrap",
            "5px",
            "wrap wrap",
            "nowrap nowrap nowrap",
        ] {
            assert_eq!(tw_decl_normalize("text-wrap", bad), None, "reject {bad}");
        }
        // style 长手正反形。
        for kw in ["auto", "balance", "pretty", "stable"] {
            assert_eq!(
                tw_decl_normalize("text-wrap-style", kw).as_deref(),
                Some(kw),
                "style {kw}"
            );
        }
        assert_eq!(tw_decl_normalize("text-wrap-style", "nowrap"), None);
        assert_eq!(tw_decl_normalize("text-wrap-style", "auto balance"), None);
        assert_eq!(tw_decl_normalize("text-wrap-style", "delicious"), None);
    }

    #[test]
    fn tw_normalize_camel_csswide_passthrough() {
        // camelCase 名折叠 kebab 分派。
        assert_eq!(
            tw_decl_normalize("textWrap", "balance nowrap").as_deref(),
            Some("nowrap balance")
        );
        assert_eq!(
            tw_decl_normalize("textWrapStyle", "BALANCE").as_deref(),
            Some("balance")
        );
        // CSS-wide echo 小写。
        assert_eq!(tw_decl_normalize("text-wrap", "INHERIT").as_deref(), Some("inherit"));
        assert_eq!(tw_decl_normalize("text-wrap-style", "unset").as_deref(), Some("unset"));
        // var()/env()/random() 原文透传。
        assert_eq!(
            tw_decl_normalize("text-wrap", "var(--tw)").as_deref(),
            Some("var(--tw)")
        );
        assert_eq!(
            tw_decl_normalize("text-wrap-style", "env(tws)").as_deref(),
            Some("env(tws)")
        );
        // 空串 echo（shim 侧判空走 remove）。
        assert_eq!(tw_decl_normalize("text-wrap", ""), Some(String::new()));
        // 域外属性名不劫持。
        assert_eq!(tw_decl_normalize("color", "red"), None);
    }
}

#[cfg(all(test, feature = "v8"))]
mod kd_normalize_decl_tests {
    use super::*;

    // 刀 k38373：D2 四属性声明写门钉测（kd_decl_normalize 分派——页 oracle
    // reject/accept 矩阵；parse/serialize 单源已由 style-system parse.rs 钉，
    // 本组钉 prop→文法映射与 echo 形）。
    #[test]
    fn kd_normalize_wrap_inside() {
        // 单关键字 echo 小写（valid 页含 ASCII 大写输入）。
        assert_eq!(kd_decl_normalize("wrapInside", "AUTO").as_deref(), Some("auto"));
        assert_eq!(kd_decl_normalize("wrap-inside", "Avoid").as_deref(), Some("avoid"));
        // 旧 ED 关键字与组合形整拒（invalid 页 oracle reject 集）。
        for bad in [
            "avoid-line",
            "avoid-flex",
            "avoid-page",
            "avoid-column",
            "avoid-region",
            "wrap",
            "nowrap",
            "auto avoid",
            "5px",
        ] {
            assert_eq!(kd_decl_normalize("wrap-inside", bad), None, "reject {bad}");
        }
    }

    #[test]
    fn kd_normalize_hanging_punctuation() {
        // 声明序保序回显（test_valid_value expected＝输入串——canonical 文法
        // 序折叠会 P2F）＋大小写折叠 canonical（「First Allow-End」→小写）。
        assert_eq!(
            kd_decl_normalize("hanging-punctuation", "last force-end first").as_deref(),
            Some("last force-end first")
        );
        assert_eq!(
            kd_decl_normalize("hangingPunctuation", "First Allow-End").as_deref(),
            Some("first allow-end")
        );
        assert_eq!(
            kd_decl_normalize("hanging-punctuation", "none").as_deref(),
            Some("none")
        );
        // 重复分量/双 end 互斥/none 混合/未知 token 整拒（invalid 页 reject 集）。
        for bad in [
            "first first",
            "force-end allow-end",
            "none first",
            "auto",
            "first bogus",
            "20px",
        ] {
            assert_eq!(kd_decl_normalize("hanging-punctuation", bad), None, "reject {bad}");
        }
    }

    #[test]
    fn kd_normalize_text_fit() {
        // 序贯文法 echo（specified 形 identity——computed 省略走 gCS 臂单源）。
        assert_eq!(
            kd_decl_normalize("text-fit", "grow consistent 300%").as_deref(),
            Some("grow consistent 300%")
        );
        assert_eq!(kd_decl_normalize("textFit", "Grow 300%").as_deref(), Some("grow 300%"));
        assert_eq!(kd_decl_normalize("text-fit", "none").as_deref(), Some("none"));
        // 序贯违例整拒（invalid 页 reject 集——percent 先序、缺 scale、双 scale）。
        for bad in [
            "consistent",
            "300%",
            "1.0",
            "grow 150% consistent",
            "grow grow",
            "larger",
        ] {
            assert_eq!(kd_decl_normalize("text-fit", bad), None, "reject {bad}");
        }
    }

    #[test]
    fn kd_normalize_text_group_align() {
        // 六单关键字 echo 小写。
        for kw in ["none", "start", "end", "left", "right", "center"] {
            assert_eq!(
                kd_decl_normalize("text-group-align", kw).as_deref(),
                Some(kw),
                "accept {kw}"
            );
        }
        assert_eq!(kd_decl_normalize("textGroupAlign", "CENTER").as_deref(), Some("center"));
        // 非本属性值域关键字/双关键字/长度整拒（invalid 页 reject 集）。
        for bad in ["auto", "match-parent", "justify", "wrap", "start end", "5px"] {
            assert_eq!(kd_decl_normalize("text-group-align", bad), None, "reject {bad}");
        }
    }

    #[test]
    fn kd_normalize_csswide_and_out_of_domain() {
        // CSS-wide echo 小写；var() 原文透传；空串 echo；域外属性不劫持。
        assert_eq!(kd_decl_normalize("text-fit", "INHERIT").as_deref(), Some("inherit"));
        assert_eq!(
            kd_decl_normalize("wrap-inside", "var(--wi)").as_deref(),
            Some("var(--wi)")
        );
        assert_eq!(kd_decl_normalize("hanging-punctuation", ""), Some(String::new()));
        assert_eq!(kd_decl_normalize("color", "red"), None);
    }
}
