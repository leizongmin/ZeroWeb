//! calc-size() 符号插值代数（刀 K314，wptfyi-css）。
//!
//! css-sizing-4 §interpolate-calc-size / §simplifying-calc-size（calc-size
//! 与 interpolate-size 自 css-values-5 移入本规范，Issue 14502）：
//! <https://drafts.csswg.org/css-sizing-4/#interpolate-calc-size>
//!
//! 靶页 `calc-size/animation/calc-size-interpolation-expansion.html`（11F，
//! computedStyleMap 串通道——width/height 唯一符号串断言页；used px 通道由
//! `fold_sizing_pair_px` 端点对折叠承载，与本臂互不触达）。
//!
//! 规则（规范算法 + 11 案 expected 逐案对质钉面）：
//! - plain 端点升级：`<size-keyword>` → `calc-size(kw, size)`；`<calc-sum>`
//!   → `calc-size(any, v)`（`none` 不升级——k184 同口径离散域）；
//! - basis 准备（递归）：length calc-sum → `any`＋代入；% calc-sum →
//!   `100%`＋de-percentify（% → `(size * N)`，N = p/100）＋代入；嵌套
//!   calc-size basis → 内层先行准备，内层 calculation 无 `size` 关键字时才
//!   代入外层，否则**延迟**（结果 basis 保留嵌套形
//!   `calc-size(内层准备形, 内层 calc)`、外层 calc 不代入——页 case2 页锚
//!   `calc-size(calc-size(min-content, 20px + size), 0px + (1.5 * size))`；
//!   同 basis 配对时不受此限，无条件展开——case3/7/8 页锚）；
//! - basis 配对：全等（关键字/`100%`/`any`）→ 连续，结果 basis = 该 basis；
//!   任一 `any` → 连续，结果 basis = 非 any 方准备形；否则不可插值 →
//!   `None`（调用方回落 css-values-4 §8.5.6 离散翻转，零漂移）；
//! - calculation 插值 = `(1-t)·A + t·B`：积常数折叠（`0.25 * (2 * size)` →
//!   `(0.5 * size)`、k=1 落裸项、`k * (sum)` 不分配——case7/8 页锚）；sum
//!   常数项（无 `size`/% 的数值项）合并置前（`0px` 不省略——case1/2 页锚），
//!   非常数项保构造序（代入序即书写序）。
//!
//! 本臂为纯值形通道（无样式上下文）：numeric-only 默认域即合法（规范明文
//! 「`<size-keyword>` 可与兼容 `calc-size()` 组合」），不前置 interpolate-size。

/// 刀 K314 二进制指纹（`#[used]` 防 release DCE 剥离；链电池 bin 指纹门
/// 以 `ZW-K314` 字节组核对 face 代际）。
#[used]
pub static ZW_K314_FACE_MARKER: &[u8] = b"ZW-K314-CALCSIZE-INTERP-FACE";

/// 插值计算树节点（规范化 AST）。
#[derive(Debug, Clone, PartialEq)]
enum Node {
    /// 裸数字。
    Num(f64),
    /// px 长度常数（绝对单位已归一）。
    Px(f64),
    /// 百分比（插值和内为非常数项；% 基经 de-percentify 消费）。
    Pct(f64),
    /// calc-size calculation 的 `size` 关键字。
    Size,
    /// 其它单位/标识符叶（em/vh…）保形。
    Atom(String),
    /// 扁平和（子 Sum 在 simplify 时拍平）。
    Sum(Vec<Node>),
    /// `k * expr`（常数因子前置；不分配 over Sum）。
    Prod(f64, Box<Node>),
    /// min()/max() 原样传递（参数逐个求和串化）。
    Func(String, Vec<Node>),
}

/// calc-size 值层：basis + calculation。
#[derive(Debug, Clone)]
struct CsVal {
    basis: Basis,
    calc: Node,
}

/// calc-size basis 原始形（准备前）。
#[derive(Debug, Clone)]
enum Basis {
    /// sizing 关键字（auto/min-content/max-content/fit-content/stretch/content）。
    Kw(String),
    /// `any`。
    Any,
    /// calc-sum（含 % 与否运行时判）。
    Sum(Node),
    /// 嵌套 calc-size(b2, c2)。
    Nested(Box<CsVal>),
}

