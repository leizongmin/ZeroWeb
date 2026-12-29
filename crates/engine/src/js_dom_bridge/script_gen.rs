//! V8 shim 调用串 / 页面脚本包装生成（R3001 从父文件拆出，控制主文件行数）。
//!
//! 纯字符串构造——无 `Document` / `parse_html` / `DomMutation` 依赖。宿主在各 hook 点
//! （事件派发、错误报告、资源 load/error、字体 settle、页面脚本 try-catch 包装）生成
//! 对应 `__zw_*` 调用串，经 `Sandbox::execute` 执行。经 `pub use script_gen::*` 重导出，
//! 调用方（callbacks / engine / 集成层）仍以父模块路径访问，零调用点改动。

/// 键盘等 DOM 事件的附加字段（传给 JS `KeyboardEvent`）。
#[derive(Debug, Clone, Default)]
pub struct DomEventDetail {
    /// `KeyboardEvent.key`
    pub key: Option<String>,
    /// `KeyboardEvent.code`
    pub code: Option<String>,
    /// `KeyboardEvent.keyCode`——宿主真实按键的 legacy 键码（UI Events key-code 表；
    /// 刀k296 focus-tabindex 族 keydown `evt.keyCode === 9` 断言面）。null = 缺省 0
    ///（页内构造面不受影响——仅宿主按键通道经 DomEventDetail 透传）。
    pub key_code: Option<u32>,
    /// `KeyboardEvent.which`——keyCode 同值（UI Events legacy 语义）。
    pub which: Option<u32>,
    /// `CompositionEvent.data` / `InputEvent.data`。
    pub data: Option<String>,
    /// `InputEvent.inputType`。
    pub input_type: Option<String>,
    /// `InputEvent.isComposing`。
    pub is_composing: bool,
    /// `KeyboardEvent.shiftKey`。
    pub shift_key: bool,
    /// `KeyboardEvent.ctrlKey`。
    pub ctrl_key: bool,
    /// `KeyboardEvent.altKey`。
    pub alt_key: bool,
    /// `KeyboardEvent.metaKey`。
    pub meta_key: bool,
    /// `SubmitEvent.submitter`——触发 submit 的按钮唯一选择器（R2984）。click submit button → 该按钮；
    /// Enter 隐式提交 → None（spec：表单默认提交按钮或 null）。
    pub submitter: Option<String>,
    /// MouseEvent.clientX——视口 CSS 坐标（CDP `Input.dispatchMouseEvent` → DOM 指针事件；
    /// Playwright hit-target 拦截器经 `event.clientX/Y` 复核命中点，缺省 undefined 会被判
    /// 未命中 → "html intercepts pointer events"）。
    pub client_x: Option<f32>,
    /// MouseEvent.clientY——同上。
    pub client_y: Option<f32>,
    /// Viewport anchor of an allowed native document drag, carried with mouseup.
    pub document_drag_anchor: Option<[f32; 2]>,
    /// MouseEvent.button——按下的指针键（uievents-compat M2 片 1；-1 = move 无变化）。
    pub button: Option<i16>,
    /// MouseEvent.buttons——按下键位掩码（down=1、up/move=0）。
    pub buttons: Option<u16>,
    /// UIEvent.detail——点击计数（dblclick=2）。
    pub detail: Option<u32>,
    /// MouseEvent.relatedTarget——over/out/enter/leave 对侧元素唯一选择器。
    pub related_target: Option<String>,
    /// Event.bubbles——缺省由 shim 分支按事件类型决定（enter/leave false）；显式覆盖。
    pub bubbles: Option<bool>,
    /// PointerEvent.pointerType——缺省 'mouse'。
    pub pointer_type: Option<String>,
    /// PointerEvent.pointerId——uievents-compat 尾簇 11：None = 缺省（UA 指针 1）；
    /// Some(-1) = 非指针生成（click() API / Enter 激活，PE spec）。
    pub pointer_id: Option<i32>,
    /// 拖放会话 id——dnd-compat M3：shim `__zwDragSessions[id]` 定位同会话共享 DataTransfer
    /// 实例（dragstart→dragend 同一对象，HTML dnd processing model）；None = 非 drag* 事件。
    pub data_transfer_id: Option<u64>,
    /// MouseEvent.movementX——指针锁定兼容 M3 s2：自上一 mouse 事件的 screen 坐标差
    /// （Pointer Lock spec `dom-mouseevent-movementx`，不限锁定态）；缺省 0。
    pub movement_x: i64,
    /// MouseEvent.movementY——同上，Y 轴位移。
    pub movement_y: i64,
}

/// JS 单引号字符串字面量转义（`'` `\` `\n` `\r`）。
///
/// t6（siteopt qq-20261016-r1）pub 导出：renderer automation `Runtime.evaluate`
/// 语句序列修复（间接 eval 字面量包装）与 script_gen 既有包装同源复用。
pub fn escape_js_string(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\'', "\\'")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}

/// 生成在 V8 中派发 DOM 事件的脚本片段。
pub fn script_dispatch_dom_event(selector: &str, event_type: &str, detail: Option<&DomEventDetail>) -> String {
    let esc_sel = escape_js_string(selector);
    let esc_ty = escape_js_string(event_type);
    let detail_json = match detail {
        None => "null".to_string(),
        Some(d) => {
            let key = d
                .key
                .as_deref()
                .map(|k| format!("'{}'", escape_js_string(k)))
                .unwrap_or_else(|| "null".to_string());
            let code = d
                .code
                .as_deref()
                .map(|c| format!("'{}'", escape_js_string(c)))
                .unwrap_or_else(|| "null".to_string());
            let submitter = d
                .submitter
                .as_deref()
                .map(|s| format!("'{}'", escape_js_string(s)))
                .unwrap_or_else(|| "null".to_string());
            let data = d
                .data
                .as_deref()
                .map(|value| format!("'{}'", escape_js_string(value)))
                .unwrap_or_else(|| "null".to_string());
            let input_type = d
                .input_type
                .as_deref()
                .map(|value| format!("'{}'", escape_js_string(value)))
                .unwrap_or_else(|| "null".to_string());
            let is_composing = d.is_composing;
            let shift_key = d.shift_key;
            let ctrl_key = d.ctrl_key;
            let alt_key = d.alt_key;
            let meta_key = d.meta_key;
            let client_x = d.client_x.map(|v| format!("{v}")).unwrap_or_else(|| "null".to_string());
            let client_y = d.client_y.map(|v| format!("{v}")).unwrap_or_else(|| "null".to_string());
            let drag_anchor = d
                .document_drag_anchor
                .filter(|coords| coords.iter().all(|coord| coord.is_finite()))
                .map_or_else(|| "null".to_string(), |[x, y]| format!("[{x},{y}]"));
            // uievents-compat M2 片 1：指针字段透传（null = 缺省由 shim 分支按事件类型定）。
            let button = d.button.map(|v| format!("{v}")).unwrap_or_else(|| "null".to_string());
            let buttons = d.buttons.map(|v| format!("{v}")).unwrap_or_else(|| "null".to_string());
            let detail_count = d.detail.map(|v| format!("{v}")).unwrap_or_else(|| "null".to_string());
            let related_target = d
                .related_target
                .as_deref()
                .map(|s| format!("'{}'", escape_js_string(s)))
                .unwrap_or_else(|| "null".to_string());
            let bubbles = d.bubbles.map(|v| format!("{v}")).unwrap_or_else(|| "null".to_string());
            let pointer_type = d
                .pointer_type
                .as_deref()
                .map(|s| format!("'{}'", escape_js_string(s)))
                .unwrap_or_else(|| "null".to_string());
            // uievents-compat 尾簇 11：pointerId 透传（null = shim 分支缺省——UA 指针 1）。
            let pointer_id = d
                .pointer_id
                .map(|v| format!("{v}"))
                .unwrap_or_else(|| "null".to_string());
            // dnd-compat M3：dataTransferId 透传（null = 非 drag* 事件，shim drag 分支不触）。
            let data_transfer_id = d
                .data_transfer_id
                .map(|v| format!("{v}"))
                .unwrap_or_else(|| "null".to_string());
            // pointerlock-compat M3 s2：movementX/Y 位移流透传（i64 缺省 0）。
            let movement_x = d.movement_x;
            let movement_y = d.movement_y;
            // 刀k296：legacy 键码透传（null = 缺省 0——shim KeyboardEvent 分支读 null
            // 落 0；页内构造面不经此通道零变化）。
            let key_code = d.key_code.map(|v| format!("{v}")).unwrap_or_else(|| "null".to_string());
            let which = d.which.map(|v| format!("{v}")).unwrap_or_else(|| "null".to_string());
            format!(
                "{{key:{key},code:{code},keyCode:{key_code},which:{which},submitter:{submitter},data:{data},inputType:{input_type},isComposing:{is_composing},shiftKey:{shift_key},ctrlKey:{ctrl_key},altKey:{alt_key},metaKey:{meta_key},clientX:{client_x},clientY:{client_y},documentDragAnchor:{drag_anchor},button:{button},buttons:{buttons},detail:{detail_count},relatedTarget:{related_target},bubbles:{bubbles},pointerType:{pointer_type},pointerId:{pointer_id},dataTransferId:{data_transfer_id},movementX:{movement_x},movementY:{movement_y}}}"
            )
        }
    };
    format!("__zw_dispatch_event('{esc_sel}', '{esc_ty}', {detail_json})")
}

/// 构造「宿主 change-on-blur 补派（s128/s129 双账去重）」脚本。shim 三处 change-on-blur 臂
///（part04 `blur()`/焦点迁移、part06 `__zw_host_blur`）派发 change 时置 `_zwBlurChangeFiredSel`
/// 闩；宿主 legacy 账（`blur_target`/`sync_js_blur` 的 value_changed 补派）用本脚本：同一失焦
/// 闩命中 → 消费闩跳过（防同 transition 双 change——ZRG-2026-10-31 parity toggle/button
/// events 门禁双派根因）；shim 臂未派（闩不匹配/缺臂/kill-switch 关断）→ 照常派发，宿主账
/// 独立兜底不丢事件。获焦相位（part04 focus()/part06 `__zw_host_focus`）落定时清闩防陈旧。
pub fn script_dispatch_change_on_blur(selector: &str) -> String {
    let esc_sel = escape_js_string(selector);
    let dispatch = script_dispatch_dom_event(selector, "change", None);
    format!(
        "if(globalThis._zwBlurChangeFiredSel==='{esc_sel}'){{globalThis._zwBlurChangeFiredSel=null;}}else{{{dispatch}}}"
    )
}

/// 构造「设置 document.readyState 状态宿」的脚本（t8m，spec `dom-document-readystate`）。
/// 写 shim 全局 `__zwReadyState`——页面可见 shim document 的 readyState getter（part06.js）
/// 读该全局（`dom_bindings/document.rs` native 模板不读它，按 run_script 模型保持固定值），
/// 未注入/非字符串/非规范三态值缺省 "complete"。宿主在页面脚本阶段起点提交
///（state="loading"），与首条页面脚本同执行通道 FIFO 保序（renderer 走
/// `execute_script_direct_priority` 同步执行，保证先于阶段脚本）。
pub fn script_set_ready_state(state: &str) -> String {
    let st = escape_js_string(state);
    format!("try{{globalThis.__zwReadyState='{st}';}}catch(_e){{}}")
}

/// 构造「readyState 过渡 + document readystatechange 派发」的原子单提交脚本（t8m，
/// spec HTML §the end：readystatechange 于 DOMContentLoaded 后（"interactive"）与
/// window load 前（"complete"）各派发一次，fires at the Document）。
/// 赋值与派发在同一脚本串内顺序完成，保证 handler 内读到的 readyState 与过渡值一致、
/// 事件恰一次；readystatechange 不冒泡不可取消（shim `__zw_dispatch_event` 的
/// readystatechange 分支硬编码 bubbles:false/cancelable:false）。
pub fn script_transition_ready_state(state: &str) -> String {
    format!(
        "{};{}",
        script_set_ready_state(state),
        script_dispatch_dom_event("html", "readystatechange", None)
    )
}

/// 构造「设置页面可见性状态」的裸赋值脚本（后台资源生命周期 M3，HTML Page Visibility API）。
/// 仅写全局态 `globalThis.__ZW_HIDDEN`（shim hidden/visibilityState getter 的数据源），
/// 不派发事件——跨导航重注入场景（新文档初态）无可见性过渡语义（spec：visibilitychange
/// 只在 state 变化时 fire at the Document，导航产生的是新 Document）。
pub fn script_set_visibility_state(hidden: bool) -> String {
    format!("try{{globalThis.__ZW_HIDDEN={hidden};}}catch(_e){{}}")
}

/// 构造「可见性过渡 + visibilitychange 派发」的原子单提交脚本。赋值与派发在同一脚本串内
/// 顺序完成，保证 handler 内读到的 hidden/visibilityState 与过渡值一致、事件恰一次；
/// visibilitychange 不冒泡不可取消（HTML spec：fire at the Document），由 shim 全局钩子
/// `__zw_dispatch_visibilitychange` 派发（part06.js，形态同 `_firePointerLockEvent`）。
pub fn script_set_visibility(hidden: bool) -> String {
    format!(
        "{};if(typeof __zw_dispatch_visibilitychange==='function')try{{__zw_dispatch_visibilitychange();}}catch(_e2){{}}",
        script_set_visibility_state(hidden)
    )
}

/// 构造「派发过渡事件」的脚本（R3248 transitionend + R3252 transitionrun/transitionstart，CSS Transitions）。
/// 宿主在过渡创建/启动/完成帧（`TransitionClock::drain_just_run` / `drain_just_started` /
/// `drain_just_finished` → pipeline `take_pending_transition_events`）执行：`querySelector(selector)` 取唯一
/// 目标元素（`unique_selector_for_node` 保证唯一；stale 已移除 → null guard），
/// `new TransitionEvent(event_type, {propertyName, elapsedTime, bubbles:true})` 派发。
/// `event_type` = `'transitionrun'`（创建，可能 delay 期）/ `'transitionstart'`（delay 过后活跃）/ `'transitionend'`
/// （完成）；三者 init dict 完全相同（CSS Transitions §transitionrun / §transitionstart / §transitionend），
/// 仅事件名不同。TransitionEvent 构造器在 shim part05:1380 注册。UI 编排回调（fade-out 后删元素）依赖。
pub fn script_dispatch_transition_event(selector: &str, event_type: &str, property: &str, elapsed: f64) -> String {
    let sel = escape_js_string(selector);
    let ty = escape_js_string(event_type);
    let prop = escape_js_string(property);
    // elapsed 为有限非负 f64（transition.duration）；直接内嵌数值（非字符串，免转义）。
    let elapsed_str = if elapsed.is_finite() && elapsed >= 0.0 {
        format!("{elapsed}")
    } else {
        "0".to_string()
    };
    format!(
        "(function(){{var _e=document.querySelector('{sel}');if(_e){{try{{if(typeof _zwQueryWrapIdentity==='function')_e=_zwQueryWrapIdentity('{sel}');_e.dispatchEvent(new TransitionEvent('{ty}',{{propertyName:'{prop}',elapsedTime:{elapsed_str},bubbles:true}}));}}catch(_x){{}}\
         try{{if(typeof __zw_dispatch_prefixed_alias==='function')__zw_dispatch_prefixed_alias(_e,'{ty}','{prop}',{elapsed_str});}}catch(_x2){{}}}}}})();"
    )
}

