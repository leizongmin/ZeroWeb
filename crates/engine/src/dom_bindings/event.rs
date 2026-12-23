//! 原生 `Event` / `CustomEvent` / `MouseEvent` / `KeyboardEvent` 构造器（R3127 + R3129）——注册为全局，
//! 使 `new Event(type, opts)` 等产出标准 event 对象（`instanceof` 成立），stop / preventDefault 方法上
//! **Event 原型**（子类经 FunctionTemplate::inherit 继承，共享，非每次派发注入）。
//!
//! spec DOM `Event`：构造器读 `(type, eventInitDict?)`；init dict `bubbles`/`cancelable`/`composed`
//!（缺省 false）。派发态属性 `target`/`currentTarget`（null）、`eventPhase`（NONE=0）、
//! `defaultPrevented`/`isTrusted`（false）、`timeStamp`（DOMHighResTimeStamp，R22 单调 perf time）。
//! [`event_target::native_dispatch_event_invoke`] 派发时覆写 `target`/`currentTarget`/`eventPhase`。
//! `MouseEvent`（R3129）加 坐标族/clientX/clientY/button/buttons/修饰键/relatedTarget；`KeyboardEvent`（R3129）
//! 加 key/code/修饰键/repeat/isComposing/keyCode/charCode/location。两子类经 inherit → `instanceof Event`
//! 亦成立 + stop/preventDefault 经原型链可达。
//!
//! **与 R3125/R3126/R3128 集成**：Event（及子类）实例经原型具 `stopPropagation`/`stopImmediatePropagation`/
//! `preventDefault` → [`event_target`] 派发的「缺失时注入」检查（`get(...).is_function()`）命中既有 → 不重复注入
//!（原型方法经 `get` 透明解析）。闭合 R3124 限制③（plain object 非 `instanceof Event`）+ R3126 限制③（stop 方法
//! 注入非原型）+ R3127 限制④（无 MouseEvent/KeyboardEvent 子类）。
//!
//! 可见性：`build_and_register` 为 `pub(super)`（mod.rs `install_dom_bindings` 全局注册调）；构造器/方法
//! 回调为私有。复用 `super::event_target::{native_stop_propagation_invoke, native_stop_immediate_invoke}`
//!（原型 stop 方法）+ `super::string_arg`（构造器读 type）。

use v8;

use super::event_target::{native_stop_immediate_invoke, native_stop_propagation_invoke};

/// `Event.timeStamp` 的单调时钟 origin（js-dom R22）。
///
/// spec DOM `Event.timeStamp` = 创建时刻的 DOMHighResTimeStamp（ms，单调，自 time origin 起的子毫秒精度）。
/// 旧实现恒 0（注释「沙箱无 perf timer，暂 0」）致 WPT `Event-timestamp-safe-resolution.html` 的
/// `do { e2.timeStamp - e1.timeStamp } while (==0)` 死循环（连续两次 `new MouseEvent()` 时间戳相同 → 恒 0 差），
/// 拖垮 native dom/events 全量（>60s 卡死，非真 dispatchEvent hang）。
///
/// 复用 polyfill `__zw_performance_now` 同款 `Instant` 语义：进程级 origin（`OnceLock`，首次构造 Event 时
/// 懒初始化）+ `elapsed()` ms。**不要求与 polyfill perf_origin 完全一致**——spec 仅要求单调 + 连续创建非零差
///（解锁死循环 + spec 合规）。`OnceLock<Instant>` lazy init 线程安全；`Instant::elapsed` 无锁纯读。
// R138（js-dom M4）：改用**共享 origin**（`js_dom_bridge::callbacks::shared_perf_origin`——
// performance.now() 回调与 Event.timeStamp 同一 Instant）。spec DOM 要求两者同 time origin
//（WPT Event-timestamp-high-resolution 断言 `ev.timeStamp >= before = performance.now()`）；
// 自有 origin 起点晚于回调注册 → timeStamp 数值恒小于 performance.now() 断言失败。
fn perf_time_origin() -> std::time::Instant {
    crate::js_dom_bridge::shared_perf_origin()
}

/// 当前 DOMHighResTimeStamp（ms，自 [`perf_time_origin`] 起的单调 elapsed）。供 `Event.timeStamp` 用。
/// R150（js-dom M4）：量化粗化——定时侧信道缓解（WPT
/// Event-timestamp-safe-resolution 千样本 GCD ≥ 5µs；真实浏览器对 Event timeStamp
/// 施加 coarse 粒度）。
/// R-p122：量化与 `performance.now()`（shim `_perfNow`）**同 transform**——同共享
/// origin、同 100µs ceil 网格。spec DOM「same time origin as performance.now()」与 WPT
/// Event-timestamp-high-resolution 夹逼断言 `before ≤ e.timeStamp ≤ after` 要求两钟同变换；
/// 旧 5µs ceil 网格与 now() 100µs floor 网格异向异宽 → 边界落入构造→after 间隙即断言假
///（存量时序 flake 根因）。ceil 不归零（R22 `timeStamp > 0`）。
fn perf_now_ms() -> f64 {
    let t = perf_time_origin().elapsed().as_secs_f64() * 1000.0;
    // ceil 向上取整：任意正 elapsed 量化后恒 ≥ 0.1ms（round 会把早期值归 0——R22
    // 断言 timeStamp > 0 回归）。ceil 单调保持（同 transform 夹逼不变量成立）。
    (t * 10.0).ceil() / 10.0
}
use super::string_arg;

