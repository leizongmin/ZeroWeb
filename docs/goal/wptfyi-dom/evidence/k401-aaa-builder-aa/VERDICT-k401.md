# k401 VERDICT — sanitizer-in-adoption-agency 12F 根因定谳（未动刀，移交 k400 core）

日期：2026-12-16 · seat 2f0b70e1 · 判读 bin：`/tmp/k398-bin-b`（md5 802b3dd3 = 已提交 k398 字节，冻结复用，零构建）

## 范围

`sanitizer-api/sanitizer-in-adoption-agency.html` 12F（k398 B-arm 电池残量）。本刀只做根因定谳与验证语料准备，**不实施修复**——NOTICE 显示 k400 席已认领 parse-time core knife（html5ever-local 选项 + bridge + face routing），并提议 k401（本席）在 core 落地后做 AAA 语料验证。本档即该验证的判据与测量基线。

## 方法（三轮探针，frozen bin solo）

1. `zz-k401-aaa-probe.html`：12 失败案 + 4 通过对照案（#0/#1/#2/#5），每案 dump UNSAFE 树 / setHTML+cfg 树 / 语料 EXP 树（`K401A#n UNSAFE=[...] SET=[...] EXP=[...]`）。→ `k401-solo-probe.log`
2. `zz-k401-reparse-probe.html`：对 4 代表串断言 `setHTMLUnsafe(str)` ≡ `setHTML(str, {sanitizer:{}})`。→ `k401-reparse-probe.log`
3. `zz-k401-mock-probe.html`：直接调 `__zwSanBridge.fragmentAddedUnsafe(str, null)` dump builder 物化树（绕开 filter/serialize/reparse）。→ `k401-mock2.log`

## 测量结论

**A. 失败签名统一**：12 案 assertion detail 全部 `Path: <DIV> / <B>`——期望树已无 DIV/B 链残留，我方树保留。

**B. native 解析无差异**：UNSAFE ≡ SET-empty 对同串恒等（探针 2 全绿证恒等）；形变只发生在 filter unwrap 路径。

**C. 决定性——builder 物化树本身就是「错形」**（探针 3，`added` 顶层序列）：

```
T0  <b><div>Text</b>                → [b(空), div>[b("Text")]]
T1  <b><em><div>Text</b>after       → [b>[em(空)], em>[div>[b("Text"),"after"]]]
T2  <b><div><section>Text</b>after  → [b(空), div>[b(空), section>[b("Text"),"after"]]]
T3  <table><b><div>x</b>y           → [b(空), div>[b("x"),"y"], table]
T4  <b>1<p>foo</b>bar               → [b("1"), p>[b("foo"),"bar"]]
```

builder AA（`fragmentAddedUnsafe`，part05 域）：清空 formatting leftover 排顶层**前**部、hoisted furthest-block 内容排**后**部；post-`</b>` 内容并入同一 run（bare text）。

**D. 管线忠实保留 builder 次序**：`fragmentAddedUnsafe → _zwSanFilterList（就地 splice unwrap）→ serialize → setHtmlUnsafeImpl 重解析`。SET 树 = unwrap 后的 builder 树。**因此任何 part13 post-parse 层的次序/结构调整都无法到达语料形状**——错形在物化时已定型。

**E. 语料 EXP 要求的形状**（post-unwrap 目标，全部 12 案）：

