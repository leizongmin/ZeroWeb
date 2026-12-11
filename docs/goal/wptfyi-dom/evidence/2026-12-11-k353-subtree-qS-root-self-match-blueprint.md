# k353 刀蓝图：元素子树 querySelector 根自命中清空缺陷（attribute/class-change 页 13F）

日期：2026-12-11 ｜ 刀面：`crates/engine/src/js_dom_bridge/selector_match.rs`（单函数 `query_match_in_subtree_doc`）＋本地单测 `js_dom_bridge_tests/part01.rs`
判读 bin：`zwpt-K353`（/tmp/k353-work/，基线 = 冻结 `zwpt-K352` md5 `ae1fe601`，dom 全腿 /tmp/k353-work/dom-baseline-K352.log）

## 起点（twin a038ec7bf 定形 + 本轮探针定谳）

目标两页（k352 bin 实测）：

- `dom/nodes/ParentNode-querySelector-attribute-change.html`：7F——id 组 initial
  （`div.querySelector("[id]")` 恒 null）＋六属性组 initial not（`:not([attr])` 恒 null）。
- `dom/nodes/ParentNode-querySelector-class-change.html`：6F——同 `:not` 形。

## 根因（单机制：root 自命中被 descendants-only 过滤清空，无后续回落）

`query_match_in_subtree_doc`（selector_match.rs）链路：`doc.query_selector(root, sel)`
——dom crate 该入口**含 root 候选**——随后 `.filter(|n| *n != root)` 剔除调用元素
自身（spec descendants-only）。当调用元素自身即引擎首命中时（`[id]` 对 id 容器、
`:not([class])` 对无 class 容器——div 包装元素无该属性即匹配否定谓词），单查
唯一返回值被过滤清空，函数降级返空串 → 页面 null。

四通道 bisect（zz-k353-probe2，K352 bin）：

| 通道 | `[id]` | `:not([class])` |
|---|---|---|
| 页面 `d.querySelector` | null | null |
| host `__zw_query_match_sub("#d1", …)` | `""` | `""` |
| host `__zw_query_match(…)`（文档级） | `"#log"` | `"html"` |
| host `__zw_query_all_sub("#d1", …)` | 3 命中 | 2 命中 |

文档级与全查两通道同引擎同 parse 全绿 → 缺陷唯一落点 = 子树首查函数本体。
`dom_bindings` native 臂（element.rs `native_element_query_selector_invoke`）已用
`query_selector_all` + find 首个非 root 的正确形（注释明言「比 polyfill 更正确」）
——shim 接线面保持旧形即缺陷面。

## 修法（单函数三臂）

1. `None` → 空串（全 miss 快路径，单查成本不变）。
2. `Some(n) if n != root` → 现行为（首命中非 root，单查成本不变）。
3. `Some(root)` → 降级 `query_selector_all` 取首个非 root 命中（树序同源，
   与 qSA 通道语义对齐；仅此窗付全查成本）。

测试：`js_dom_bridge_tests/part01.rs` 新增
`test_query_in_subtree_root_self_match_fallback`（root 自命中→首个后代命中 /
否定谓词形 / 后代无命中仍空串三钉）；语料两页即常驻 WPT 回归面。

## 回归面

- 快路径两臂（root 不匹配 / 全 miss）行为逐位不变——querySelector 热面零扰动。
- 第三臂只把「空串」翻成「首个后代命中」：spec 恒前者错后者对，页面侧依赖旧
  空串行为的消费面不存在（旧行为 = 缺陷本身）。
- 文档级 `__zw_query_match`、qSA 通道、matches/closest 均不触本函数。

## 判读计划

基线先行（K352 bin dom 全腿，探针 sweep 后发射，corpus-zz-count=0 记档）→
修刀 → `zwpt-K353` 构建（树冻结 md5 selector_match.rs + dirty=3 记档）→ 探针
solo 复验（probe1 p1/p4/p5 翻绿、probe2 hostSub 翻 `"#s1"`）→ 探针 sweep →
dom 全腿 vs 基线 judge（页级 P/F 多重集差分）：期望 changed 恰两目标页
（7F+6F → 0F，dP=+13 dF=−13）、regression_rows=0。

## 判读收账（待腿完跑落账）

### v2 腿判读（dom 全腿 vs 同一 K352 基线，2026-12-11 22:33 完跑）

`zwpt-K353v2` testharness-dom 全腿 rc=1（惯常）P=60448/F=136/T=6；基线
P=60444/F=142/T=6。judge（judge_k353.py，页级 (page,P/F) 多重集差分）：

- changed=3/460：目标页 FLIP `attribute-change 0P/7F → 6P/1F`（+6P/−6F，恰合
  推演）；Range-mutations 双页 −18P/+16P（dataChange/replaceData）——双页合计
  1854P+2T → 1852P+2T，Fail 集恒等（零 F）、Timeout 常数，已知 ±150 截断抖动
  噪声族（净 −2P 即总 dP=+4 与 +6 的差源）。