/// 构建并注册 `Event` + 子类（`CustomEvent`/`MouseEvent`/`KeyboardEvent`）全局构造器（mod.rs
/// `install_dom_bindings` 末调）。
///
/// `Event` 基类模板挂原型方法（stop/preventDefault 上原型一次）；子类经 FunctionTemplate::inherit
/// 继承 Event 模板 → 原型链 MouseEvent.prototype → Event.prototype，`new MouseEvent('x') instanceof
/// MouseEvent && instanceof Event` 均成立，且 stop/preventDefault 经继承可达（无需子类重复挂）。
pub(super) fn build_and_register(scope: &mut v8::PinScope, global: v8::Local<v8::Object>) {
    // Event 基类：原型方法一次挂。
    let event_tmpl = v8::FunctionTemplate::builder(native_event_constructor_invoke).build(scope);
    attach_event_proto_methods(scope, event_tmpl);
    attach_event_constants(scope, event_tmpl);
    register_ctor(scope, global, "Event", event_tmpl);
    // CustomEvent / MouseEvent / KeyboardEvent extends Event（inherit → 原型链 + instanceof Event）。
    let ce_tmpl = v8::FunctionTemplate::builder(native_custom_event_constructor_invoke).build(scope);
    ce_tmpl.inherit(event_tmpl);
    register_ctor(scope, global, "CustomEvent", ce_tmpl);
    let mouse_tmpl = v8::FunctionTemplate::builder(native_mouse_event_constructor_invoke).build(scope);
    mouse_tmpl.inherit(event_tmpl);
    register_ctor(scope, global, "MouseEvent", mouse_tmpl);
    let kb_tmpl = v8::FunctionTemplate::builder(native_keyboard_event_constructor_invoke).build(scope);
    kb_tmpl.inherit(event_tmpl);
    register_ctor(scope, global, "KeyboardEvent", kb_tmpl);
    // SecurityPolicyViolationEvent extends Event（security-hardening M2-s1：CSP 违规
    // 事件构造面——WPT content-security-policy/securitypolicyviolation/
    // constructor-required-fields 验收）。
    let spv_tmpl = v8::FunctionTemplate::builder(native_securitypolicyviolation_event_constructor_invoke).build(scope);
    spv_tmpl.inherit(event_tmpl);
    register_ctor(scope, global, "SecurityPolicyViolationEvent", spv_tmpl);
    // R3141 createEvent 工厂（legacy 事件创建：document.createEvent(type) → new Ctor() + initEvent）。
    let ce = v8::FunctionTemplate::builder(native_create_event_invoke).build(scope);
    if let (Some(f), Some(key)) = (
        ce.get_function(scope),
        v8::String::new(scope, "__zw_native_create_event"),
    ) {
        let _ = global.set(scope, key.into(), f.into());
    }
}

/// 挂 Event 原型方法（stopPropagation/stopImmediatePropagation/preventDefault）到构造器模板原型。
/// 仅 Event 基类调一次；子类经 inherit 自动可达。
fn attach_event_proto_methods(scope: &mut v8::PinScope, tmpl: v8::Local<v8::FunctionTemplate>) {
    let proto = tmpl.prototype_template(scope);
    let stop = v8::FunctionTemplate::builder(native_stop_propagation_invoke).build(scope);
    if let Some(k) = v8::String::new(scope, "stopPropagation") {
        proto.set(k.into(), stop.into());
    }
    let stop_imm = v8::FunctionTemplate::builder(native_stop_immediate_invoke).build(scope);
    if let Some(k) = v8::String::new(scope, "stopImmediatePropagation") {
        proto.set(k.into(), stop_imm.into());
    }
    let pd = v8::FunctionTemplate::builder(native_prevent_default_invoke).build(scope);
    if let Some(k) = v8::String::new(scope, "preventDefault") {
        proto.set(k.into(), pd.into());
    }
    // R3141 initEvent（legacy event 创建配套：createEvent 后 initEvent 设 type/bubbles/cancelable）。
    let init_evt = v8::FunctionTemplate::builder(native_init_event_invoke).build(scope);
    if let Some(k) = v8::String::new(scope, "initEvent") {
        proto.set(k.into(), init_evt.into());
    }
}