/// 构造「派发动画事件」的脚本（R3249 animationend + R3250 animationiteration + R3251 animationstart，CSS Animations）。
/// 宿主在动画启动/完成/迭代边界帧（`AnimationClock::drain_just_started` / `drain_just_finished` /
/// `drain_just_iterated` → pipeline `take_pending_animation_events`）执行：`querySelector(selector)` 取唯一
/// 目标元素，`new AnimationEvent(event_type, {animationName, elapsedTime, bubbles:true})` 派发。
/// `event_type` = `'animationstart'`（首次进入活跃间隔，elapsedTime=0）/ `'animationend'`（有限动画完成）/
/// `'animationiteration'`（迭代边界，infinite 循环回调）；三者 init dict 完全相同
/// （CSS Animations §animationstart / §animationend / §animationiteration），仅事件名不同。
/// 派发前咨询 shim `__zw_anim_engine_fired`（刀76）：返回 true 时跳过派发与前缀
/// 别名（已接管槽对迟到/重复引擎事件的抑制裁决，css-animations-2 §event-dispatch）。
/// AnimationEvent 构造器在 shim part05:1383 注册。
pub fn script_dispatch_animation_event(selector: &str, event_type: &str, name: &str, elapsed: f64) -> String {
    let sel = escape_js_string(selector);
    let ty = escape_js_string(event_type);
    let nm = escape_js_string(name);
    let elapsed_str = if elapsed.is_finite() && elapsed >= 0.0 {
        format!("{elapsed}")
    } else {
        "0".to_string()
    };
    format!(
        "(function(){{var _sup=false;var _e=document.querySelector('{sel}');if(_e){{try{{if(typeof _zwQueryWrapIdentity==='function')_e=_zwQueryWrapIdentity('{sel}');\
         try{{if(typeof __zw_anim_engine_fired==='function')_sup=!!__zw_anim_engine_fired('{sel}','{ty}','{nm}',_e);}}catch(_xM){{}}\
         if(!_sup)_e.dispatchEvent(new AnimationEvent('{ty}',{{animationName:'{nm}',elapsedTime:{elapsed_str},bubbles:true}}));}}catch(_x){{}}}}\
         if(_e&&!_sup){{try{{if(typeof __zw_dispatch_prefixed_alias==='function')__zw_dispatch_prefixed_alias(_e,'{ty}','{nm}',{elapsed_str});}}catch(_x2){{}}}}}})();"
    )
}

/// 构造「批量原子派发动画事件」的脚本（刀71，css-animations §animationstart/§animationend/
/// §animationiteration 事件派发序）。逐事件单脚本派发时，前序脚本的监听器可同步变更 DOM
/// （async_test cleanup 的 removeChild 等）使 live DOM 位置漂移，同批后续脚本的
/// `querySelector(旧 selector)` 错投兄弟元素（WPT dom/events/EventListener-invoke-legacy
/// 「unexpected animationend event」实证：同批 transitionend 脚本内 removeChild 后，
/// animationend 脚本按旧 nth-child 错投/落空）。批量脚本先把全部目标解析为元素引用
/// （对象引用免疫后续位移），再逐个派发；单事件语义逐项一致（`_zwQueryWrapIdentity`
/// 包装解析 + 标准 `AnimationEvent` + `__zw_dispatch_prefixed_alias` 前缀别名）。
/// `events` 元组 = (selector, event_type, animationName, elapsedTime)。
pub fn script_dispatch_animation_events_batch(events: &[(String, String, String, f64)]) -> String {
    script_dispatch_events_batch_impl(events, "AnimationEvent", "animationName")
}

/// 构造「批量原子派发过渡事件」的脚本（刀71，css-transitions §transitionrun/
/// §transitionstart/§transitionend）。目标解析与派发序的批内原子化理由同
/// [`script_dispatch_animation_events_batch`]；单事件语义与
/// [`script_dispatch_transition_event`] 一致。
/// `events` 元组 = (selector, event_type, propertyName, elapsedTime)。
pub fn script_dispatch_transition_events_batch(events: &[(String, String, String, f64)]) -> String {
    script_dispatch_events_batch_impl(events, "TransitionEvent", "propertyName")
}

/// [`script_dispatch_animation_events_batch`] / [`script_dispatch_transition_events_batch`]
/// 共用模板：仅事件构造器与 init dict 键名不同。
fn script_dispatch_events_batch_impl(events: &[(String, String, String, f64)], ctor: &str, init_key: &str) -> String {
    let items: Vec<String> = events
        .iter()
        .map(|(selector, event_type, name, elapsed)| {
            let elapsed = *elapsed;
            let elapsed_str = if elapsed.is_finite() && elapsed >= 0.0 {
                format!("{elapsed}")
            } else {
                "0".to_string()
            };
            format!(
                "['{}','{}','{}',{}]",
                escape_js_string(selector),
                escape_js_string(event_type),
                escape_js_string(name),
                elapsed_str
            )
        })
        .collect();
    format!(
        "(function(){{var _zwIsAnimCtor={is_anim};var EV=[{items}];var TG=[];for(var i=0;i<EV.length;i++){{var t=null;try{{t=document.querySelector(EV[i][0]);if(t&&typeof _zwQueryWrapIdentity==='function')t=_zwQueryWrapIdentity(EV[i][0]);}}catch(_x){{}}TG.push(t);}}\
         for(var i=0;i<EV.length;i++){{var _e=TG[i];if(!_e)continue;var e=EV[i];var _sup=false;\
         try{{if(_zwIsAnimCtor&&typeof __zw_anim_engine_fired==='function')_sup=!!__zw_anim_engine_fired(EV[i][0],e[1],e[2],_e);}}catch(_xM){{}}\
         if(!_sup)try{{_e.dispatchEvent(new {ctor}(e[1],{{'{init_key}':e[2],elapsedTime:e[3],bubbles:true}}));}}catch(_x){{}}\
         if(!_sup)try{{if(typeof __zw_dispatch_prefixed_alias==='function')__zw_dispatch_prefixed_alias(_e,e[1],e[2],e[3]);}}catch(_x2){{}}}}}})();",
        items = items.join(","),
        ctor = ctor,
        init_key = init_key,
        is_anim = if ctor == "AnimationEvent" { "true" } else { "false" },
    )
}

/// 构造「用户滚动」注入脚本（R3253，UI Events §scroll via user input）。宿主（renderer `handle_scroll_event`）
/// 在收到 browser IPC `ScrollEventParams { delta_x, delta_y }`（用户滚轮/触摸/键盘滚动）时执行：调内部钩子
/// `__zw_user_scroll(dx, dy)`（part01.js）——更新 `_winScroll`（使 `window.scrollY/scrollX` 跟踪用户滚动）+
/// 派 'scroll' 事件（infinite scroll / lazy load / sticky nav / parallax 的**用户滚动**触发依赖）。
///
/// 走内部钩子而非 `globalThis.scrollBy`：绕过页面可能覆写的 `scrollBy`（real browser 的 scroll 事件由实际
/// 滚动派发，不受页面 JS 影响）。`typeof` 守卫防 shim 未安装（无页面 / JS 未启）时 ReferenceError 中断。
/// delta 有限数值；NaN/负经 `__zw_user_scroll` 内部 `Number(dx)||0` 与 `_zwApplyScroll` 的 `<0` clamp 归一。
pub fn script_user_scroll(delta_x: f64, delta_y: f64) -> String {
    let dx = if delta_x.is_finite() { delta_x } else { 0.0 };
    let dy = if delta_y.is_finite() { delta_y } else { 0.0 };
    format!("if(typeof __zw_user_scroll==='function')__zw_user_scroll({dx},{dy});")
}

/// 构造「视口尺寸变化」注入脚本（R3254，CSSOM View §resizing / UI Events §resize）。宿主（renderer
/// `handle_set_viewport`）在收到 browser IPC `SetViewportParams { width, height }` 时执行：调内部钩子
/// `__zw_user_resize(w, h)`（part01.js）——更新 `innerWidth/innerHeight`（+ outer，headless outer≈inner）
/// 使响应式 JS 读到新尺寸 + 派 'resize' 事件到 window（`window.addEventListener('resize')` / innerWidth
/// watcher / matchMedia 触发依赖）。typeof 守卫防 shim 未安装时 ReferenceError。w/h 有限数值；NaN/负经
/// `__zw_user_resize` 内部归一。
pub fn script_user_resize(width: f64, height: f64) -> String {
    let w = if width.is_finite() { width } else { 0.0 };
    let h = if height.is_finite() { height } else { 0.0 };
    format!("if(typeof __zw_user_resize==='function')__zw_user_resize({w},{h});")
}

/// 构造「经原生绑定派发 DOM 事件」的脚本（P1b host→page native 派发，R3121；event 对象丰富化 R3124）。
/// 宿主在 `native_dom` 开启时于 polyfill 派发（[`script_dispatch_dom_event`]）**之外额外**执行：
/// 经 `__zw_native_query_selector(sel)` 解析目标节点（返 native 元素对象，internal slot 存 NodeId）
/// → 调原生 `dispatchEvent(event)`，触发该节点经 native `addEventListener` 注册的监听器（存于
/// engine `dom_bindings::gc::LISTENERS`，polyfill `__zw_dispatch_event` 不达，闭合 S4 host 驱动半边）。
///
/// **event 对象（R3124）**：不再是 bare `{type}`，而带 `target`/`currentTarget`（= 目标节点 `t`，解锁
/// `e.target`/`e.currentTarget` 高频读——事件委托 / 区域检测 / 框架钩子）+ `bubbles:true`（UI 事件
/// click/input/change/submit/keydown 默认冒泡；native `dispatchEvent` 本身**不冒泡**——R3109 限制，
/// bubbles 字段仅为监听器可读的语义标记，真实冒泡待后续）。闭合 R3121 限制①。
///
/// **typeof 守卫**：`__zw_native_query_selector` 仅 native 绑定安装时定义（WebView 进程内沙箱）；
/// 未安装（生产 worker 沙箱，L2 前）→ 守卫 early-return no-op，**避免 ReferenceError 中断派发**
///（信任边界输入校验：生成的串可安全注入任意沙箱）。无匹配节点（querySelector 返 null）→ 第二层
/// 守卫 no-op。选择器 / 事件类型经 [`escape_js_string`] 安全嵌入。复用既有 native 工厂 + dispatchEvent
/// 绑定，零新 engine 代码。
pub fn script_dispatch_native_event(selector: &str, event_type: &str) -> String {
    let esc_sel = escape_js_string(selector);
    let esc_ty = escape_js_string(event_type);
    format!(
        "(function(){{if(typeof __zw_native_query_selector!=='function')return;\
var t=__zw_native_query_selector('{esc_sel}');\
if(t)t.dispatchEvent({{type:'{esc_ty}',target:t,currentTarget:t,bubbles:true}});}})()"
    )
}

/// 生成「合成指针悬停迁移」脚本（uievents-compat M2 片 1，2026-10-03）。宿主在
/// 指针悬停目标变化时执行：调 shim 钩子 `__zw_pointer_move(sel, x, y)`（part06.js）
/// ——跨界时派发 over/out/enter/leave 边界序（relatedTarget 对侧；enter/leave 不冒泡），
/// 随后在新目标上派 pointermove/mousemove 对。宿主侧悬停态自持（webview `pointer_over`）。
/// pointerlock-compat M3 s2：`movement_x`/`movement_y` 为自上一指针位置的位移
/// （Pointer Lock spec `dom-mouseevent-movementx`），第 4 参 chordBtn 传 undefined
/// 保持原槽位，位移落第 5/6 参。
pub fn script_pointer_move(selector: &str, client_x: f32, client_y: f32, movement_x: i64, movement_y: i64) -> String {
    let sel = escape_js_string(selector);
    format!(
        "if(typeof __zw_pointer_move==='function')__zw_pointer_move('{sel}',{client_x},{client_y},undefined,{movement_x},{movement_y});"
    )
}

/// 生成「mutation 驱动悬停重结算」脚本（uievents-compat 尾簇 8）。runner 在探测环
/// 发现悬停失效（`__zw_ptr_hover_dirty()`）并以 fresh gBCR 命中测试后调用：调 shim
/// `__zw_mut_hover_settle(sel, x, y)`（part06.js）——命中与现悬停不同 → 补跨界序
/// （双层 pointer/compat mouse；只派边界序不派 move 对——spec 的 mutation 触发
/// 重算不合成 move）。
pub fn script_mut_hover_settle(selector: &str, client_x: f32, client_y: f32) -> String {
    let sel = escape_js_string(selector);
    format!("if(typeof __zw_mut_hover_settle==='function')__zw_mut_hover_settle('{sel}',{client_x},{client_y});")
}

/// 生成「Actions down 步序列」脚本（uievents-compat M3，2026-10-03）。runner 把
/// Actions 链逐步重放为宿主命令——down 步调 shim
/// `__zw_pointer_down_sequence(sel, x, y, pointerType, button)`（part06.js）：悬停迁移
/// 跨界序 → pointerdown →（未取消时）mousedown → [contextmenu（右键）]；页内
/// listener 在 pointerdown 里 setPointerCapture 后，后续 move/up 步按捕获路由。
pub fn script_pointer_down_sequence(
    selector: &str,
    client_x: f32,
    client_y: f32,
    pointer_type: &str,
    button: i16,
    pseudo_name: &str,
) -> String {
    let sel = escape_js_string(selector);
    let pty = escape_js_string(pointer_type);
    let pse = escape_js_string(pseudo_name);
    format!(
        "if(typeof __zw_pointer_down_sequence==='function')__zw_pointer_down_sequence('{sel}',{client_x},{client_y},'{pty}',{button},'{pse}');"
    )
}

/// 生成「Actions up 步序列」脚本（uievents-compat M3）。up 步调 shim
/// `__zw_pointer_up_sequence(upSel, downSel, x, y, pointerType, button, chain)`（part06.js）：
/// pointerup →（未取消时）mouseup → click/auxclick 组合（同目标连击 dblclick；
/// 跨目标 click@最近公共祖先；非主键 auxclick）。downSel = down 步的命中元素选择器
/// （click 组合的 down 侧落点；空串回落 shim 内记录值）。chain = up 落点祖先选择器
/// 链（'|' 分隔，近祖优先——touch 抬起悬停拆除的 leave 锚回退）。pseudoName = up
/// 解析点伪元素类名（刀109' Face D——空串 = 伪元素已移除/未命中，mouseup/click
/// pseudoTarget 槽显式 null）。
pub fn script_pointer_up_sequence(
    up_selector: &str,
    down_selector: &str,
    client_x: f32,
    client_y: f32,
    pointer_type: &str,
    button: i16,
    ancestor_chain: &str,
    pseudo_name: &str,
) -> String {
    let up = escape_js_string(up_selector);
    let down = escape_js_string(down_selector);
    let pty = escape_js_string(pointer_type);
    let chain = escape_js_string(ancestor_chain);
    let pse = escape_js_string(pseudo_name);
    format!(
        "if(typeof __zw_pointer_up_sequence==='function')__zw_pointer_up_sequence('{up}','{down}',{client_x},{client_y},'{pty}',{button},'{chain}','{pse}');"
    )
}

/// 构造「调用 form.reset()」的 shim 脚本（P1a form reset，R3050）。宿主在 reset 按钮被 click 时执行：
/// 解析 form 选择器 → 经 `Symbol.for('zw-form-reset')` 内部通道调 R3048 reset 闭包（dispatch cancelable
/// 'reset' 事件 + 未 preventDefault 则把控件恢复 defaultValue/defaultChecked/defaultSelected）。
/// 复用 R3048 全部 reset 语义（防重复实现）。s433：HTMLFormElement 具名访问带
/// [OverrideBuiltins]（named-first），`name=reset` 控件会遮蔽 `f.reset` 属性（spec/Chrome 同行为），
/// 故主通道走 Symbol（Symbol 键不入 named gate，不可遮蔽）；`typeof f.reset==='function'` 仅作
/// 非遮蔽页回落。选择器经 `escape_js_string` 安全嵌入。form 不存在或两者均非函数 → no-op（guard 防 throw）。
pub fn script_call_form_reset(form_selector: &str) -> String {
    let esc = escape_js_string(form_selector);
    format!(
        "(function(){{var f=document.querySelector('{esc}');if(!f)return;var r=null;\
try{{r=f[Symbol.for('zw-form-reset')];}}catch(_e){{}}\
if(typeof r==='function')r();else if(typeof f.reset==='function')f.reset();}})()"
    )
}