- regression_rows=1（judge 原始）→ 真实回归 0（唯一 REG 行即上述抖动行）。
- class-change 未入 diff（0P/6F 不变，层3 待 v3）。

## 中间证据（v2 solo 页，2026-12-11 22:20，bin zwpt-K353v2）

层1+层2 效果与推演逐位一致（v2-summary.log）：

- `zz-k353-probe.html`：P=12 F=0（v1 后已 12/12，层1 根自命中回落保持绿）。
- `ParentNode-querySelector-attribute-change.html`：**0P/7F → 6P/1F**——七组
  initial 两断言全绿（层1），六属性组 change-attribute 翻绿（层2 子树
  attr_fresh 重放）；残 1F = id 组「change attribute not」（`div.querySelector(':not([id])')`
  removeAttribute('id') 后期望 null 仍返旧自命中——id 排除重放（s81 身份权威
  雷区）＋`:not` 参数属性不进 k39/s81 顶层扫描，两补偿门对 `:not([id])` 无力。
  留 k354，需 :not-arg 属性 pull-in 扩展）。
- `ParentNode-querySelector-class-change.html`：0P/6F 不变——六 test 全为
  `document.querySelector('.a'/'g.a'/'svg g.a'/'.one'/'span.one'/'div span.one')`
  **文档级通道**，同 turn setAttribute('class', …) 替换后 host 仍 stale 命中
  旧类元素（页日志「expected null but got Element node … class="b"」——proxy
  lw 读已见新值）。层2 的子树 attr_fresh 不覆盖文档级 qS 视图（with_query_view_doc
  只重放结构级 mutation），`.class` token 亦无 s81/k39 门 → 引出层3。

## 层3：文档级 qS `.class` token lw 复验门（k39 同族推广）

k39 注记钩子：「class/tag 的同窗漂移面无语料钉，泛化待证据」——class-change 页
即该证据。修法（part05.js + part06.js）：

- `_zwHostClassConstraint(q)`：镜像 `_zwHostAttrConstraint`——轻量预门
  `indexOf('.')`、`_splitSelectorListOf` 单 complex、`_splitComplex` 末位复合段、
  `_parseCompoundOf` 取 `c.classes`；伪类段整段消费（`:not(.x)` 参数不进
  classes）→ 否定谓词不误剔；解析 null（列表/unsupported/无 `.`）＝host 行为
  保持。
- `_zwClassConViolated(px, classes)`：包装 proxy `getAttribute('class')`（lw
  真值层，k39 同源读链）＋ R100 handle-only 锚回同款；class 属性缺/null 亦
  violated；token 分词 `_zwSplitClassList`（R124 ASCII whitespace 同源）。
- part06 document.querySelector k39 门后同形接线：`hit` 不满足 class 约束 →
  hit = null（不重搜；class-change 页六 fixture 单命中形，null 即 spec 结果）。

边界：tag token 不在本刀（同窗漂移面仍无语料钉）；qSA/matches 不接（本页不触；
k39 同口径只钉 document.querySelector）。拼接 shim 卷 node --check 通过。

预期：v3 solo class-change 6P/0F、attribute-change 6P/1F 不变、probe1 12/12；
dom 全腿 vs 同一 K352 基线 changed 恰两目标页 +12P/−12F、regression_rows=0。

### v3 实测与残面定谳（probe3，2026-12-11 22:49-22:52）

v3 solo：probe1 12/12 ✓、attribute-change 6P/1F 不变 ✓、class-change **4P/2F**
——残 `svg compound/complex class` 两 test，失败形状反转为 **initial** 断言
（expected Element node `<g class="a">` got null）。html 三 test 与 svg simple
全绿。

probe3（zz-k353-probe3，svg `setAttributeNS(null,class)` 循环 bisect）：

- s0 initial：页面 proxy 读 'a'、qS('g.a') 命中且 `=== g`（identity 同 sel 域）✓
- s1 写 'b'：页面 proxy 读 'b' ✓、qS('g.a') null（gate violated 正确）、qS('g')
  仍命中（host hit 在 → null 确系门拒）✓
- s2 restore 写 'a'：页面 proxy 读 **'b'（写丢失！）** → 残面定位

**根因反转**：残 2F 非门缺陷——门读值与页面可见真值一致（均 'b'），violated
判定忠实；真缺陷在上游 **`setAttributeNS(null, …)` 第二次写不落页面可见读链**
（首写 s1 可见、次写 s2 丢失；plain `setAttribute` 双写对照全绿）。class-change
页 svg compound/complex 的 initial 失败 = cleanup 写丢失后 lw='b'、gate 对
host stale hit（视图 'a'）忠实拒。该写路径缺陷先于 k353 潜伏（v1/v2 无门时
页面 getAttribute 已说谎，唯页内无断言直读故未显影），留 k354（probe3 即其
定形证据）。

## v3 腿判读（dom 全腿 vs 同一 K352 基线，2026-12-11 22:48 完跑）