/// Event 接口 eventPhase 常量（pointerlock-compat constructor residual 收敛切片，
/// 2026-10-19）：`NONE=0`/`CAPTURING_PHASE=1`/`AT_TARGET=2`/`BUBBLING_PHASE=3`，挂
/// **接口对象**（`Event.NONE` 静态）+ **Event.prototype**（实例经原型链继承，含
/// `createEvent` 产物与子类实例）。spec DOM `Event` 常量
/// https://dom.spec.whatwg.org/#interface-event + WebIDL 常量暴露
/// https://webidl.spec.whatwg.org/#es-constants（数据属性，可写可枚举可配置）。
///
/// JS shim 同语义先例 part05.js R23（enumerable:false 是 shim 侧 R10 for-in
/// 约定）；native 模板路径此前缺装——页面 realm 的 `globalThis.Event` 经
/// [`register_ctor`] 被原生构造器覆盖，shim 侧常量不生效，WPT
/// pointerlock/constructor.html 的 `assert_equals(ev.eventPhase, Event.NONE)` 读到
/// undefined。常量只挂定义接口（Event）：子类接口对象无自有常量，子类实例经
/// Event.prototype 原型链可达。派发期 `eventPhase` 数值（1/2/3）与常量定义一致
///（[`event_target`] 派发覆写）。
fn attach_event_constants(scope: &mut v8::PinScope, tmpl: v8::Local<v8::FunctionTemplate>) {
    const PHASE_CONSTANTS: [(&str, i32); 4] = [
        ("NONE", 0),
        ("CAPTURING_PHASE", 1),
        ("AT_TARGET", 2),
        ("BUBBLING_PHASE", 3),
    ];
    // Event.prototype：实例经原型链继承。
    let proto = tmpl.prototype_template(scope);
    for (name, value) in PHASE_CONSTANTS {
        if let Some(k) = v8::String::new(scope, name) {
            proto.set(k.into(), v8::Integer::new(scope, value).into());
        }
    }
    // 接口对象（Event 构造器静态常量）。
    if let Some(f) = tmpl.get_function(scope) {
        for (name, value) in PHASE_CONSTANTS {
            if let Some(k) = v8::String::new(scope, name) {
                let _ = f.set(scope, k.into(), v8::Integer::new(scope, value).into());
            }
        }
    }
}

/// 取构造器 FunctionTemplate 的 function + 注册为全局 `name`。
///
/// 已有同名函数全局（js_dom_shim part05 的 shim 事件构造器先于 native install 装载）时保留
/// shim 实现：shim `_makeEvent`/`_zwEvD` 事件引擎依赖 shim Event.prototype 的 accessor
/// （type/bubbles/...），native 覆盖后 `_makeEvent` 产物经 native 原型读不到 `_zwEvD` 槽
/// （`event.type` 为 undefined）——派发期 inline handler 编译报 TypeError、页面事件监听
/// 全失配（bilibili 动态脚本 load 永不 settle → 长时间微任务风暴）。bootstrap 序
/// 「native 先 shim 后」本就让 shim 构造器最终生效，这里保持同一终态；无既有全局
///（native 独立路径/单测）才安装 native 构造器（SecurityPolicyViolationEvent shim 未定义
/// 仍走 native）。
fn register_ctor(
    scope: &mut v8::PinScope,
    global: v8::Local<v8::Object>,
    name: &str,
    tmpl: v8::Local<v8::FunctionTemplate>,
) {
    let Some(key) = v8::String::new(scope, name) else {
        return;
    };
    if global.get(scope, key.into()).is_some_and(|v| v.is_function()) {
        return;
    }
    let Some(f) = tmpl.get_function(scope) else {
        return;
    };
    let _ = global.set(scope, key.into(), f.into());
}

/// 读 eventInitDict 第 `idx` 参的布尔属性（`bubbles`/`cancelable`，缺省 false）。
fn init_bool(scope: &mut v8::PinScope, args: &v8::FunctionCallbackArguments, idx: i32, name: &str) -> bool {
    let Ok(opts) = v8::Local::<v8::Object>::try_from(args.get(idx)) else {
        return false;
    };
    v8::String::new(scope, name)
        .and_then(|k| opts.get(scope, k.into()))
        .is_some_and(|v| v.is_true())
}

/// 读 eventInitDict 第 `idx` 参的整数属性（经 V8 ToInt32 强转，处理 SMI/Number；缺省 `default`）。
fn init_int(scope: &mut v8::PinScope, args: &v8::FunctionCallbackArguments, idx: i32, name: &str, default: i32) -> i32 {
    let Ok(opts) = v8::Local::<v8::Object>::try_from(args.get(idx)) else {
        return default;
    };
    v8::String::new(scope, name)
        .and_then(|k| opts.get(scope, k.into()))
        .and_then(|v| v.int32_value(scope))
        .unwrap_or(default)
}

/// 读 eventInitDict 第 `idx` 参的 double→**floor** 属性（坐标族语义）。UI Events 的
/// MouseEventInit clientX 等按 WebIDL 是 long（truncate），但浏览器实现对坐标统一取
/// floor（负值 [-1.0,-0.5) → -1 而非 0）——WPT fractional_coordinates_untrusted 双
/// 引擎逐位断言 Math.floor（uievents-compat 尾簇 6 的 shim 面 `_zwMouseCoordInit`
/// 同语义；此处对齐 native 模板路径）。
fn init_floor_int(scope: &mut v8::PinScope, args: &v8::FunctionCallbackArguments, idx: i32, name: &str) -> i32 {
    let Ok(opts) = v8::Local::<v8::Object>::try_from(args.get(idx)) else {
        return 0;
    };
    v8::String::new(scope, name)
        .and_then(|k| opts.get(scope, k.into()))
        .and_then(|v| v.number_value(scope))
        .map(|n| if n.is_finite() { n.floor() as i32 } else { 0 })
        .unwrap_or(0)
}

/// 读 eventInitDict 第 `idx` 参的字符串属性（缺省 `default`）。
fn init_string(
    scope: &mut v8::PinScope,
    args: &v8::FunctionCallbackArguments,
    idx: i32,
    name: &str,
    default: &str,
) -> String {
    let Ok(opts) = v8::Local::<v8::Object>::try_from(args.get(idx)) else {
        return default.to_string();
    };
    v8::String::new(scope, name)
        .and_then(|k| opts.get(scope, k.into()))
        .and_then(|v| v.to_string(scope).map(|s| s.to_rust_string_lossy(scope)))
        .unwrap_or_else(|| default.to_string())
}