/// 构造不派发页面事件的 UA 表单重置脚本。
///
/// JavaScript 被禁用时，用户代理仍须恢复表单控件默认状态，但不得调用页面
/// `reset` listener。恢复规则与 shim `form.reset()` 的未取消分支保持一致。
/// s433：控件集合经 `Symbol.for('zw-form-elements')` 内部通道取——named-first 后
/// `name=elements` 控件遮蔽 `f.elements`（[OverrideBuiltins]），属性读通道不再可达集合。
/// https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#resetting-a-form
pub fn script_reset_form_controls(form_selector: &str) -> String {
    let esc = escape_js_string(form_selector);
    format!(
        "(function(){{\
var f=document.querySelector('{esc}');if(!f)return;var cs=null;\
try{{cs=f[Symbol.for('zw-form-elements')];}}catch(_e){{}}\
if(!cs||!cs.length)return;\
for(var i=0;i<cs.length;i++){{var c=cs[i],t=c.tagName;\
if(t==='TEXTAREA'||t==='OUTPUT')c.value=c.defaultValue;\
else if(t==='INPUT'){{var k=c.type;\
if(k==='checkbox'||k==='radio')c.checked=c.defaultChecked;\
else if(k!=='submit'&&k!=='reset'&&k!=='button'&&k!=='image'&&k!=='file')c.value=c.defaultValue;\
}}else if(t==='SELECT'){{var os=c.options;for(var j=0;os&&j<os.length;j++)os[j].selected=os[j].defaultSelected;}}\
if(typeof __zw_clear_user_edited==='function')__zw_clear_user_edited(c);\
}}\
}})()"
    )
}

/// 构造 checkbox 用户激活的 checkedness 更新脚本。
///
/// 必须经 IDL `.checked=` setter，而不是宿主直接改内容属性；setter 会捕获
/// dirty checkedness 对应的 `defaultChecked` 基线，供后续 `form.reset()` 恢复。
/// https://html.spec.whatwg.org/multipage/input.html#checkbox-state-(type=checkbox)
pub fn script_toggle_checkbox_checked(selector: &str) -> String {
    let esc = escape_js_string(selector);
    format!("(function(){{var e=document.querySelector('{esc}');if(e)e.checked=!e.checked;}})()")
}

/// 构造 radio 用户激活的 checkedness 更新脚本。
///
/// 同 name 组成员均经 IDL `.checked=` setter 更新，确保每个成员保留各自的
/// defaultChecked 基线；目标最终 checked，其他同组成员 unchecked。
/// https://html.spec.whatwg.org/multipage/input.html#radio-button-state-(type=radio)
pub fn script_select_radio_checked(selector: &str) -> String {
    let esc = escape_js_string(selector);
    format!(
        "(function(){{\
var t=document.querySelector('{esc}');if(!t||t.checked)return;\
var n=t.getAttribute('name'),rs=document.querySelectorAll('input[type=radio]');\
for(var i=0;i<rs.length;i++){{var r=rs[i];if(r!==t&&n!==null&&r.getAttribute('name')===n)r.checked=false;}}\
t.checked=true;\
}})()"
    )
}

/// 构造设置 checkbox/radio checkedness 的宿主脚本，不派发事件。
pub fn script_set_control_checked(selector: &str, checked: bool) -> String {
    let esc = escape_js_string(selector);
    let checked = if checked { "true" } else { "false" };
    format!("(function(){{var e=document.querySelector('{esc}');if(e)e.checked={checked};}})()")
}

/// 构造 option selectedness 更新脚本，不派发事件。
///
/// `clear_others` 用于 select-one，按节点身份清除兄弟，避免重复 value 选错 option。
/// 写**内容属性**而非 IDL `.selected=`：R3908b 起 IDL setter 按 spec 只置
/// selectedness+dirty 不反射属性（option-selectedness-script-mutation 断言面），
/// 而宿主激活态以内容属性承载（渲染/序列化/option_activation_snapshot 读取面）。
/// https://html.spec.whatwg.org/multipage/form-elements.html#concept-option-selectedness
pub fn script_set_option_selected(
    option_selector: &str,
    select_selector: &str,
    selected: bool,
    clear_others: bool,
) -> String {
    let option = escape_js_string(option_selector);
    let select = escape_js_string(select_selector);
    let selected = if selected { "true" } else { "false" };
    let clear_others = if clear_others { "true" } else { "false" };
    format!(
        "(function(){{\
var o=document.querySelector('{option}'),s=document.querySelector('{select}');if(!o||!s)return;\
if({clear_others}){{var os=s.options;for(var i=0;i<os.length;i++){{if(os[i]===o)os[i].setAttribute('selected','');else os[i].removeAttribute('selected');}}}}\
else if({selected})o.setAttribute('selected','');else o.removeAttribute('selected');\
}})()"
    )
}

/// 构造 details/dialog open 状态更新脚本。不直接派发事件；DETAILS 侧 toggle 事件
/// 由 shim 的 toggle 任务队列按 spec 排程（R4009），DIALOG 侧无 toggle 语义（R3290）。
pub fn script_set_open(selector: &str, open: bool) -> String {
    let selector = escape_js_string(selector);
    let open = if open { "true" } else { "false" };
    format!("(function(){{var e=document.querySelector('{selector}');if(e)e.open={open};}})()")
}

/// 构造「设置 location.hash」的 shim 脚本（P1a 导航，R3053）。宿主在 `<a href="#...">` 被 click 时执行：
/// 调 shim `location.hash = hash`（R3006：更新 hash + history entry + 派 hashchange 事件 + 触 onhashchange）。
/// headless 无 viewport → 不滚动到锚。hash 经 `escape_js_string` 安全嵌入。
pub fn script_call_set_location_hash(hash: &str) -> String {
    let esc = escape_js_string(hash);
    format!("location.hash='{esc}';")
}

/// 构造「向焦点 input/textarea 注入一个文本字符」的 shim 脚本（P1a form input）。
/// 宿主在 keydown 可打印字符时执行：shim `__zw_text_input(sel, ch)` 把字符 append 到 value
/// （`.value` set 更新缓存 + 记 value 属性 mutation）并派发 'input' 事件。非 input/textarea → no-op。
pub fn script_text_input(selector: &str, key: &str) -> String {
    let esc_sel = escape_js_string(selector);
    let esc_ch = escape_js_string(key);
    format!("__zw_text_input('{esc_sel}', '{esc_ch}')")
}

/// 构造「方向键移动文本控件 caret」的 shim 脚本（s209，html-semantics M2）。
///
/// 键盘默认动作：文本控件（input/textarea）焦点时 ArrowLeft/Right 移动 caret
/// 而非滚动（真实浏览器语义）。shim `__zw_text_caret_move(sel, key)` 消费返回
/// true（宿主跳过滚动默认动作，select 键消费门 s129 同形）；非文本控件或非
/// 方向键返 false 落既有滚动臂。
///
/// 刀k578（wptfyi-html）：`extend` 透传 Shift 修饰位——true 时 shim 移动 focus 端
/// 展开 selection（Shift+Arrow 断言面）；缺省 false 折叠移动与既有调用方零变化。
pub fn script_text_caret_move(selector: &str, key: &str, extend: bool) -> String {
    let esc_sel = escape_js_string(selector);
    let esc_key = escape_js_string(key);
    let esc_extend = if extend { "true" } else { "false" };
    format!("__zw_text_caret_move && __zw_text_caret_move('{esc_sel}', '{esc_key}', {esc_extend})")
}

/// 构造「方向/行端键移动 CE 宿主 caret」的 shim 脚本（B1 切片 3，editing goal
/// d23）。
///
/// 键盘默认动作：contenteditable 编辑宿主焦点时 ArrowLeft/Right（character
/// 步）与 Home/End（lineboundary 块界）移动 caret 而非滚动。shim
/// `__zw_ce_caret_move(key)` 判定 activeElement 是 CE 宿主后经 Selection.modify
/// 移动，消费返回 '1'（宿主跳过滚动默认动作）；非 CE 宿主返 '0' 落既有门。
pub fn script_ce_caret_move(key: &str) -> String {
    let esc_key = escape_js_string(key);
    format!("__zw_ce_caret_move && __zw_ce_caret_move('{esc_key}')")
}

/// 构造「accesskey 组合键激活」的 shim 脚本（刀k578，wptfyi-html）。
///
/// 键盘默认动作：Alt 参与修饰组合（accesskey.js pressAccessKey——非 mac
/// Shift+Alt、mac Ctrl+Opt）的单字符 keydown 未取消时查全文档 `[accesskey]`
/// 匹配目标并触发 option-command picking。shim `__zw_accesskey_action(ch)`
/// 命中返回 '1'（宿主吞字符）；无命中返空串落既有臂。
pub fn script_accesskey_action(ch: &str) -> String {
    let esc_ch = escape_js_string(ch);
    format!("__zw_accesskey_action && __zw_accesskey_action('{esc_ch}')")
}

/// 构造不派发 `input` listener 的 UA 文本插入脚本。
///
/// 仅用于页面 JavaScript 禁用路径；IDL value/selection 状态仍由用户代理更新。
/// https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#concept-textarea/input-relevant-value
pub fn script_text_input_without_event(selector: &str, text: &str) -> String {
    let esc_sel = escape_js_string(selector);
    let esc_text = escape_js_string(text);
    format!(
        "(function(){{var e=document.querySelector('{esc_sel}');\
if(!e||(e.tagName!=='INPUT'&&e.tagName!=='TEXTAREA'))return;\
var v=String(e.value||''),s=Number(e.selectionStart),n=Number(e.selectionEnd);\
if(!Number.isFinite(s))s=v.length;if(!Number.isFinite(n))n=s;\
s=Math.max(0,Math.min(v.length,s));n=Math.max(s,Math.min(v.length,n));\
var x='{esc_text}';globalThis.__zwSkipValueSanitize=true;\
try{{e.value=v.slice(0,s)+x+v.slice(n);}}finally{{globalThis.__zwSkipValueSanitize=false;}}\
var c=s+x.length;if(typeof e.setSelectionRange==='function')e.setSelectionRange(c,c);\
if(typeof __zw_mark_user_edited==='function')__zw_mark_user_edited('{esc_sel}');\
}})()"
    )
}

/// 构造「Backspace 删末字符」的 shim 脚本（P1a form input 编辑互补）。宿主在 keydown
/// Backspace 时执行：shim `__zw_text_delete(sel)` 删 value 末字符并派发 'input' 事件。
pub fn script_text_delete(selector: &str) -> String {
    let esc_sel = escape_js_string(selector);
    format!("__zw_text_delete('{esc_sel}')")
}

/// 构造不派发 `input` listener 的 UA Backspace 脚本。
///
/// 选区非空时删除选区；否则删除 caret 前一个 UTF-16 code unit。
/// https://w3c.github.io/input-events/#input-event-order-during-user-initiated-editing
pub fn script_text_delete_without_event(selector: &str) -> String {
    let esc_sel = escape_js_string(selector);
    format!(
        "(function(){{var e=document.querySelector('{esc_sel}');\
if(!e||(e.tagName!=='INPUT'&&e.tagName!=='TEXTAREA'))return;\
var v=String(e.value||''),s=Number(e.selectionStart),n=Number(e.selectionEnd);\
if(!Number.isFinite(s))s=v.length;if(!Number.isFinite(n))n=s;\
s=Math.max(0,Math.min(v.length,s));n=Math.max(s,Math.min(v.length,n));\
if(s===n){{if(s===0)return;s--;}}\
globalThis.__zwSkipValueSanitize=true;\
try{{e.value=v.slice(0,s)+v.slice(n);}}finally{{globalThis.__zwSkipValueSanitize=false;}}\
if(typeof e.setSelectionRange==='function')e.setSelectionRange(s,s);\
}})()"
    )
}

/// 构造设置文本控件 live value 与 UTF-16 selection 的宿主脚本，不派发事件。
pub fn script_set_text_control_state(
    selector: &str,
    value: &str,
    selection_start: usize,
    selection_end: usize,
) -> String {
    let esc_sel = escape_js_string(selector);
    let esc_value = escape_js_string(value);
    format!(
        "(function(){{var e=document.querySelector('{esc_sel}');\
if(!e||(e.tagName!=='INPUT'&&e.tagName!=='TEXTAREA'))return;\
globalThis.__zwSkipValueSanitize=true;\
try{{e.value='{esc_value}';}}finally{{globalThis.__zwSkipValueSanitize=false;}}\
if(typeof e.setSelectionRange==='function')e.setSelectionRange({selection_start},{selection_end});\
if(typeof __zw_mark_user_edited==='function')__zw_mark_user_edited('{esc_sel}');\
}})()"
    )
}

/// 构造只更新文本控件 UTF-16 selection 的宿主脚本，不修改 live value 或派发事件。
///
/// https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#textFieldSelection
pub fn script_set_text_control_selection(selector: &str, selection_start: usize, selection_end: usize) -> String {
    let esc_sel = escape_js_string(selector);
    format!(
        "(function(){{var e=document.querySelector('{esc_sel}');\
if(!e||(e.tagName!=='INPUT'&&e.tagName!=='TEXTAREA'))return;\
if(typeof e.setSelectionRange==='function')e.setSelectionRange({selection_start},{selection_end});\
}})()"
    )
}

/// 读取文本控件当前 value 与 DOM 选区，返回 JSON 数组字符串。
///
/// 刀64（wptfyi-dom）：mEl（物化形）value/selection 经宿主 store/querySelector
/// 路径不达（探针实证快照读空值→删除族 plan 全 noop）——shim helper
/// `__zw_text_control_state`（td registry 命中 mEl 时读活对象本体）前置，非 mEl
/// 形态返 null 落回原 querySelector 路径零变化。
///
/// https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#textFieldSelection
pub fn script_text_control_snapshot(selector: &str) -> String {
    let esc_sel = escape_js_string(selector);
    format!(
        "(function(){{\
var _k64s=(typeof __zw_text_control_state==='function')?__zw_text_control_state('{esc_sel}'):null;\
if(_k64s)return _k64s;\
var el=document.querySelector('{esc_sel}');\
if(!el)return '';\
return JSON.stringify([String(el.value||''),Number(el.selectionStart||0),Number(el.selectionEnd||0)]);}})()"
    )
}

/// 构造「ForwardDelete 删 caret 后字符/选区」的 shim 脚本（刀64 原子管线）。
///
/// 语义见 shim `__zw_text_forward_delete`（JS 禁用时宿主保持计划管线落穿）。
/// https://w3c.github.io/uievents/#keysDelete
pub fn script_text_forward_delete(selector: &str) -> String {
    let esc_sel = escape_js_string(selector);
    format!("__zw_text_forward_delete('{esc_sel}')")
}

/// 构造「宿主焦点治理」脚本（slice22 focus governance）：宿主驱动焦点迁移（mousedown 默认
/// 动作 / Tab 焦点导航）调 shim 内部钩子 `__zw_host_focus(sel)`（获焦相位：状态同步、派发
/// focus 与 focusin）或 `__zw_host_blur(sel)`（失焦相位：清状态、派发 focusout 与 blur），
/// 一次执行完成「页面可见焦点状态同步（`document.activeElement` 读的 shim `_activeElKey`）
/// 与该相位焦点事件派发」。此前宿主路径只派事件不更状态 → `document.activeElement` 停留在
/// 页面 JS 最后 `focus()` 的元素（「焦点状态报告」与「事件落点」分离）。
///
/// 规范锚：HTML §6.5.2 focusing steps——焦点迁移先更 focused area 再派焦点事件族
/// <https://html.spec.whatwg.org/multipage/interaction.html#focusing-steps>；focus 是 mousedown
/// 的默认动作（UI Events §5.2.2 <https://w3c.github.io/uievents/#focus-event-focus>）。
/// `focus` 为 true 获焦相位、false 失焦相位；事件流与旧 `script_dispatch_dom_event` 逐字节
/// 同通道（shim `__zw_dispatch_event` 同一 UA 通道）。
pub fn script_host_focus(selector: &str, focus: bool) -> String {
    let esc_sel = escape_js_string(selector);
    let hook = if focus { "__zw_host_focus" } else { "__zw_host_blur" };
    format!("if(typeof {hook}==='function'){hook}('{esc_sel}');")
}

/// 构造「报告未捕获脚本错误」的 shim 脚本（R2940 onerror host 集成）。宿主在页面 `<script>` 执行
/// 出错（ScriptError）时执行：shim `__zw_report_error(msg, src, line, col)` 调 legacy window.onerror
///（5-arg 签名）+ 派发 ErrorEvent 'error' 到 window（addEventListener('error') listener），使 Sentry /
/// analytics / GA 等错误上报库的 hook 触发。`message` 取首行（V8 stack trace 多行，window.onerror 的
/// message 为单行）；`source` = 页面 URL；lineno/colno 当前 best-effort 传 0（V8 错误未暴露结构化行列）。
/// https://html.spec.whatwg.org/#runtime-script-errors
pub fn script_report_error(message: &str, source: &str, lineno: u32, colno: u32) -> String {
    let first_line = message.lines().next().unwrap_or("").trim();
    let esc_msg = escape_js_string(first_line);
    let esc_src = escape_js_string(source);
    format!("__zw_report_error('{esc_msg}', '{esc_src}', {lineno}, {colno})")
}

