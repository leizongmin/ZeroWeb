# s10k143 · 刀122b 判读：importNode options 字典 + registry 重钉/升级/pin 配对走查（R5268 物化前移＋物化克隆预章臂＋object-association 语料修复）

**日期**：2026-12-02（刀122a 收账续轮；目标域 custom-elements/registries 簇 Document-importNode.html 13F 面）

## 机制定谳（四层复合）

1. **options 字典**（part06 importNode 顶部）：第二参对象形态（whatwg/html#10854）——`selfOnly: true` → 浅，其余 → 深；旧 boolean 双形态并存（true 深/false/undefined/缺省浅——corpus arity 面钉死）；`customElementRegistry` null/非 registry → TypeError（arity 面 `{customElementRegistry: null}` assert_throws_js）。
2. **重钉/升级/pin 配对走查**（adoptAll 后，源↔克隆 childNodes 配对下行走查）：
   - 源子树 registry 读走**共享 resolve**（`_zwCeResolveElementRegistry`，getter 同源）；
   - fallback 模式：源 getter null（null 印槽/DSR null 域）→ 克隆槽重钉 effective（option 在场 = 该 registry，缺席 = 导入文档默认）；源非 null 保持（「using target's registry if non-null」面）；
   - preserve 模式：SR 配对子树 + 模板元素 `.content` 配对子树——源 null → 克隆 null 印恢复（克隆物化路径全局印伪影，probe1 P6 实证）；非 null 保持；
   - 升级：按克隆 resolve registry 查 ctor，未升级即 `_ceRunCtor`；
   - pin 臂：连字符候选查无 ctor → `setPrototypeOf(HTMLElement.prototype)`（未升级候选原型即 HTMLElement.prototype——R90 trap 对 registry tag 按全局表路由会让 scoped 绑定候选误读全局 ctor 原型，probe1 P4 实证；user proto trap 优先级压过路由；幂等）。
3. **R5268 物化前移**：MEl 形态源无 cloneNode 落 `copy = node`（返回源本体）——走查写槽/升级打在**源**上，且 `_ceUpgraded` 章（源创建时点已盖）让 `_ceRunCtor` 章门早退不换原型。修 = 物化 gate 前移到 adopt/走查之前（物化产物 = 全新对象树；R5268 原 tBodies/probe s61b C 面结果不变，同函数同输入）。
4. **物化克隆预章臂**：R97/R5268 重建产物在重建时点经**全局**定义升级并落 `_ceUpgraded` 章（probe8 trace `preStamped=true` 定谳）——重钉后 `_ceRunCtor` 早退。修 = 升级后 instanceof 复检仍假 → `setPrototypeOf(ctor.prototype)` 直换（ctor 体不重跑——corpus 面无 ctor 副作用依赖；FIXME 刀122c：章替换使重升级体真实执行）。

## 判读链（探针 8 页，用后即删）

`zz-k122b-probe1`：P1 全局槽克隆直传 ✓（基线已绿面）；P2 impl-doc 元素 getter 读 null ✓；P3 DSR SR 子域 proto 误路由（R90 trap 全局表）✗；P4 scoped 绑定无定义 proto 误路由 ✗；P5 innerHTML 子 null 域 ✓；P6 克隆 SR 子树 null 性被物化伪影打掉 ✗。
`probe2`：Q1 attachInternals 升级面 ✓；Q2/Q3 importNode(host) 克隆**不带 shadow root**（两变体同败＝F4 挂账根因）；Q4 DSR 内 div 克隆 getter 读 null（走查重钉动机）；Q5 新解析 contents 子读 registry 对象＋proto 误路由（F8/F9/F10 源侧根因）。
`probe3`：R1 impl-doc import scoped 升级败（→ 深挖）；R2 手工 null 印槽 import 全链 ✓（走查本体健全）；R3 探针自身 bug（浅克隆 klen=0 正确行为）。
`probe4/5`：R2b 深克隆 DSR div 全链 ✓（probe 类无 ctor）；R5 真 ctor（attachInternals＋initialize）同面 ✓——真页败面非 ctor 因子。
`probe6/7/8`：verbatim 复制＋markup 切分——`#template` markup 非因子；`querySelector` 预热非因子（8 verbatim 恒红）。
`probe8 trace`（临时诊断通道）：`MAT: same=false`（物化已换新树）＋ `UPG: preStamped=true`（**重建时点已盖章**）＝物化克隆预章臂定谳；`src/dst resolve 直读` 正常（getter 直读缺口未复现，resolve 切换留作硬化）。

## 修复面（part06 importNode）＋语料修复

