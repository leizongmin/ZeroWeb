//! `DOMException`——Web IDL 异常类型（spec `webidl#idl-DOMException`）。
//!
//! 众多 DOM API 校验失败时抛（`classList.add("")`→SyntaxError、`classList.add("a b")`→
//! InvalidCharacterError、`appendChild` 闭环→HierarchyRequestError 等）。WPT `assert_throws_dom`
//! 按 **name**（+ code + `constructor === DOMException`）判定，故原生路径须抛真正的
//! DOMException 实例（非 `v8::Exception::type_error`）。
//!
//! 设计（刀159 重写为 WebIDL interface object / interface prototype object 规范形）：
//! DOMException 是纯数据对象，无 internal slot 指向 Rust——实例状态存 **v8 Private 槽**
//! （页面完全不可见），`name`/`message`/`code` 为**原型 accessor**（enumerable/configurable
//! true，getter 品牌门非平台 this 抛 TypeError，readonly 无 setter）。自有属性谱：
//! 常量双面挂构造器与原型（{writable:false, enumerable:true, configurable:false}），
//! `stack` 保留实例 own 空串（stack 簇挂账，见 fill_instance），实例其余 own 属性集为空
//! （custom-bindings/constructor-behavior hasOwnProperty 面＋idlharness must-inherit）。
//! 构造器经 [`build_and_register`] 注册全局（{writable:true, enumerable:false,
//! configurable:true}）；Rust 侧校验失败经 [`throw_dom_exception`] 构造实例并抛。
//! 与 shim polyfill part01b.js 同刀同形（A/B 等价）。
//!
//! spec：DOMException name↔code 表 https://webidl.spec.whatwg.org/#dfn-error-names-table
//! spec：interface object https://webidl.spec.whatwg.org/#interface-object
//! spec：interface prototype object https://webidl.spec.whatwg.org/#interface-prototype-object

/// DOMException name → legacy code（spec error-names-table；0 = 无 legacy code）。
///
/// 仅列 dom_bindings 当前会用到的 name；未列入的 name 返 0（spec 允许新 name 无 legacy code）。
fn code_for_name(name: &str) -> u32 {
    match name {
        "IndexSizeError" => 1,
        "HierarchyRequestError" => 3,
        "WrongDocumentError" => 4,
        "InvalidCharacterError" => 5,
        "NoModificationAllowedError" => 7,
        "NotFoundError" => 8,
        "NotSupportedError" => 9,
        "InUseAttributeError" => 10,
        "InvalidStateError" => 11,
        "SyntaxError" => 12,
        "InvalidModificationError" => 13,
        "NamespaceError" => 14,
        "InvalidAccessError" => 15,
        "TypeMismatchError" => 17,
        "SecurityError" => 18,
        "NetworkError" => 19,
        "AbortError" => 20,
        "URLMismatchError" => 21,
        "QuotaExceededError" => 22,
        "TimeoutError" => 23,
        "InvalidNodeTypeError" => 24,
        "DataCloneError" => 25,
        _ => 0,
    }
}

/// legacy 常量全表（Web IDL §1.2 code 值；部分码无现代 name，仅常量）——构造器与原型
/// 双面同 desc 挂载（DOMException-constants 语料对两对象各 own＋desc 断言）。
const DE_CONSTANTS: &[(&str, u32)] = &[
    ("INDEX_SIZE_ERR", 1),
    ("DOMSTRING_SIZE_ERR", 2),
    ("HIERARCHY_REQUEST_ERR", 3),
    ("WRONG_DOCUMENT_ERR", 4),
    ("INVALID_CHARACTER_ERR", 5),
    ("NO_DATA_ALLOWED_ERR", 6),
    ("NO_MODIFICATION_ALLOWED_ERR", 7),
    ("NOT_FOUND_ERR", 8),
    ("NOT_SUPPORTED_ERR", 9),
    ("INUSE_ATTRIBUTE_ERR", 10),
    ("INVALID_STATE_ERR", 11),
    ("SYNTAX_ERR", 12),
    ("INVALID_MODIFICATION_ERR", 13),
    ("NAMESPACE_ERR", 14),
    ("INVALID_ACCESS_ERR", 15),
    ("VALIDATION_ERR", 16),
    ("TYPE_MISMATCH_ERR", 17),
    ("SECURITY_ERR", 18),
    ("NETWORK_ERR", 19),
    ("ABORT_ERR", 20),
    ("URL_MISMATCH_ERR", 21),
    ("QUOTA_EXCEEDED_ERR", 22),
    ("TIMEOUT_ERR", 23),
    ("INVALID_NODE_TYPE_ERR", 24),
    ("DATA_CLONE_ERR", 25),
];

