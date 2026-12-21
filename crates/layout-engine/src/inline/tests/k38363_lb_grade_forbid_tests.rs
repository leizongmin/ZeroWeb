// k38363：line-break 档位行首禁断（css-text-3 §5.3）——CJK 子分词臂禁断粘合钉测。
// strict 档小假名起始符/破折号系、normal 档 IN/iteration 系；loose/Auto 无禁断。
// k38363-B：PO/CPM/PR/破折号 lang 门（非 loose 或非 CJ / CJ 非 loose / 非 CJ）。
use super::super::*;
use zero_style_system::property::types::LineBreakValue;

fn words_for(lb: LineBreakValue, text: &str) -> Vec<String> {
    words_for_lang(lb, false, text)
}

/// k38363-B：带内容语言 CJ 门的构造（lang_cj 直注入，模拟 layout() 填值）。
fn words_for_lang(lb: LineBreakValue, cj: bool, text: &str) -> Vec<String> {
    let mut ctx = InlineFormattingContext::new(800.0);
    ctx.line_break = lb;
    ctx.lang_cj = cj;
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
    // k38363-B：normal 破折号禁断分语言——CJ（ja/zh）放行、非 CJ 禁断
    let got = words_for_lang(LineBreakValue::Normal, true, "\u{6587}\u{301C}\u{5B57}");
    assert_eq!(got, vec!["\u{6587}", "\u{301C}", "\u{5B57}"]);
    let got = words_for_lang(LineBreakValue::Normal, false, "\u{6587}\u{301C}\u{5B57}");
    assert_eq!(got, vec!["\u{6587}\u{301C}", "\u{5B57}"]);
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

/// strict ⊃ normal 集单调性（刀 A 语义）——in/iteration（normal 集）在 strict
/// 档同样禁断；刀 B 重构 Strict 臂曾漏此臂致 44 P2F（in/iteration-strict 页族）。
#[test]
fn k38363_strict_superset_of_normal() {
    // HORIZONTAL ELLIPSIS（normal 集 in 类）strict 档禁断
    let got = words_for_lang(LineBreakValue::Strict, false, "\u{6587}\u{2026}\u{5B57}");
    assert_eq!(got, vec!["\u{6587}\u{2026}", "\u{5B57}"]);
    // 叠字符号々（normal 集 iteration 类）strict 档禁断
    let got = words_for_lang(LineBreakValue::Strict, true, "\u{6587}\u{3005}\u{5B57}");
    assert_eq!(got, vec!["\u{6587}\u{3005}", "\u{5B57}"]);
}

/// k38363-B 谓词表成员抽查（po 10/cpm 10/pr 8/hyphens 2）＋ lang_is_cj 判定。
#[test]
fn k38363b_predicate_tables_and_lang_gate() {
    // PO：° ％ ￠
    assert!(is_lb_po_cpm_char('\u{00B0}'));
    assert!(is_lb_po_cpm_char('\u{FF05}'));
    assert!(is_lb_po_cpm_char('\u{FFE0}'));
    // CPM：・ ！ ？
    assert!(is_lb_po_cpm_char('\u{30FB}'));
    assert!(is_lb_po_cpm_char('\u{FF01}'));
    assert!(is_lb_po_cpm_char('\u{FF1F}'));
    // PR：± € ￦
    assert!(is_lb_pr_char('\u{00B1}'));
    assert!(is_lb_pr_char('\u{20AC}'));
    assert!(is_lb_pr_char('\u{FFE6}'));
    // hyphens：〜
    assert!(is_lb_hyphens_char('\u{301C}'));
    // 交叉防线：文/字/小假名不在新表；％不在 PR 表
    assert!(!is_lb_po_cpm_char('\u{6587}'));
    assert!(!is_lb_po_cpm_char('\u{3063}'));
    assert!(!is_lb_pr_char('\u{FF05}'));

    // lang_is_cj：主子标签 ja/zh（大小写不敏感）；区域子标签同判
    assert!(lang_is_cj(Some("ja")));
    assert!(lang_is_cj(Some("ja-JP")));
    assert!(lang_is_cj(Some("zh")));
    assert!(lang_is_cj(Some("zh-Hant")));
    assert!(lang_is_cj(Some("JA")));
    // 非 CJ：de/en/ko；空串＝未知语言＝非 CJ；None 同
    assert!(!lang_is_cj(Some("de")));
    assert!(!lang_is_cj(Some("en")));
    assert!(!lang_is_cj(Some("ko")));
    assert!(!lang_is_cj(Some("")));
    assert!(!lang_is_cj(None));
}

/// k38363-B PO lang 门（° else 臂字符，前驱 peek 粘合通道）——CJ normal/strict
/// 禁断、CJ loose 放行；非 CJ（de/unknown＝lang 空串）任意档禁断。
#[test]
fn k38363b_po_glue_lang_gate() {
    let text = "\u{6587}\u{00B0}\u{5B57}";
    for lb in [LineBreakValue::Normal, LineBreakValue::Strict] {
        let got = words_for_lang(lb.clone(), true, text);
        assert_eq!(got, vec!["\u{6587}\u{00B0}", "\u{5B57}"], "lb={lb:?}");
    }
    let got = words_for_lang(LineBreakValue::Loose, true, text);
    assert_eq!(got, vec!["\u{6587}", "\u{00B0}", "\u{5B57}"]);
    // unknown-lang po-loose 页形（lang=""＝未知＝非 CJ）：禁断粘合
    let got = words_for_lang(LineBreakValue::Loose, false, text);
    assert_eq!(got, vec!["\u{6587}\u{00B0}", "\u{5B57}"]);
    let got = words_for_lang(LineBreakValue::Normal, false, text);
    assert_eq!(got, vec!["\u{6587}\u{00B0}", "\u{5B57}"]);
}

/// k38363-B CPM per-char 臂字符（！FF01）——ch_glues_prev 前导挂起通道。
#[test]
fn k38363b_cpm_perchar_glue() {
    let text = "\u{6587}\u{FF01}\u{5B57}";
    let got = words_for_lang(LineBreakValue::Normal, true, text);
    assert_eq!(got, vec!["\u{6587}\u{FF01}", "\u{5B57}"]);
    let got = words_for_lang(LineBreakValue::Loose, true, text);
    assert_eq!(got, vec!["\u{6587}", "\u{FF01}", "\u{5B57}"]);
    // 非 CJ loose（unknown cpm 页形）：禁断
    let got = words_for_lang(LineBreakValue::Loose, false, text);
    assert_eq!(got, vec!["\u{6587}\u{FF01}", "\u{5B57}"]);
}

/// k38363-B PR 仅 CJ 非 loose 门——ja/zh normal/strict 禁断、loose 放行；
/// de/unknown 全档放行（de-pr 全档绿＝非 CJ 放行防线）。
#[test]
fn k38363b_pr_cj_only_gate() {
    let text = "\u{6587}\u{FFE5}\u{5B57}";
    for lb in [LineBreakValue::Normal, LineBreakValue::Strict] {
        let got = words_for_lang(lb.clone(), true, text);
        assert_eq!(got, vec!["\u{6587}\u{FFE5}", "\u{5B57}"], "lb={lb:?}");
    }
    let got = words_for_lang(LineBreakValue::Loose, true, text);
    assert_eq!(got, vec!["\u{6587}", "\u{FFE5}", "\u{5B57}"]);
    // 非 CJ normal：放行
    let got = words_for_lang(LineBreakValue::Normal, false, text);
    assert_eq!(got, vec!["\u{6587}", "\u{FFE5}", "\u{5B57}"]);
}

/// k38363-B 破折号非 CJ 任意档门——de/unknown loose/normal 禁断、CJ 放行、
/// strict 全语言保持禁断（刀 A strict 集回归防线）。
#[test]
fn k38363b_hyphens_non_cj_gate() {
    let text = "\u{6587}\u{301C}\u{5B57}";
    for lb in [LineBreakValue::Loose, LineBreakValue::Normal] {
        let got = words_for_lang(lb.clone(), false, text);
        assert_eq!(got, vec!["\u{6587}\u{301C}", "\u{5B57}"], "lb={lb:?}");
    }
    for lb in [LineBreakValue::Loose, LineBreakValue::Normal] {
        let got = words_for_lang(lb.clone(), true, text);
        assert_eq!(got, vec!["\u{6587}", "\u{301C}", "\u{5B57}"], "lb={lb:?}");
    }
    let got = words_for_lang(LineBreakValue::Strict, true, text);
    assert_eq!(got, vec!["\u{6587}\u{301C}", "\u{5B57}"]);
}
