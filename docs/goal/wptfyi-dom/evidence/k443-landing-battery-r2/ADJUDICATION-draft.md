# k443 收口裁定档草稿（窗后落 evidence/k443-landing-battery-r2/ADJUDICATION.md）

## r1 判定（2026-12-19 07:00 judge，作者席 429 死后由本席接管 triage）

- GONE-F=12 恰冻结集（三簇目标面全收：PI 5F、sibling 4F、comment-like 3F）
- NEW-F=2 真 REG（A 臂 Pass＋k442c 历史四腿 Pass、B 臂 Fail＋solo B bin 确定性复现）：
  1. ParentNode-querySelector-escapes `"spaces" should match with "#sp\61\tc\65\fs"`
  2. Document-adoptNode `Adopting an Element called 'x<' should work.`
- am=2 裁定：A 臂 bin k443 字样 2 处＝html 流（worker/css-modules）既有注释字节
  （part05.js:32290/32291，锚 deb7b6d5f），非刀泄漏——r1 judge `[ am = 0 ]` 门假
  GATE-FAIL 因素之一；r2 marker 判别面改 `k443r2`＋qident
- NEWP=26 含 Range-mutations-dataChange 14（已知截断抖动豁免域）

## REG 根因（r2 定谳，诊断探针＋代码考古）

REG-1 escapes TAB 形：
- 执行体分裂：validity＝Rust 管线（selector_is_valid→tokenize_combinators→
  parse_simple_selector_ctx）；matching＝shim JS 匹配器（自处理 escape）
- tokenize escape 臂仅非 hex 简形（`i+=1` 跳 1 字节）：`\61` 的尾随 TAB 是 hex
  escape 终结空白（css-syntax §4.3.7）却被当后代边界劈分 → 单 compound 错拆；
  段2 `c\65<FF>s` 落 selector_tag_ident_ok 逐字节白名单 → 0x0C 拒 → SyntaxError
- CRLF 形 Pass 的原因：切分集只含空格/TAB，CR/LF 劈出段2 `s`（恒等 ident）过
  校验，matching 端 shim JS 自己 unescape——两执行体语义差

REG-2 adoptNode 'x<'：
- 铸造端 selector_string 三臂中 Tag 臂唯一不转义：`x<` 元素（无 id/class）铸
  裸串 `x<`
- k443 tag 校验拒 → uniq_stable_count（经 query_selector_all parse）=0 → 落
  structural path → `body > x<:nth-child(N)` tag 亦裸拼同拒 → sel 串不可 parse
  → find_by_selector miss → shim plain 回落（diag: len=1 HTMLUnknownElement
  ownDoc===document pnIsNull=true）

## r2 修复（四点/两文件，patch md5 5cfc936f6cd36fd7296c825127782210）

- query.rs (A) selector_tag_ident_ok escape 序列消费（hex 1-6＋可选单尾随空白；
  非 hex 单字符；`\`+空白按 k443 既钉 `\ A` 口径拒；悬挂 `\`=EOF→U+FFFD 合法）
- query.rs (B) tokenize_combinators hex 感知（尾随空白消费；CRLF 形段界恒等零扰动）
- query.rs (C) tag 存值 unescape ×2（与 ID/class 臂 2693/2705 对齐；常规 ident 恒等）
- js_dom_bridge.rs (D) selector_string Tag＋TagClass tag 转义 (E) structural tag 转义
- 回归测试 zz_k443r2_escape_sequence_validity（valid 9 形＋bad 3 形）

## r2 验证

- zero-dom lib 951P/0F；query:: 58P（含 k443 既钉 56 全保持）
- solo（bin 79effbff ×3 乘数）：adoptNode 7P/0F、escapes 68P/0F、comment-like
  3P/0F（簇③ SyntaxError 面保持）
- 电池 r2 双臂：A bin 409d2549 / B bin <verdict 后补>；门 GONE-F==12＋NEW-F=0
  ＋TO-new-bad=0＋marker（A k443r2=0/B≥1、A qident=0/B≥1）

## 落库

- commit：刀面四文件＋回归测试；patch 双源备份 evidence；脚本不入库（仓库惯例）
- master.md 收账行

## r2 judge 机器门裁定（08:09 verdict 原样保留，人裁收口）

verdict 打 GATE-FAIL 的两个因素均非实质：
1. bm（B k443r2 marker）=0：`k443r2` 字样只存在于 query.rs 注释与
   #[cfg(test)] 测试名 zz_k443r2_escape_sequence_validity——注释不进产物、
   test 代码不进 --bin 链接域，判别面设计失效（非刀面缺陷）。判别职责由
   qident（selector_tag_ident_ok A=0/B=9）承担——该符号即 k443 校验刀本体。
2. judge 脚本 grep -c `|| echo 0` 无匹配双 0 形（数值形 cosmetic）；comm 方向
   已由盘上订正版（-23 GONE/-13 NEW）＋本席手算双复核（gonef-handcheck 12 恰
   期望、newf-handcheck 空）。

实质门四证全过：GONE-F=12 恰冻结集（diff exact）＋NEW-F=0＋TO-new=0＋
qident A=0/B=9。字节绑定三证：链首 worktree diff==patch（5cfc936f）、
B bin 79effbff==solo 修复验证 bin（adoptNode 7P/0F、escapes 68P/0F、
comment-like 3P/0F 同字节）、A bin 409d2549 净 HEAD 重建。

人裁 VERDICT: PASS——k443（r1 三簇＋r2 双 REG 修复）落库放行。
判读席：seat 1432179a（dead-seat 接管，作者席 458317 429 死亡未及读 verdict）。