- `Document-importNode.html` 13F → 5F（**+8**）：F3（impl-doc null 域 → scoped 升级——物化前移＋预章臂）、F5/F6（DSR 内 div 重钉＋升级＋pin）、F13（fallback 嵌套三层面）、arity `{}` / `{selfOnly:false}` / `{customElementRegistry: scopedRegistry}`（options 深语义）、`{customElementRegistry: null}`（TypeError）。
- 语料：`common/object-association.js` 自 WPT pin 31597693 fetch 落位（gitignored 语料域）→ `per-document.html` 整页 script-error F → 2P+1F（**+2P**；残余 1F＝「Navigating from the initial about:blank must replace window.customElements」真语义面，挂账）。
- 残余 5F（挂账）：F4（克隆不带 shadow root——DSR SR carriage 特性）、F7（innerHTML 子域家族＝Element-innerHTML 8F 同根，刀122c）、F8/F9/F10（新解析 contents 子域印章＋proto——R145 fresh-parse 臂）。

新钉 `part209_k122b_importnode_pins.rs` 11 面（w1-w9＋零回归 w10/w11，GREEN——见「验证汇总」）。

## registries 集群电池（corpus-only tally）

腿命令：`timeout 1500 ./target/test-guard --per-proc-mem 4 --total-mem 8 --time-limit 1440 -- <bin> testharness-web-components "registries/"`；B 臂用 /tmp 冻结字节（发射窗字节漂移免疫）。

| 臂 | bin md5 | P | F | T | 备注 |
|---|---|---|---|---|---|
| A2（HEAD/刀122a + object-association 落位） | `b9de6794…` | 2286 | 89 | 0 | F 集与 Bv4 comm 唯一差＝per-document 整页 F↔真面 1F 对换 |
| B（刀122b） | `21b2eb36…` | **2294** | **81** | **0** | 双臂尾页同名（ShadowRoot-init）＝全程跑完 |

判读（`/tmp/k122b-cluster-B.log`）：ΔP＝2294−2286＝**+8**、ΔF＝89−81＝**−8** 算术闭合；F 集 comm＝A-only **8 行**（全数 `Document-importNode.html` 面：DSR shadow host 两面＋impl-doc null 域面＋fallback 嵌套面＋options `{}`/`{selfOnly:false}`/`{customElementRegistry: scopedRegistry}`/`{customElementRegistry: null}` 四 arity 面）、B-only **0 行＝REG=0**（基线败全保持，仅 A→B 单向迁移）；T 双臂恒 0。

## 验证汇总

- solo：`Document-importNode.html` 15P/5F（A 臂 7P/13F）；`connected-callbacks-template`/`historical` 双臂同值（1P/0F、3P/0F——importNode 消费面零回归）。
- 钉测＋lib 门：part208（刀122a 12 面）＋part209（刀122b 11 面）随全量 lib 门单跑判定（首射 part209 断言消息含 JS 字面量 `{selfOnly:false}` 撞 Rust format spec＝编译红 5 错，`{{}}` 转义修复后重射；`/tmp/k122b-libgate.log`）：`k122_registries_clone_pins` ok＋`k122b_importnode_pins` ok；全量 **4498P/4F＝恰刀121 在案四预存红**（event_proto_r138/style_proxy_t54/treewalker_r41/window_dialog_r2979）。4498＝4494（122a 权威）＋3（k229 三测，`06a59d4b3` 122a 门后 pull 入树）＋1（part209）逐项闭合。
- fmt：`cargo fmt --all -- --check` 净；clippy：`cargo clippy -p zero-engine --all-targets -- -D warnings` 净（`/tmp/k122b-clippy.log`）。
- census（刀122a 权威 82,910P 基）：82,910 + 8 + 2 = **82,920P，距 DC-3 校准线 ≥94,093 余 11,173**（B 臂实测 2294P/81F 闭合，定稿）。

## 挂账更新（刀122c custody）

- **刀122c**：R145 fresh-parse 臂（新解析 template contents 子域 null 印＋proto pin——F8/F9/F10 ＋ Element-innerHTML 8F 族同根）；createElement face 5/9/10 ＋ createElementNS 3F（option-registry-only 查表、物化克隆 connect 升级、`new Document()` options）；scoped-registry-append 10F（adopt 重解析＋connect 升级）；章替换（重升级 ctor 体真实执行）。
- F4：DSR SR carriage（deep clone 带 shadow root）＋preserve 走查联动。
- per-document 残余 1F（about:blank navigation 替换 customElements）。
- attribute.html 残余 1F；E7 mock createElement option FIXME（刀122a 挂账延续）。

## 字节绑定

- A2 臂 `b9de6794f7c22d107b36b9d071c2e42c`（/tmp/k122b-armA.bin）；B 臂 `21b2eb36f6c54d076559e32822ea8a21`（/tmp/k122b-armB.bin，判读 log `/tmp/k122b-cluster-B.log`）。
- 字节窗：css 席 k232 release 构建与本刀窗叠行（NOTICE `/tmp/NOTICE-k122b-byte-window-s10k143.txt`——css 语料不消费 importNode registry 语义，行为中性）；窗后 target/release 恢复目标＝真 HEAD 字节（add9c7ce 已陈旧不还原，见 k122a NOTICE）。