/// 实例状态 Private 槽键（for_api 按 isolate 全局名注册，静态固定键不回收）。
const PRIV_NAME: &str = "DOMException#name";
const PRIV_MESSAGE: &str = "DOMException#message";
const PRIV_CODE: &str = "DOMException#code";
/// 刀179（wptfyi-dom es-exceptions）：stack 槽（headless 空串——`Error.prototype.stack`
/// getter own 缺席时 fallback 读）＋is-error 品牌槽（`Error.isError` 覆写补判）。
const PRIV_STACK: &str = "DOMException#stack";
const PRIV_ISERR: &str = "DOMException#is-error-brand";

fn priv_symbol<'s>(scope: &mut v8::PinScope<'s, '_>, tag: &str) -> v8::Local<'s, v8::Private> {
    v8::Private::for_api(scope, v8::String::new(scope, tag))
}

/// IDL attribute getter 品牌门：this 须是 DE 实例（构造器填 [`PRIV_CODE`] 槽）。
/// 非平台对象 this 抛 TypeError（idlharness "calling getter on wrong object type must
/// throw TypeError"＋custom-bindings brand checks／原型直读面）。code=0（name=Error）
/// 实例经 Private 槽存在性判别（0 值亦算已填）。
fn de_brand_ok(scope: &mut v8::PinScope, this: v8::Local<v8::Object>) -> bool {
    let p = priv_symbol(scope, PRIV_CODE);
    this.get_private(scope, p).is_some_and(|v| !v.is_undefined())
}

/// 通用 getter 体：品牌门通过后读 [`PRIV_NAME`]/[`PRIV_MESSAGE`]/[`PRIV_CODE`] 槽。
/// **accessor-property 形**（[`v8::ObjectTemplate::set_accessor_property`]，ES accessor
/// 语义）：getter 是 FunctionTemplate 生成函数，invoked 时 `args.this()`＝receiver
/// （v8 FFI 的 native data property 回调 [`v8::PropertyCallbackArguments`] 只暴露
/// `holder()` 不暴露 receiver——holder 是安装 accessor 的原型对象，非实例，读不到
/// Private 槽，故必须走 accessor-property 形）。
fn de_slot_getter(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
    tag: &str,
) {
    let this = args.this();
    if !de_brand_ok(scope, this) {
        let msg = v8::String::new(scope, "Illegal invocation").unwrap();
        scope.throw_exception(v8::Exception::type_error(scope, msg));
        return;
    }
    let p = priv_symbol(scope, tag);
    if let Some(v) = this.get_private(scope, p) {
        rv.set(v);
    }
}

/// `name` accessor getter（readonly，无 setter）。
fn native_de_name_getter(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    rv: v8::ReturnValue<v8::Value>,
) {
    de_slot_getter(scope, args, rv, PRIV_NAME);
}

/// `message` accessor getter（readonly，无 setter）。
fn native_de_message_getter(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    rv: v8::ReturnValue<v8::Value>,
) {
    de_slot_getter(scope, args, rv, PRIV_MESSAGE);
}

