# s10k62 刀㊿：san 残池 DSR 簇——sethtml-with-declarative-shadow-root 7F 清零

日期：2026-11-28。刀体 commit `0eb2a1676`（发射号 `b4390f4e5`，rebase 重放号变，blob 恒等）（单文件 `crates/dom/src/parser.rs`，+10 行）。发射 bin `9b6ff50dbd12`（rebased 树 `978e4da85` 上含刀体构建——上游 7 提交 docs-only＋k149 码刀 5c38220cc 已并入后增量重建，50s；提交后 md5 复核恒等＝**发射域＝提交域**）。guard 扫描 PASS（0 发现 0 提醒）。刀号撞号三查（git log --all／docs 控制面／.acceptance/dps／evidence）㊿ 全空＝本刀取 **㊿**（㊾ 已被 s10k50 占用）。

上一轮（session `2015d7da`，2026-11-28 01:18Z 429 终止）已完成根因定谳与探针链 probe4-7（/tmp/s10k62-* 工件），中断于最终验证前；本轮收养其 WIP（parser.rs 同字节 stash 过境 rebase 后 pop）完成验证、四腿门禁与落库。

## 刀位与基线

控制面挂账池：san 残池 18F 中 `sethtml-with-declarative-shadow-root.tentative.html` **7F**（锚 760P/18F/0T＝chain61b 刀㊽b 收账态）。

corpus ground truth（72 行，10 test）：容器恒 `document.createElement("div")`＝**handle 域**。7F 全为 `assert_not_equals(firstElementChild.shadowRoot, null)` 面（unsafe 1 案＋`setHTML` removeAttributes 六属性案：delegatesFocus/serializable/clonable/referenceTarget/customElementRegistry/adoptedStyleSheets＋属性读断言）；3 个 ==0 案（safe default 剥 template／removeElements template／removeAttributes shadowrootmode 后作普通 template）已 P 须保持。

## 根因（上轮定谳，本轮落码）

片段物化面 [`parse_html_fragment_with_scripting_materialized`]（setHTMLUnsafe/parseHTMLUnsafe 解析域）只跑消费臂 [`materialize_declarative_shadow_roots`]——html5ever `get_template_contents` 惰性注册（模板收到**首个子节点**才注册 contents）使**空 contents 声明式 template 永不进消费臂**：宿主 shadow root 缺失 → `deep_entry_json_unsafe` 的 sr 字段空串 → shim handle 域转登门 falsy → 7F 共享根因。文档路径（`parse_html_with_builder`）已有同款补挂（s10k2 刀②续站点 v3），片段路径漏齐。

## 修复

物化臂之后补 `attach_empty_declarative_shadow_roots()`（**非消费**挂载：template 元素存活——s10k2 二分锚形；空根直挂使 deep JSON sr 字段产出＋shim transfer/getSR 注册链命中，dbg7 `k48b-transfer/getSR hit` 直证），`scripting_enabled` 域门与文档路径同形（inert 不物化）。

## ==0 面保持分析

safe default `setHTML` 剥 template（无声明式模板残留＝无挂载面）；`removeElements: ["template"]` 同；`removeAttributes: ["shadowrootmode"]` 后模板保留但 `is_decl` 门（`shadowrootmode` 属性必须在）不命中＝不挂载、`shadowRoot` null＋template 可见。三案实测保持 P。

## 探针链（上轮 probe1-7，DIAG dump 形）

probe7 终态三案 dump：handle unsafe `sr=[object] mode=open`／sel unsafe 同／handle config `df=false`——三域 shadowRoot 均非 null 且属性面正确＝断言面满足直证；introspect 案 `hdl=__n7` 注册表键稳定。dump 中两断言域外残相见挂账。

## 判读（chain62，17:29:29Z→17:48:31Z，pid 2493989，四腿）

| 臂 | 锚 | 实跑 | 归因 |
|---|---|---|---|
| san 全臂 | 760P/18F/0T（chain61b） | **767P/11F/0T** | ΔP+7=ΔF−7 闭合；翻面恰目标页 7 键、**新回潮 0**；余 11F 构成与 k61 挂账 census 精确吻合（见下） |
| dom 臂 | 57488P/361F/12T（k61） | **57342P/361F/12T** | F·T 计数恒等；P−146＝Range-mutations 截断噪声带（±150 既知形）；F 键含 shadow 字样仅 2，均在 `dom/ranges/tentative/OpaqueRange-highlightsFromPoint` 既有池（与 DSR 物化面零接触）＝刀零 dom 影响 |
| tt 臂 | 2290P/14F/18T（k61） | **2290P/14F/18T** | 逐位恒等；14F 全 zz 探针不入库噪声＝真实池 0F 维持 |
| ref 臂 | 725/725 | **725/725**（Layout 521/521＋Text 204/204） | 逐位恒等 |

腿 rc 留痕：san rc=2／dom rc=2／tt rc=1（各臂既存失败面计数对应，rc 只留痕）；ref rc=0。发射断言 `expected-bin.md5=9b6ff50dbd12` 过；链后 md5 复核恒等（链内 make 缓存零重编）。**zero-dom 单测门**（test-guard compile-first 包裹）：**924 passed / 0 failed**。

## san 余 11F census（首次落账）

sanitizer-names 2＋sanitizer-parseHTML 2＋sanitizer-svg-animate 1〔SMIL 动画引擎缺口既有挂账，页可达上限 21/22〕＋sanitizer-boolean-defaults 2＋sethtml-tree-construction 2＋sanitizer-inert-document 2＝11F。

## fmt 与残相挂账

`cargo fmt --all -- --check`：`crates/dom` 零 diff（本轮编辑区零新增；15 区既有漂移挂账 sweep 专刀不变）。

残相（probe7 观察面，**corpus 断言域外**，无语料钉面不入刀）：

- handle 域 innerHTML 序列化对**非消费挂载** template 的可见性（dump `ih=<div></div>`——挂根 template 未入序列化产物；engine deep JSON 层 template 在 children，serializer/journal 面截断点未查）。
- `String(shadowRoot)` 形态 `[object HTMLDivElement]`（SR 代理无独立接口 toString 形；`mode`/属性读面正确，仅 inspect 字符串形态差异）。

census：+7 → **84,386，距 DC-3 校准线 ≥94,093＝9,707**。
