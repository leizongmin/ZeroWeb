# 刀k225：FormData ctor FACE 值臂——独立枚举臂接 `_formControls` 第三源＋k223 值臂同构

刀面 bin `eaf8168cee39b46d919cd937adcf6b17`（k224 bin `85bc0cf2e21f33f4d66a0382a3ff74d6` 基线上
仅 part02.js 两臂；knife 特征串 grep：`_st225`=4／`刀k225`=2）。k224 残面移交首项（FormData ctor
FACE 值臂）收口，设计预期 census 中性（无语料钉面翻绿）——实际电池 **GONE=4**（跨页时序族收益，
见电池判读），另收行为正确性：disabled/cleared/无状态三假绿转为「按正确机制保绿」。

## 根因链（k224 probe b 残留定谳＋本轮基线红探针）

probe zz-k224-b（k224 bin `85bc0cf2`）：IAH 页面链 elementsLen=2（`_formControls` CE 臂已见 hydrated
孪生）而 `fd=""` 恒——FormData ctor 枚举与 `_formControls` 是**分离面**。本轮基线红探针 zz-k225-a
（k224 bin）四臂精确定位：

- **t1 FAIL**：trap world（createElement form＋innerHTML）enabled FACE＋input 混合表单——`fd.get('a')`
  null（FACE 缺席）、`fd.get('b')='bv'`（内建在）＝ctor 枚举选择器 `'input, select, textarea,
  button'` 对 custom tag 恒失明。
- **t4 FAIL**：IAH world（populateForm→gEBN 域引擎 wrapper form）hydrated 孪生同样缺席＝双 query
  源（doc 级＋form 子树级）都不含 FACE。
- t2/t3 基线绿＝假绿（disabled/cleared-state FACE 是「根本不枚举」而非「枚举后按门排除」）。

## 修复面（part02.js 一文件两臂）

- **枚举第三源**（两 query 源后）：`_formControls(form.__zwSelector, form.__zwHandle)` 结果按
  `_zwCeIsFace117` 过滤入 `fields`（`_fdPush(_fdCe, true)`）——owner 门＋升级章＋文档序稳定化由
  `_formControls` 自带；仅 FACE 入列＝内建控件零重复（选择器双源已覆盖，键去重 s123 顶替约定不动）；
  `fromFormSubtree=true` 免 closest 复验（s123 ②源同约定）。
- **FACE 值臂**（值循环内、内建 tag 分支前，同构 part04 submit funnel k223 臂）：全态 disabled 门
  （`_zwCeFaceDisabledState117`）排除→`_ceFormStateVals` 状态：string 需 name；File/Blob filename
  覆盖优先（setFormValue(v, name)）；FormData 状态逐条目展开（条目自带 name）；已清除
  （setFormValue(nullish)→WeakMap delete）或未设置→不贡献。
  https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#constructing-entry-list

## 验证

- **基线红**（k224 bin `85bc0cf2`，probe zz-k225-a）：t1/t4 FAIL，t2/t3 PASS（假绿形）。
- **修后绿**（bin `eaf8168c`）：probe 四臂全 Pass。
- **钉面零漂 ×4**：form-disabled-callback **10P/0F rc=0**（含 'A disabled form-associated custom
  element should not provide an entry' 钉面＝disabled 门保绿）；ElementInternals-setFormValue-nullish
  **2P/0F rc=0**（setFormValue(null/undefined) 清态钉面）；ElementInternals-setFormValue **55P/0F
  rc=0**；ElementInternals-submit-behavior.tentative **整页 Timeout 形不变**（loaded:false/0 tests
  报告，pre-existing，非本刀域）。
- **电池双轮**（launcher `/tmp/k225-battery-launch.sh` flock 单例＋逐轮 bin md5 内嵌断言
  eaf8168c，TIME_LIMIT=1800；s1 09:43:13Z–09:53:36Z、s2 09:53:36Z–10:03:19Z EXIT=0；发射前
  探针页删净 corpus zz-grep=0；锚 k224-s2 nozz 271 键）：
  - **s1 17418P/257F/10T·267 键／s2 17279P/257F/10T·267 键**：**NEWIN=0 严格双轮**、T 10=10
    稳、s1↔s2 F∪T 键 comm 恒等（零漂）。
  - **GONE=4 双轮同键**＝declarative-shadow-dom-opt-in 四子测（DOMParser includeShadowRoots／
    document.write／iframe／iframe-no-sandbox）Fail→Pass。
  - **归因仲裁（s3 冻结 bin 电池语境重采样）**：/tmp/k224-final.bin（85bc0cf2，旧字节）10:17Z
    现时电池全量复跑＝17758P/**261F**/10T·**271 键**，与 k224-s2 锚 comm **0 差**（锚 bin 稳定
    旁证）且四键仍 Fail——时变环境假说出局，翻绿与新 bin 在电池语境**相关**。机制面：该页
    零 form 元素（grep `FormData|form` 零命中）＝ctor 刀码页内**不可达**，唯一切连通路径＝
    battery 单进程页序时序位移（FormData ctor 第三源改前序页耗时→本页 iframe/DOMParser/
    document.write 异步竞态落点变化）＝**跨页时序族收益**（k223 +11P env benefit／k224 proprefl
    同 bin 双轮翻侧同族先例），方向 Fail→Pass，采样旧 3/3 红（k224-s1/s2/s3）vs 新 2/2 绿。
  - P 总数浮动（17843→17418/17279，−425/−564）＝gethtml 截断带＋完成化方差（k223 −539 同带），
    F/T 键恒等不入判读。
- census：92,530+4 → **92,534，距 DC-3 校准线 ≥94,093＝1,559**（GONE 四键实 Pass 计入）。

## 残面 k226+ 候选排序（本刀兼核结论）

1. **ElementInternals-validation 2F**（'Custom control affects validation at the owner form' ＋
   'Custom control affects :valid :invalid for FORM and FIELDSET'，ElementInternals-validation.html
   :280/:326）＝owner form 约束校验聚合（form.checkValidity 聚合 FACE setValidity flags＋invalid
   事件派发）＋form/fieldset :valid :invalid 伪类联动——FACE 域动量延续，**k226 首选**。
2. **label-delegatesFocus 2F**（label-delegatesFocus.html）＝label[for] click 激活转发焦点→shadow
   delegatesFocus:true 委派首焦点后代＋shadowRoot.activeElement——shadow/focus 独立域。
3. **ElementInternals-target-element-is-held-strongly 1F**（低优，GC 可观测性环境受限）。
4. 其余（IAH beforebegin/afterend 位形 hydration／innerHTML setter 孪生同构／孪生 validity/
   disabled seen/proto 面／pending 窗连接面 FACE 首派／engine id 索引 tree-order-first）＝无语料
   钉面或结构性收口，维持挂账。

## 判读陷阱注记

- **假绿转真绿**：fdc test3／nullish 两页在基线（不枚举）与本刀（枚举＋门）下同为绿——battery
  GONE=0 不代表机制未变；判读依赖钉面 rc 与探针红绿相而非计数差。后续刀若动 `_zwCeFaceDisabledState117`
  门，这两页是首道回归哨。
- FormData ctor 消费面全量清点＝4 页（custom-elements/＋shadow-dom/ 域 grep `new FormData(`）：
  fdc（disabled 门）、nullish（清态）、submit-behavior.tentative（元素无 setFormValue 状态，且该页
  整页 Timeout pre-existing）、setFormValue（`new FormData()` 空构造＋FormData 状态臂在 funnel 面）。
  xhr/formdata 语料（testharness-html 域）无 FACE 元素＝零影响，不在本电池锚域。