/// 结果 basis 展示形（嵌套延迟形保结构）。
#[derive(Debug, Clone)]
enum Disp {
    /// 文本（关键字 / `any` / `100%`）。
    Txt(String),
    /// 嵌套 `calc-size(basis, calc)`（延迟形）。
    Cs(Box<Disp>, Node),
}

impl Disp {
    fn text(&self) -> String {
        match self {
            Disp::Txt(s) => s.clone(),
            Disp::Cs(b, c) => format!("calc-size({}, {})", b.text(), serialize(c)),
        }
    }
}

/// 有效 basis（配对判据）：关键字 / any / 100%（% 基）。
#[derive(Debug, Clone, PartialEq, Eq)]
enum Eff {
    Kw(String),
    Any,
    Pct,
}

/// 值形（升级前）。
#[derive(Debug, Clone)]
enum Val {
    /// 裸 sizing 关键字。
    PlainKw(String),
    /// 裸 calc-sum。
    PlainCalc(Node),
    /// calc-size() 形。
    Cs(CsVal),
}

impl Val {
    fn is_cs(&self) -> bool {
        matches!(self, Val::Cs(_))
    }
    /// plain 升级（css-sizing-4 §interpolate-calc-size 非 calc-size 侧处理）。
    fn upgrade(self) -> CsVal {
        match self {
            Val::PlainKw(k) => CsVal {
                basis: Basis::Kw(k),
                calc: Node::Size,
            },
            Val::PlainCalc(n) => CsVal {
                basis: Basis::Any,
                calc: n,
            },
            Val::Cs(v) => v,
        }
    }
}

/// calc-size() 对符号插值入口。至少一端为 calc-size 形才接管；不可插值对
/// 返 `None` 由调用方回落离散翻转。
pub fn interpolate_pair(from: &str, to: &str, t: f64) -> Option<String> {
    let a = parse_val(from)?;
    let b = parse_val(to)?;
    if !a.is_cs() && !b.is_cs() {
        return None;
    }
    let a = a.upgrade();
    let b = b.upgrade();
    let ea = eff(&a);
    let eb = eff(&b);
    if ea == eb {
        // 全等 basis：双端无条件展开（同基绑定统一，含 `size` 内层亦可代入）
        let basis = match &ea {
            Eff::Kw(k) => k.clone(),
            Eff::Any => "any".to_string(),
            Eff::Pct => "100%".to_string(),
        };
        let ca = expand(&a);
        let cb = expand(&b);
        return Some(format!("calc-size({}, {})", basis, serialize(&lerp(&ca, &cb, t))));
    }
    // 任一 any：结果 basis = 非 any 方准备形（页 case1/2/5/6/9 钉面）；any
    // 侧只贡献各自代入后的 calculation
    if eb == Eff::Any {
        let (disp, ca) = prepare_other(&a);
        let cb = expand(&b);
        return Some(format!("calc-size({}, {})", disp.text(), serialize(&lerp(&ca, &cb, t))));
    }
    if ea == Eff::Any {
        let (disp, cb) = prepare_other(&b);
        let ca = expand(&a);
        return Some(format!("calc-size({}, {})", disp.text(), serialize(&lerp(&ca, &cb, t))));
    }
    // 异基（且均非 any）：不可插值 → 离散
    None
}

/// 有效 basis 判定（递归穿透嵌套）。
fn eff(v: &CsVal) -> Eff {
    match &v.basis {
        Basis::Kw(k) => Eff::Kw(k.clone()),
        Basis::Any => Eff::Any,
        Basis::Sum(n) => {
            if contains_pct(n) {
                Eff::Pct
            } else {
                Eff::Any
            }
        }
        Basis::Nested(inner) => eff(inner),
    }
}

/// 全展开（同基配对 / any 侧）：basis 链无条件代入，返回 calculation
///（basis 展示由调用方经 `eff`/`prepare_other` 另取）。
fn expand(v: &CsVal) -> Node {
    match &v.basis {
        Basis::Kw(_) | Basis::Any => simplify(v.calc.clone()),
        Basis::Sum(n) => {
            let ins = if contains_pct(n) { de_pct(n) } else { n.clone() };
            subst(v.calc.clone(), &ins)
        }
        Basis::Nested(inner) => {
            let ic = expand(inner);
            subst(v.calc.clone(), &ic)
        }
    }
}