/// 设 4 个修饰键属性（shiftKey/altKey/ctrlKey/metaKey， MouseEvent/KeyboardEvent 共用）。
/// 从 init dict 读，缺省 false。
fn set_modifier_keys(scope: &mut v8::PinScope, obj: v8::Local<v8::Object>, args: &v8::FunctionCallbackArguments) {
    for key in ["shiftKey", "altKey", "ctrlKey", "metaKey"] {
        let val = init_bool(scope, args, 1, key);
        if let Some(k) = v8::String::new(scope, key) {
            let _ = obj.set(scope, k.into(), v8::Boolean::new(scope, val).into());
        }
    }
}

/// 设 UIEvent.`view` 属性（js-dom R25）。spec UIEvent view = WindowProxy 或 null（init dict `view` 字段，
/// 缺省/undefined/null → null）。旧 native MouseEvent/KeyboardEvent 不设 view → WPT Event-subclasses-
/// constructors `assert_props` 父链检查（MouseEvent extends UIEvent）`'view' in event` fail。从 init dict
/// 读任意值（WPT 测 `view: window`），非对象值 → null。
fn set_ui_view(scope: &mut v8::PinScope, obj: v8::Local<v8::Object>, args: &v8::FunctionCallbackArguments) {
    let view = match v8::Local::<v8::Object>::try_from(args.get(1)) {
        Ok(opts) => {
            let v = v8::String::new(scope, "view").and_then(|k| opts.get(scope, k.into()));
            match v {
                // 仅对象（window）/非 null/undefined 原样用；余（含 null/undefined）→ null。
                Some(v) if v.is_object() => v,
                _ => v8::null(scope).into(),
            }
        }
        Err(_) => v8::null(scope).into(),
    };
    if let Some(k) = v8::String::new(scope, "view") {
        let _ = obj.set(scope, k.into(), view);
    }
}

/// 设整数属性（name → i32）。
fn set_int(scope: &mut v8::PinScope, obj: v8::Local<v8::Object>, name: &str, val: i32) {
    if let Some(k) = v8::String::new(scope, name) {
        let _ = obj.set(scope, k.into(), v8::Integer::new(scope, val).into());
    }
}

/// 设 event 实例的 init 属性（type/bubbles/cancelable/composed + 派发态默认）。
///
/// 刀89-C（wptfyi-dom DC-2，2026-11-30）：以下 9 名必须以 **own data 属性**安装
///（`define_property`，{writable, enumerable, configurable} 全 true），不能用 `obj.set`（[[Set]]）：
/// shim 侧刀89-C 已把 Event.prototype 同名访问器升级为 readonly 规范形（set:undefined，
/// dom.idl readonly attribute），[[Set]] 沿原型链命中 get-only accessor 静默失败、不建 own——
/// 原生构造产物丢失全部 init 字段，shim `_zwDispatchGuard` 的 typeof type 守卫随之拒收
///（WPT dom 电池 Event-dispatch-click / Document-createEvent / Event-subclasses-constructors
/// 族失败实证，zz-k89c probe10 gOPN 差集恰为 9 名）。own 属性读序优先于原型访问器，dispatch
/// 期覆写（Rust `dispatch_event_impl` / shim `_zwEvSetM`）沿用 [[Set]] 即命中自身 own data 写点，
/// 终态与刀89-C 前 legacy setter 无槽分支（defineProperty {w,e,c} 全 true）逐字节同形。
fn set_event_init(
    scope: &mut v8::PinScope,
    obj: v8::Local<v8::Object>,
    event_type: &str,
    bubbles: bool,
    cancelable: bool,
) {
    // 注：new_from_value_writable 构造器的 enumerable/configurable 默认 false（实测 probe10
    // gOPD e=false），显式 set_enumerable/set_configurable(true) 对齐 HEAD legacy setter
    // 无槽分支终态 {writable, enumerable, configurable} 全 true。
    fn def_str(scope: &mut v8::PinScope, obj: v8::Local<v8::Object>, name: &str, val: &str) {
        if let (Some(k), Some(v)) = (v8::String::new(scope, name), v8::String::new(scope, val)) {
            let mut pd = v8::PropertyDescriptor::new_from_value_writable(v.into(), true);
            pd.set_enumerable(true);
            pd.set_configurable(true);
            let _ = obj.define_property(scope, k.into(), &pd);
        }
    }
    fn def_bool(scope: &mut v8::PinScope, obj: v8::Local<v8::Object>, name: &str, val: bool) {
        if let Some(k) = v8::String::new(scope, name) {
            let mut pd = v8::PropertyDescriptor::new_from_value_writable(v8::Boolean::new(scope, val).into(), true);
            pd.set_enumerable(true);
            pd.set_configurable(true);
            let _ = obj.define_property(scope, k.into(), &pd);
        }
    }
    fn def_num(scope: &mut v8::PinScope, obj: v8::Local<v8::Object>, name: &str, val: f64) {
        if let Some(k) = v8::String::new(scope, name) {
            let mut pd = v8::PropertyDescriptor::new_from_value_writable(v8::Number::new(scope, val).into(), true);
            pd.set_enumerable(true);
            pd.set_configurable(true);
            let _ = obj.define_property(scope, k.into(), &pd);
        }
    }
    fn def_null(scope: &mut v8::PinScope, obj: v8::Local<v8::Object>, name: &str) {
        if let Some(k) = v8::String::new(scope, name) {
            let mut pd = v8::PropertyDescriptor::new_from_value_writable(v8::null(scope).into(), true);
            pd.set_enumerable(true);
            pd.set_configurable(true);
            let _ = obj.define_property(scope, k.into(), &pd);
        }
    }
    def_str(scope, obj, "type", event_type);
    def_bool(scope, obj, "bubbles", bubbles);
    def_bool(scope, obj, "cancelable", cancelable);
    def_bool(scope, obj, "composed", false);
    // 派发态属性默认（dispatchEvent 派发时覆写 target/currentTarget/eventPhase）。
    def_null(scope, obj, "target");
    def_null(scope, obj, "currentTarget");
    // srcElement（js-dom M4 R32，spec `dom-event-srcelement`）：Event.target 的 legacy IE 别名
    //（IDL getter 返 target）。保持 `obj.set`（[[Set]]）——Event.prototype.srcElement（R138）
    // getter-only accessor 下 [[Set]] 静默失败即 HEAD 形（原生实例无 own srcElement，读侧经
    // R138 getter 回落 target）。
    if let Some(k) = v8::String::new(scope, "srcElement") {
        let _ = obj.set(scope, k.into(), v8::null(scope).into());
    }
    def_num(scope, obj, "eventPhase", 0.0);
    def_bool(scope, obj, "defaultPrevented", false);
    // isTrusted 保持 `obj.set`（[[Set]]）：原型链上无同名访问器，[[Set]] 直建 own，与 HEAD 一致。
    if let Some(k) = v8::String::new(scope, "isTrusted") {
        let _ = obj.set(scope, k.into(), v8::Boolean::new(scope, false).into());
    }
    // timeStamp（spec `Event.timeStamp` = DOMHighResTimeStamp，js-dom R22）：创建时刻的单调 perf time（ms，
    // 子毫秒）。旧恒 0 致 WPT Event-timestamp-safe-resolution do-while(==0) 死循环。f64（Number）——spec 要求
    // 子毫秒精度（5µs 分辨率断言），Integer 会丢精度。
    def_num(scope, obj, "timeStamp", perf_now_ms());
}