/// 构造「派发 img 元素级 load/error 事件」的 shim 脚本（R2943）。宿主在 img fetch 完成（成功 → "load"，
/// 失败 → "error"）时执行：shim `__zw_dispatch_img_event(absUrl, type)` 按 src 绝对 URL 匹配 `<img>` 元素
/// proxy，用其自身 selector 派发 load/error（保证 listener key 匹配，img.onload/onerror 触发）。`abs_url`
/// = 资源绝对 URL（与 shim 经 `__zw_parse_url` 解析 img.src 的绝对形式比较）；`ty` = "load" / "error"。
pub fn script_dispatch_img_event(abs_url: &str, ty: &str) -> String {
    let esc_url = escape_js_string(abs_url);
    let esc_ty = escape_js_string(ty);
    format!("__zw_dispatch_img_event('{esc_url}', '{esc_ty}')")
}

/// 构造「提交资源元素最终状态」的 shim 脚本。`outcome` 为 `loaded` / `available` /
/// `error`；图片成功时携带固有像素尺寸。shim 负责更新元素 IDL 状态并按元素类型派发规范事件。
/// https://html.spec.whatwg.org/multipage/embedded-content.html#the-img-element
/// https://html.spec.whatwg.org/multipage/media.html#media-elements
pub fn script_commit_resource_element_state(
    tag: &str,
    abs_url: &str,
    outcome: &str,
    natural_width: u32,
    natural_height: u32,
    media_duration_ms: Option<u64>,
) -> String {
    let esc_tag = escape_js_string(tag);
    let esc_url = escape_js_string(abs_url);
    let esc_outcome = escape_js_string(outcome);
    // media-playback M2a：video 容器时长真值（毫秒；None → 'null'——shim 回落
    // headless 近似 duration，测试面零回归）。
    let duration = match media_duration_ms {
        Some(ms) => ms.to_string(),
        None => "null".to_string(),
    };
    format!(
        "__zw_commit_resource_element_state('{esc_tag}', '{esc_url}', '{esc_outcome}', {natural_width}, {natural_height}, {duration})"
    )
}

/// 构造「派发 `<link rel=stylesheet>` 元素级 load/error 事件」的 shim 脚本（R2944）。宿主在样式表 fetch
/// 完成（成功 → "load" / 失败 → "error"）时执行：shim `__zw_dispatch_link_event(absHref, type)` 按 href 绝对
/// URL 匹配 `<link>` 元素 proxy 并用其自身 selector 派发（link.onload/onerror 触发）。
pub fn script_dispatch_link_event(abs_href: &str, ty: &str) -> String {
    let esc_url = escape_js_string(abs_href);
    let esc_ty = escape_js_string(ty);
    format!("__zw_dispatch_link_event('{esc_url}', '{esc_ty}')")
}

/// 构造「批量派发 `<link>` 元素级 load/error 事件」的脚本（P102）。宿主把同批 `(href, type)` 对拼为
/// 单次执行，原序逐对调用 shim `__zw_dispatch_link_event(absHref, type)`——事件序列与逐条提交一致，
/// 但只占用一个 worker 臂：真实站点（github 15+ 样式表，含同 URL 重复）逐条 fire-and-forget 优先臂
/// 组成车队，臂间反复付出视图重建成本（每臂 3.2s→24s→30s 击杀），把 worker 埋分钟级，是导航后
/// 帧停摆/交互失聪的直接根因；单臂化后每批只付一次。同类先例：t2-pb1 fix#6 的 @font-face 批处理。
/// 字符串用单引号字面量（[`escape_js_string`] 转义 `'`）；条目为嵌套 `[url, type]` 对——
/// 扁平数组会让 forEach 把 `p` 迭代成单个字符串，`p[0]/p[1]` 退化为首字符。每条 try/catch
/// 隔离（先例 t2-pb1 fix#6 font-face 批处理）：派发边界 best-effort，与 shim
/// `__zw_dispatch_link_event` 内部兜底等价，单条失败不阻断同批其余条目，不依赖 shim 实现
/// 细节（审查 DEF-1）。
pub fn script_dispatch_link_events_batch(pairs: &[(String, &str)]) -> String {
    let items = pairs
        .iter()
        .map(|(url, ty)| format!("['{}','{}']", escape_js_string(url), escape_js_string(ty)))
        .collect::<Vec<_>>()
        .join(",");
    format!("[{items}].forEach(function(p){{try{{__zw_dispatch_link_event(p[0],p[1]);}}catch(_e){{}}}})")
}

/// 构造「派发外部 `<script src>` 元素级 load/error 事件」的 shim 脚本（R2944）。宿主在外部脚本 fetch 完成
///（成功+执行 → "load" / fetch 失败 → "error"）时执行：shim `__zw_dispatch_script_event(absSrc, type)` 按
/// src 绝对 URL 匹配 `<script>` 元素 proxy 并用其自身 selector 派发（script.onload/onerror 触发）。
pub fn script_dispatch_script_event(abs_src: &str, ty: &str) -> String {
    let esc_url = escape_js_string(abs_src);
    let esc_ty = escape_js_string(ty);
    format!("__zw_dispatch_script_event('{esc_url}', '{esc_ty}')")
}

/// 构造「module 失败报告面」shim 脚本（html-semantics M2 s102）：模块编译/求值失败
/// （fetch 成功后的失败类）——spec：向 window 报异常（report the exception——window
/// error 事件 ev.error 为错误实例；parse/链接失败 SyntaxError、specifier 解析失败
/// TypeError，s103 补 `error_ctor` 形参）且元素照常 fire load（仅网络级取回失败才
/// fire error）。元素按文档序 script 序号定位（extract_script_csp_info 同口径），
/// 适配无 src 的内联模块（有 src 外链模块走 [`script_dispatch_script_event`]）。
/// s381 勘根注记：deferred module 单元（s342 桶）的失败报告在 batch 尾槽位派发
///（post-parse 相位，晚于全部 blocking classic——探针 zz_probe_s380h 实证
/// `p1body → err → p1-catch`，promise_test 体微任务先于尾槽），时序本就 spec 同构，
/// 「报告早于 listener 注册」假设证伪（deferred setTimeout 一拍反而破坏
/// instantiation-error-6/7 与 error-type-1 的文档序交错，A/B 三案 P→F 实证回退）。
/// https://html.spec.whatwg.org/multipage/webappapis.html#run-a-module-script
pub fn script_report_module_failure(msg: &str, script_ordinal: usize, error_ctor: &str) -> String {
    let esc_msg = escape_js_string(msg);
    let esc_ctor = escape_js_string(error_ctor);
    format!(
        "(function(){{try{{\
reportError(new {esc_ctor}('{esc_msg}'));\
}}catch(_e){{}}\
try{{var __zwEl=document.getElementsByTagName('script')[{script_ordinal}];\
if(__zwEl)__zwEl.dispatchEvent(new Event('load'));}}catch(_e){{}}}})()"
    )
}

/// 构造「module 编译失败记账 + 原值复报」shim 脚本（html-semantics M2 s344）：
/// [`script_report_module_failure`] 的 module map 记账变体——parse 失败对象按
/// `cache_key` 记入 `globalThis.__moduleFailures`（首元素构造入表），同键后续
/// module script 元素复报**同对象**不重建（spec：parse error 缓存于 module map，
/// https://html.spec.whatwg.org/multipage/webappapis.html#fetch-a-single-module-script；
/// WPT compilation-error-1 判据 log.every(exn => exn === log[0])）。s344-r2：`dep_keys`
/// 为入口图注册键（调用方按字典序给）——图内既有失败记录优先复报（编译失败源于
/// 依赖 parse 错误时该错误属依赖记录，见函数体注记）。load 派发面与旧臂一致
/// （fetch 成功后的失败类元素照常 fire load）。
pub fn script_report_module_failure_cached(
    msg: &str,
    script_ordinal: usize,
    error_ctor: &str,
    cache_key: &str,
    dep_keys: &[String],
) -> String {
    let esc_msg = escape_js_string(msg);
    let esc_ctor = escape_js_string(error_ctor);
    let esc_key = escape_js_string(cache_key);
    // s344-r2（依赖图失败扫描）：编译失败可能源于**依赖**的 parse 错误（入口自身语法
    // 合法——syntaxerror-nested.js import 已失败的 syntaxerror.js）——spec：该错误属
    // 依赖模块记录的缓存错误，入口加载失败复报**同一对象**（compilation-error-1 判据
    // log.every(exn => exn === log[0])，5 元素 3 个 src 全同源）。扫描先于新建：命中
    // 任一图内键既有失败记录 → 复报该对象且**不再新建**（入口键不落新记录）；全空才
    // 入口键新建。键序由调用方定（webview 按字典序）保证确定性。
    let dep_keys_js = dep_keys
        .iter()
        .map(|k| format!("'{}'", escape_js_string(k)))
        .collect::<Vec<_>>()
        .join(",");
    // s381 勘根注记：失败记账与可观察派发均保持同步（batch 尾槽位相位已 spec 同构，
    // 见 [`script_report_module_failure`] s381 注记——deferred 一拍破坏 ie-6/7 与
    // error-type-1 的元素 load/错误交错文档序，A/B 三案 P→F 实证回退）。
    format!(
        "(function(){{\
globalThis.__moduleFailures=globalThis.__moduleFailures||{{}};\
var K='{esc_key}';\
var __zwErr=globalThis.__moduleFailures[K];\
if(__zwErr===undefined){{var __zwDepKeys=[{dep_keys_js}];\
for(var __zwDi=0;__zwDi<__zwDepKeys.length;__zwDi++){{\
if(globalThis.__moduleFailures[__zwDepKeys[__zwDi]]!==undefined){{\
__zwErr=globalThis.__moduleFailures[__zwDepKeys[__zwDi]];break;}}}}}}\
if(__zwErr===undefined){{__zwErr=new {esc_ctor}('{esc_msg}');globalThis.__moduleFailures[K]=__zwErr;}}\
try{{reportError(__zwErr);}}catch(_e){{}}\
try{{var __zwEl=document.getElementsByTagName('script')[{script_ordinal}];\
if(__zwEl)__zwEl.dispatchEvent(new Event('load'));}}catch(_e){{}}}})()"
    )
}

/// 构造「module 入口失败/缓存预检」前缀（html-semantics M2 切片 344-r2）：入口包装
/// 在 prelude **之前**查失败表与缓存表——
/// ① 入口键已持失败记录（首元素图中止、中间祖先记账或入口自身求值失败）→ 复抛该
///    对象：后续同入口元素零 prelude、零体求值，s255 哨兵原值上报（choice-of-error-3
///    判据：第二元素若照跑 prelude 会重求值图外 fresh 模块 throw?3c——log 翻倍）；
/// ② 入口键已缓存（前序元素已完成求值）→ 跳过 prelude：依赖必然已完成（入口缓存
///    ⟺ 入口图后序全部完成），重复发射仅产生空转记忆化命中；返回值以 `{` 起头，
///    调用方以 `}` 收口包住 prelude。
/// https://html.spec.whatwg.org/multipage/webappapis.html#run-a-module-script
pub fn script_module_entry_precheck(cache_key: &str) -> String {
    let esc_key = escape_js_string(cache_key);
    format!(
        "if(globalThis.__moduleFailures['{esc_key}']!==undefined)throw globalThis.__moduleFailures['{esc_key}'];\nif(globalThis.__moduleCache['{esc_key}']===undefined){{"
    )
}

/// 构造「module 缓存命中探测」表达式（html-semantics M2 切片 344-r2）：宿主在执行
/// 前查入口键缓存态——命中 = 本单元体不再调用（记忆化短路），runner 体尾 load 尾片
/// 死代码 → 元素 load 须由宿主序号派发承担（spec：load 属元素 fetch 完成路径而非
/// 求值，module map 去重只作用求值；nested-imports 判据 log=["1","2"]）。
/// https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
pub fn script_module_cache_probe(cache_key: &str) -> String {
    let esc_key = escape_js_string(cache_key);
    format!("globalThis.__moduleCache['{esc_key}'] !== undefined")
}

/// 构造「module 求值抛错原值报告」shim 脚本（html-semantics M2 s255）：模块体求值
/// 抛出的**原值对象**（宿主侧 try/catch 哨兵 `globalThis.__zwModEvalErrObj` 暂存）
/// 经 `reportError` 原样上报 + 元素照常 fire load（spec：评估失败与编译失败同面——
/// fetch 成功后的失败类）。旧臂 [`script_report_module_failure`] 从 Rust 错误文本
/// 重构 `new SyntaxError(msg)`——应用数据丢失（WPT error-type-3 判据 `log[1].foo`
/// 对 `throw {foo:true}` 原值断言）。返回 '1' 表示有哨兵已上报，'' 表示无（宿主据
/// 此门控 s107 成功臂 load 派发，防双发）。
/// s347：`lineno` = 报告位置——内联模块由宿主取 M2-s2 位置表（原始源开标签行，
/// runner 经 config.csp_script_positions 注入 prepared 空间，避开 harness 内联扭曲）
/// 传入（evaluation-error-5 判据 lineno 16）；0 = 未知位置（旧行为，外链/降级面——
/// 外链模块体行号属模块自身 URL 内坐标，语料无钉面 FIXME）。
/// s359：`filename` = 原值对象的 `fileName` 自有属性（有则透传，无则回落 '' 旧行为）
/// ——JSON 数据模块 parse 失败的 SyntaxError 由 synth 面携带本模块 URL
/// （parse-error-location 判据 `e.filename === parse-error.json` 绝对 URL）；其余
/// 求值抛错（普通 Error 实例）无 `fileName` 属性 → 保持 ''（零位移）。
/// https://html.spec.whatwg.org/multipage/webappapis.html#run-a-module-script
/// https://html.spec.whatwg.org/multipage/webappapis.html#report-the-error
pub fn script_module_eval_error_report(script_ordinal: usize, lineno: u32) -> String {
    format!(
        "(function(){{\
if(globalThis.__zwModEvalErrObj===undefined)return '';\
var __zwErr=globalThis.__zwModEvalErrObj;globalThis.__zwModEvalErrObj=undefined;\
try{{reportError(__zwErr, (__zwErr && __zwErr.fileName) || '', {lineno});}}catch(_e){{}}\
try{{var __zwEl=document.getElementsByTagName('script')[{script_ordinal}];\
if(__zwEl)__zwEl.dispatchEvent(new Event('load'));}}catch(_e){{}}\
return '1';}})()"
    )
}

/// 构造「按文档序 script 序号派发元素级 load/error 事件」的 shim 脚本（html-semantics
/// M2 s103）：module 图网络级取回失败 → 元素 fire error（体不执行、无 window 报告）。
/// 序号口径同 [`script_report_module_failure`]，适配无 src 的内联模块；有 src 外链
/// 模块优先走 [`script_dispatch_script_event`]（src 匹配派发，R2944）。
/// https://html.spec.whatwg.org/multipage/webappapis.html#fetch-a-single-module-script
pub fn script_dispatch_script_event_by_ordinal(script_ordinal: usize, ty: &str) -> String {
    let esc_ty = escape_js_string(ty);
    format!(
        "(function(){{try{{\
var __zwEl=document.getElementsByTagName('script')[{script_ordinal}];\
if(__zwEl)__zwEl.dispatchEvent(new Event('{esc_ty}'));}}catch(_e){{}}}})()"
    )
}

/// 构造「按全量 `<style>` 元素文档序序号派发元素级事件」的 shim 脚本（s412）。宿主在
/// CSP 阻止声明式 CSS module（`<style type=module>`）时执行：序号口径与
/// [`extract_style_elements_csp`] 的全量 `<style>` 元素文档序一致（run 尾统一派发点
/// 页面脚本已执行、listener 已注册）。`ty` = "error"。
pub fn script_dispatch_style_event_by_ordinal(style_ordinal: usize, ty: &str) -> String {
    let esc_ty = escape_js_string(ty);
    format!(
        "(function(){{try{{\
var __zwEl=document.getElementsByTagName('style')[{style_ordinal}];\
if(__zwEl)__zwEl.dispatchEvent(new Event('{esc_ty}'));}}catch(_e){{}}}})()"
    )
}