/// any 配对下非 any 侧准备：内层 calc 含 `size` 且与 any 侧配对时代入语义
/// 不定（`size` 绑定歧义）→ 延迟：basis 保留嵌套准备形、外层 calc 不代入
///（页 case2 钉面）。
fn prepare_other(v: &CsVal) -> (Disp, Node) {
    match &v.basis {
        Basis::Kw(k) => (Disp::Txt(k.clone()), simplify(v.calc.clone())),
        Basis::Any => (Disp::Txt("any".to_string()), simplify(v.calc.clone())),
        Basis::Sum(n) => {
            let ins = if contains_pct(n) { de_pct(n) } else { n.clone() };
            let disp = if contains_pct(n) { "100%" } else { "any" };
            (Disp::Txt(disp.to_string()), subst(v.calc.clone(), &ins))
        }
        Basis::Nested(inner) => {
            let (idisp, icalc) = prepare_other(inner);
            if !has_size(&icalc) {
                (idisp, subst(v.calc.clone(), &icalc))
            } else {
                // 延迟：basis = calc-size(内层准备形, 内层 calc)；外层 calc 原样
                (Disp::Cs(Box::new(idisp), simplify(icalc)), simplify(v.calc.clone()))
            }
        }
    }
}

/// de-percentify（css-sizing-4 §simplifying-calc-size）：% → `(size * N)`。
fn de_pct(n: &Node) -> Node {
    match n {
        Node::Pct(p) => Node::Prod(p / 100.0, Box::new(Node::Size)),
        Node::Sum(t) => Node::Sum(t.iter().map(de_pct).collect()),
        Node::Prod(k, x) => Node::Prod(*k, Box::new(de_pct(x))),
        Node::Func(name, args) => Node::Func(name.clone(), args.iter().map(de_pct).collect()),
        other => other.clone(),
    }
}

/// `size` 关键字替换（css-sizing-4 §substitute-into-a-calc-size-calculation）：
/// calculation 中每个 `size` 换为插入值（括号组语义交 AST 层级承载）。
fn subst(n: Node, ins: &Node) -> Node {
    match n {
        Node::Size => ins.clone(),
        Node::Sum(t) => simplify(Node::Sum(t.into_iter().map(|x| subst(x, ins)).collect())),
        Node::Prod(k, x) => Node::Prod(k, Box::new(simplify(subst(*x, ins)))),
        Node::Func(name, args) => Node::Func(name, args.into_iter().map(|x| subst(x, ins)).collect()),
        other => other,
    }
}

/// 含 `size` 关键字探测。
fn has_size(n: &Node) -> bool {
    match n {
        Node::Size => true,
        Node::Sum(t) | Node::Func(_, t) => t.iter().any(has_size),
        Node::Prod(_, x) => has_size(x),
        _ => false,
    }
}

/// 含 % 探测（有效 basis Pct 判据）。
fn contains_pct(n: &Node) -> bool {
    match n {
        Node::Pct(_) => true,
        Node::Sum(t) | Node::Func(_, t) => t.iter().any(contains_pct),
        Node::Prod(_, x) => contains_pct(x),
        _ => false,
    }
}

/// calculation 插值：`(1-t)·A + t·B`（积不分配；和拍平双端展开项）。
fn lerp(a: &Node, b: &Node, t: f64) -> Node {
    simplify(Node::Sum(vec![
        simplify(Node::Prod(1.0 - t, Box::new(a.clone()))),
        simplify(Node::Prod(t, Box::new(b.clone()))),
    ]))
}

