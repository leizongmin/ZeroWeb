# s10k142 · 刀122a 判读：registries 簇克隆/域印/升级走查六面修复（兄弟席字节撞车事故闭合＋doc-default 误印撤销收口）

**日期**：2026-12-02（刀121 收账后续轮；目标域 custom-elements/registries 簇 107F→89F＝净 +18P）

## 机制定谳（刀⑧ 创建时点印伪影 → resolve 槽早退遮蔽）

根因链（ShadowRoot-init-customElementRegistry.html test12「attachShadow null 根 getter 应 null」knife v1 solo 3/3 翻红面）：

1. **刀⑧ 创建时点印**（part06:8761-8772，既有）：主文档 `createElement` 缺 `{customElementRegistry}` option 时静默 `_zwCeElRegSlots.set(el, globalThis.customElements)`（「创建域 global 语义」）。template innerHTML 重建经主文档 createElement → contents 域产物携带 glob 槽**伪影**（真实 node document 是 contents owner document → 应 null）。
2. **E6 槽传递放大**（本刀新增）：克隆时 own 槽直传——伪影 glob 源被忠实地传上克隆。
3. **resolve 槽早退遮蔽**（`_zwCeResolveElementRegistry` part03:14184，既有结构）：循环内 `_zwCeElRegSlots.get` 命中即早退；post-loop `_zwCeNoBc` 域回落（contents owner document 无 browsing context → null）只在无槽时可达。伪影 glob 槽把 noBc/DSR declarative null 全部遮蔽。

修复＝**R145 槽位修正**（part04 `_tplContent.cloneNode`）：contents 克隆域整子树 `_r145StampNoBc(el)` 递归（element → `_zwCeNoBc = true` ＋ `_zwCeElRegSlots.set(el, _ZW_CE_NULL_REG)` 静默直写，不经 `_zwCeBindRegistry` 不触发 scoped 计费门）。两轮 fix：先直子（不足，solo 仍红），后整子树（含重建路径 `_r145rw`）——B 臂定谳闭合。spec：contents owner document 无 browsing context → registry null 全后代覆盖（显式槽在 contents 域同被覆盖）。

## 六面刀面（4 文件：part03 ×9 面／part04 E6+R145／part05 ×6 面／js_dom_bridge_tests include part208）

1. **R145 槽位修正**（part04）：contents 克隆域整子树 noBc＋null 槽（test12 面）。
2. **E6 槽传递**（part04 trap 世界 cloneNode ＋ part05 iframe 工厂 own cloneNode 4627）：own 槽（显式 option/null 印/scoped 实例/nullM 源）随克隆直传——attribute.html「Cloning … null registry」3F 面。
3. **R168 裸属性**（part05 R255 body 属性捕获组补回）：`customelementregistry` 无值属性（`<body customelementregistry>`）旧 regex 强制 `=` 恒 miss；srcdoc body 印章＋iframe body 视图 resolve null（attribute.html srcdoc body 4F 面）。
4. **E9 body 视图重路由**（part05 docEl.setHTMLUnsafe 新装＋body innerHTML 路由）：iframe mock doc docElement 解析物落 body 视图（querySelector 族可达、null 域）。
5. **per-realm define 走查**（part03 `_zwCeRealmDefineUpgradeWalk` ＋ childInstance.define 钩）：iframe doc plain 域存量元素 define 后升级（attribute.html constructor 面）。
6. **resolve E1 parse-attr 快照门**（part03）：`[customelementregistry]` 属性在场元素 resolve 直判 null（`__zwSelector`＋`__zw_has_attr`，页级 memo `_zwCePageHasParseStamp`）。

新钉 `crates/engine/src/js_dom_bridge_tests/part208_k122_registries_clone_pins.rs` 12 面（c1-c7/r1-r5，GREEN），覆盖全部六面＋刀⑧ plain 创建印守卫（c6/c7 零回归面）。

## s10k3 预存钉 face ③ 回归定谳与 doc-default 误印撤销（本日收口）

knife 首版在 iframe doc `createElement` 加了 **option 缺席落 `_zwCeDocDefault(doc)` own 印** 分支（注释挂「probe3 mocknull.reg=iframeGlobal 修复面」）——全量 lib 门唯一新红 `test_s10k3_iframe_registry_pins` face ③ `'kid-not-null'`（s10k3 adopt 矩阵钉：`fd.createElement('x-k')` append 进 null-registry DSR SR 后应解析 null）。

定谳链：基线 `fd.createElement` 产物**无槽** → append 后 resolve 走查 parentNode=SR → `_zwCERegistry` own（DECL null）→ null ✓；误印产物带 iframe-global own 槽 → resolve 槽早退越走查 → 非 null ✗。adopt walk element arm（part03:14359-14364）对 global 槽只重钉 `_docEff`（恒非 null），救不了。probe3 证据回溯（transcript）：`de.reg=iframeGlobal` 面**无印即达**（resolve post-loop owner-doc-default 回落），`mocknull.reg=null` 面由 srcdoc body 印章（R168/③）覆盖——误印对 probe3 无一真依赖。