/// 构造「派发 `securitypolicyviolation` 事件」的 shim 脚本（security-hardening M2-s1，
/// spec CSP3 §report-the-violation——被 CSP 阻止的脚本在其执行点派发违规事件）。
///
/// 调 shim 全局 `__zw_dispatch_securitypolicyviolation`（part06.js：`_makeEvent` 事件 +
/// 字段自有属性 + document 站 `_dispatchWithBubble`，AT_TARGET tgt='doc' + bubble 上行
/// window——document/window watcher 双达；native 构造实例过不了 shim 站内检查，实测
/// R2-s1 探针，故事件形态走 shim 侧）。line/column 刀rpvpos 起由调用方携带源位置
///（静态面 = script_positions 表；运行时面 = shim 捕获包解析值），缺省 0。`source_file`
/// 为 Some 时透传 `sourceFile`（缺省 shim 侧回落 documentURI）；`status_code` 语料
/// 锚定（blocked 元素取报 200，其余面 0）。`sample` 为 Some 时透传 CSP3
/// §create-violation-for-inline-script 的 sample 字段（刀spvsmp——'report-sample'
/// 门控由入队侧预裁，None ＝ 省略字段，事件侧默认 '' 旧形零变化）。字段经
/// [`escape_js_string`] 安全嵌入。
#[allow(clippy::too_many_arguments)]
pub fn script_dispatch_securitypolicyviolation(
    script_ordinal: usize,
    document_uri: &str,
    effective_directive: &str,
    original_policy: &str,
    blocked_uri: &str,
    line: u32,
    column: u32,
    source_file: Option<&str>,
    status_code: u16,
    sample: Option<&str>,
) -> String {
    script_dispatch_securitypolicyviolation_impl(
        script_ordinal,
        document_uri,
        effective_directive,
        original_policy,
        blocked_uri,
        line,
        column,
        source_file,
        status_code,
        sample,
        None,
    )
}

/// 刀rpscr（wptfyi-network report-only 静态 script 门）：RO 违规派发变体——形同
/// [`script_dispatch_securitypolicyviolation`]，追加 `disposition:'report'` 字段
///（CSP3 §report-violation：RO 政策违规只上报不执法；shim 派发器缺省 'enforce'，
/// img/frame RO 通道同字段先例）。脚本照常执行，消费侧不 continue。
pub fn script_dispatch_securitypolicyviolation_report(
    script_ordinal: usize,
    document_uri: &str,
    effective_directive: &str,
    original_policy: &str,
    blocked_uri: &str,
    line: u32,
    column: u32,
    source_file: Option<&str>,
    status_code: u16,
    sample: Option<&str>,
) -> String {
    script_dispatch_securitypolicyviolation_impl(
        script_ordinal,
        document_uri,
        effective_directive,
        original_policy,
        blocked_uri,
        line,
        column,
        source_file,
        status_code,
        sample,
        Some("report"),
    )
}

/// 派发 snippet 生成共用体（enforce/RO 双面）——`disposition` 缺省省略字段（shim
/// 侧缺省 'enforce'，既有调用方字节级零变化）。
#[allow(clippy::too_many_arguments)]
fn script_dispatch_securitypolicyviolation_impl(
    script_ordinal: usize,
    document_uri: &str,
    effective_directive: &str,
    original_policy: &str,
    blocked_uri: &str,
    line: u32,
    column: u32,
    source_file: Option<&str>,
    status_code: u16,
    sample: Option<&str>,
    disposition: Option<&str>,
) -> String {
    let esc_doc_uri = escape_js_string(document_uri);
    let esc_directive = escape_js_string(effective_directive);
    let esc_policy = escape_js_string(original_policy);
    let esc_blocked = escape_js_string(blocked_uri);
    let src_field = source_file
        .map(|f| format!(",sourceFile:'{}'", escape_js_string(f)))
        .unwrap_or_default();
    let sample_field = sample
        .map(|s| format!(",sample:'{}'", escape_js_string(s)))
        .unwrap_or_default();
    let disposition_field = disposition
        .map(|d| format!(",disposition:'{}'", escape_js_string(d)))
        .unwrap_or_default();
    format!(
        "(function(){{try{{\
if(typeof __zw_dispatch_securitypolicyviolation!=='function')return;\
__zw_dispatch_securitypolicyviolation({{\
scriptOrdinal:{script_ordinal},\
documentURI:'{esc_doc_uri}',\
effectiveDirective:'{esc_directive}',\
originalPolicy:'{esc_policy}',\
blockedURI:'{esc_blocked}',\
lineNumber:{line},columnNumber:{column},statusCode:{status_code}{src_field}{sample_field}{disposition_field}}});\
}}catch(_eSpv){{}}}})()"
    )
}

/// 顶层 try-catch 包装捕获的页面脚本错误所写入的 sentinel 全局名。包装器在成功时将其留为
/// `undefined`，抛错时设为错误文本（stack 优先——首行消息 + 栈帧行）。调用方经
/// [`page_script_error_check`] 读取。
pub const PAGE_SCRIPT_ERROR_GLOBAL: &str = "__zw_pgerr__";

/// s335 strict 车道未捕获报告尾——进 catch 臂、哨兵写之后（JS 源文；入 format! 前花括号
/// 加倍，见 [`script_run_classic_page_impl`]）。时序依据：①`reportError` 同步派发 window
/// error 事件（handler 在 catch 内跑——spec report the exception 位置）；②元素 load 经
/// queueMicrotask 延至包装 execute 末检查点——体内微任务（如 evaluation-order-1
/// throw 体 `queueMicrotask` 先于 throw 入队）先于 load 排空。元素引用在 catch 点同步
/// 捕获：`document.currentScript` 由 finally 清理（R3258），微任务窗内已清不可延迟读取。
/// `globalThis.reportError` 缺席（shim 未装）/ currentScript 解析失败均 try 守卫降级。
// s336（报告位置保真）：reportError 五参形——filename=script src（外链原样；内联/无 src 落页面
// URL，spec report-the-exception 的 source 面），行列非零 number（data-url 断言 lineno/colno
// 非 0；包装偏移语义不伪造精确行）；currentScript 同步窗捕获先于报告（R3258 微任务窗内
// 已清不可延迟读取）。
// 占位 `__zw_SRC_EXPR__` 在 escape 前由 impl 替换为宿主字面量（source_url Some 时
// 为 escape 后的 JS 字符串字面量；None 时 ''——falsy 落下方兜底链：元素 src（读空
// 实证面）→ 页面 URL。字符串嵌 JS 字面量不经 format! 花括号语义，先行替换安全）。
const STRICT_UNCAUGHT_REPORT_TAIL: &str = "var _zwCs=document.currentScript;\
try{globalThis.reportError&&globalThis.reportError(__zw_e,__zw_SRC_EXPR__||((_zwCs&&_zwCs.src)||(globalThis.location&&globalThis.location.href)||''),__zw_LINENO_EXPR__,__zw_COLNO_EXPR__);}catch(_zwRe){}\
try{queueMicrotask(function(){\
try{_zwCs&&_zwCs.dispatchEvent(new Event('load'));}catch(_zwLe){}});}catch(_zwQm){}";

/// `var` 声明的 accessor 转导出片段（R201）：get/set 双向转发 eval 绑定——后续脚本
/// 读 `globalThis.NAME` 得当前值，写落回 eval 绑定（WPT dom/common.js 的跨脚本再赋值
/// 流）。仅 strict eval 使用：非 strict 的间接 eval 里 var 本已泄漏为全局数据属性，
/// accessor 重定义会换成 getter，getter 内 `return NAME` 解析到全局属性 = accessor
/// 自身 → 无限递归（lit e2e template_content_fragment_view 回归实证）。
fn var_accessor_export(name: &str) -> String {
    format!(
        "try{{Object.defineProperty(globalThis,'{name}',{{configurable:true,get:function(){{return {name};}},set:function(_zw_v){{{name}=_zw_v;}}}});}}catch(_zw_ex){{}}"
    )
}

/// classic 脚本源首指令序言的 'use strict' 判定（Directive Prologue，
/// https://tc39.es/ecma262/#sec-directive-prologues-early-errors）：前导空白、
/// `//` 行注释与 `/* */` 块注释（含跨行）不产生语句；序言内出现 'use strict'
/// （单/双引号，其后为空或 `;` 起始）即 strict；其他字符串字面量指令（如
/// `"use x";`）之后序言继续，遇非指令语句终止。
///
/// bing-t2（site-optimizer 2026-10-10）：旧「首非空行恰为指令」漏掉前导注释形态
/// ——bing 全站内联脚本 `//<![CDATA[\n"use strict";` 起头，V8 按规范进入 strict
/// eval（顶层 var 困独立变量环境）而导出机制不启动 → `_w/_d/_ge` 全局蒸发、下游
/// 全站 ReferenceError 级联（离线 fixture 复现；真浏览器对照 Chrome `_w`=object）。
fn script_directive_is_strict(code: &str) -> bool {
    let mut in_block_comment = false;
    for line in code.lines() {
        let mut rest = line.trim();
        if in_block_comment {
            match rest.find("*/") {
                Some(end) => {
                    in_block_comment = false;
                    rest = rest[end + 2..].trim_start();
                    if rest.is_empty() {
                        continue;
                    }
                }
                None => continue,
            }
        }
        // 剥离行首交替注释前缀（`/*a*/ /*b*/ "use strict";`）；行注释覆盖至行尾。
        loop {
            if rest.starts_with("//") {
                rest = "";
                break;
            }
            if let Some(stripped) = rest.strip_prefix("/*") {
                match stripped.find("*/") {
                    Some(end) => {
                        rest = stripped[end + 2..].trim_start();
                    }
                    None => {
                        in_block_comment = true;
                        rest = "";
                        break;
                    }
                }
            } else {
                break;
            }
        }
        if rest.is_empty() {
            continue;
        }
        // 候选指令语句：引号起始的字符串字面量；非字符串语句 = 序言终止。
        let quote = match rest.as_bytes().first() {
            Some(b'\'') => '\'',
            Some(b'"') => '"',
            _ => return false,
        };
        let after = &rest[1..];
        let Some(close) = after.find(quote) else {
            return false; // 未闭合（跨行字符串非指令）
        };
        let directive = &after[..close];
        let tail = after[close + 1..].trim_start();
        let directive_like = tail.is_empty() || tail.starts_with(';');
        if directive == "use strict" {
            return directive_like;
        }
        // 字符串后接非 `;` 语法（拼接/调用）不是指令——序言终止。
        if !directive_like {
            return false;
        }
    }
    false
}