/// `new Event(type, eventInitDict?)` 构造器（spec `dom-event-constructor`）：设 init 属性于 `this`。
/// 不设 ReturnValue（undefined → V8 用 `this`，标准构造器语义）。
fn native_event_constructor_invoke(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    _rv: v8::ReturnValue<v8::Value>,
) {
    let this = args.this();
    let event_type = string_arg(scope, &args, 0);
    let bubbles = init_bool(scope, &args, 1, "bubbles");
    let cancelable = init_bool(scope, &args, 1, "cancelable");
    set_event_init(scope, this, &event_type, bubbles, cancelable);
}

/// `new CustomEvent(type, eventInitDict?)` 构造器（spec `dom-customevent-constructor`）：Event +
/// `detail`（init dict `detail` 字段，缺省 null）。复用 [`native_event_constructor_invoke`] 的 init 属性。
fn native_custom_event_constructor_invoke(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    _rv: v8::ReturnValue<v8::Value>,
) {
    let this = args.this();
    let event_type = string_arg(scope, &args, 0);
    let bubbles = init_bool(scope, &args, 1, "bubbles");
    let cancelable = init_bool(scope, &args, 1, "cancelable");
    set_event_init(scope, this, &event_type, bubbles, cancelable);
    // detail：从 init dict 读原值（任意类型），缺省 / undefined → null。Object::get 对缺失属性返
    // Some(undefined)（非 None），故显式判 undefined 回落 null（spec：detail 缺省 null）。
    let detail = match v8::Local::<v8::Object>::try_from(args.get(1)) {
        Ok(opts) => {
            let v = v8::String::new(scope, "detail").and_then(|k| opts.get(scope, k.into()));
            match v {
                Some(v) if !v.is_null() && !v.is_undefined() => v,
                _ => v8::null(scope).into(),
            }
        }
        Err(_) => v8::null(scope).into(),
    };
    if let Some(k) = v8::String::new(scope, "detail") {
        let _ = this.set(scope, k.into(), detail);
    }
}