/// `code` accessor getter（readonly，无 setter）。
fn native_de_code_getter(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    rv: v8::ReturnValue<v8::Value>,
) {
    de_slot_getter(scope, args, rv, PRIV_CODE);
}

/// `new DOMException(message [, name])` 构造器 invoke（spec `webidl#dom-domexception-domexception`）。
///
/// `message` 缺省 ""、`name` 缺省 "Error"。实例状态经 [`fill_instance`] 写 Private 槽。
/// 非 `new` 调用抛 TypeError（WebIDL 构造器语义；custom-bindings「Cannot construct
/// without new」断言面）。
pub(super) fn native_dom_exception_constructor_invoke(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    // WebIDL 构造器必须 new（刀159：custom-bindings/constructor-behavior 无 new 面）。
    if !args.is_construct_call() {
        let msg = v8::String::new(scope, "Constructor DOMException requires 'new'").unwrap();
        scope.throw_exception(v8::Exception::type_error(scope, msg));
        return;
    }
    // spec `webidl#dom-domexception-domexception`：message 缺省 ""、name 缺省 "Error"。
    // 注意 `string_arg` 对缺省/undefined 参数返 "undefined"（JS ToString），故须先判 undefined。
    // `new DOMException()`（无参）→ message="" name="Error"；`new DOMException('m')` → name="Error"。
    let message = if args.get(0).is_undefined() {
        String::new()
    } else {
        super::string_arg(scope, &args, 0)
    };
    let name = if args.get(1).is_undefined() {
        "Error".to_string()
    } else {
        let n = super::string_arg(scope, &args, 1);
        // spec：name 显式传空串仍按 "Error"（error-names-table 无空名）。非空用原值。
        if n.is_empty() { "Error".to_string() } else { n }
    };
    let this = args.this();
    // new 调用：This 的 prototype 是 DOMException.prototype → Private 槽写在 This 上。
    fill_instance(scope, &this, &message, &name);
    rv.set(this.into());
}

/// 在给定对象（`new DOMException(...)` 的 `This`）上写 Private 槽实例状态。
///
/// 刀159 规范形：`name`/`message`/`code` 为原型 accessor（this 经品牌门读槽），实例
/// own 属性集除 `stack` 外为空——custom-bindings hasOwnProperty 与 idlharness
/// must-inherit（assert_inherits 非 own）断言面。旧 own 直写形（R5 fill）随之退役。
fn fill_instance(scope: &mut v8::PinScope, obj: &v8::Local<v8::Object>, message: &str, name: &str) {
    let mut set_priv_str = |tag: &str, val: &str| {
        if let Some(v) = v8::String::new(scope, val) {
            let p = priv_symbol(scope, tag);
            let _ = obj.set_private(scope, p, v.into());
        }
    };
    set_priv_str(PRIV_MESSAGE, message);
    set_priv_str(PRIV_NAME, name);
    let code = code_for_name(name);
    let code_v = v8::Integer::new(scope, code as i32);
    let code_p = priv_symbol(scope, PRIV_CODE);
    let _ = obj.set_private(scope, code_p, code_v.into());
    // 刀179（wptfyi-dom es-exceptions，proposal-error-stack-accessor）：stack 规范形
    // ——实例 **非 own**（读面经 Error.prototype.stack accessor（build_and_register
    // 装）→ own 缺席 → PRIV_STACK 槽 fallback）。旧 own 直写形（stack=""）截挡
    // "does not have an own stack property" 断言。headless 无真调用栈，槽值空串
    //（libs 读 .stack 容忍空）。PRIV_ISERR 品牌槽供 Error.isError 覆写补判
    //（whatwg/webidl#1421 DOMException 判 error——原生 is_native_error 不识 DE）。
    if let Some(v) = v8::String::new(scope, "") {
        let p = priv_symbol(scope, PRIV_STACK);
        let _ = obj.set_private(scope, p, v.into());
    }
    let iserr_p = priv_symbol(scope, PRIV_ISERR);
    let _ = obj.set_private(scope, iserr_p, v8::Boolean::new(scope, true).into());
    // R209（js-dom M4）：legacy code 常量的 WPT dom/common.js getDomExceptionName
    // 消费路径是 `for (prop in e)`——for-in 含原型链可枚举属性，原型规范形常量
    // （[`build_and_register`] {writable:false, enumerable:true} 双面挂载）即供值，
    // **实例不再 own 挂点**（真浏览器 own 属性集为空）。
}

