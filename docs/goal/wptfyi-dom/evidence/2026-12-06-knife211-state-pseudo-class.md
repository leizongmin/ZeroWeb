# 刀k211 · `:state()` 族 16F 收编（CustomStateSet 印记通道 + detached 复合三臂）

日期：2026-12-06 · 语料 pin `31597693` · 执行席 solo 收刀

## 刀面

custom-elements `:state()` 族四页 16F（k210 挂账 11F，实测复勘 16F）：
`state-pseudo-class.html` 6F ＋ `state-css-selector.html` 5F ＋ `state-css-selector-shadow-dom.html` 3F ＋ `state-css-selector-nth-of.html` 2F。

## 根因分解

- **数据通道缺失（总根因）**：CustomStateSet（`elementInternals.states`）是 internals 内部状态，宿主静态面无该伪类——JS 运行时态不可见（刀179/184 勘界课同源）。真平台 `:state(x)` 匹配 ⇔ 元素 CustomStateSet 含 ident `x`（HTML §custom-state-pseudo-class）。
- **css-parser 面**：`P::State(v)` 解析臂＋实参文法门（CSS ident：nmstart/`-` 前缀/转义首字符起，nmchar 续；`\hex{1,6}` 可选单空白、`\字面` 转义；空、`= `、` foo bar`、`16px`、悬空 `\` 拒收＝parsing failures 六案）＋CSSOM 序列化 `serialize_css_ident` 转义还原（serialization 断言 `:state(\(escaped\ state)` canonical 形）。
- **Rust 三求值面**：JS 包装（part16）把 percent-编码成员集（`encodeURIComponent` join `' '`）印记到 owner 元素 `data-zw211states` 属性 → Rust `matches_full`／document 复评臂／style-system matcher cascade 臂经属性读面统一可见；属性变更走标准 mutation 失效面（零独立缓存钩）。
- **JS detached 面（part04 三臂＋part05 resolver）**：appended 元素走引擎 Rust 面；detached 元素 matches 落 shim JS——裸 `:state(foo)` 直判臂＋纯伪类链括号感知拆 piece 重入（`:focus:state(foo)` 形）＋复合混合形拆解臂＋part05 `_zwPseudoOk` 白名单扩 state/is/where＋state 求值臂＋not 臂深度感知配对（k132 双冒号同制）。
- **shadow-dom 3F 双层**：①adopted 表文档级合并 `:host` 在常规级联恒不匹配（matcher Host 臂返 false）→ s168 wire per-shadow 记录＋引擎 `collect_shadow_scoped_sheets` 宿主锚定＋`collect_host_declarations` 落 `:host` 声明；②`ShadowRoot.adoptedStyleSheets` getter 返临时数组——`attachShadow().adoptedStyleSheets.push(css)` 变异即丢（shadow-dom 页全黑首因）→ getter 惰性持久 backing＋push 包装触发 `_zwAdoptedPush`。

## 关键诊断

- **`in simple cases` 定谳链（三易其主）**：probe 六式拆解定谳复合混合形 cs/sc/ccs 全绿而 is=false → 补 is 拆段臂后 solo 仍红 → 页序十式复刻（st0/not/bare/is/cls/head/cs/sc/ccs＋classList.add 对照 className）定谳真凶 `:not(:state(foo))`——part05 `_zwHandleMatchesComplex` 保守门 pseudos 只认 `has-slotted`，`:not(:state(f))` 全臂 decline 落 t6 保守 false；修＝is/where/not 统一拆段臂（not 严格传播异常，is/where forgiving 跳段，selectors-4 §4；仅实参含 `:state(` 时启用不扩大通用面）。
- **`grep -a` 陷阱两犯**：bin 特征串断言无 `-a` 静默零输出（`_zwElementHasState` 明明在场）；电池日志含 NUL 字节（`IDL set to "\0"`）grep 判二进制失效——全程 LC_ALL=C awk 纪律（k210 窗口已实证，本轮 bin 断言面重犯）。
- **part 文件 node --check 无意义**：part04 单文件 HEAD 版本同形 `Unexpected token '}'`（拼接体片段非独立作用域）——有效性判据＝拼接后编译＋运行。
- **0.19s cached 陷阱反用**：make 复跑显示 cached 恰证明 bin 含上一轮已编译刀体（发射序 Edit→make probe 验证→make 真页 cached 同 bin）；字节绑定以 `grep -a` 特征串＋md5 断言。
- 判读探针页 `zz-k211-probe.html` 十四式（stamp 接线/裸/复合/focus 链/serialization/adopted 三层诊断/parser 元素复刻定谳 `sel=#s211a len=1` 通道通）判读后删除（备份 `/tmp/k211-parked/`，探针不入库）。probe5 serialization flip-flop＝探针页动态 append style 同 turn 注册时序 artifact（真实页 serialization 子测稳定过），不追。

## 验证

- solo 四页（`make testharness-web-components FILTER=custom-elements/state/<页>` 每文件单独调用，guard `--per-proc-mem 4 --total-mem 8 --time-limit 1800`）：
  - `state-pseudo-class.html` **8/8**（残红 `in simple cases` 三层定谳后翻绿）；
  - `state-css-selector.html` **10P/0F**；
  - `state-css-selector-shadow-dom.html` **3/3**；
  - `state-css-selector-nth-of.html` **3/3**。
- `cargo fmt --all -- --check`：首轮 query.rs 尾部多余空行一区，修后 clean。
- clippy（guard 包裹 `-p zero-css-parser -p zero-dom -p zero-style-system -p zero-engine --all-targets -D warnings`）：rc=0 零警告。
- 电池 REG 判读：见下节。

## 电池 REG 判读

基线 `/tmp/k210-battery.log`（k210 收账后 **17773P/369F/11T**）。电池 `/tmp/k211-battery.log`：**18470P/353F/10T**（02:56–03:13，guard 窗内完跑 EXIT=2＝基线红残留留痕常态）。

- **F∪T multiset comm**（LC_ALL=C awk 提取＋LC_ALL=C sort 后 comm）：**GONE=17 恰刀面**（四页 `:state()` F 6+5+3+2 全部逐条命中＋`property-reflection-imperative-setup` Timeout 1 恢复）、**NEWIN=0 字节级＝零 REG**。T 11→10 恰 wobble 页恢复。
- **ΔP 闭合**（全电池仅 6 页 P 漂移，697 全解释零未解释残差）：gethtml +646（已知巨页截断噪声族，k210 窗 −648 同族反号）＋ reference-target +35（上轮 T 页恢复，k210 已 solo 2910P 全量仲裁）＋ 刀面四页 +6/+5/+3/+3＝**刀 +16 恰**。
- 终判：**零 REG**。

## census

92,427 ＋ 16（四页 16F 全收）→ **92,443**，距 DC-3 线 ≥94,093 差 **1,650**。

## 挂账

- `:is(:state(f)).c1` 后缀形：拆段臂 piece 重入 is 臂可解，但混合拆解臂对 `:is(...)` 开头形的 rest 分类未显式覆盖（语料无钉面）。
- handle 建元素 adopted 黑：`@handle` 形宿主跳过（s168 既有账本 FIXME；真页 parser 建不受困）。
- `:state()` CSSOM/级联面 `:host(:state(x))` 文档级联 Host 臂恒 false 系既有架构（宿主段走独立收集臂）；`@handle` 形 adopted 表不入引擎（既有 FIXME）。
