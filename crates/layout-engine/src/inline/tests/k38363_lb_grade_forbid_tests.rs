// k38363：line-break 档位行首禁断（css-text-3 §5.3）——CJK 子分词臂禁断粘合钉测。
// strict 档小假名起始符/破折号系、normal 档 IN/iteration 系；loose/Auto 无禁断。
use super::super::*;
use zero_style_system::property::types::LineBreakValue;

fn words_for(lb: LineBreakValue, text: &str) -> Vec<String> {
    let mut ctx = InlineFormattingContext::new(800.0);
    ctx.line_break = lb;
    ctx.collapse_split_words(text, false)
}

/// 谓词表成员抽查（strict 53 集＝cj 51＋hyphens 2；normal 11 集＝in 5＋iteration 6）。
#[test]
fn k38363_predicate_table_membership() {
    // strict：小假名起始符（っ）
    assert!(is_lb_start_forbidden_strict('\u{3063}'));
    // strict：长音符号ー
    assert!(is_lb_start_forbidden_strict('\u{30FC}'));
    // strict：半角小假名
    assert!(is_lb_start_forbidden_strict('\u{FF6F}'));
    // strict：WAVE DASH（hyphens 页）
    assert!(is_lb_start_forbidden_strict('\u{301C}'));
    // strict：一般汉字非禁断
    assert!(!is_lb_start_forbidden_strict('\u{5B57}'));
    // normal：HORIZONTAL ELLIPSIS（in）
    assert!(is_lb_start_forbidden_normal('\u{2026}'));
    // normal：叠字符号々（iteration）
    assert!(is_lb_start_forbidden_normal('\u{3005}'));
    // normal：一般汉字非禁断
    assert!(!is_lb_start_forbidden_normal('\u{6587}'));
    // normal 集不含小假名（normal 档小假名可断——P2F 防线）
    assert!(!is_lb_start_forbidden_normal('\u{3063}'));
}

/// strict 档：禁断对粘合——`文っ` 成一词元，机会只在粘合块之后。
#[test]
fn k38363_strict_glues_small_kana() {
    let got = words_for(LineBreakValue::Strict, "\u{6587}\u{3063}\u{5B57}");
    assert_eq!(got, vec!["\u{6587}\u{3063}", "\u{5B57}"]);
}

/// strict 档：长音连续粘合链（ーー 禁断对链式并入同词元）。
#[test]
fn k38363_strict_glues_chouon_chain() {
    let got = words_for(LineBreakValue::Strict, "\u{6587}\u{30FC}\u{30FC}\u{5B57}");
    assert_eq!(got, vec!["\u{6587}\u{30FC}\u{30FC}", "\u{5B57}"]);
}

/// strict 档：破折号类（WAVE DASH）粘合。
#[test]
fn k38363_strict_glues_wave_dash() {
    let got = words_for(LineBreakValue::Strict, "\u{6587}\u{301C}\u{5B57}");
    assert_eq!(got, vec!["\u{6587}\u{301C}", "\u{5B57}"]);
}

/// normal 档：IN/iteration 禁断粘合；小假名**不**禁断（strict 集不泄入 normal）。
#[test]
fn k38363_normal_glues_in_iteration_only() {
    let got = words_for(LineBreakValue::Normal, "\u{6587}\u{3005}\u{5B57}");
    assert_eq!(got, vec!["\u{6587}\u{3005}", "\u{5B57}"]);
    let got = words_for(LineBreakValue::Normal, "\u{6587}\u{2026}\u{5B57}");
    assert_eq!(got, vec!["\u{6587}\u{2026}", "\u{5B57}"]);
    // normal 不禁小假名：逐字分词保持
    let got = words_for(LineBreakValue::Normal, "\u{6587}\u{3063}\u{5B57}");
    assert_eq!(got, vec!["\u{6587}", "\u{3063}", "\u{5B57}"]);
    // normal 不禁破折号类（strict 集）
    let got = words_for(LineBreakValue::Normal, "\u{6587}\u{301C}\u{5B57}");
    assert_eq!(got, vec!["\u{6587}", "\u{301C}", "\u{5B57}"]);
}

/// loose/auto：零禁断（旧行为逐字分词——loose 页放行矩阵防线）。
#[test]
fn k38363_loose_auto_no_forbid() {
    for lb in [LineBreakValue::Loose, LineBreakValue::Auto] {
        let got = words_for(lb.clone(), "\u{6587}\u{3005}\u{5B57}");
        assert_eq!(got, vec!["\u{6587}", "\u{3005}", "\u{5B57}"]);
        let got = words_for(lb, "\u{6587}\u{3063}\u{5B57}");
        assert_eq!(got, vec!["\u{6587}", "\u{3063}", "\u{5B57}"]);
    }
}