/// 刀179：`Error.prototype.stack` getter——own data first（native Error 的 V8 own
/// 形与 setter 装形保真）→ DOMException [`PRIV_STACK`] 槽 fallback → undefined。
/// https://tc39.es/proposal-error-stack-accessor/
fn native_error_stack_getter(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let this = args.this();
    let Some(key) = v8::String::new(scope, "stack") else {
        return;
    };
    // own 优先（desc 对象形取 value 字段；accessor 形 desc 无 value 字段 → undefined
    // → 落槽 fallback）。
    if let Some(desc) = this.get_own_property_descriptor(scope, key.into())
        && let Ok(dobj) = v8::Local::<v8::Object>::try_from(desc)
        && let Some(vk) = v8::String::new(scope, "value")
        && let Some(v) = dobj.get(scope, vk.into())
        && !v.is_undefined()
    {
        rv.set(v);
        return;
    }
    let p = priv_symbol(scope, PRIV_STACK);
    if let Some(v) = this.get_private(scope, p)
        && !v.is_undefined()
    {
        rv.set(v);
    }
}

/// 刀179：`Error.prototype.stack` setter——Error.prototype 本身 no-op（判据
/// "setter ignores Error.prototype itself"：调用后仍须 accessor 形）；其余 receiver
/// 装 own data {writable:true, enumerable:true, configurable:true}（NONE 缺省形，
/// 判据体 desc 断言形）。
fn native_error_stack_setter(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    _rv: v8::ReturnValue<v8::Value>,
) {
    let this = args.this();
    let context = scope.get_current_context();
    let global = context.global(scope);
    let Some(ek) = v8::String::new(scope, "Error") else {
        return;
    };
    let Some(err_ctor) = global
        .get(scope, ek.into())
        .and_then(|v| v8::Local::<v8::Function>::try_from(v).ok())
    else {
        return;
    };
    let Some(pk) = v8::String::new(scope, "prototype") else {
        return;
    };
    let Some(err_proto) = err_ctor
        .get(scope, pk.into())
        .and_then(|v| v8::Local::<v8::Object>::try_from(v).ok())
    else {
        return;
    };
    if this.strict_equals(err_proto.into()) {
        return;
    }
    let Some(key) = v8::String::new(scope, "stack") else {
        return;
    };
    let _ = this.define_own_property(scope, key.into(), args.get(0), v8::PropertyAttribute::NONE);
}

/// 刀179：`Error.isError` 覆写——whatwg/webidl#1421 DOMException 判 error。原生
/// branding 走 `v8::Value::is_native_error`（Error/TypeError/RangeError… 原生形）；
/// DOMException 经 [`PRIV_ISERR`] 品牌槽补判（fill_instance 置位）。其余（普通对象/
/// 原始值）false。
// https://github.com/whatwg/webidl/pull/1421
fn native_error_is_error(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let arg = args.get(0);
    if arg.is_native_error() {
        rv.set(v8::Boolean::new(scope, true).into());
        return;
    }
    let is_err = v8::Local::<v8::Object>::try_from(arg)
        .ok()
        .and_then(|obj| {
            let p = priv_symbol(scope, PRIV_ISERR);
            obj.get_private(scope, p)
        })
        .is_some_and(|v| v.boolean_value(scope));
    rv.set(v8::Boolean::new(scope, is_err).into());
}