/// 规范化：积常数折叠（Num/Px 因子并入 k、k=1 落裸项、k=0 落 0px、积内积
/// 合并）；和拍平子 Sum。`k * (sum)` 不分配（页 case7/8 canonical 形）。
fn simplify(n: Node) -> Node {
    match n {
        Node::Sum(t) => {
            let mut flat = Vec::new();
            for term in t {
                match simplify(term) {
                    Node::Sum(sub) => flat.extend(sub),
                    other => flat.push(other),
                }
            }
            Node::Sum(flat)
        }
        Node::Prod(k, x) => {
            let x = simplify(*x);
            match x {
                Node::Num(v) => Node::Num(k * v),
                Node::Px(v) => Node::Px(k * v),
                Node::Prod(k2, inner) => simplify(Node::Prod(k * k2, inner)),
                // 纯常数和整体折叠（页 case9 钉面：0.75 * (20px + 20px) →
                // 30px）；含 size/% 项的和不分配（页 case7/8 canonical 形）
                Node::Sum(t) if t.iter().all(is_const) => {
                    let total = t.iter().fold(0.0, |acc, n| match n {
                        Node::Num(v) | Node::Px(v) => acc + v,
                        _ => acc,
                    });
                    Node::Px(k * total)
                }
                _ if k == 0.0 => Node::Px(0.0),
                _ if k == 1.0 => x,
                _ => Node::Prod(k, Box::new(x)),
            }
        }
        Node::Func(name, args) => Node::Func(name, args.into_iter().map(simplify).collect()),
        other => other,
    }
}

/// 数值文本（1e-9 级浮点噪声降噪；Rust `{}` 最短形——整数无小数尾、
/// `0.125`/`0.1`/`-30` 页锚形）。
fn fmt_num(n: f64) -> String {
    let r = (n * 1e9).round() / 1e9;
    let r = if r == 0.0 { 0.0 } else { r };
    format!("{}", r)
}

/// 纯常数项探测（Num/Px——折叠判据）。
fn is_const(n: &Node) -> bool {
    matches!(n, Node::Num(_) | Node::Px(_))
}

/// 和串化：常数项（Num/Px）合并置前（在场即发射，`0px` 不省略——页 case1/2
/// 钉面）；非常数项保构造序；积项带括号 `(k * expr)`；单项裸形。
fn serialize(n: &Node) -> String {
    match n {
        Node::Sum(terms) => {
            let mut rest: Vec<String> = Vec::new();
            let mut px_sum = 0.0;
            let mut num_sum = 0.0;
            let mut has_px = false;
            let mut has_num = false;
            for term in terms {
                match term {
                    Node::Px(v) => {
                        px_sum += v;
                        has_px = true;
                    }
                    Node::Num(v) => {
                        num_sum += v;
                        has_num = true;
                    }
                    other => rest.push(term_text(other)),
                }
            }
            let mut parts: Vec<String> = Vec::new();
            // px 与裸数字不同族不合并（calc-sum 类型检查域外——同族折叠，
            // 异族保序并列；calc-size calculation 文法 length 域不出裸数字，
            // 防御并列即可）
            if has_px {
                parts.push(format!("{}px", fmt_num(px_sum)));
            }
            if has_num {
                parts.push(fmt_num(num_sum));
            }
            parts.extend(rest);
            parts.join(" + ")
        }
        other => term_text(other),
    }
}

/// 项文本。
fn term_text(n: &Node) -> String {
    match n {
        Node::Num(v) => fmt_num(*v),
        Node::Px(v) => format!("{}px", fmt_num(*v)),
        Node::Pct(v) => format!("{}%", fmt_num(*v)),
        Node::Size => "size".to_string(),
        Node::Atom(s) => s.clone(),
        Node::Prod(k, x) => format!("({} * {})", fmt_num(*k), operand_text(x)),
        Node::Func(name, args) => {
            let inner: Vec<String> = args.iter().map(serialize).collect();
            format!("{}({})", name.to_ascii_lowercase(), inner.join(", "))
        }
        Node::Sum(_) => serialize(n),
    }
}

/// 积操作数文本（Sum 加组括号；min/max 自带括号不再包）。
fn operand_text(n: &Node) -> String {
    match n {
        Node::Sum(_) => format!("({})", serialize(n)),
        Node::Func(_, _) => term_text(n),
        other => term_text(other),
    }
}

// ── 解析 ─────────────────────────────────────────────────────────────

/// token。
#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(String),
    Ident(String),
    LParen,
    RParen,
    Plus,
    Minus,
    Star,
    Slash,
    Comma,
}

