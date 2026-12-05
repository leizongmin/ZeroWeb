// MATHFN 刀端到端钉测：style 属性文本/IDL 写面 → cascade → gCS 读全链
//（WPT numeric-testcommon _test_math 同款通道）——signs-abs-computed 语料
// INVALID 桶的宿主面验收：Rust 门修复后写面受理 + computed 读值正确串化。
#[test]
fn mathfn_idl_write_and_gcs_read_pins() {
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let html = "<html><body><div id=\"t\"></div></body></html>";
    // (CSS 属性名, gCS JS 侧 camelCase 属性名, 测试值, 期望 computed 读值)
    let cases: [(&str, &str, &str, &str); 20] = [
        // scale <number> 槽（number → scale）
        ("scale", "scale", "calc(10 - abs(10 - abs(-30)))", "-10"),
        ("scale", "scale", "sign(1)", "1"),
        // z-index <integer> 槽：font 相对叶短路面 + time 原子擦除形
        ("z-index", "zIndex", "sign(1em)", "1"),
        ("z-index", "zIndex", "sign(1s)", "1"),
        ("z-index", "zIndex", "sign(-3)", "-1"),
        // rotate <angle> 槽：sign 型别擦除 + 默认字体基准（42 - 2*16 = 10 → 1）
        (
            "rotate",
            "rotate",
            "calc(90deg + 30deg * sign(42px - 2em))",
            "120deg",
        ),
        // transition-delay <time> 槽：Time 叶保族负号
        ("transition-delay", "transitionDelay", "abs(-1s)", "1s"),
        // IEEE 负零钳形：sign(-0px) = -0 → 1/-0 = -∞ → clamp = -1
        (
            "z-index",
            "zIndex",
            "clamp(-1, calc( 1 / sign(sign(-0px))), 1)",
            "-1",
        ),
        // ── k302：scale/translate 槽 %-typed math 放行（css-transforms-2 §5
        // %≡number/100；% 维度树 parent_length=100 求值 → /100 归一）。∞ gcs
        // 走 format_num i64 饱和（corpus helper 只断 ≥1e6，饱和形满足）。
        // sign(1em - 16px) = sign(0) = 0 → 除零 ±∞（css-values-4 除零口）。
        ("scale", "scale", "calc(max(infinity * 100%, 1000%))", "9223372036854775807"),
        ("scale", "scale", "calc(infinity * 100%)", "9223372036854775807"),
        ("scale", "scale", "calc(-infinity * 1000%)", "-9223372036854775808"),
        ("scale", "scale", "calc(100% / sign(1em - 16px))", "9223372036854775807"),
        ("scale", "scale", "calc(100% / (-1 * sign(1em - 16px)))", "-9223372036854775808"),
        // translate <length-percentage> 槽：±∞% ≡ ±∞px（数学恒真无需盒真值）落 px。
        ("translate", "translate", "calc(infinity * 100%)", "9223372036854775807px"),
        ("translate", "translate", "calc(-infinity * 1000%)", "-9223372036854775808px"),
        ("translate", "translate", "calc(100% / sign(1em - 16px))", "9223372036854775807px"),
        ("translate", "translate", "calc(100% / (-1 * sign(1em - 16px)))", "-9223372036854775808px"),
        // 守卫（should-not-set → 拒收回落 initial none）：sign 内 % 否决面保
        // k301 钉；混 px+% 有限维持拒收（parse 期无 reference box 不可绝对化）；
        // NaN fail-closed。
        ("scale", "scale", "calc(sign(50%) * 180)", "none"),
        ("translate", "translate", "calc(10px + 50%)", "none"),
        ("translate", "translate", "calc(NaN * 100%)", "none"),
    ];
    for (prop, js_prop, v, want) in cases {
        let config = zero_script_sandbox::SandboxConfig {
            persistent_context: true,
            ..Default::default()
        };
        let mut sandbox = V8Sandbox::with_config(config).unwrap();
        sandbox.execute(generate_js_dom_shim()).unwrap();
        let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
        let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(html.to_string()));
        let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
        let canvas_registry: Arc<Mutex<crate::js_dom_bridge::CanvasRegistry>> =
            Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
        register_dom_callbacks(
            &mut sandbox,
            &mutations,
            &dom_html,
            &page_url,
            &canvas_registry,
            None,
        );
        // IDL setter 写面（_test_math 通道）→ gCS 读。
        let g = format!(
            "var el = document.querySelector('#t');\
             el.style.{js_prop} = '{v}';\
             globalThis.__r = getComputedStyle(el).{js_prop};"
        );
        sandbox.execute(&g).unwrap();
        assert_eq!(
            sandbox.execute("globalThis.__r").unwrap().value,
            want,
            "gCS({prop}) for {v:?}"
        );
    }
}

/// k302 F1 钉测：opacity 嵌套聚合 specified echo（serialize-number 页 3F 直靶
/// 通道——test_specified_serialization 读 style.opacity 非回 gCS）。_zwCJoinRaw
/// id token 值渲染＋函数调用 spacing 修后，嵌套原子折叠出 calc(NaN)。
#[test]
fn mathfn_k302_opacity_nested_aggregate_specified_echo_pins() {
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let html = "<html><body><div id=\"t\"></div></body></html>";
    // (测试值, 期望 specified echo)——corpus calc-infinity-nan-serialize-number
    // 嵌套三形（扁平 max(NaN*2,0)/clamp(NaN,0,10) 既有通道已通）。
    let cases: [(&str, &str); 3] = [
        ("calc(1 * max(NaN, min(0,10)))", "calc(NaN)"),
        ("calc(1 * max(0, min(10, NaN)))", "calc(NaN)"),
        ("calc(1 * clamp(0, 10, NaN))", "calc(NaN)"),
    ];
    for (v, want) in cases {
        let config = zero_script_sandbox::SandboxConfig {
            persistent_context: true,
            ..Default::default()
        };
        let mut sandbox = V8Sandbox::with_config(config).unwrap();
        sandbox.execute(generate_js_dom_shim()).unwrap();
        let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
        let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(html.to_string()));
        let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
        let canvas_registry: Arc<Mutex<crate::js_dom_bridge::CanvasRegistry>> =
            Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
        register_dom_callbacks(
            &mut sandbox,
            &mutations,
            &dom_html,
            &page_url,
            &canvas_registry,
            None,
        );
        // setProperty 写面 → specified echo（declared 串化通道，与 corpus 页同）。
        let g = format!(
            "var el = document.querySelector('#t');\
             el.style.setProperty('opacity', '{v}');\
             globalThis.__r = el.style.opacity;"
        );
        sandbox.execute(&g).unwrap();
        assert_eq!(
            sandbox.execute("globalThis.__r").unwrap().value,
            want,
            "specified echo for {v:?}"
        );
    }
}
