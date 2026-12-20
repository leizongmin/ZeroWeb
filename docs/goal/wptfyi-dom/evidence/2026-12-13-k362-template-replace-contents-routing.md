# 刀k362 — innerHTML 对 template 的 replace 路由 contents 槽

- 日期：2026-12-13
- 提交：`c8c76c900`（fix(dom,engine): 刀k362 innerHTML 对 template 的 replace 路由 contents 槽——innerhtml-on-templates file-load 3P/1F→4P/0F），4 files +150/−17
- 冻结 bin：`409cc32ab0e00e2b2b4da3c03b163393`（k362b+k362r4 源，solo/电池/判读全程绑定）
- 语料锚：wc=web-components 电池固定语料（gap-batch1 pin `31597693`）、domparsing、tt、englib（cargo test）、全量 `testharness-dom`（广域 smoke）
- 执行席谱系：本刀码体由孪生 resume 席（650623/513dc407）认领 k362 原号并提交 `c8c76c900`；本席（r4 续跑轮工件命名 k362r4）完成 solo r4 臂、电池三腿发射与全量判读、fmt/clippy 双门禁、验证后推送（`5b77c7225..c8c76c900`）。收口协调：`/tmp/k362r4-work/NOTICE-k362-closure-writer.txt`。

## 根因

HTML spec innerHTML setter 步骤 2：target 为 template element 时 replace 对象是其 **template contents** fragment（内容子驻 contents、元素 childNodes 恒空，the-template-element）。引擎三个 replace 臂此前一律以元素本身为 replace 对象，造成三面同形故障：

1. 旧内容滞留 contents（替换打在元素子上、contents 未被清）；
2. 新解析子落元素子位（元素 childNodes 不再恒空）；
3. shim 侧内容视图（`_zwTplContentKids` 槽）重读引擎 contents 恒旧——写入后 getter 仍返回旧子。

spec：https://html.spec.whatwg.org/multipage/dynamic-markup-insertion.html#dom-innerhtml

## 刀体（三方同 target 路由）

`crates/engine/src/js_dom_bridge.rs`（+26/−7）：

- SetInnerHtml 臂（k233 移动语义记账同形防护）：`let k362_replace_target = doc.template_contents(node).unwrap_or(node);`，wiped 记账集（detached_by_tag + detached stash）改记 `k362_replace_target`，随后 `replace_inner_html(doc, node, &html)?`（node 仍作解析挂载入口传参）。
- `replace_inner_html`（~3711）：sweep/remove/append 全改走 `doc.template_contents(parent).unwrap_or(parent)`。
- `replace_inner_html_unsafe`（~3768）：同路由。

`crates/engine/src/js_dom_shim/part03.js`（+25/−10）：innerHTML setter shim 增加 sink 判定 `var _k362Sink = (node && node.nodeType === 1 && node._zwTplContentKids) ? node._zwTplContentKids : null;`——快照 `_t7kids = (_k362Sink || node.childNodes).slice()`、清空 `if (_k362Sink) _k362Sink.length = 0; else _zwK91Set(node,'childNodes',[]);`、回填 `if (_k362Sink) { ...push 回槽 } else { _zwK91Set(node,'childNodes',kids); }`。非模板元素路径零变化（路由豁免面）。

钉测：`crates/engine/src/js_dom_bridge_tests/part250_k362_template_replace_contents_pins.rs`（96 行，新文件，`js_dom_bridge_tests.rs` +3 include）——解析态 contents 形状、SetInnerHtml div→span 替换、空串清空、非模板零变化、SetInnerHtmlUnsafe 同路由，五段断言。

## solo A/B（innerhtml-on-templates 语料）

- r3（bridge-only，无 shim sink 臂）：3P/1F——Rust 侧 contents 路由生效但 shim 内容视图重读恒旧，getter 断言仍红。
- r4（+part03 sink）：**4P/0F**——file-load 子测转绿，面内全绿。证明 Rust/shim 双臂必须齐改（同 k362b「style 属性双臂」教训同形）。

## 电池 wc 腿（web-components 固定语料）

- BASE（k362b bin，`064a2216` 锚时代日志 `/tmp/k361-work/wc-k362b-NEW.log`）：21983P/299F/10T
- NEW（k362r4 冻结 bin `409cc32a`）：**21990P/296F/10T** = +7P/−3F，Timeout 恒等（10=10），newF=0
- 构成分解（multiset comm 全量对账）：

| 页 | 子测 | Δ |
|---|---|---|
| innerhtml-on-templates/innerhtml.html | file-load（目标页） | F→P +1P/−1F |
| innerhtml-on-templates/zz-k362-probe.html | B2 iframe parser tpl getter-first、E no pre-read（探针页同根因） | F→P +2P/−2F（2 子测） |
| shadow-dom/reference-target/tentative/property-reflection-idl-setters.html | anchorElement/ariaOwnsElements/commandForElement/popoverTargetElement 4 IDL setter | +4P（预算截断带回收，已知 wobble 族 ±150，非本刀增益主张） |