/// 词法：数字（含小数/指数/符号）/标识符/括号/运算符；空白跳过。
fn tokenize(s: &str) -> Option<Vec<Tok>> {
    let b = s.as_bytes();
    let mut toks = Vec::new();
    let mut i = 0usize;
    while i < b.len() {
        let c = b[i];
        match c {
            b' ' | b'\t' | b'\n' | b'\r' => i += 1,
            b'(' => {
                toks.push(Tok::LParen);
                i += 1;
            }
            b')' => {
                toks.push(Tok::RParen);
                i += 1;
            }
            b'+' => {
                toks.push(Tok::Plus);
                i += 1;
            }
            b'-' => {
                toks.push(Tok::Minus);
                i += 1;
            }
            b'*' => {
                toks.push(Tok::Star);
                i += 1;
            }
            b'/' => {
                toks.push(Tok::Slash);
                i += 1;
            }
            b',' => {
                toks.push(Tok::Comma);
                i += 1;
            }
            b'0'..=b'9' | b'.' => {
                let start = i;
                if c == b'.' {
                    i += 1;
                }
                let mut saw_digit = false;
                let mut saw_dot = c == b'.';
                while i < b.len() {
                    let d = b[i];
                    if d.is_ascii_digit() {
                        saw_digit = true;
                        i += 1;
                    } else if d == b'.' && !saw_dot {
                        saw_dot = true;
                        i += 1;
                    } else if (d == b'e' || d == b'E') && saw_digit {
                        if i + 1 < b.len() && (b[i + 1].is_ascii_digit() || b[i + 1] == b'+' || b[i + 1] == b'-') {
                            i += 2;
                        } else {
                            break;
                        }
                    } else {
                        break;
                    }
                }
                if !saw_digit {
                    return None;
                }
                // 单位段（字母/% 连读）
                while i < b.len() && (b[i].is_ascii_alphabetic() || b[i] == b'%') {
                    i += 1;
                }
                toks.push(Tok::Num(s[start..i].to_string()));
            }
            _ if c.is_ascii_alphabetic() || c == b'_' => {
                let start = i;
                while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_' || b[i] == b'-') {
                    i += 1;
                }
                toks.push(Tok::Ident(s[start..i].to_string()));
            }
            _ => return None,
        }
    }
    Some(toks)
}

/// 递归下降解析器。
struct Parser {
    toks: Vec<Tok>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }
    fn next(&mut self) -> Option<Tok> {
        let t = self.toks.get(self.pos).cloned();
        if t.is_some() {
            self.pos += 1;
        }
        t
    }
    fn eat(&mut self, t: &Tok) -> bool {
        if self.peek() == Some(t) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    /// sum := term (('+'|'-') term)*
    fn parse_sum(&mut self) -> Option<Node> {
        let mut terms = vec![self.parse_term()?];
        loop {
            match self.peek() {
                Some(Tok::Plus) => {
                    self.pos += 1;
                    terms.push(self.parse_term()?);
                }
                Some(Tok::Minus) => {
                    self.pos += 1;
                    let rhs = self.parse_term()?;
                    terms.push(negate(rhs));
                }
                _ => break,
            }
        }
        Some(if terms.len() == 1 {
            terms.pop().unwrap()
        } else {
            Node::Sum(terms)
        })
    }

    /// term := unary (('*'|'/') unary)*（多因子/除零拒——canonical 域同口径）
    fn parse_term(&mut self) -> Option<Node> {
        let mut factor = 1.0f64;
        let mut node: Option<Node> = None;
        let first = self.parse_unary()?;
        match first {
            Node::Num(n) => factor *= n,
            Node::Px(v) => {
                node = Some(Node::Px(v));
            }
            other => node = Some(other),
        }
        loop {
            match self.peek() {
                Some(Tok::Star) => {
                    self.pos += 1;
                    match self.parse_unary()? {
                        Node::Num(n) => factor *= n,
                        Node::Px(v) => {
                            node = Some(match node {
                                None => Node::Px(v),
                                Some(_) => return None,
                            });
                        }
                        other => {
                            if node.is_some() {
                                return None;
                            }
                            node = Some(other);
                        }
                    }
                }
                Some(Tok::Slash) => {
                    self.pos += 1;
                    match self.parse_unary()? {
                        Node::Num(n) if n != 0.0 => factor /= n,
                        _ => return None,
                    }
                }
                _ => break,
            }
        }
        match node {
            None => Some(Node::Num(factor)),
            Some(n) => {
                if factor == 1.0 {
                    Some(n)
                } else {
                    Some(Node::Prod(factor, Box::new(n)))
                }
            }
        }
    }

    /// unary := '-' unary | primary
    fn parse_unary(&mut self) -> Option<Node> {
        if self.eat(&Tok::Minus) {
            return Some(negate(self.parse_unary()?));
        }
        self.parse_primary()
    }

    /// primary := NUMBER | IDENT | func | '(' sum ')'
    fn parse_primary(&mut self) -> Option<Node> {
        match self.next()? {
            Tok::Num(lit) => Some(number_leaf(&lit)?),
            Tok::LParen => {
                let inner = self.parse_sum()?;
                if !self.eat(&Tok::RParen) {
                    return None;
                }
                Some(inner)
            }
            Tok::Ident(name) => {
                if self.peek() == Some(&Tok::LParen) {
                    self.pos += 1;
                    let lower = name.to_ascii_lowercase();
                    let mut args = vec![self.parse_sum()?];
                    while self.eat(&Tok::Comma) {
                        args.push(self.parse_sum()?);
                    }
                    self.eat(&Tok::RParen).then_some(())?;
                    match lower.as_str() {
                        // calc() 包装透明展开
                        "calc" => Some(args.pop().unwrap()),
                        // min/max 原样传递；其余函数域外拒
                        "min" | "max" => Some(Node::Func(lower, args)),
                        _ => None,
                    }
                } else if name.eq_ignore_ascii_case("size") {
                    Some(Node::Size)
                } else {
                    // 非size 裸标识符：calc-sum 文法域外拒（防御 unknown kw）
                    None
                }
            }
            _ => None,
        }
    }
}