/// bing-t2（site-optimizer 2026-10-10）：classic 脚本顶层声明导出的**单遍字符
/// 状态机扫描**，取代旧行首零缩进锚定——minified 脚本全部顶层声明在单行中部
/// （bing #6 的 `};;var _w=window,_d=document,...` @col 26588），行锚扫描全漏。
///
/// 状态：括号深度 `(`/`[`/`{`、单/双引号字符串、模板字面量（`${}` 花括号计数）、
/// 行/块注释、正则字面量（除法/正则歧义按前一有效字符 + 关键字启发式——误判
/// 最坏漏一个导出或经 try 包裹静默 no-op，不改变脚本自身执行语义）。语句边界 =
/// 深度 0 且前一有效字符为起点/`;`/`}`/`)`（`}` 覆盖 if/for/try 块尾，`)` 覆盖
/// `if(x)var y=1;` 无大括号臂）。
///
/// 导出语义逐项沿用既有回执：var 仅 strict 时 accessor 转发（R201 非 strict 数据
/// 属性自递归教训）；const 值快照；let accessor 转发（M2-S2 跨脚本递减可见性）；
/// function/async function/class 恒值导出（R147/R3254/WAB2-M1 的 WPT 依据）；
/// 每名 try 包裹（lit bundle IIFE 内部同名消亡不炸整个后缀）；同名去重。
/// 已知接受缺口（保守方向=漏导出）：`for(var i=..)` 头内声明（深度>0）、
/// `label: var`、顶层块内 var（`{ var x }`——真实浏览器 var 穿块全局，旧行锚
/// 会导出，状态机按深度判定不导出）与解构声明符（`var {x} = lib`——弃链，
/// 见 Name 相 D1 注记）不导出；const/let 多声明符只发布首名；`)` 后 `/` 按正则
/// 处理（`(a)/2` 形态漏导出，正则内容当代码的风险反向更重——D4 权衡）。
fn scan_top_level_decl_exports(code: &str, is_strict: bool) -> String {
    fn is_ident_char(c: char) -> bool {
        c.is_ascii_alphanumeric() || c == '_' || c == '$'
    }
    /// 正则字面量可出现的关键字前缀（`return /x/` vs `a / b`）。
    const REGEX_KEYWORDS: [&str; 13] = [
        "return",
        "typeof",
        "instanceof",
        "in",
        "of",
        "new",
        "delete",
        "void",
        "throw",
        "case",
        "do",
        "yield",
        "await",
    ];
    fn skip_ws_comments(src: &[char], i: &mut usize) {
        let n = src.len();
        loop {
            while *i < n && src[*i].is_whitespace() {
                *i += 1;
            }
            if *i + 1 < n && src[*i] == '/' && src[*i + 1] == '/' {
                while *i < n && src[*i] != '\n' {
                    *i += 1;
                }
                continue;
            }
            if *i + 1 < n && src[*i] == '/' && src[*i + 1] == '*' {
                *i += 2;
                while *i + 1 < n && !(src[*i] == '*' && src[*i + 1] == '/') {
                    *i += 1;
                }
                *i = (*i + 2).min(n);
                continue;
            }
            break;
        }
    }
    /// var 链解析的子阶段：Name=期待声明符名；End=初始化器/表达式（期待深度 0 的
    /// `,` 推进或 `;`/EOF 终结）。
    enum VarPhase {
        Name,
        End,
    }
    fn push_export(out: &mut Vec<String>, seen: &mut std::collections::HashSet<String>, name: &str, accessor: bool) {
        // D3（缺陷首轮）：导出名须是合法 JS 标识符（首字符非数字）——误读的正则/
        // 模式内容可能产生 `2` 之类伪名，值形式 `globalThis.2=2` 是语法错误，会
        // 击杀整个 eval 源（脚本级回归）。
        let mut chars = name.chars();
        let legal = match chars.next() {
            Some(first) => first.is_ascii_alphabetic() || first == '_' || first == '$',
            None => false,
        } && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$');
        if !legal || !seen.insert(name.to_string()) {
            return;
        }
        if accessor {
            out.push(var_accessor_export(name));
        } else {
            out.push(format!("try{{globalThis.{name}={name};}}catch(_zw_ex){{}}"));
        }
    }

    let src: Vec<char> = code.chars().collect();
    let n = src.len();
    let mut out: Vec<String> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut i = 0usize;
    let mut depth: i32 = 0;
    let mut prev_sig: char = '\0'; // 前一有效字符（注释/空白透明）
    let mut last_ident = String::new();
    // ASI：自上一有效 token 以来是否出现过换行（含块注释内换行）——声明关键字
    // 不可能延续表达式，操作数结尾（'x'/`)`/`]`）+ 换行即语句边界（WPT
    // prefixed-animation-event-tests.js 形态：`'use strict'` 无分号 + 注释块 +
    // 换行后的缩进 `function name(`——行锚旧扫描按行首可命中，语句边界判定须补）。
    let mut saw_newline = false;
    // var 链模式：Some((base, phase))——base 为链起始深度，声明符按深度 0（相对 base）
    // 的 `,` 分隔，`;` 消费终结，其他有效字符按 ASI 终结（不消费）。
    let mut var_phase: Option<(i32, VarPhase)> = None;

    while i < n {
        let c = src[i];
        match c {
            '/' if i + 1 < n && src[i + 1] == '/' => {
                while i < n && src[i] != '\n' {
                    i += 1;
                }
            }
            '/' if i + 1 < n && src[i + 1] == '*' => {
                i += 2;
                let start = i;
                while i + 1 < n && !(src[i] == '*' && src[i + 1] == '/') {
                    i += 1;
                }
                if src[start..i].contains(&'\n') {
                    saw_newline = true;
                }
                i = (i + 2).min(n);
            }
            '\'' | '"' => {
                let q = c;
                i += 1;
                while i < n {
                    if src[i] == '\\' {
                        i += 2;
                        continue;
                    }
                    if src[i] == q || src[i] == '\n' {
                        i += 1;
                        break;
                    }
                    i += 1;
                }
                prev_sig = 'x';
                last_ident.clear();
                saw_newline = false;
            }
            '`' => {
                // 模板字面量整体消费到匹配反引号；${} 花括号计数。串内嵌套模板/
                // ${} 内含花括号字符串的极端组合误读方向 = 漏导出（保守），不伪导出。
                i += 1;
                let mut braces = 0i32;
                while i < n {
                    let t = src[i];
                    if t == '\\' {
                        i += 2;
                        continue;
                    }
                    if t == '`' && braces == 0 {
                        i += 1;
                        break;
                    }
                    if t == '$' && i + 1 < n && src[i + 1] == '{' {
                        braces += 1;
                        i += 2;
                        continue;
                    }
                    if t == '{' {
                        braces += 1;
                    } else if t == '}' {
                        braces -= 1;
                    }
                    i += 1;
                }
                prev_sig = 'x';
                last_ident.clear();
                saw_newline = false;
            }
            '/' => {
                // 除法 vs 正则：正则出现于表达式位置（前一有效字符非操作数结尾）或
                // 关键字后。`)`（if 头尾）按正则处理——误判方向 = 多跳一段代码漏导出
                // （保守），避免把正则内容当代码产生伪 accessor。
                let regex_pos = matches!(
                    prev_sig,
                    '\0' | ';'
                        | '('
                        | ')'
                        | '{'
                        | '}'
                        | ','
                        | '='
                        | ':'
                        | '['
                        | '!'
                        | '&'
                        | '|'
                        | '?'
                        | '+'
                        | '-'
                        | '*'
                        | '%'
                        | '<'
                        | '>'
                        | '~'
                        | '^'
                ) || REGEX_KEYWORDS.contains(&last_ident.as_str());
                if regex_pos {
                    i += 1;
                    let mut in_class = false;
                    while i < n {
                        let r = src[i];
                        if r == '\\' {
                            i += 2;
                            continue;
                        }
                        if r == '\n' {
                            break; // 正则不跨行——保守退出
                        }
                        if r == '[' {
                            in_class = true;
                        } else if r == ']' {
                            in_class = false;
                        } else if r == '/' && !in_class {
                            i += 1;
                            while i < n && src[i].is_ascii_alphabetic() {
                                i += 1; // flags
                            }
                            break;
                        }
                        i += 1;
                    }
                    prev_sig = 'x';
                    last_ident.clear();
                    saw_newline = false;
                } else {
                    i += 1;
                    prev_sig = '/';
                    last_ident.clear();
                    saw_newline = false;
                }
            }
            '(' | '[' | '{' => {
                // D1（缺陷首轮）：Name 相遇 `{`/`[` = 解构声明符模式起点
                // （`var { x } = lib` / `var [a] = arr`——合法 var 声明符不可能是
                // 括号开头，成员表达式 `var a[0]` 亦非法）——弃链（模式绑定名不
                // 导出，保守漏导出；否则模式后 `}` `=` 的 RHS 首标识符会命中 Name
                // 相被伪导出为 accessor——实测毒化 globalThis 自身致全页读取栈溢出）。
                if let Some((base, phase)) = var_phase.as_ref()
                    && matches!(*phase, VarPhase::Name)
                    && depth == *base
                {
                    var_phase = None;
                }
                depth += 1;
                prev_sig = c;
                last_ident.clear();
                saw_newline = false;
                i += 1;
            }
            ')' | ']' | '}' => {
                depth = (depth - 1).max(0);
                prev_sig = c;
                last_ident.clear();
                saw_newline = false;
                i += 1;
            }
            _ if c.is_whitespace() => {
                if c == '\n' {
                    saw_newline = true;
                }
                i += 1;
            }
            _ if is_ident_char(c) => {
                let start = i;
                while i < n && is_ident_char(src[i]) {
                    i += 1;
                }
                let word: String = src[start..i].iter().collect();
                // var 链模式内不匹配新声明（初始化器内文本按普通 token 消费）。
                let chain_base = var_phase.as_ref().map(|(b, _)| *b);
                if let Some(base) = chain_base {
                    if depth == base {
                        if matches!(var_phase, Some((_, VarPhase::Name))) {
                            // R201 门控：var 导出仅 strict（非 strict 间接 eval 的 var
                            // 本泄漏全局数据属性，后缀冗余且形态风险见 R201 注记）。
                            if is_strict {
                                push_export(&mut out, &mut seen, &word, true);
                            }
                            skip_ws_comments(&src, &mut i);
                            // `=`（无 or 有初始化都进入 End——初始化器内标识符按
                            // 表达式 token 消费，链仅在深度 0 的 `,`/`;`/EOF 推进或
                            // 终结；在此 ASI 终结会吃掉 `var a=globalThis,b=1`
                            // 的后续声明符——bing #6 链实证）。
                            // D2（缺陷首轮）：消费 `=` 后 prev_sig 须记 `=`——正则
                            // 字面量可出现于表达式位置（`var re = /a,b/`），记 'x'
                            // 会判除法、正则内容当代码、内部逗号触发伪声明符。
                            if i < n && src[i] == '=' {
                                i += 1;
                                var_phase = Some((base, VarPhase::End));
                                prev_sig = '=';
                                last_ident.clear();
                                continue;
                            }
                            var_phase = Some((base, VarPhase::End));
                            prev_sig = 'x';
                            last_ident.clear();
                            continue;
                        }
                        // End 阶段 ASI：换行后遇**声明关键字**（不可能延续表达式）→
                        // var 语句终结，当前关键字落入下方新语句匹配（`var a = 1
                        // \nasync function f(){}`——WPT 无分号形态）；其他标识符按
                        // 表达式 token 消费不终结链。
                        if saw_newline
                            && matches!(word.as_str(), "var" | "function" | "async" | "class" | "const" | "let")
                        {
                            var_phase = None; // 贯通至下方语句匹配（不 continue）
                        } else {
                            prev_sig = 'x';
                            last_ident = word;
                            saw_newline = false;
                            continue;
                        }
                    } else {
                        prev_sig = 'x';
                        last_ident.clear();
                        continue;
                    }
                }
                let at_stmt_start = depth == 0
                    && (matches!(prev_sig, '\0' | ';' | '}' | ')')
                        || (saw_newline && matches!(prev_sig, 'x' | ')' | ']' | '}')));
                saw_newline = false;
                if at_stmt_start {
                    match word.as_str() {
                        "var" => {
                            var_phase = Some((depth, VarPhase::Name));
                            prev_sig = 'x';
                            last_ident.clear();
                            continue;
                        }
                        "function" | "async" => {
                            // `function NAME(` / `function* NAME(` / `async function NAME(`
                            let mut j = i;
                            if word == "async" {
                                skip_ws_comments(&src, &mut j);
                                let s = j;
                                while j < n && is_ident_char(src[j]) {
                                    j += 1;
                                }
                                if src[s..j].iter().collect::<String>() != "function" {
                                    prev_sig = 'x';
                                    last_ident = word;
                                    continue;
                                }
                            }
                            skip_ws_comments(&src, &mut j);
                            if j < n && src[j] == '*' {
                                j += 1;
                                skip_ws_comments(&src, &mut j);
                            }
                            let s = j;
                            while j < n && is_ident_char(src[j]) {
                                j += 1;
                            }
                            let name: String = src[s..j].iter().collect();
                            skip_ws_comments(&src, &mut j);
                            if !name.is_empty() && j < n && src[j] == '(' {
                                push_export(&mut out, &mut seen, &name, false);
                            }
                            prev_sig = 'x';
                            last_ident.clear();
                            continue;
                        }
                        "class" => {
                            let mut j = i;
                            skip_ws_comments(&src, &mut j);
                            let s = j;
                            while j < n && is_ident_char(src[j]) {
                                j += 1;
                            }
                            let name: String = src[s..j].iter().collect();
                            skip_ws_comments(&src, &mut j);
                            let valid = (j < n && src[j] == '{')
                                || src[j..].iter().take(7).collect::<String>().starts_with("extends");
                            if !name.is_empty() && valid {
                                push_export(&mut out, &mut seen, &name, false);
                            }
                            prev_sig = 'x';
                            last_ident.clear();
                            continue;
                        }
                        "const" | "let" => {
                            let mut j = i;
                            skip_ws_comments(&src, &mut j);
                            let s = j;
                            while j < n && is_ident_char(src[j]) {
                                j += 1;
                            }
                            let name: String = src[s..j].iter().collect();
                            // 声明符后（允许空白）须 `=` / `;` / `,` 或源尾（伪匹配
                            // `letName` 排除）。net-api M5-S4：`let x;`（无初始化器、
                            // 后续赋值）同属顶层声明——WPT websockets/constants.sub.js
                            // `let __SCHEME; let __PORT;` if/else 赋值后由 017 顶层
                            // `__SCHEME + ':'` 直读（constructor/017 断言面）。导出为
                            // accessor（let 语义，后缀在源体后执行——读到赋值后的终值，
                            // getter 闭包持活 eval 词法绑定跨脚本读写）。`,` 收首声明符
                            //（`let a, b = 2` 链后续声明符保守漏导出，与现状一致）；
                            // 无分号 ASI 形态（`let x\n`）仍不导出（保守，未语料化）。
                            let mut k = j;
                            skip_ws_comments(&src, &mut k);
                            if !name.is_empty() && (k >= n || matches!(src[k], '=' | ';' | ',')) {
                                push_export(&mut out, &mut seen, &name, word == "let");
                            }
                            prev_sig = 'x';
                            last_ident.clear();
                            continue;
                        }
                        _ => {}
                    }
                }
                prev_sig = 'x';
                last_ident = word;
            }
            _ => {
                // `,` / `;` / 运算符等：var 链深度 0 边界处理，其余记有效字符
                if let Some((base, phase)) = var_phase.as_mut()
                    && depth == *base
                    && (c == ',' || c == ';')
                {
                    if c == ',' {
                        *phase = VarPhase::Name;
                    } else {
                        var_phase = None; // `;` 消费，链终结
                    }
                    i += 1;
                    prev_sig = c;
                    last_ident.clear();
                    continue;
                }
                prev_sig = c;
                last_ident.clear();
                saw_newline = false;
                i += 1;
            }
        }
    }
    out.join("")
}

/// 将 classic 页面 `<script>` 体包进顶层 try-catch，使未捕获的 throw 被捕获进 sentinel 全局
/// （[`PAGE_SCRIPT_ERROR_GLOBAL`]）而非污染持久 V8 Isolate；并在执行期设/清 `document.currentScript`
///（HTML §4.11.3.1：classic 脚本执行期间 currentScript 指向自身元素）。
///
/// **背景**：persistent_context 模式跨 execute 复用同一 Isolate。页面脚本抛出的未捕获异常若直达
/// V8，embedder 侧 `TryCatch::reset()` 在当前 rusty_v8（150.2.0）下无法清掉跨 execute 的 pending
/// exception——下一条 execute 的新 TryCatch 会观测到它并返回 "Runtime error: null"，使**页面上任何
/// 抛错的 `<script>` 都会废掉其后所有脚本**，并使 host 的 window.onerror 报告（R2940）失效。
/// 在页面脚本层包 try-catch：throw 被这里捕获→调用方读 sentinel 得 Err→`run_page_scripts` 据此
/// 报 window.onerror，且 Isolate 保持干净。
///
/// **currentScript**：执行前 `__zw_set_current_script(script_index)` 设索引（该脚本在全部 `<script>`
/// 元素中的文档序，与 shim `getElementsByTagName('script')` 对齐），`finally` 块无条件 `__zw_clear_current_script()`
/// 清（即便抛错也清，保证脚本执行期外 currentScript 恒 null）。module 脚本不经本函数（spec：module
/// currentScript 恒 null），调用方仅在 classic 分支调用。`script_index` 由 [`extract_page_scripts_indexed`]
///（zero_engine）提供。
///
/// **作用域**：`code` 内的 `var`/`function` 声明提升到脚本顶层作用域（try 块对它们透明），与未包装
/// 行为一致；顶层 `let`/`const`/`class` 会变为 try 块作用域——classic 内联脚本罕见，module 走
/// `execute_module`。成功时 sentinel 留 `undefined`（非字符串），抛错时设为错误文本
///（T64 消息保真组合：**首行消息 + 栈帧行**，R2940 契约——stack 是附加信息不可替代 message）。
/// 多行消息时哨兵文本含消息两次（多行使 V8「首行含消息」判定回落 `m+'\n'+s` 组合，而 `s`
/// 首行即 ToString(e)）。
/// V8 `e.stack` 首行即 ToString(e)（"Name: message"），首行含 message 时原样保留（V8 形状
/// 字节不变，t5 execute 错误栈捕获）；QuickJS `e.stack` **仅帧行、无消息头**（曾在
/// renderer/wpt quickjs 腿把 window.onerror 消息顶成首帧文本 'at <eval> (<input>:1:6)'），
/// 此时把 `message` 前置为首行、帧行随后。无 stack 回退 message / String(e)。IIFE 组合避免
/// `var` 泄漏进间接 eval 的全局作用域。二者经 [`page_script_error_check`] 的 `===undefined`
/// 判别可靠区分（即便 `throw undefined` 也只产生字符串 "undefined"，不与 undefined 值混淆）。
/// 消费方 [`page_script_error_check`] 返回后，window.onerror 报告经
/// [`script_report_error`] 取首行（带栈文本不改变 5-arg 消息形状），ScriptErrorParams
/// 全文携带栈帧行（pageerror 归因面）。
pub fn script_run_classic_page(code: &str, script_index: usize, source_url: Option<&str>) -> String {
    script_run_classic_page_impl(code, script_index, source_url)
}

/// s335 strict 车道变体（runner harness 页专用——`webview::run_page_scripts_strict` 唯一
/// 消费方）：基线包装之上，catch 臂补 spec 未捕获报告面——`reportError` **原值透传**
/// s369（strict 车道 SCRIPT 直编译迁移）：classic 脚本体抛错时由 sandbox
/// `execute_classic` 在**同一次 execute 内**（体检查点前）运行的 catch 片——
/// 原异常值由 sandbox 挂 `globalThis.__zw_e` 传入（片内引用，跑完 sandbox 即删，
/// 见 script-sandbox 两后端 `execute_classic`）。片体 = [`STRICT_UNCAUGHT_REPORT_TAIL`]
/// （s335 报告面：reportError 原值透传 + 元素 load 微任务派发），IIFE 包裹防
/// `var _zwCs` 落全局（T64 同教训：IIFE 隔离 var 泄漏）。序契约 = wrapper 车道
/// 精确同构：`[error 同步派发, 体内微任务, load 微任务]`（sandbox 尾检查点 FIFO
/// 排空——checkpoint-after-window-onerror t1 判据）。
/// `__zw_el`/`__zw_ec` 名与 sandbox `run_catch_face` 契约耦合（V8 message 行
/// 1-based、列 0-based，trim 后编译源坐标；compile 错 stack 无位置帧，宿主 stash
/// 是唯一位置源）。
/// https://html.spec.whatwg.org/multipage/webappapis.html#run-a-classic-script
///
/// k270（s336 报告位置保真）：`doc_line_base` = 文档行基偏移——行表达式
/// `__zw_el + doc_line_base`（内联脚本基 = 内容首非空白字符文档行 − 1；外链/
/// 取回内联脚本体行号属脚本自身文件坐标，传 0）。列表达式 `__zw_ec + 1` 转
/// 1-based（行 1 前导空白被 trim 的列偏移未补偿——语料无钉面 FIXME）。stash
/// 缺席（undefined）`>=0` 判 false → 1/1 旧形兜底。
pub fn script_classic_catch_tail(source_url: Option<&str>, doc_line_base: i64) -> String {
    let src_literal = match source_url {
        Some(url) => format!("'{}'", escape_js_string(url)),
        None => "''".to_string(),
    };
    format!(
        "(function(){{{}}})()",
        STRICT_UNCAUGHT_REPORT_TAIL
            .replace("__zw_SRC_EXPR__", &src_literal)
            .replace(
                "__zw_LINENO_EXPR__",
                &format!("((globalThis.__zw_el>=0)?globalThis.__zw_el+{doc_line_base}:1)"),
            )
            .replace("__zw_COLNO_EXPR__", "((globalThis.__zw_ec>=0)?globalThis.__zw_ec+1:1)",),
    )
}

