# 刀k226：FACE 有效性聚合双世界六臂——matches/checkValidity/提交激活三面

刀面 bin `5109b30c07f5c8493b9cdf8ecfe2e7c8`（k225 bin `eaf8168cee39b46d919cd937adcf6b17` 基线上
part03.js＋part04.js 六臂；knife 特征串 grep：`k226` 24 命中＋`_zwCeFaceInvalidIn226`/
`_zwCeFormOwnedBy226`（后者已随子树重构移除）二进制 grep 实证）。k226 候选首项
（ElementInternals-validation 2F）收口：**2F→0F**，census 92,534→**92,536**，距 DC-3 校准线
≥94,093＝1,557。

## 根因链（probe 十测序贯切分＋三段 dbg 定谳）

目标页 F1/F2（:280/:326）基线红：F1 `assert_false: expected false got true`（form.checkValidity
聚合盲）、F2 `assert_true: expected true got false`（伪类联动盲）。probe zz-k226-a 十测基线
红 t1/t4（control 伪类）/t5（form :invalid 翻转）/t6（fieldset :invalid 翻转）/t8/t9/t10
（form 级聚合＋invalid 事件），绿 t2/t3/t7（默认 valid 形）。

**第一段 dbg（trap 世界臂印记＝null）**：k226 首版只修 part04 trap dispatcher（matches 伪类臂
:7365＋form.checkValidity :8400＋k223 提交 funnel :16232）——探针零行为变化且臂内印记
`data-k226dbg`＝null＝**trap 臂根本不可达**。innerHTML 解析产物（querySelector 返回对象）的
matches 走 part03 `Element.prototype` plain 臂（:13968，k116 注记「proxy 元素不经此路径」的
对偶面），trap 臂仅 trap proxy 可达。

**第二段 dbg（M-world FACE 臂 hit、容器 inv=false）**：M-world matches 加 FACE 裸形臂后 t1 翻
绿、容器臂命中但登记表走查 inv=false——**孪生视图对象分裂**：`_ceFaceLiveEls117` 登记表成员与
`_ceValidityStore` WeakMap 键（attachInternals host＝页面对象）不同对象（k224 hydration 注记
「FACE registry 不注册孪生」同源），WeakMap.get 身份 miss。修复＝容器聚合改**容器自身
querySelectorAll('*') 子树枚举**（qSA 产物与调用方/键同视图恒等；登记表仅作空表零开销门）。

**第三段 dbg（funnel 印记＝null＋n=0）**：F1 第三计数（`input[type=submit].click()`）零派发且
trap funnel 臂印记不可见——**M-world 提交激活路径零校验**：part03 :31011 plain 臂直接派发
submit 事件（无交互校验步），trap funnel（`_zwRunFormSubmit` R57 臂）对解析产物点击不可达。

## 修复面（part03.js 四臂＋part04.js 三臂）

- **M-world matches FACE 裸形臂**（k223 `:disabled` 臂后）：`_zwCeIsFace117(this)` 门＋
  `_ceValidityStore` 公式（`!(st && st.has && (st.any || st.message !== ''))`，与
  ElementInternals checkValidity 同式）；store 随元素存活——remove 后 detached 查询仍翻
  （F2 step3 钉面）。
- **M-world matches 容器聚合裸形臂**：FIELDSET 任意后代形／FORM owner 形同式子树走查
  （HTML parser 不嵌套 form，子树内 FACE 的最近 FORM 祖先即容器——dom validation.rs
  `has_invalid_candidate_in` 两变体的 JS 态镜像）；无无效 FACE 后代落既有 funnel 静态面零变化。
- **M-world `form.checkValidity` FACE 第三源**（`_zwMElCheckValidity` FORM 臂）：子树枚举 FACE
  ＋公式判 invalid＋`host.dispatchEvent(invalid)`（cancelable 非冒泡，internals 同形）＋return
  false（该臂内建循环既有短路语义保持）。
- **M-world 提交激活校验门**（plain 激活 submit 臂）：novalidate（form）／formnovalidate
  （submitter）豁免→`form152.checkValidity()` 假即中止（不派 submit 事件）——spec 激活步 5.4
  交互校验先于 submit 派发（trap funnel R57 同语义）。FIXME 注记：本臂内建控件 invalid 派发
  仍缺（历史缺口，非本刀面——FACE 第三源自带派发）。
- **trap 世界同构三臂**（part04）：matches FIELDSET/FORM/custom-tag 臂（dispatcher :7365 域）、
  form.checkValidity/reportValidity FORM 分支第三源（R57 M1 域）、k223 提交 funnel FACE
  validity 臂（元素 `.validity` 走每元素库对 FACE 恒 valid——改公式求值）。trap 臂本轮无语料
  可达面（解析产物域），作为 createElement 产物域（fdc/setFormValue 页同域）正确性臂保留。
- 顶层 helper `_zwCeFaceInvalidIn226(container)`（子树枚举版；初版登记表＋owner 走查版及其
  `_zwCeSelEq226`/`_zwCeFormOwnedBy226` 伴生 helper 在 dbg 定谳后移除——rule 4 孤立面清零，
  grep `TEMP-K226-DBG|data-k226dbg|data-k226funnel`＝0）。