/// 一元取负：常数落负值叶，非常数落 `(-1 * expr)`。
fn negate(n: Node) -> Node {
    match n {
        Node::Num(v) => Node::Num(-v),
        Node::Px(v) => Node::Px(-v),
        Node::Pct(v) => Node::Pct(-v),
        other => Node::Prod(-1.0, Box::new(other)),
    }
}

/// 数字字面叶：px/绝对单位归 px（css-values-4 §8.4 96DPI 表，与
/// serialize_calc_size 同系数）；% 落 Pct；裸数字落 Num；其余单位 Atom。
fn number_leaf(lit: &str) -> Option<Node> {
    let (num_part, unit) = split_number_unit(lit)?;
    let n: f64 = num_part.parse().ok()?;
    Some(match unit {
        "" => Node::Num(n),
        "px" => Node::Px(n),
        "%" => Node::Pct(n),
        "in" => Node::Px(n * 96.0),
        "pt" => Node::Px(n * 96.0 / 72.0),
        "pc" => Node::Px(n * 96.0 / 6.0),
        "cm" => Node::Px(n * 96.0 / 2.54),
        "mm" => Node::Px(n * 96.0 / 25.4),
        "q" => Node::Px(n * 96.0 / 101.6),
        // 相对单位叶保形（em/rem/vh…解析域外——计算值端点已归化 px/%）
        _ => Node::Atom(lit.to_string()),
    })
}

/// 数字 + 单位切分（serialize_calc_size 同形：数字段自头起，其余为单位段）。
fn split_number_unit(t: &str) -> Option<(&str, &str)> {
    let b = t.as_bytes();
    let mut i = 0usize;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    let mut saw_digit = false;
    let mut saw_dot = false;
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_digit() {
            saw_digit = true;
            i += 1;
        } else if c == b'.' && !saw_dot {
            saw_dot = true;
            i += 1;
        } else if (c == b'e' || c == b'E') && saw_digit {
            if i + 1 < b.len() && (b[i + 1].is_ascii_digit() || b[i + 1] == b'+' || b[i + 1] == b'-') {
                i += 2;
            } else {
                break;
            }
        } else {
            break;
        }
    }
    if !saw_digit || i == 0 || i > b.len() {
        return None;
    }
    Some((&t[..i], &t[i..]))
}

/// sizing 关键字域（css-sizing-4 §calc-size-basis；`none` 域外——k184 同口径）。
fn sizing_keyword(s: &str) -> Option<String> {
    let lower = s.trim().to_ascii_lowercase();
    match lower.as_str() {
        "auto" | "min-content" | "max-content" | "fit-content" | "stretch" | "content" => Some(lower),
        _ => None,
    }
}