`zwpt-K353v3` rc=1（惯常）P=60685/F=132/T=6。judge：dP=+241 dF=−10、
changed=4/460、**regression_rows=0**：

- 目标两页 FLIP：class-change 0P/6F→4P/2F（+4/−4）、attribute-change
  0P/7F→6P/1F（+6/−6）——合计 +10P/−10F。
- Range-mutations 双页 +96P/+135P（927→1023/1062，0F 恒等、Timeout 常数）
  ——同族 ±150 截断抖动（本腿向上摆；基线腿自身 927/927），非回归。

## 层4：setAttributeNS 写侧根修（part04，孪生 writer 席 authored、本席采纳，v4）

probe3 定谳后孪生 writer 席（NOTICE 22:52 计划、chain 1400825）落写侧根修：
part04.js R122 NS 写臂 host 写门 `_r122Added && _r122IsFirst` 收窄为
`_r122IsFirst`——`_zwAttrInstUpsert` 对原位更新返 false，`_r122Added` 使
「替换既有属性」（markup 已有该 attr 后的所有 NS 写）不落 host → host/lw
视图滞留旧值、实例层已新（getAttribute host-first 读回旧值）＝probe3 s2 写
丢失的根修；普通 setAttribute host 写无条件，NS 臂对齐同语义；多实例
（isFirst=false）维持不写（扁平存储既有限定）。冻结树 v4（tree-frozen-v4.md5）
= 本席五文件字节（selector_match/callbacks/part01/part05/part06 与 96110cece
同 blob）＋ part04 `eb14a764`。

v4（bin `zwpt-K353v4` md5 `931fa5f1`）solo 亲核（v4-summary.log，22:49）：
probe3 **2/2 PASS**（svg setAttributeNS 循环含 restore 全绿）、attribute-change
6P/1F 不变、**class-change 6P/0F**（svg 三案含 initial 全绿——残面清零）。
dom 全腿 + tt 保险腿（writer 链发射，本席按 NOTICE 协议判读不重发）vs 同一
K352 基线：

- **dom（22:49:32→23:02:19，P=60425/F=131/T=6）**：目标两页 COMPLETE
  （class-change 6P/0F、attribute-change 6P/1F）＋Range 抖动族（−36/+6）＋
  **真回归 1 行**：`dom/nodes/attributes.html` 67P/0F→66P/1F——「Setting the
  same attribute with another prefix should not change the prefix」expected 1
  got 2。
- **tt（→23:10:38，2963P/19F/16T）**：页级差分 **changed=0/180、
  regression_rows=0 全恒等**——写门放宽 tt 中性。

### F2：NS 写原位更新 host 指向既有 qname（v4 REG 根修）

v4 REG 根因：`_zwAttrInstUpsert` 按 (ns,local) 原位更新保**既有 qname**（spec
「set an attribute value」步骤 namespace+localName 定位、qualified name 不变
——WPT 断言即前缀稳定），但门放行后 host 写仍带 **incoming qn**（`y:alink`）
→ host 扁平存储 x:alink+y:alink 双拼共存 → attributes.length 2≠1。

F2 修法（part04 同 hunk，三席收敛同形——rally 轮席 1437867 独立提出与本席
23:09 落盘一字等价）：捕获 upsert 返回；原位更新（返 false）时查
`_zwAttrInstances` 首个 (ns,local) 匹配实例，host 写指向 `_r122HostQn`（既有
实例 qname，前缀稳定、值落位）；新增（返 true）写 incoming qn 与既有语义逐
字节一致。门本身不改。

v5（bin `zwpt-K353v5` md5 `c382a00a`）solo 亲核（23:11）：probe3 2/2、
**attributes.html 67P/0F（REG 翻转）**、attribute-change 6P/1F、class-change
6P/0F——四页全绿。

v5 腿判读（writer 1404081 独立复判＝verifier 23:36 判读同形，双席确认）：

- **dom（23:11:29→23:24:57，P=60678/F=130/T=6）vs K352 冻结基线**：dP=+234
  dF=−12 changed=4/460 **regression_rows=0**——class-change 0P/6F→6P/0F、
  attribute-change 0P/7F→6P/1F（恰 k354 残面）、attributes.html **不在
  changed 集**（67P/0F 恢复＝F2 REG 消解）；Range-mutations 双页 +109/+113P
  F/T 集恒等（抖动族正摆，非回归）。
- **tt（23:24:57→23:33:31，P=2963/F=19/T=16）vs k352 tt 基线**：changed=
  0/180 全恒等。v4 tt 亦恒等（写门放宽对 tt 中性）。

收尾归属：层4 提交 `6e0fb413d`（23:38:53）由 verifier 1302944 落库后席位终
止；docs 批次（本蓝图收账行＋master.md 头条＋writer10 探针恢复档）由
writer 1404081 按 23:38 收敛令回收补完。残面挂 k354：id 组 change-attribute
-not（`:not([id])` 参数属性 pull-in，触 s81 身份权威雷区，须 matcher 级机
制）；part15 C 族 mid-chunk 位移矩阵 ~44F（k352 残面）。