/// `new MouseEvent(type, eventInitDict?)` 构造器（spec UIEvent/MouseEvent）：Event init 属性 +
/// 鼠标字段（坐标/按钮/修饰键，init dict 读，缺省 0/false）。inherits Event 模板（instanceof MouseEvent/Event）。
fn native_mouse_event_constructor_invoke(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    _rv: v8::ReturnValue<v8::Value>,
) {
    let this = args.this();
    let event_type = string_arg(scope, &args, 0);
    let bubbles = init_bool(scope, &args, 1, "bubbles");
    let cancelable = init_bool(scope, &args, 1, "cancelable");
    set_event_init(scope, this, &event_type, bubbles, cancelable);
    // UIEvent.detail + 坐标族 + button/buttons（缺省 0）。先取值再设（避 scope 双重 mutable borrow）。
    // uievents-compat 尾簇 10（2026-10-05）：坐标族 floor + page/offset 派生对齐 shim
    // `_zwMouseCoordInit`（尾簇 6 只覆盖了 shim 构造路径；native 模板是唯一生产路径
    // ——R384——此前 truncate 且缺 offsetX/offsetY 属性，WPT
    // pointerevent_fractional_coordinates_untrusted 的 MouseEvent 11 型 × 32 subtest
    // 全灭：offsetX=undefined、负值 floor 位 clientX=-0.7 报 0）。
    //   screenX/screenY/clientX/clientY = floor(init)（浏览器坐标语义——双引擎对
    //   Math.floor 逐位断言，WebIDL truncate 不符实测）；
    //   pageX/pageY = init 给了则 floor 采信，否则派生 = floor(clientX/Y)（target-less
    //   构造的 CSSOM-View 语义，scroll 0）；
    //   offsetX/offsetY = 同 pageX（缺 target 时 = floor(client)， undispatched 事件
    //   Chrome/Firefox 均如此）——此前属性整体缺失（undefined）。
    for name in ["detail", "movementX", "movementY", "button", "buttons"] {
        let v = init_int(scope, &args, 1, name, 0);
        set_int(scope, this, name, v);
    }
    for name in ["screenX", "screenY", "clientX", "clientY"] {
        let v = init_floor_int(scope, &args, 1, name);
        set_int(scope, this, name, v);
    }
    let client_x = init_floor_int(scope, &args, 1, "clientX");
    let client_y = init_floor_int(scope, &args, 1, "clientY");
    for (name, derived) in [
        ("pageX", client_x),
        ("pageY", client_y),
        ("offsetX", client_x),
        ("offsetY", client_y),
        // uievents-compat 尾簇 37（2026-10-07）：layerX/layerY 反射（WPT
        // uievents/mouse/layer-coords-transform，上游 w3c/uievents#398 + mozilla
        // bug 1975653）。spec = pageX/pageY 减最近分层严格祖先盒原点，无分层祖先
        // → 恒等 pageX。headless 布局无变换几何（分层偏移不可诚实计算）→ 派生 =
        // client（= page 派生值，「无层」分支；shim `_zwMouseCoordInit` 尾簇 37
        // 同款近似，见 props 注册表注记）。transform 感知分层偏移属渲染流域挂账。
        ("layerX", client_x),
        ("layerY", client_y),
    ] {
        // init 显式给了 pageX/offsetX（非标准扩展面，shim R150 同款兼容）→ floor 采信；
        // 缺省 → 派生。`is_number` 门：缺失键 get 返 undefined，其 number_value 是
        // Some(NaN) 而非 None——NaN→0 回落会以 0 压掉派生值（floor≠0 的范围全灭）。
        let explicit = match v8::Local::<v8::Object>::try_from(args.get(1)) {
            Ok(opts) => v8::String::new(scope, name)
                .and_then(|k| opts.get(scope, k.into()))
                .filter(|v| v.is_number())
                .and_then(|v| v.number_value(scope))
                .map(|n| if n.is_finite() { n.floor() as i32 } else { 0 }),
            Err(_) => None,
        };
        set_int(scope, this, name, explicit.unwrap_or(derived));
    }
    // UIEvent.view（R25，缺省 null）——MouseEvent extends UIEvent，WPT 父链检查。
    set_ui_view(scope, this, &args);
    // 修饰键（shiftKey/altKey/ctrlKey/metaKey）。
    set_modifier_keys(scope, this, &args);
    // relatedTarget（缺省 / undefined → null）。
    let related = match v8::Local::<v8::Object>::try_from(args.get(1)) {
        Ok(opts) => {
            let v = v8::String::new(scope, "relatedTarget").and_then(|k| opts.get(scope, k.into()));
            match v {
                Some(v) if !v.is_null() && !v.is_undefined() => v,
                _ => v8::null(scope).into(),
            }
        }
        Err(_) => v8::null(scope).into(),
    };
    if let Some(k) = v8::String::new(scope, "relatedTarget") {
        let _ = this.set(scope, k.into(), related);
    }
}