修复＝**撤销 option 缺席分支**（保留 option 在场 `_zwCeExtractRegistryOption` bind）。验证四点：s10k3＋part208 两钉 GREEN；全量 lib 门 4494P/4F＝恰刀121 在案四预存红（event_proto_r138/style_proxy_t54/treewalker_r41/window_dialog_r2979）；clippy `-p zero-engine --all-targets -D warnings` 净；`cargo fmt --all --check` 净。

## registries 集群电池（corpus-only tally；zz 探针行过滤）

腿命令：`timeout 1500 ./target/test-guard --per-proc-mem 4 --total-mem 8 --time-limit 1440 -- ./target/release/zero-wpt-runner testharness-web-components "registries/"`，exec 前 md5 断言防发射窗字节漂移。

| 臂 | bin md5 | P | F | T | 备注 |
|---|---|---|---|---|---|
| A（HEAD/刀121） | `add9c7ce…` | 2266 | 107 | 0 | 兄弟席 HEAD 字节，保存＋还原（见下节）；115F 含 8 zz 探针行 |
| B1（knife v1） | `1ef971aa…` | 2283 | 90 | 0 | 11 探针在场；ShadowRoot test12 REG 翻红面＝R145 修正动机 |
| Bfix（v2 直子 fix） | — | — | — | — | 中间轮，solo 仍红 → 整子树 fix |
| Bfinal（v3 整子树 fix） | `8aba9fd2…` | 2284 | 89 | 0 | 探针已删 |
| **Bv4（v4 误印撤销＝提交树）** | `e9ae9051…` | **2284** | **89** | **0** | F 集 89 行与 Bfinal **双向 comm 恒等**（零迁移）＝误印 corpus 惰性 |

+18 增益逐页：`scoped-custom-element-registry-customelementregistry-attribute.html` 18F→1F（+17，残余 F「Initial parse: global registry define only upgrades elements without customelementregistry」＝刀122b 挂账）＋ `CustomElementRegistry-initialize.html` 9F→8F（+1，「initialize works on DocumentFragment」）。2284−2266＝107−89＝18 算术闭合。REG=0：A∩Bv4 F 集＝89 恒等（基线败全保持），仅 A→Bv4 单向 −18。

## 兄弟席字节撞车事故（B2 作废与还原协议）

兄弟席（同 clone 双执行体）在 k122a 刀窗内对同一 `target/release/zero-wpt-runner` 路径落了 HEAD 字节构建（`add9c7ce`，06:13:47）。B2 集群腿（v1 刀窗发射）实际吃到兄弟 HEAD 字节——败签名＝A 臂基线形（setHTMLUnsafe/df.append not-a-function）→ **B2 数据作废**（`/tmp/k122a-cluster-B2.log` 留档归因）。处置：/tmp NOTICE 声明字节窗（`NOTICE-k122a-byte-window-s10k141.txt`）＋保存兄弟字节 `/tmp/k122a-sib-head-add9c7ce.bin`（md5 断言）＋收口后 `cp` 还原＋md5 复验 `add9c7ce159c056067ed86a55ccfe7bc`＋还原 NOTICE 追加。窗口内兄弟席在飞负载为 zero-layout-engine k231 单测（不同 crate 域，无 runner 冲突）。

## 探针清单（刀①协议：用后即删，本钉测为常驻载体）

`zz-k122a-probe{,2,3,4,4a,5,6,7,8,9,10,11}.html`（custom-elements/registries/ 下 11 页）全数删除；判读证据由 B 臂 log＋part208 钉测承载。probe3 遗产订正：mocknull/clone 面归 R168 印章与 E6 槽传递；`de.reg=iframeGlobal` 由 resolve 回落承载——doc-default 创建误印不承担任何 probe3 面（本次撤销依据）。

## 挂账更新

- 刀122b（custody 延续，≈90F）：DSR cloneNode、define-upgrade scoped 路由深化、importNode/innerHTML registry 路由（Document-importNode 13F）、append adopt 重解析（scoped-registry-append 10F）、initialize-upgrades 升级面（7F）、upgrade/ShadowRoot-innerHTML/Element-innerHTML/createElement(NS) 各簇。
- attribute.html 残余 1F（global define 只升级无属性元素）。
- contents 源直克隆 face（probe11 face15 类，corpus 无钉）。
- E7 mock doc createElement option 在场时跳过全局升级路由 FIXME。
- 刀⑧ 主文档 plain 创建印对 SR 祖先 null 域的遮蔽（与本次 iframe 误印同构，主文档面 corpus 未暴露——本次撤销确立「创建时不落 doc-default 印、走查回落承载」语义先例，刀122b 涉主文档面时按此对齐）。

## 字节绑定与验证汇总

- 提交树＝v4：`e9ae90519b13c068bdbf5d7826fc77a1`（Bv4 臂实测）；判读 log `/tmp/k122a-cluster-Bv4.log`。
- lib 门 4494P/4F（四预存红在案）；clippy/fmt 净；s10k3＋part208 钉测 GREEN。
- census（刀121 权威 82,892P 基）：82,892+18＝**82,910P，距 DC-3 校准线 ≥94,093 余 11,183**。