/// 整值单一顶层 `calc-size(...)` 跨度（serialize_calc_size 同判据：大小写
/// 不敏感前缀 + 括号配平 + 闭括号后无残余）。
fn calc_size_span(v: &str) -> Option<&str> {
    const PREFIX: &str = "calc-size(";
    let lower = v.trim().to_ascii_lowercase();
    let v = v.trim();
    if !lower.starts_with(PREFIX) {
        return None;
    }
    let bytes = lower.as_bytes();
    let mut depth = 1usize;
    let mut end = None;
    for j in PREFIX.len()..bytes.len() {
        match bytes[j] {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    if !v[j + 1..].trim().is_empty() {
                        return None;
                    }
                    end = Some(j);
                    break;
                }
            }
            _ => {}
        }
    }
    Some(&v[PREFIX.len()..end?])
}

/// 括号配平下唯一顶层逗号切分。
fn split_top_comma(inner: &str) -> Option<(&str, &str)> {
    let bytes = inner.as_bytes();
    let mut depth = 0i32;
    let mut idx: Option<usize> = None;
    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth < 0 {
                    return None;
                }
            }
            b',' if depth == 0 => {
                if idx.is_some() {
                    return None;
                }
                idx = Some(i);
            }
            _ => {}
        }
    }
    let i = idx?;
    Some((&inner[..i], &inner[i + 1..]))
}

/// 全串 calc-sum 解析（残 token 拒）。
fn parse_calc_sum_str(s: &str) -> Option<Node> {
    let mut p = Parser {
        toks: tokenize(s)?,
        pos: 0,
    };
    let n = p.parse_sum()?;
    if p.pos != p.toks.len() {
        return None;
    }
    Some(simplify(n))
}

/// 值形解析：calc-size / calc() / 裸关键字 / 裸 calc-sum。
fn parse_val(v: &str) -> Option<Val> {
    let t = v.trim();
    if t.is_empty() {
        return None;
    }
    if let Some(inner) = calc_size_span(t) {
        let (b, c) = split_top_comma(inner)?;
        let basis = match b.trim().to_ascii_lowercase().as_str() {
            "any" => Basis::Any,
            _ => {
                let bt = b.trim();
                if let Some(kw) = sizing_keyword(bt) {
                    Basis::Kw(kw)
                } else if calc_size_span(bt).is_some() {
                    match parse_val(bt)? {
                        Val::Cs(inner_cs) => Basis::Nested(Box::new(inner_cs)),
                        _ => return None,
                    }
                } else {
                    let n = parse_calc_sum_str(bt)?;
                    if has_size(&n) {
                        // basis 域不含 `size` 关键字（文法）——防御拒
                        return None;
                    }
                    Basis::Sum(n)
                }
            }
        };
        let calc = parse_calc_sum_str(c)?;
        return Some(Val::Cs(CsVal { basis, calc }));
    }
    if let Some(kw) = sizing_keyword(t) {
        return Some(Val::PlainKw(kw));
    }
    // calc() 包装 / 裸 calc-sum → PlainCalc
    let lower = t.to_ascii_lowercase();
    let inner = if lower.starts_with("calc(") {
        let bytes = lower.as_bytes();
        let mut depth = 0usize;
        let mut end = None;
        for (j, &b) in bytes.iter().enumerate().skip(4) {
            match b {
                b'(' => depth += 1,
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        if !t[j + 1..].trim().is_empty() {
                            return None;
                        }
                        end = Some(j);
                        break;
                    }
                }
                _ => {}
            }
        }
        &t[5..end?]
    } else {
        t
    };
    Some(Val::PlainCalc(parse_calc_sum_str(inner)?))
}

#[cfg(test)]
mod tests {
    use super::interpolate_pair as interp;