| # | 输入 | EXP（post-unwrap） | 我方 SET | 差异类型 |
|---|------|--------------------|----------|----------|
| 6  | `<b><div>Text</b>` | `[b("Text"), b(空)]` | `[b(空), b("Text")]` | 次序颠倒 |
| 12 | `<b><em><div>Text</b>after` | `[b>em("Text"), em>b("after")]` | `[b>em(空), em>[b("Text"),"after"]]` | 结构：旧链吸收 Text + 逆转重建 + 无 leftover |
| 13 | `<b><em><s><div>Text</b>after</div>more` | `[b>em("Text"), em>b("aftermore")]` | 同上族 | 同上 |
| 14 | `<b><em><u><div>Text</b>after` | `[b>em>u("Text"), em>u>b("after")]` | 同上族 | 同上 |
| 15 | `<b><u><em><div>Text</b>after` | `[b>u("Text"), u>b("after")]` | 同上族 | 同上 |
| 18 | `<b><div><section>Text</b>after` | `[b("Text"), b(空), b("after")]` | `[b(空), b(空), b("Text"),"after"]` | 次序+leftover 位置+after 重建 |
| 20 | `<b><em><div>Text</b>after</div>more` | `[b>em("Text"), em>b("aftermore")]` | 同上族 | 同 #12 |
| 29 | `<table><b><div>x</b>y` | `[b("x"), b("y"), table]` | `[b(空), b("x"), "y", table]` | 次序+leftover 消失+y 重建 |
| 43 | `<b><i><div>Text</b>after` | `[b("Text"), b("after")]` | `[b(空), b("Text"), "after"]` | 同上 |
| 46 | `<b><u><em><div>Text</b>after</div>more` | `[b>u("Text"), u>b("aftermore")]` | 同上族 | 同 #12 |
| 48 | `<table><b><div>x</b><input type="hidden">` | `[b("x"), b(空), input[type=hidden], table]` | `[b(空), b("x"), input, table]` | 次序+leftover 位置 |
| 55 | `<table><b><i><div>x</b>y</div><span>z</span>` | `[b("x"), b("y"), span("z"), table]` | `[b(空), b("x"), "y", span, table]` | 同上 |

**F. 阴性对照**：T4（通过案 #5 `<b>1<p>foo</b>bar`）无 AA 重构 → 就地 unwrap → EXP ✓。方法自证有效。

## 判定

1. **post-parse 修复不可行**（本刀核心结论）：EXP 形（如 #12 无 leftover、旧链吸收内容、#6 次序颠倒）无法从「builder 树 + 就地 unwrap」经任何确定性重排得到——#12 的 builder 树含结构性 leftover（`b>[em(空)]`），EXP 要求其消失且内容落入该链。修复必须在解析期完成。
2. **与 k400 席模型交叉印证**（NOTICE Seat claims 12:0x 条）：k400 定谳 spec 语义 = sanitizer 在 tree construction 期生效，unwrap 目标正常开栈但插入路由到最近 non-pending 祖先，pop 时子就地提升。本测量独立支持「必须 parse-time」的方向，并给出其 core 必须满足的 12 个 EXP 目标。
3. **待验证点（非否决）**：按本人记忆对 spec AA 做的 token 级推演无法复现 #12 的 `[em>b("after")]` 逆转重建嵌套（本 session 多轮记忆推演已证不可靠，见方法注记）；k400 模型是否精确产出全部 12 EXP 形，以 core 落地后用本档探针页实测定谳。

## 交接（给 k400）

- 验证语料已就绪：`zz-k401-aaa-probe.html`（16 子测：12 失败案内嵌 EXP + 4 通过对照）。core 落地后该页应整页转绿；任一子测仍红即 EXP 形未复现。
- 判读基线：frozen bin `/tmp/k398-bin-b`（802b3dd3）；solo 调用 `./target/test-guard --per-proc-mem 4 --total-mem 8 --time-limit 180 -- /tmp/k398-bin-b testharness-sanitizer-api <页子串>`。
- core 面 ripple 域：tc 语料（k400 自己的 tc88-91/tc119）、sanitizer 其余页、dp/tt streaming 腿。A/B 电池三腿必跑，判读按 suite F-set comm。

## 方法注记

本 session 前段曾尝试从记忆推导 spec-AA/Chrome-AA 解释 EXP 形，多轮自相矛盾（语料 .dat 形状与 spec html5lib、Chrome 推导互不符，反向推导多解不可判定），故全部结论以探针实测为准、不以理论推导为准。.dat（html5lib pipe 格式）为唯一契约。