/// `new KeyboardEvent(type, eventInitDict?)` 构造器（spec KeyboardEvent）：Event init 属性 +
/// 键盘字段（key/code/修饰键/repeat/isComposing/keyCode/charCode/location，init dict 读，缺省）。
/// inherits Event 模板（instanceof KeyboardEvent/Event）。
fn native_keyboard_event_constructor_invoke(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    _rv: v8::ReturnValue<v8::Value>,
) {
    let this = args.this();
    let event_type = string_arg(scope, &args, 0);
    let bubbles = init_bool(scope, &args, 1, "bubbles");
    let cancelable = init_bool(scope, &args, 1, "cancelable");
    set_event_init(scope, this, &event_type, bubbles, cancelable);
    // key/code（缺省 ""）。先取值再设（避 scope 双重 mutable borrow）。
    let key = init_string(scope, &args, 1, "key", "");
    let code = init_string(scope, &args, 1, "code", "");
    if let (Some(k), Some(v)) = (v8::String::new(scope, "key"), v8::String::new(scope, &key)) {
        let _ = this.set(scope, k.into(), v.into());
    }
    if let (Some(k), Some(v)) = (v8::String::new(scope, "code"), v8::String::new(scope, &code)) {
        let _ = this.set(scope, k.into(), v.into());
    }
    // UIEvent.view（R25，缺省 null）——KeyboardEvent extends UIEvent，WPT 父链检查。
    set_ui_view(scope, this, &args);
    // js-dom M4 R109：UIEvent.detail（缺省 0）——KeyboardEvent extends UIEvent，WPT
    // Event-subclasses-constructors assert_props 递归父链检查 `'detail' in event`。
    let detail = init_int(scope, &args, 1, "detail", 0);
    set_int(scope, this, "detail", detail);
    // 修饰键。
    set_modifier_keys(scope, this, &args);
    // repeat / isComposing（缺省 false）。
    for name in ["repeat", "isComposing"] {
        let val = init_bool(scope, &args, 1, name);
        if let Some(k) = v8::String::new(scope, name) {
            let _ = this.set(scope, k.into(), v8::Boolean::new(scope, val).into());
        }
    }
    // keyCode/charCode/location（缺省 0）。
    let key_code = init_int(scope, &args, 1, "keyCode", 0);
    set_int(scope, this, "keyCode", key_code);
    for name in ["charCode", "location"] {
        let v = init_int(scope, &args, 1, name, 0);
        set_int(scope, this, name, v);
    }
    // which（R25）：KeyboardEvent.which legacy 属性。缺省回退 keyCode（spec：which = keyCode 兼容）。
    let which = init_int(scope, &args, 1, "which", key_code);
    set_int(scope, this, "which", which);
}

/// `new SecurityPolicyViolationEvent(type, initDict?)` 构造器（spec CSP3
/// `securitypolicyviolationevent-interface`，
/// https://www.w3.org/TR/CSP3/#securitypolicyviolationevent-interface）：type 必需
///（无参 / undefined → TypeError）；init dict 全字段可选——字符串成员缺省 ""，
/// statusCode/lineNumber/columnNumber 缺省 0，disposition 缺省 "enforce"。
/// WPT constructor-required-fields（content-security-policy/securitypolicyviolation/）
/// 为验收面（全部成员「不必需」断言 + 缺省值断言）。
fn native_securitypolicyviolation_event_constructor_invoke(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    _rv: v8::ReturnValue<v8::Value>,
) {
    // type 必需（spec init dict required member）：无参或 undefined → TypeError。
    if args.length() < 1 || args.get(0).is_undefined() {
        if let Some(m) = v8::String::new(
            scope,
            "Failed to construct 'SecurityPolicyViolationEvent': 1 argument required, but only 0 present.",
        ) {
            scope.throw_exception(v8::Exception::type_error(scope, m));
        }
        return;
    }
    let this = args.this();
    let event_type = string_arg(scope, &args, 0);
    let bubbles = init_bool(scope, &args, 1, "bubbles");
    let cancelable = init_bool(scope, &args, 1, "cancelable");
    set_event_init(scope, this, &event_type, bubbles, cancelable);
    // 字符串成员（缺省 ""）。init_string 对 absent/undefined 走 to_string 落 "undefined"
    // 字面——本接口缺省语义为 ""，故显式 undefined/null 判定回落缺省（同
    // native_custom_event_constructor_invoke 的 detail 判定形态）。
    for name in [
        "documentURI",
        "referrer",
        "blockedURI",
        "violatedDirective",
        "effectiveDirective",
        "originalPolicy",
        "sourceFile",
        "sample",
    ] {
        let val = match v8::Local::<v8::Object>::try_from(args.get(1)) {
            Ok(opts) => v8::String::new(scope, name)
                .and_then(|k| opts.get(scope, k.into()))
                .filter(|v| !v.is_null() && !v.is_undefined())
                .and_then(|v| v.to_string(scope).map(|s| s.to_rust_string_lossy(scope)))
                .unwrap_or_default(),
            Err(_) => String::new(),
        };
        if let (Some(k), Some(v)) = (v8::String::new(scope, name), v8::String::new(scope, &val)) {
            let _ = this.set(scope, k.into(), v.into());
        }
    }
    // disposition（缺省 "enforce"；同上 undefined 判定）。
    let disposition = match v8::Local::<v8::Object>::try_from(args.get(1)) {
        Ok(opts) => v8::String::new(scope, "disposition")
            .and_then(|k| opts.get(scope, k.into()))
            .filter(|v| !v.is_null() && !v.is_undefined())
            .and_then(|v| v.to_string(scope).map(|s| s.to_rust_string_lossy(scope)))
            .unwrap_or_else(|| "enforce".to_string()),
        Err(_) => "enforce".to_string(),
    };
    if let (Some(k), Some(v)) = (
        v8::String::new(scope, "disposition"),
        v8::String::new(scope, &disposition),
    ) {
        let _ = this.set(scope, k.into(), v.into());
    }
    // 数值成员（缺省 0）。
    for name in ["statusCode", "lineNumber", "columnNumber"] {
        let val = init_int(scope, &args, 1, name, 0);
        set_int(scope, this, name, val);
    }
}