    #[test]
    fn k314_expansion_page_eleven_cases() {
        // 靶页 calc-size-interpolation-expansion.html 11 案 expected 逐字钉面
        //（t=0.75；solo gen17 expected/got 证据 .acceptance/wptfyi-css/k314/）
        assert_eq!(
            interp("auto", "calc-size(any, 0px)", 0.75).as_deref(),
            Some("calc-size(auto, 0px + (0.25 * size))")
        );
        assert_eq!(
            interp("0px", "calc-size(calc-size(min-content, size + 20px), 2 * size)", 0.75).as_deref(),
            Some("calc-size(calc-size(min-content, 20px + size), 0px + (1.5 * size))")
        );
        assert_eq!(
            interp(
                "calc-size(min-content, size * 4)",
                "calc-size(calc-size(min-content, size + 20px), 2 * size)",
                0.75
            )
            .as_deref(),
            Some("calc-size(min-content, size + (1.5 * (20px + size)))")
        );
        for (from, to) in [
            (
                "calc-size(fit-content, 20px)",
                "calc-size(calc-size(fit-content, 40px), size)",
            ),
            ("calc-size(any, 20px)", "calc-size(calc-size(fit-content, 40px), size)"),
            (
                "calc-size(calc-size(any, 30px), 20px)",
                "calc-size(calc-size(fit-content, 40px), size)",
            ),
        ] {
            assert_eq!(
                interp(from, to, 0.75).as_deref(),
                Some("calc-size(fit-content, 35px)"),
                "from={from}"
            );
        }
        assert_eq!(
            interp(
                "calc-size(fit-content, 20px)",
                "calc-size(calc-size(fit-content, 3 * size + 10px), min(size + 20px, 2 * size - 30px) + ((2 * size) + 80px))",
                0.75
            )
            .as_deref(),
            Some(
                "calc-size(fit-content, 5px + (0.75 * (80px + min(30px + (3 * size), -30px + (2 * (10px + (3 * size)))) + (2 * (10px + (3 * size))))))"
            )
        );
        assert_eq!(
            interp(
                "calc-size(50%, size)",
                "calc-size(calc-size(45%, (2 * size)), size + 20px)",
                0.75
            )
            .as_deref(),
            Some("calc-size(100%, (0.125 * size) + (0.75 * (20px + (0.9 * size))))")
        );
        assert_eq!(
            interp(
                "calc-size(40%, size)",
                "calc-size(calc-size(10px, (2 * size)), size + 20px)",
                0.75
            )
            .as_deref(),
            Some("calc-size(100%, 30px + (0.1 * size))")
        );
        assert_eq!(
            interp(
                "calc-size(80px, size)",
                "calc-size(calc-size(10px, (2 * size)), size + 20px)",
                0.75
            )
            .as_deref(),
            Some("calc-size(any, 50px)")
        );
        assert_eq!(
            interp(
                "calc-size(80px, size)",
                "calc-size(calc-size(any, 20px), size + 20px)",
                0.75
            )
            .as_deref(),
            Some("calc-size(any, 50px)")
        );
    }

    #[test]
    fn k314_declines_discrete_and_non_cs_pairs() {
        // 异基（均非 any）→ None（调用方离散翻转）
        assert_eq!(
            interp("calc-size(auto, size)", "calc-size(min-content, size)", 0.75),
            None
        );
        // 双端 plain → None（既有通道域）
        assert_eq!(interp("auto", "50px", 0.75), None);
        assert_eq!(interp("auto", "min-content", 0.75), None);
        // 端点解析失败 → None 零漂移
        assert_eq!(interp("calc-size(auto, round(up, size, 20px))", "10px", 0.5), None);
        assert_eq!(interp("none", "calc-size(any, 0px)", 0.75), None);
    }

    #[test]
    fn k314_plain_upgrade_and_endpoint_weights() {
        // t 端点：t=1 落 0px + to（进度≥1 由 tick 直出 to，本形仅直调可达）
        assert_eq!(
            interp("calc-size(auto, size * 2)", "50%", 1.0).as_deref(),
            Some("calc-size(auto, 0px + 50%)")
        );
        // 外推形（at: 1.5 / -0.3 域）：积因子负值保号
        assert_eq!(
            interp("calc-size(any, 20px)", "calc-size(any, 40px)", 1.5).as_deref(),
            Some("calc-size(any, 50px)")
        );
        assert_eq!(
            interp("calc-size(any, 20px)", "calc-size(any, 40px)", -0.3).as_deref(),
            Some("calc-size(any, 14px)")
        );
    }
}
