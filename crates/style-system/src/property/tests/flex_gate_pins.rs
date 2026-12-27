// 刀 k38459：css-flexbox 六槽写面文法门钉测（css-flexbox-1/-2 parsing/balance
// invalid 语料 33F 驱动）——invalid 全形拒收 + valid 语料全形受理（零回归面）。
use crate::property::validate_decl_value;

/// flex-wrap-invalid（balance 13 形＋parsing 2 形）全拒——css-flexbox-2 §5.2
/// `nowrap | [ wrap | wrap-reverse ] || balance`：未知关键字/重复分量/nowrap×
/// balance 互斥/数字垃圾。
#[test]
fn flex_wrap_invalid_rejected() {
    for s in [
        "auto",
        "nowrap wrap",
        "wrap wrap",
        "balance balance",
        "balance nowrap",
        "nowrap balance",
        "wrap balance wrap",
        "balance wrap balance",
        "wrap 2 balance",
        "2 balance wrap",
        "balance 0",
        "balance 1.5",
        "balance -1",
    ] {
        assert!(!validate_decl_value("flex-wrap", s), "{s} 须拒收");
    }
}

/// flex-wrap-valid 语料 8 形全受理（k38414 文法既有面零回归）＋ CSS-wide
/// keyword 通用臂放行。
#[test]
fn flex_wrap_valid_accepted() {
    for s in [
        "nowrap",
        "wrap",
        "wrap-reverse",
        "balance",
        "wrap balance",
        "wrap-reverse balance",
        "balance wrap",
        "balance wrap-reverse",
    ] {
        assert!(validate_decl_value("flex-wrap", s), "{s} 须受理");
    }
    assert!(validate_decl_value("flex-wrap", "inherit"));
    assert!(validate_decl_value("flex-wrap", "var(--w)"));
}

/// flex-direction-invalid 2 形拒（§5.1 单关键字文法）＋ valid 四关键字受理。
#[test]
fn flex_direction_gate_pins() {
    assert!(!validate_decl_value("flex-direction", "auto"));
    assert!(!validate_decl_value("flex-direction", "column row-reverse"));
    for s in ["row", "row-reverse", "column", "column-reverse"] {
        assert!(validate_decl_value("flex-direction", s), "{s} 须受理");
    }
}

/// flex-line-count-invalid 5 形拒（css-flexbox-2 §6.1 `<integer [1,∞]>`，
/// k38414 同源）＋ valid 受理。
#[test]
fn flex_line_count_gate_pins() {
    for s in ["-1", "0", "1.5", "auto", "wrap"] {
        assert!(!validate_decl_value("flex-line-count", s), "{s} 须拒收");
    }
    assert!(validate_decl_value("flex-line-count", "1"));
    assert!(validate_decl_value("flex-line-count", "2"));
}

/// flex-grow/flex-shrink-invalid 8 形拒（css-syntax-3 number 词元门——`1.`
/// Rust f64 宽收形此刀起拒）＋ valid 语料形受理（`23.4e5`/`+.678E9`/`.0`
/// 指数/前导点形）＋ math 形放行（R5333 calc(infinity) 布局通道）。
#[test]
fn flex_grow_shrink_invalid_rejected() {
    for prop in ["flex-grow", "flex-shrink"] {
        for s in ["-+5", "1.", "2e3.4", "6 7", "-1", "-0.5", "auto"] {
            assert!(!validate_decl_value(prop, s), "{prop}: {s} 须拒收");
        }
    }
}

#[test]
fn flex_grow_shrink_valid_accepted() {
    for prop in ["flex-grow", "flex-shrink"] {
        for s in ["1", "0", ".0", "23.4e5", "+.678E9", "inherit", "var(--x)"] {
            assert!(validate_decl_value(prop, s), "{prop}: {s} 须受理");
        }
        // math 整值形放行 store（上方通用 math 门裁决，槽族未知槽放行口径；
        // flex-grow-009 calc(infinity) 布局语料既有通道零扰动）。
        assert!(validate_decl_value(prop, "calc(infinity)"), "{prop} calc 形须受理");
    }
}

/// order-invalid 3 形拒（css-flexbox-1 §5.4 `<integer>`）＋ valid 受理
///（含带符号形）。
#[test]
fn order_gate_pins() {
    assert!(!validate_decl_value("order", "123 45"));
    assert!(!validate_decl_value("order", "123.45"));
    assert!(!validate_decl_value("order", "auto"));
    assert!(validate_decl_value("order", "0"));
    assert!(validate_decl_value("order", "123"));
    assert!(validate_decl_value("order", "-45"));
    assert!(validate_decl_value("order", "+5"));
}