/// 注册全局 `DOMException` 构造器（`install_dom_bindings` 调）。
///
/// 刀159 规范形（本地 Chromium oracle；idlharness existence/constants/attributes 断言面）：
/// 常量双面 {writable:false, enumerable:true, configurable:false}；name/message/code 为
/// 原型 accessor（{enumerable:true, configurable:true}，getter 品牌门，readonly 无 setter）；
/// @@toStringTag 'DOMException'（class-string 面）；prototype 槽 {writable:false,
/// enumerable:false, configurable:false}；全局自有属性 {writable:true, enumerable:false,
/// configurable:true}。无自有 `toString`——继承 Error.prototype.toString（"name: message"
/// 语义经品牌门 getter 承担；custom-bindings「Inherits its toString() from Error.prototype」面）。
pub(super) fn build_and_register(scope: &mut v8::PinScope, global: v8::Local<v8::Object>) {
    // 幂等：install_dom_bindings 在 webview native_dom=true 路径被多次调（run_page_scripts +
    // execute_script 各一次），每次建新 FunctionTemplate 会覆盖全局 DOMException → 抛出的异常
    // 持有旧构造器、全局是新构造器，`e.constructor === DOMException` 失败（"wrong global"）。
    // 若全局已有 DOMException（首次 install 装的），跳过重建，复用同一构造器。
    let has_dom_exception = v8::String::new(scope, "DOMException")
        .and_then(|key| global.get(scope, key.into()))
        .is_some_and(|v| !v.is_undefined() && !v.is_null());
    if has_dom_exception {
        return;
    }
    let tmpl = v8::FunctionTemplate::builder(native_dom_exception_constructor_invoke).build(scope);
    // prototype 槽 desc 规范形（idlharness「DOMException.prototype should not be writable」面）。
    // https://webidl.spec.whatwg.org/#interface-prototype-object
    tmpl.read_only_prototype();
    let proto = tmpl.prototype_template(scope);
    // legacy 常量双面挂载——原型侧 {writable:false, enumerable:true, configurable:false}
    // （READ_ONLY|DONT_DELETE；enumerable 缺省 true）。构造器侧同 desc 于实例化后挂。
    for (const_name, code) in DE_CONSTANTS {
        let Some(k) = v8::String::new(scope, const_name) else {
            continue;
        };
        let v = v8::Integer::new(scope, *code as i32);
        proto.set_with_attr(
            k.into(),
            v.into(),
            v8::PropertyAttribute::READ_ONLY | v8::PropertyAttribute::DONT_DELETE,
        );
    }
    // name/message/code 原型 accessor（readonly 属性无 setter——desc set:undefined；
    // 非平台 this 经品牌门抛 TypeError）。{enumerable:true, configurable:true} 缺省形
    //（PropertyAttribute::NONE）。accessor-property 形：getter 为 FunctionTemplate 生成
    // 函数（ES accessor 语义，receiver 经 args.this()——见 [`de_slot_getter]）。
    let name_tmpl = v8::FunctionTemplate::builder(native_de_name_getter).build(scope);
    let message_tmpl = v8::FunctionTemplate::builder(native_de_message_getter).build(scope);
    let code_tmpl = v8::FunctionTemplate::builder(native_de_code_getter).build(scope);
    if let Some(k) = v8::String::new(scope, "name") {
        proto.set_accessor_property(k.into(), Some(name_tmpl), None, v8::PropertyAttribute::NONE);
    }
    if let Some(k) = v8::String::new(scope, "message") {
        proto.set_accessor_property(k.into(), Some(message_tmpl), None, v8::PropertyAttribute::NONE);
    }
    if let Some(k) = v8::String::new(scope, "code") {
        proto.set_accessor_property(k.into(), Some(code_tmpl), None, v8::PropertyAttribute::NONE);
    }
    // @@toStringTag → Object.prototype.toString.call(inst) === "[object DOMException]"
    //（class-string/Stringification 面）。规范 desc {writable:false, enumerable:false,
    // configurable:false}。
    let tag = v8::String::new(scope, "DOMException").unwrap();
    let tag_sym = v8::Symbol::get_to_string_tag(scope);
    proto.set_with_attr(
        unsafe { v8::Local::<v8::Name>::cast_unchecked(tag_sym) },
        tag.into(),
        v8::PropertyAttribute::READ_ONLY | v8::PropertyAttribute::DONT_ENUM | v8::PropertyAttribute::DONT_DELETE,
    );

    if let (Some(f), Some(key)) = (tmpl.get_function(scope), v8::String::new(scope, "DOMException")) {
        // prototype.constructor → DOMException function（spec：保证 `instance.constructor
        // === DOMException`，WPT assert_throws_dom 最后一步 `e.constructor === self.DOMException`
        // 要求）。FunctionTemplate prototype template 的 set 不接受 Local<Function>（V8 Fatal），
        // 亦不接受 tmpl 自身（循环 CHECK），故改为在 prototype **对象**（构造器 function 的
        // `prototype` 属性，FunctionTemplate 实例化时自动建）上 define constructor——对象
        // define_own_property 接受任意 Value；desc 规范形 {writable:true, enumerable:false,
        // configurable:true}（DONT_ENUM——idlharness「constructor should not be enumerable」面）。
        // R6 修复 R5 的 "wrong global"。
        let proto_obj = v8::String::new(scope, "prototype")
            .and_then(|pk| f.get(scope, pk.into()))
            .and_then(|v| v8::Local::<v8::Object>::try_from(v).ok());
        if let (Some(proto), Some(ck)) = (proto_obj, v8::String::new(scope, "constructor")) {
            let _ = proto.define_own_property(scope, ck.into(), f.into(), v8::PropertyAttribute::DONT_ENUM);
        }
        // legacy 常量构造器侧双面挂载（同原型侧 desc：READ_ONLY|DONT_DELETE）。
        for (const_name, code) in DE_CONSTANTS {
            let Some(k) = v8::String::new(scope, const_name) else {
                continue;
            };
            let v = v8::Integer::new(scope, *code as i32);
            let _ = f.define_own_property(
                scope,
                k.into(),
                v.into(),
                v8::PropertyAttribute::READ_ONLY | v8::PropertyAttribute::DONT_DELETE,
            );
        }
        // 刀159.1：attribute getter 函数名规范形——WebIDL §es-attributes「getter 函数
        // 名＝"get " 拼接属性标识符」（idlharness「DOMException interface: attribute <id>」
        // 断言 `Object.getOwnPropertyDescriptor(proto, id).get.name === "get <id>"`；
        // accessor-property 生成函数默认名空串）。v8 crate 的 FunctionTemplate 未暴露
        // SetName，且 getter Function 仅在实例化后才存在，故经 property descriptor 取
        // getter 用 `Function::set_name` C++ 侧改名（同 R137 构造器改名路径）。
        // https://webidl.spec.whatwg.org/#es-attributes
        if let Some(proto) = proto_obj {
            for attr in ["name", "message", "code"] {
                let Some(k) = v8::String::new(scope, attr) else {
                    continue;
                };
                let Some(desc) = proto
                    .get_own_property_descriptor(scope, k.into())
                    .and_then(|d| v8::Local::<v8::Object>::try_from(d).ok())
                else {
                    continue;
                };
                let Some(get_fn) = v8::String::new(scope, "get")
                    .and_then(|gk| desc.get(scope, gk.into()))
                    .and_then(|v| v8::Local::<v8::Function>::try_from(v).ok())
                else {
                    continue;
                };
                if let Some(n) = v8::String::new(scope, &format!("get {attr}")) {
                    get_fn.set_name(n);
                }
            }
        }
        // R137（js-dom M4）：构造器静态 `name = "DOMException"`——WPT testharness 的
        // `assert_throws_dom(type, ctor, fn)` 按 `funcOrConstructor.name === "DOMException"`
        // 分派构造器形态（非该名 → 把 ctor 当被测函数直接调用，"did not throw" 假失败；
        // Document-createElementNS native 叠加路径 330F 的 assert 簇根因）。V8
        // FunctionTemplate 构造器默认 name 为空串；`f.set("name", ...)` 会被 V8 的
        // 只读 name 拦截（FunctionTemplate 产物的 name 属性 non-writable），须用
        // `Function::set_name` C++ 侧改名。
        f.set_name(key);
        // R384（js-dom M5）：DOMException 原型链挂 Error.prototype（spec WebIDL：
        // DOMException inherits Error——`instanceof Error` 语义；QuickJS 侧
        // quickjs_dom_bindings 的同名构造器以 `Object.create(Error.prototype)` 建
        // 原型链，双引擎对齐）。M5 flip 前此差异被 polyfill 桥遮蔽（shim DOMException
        // 自建链含 Error）；flip 后 globalThis.DOMException = 本构造器，shim reject
        // 路径 `new (globalThis.DOMException || Error)` 产物 instanceof Error 恒 false
        // （webview navigator_registration 断言 "true|true" 的右半失败根因）。
        if let Some(proto) = proto_obj {
            let err_proto = v8::String::new(scope, "Error")
                .and_then(|ek| global.get(scope, ek.into()))
                .and_then(|ev| {
                    v8::Local::<v8::Function>::try_from(ev)
                        .ok()
                        .and_then(|ef| v8::String::new(scope, "prototype").and_then(|pk| ef.get(scope, pk.into())))
                });
            if let Some(ep) = err_proto {
                let _ = proto.set_prototype(scope, ep);
            }
        }
        // 全局自有属性 desc 规范形 {writable:true, enumerable:false, configurable:true}
        //（idlharness「self's property "DOMException" should not be enumerable」面）。
        let _ = global.define_own_property(scope, key.into(), f.into(), v8::PropertyAttribute::DONT_ENUM);

        // 刀179（wptfyi-dom es-exceptions，proposal-error-stack-accessor＋
        // whatwg/webidl#1421）：Error.prototype.stack accessor 化——desc 断言形
        // {get,set,enumerable:false,configurable:true}（DONT_ENUM|DONT_DELETE）；
        // getter own data first → DE PRIV_STACK 槽 fallback（见
        // [`native_error_stack_getter`]）；setter Error.prototype 本身 no-op、其余
        // receiver 装 own data（见 [`native_error_stack_setter`]）。已有 accessor
        // （他通道装过）则跳过防双层包裹。Error.isError 覆写：原生 branding
        //（is_native_error）＋DE PRIV_ISERR 品牌槽；desc 保原生形 {w:true,e:false,
        // c:true}（DONT_ENUM）。幂等：本函数 has_dom_exception 早退门已保单次执行。
        // https://tc39.es/proposal-error-stack-accessor/
        if let Some(ek) = v8::String::new(scope, "Error")
            && let Some(err_ctor) = global
                .get(scope, ek.into())
                .and_then(|v| v8::Local::<v8::Function>::try_from(v).ok())
        {
            if let (Some(pk), Some(sk)) = (v8::String::new(scope, "prototype"), v8::String::new(scope, "stack"))
                && let Some(err_proto) = err_ctor
                    .get(scope, pk.into())
                    .and_then(|v| v8::Local::<v8::Object>::try_from(v).ok())
            {
                let has_accessor = err_proto
                    .get_own_property_descriptor(scope, sk.into())
                    .and_then(|d| v8::Local::<v8::Object>::try_from(d).ok())
                    .and_then(|dobj| v8::String::new(scope, "get").and_then(|gk| dobj.get(scope, gk.into())))
                    .is_some_and(|g| !g.is_undefined());
                if !has_accessor {
                    // function-accessor 形（v8 Object::set_accessor 的 native accessor
                    // 回调只暴露 holder() 不暴露 receiver——刀159 de_slot_getter 同约束，
                    // 实例无关读面必须走 FunctionCallbackArguments this() 形）——经
                    // Object.defineProperty 装 {get,set,e:false,c:true} desc。
                    let g_tmpl = v8::FunctionTemplate::builder(native_error_stack_getter).build(scope);
                    let s_tmpl = v8::FunctionTemplate::builder(native_error_stack_setter).build(scope);
                    if let (Some(gf), Some(sf)) = (g_tmpl.get_function(scope), s_tmpl.get_function(scope))
                        && let Some(ok) = v8::String::new(scope, "Object")
                        && let Some(dk) = v8::String::new(scope, "defineProperty")
                        && let Some(obj_ctor) = global
                            .get(scope, ok.into())
                            .and_then(|v| v8::Local::<v8::Function>::try_from(v).ok())
                        && let Some(dp_fn) = obj_ctor
                            .get(scope, dk.into())
                            .and_then(|v| v8::Local::<v8::Function>::try_from(v).ok())
                    {
                        let desc = v8::Object::new(scope);
                        if let (Some(gk), Some(sk2), Some(ek2), Some(ck2)) = (
                            v8::String::new(scope, "get"),
                            v8::String::new(scope, "set"),
                            v8::String::new(scope, "enumerable"),
                            v8::String::new(scope, "configurable"),
                        ) {
                            let _ = desc.set(scope, gk.into(), gf.into());
                            let _ = desc.set(scope, sk2.into(), sf.into());
                            let _ = desc.set(scope, ek2.into(), v8::Boolean::new(scope, false).into());
                            let _ = desc.set(scope, ck2.into(), v8::Boolean::new(scope, true).into());
                        }
                        let dp_args: Vec<v8::Local<v8::Value>> = vec![err_proto.into(), sk.into(), desc.into()];
                        let _ = dp_fn.call(scope, v8::undefined(scope).into(), &dp_args);
                    }
                }
            }
            if let Some(iek) = v8::String::new(scope, "isError")
                && err_ctor.get(scope, iek.into()).is_some_and(|v| v.is_function())
                && let Some(tmpl_f) = v8::FunctionTemplate::builder(native_error_is_error)
                    .build(scope)
                    .get_function(scope)
                && let Some(n) = v8::String::new(scope, "isError")
            {
                tmpl_f.set_name(n);
                let _ =
                    err_ctor.define_own_property(scope, iek.into(), tmpl_f.into(), v8::PropertyAttribute::DONT_ENUM);
            }
        }
    }
}