## 验证

- **基线红**（k225 bin）：probe 十测 t1/t4/t5/t6/t8/t9/t10 红；目标页 2F。
- **修后绿**（bin `5109b30c`）：probe zz-k226-a **10P/0F**；目标页 **14P/0F**（F1 全序列
  计数 1→2→3 与 F2 全序列 remove/重挂/清态全绿）。
- **钉面零漂 ×4**：form-disabled-callback **10P/0F**（disabled 门哨）；setFormValue-nullish
  **2P/0F**（清态哨）；setFormValue **55P/0F**（k225 同值；`FILTER=ElementInternals-setFormValue`
  前缀连匹配两页 55+2=57 为计数口径非漂移，页名 uniq 对账）；submit-behavior.tentative 整页
  Timeout pre-existing 形不变（非本刀域，k225 同注）。
- **电池双轮**（launcher `/tmp/k226-battery-launch.sh` flock 单例＋逐轮 bin md5 内嵌断言
  5109b30c，TIME_LIMIT=1800；s1 10:47:00Z–10:57:06Z EXIT=0、s2 10:57:06Z–11:07Z EXIT=0；
  发射前探针页删净 corpus zz-grep=0；锚 k225-s2 267 键 nozz）：
  - **s1 17130P/255F/10T·265 键／s2 16955P/255F/10T·265 键**：**GONE=2 双轮同键**＝
    ElementInternals-validation 两目标键（机制直证——probe＋钉面＋页 solo 三面同源），
    **NEWIN=0 严格双轮**（M-world 提交校验门零语料回归——此前零校验面收紧行为无翻红）、
    T 10=10 稳、s1↔s2 F∪T 键 comm 恒等（零漂）。
  - P 总数浮动（17130→16955，−175）＝gethtml 截断带（k225 −539/−564 同带），F/T 键恒等不入
    判读。并发背景：ZeroWeb-2 兄弟 clone 在飞 css-values/reftest 腿（CPU 争抢窗），双轮键
    恒等＝判读域稳，无需 s3 仲裁。
  - 腿 make rc=2＝存在 Fail 的常态退出码（255F>0），非腿崩（BATTERY-DONE＋键数自洽闭环）。
- census：92,534+2 → **92,536，距 DC-3 校准线 ≥94,093＝1,557**。

## 判读陷阱注记

- **双世界拓扑**（本轮最大勘界收获，详见 docs/learnings/）：innerHTML 解析产物的
  matches/checkValidity/提交激活三面走 part03 `Element.prototype` plain 臂族，trap dispatcher
  （part04 属性 getter 臂）仅 trap proxy 可达；FACE 状态 WeakMap（`_ceValidityStore`/
  `_ceFormStateVals`）键＝页面侧 plain 对象。修 FACE 域行为必须双世界同改（k223 `:disabled`
  臂先例同构）；「trap 臂印记页内 null」是 plain 域不可达的零成本判据。
- **登记表≠键域**：`_ceFaceLiveEls117` 成员可为孪生视图对象（k224 注记「registry 不注册孪生」
  的对偶——registry 成员非页面对象），WeakMap 身份敏感面一律走同视图子树枚举，登记表仅作
  「页内有 FACE 实例」的零开销门。
- **F1 计数三源**：invalidCount 1/2/3 分别来自 form.checkValidity/reportValidity（M-world
  FORM 臂）与 submit 激活（plain 激活校验门）——三面各自需要 FACE 臂，单一刀面不闭合。

## 残面 k227+ 候选排序（本刀兼核结论）

1. **label-delegatesFocus 2F**（label-delegatesFocus.html）＝label[for] click 激活转发焦点→
   shadow delegatesFocus:true 委派首焦点后代＋shadowRoot.activeElement——shadow/focus 独立域，
   FACE 域动量外的次候选（k225 排序保留）。
2. **IAH/孪生 validity 面移植**（k224 FIXME 承接）：`_zwCeHydrateEngineTwins117` 仅移植
   `_ceFormStateVals`，`_ceValidityStore` 不移植＝iAH 位形 trap funnel 提交校验仍盲
   （无语料钉面，挂账）。
3. **qSA `:invalid`/`:valid` 枚举 FACE 臂**（part06:8802 域）：枚举集仍内建四 tag——FACE host
   不入 qSA 结果集（F2 仅用 matches 不受影响；无语料钉面，挂账）。
4. **styling 通道 FACE 伪类**：style-system `:valid/:invalid` 匹配走 host validation.rs
   （JS store 不可见）＝CSS 声明形对 FACE host 恒 false——三通道一致性缺口（刀179 权威域
   扩展候选：桥表馈送 or JS 面；无语料钉面，挂账）。
5. **ElementInternals-target-element-is-held-strongly 1F**（低优，GC 可观测性环境受限）。
6. 其余（innerHTML setter 孪生同构／孪生 disabled seen/proto 面／pending 窗连接面 FACE 首派／
   engine id 索引 tree-order-first）＝维持挂账。