- 目标页面态：innerhtml-on-templates 面 **P=4 F=0 T=0** 全绿（3P/1F→4P/0F）。

## englib（cargo test 家基底）

4641 passed / 39 failed——与 k362b 轮逐位恒等（39F 为既有家基底红，非本刀面）；`test_k362_template_replace_targets_contents ... ok` = +1P 钉测计入（两轮一致）。

## tt 腿（testharness-tt 固定语料）

BASE 2963P/19F/16T = NEW **2963P/19F/16T 逐位恒等**（NEWIN/GONE 双向空）。

## domparsing 面（孪生席 A/B 补充）

- BASE 臂（k361 锚 bin `runner-k361-anchor.bin`）：3070P/337F/7T（=3414 归一行）
- NEW 臂首跑日志恰 2×（6140P/674F/14T = 恰 2×3414）：孪生席双发射碰撞日志，按双写者规则弃用原生计数；**dedup 抢救法**（`sort -u` 归一行后 comm）：3414 行 = BASE 3414 行，双向 comm 空 → **逐位恒等**。双写者同 bin 同语料前提下 dedup 与单跑等价成立（raw 恰 2× + 行集全等三证）。
- domparse2 臂终态补记（r4 续跑席）：flock 单例臂完跑＝**恰 2×（6140P/674F/14T）**，非干净单跑——与首跑日志同窗同象；干净单跑由 NEW3 臂承担（下条）。
- 干净单跑臂已落（NEW3 臂，01:22）：3070P/337F/7T，norm multiset md5 `d2b51062a6035cf56b0c77bdc1a9ead1` 与 BASE 臂全同＝dedup 抢救判定独立复核成立（补记：domparse-arm 席）。
- **2× 根因定谳**（r4 续跑席，空闲复现销账）：domparse2 日志头部含**两条 cargo `Finished`**（43.28s＋39.96s，其一 `Blocking waiting for file lock on build directory`）**＋两条 test-guard recipe banner**＝01:05–01:18 多执行体窗内同 target 两路 make 执行流并写一路径（stderr 锁步相邻成对、stdout 腿尾双块＝双进程各自整腿缓冲）；非 bin 固有、非 make 通道固有——空闲系统复现 direct 与 make 两通道均干净单跑 3414 行/88 页恰 1×。六臂一 md5 `d2b51062`：BASE（k361 锚 direct）／ab BASE／NEW2 dedupe／NEW3／空闲 direct 复现／空闲 make 复现 norm 全同。「domparsing 2× 报告重复」待查项就此销账：瞬时窗伪象，非 runner bug，无新刀。
- 面 0 Δ 与预期一致：domparsing 语料不含 template innerHTML replace 面。

## 全量 dom 广域 smoke（judge 口径错位修正记录）

- 初版 judge dom 段拿全量 `testharness-dom`（60477P）对 domparsing BASE（3070P）comm——语料错位 20×，**判 INVALID 弃用**（k361 时代电池 "dom" 腿实为 `testharness-domparsing` 89 页；`testharness-dom` 是 dom/ 全量语料，两者不可 comm）。
- 替代判定：全量 dom F 直方图族归因——130F 全落已知递延族：Range-shadow（13+4）、event-listener-not-fully-active（13+4+3）、namespaced-attribute（10+4）、selector-engine namespace（5）、xpath detached（7）等；**innerhtml-on-templates 面 0 Fail**（不在 dom/ 语料内，无跨面回红信号）；dom/nodes innerHTML 相关页（ParentNode-querySelector-innerHTML 等）全 Pass。
- 腿计数：60477P/130F/6T——零刀面红，广域 smoke 通过。

## 门禁与产物绑定

- `cargo fmt --all -- --check` PASS；`cargo clippy -p zero-engine --all-targets -- -D warnings` PASS（30.49s clean）。
- bin md5 漂移记录：收口期 `target/release/zero-wpt-runner` 复测为 `ca0f5389`（c8c76c900 落库后 fresh rebuild）≠ 冻结锚 `409cc32a`——同源码跨重建 md5 漂移（既知族），判读绑定运行时快照 409cc32a，行为页级恒等为第二轨。
- 推送：`5b77c7225..c8c76c900 main -> main`，origin/main = c8c76c900。

## 命名谱系

- **k362**：本刀正式号（孪生席认领，c8c76c900）。
- **k362b**：撞号消歧后的 ARIA 刀（前轮已落库，wc BASE 即其时代）。
- **k362r4**：rally 续跑轮 4 本席本地工件命名（/tmp/k362r4-work），非独立刀号。
- **k363**：scoped registry 序列化边界 35F 选面，已由 f600069a6 面定形预占——后续续轮从该选面接管，本刀收账不得占用 k363 号。

## 下一刀候选（wc 存量红面，f600069a6 普查）

innerhtml-mxss 30F ／ stream-html-sanitizer 38F ／ pending-text 25F ／ scoped registry 35F（k363 已定形）。