fn script_run_classic_page_impl(code: &str, script_index: usize, source_url: Option<&str>) -> String {
    let code_literal = format!("'{}'", escape_js_string(code));
    // R147（js-dom M4）：顶层函数声明的**全局发布**。间接 eval `(0,eval)` 中源内
    // 'use strict'/"use strict" 指令使 eval 建独立变量环境——顶层 `function` 声明
    // **不落 globalThis**（真实浏览器 classic 脚本即便 strict 也创建全局绑定，spec
    // Script Is A Global Code；WPT 外链测试库如 prefixed-animation-event-tests.js
    // 的 `function runAnimationEventTests` 跨 `<script>` 不可见 → "is not defined"）。
    // 修复：扫描行首 `function NAME(` 形态（启发式——行首锚定，字符串/注释内换行后
    // 的伪匹配最坏多发布一个无害 globalThis 赋值），eval 源后拼接
    // `;globalThis.NAME=NAME;`（strict 局部声明经此导出；non-strict 本已全局，恒等）。
    //
    // R198（js-dom M4）：顶层 `const NAME =` / `let NAME =` 同款全局发布。strict eval
    // 的块级声明同样困在独立变量环境（WPT dom/nodes/support/NodeList-static-length-
    // tampered.js 顶层 `const indexOfNodeList = new Function(...)` 跨 `<script>` 不可见
    // → 后续脚本报 "indexOfNodeList is not defined"）。const/let 只读不重赋——
    // `globalThis.NAME=NAME` 读取局部绑定写入全局属性，与 function 导出对称。
    //
    // **每名独立 try 包裹（lit bundle 回归教训）**：minified bundle 的 IIFE 内部代码
    // 也是零缩进行首（`var ns = (function() {` 换行后 `const t=globalThis,...`）——
    // 行首锚定无法区分真顶层与 IIFE 作用域。后缀在 eval 顶层执行时，IIFE 作用域的
    // 名字已消亡 → 裸 `globalThis.t=t` 抛 ReferenceError **中止整个 eval**（lit e2e
    // 六测试 NO-REPORT/EXEC-ERR 实证）。每名 `try{...}catch(_){}` 包裹：作用域外的
    // 名字静默跳过，顶层名正常导出。R147 的 function 导出同样补包裹（lit bundle 无
    // 行首 function 故未暴露，防御同款形态）。
    // R201：**strict 判定**——var accessor 导出仅在 strict eval 有意义。非 strict 的
    //间接 eval 里 var 本就泄漏到全局（globalThis.NAME 数据属性）——accessor 重定义
    //会把数据属性换成 getter，getter 内 `return NAME` 解析到全局属性 = accessor 自身
    //→ 无限递归（lit e2e template_content_fragment_view 回归实证：非 strict 页面脚本
    //`var log = []` 后 accessor 自递归 Maximum call stack）。
    // bing-t2（site-optimizer 2026-10-10）：判定按 Directive Prologue 规则实现
    //（[`script_directive_is_strict`]）——旧「首非空行恰为指令」漏掉前导注释形态
    //（bing 全站 `//<![CDATA[` 起头），V8 已进 strict eval 而导出不启动。
    let is_strict = script_directive_is_strict(code);
    // bing-t2（site-optimizer 2026-10-10）：顶层声明导出改**单遍状态机扫描**
    //（[`scan_top_level_decl_exports`]）——minified 脚本的全部顶层声明在单行中部
    //（bing #6 `};;var _w=window,_d=document,...` @col 26588），旧行首零缩进锚定全漏。
    // 导出语义（var 仅 strict accessor/const 快照/let accessor/function·class 恒值、
    // 每名 try 包裹、R147/R198/R201/M2-S2/R3254 各自的 WPT/lit 依据）见该函数注记。
    let exports = scan_top_level_decl_exports(code, is_strict);
    // R147：eval 源拼接形态 `(0,eval)('<源>'+';globalThis.x=x;')`——后缀是**带引号的
    // 字符串字面量**（与源同串相接），在 eval 的同一变量环境内执行（strict 局部声明
    // 可见），且不改 'use strict' 必须为源首语句的语义（拼接发生在两侧而非插入）。
    // t2-pb3 诊断可观测性：`source_url` 给定时在 eval 源**真末尾**（导出后缀之后）追加
    // `//# sourceURL=<url>`——V8 仅在源末行取 sourceURL 为脚本名，注释落在导出后缀
    // 之前会被 R201 accessor 后缀（strict 顶层 var）整行拼接污染甚至弃用（V8 实测回
    // `<anonymous>`；缺陷角色 N1 定向闭环）。直接执行路径（无 wrapper）由
    // page_scripts::append_source_url 覆盖。
    let mut tail = exports;
    if let Some(url) = source_url {
        if !tail.is_empty() {
            tail.push('\n');
        }
        tail.push_str("//# sourceURL=");
        tail.extend(url.chars().filter(|c| !c.is_control()));
    }
    let export_suffix = if tail.is_empty() {
        String::new()
    } else {
        // bing-t2（site-optimizer 2026-10-10）：后缀分隔用**换行**而非 `;`——源码以
        // 行注释结尾时（bing 全站 `//]]>`），`;` 后缀与注释同行被整体吞掉，导出后缀
        // 静默失效（离线 fixture 实证：后缀已生成但 defineProperty 从未执行）。
        // 换行不改指令序言（directive 仍为源首语句）与 eval 同变量环境语义。
        format!("+'{}'", escape_js_string(&format!("\n{tail}")))
    };
    // {report_tail} 进 format! 前花括号加倍——JS 体自身含 `{`/`}`（format! 转义语义），
    // 基线路径恒空串（字节形状与拆分前逐位一致）。
    // s369：报告面随 strict 车道迁移撤出 wrapper（[`script_classic_catch_tail`] +
    // sandbox `execute_classic` in-execute catch 承担）——基线包装恒无报告尾，
    // browser/renderer 车道 sentinel→R2940 自报链形状逐字节不变。
    format!(
        // T64 返修（缺陷首轮 D1/D2）：①message/stack 访问各带 try 守卫——异形
        // throw 对象（getter 抛错）退化为栈文本可见（旧臂吞为静默）；②V8 判定
        // 锚定「首行非帧行」——quickjs 首帧行含消息子串（如 `new Error('eval')`
        // 的 'eval' ⊂ 'at <eval>…'）时子串命中会把消息顶掉，帧行形状一律前置
        // 消息。V8 字节形状（首行含消息且非帧行）保持原样返回。
        // security-hardening M2-s6：页面脚本执行必须走**原生 eval**——globalThis.eval
        // 上的包装不进执行体（「run a classic script」非 eval 编译）。刀㉙（s10k29）：
        // 快照改 `__zwNativeEval`（shim 装配期原生 eval 引用，part01 顶）——宿主
        // M2-s6 eval 包装退役，SHIMW universal eval 门（part14 §5.5）持久替换
        // globalThis.eval，走它会给脚本执行体二次过 TT/CSP eval 门（008/009
        // 判据族同型崩）；无 shim 裸沙箱回落 eval，语义同为间接 eval 全局作用域。
        // 刀㉙返修四（k29 solo2 判读）：wrapper 前缀加 TT/CSP eval 门惰性装置
        // 检查点（install-only）——初始页面 classic 脚本不经 part03 DOM prepare
        // 路径（Rust 侧 extract+wrapper 直执行），5634 装置钩子对语料页面永不
        // 触发（diag3 探针：pre-installed=undefined＋手动钩子后 eval(TS)→2/
        // eval(str)→EvalError 实证门体与解析面全通，唯触发缺失）。检查点读
        // _zwTtParseCsp() fresh 状态（enforced/RO/script-src 无 unsafe-eval 即装，
        // part14 §5.5 装置语义同源）；install-only 不与宿主 webview M2-s6
        // per-script 头决策冲突（webview else 臂 uninstall + 本检查点 meta 臂
        // reinstall 两权并存）；无 meta 页零安装（指纹缓存，每脚本一次属性读）。
        // FIXME: runner 多页进程跨页泄漏（persistent 全局 __zwEvalGateInstalled
        // 不随页复位——TT 语料页序依赖，meta-less 页 direct eval 闭包语义有损；
        // per-page 复位点须避让 webview per-script 头决策权）。
        "globalThis.__zw_set_current_script&&globalThis.__zw_set_current_script({idx});globalThis.__zwMaybeInstallEvalGate&&globalThis.__zwMaybeInstallEvalGate();\nglobalThis.{g}=undefined;\ntry{{(0,globalThis.__zwNativeEval||eval)({code_literal}{export_suffix});}}catch(__zw_e){{globalThis.{g}=function(e){{var m='';try{{m=(e&&e.message!==undefined)?String(e.message):String(e);}}catch(_em){{m='';}}var s='';try{{s=(e&&e.stack)?String(e.stack):'';}}catch(_es){{s='';}}if(!s)return m;var nl=s.indexOf('\\n');var head=nl<0?s:s.slice(0,nl);var v8=m&&head.indexOf(m)>=0&&!/^\\s*at\\s/.test(head);return v8?s:(m?m+'\\n'+s:s);}}(__zw_e);}}\nfinally{{globalThis.__zw_clear_current_script&&globalThis.__zw_clear_current_script();}}",
        idx = script_index,
        g = PAGE_SCRIPT_ERROR_GLOBAL
    )
}

/// `document.currentScript` 设索引 shim 调用串（R3258）：`__zw_set_current_script(idx)`（typeof 守卫，
/// shim 未安装时 no-op）。供不走 sentinel 包装的 classic 执行路径（webview/reftest 进程内路径）在
/// 脚本体执行前调用。`idx` = 脚本在全部 `<script>` 元素中的文档序（[`extract_page_scripts_indexed`]）。
pub fn script_set_current_script(script_index: usize) -> String {
    format!(
        "if(typeof __zw_set_current_script==='function')__zw_set_current_script({i});",
        i = script_index
    )
}

/// `document.currentScript` 清 shim 调用串（R3258）：`__zw_clear_current_script()`（typeof 守卫）。供
/// classic 执行路径在脚本体执行后调用（与 [`script_set_current_script`] 配对）。建议置于 `finally` 块
/// 保证即便抛错也清。
pub fn script_clear_current_script() -> &'static str {
    "if(typeof __zw_clear_current_script==='function')__zw_clear_current_script();"
}

/// 读取 [`script_run_classic_page`] 写入的 sentinel：返回空串表示成功（无抛错），非空串为
/// 错误文本（首行消息 + 栈帧行，t5 错误栈捕获）。调用方据此把抛错 surface 为 `Err`。
/// 作为独立 execute（包装器执行后 Isolate 干净，本次读取可靠）。
pub fn page_script_error_check() -> String {
    format!(
        "(globalThis.{g}===undefined)?'':globalThis.{g}",
        g = PAGE_SCRIPT_ERROR_GLOBAL
    )
}

/// 调用 shim 的 `<body on*>` → `window.on*` 反射（R2946）。宿主在派发页面生命周期事件（load 等）前执行，
/// 覆盖**无 `<script>` 页面**（其不经 `__zw_begin_script`，故反射不会随脚本执行触发）。有脚本页已在
/// `__zw_begin_script` 内反射过，此处幂等 no-op（按 page URL 去重）。返 shim 调用串。
pub fn script_reflect_body_handlers() -> &'static str {
    "globalThis.__zw_reflect_body_handlers&&globalThis.__zw_reflect_body_handlers();"
}

/// 调用 shim 的 body 反射探测入口（刀k272）。宿主 strict classic 直编译车道在**每个**
/// classic 脚本体执行前执行：shim 侧判 currentScript 元素是否 body 子树内，首个体内
/// 脚本触发 body 内容属性反射（重置 runner bootstrap 窗 execute_script→
/// `__zw_begin_script` 已消费的 t=0 早反射 memo 后再反射——body parse 时点近似，attr
/// 登记替换 head 脚本已设 handler 值；window-reflecting body element event handler
/// set）。非 strict 车道无此入口，时序不变。
/// https://html.spec.whatwg.org/multipage/webappapis.html#window-reflecting-body-element-event-handler-set
pub fn script_body_reflect_probe() -> &'static str {
    "globalThis.__zw_body_reflect_probe&&globalThis.__zw_body_reflect_probe();"
}

/// 构造「字体 settle」shim 调用串（R2947）。宿主在 `finish_page_load`（页面脚本阶段收尾）调用：
/// `had_loaded`/`had_error` 据本轮 drain 的 `AsyncPageLoad.take_font_events()` 推导。shim `__zw_font_settle`
/// 派发 FontFaceSet 'loadingdone'（有成功）/ 'loadingerror'（有失败）+ resolve `document.fonts.ready`
/// Promise（settle 语义，不论成败；无 @font-face 页面 had_loaded=had_error=false → 仅 resolve ready，不派事件）。
pub fn script_font_settle(had_loaded: bool, had_error: bool) -> String {
    format!(
        "globalThis.__zw_font_settle&&globalThis.__zw_font_settle({},{});",
        if had_loaded { "true" } else { "false" },
        if had_error { "true" } else { "false" }
    )
}

/// 构造「反映 @font-face 字体为 FontFace」shim 调用串（R2950）。宿主在 `finish_page_load` 对每个
/// font_event 调用：shim `__zw_add_fontface(family, status)` 构造 FontFace(family) + 设 status + add 进
/// document.fonts（按 family 去重）。使 FontFaceSet 含文档 @font-face 字体（补全 set 语义）。`status` =
/// "loaded" / "error"。`family` 经 [`escape_js_string`] 转义防注入。
pub fn script_add_fontface(family: &str, status: &str) -> String {
    format!(
        "globalThis.__zw_add_fontface&&globalThis.__zw_add_fontface('{}','{}');",
        escape_js_string(family),
        escape_js_string(status)
    )
}

/// 构造「contenteditable 宿主键入」的宿主脚本（R3254-M2 切片 2，editing goal）。
///
/// 宿主在 keydown 可打印字符且焦点元素为 contenteditable 宿主时执行：shim
/// `__zw_ce_insert(sel, text)` 按 Selection caret 做 deleteContents+insertNode DOM
/// 变更（经 mutation-emitting range 面回传宿主 rerender）并派发 beforeinput/input。
/// 非 contenteditable 宿主 → shim 侧 no-op。
pub fn script_contenteditable_insert(selector: &str, text: &str) -> String {
    let esc_sel = escape_js_string(selector);
    let esc_text = escape_js_string(text);
    format!("__zw_ce_insert('{esc_sel}', '{esc_text}')")
}

/// 构造「contenteditable 宿主 Backspace」的宿主脚本（R3254-M2 切片 2）。
///
/// shim `__zw_ce_delete(sel)`：选区非空删选区；collapsed 在文本节点内回退一个
/// UTF-16 单元（代理对安全）删除并派发 beforeinput/input。
pub fn script_contenteditable_delete(selector: &str) -> String {
    let esc_sel = escape_js_string(selector);
    format!("__zw_ce_delete('{esc_sel}')")
}

/// 构造「contenteditable 宿主 ForwardDelete」的宿主脚本（uievents-compat 尾簇 32）。
///
/// shim `__zw_ce_forward_delete(sel)`：选区非空删选区；collapsed 删 caret 后一个
/// UTF-16 单元（deleteContentForward 语义）并派发 beforeinput/input。
/// 构造「wheel 源 scroll」的宿主脚本（uievents-compat 尾簇 35）。
///
/// shim `__zw_wheel_scroll(sel, px, py, dx, dy)`：WheelEvent 派发（delta 透传；
/// target = sel 命中元素）。
pub fn script_wheel_scroll(selector: &str, px: f32, py: f32, dx: f32, dy: f32) -> String {
    let esc_sel = escape_js_string(selector);
    format!("__zw_wheel_scroll('{esc_sel}',{px},{py},{dx},{dy});")
}