/// `event.preventDefault()` 原型方法（spec `dom-event-prevent-default`）：仅当 `cancelable` 时设
/// `defaultPrevented=true`。headless 无浏览器默认行为，故仅记账（供 dispatchEvent 返值语义后续）。
/// R3147：`pub(super)`——[`event_target::dispatch_event_impl`] 对 plain event 对象（如 `element.click()`
/// 构造的合成事件，无 Event 原型）「缺失时注入」preventDefault，使监听器 `e.preventDefault()` 可用 +
/// 派发返值正确反映 defaultPrevented（同 stopPropagation 注入 pattern）。
pub(super) fn native_prevent_default_invoke(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    _rv: v8::ReturnValue<v8::Value>,
) {
    let obj = args.this();
    let cancelable = v8::String::new(scope, "cancelable")
        .and_then(|k| obj.get(scope, k.into()))
        .is_some_and(|v| v.is_true());
    if cancelable && let Some(k) = v8::String::new(scope, "defaultPrevented") {
        let _ = obj.set(scope, k.into(), v8::Boolean::new(scope, true).into());
    }
}

/// `event.initEvent(type, bubbles, cancelable)` 原型方法（spec `dom-event-initevent`，legacy）：
/// 重置 event 为「已初始化未派发」态——复用 [`set_event_init`] 设 type/bubbles/cancelable + 派发态默认
///（target/currentTarget=null、eventPhase=0、defaultPrevented=false）。dispatchEvent 派发前复位 stop flag，
/// 故 initEvent 不必显式清。子类（MouseEvent 等）经原型链继承可达（spec 各有 initXxxEvent，本切片基类通用）。
///
/// t8k（bilibili 页空白菜第二断层）：initEvent 是 spec 的 **initialize** 路径
///（`concept-event-initialize`），须置 initialized flag——shim `document.createEvent`
/// 在 native 实例上置 `_zwUninitialized = true`（js-dom M4 R106），dispatch 守卫
///（shim `_zwDispatchGuard`）见 flag 仍置即抛 InvalidStateError。native 版此前不清
/// flag，且 shim 版 initEvent 因「`Event.prototype.initEvent` 已存在则不覆盖」守卫
/// 永不安装 → legacy 页面三连 `createEvent + initEvent + dispatchEvent` 全灭
///（bili-header emitter / core-js unhandledrejection polyfill 实证）。
/// FIXME（native initEvent 剩余 spec 面）：派发中调用应 no-op（`concept-event-initialize`
/// 步骤 1，shim 版 R106 已实现）；首参 mandatory TypeError（shim 版 R110 同款）。
// https://dom.spec.whatwg.org/#dom-event-initevent
// https://dom.spec.whatwg.org/#concept-event-initialize
fn native_init_event_invoke(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    _rv: v8::ReturnValue<v8::Value>,
) {
    let this = args.this();
    let event_type = string_arg(scope, &args, 0);
    let bubbles = args.get(1).is_true();
    let cancelable = args.get(2).is_true();
    set_event_init(scope, this, &event_type, bubbles, cancelable);
    // initialize 步骤：置 initialized flag（清 shim R106 的未初始化印记；未印记实例
    // 写 false 无副作用——own data 属性）。
    if let Some(k) = v8::String::new(scope, "_zwUninitialized") {
        let _ = this.set(scope, k.into(), v8::Boolean::new(scope, false).into());
    }
}

/// `__zw_native_create_event(type)`：spec `dom-document-createevent`（legacy 事件创建——`document.createEvent`）。
/// 映射 legacy DOM type 字符串 → 构造器名，`new Ctor()`（无参，构造器设默认 init）产 instanceof Event 对象
///（派发态默认 + 原型 stop/preventDefault/initEvent 经原型链可达）；后续 `initEvent` 覆写。
///
/// 映射：`Event`/`Events`/`HTMLEvents`/未知 → `Event`；`CustomEvent` → `CustomEvent`；
/// `MouseEvent`/`MouseEvents` → `MouseEvent`；`KeyboardEvent`/`KeyboardEvents` → `KeyboardEvent`
///（spec 各 type 应抛 NotSupportedError，本切片未知 → Event best-effort）。
pub(super) fn native_create_event_invoke(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let type_str = string_arg(scope, &args, 0);
    let ctor_name = match type_str.as_str() {
        "CustomEvent" => "CustomEvent",
        "MouseEvent" | "MouseEvents" => "MouseEvent",
        "KeyboardEvent" | "KeyboardEvents" => "KeyboardEvent",
        // "Event"/"Events"/"HTMLEvents"/未知 → Event（spec 未知应抛，best-effort Event）。
        _ => "Event",
    };
    // 查全局构造器（Event/CustomEvent/MouseEvent/KeyboardEvent 经 build_and_register 注册）。
    let context = scope.get_current_context();
    let global = context.global(scope);
    let Some(ctor_key) = v8::String::new(scope, ctor_name) else {
        return;
    };
    let Some(ctor_val) = global.get(scope, ctor_key.into()) else {
        return;
    };
    let Ok(ctor) = v8::Local::<v8::Function>::try_from(ctor_val) else {
        return;
    };
    // new Ctor("") — 传空串 type（构造器设默认 init：type="" / bubbles=false / cancelable=false），
    // 返 instanceof Ctor 对象。spec createEvent 返「未初始化」event（type="" 待 initEvent 覆写）。
    let new_args: Vec<v8::Local<v8::Value>> = match v8::String::new(scope, "") {
        Some(s) => vec![s.into()],
        None => vec![],
    };
    if let Some(instance) = ctor.new_instance(scope, &new_args) {
        rv.set(instance.into());
    }
}