/// 校验失败抛 DOMException（供 dom_bindings 各校验点调，如 [`dom_token_list`] token 校验）。
///
/// 经全局 `DOMException` 构造器 new 实例（prototype = DOMException.prototype →
/// `instance.constructor === DOMException`，WPT `assert_throws_dom` 最后一步要求）并
/// `throw_exception`。与 polyfill part01b.js `throw new DOMException(msg, name)` 行为对齐（A/B 等价）。
/// 此前用 `Object::new` 建裸对象导致 constructor===Object（R5 修正）。
///
/// [`dom_token_list`]: super::dom_token_list
pub(super) fn throw_dom_exception(scope: &mut v8::PinScope, name: &str, message: &str) {
    let context = scope.get_current_context();
    let global = context.global(scope);
    let Some(key) = v8::String::new(scope, "DOMException") else {
        return;
    };
    let Some(ctor_val) = global.get(scope, key.into()) else {
        return;
    };
    let Ok(ctor) = v8::Local::<v8::Function>::try_from(ctor_val) else {
        return;
    };
    let args: Vec<v8::Local<v8::Value>> = match (v8::String::new(scope, message), v8::String::new(scope, name)) {
        (Some(m), Some(n)) => vec![m.into(), n.into()],
        (Some(m), None) => vec![m.into()],
        _ => vec![],
    };
    if let Some(obj) = ctor.new_instance(scope, &args) {
        scope.throw_exception(obj.into());
    }
}