/// 构造「document.execCommand(cmd)」的宿主脚本（selection-compat M2，2026-11-04）。
///
/// Actions 链 Ctrl/Meta+可打印字符快捷键的默认动作路由（copy/cut/paste/selectAll）
/// 消费：shim execCommand 臂内含各命令默认动作实现（copy 序列化选区入剪贴板、
/// paste 读剪贴板 HTML 插焦点宿主、selectAll 挂 selectstart 门），返值 '1'/'' 透传。
pub fn script_exec_command(cmd: &str) -> String {
    let esc_cmd = escape_js_string(cmd);
    format!("(function(){{try{{return document.execCommand('{esc_cmd}')?'1':'';}}catch(_e){{return '';}}}})()")
}

/// 构造「contenteditable 宿主 ForwardDelete」的宿主脚本（uievents-compat 尾簇 32）。
///
/// shim `__zw_ce_forward_delete(sel)`：选区非空删选区；collapsed 删 caret 后一个
/// UTF-16 单元（deleteContentForward 语义）并派发 beforeinput/input。
pub fn script_contenteditable_forward_delete(selector: &str) -> String {
    let esc_sel = escape_js_string(selector);
    format!("__zw_ce_forward_delete('{esc_sel}')")
}

/// 构造「探测元素是否 contenteditable 宿主」的宿主脚本（R3254-M2 切片 2）。
///
/// 返 '1'（是宿主——自身或祖先 contenteditable=true）或 ''（否）。InsertText/
/// DeleteBackward 动作解析时先探测：text control 走既有 TextActionState 管线，
/// contenteditable 宿主走 `script_contenteditable_insert/delete`。
pub fn script_contenteditable_probe(selector: &str) -> String {
    let esc_sel = escape_js_string(selector);
    format!(
        "(function(){{var e=document.querySelector('{esc_sel}');\
return (e && typeof __zw_is_ce_host === 'function' && __zw_is_ce_host(e)) ? '1' : '';}})()"
    )
}

/// 构造「探测元素是否有 enclosing form」的宿主脚本（uievents-compat 尾簇 11）。
/// 返 '1'（target 在 form 内）或 ''（formless——Enter on formless buttonish 走激活
/// 点击而非隐式提交 noop）。
pub fn script_enclosing_form_probe(selector: &str) -> String {
    let esc_sel = escape_js_string(selector);
    format!(
        "(function(){{var e=document.querySelector('{esc_sel}');\
return (e && e.closest && e.closest('form')) ? '1' : '';}})()"
    )
}

/// 构造「探测元素是否 button 类控件」的宿主脚本（R3254-K4 切片 2，keyboard
/// default-actions goal）。
///
/// 返 '1'（BUTTON 或 input type=button|submit|reset——空格激活目标）或 ''（否）。
/// runner send_keys 空格时序：button-ish 目标在 **keyup** 触发激活（UI Events/Chromium
/// 语义——Enter 在 keydown、Space 在 keyup），keydown 只派事件不激活。
pub fn script_buttonish_probe(selector: &str) -> String {
    let esc_sel = escape_js_string(selector);
    format!(
        "(function(){{var e=document.querySelector('{esc_sel}');\
if (!e) return '';\
var t = String(e.tagName).toUpperCase();\
if (t === 'BUTTON') return '1';\
if (t === 'INPUT' && ['button','submit','reset'].indexOf(String(e.getAttribute('type') || '').toLowerCase()) >= 0) return '1';\
return '';}})()"
    )
}

/// 构造「表单控件 disabled 状态探针」脚本（R3254-K3 切片 B，keyboard default-actions
/// goal——隐式提交的 default button disabled 判定）。命中元素反射 `disabled` IDL 属性
///（INPUT/BUTTON/SELECT/TEXTAREA 等表单控件；经 shim proxy 的 IDL 反射，含 live 状态）→
/// '1'/''。元素不存在 → ''（调用方按 enabled 处理——submit 路径已先解析 form/button）。
pub fn script_control_disabled_probe(selector: &str) -> String {
    let esc_sel = escape_js_string(selector);
    format!(
        "(function(){{var e=document.querySelector('{esc_sel}');\
return (e && e.disabled) ? '1' : '';}})()"
    )
}

/// 构造「表单默认提交钮 selector 探测」的宿主脚本（刀k233f Face B，2026-12-07）。
/// spec 隐式提交 default button = form owner 内树序首个提交能力控件——native
/// INPUT(submit|image)/BUTTON(eff submit) 之外，formAssociated FACE +
/// EI.behaviors 非空的 custom element 同有候选资格（k232 `:default` 臂同判据）。
/// 走查驻 shim `__zw_default_submit_button_sel`（part04——宿主脚本上下文的元素
/// 投影不带 shim 伪类匹配臂，`matches(':default')` 在 execute_dom_script 语境
/// 不可用），命中返回其 `__zwSelector`，无表单/无候选/帮手缺席返回空串。
/// native-only 静态判定见 [`super::default_submit_button_selector`]（回落面）。
/// https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#implicit-submission
pub fn script_default_submit_button_selector(form_sel: &str) -> String {
    let esc_sel = escape_js_string(form_sel);
    format!(
        "(function(){{return (typeof __zw_default_submit_button_sel==='function')\
?String(__zw_default_submit_button_sel('{esc_sel}')||''):'';}})()"
    )
}

/// 构造「custom default button owner 代激活」的宿主脚本（刀k233f Face B，
/// 2026-12-07）。shim `__zw_k233f_custom_activate(formSel)`：树序走查 form 后代，
/// 首个提交能力 formAssociated custom element（EI.behaviors 非空，k232 `:default`
/// 同判据；EI 直读→connKey→裸 tag 键回落链）经 `_ceInternalsHost` 反查 attach 代
/// owner wrapper 并 `owner.click()`——k232 激活臂接管（barring/disabled 守卫＋
/// 表单提交）。命中返 'OK:<sel>'，无候选 ''，owner 缺席 'NOOWN'。
/// https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#implicit-submission
pub fn script_custom_submit_activate(form_sel: &str) -> String {
    let esc_sel = escape_js_string(form_sel);
    format!(
        "(function(){{return (typeof __zw_k233f_custom_activate==='function')\
?String(__zw_k233f_custom_activate('{esc_sel}')||''):'';}})()"
    )
}

/// 构造「select type-ahead 键入跳转」的宿主脚本（R3254-K5 切片 3，keyboard
/// default-actions goal M3）。
///
/// shim `__zw_select_type_ahead(sel, char)`：焦点 SELECT（closed——headless 无展开态）
/// 上的可打印字符默认动作。多字符缓冲（500ms idle 清空——Chromium type-ahead 窗近似）：
/// 缓冲累计后取首个 text 以缓冲为前缀（大小写不敏感）的 enabled option 选中；value/
/// selectedIndex 变化派 input（bubbles）+ change（bubbles）事件——JS 可观察验收面。
/// 目标非 SELECT 或无可跳 option → 返 ''（runner 落回既有 InsertText 路径）。
pub fn script_select_type_ahead(selector: &str, character: char) -> String {
    let esc_sel = escape_js_string(selector);
    let esc_char = escape_js_string(&character.to_string());
    format!("__zw_select_type_ahead && __zw_select_type_ahead('{esc_sel}', '{esc_char}')")
}

/// 构造「contenteditable 宿主 Enter 换行」的宿主脚本（R3254-M2 切片 3，editing goal）。
///
/// shim `__zw_ce_enter(sel)`：caret 处插 `<br>`（insertLineBreak 语义——insertParagraph
/// 块级拆分 defer 记录），经 innerHTML setter → SetInnerHtml mutation 流转宿主，
/// 派发 beforeinput/input 事件序。仅宿主直子文本节点内 caret 应用。
pub fn script_contenteditable_enter(selector: &str) -> String {
    let esc_sel = escape_js_string(selector);
    format!("__zw_ce_enter('{esc_sel}')")
}

/// 构造「contenteditable 宿主 Enter 段落拆分」的宿主脚本（editing-compat
/// insertparagraph 簇，2026-10-30）。
///
/// shim `__zw_ce_insert_paragraph(sel)`：caret 处 live 就地拆分/行断退化（语料
/// 规则见 part01 `__zw_ce_paragraph_split_at`）——普通 Enter（insertParagraph
/// 语义）默认动作；Shift+Enter 仍走 `script_contenteditable_enter`（insertLineBreak）。
pub fn script_contenteditable_insert_paragraph(selector: &str) -> String {
    let esc_sel = escape_js_string(selector);
    format!("__zw_ce_insert_paragraph('{esc_sel}')")
}

/// 构造「contenteditable Enter 默认动作」统一入口（刀k567）：plaintext-only 宿主
/// 走 `__zw_ce_insert_line_break`（beforeinput/input insertLineBreak + 行断变更），
/// 其余宿主沿用 `__zw_ce_insert_paragraph` 段落拆分。供 webview Submit 臂调用。
pub fn script_contenteditable_submit_enter(selector: &str) -> String {
    let esc_sel = escape_js_string(selector);
    format!("__zw_ce_submit_enter('{esc_sel}')")
}

/// 构造「Esc 默认动作——dialog cancel/close」的宿主脚本（R3254-K3，keyboard
/// default-actions goal M2 切片 2）。
///
/// shim `__zw_esc_dialog_cancel()`：模态 dialog 优先派 cancelable 'cancel'，未被
/// preventDefault → close（reason=cancel）+ 'close' 事件。无 open dialog → no-op。
pub fn script_esc_dialog_cancel() -> String {
    "__zw_esc_dialog_cancel && __zw_esc_dialog_cancel()".to_string()
}

/// 构造「select 键盘导航」的宿主脚本（R3254-K5，keyboard-default-actions goal M3）。
///
/// shim `__zw_select_key_action(sel, key)`：焦点在 SELECT 上时 ArrowDown/ArrowUp/
/// Home/End 移动选中项（跳过 disabled、不回绕——Chromium closed select 语义近似），
/// 选中变化派 input（bubbles、不可取消）+ change（bubbles）事件——headless 无真
/// 下拉 UI，selectedIndex/value/事件序为 JS 可观察验收面。
pub fn script_select_key_action(selector: &str, key: &str) -> String {
    let esc_sel = escape_js_string(selector);
    let esc_key = escape_js_string(key);
    format!("__zw_select_key_action('{esc_sel}', '{esc_key}')")
}

/// 构造「menu 元素键盘默认动作」的宿主脚本（刀k218，wptfyi-html——open-ui menu
/// explainer 键盘模型）。
///
/// shim `__zw_menu_key_action(sel, key)`：keydown 派发后的默认动作门——焦点
/// menuitem（menubar 水平箭头循环/menulist 垂直箭头循环/跨菜单移动/Esc 关单回焦
/// invoker/Enter-Space invoke 开单＋焦点首项）或 BUTTON menulist 触发（closed →
/// 开＋焦点首项）时消费该键；其余焦点语境返 false（runner 落既有滚动/激活通道）。
/// 返 '1'=已消费 / ''=不适用。
pub fn script_menu_key_action(selector: &str, key: &str) -> String {
    let esc_sel = escape_js_string(selector);
    let esc_key = escape_js_string(key);
    format!("(__zw_menu_key_action && __zw_menu_key_action('{esc_sel}', '{esc_key}')) ? '1' : ''")
}

/// 构造「menu typeahead 键入跳项」的宿主脚本（刀k218，wptfyi-html——open-ui menu
/// explainer typeahead）。
///
/// shim `__zw_menu_type_ahead(ch)`：焦点 menuitem（menubar 或开 menulist 语境）上的
/// 可打印字符默认动作——多字符缓冲（500ms idle 清空）取焦点项之后首个 text 以缓冲为
/// 前缀（大小写不敏感）的 item 聚焦；无可跳项缓冲保持。返 '1'=已消费 / ''=不适用。
pub fn script_menu_type_ahead(character: char) -> String {
    let esc_char = escape_js_string(&character.to_string());
    format!("(__zw_menu_type_ahead && __zw_menu_type_ahead('{esc_char}')) ? '1' : ''")
}

/// 构造「focusgroup 箭头键顺序导航」的宿主脚本（刀k481，wptfyi-html 批三十八
/// 配套——OpenUI scoped-focusgroup 提案，tentative）。
///
/// shim `__zw_focusgroup_key_action(sel, key)`：keydown 派发后的默认动作门——焦点
/// 元素属 focusgroup item（nearest 属性祖先组；嵌套组根元素归父组 item）时，箭头
/// 键按组根 writingMode/direction 映射轴向（inline/block）与正反向（RTL 反向、竖排
/// 轴互换），组辖域内前后移动（跳 tabindex=-1 成员；wrap 修饰跨端回绕）；Home/End
/// 跳首/尾。轴不在辖域/边界不回绕/单 item 驻留＝吞键；none opt-out 区吞键；grid
/// 行为本刀吞键（几何网格归后刀）；焦点 input/textarea/CE 或箭头物理轴存在可滚
/// 祖先（≤组根）返 false 落既有通道/滚动。返 '1'=已消费 / ''=不适用。
pub fn script_focusgroup_key_action(selector: &str, key: &str) -> String {
    let esc_sel = escape_js_string(selector);
    let esc_key = escape_js_string(key);
    format!("(__zw_focusgroup_key_action && __zw_focusgroup_key_action('{esc_sel}', '{esc_key}')) ? '1' : ''")
}

/// 构造「滚动键默认动作」的宿主脚本（R3254-KP5，keyboard-page-scrolling goal M2 切片 2）。
///
/// shim `__zw_scroll_key_default(sel, key)`：keydown 滚动键未被取消时的滚动默认动作——
/// 幅度映射与 browser `app_input.scroll_delta_for_key`（R3254-M9）同源：Space/PageDown
/// = +0.85×视口高、PageUp = −0.85×视口高、ArrowDown/Up = ±40、Home/End = 顶/底。
/// 目标元素经 R3047 `scrollTop`/`scrollLeft` setter 落 `_scrollOffsets` 并同步派 'scroll'
/// 事件（headless 无真滚动管线，JS 可观察面 = scrollTop 值 + scroll 事件）。目标非
/// Element（null/undefined）时回落 window.scrollTo。
pub fn script_scroll_key_default(selector: &str, key: &str) -> String {
    let esc_sel = escape_js_string(selector);
    let esc_key = escape_js_string(key);
    format!("__zw_scroll_key_default && __zw_scroll_key_default('{esc_sel}', '{esc_key}')")
}

/// 构造「键事件派发到当前焦点元素」的宿主脚本（R4300，html-semantics M2 切片 23）。
///
/// shim `__zw_dispatch_key_at_active(type, detail_json)`：keydown/keyup 派发到
/// `document.activeElement`（无 sel 形态回落 body），保留页面既有焦点态——ESC 等
/// close-request 键语义上派发给焦点元素（dialog-canceling：焦点 input keydown
/// preventDefault 吞 ESC，dialog 不收 cancel）。返回 `'ok'`/`'prevented'`（约定同
/// `script_dispatch_dom_event`）。
pub fn script_dispatch_key_at_active(event_type: &str, detail_json: &str) -> String {
    let esc_ty = escape_js_string(event_type);
    let esc_json = escape_js_string(detail_json);
    format!("__zw_dispatch_key_at_active && __zw_dispatch_key_at_active('{esc_ty}', '{esc_json}')")
}

/// 构造「dialog light dismiss 检查」的宿主脚本（R4300，html-semantics M2 切片 23）。
///
/// shim `__zw_dialog_light_dismiss_check(target_sel)`：pointerdown 落点在任何
/// open+closedby=any dialog 的包含链外 → 对其发 close request（cancel 可取消 + close
/// 异步收尾）。runner click 命令前步调用（spec light dismiss 序先于 click 语义）；
/// 产品指针管线经 `__zw_pointer_down_sequence` 头部钩共享同一实现。
pub fn script_dialog_light_dismiss_check(selector: &str) -> String {
    let esc_sel = escape_js_string(selector);
    format!("__zw_dialog_light_dismiss_check && __zw_dialog_light_dismiss_check('{esc_sel}')")
}
