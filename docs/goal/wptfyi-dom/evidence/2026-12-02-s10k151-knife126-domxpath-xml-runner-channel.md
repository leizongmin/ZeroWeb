# s10k151 刀126：domxpath xml_xpath_runner 整页 Timeout 解除（126P/0F/1T → 1,150P/0F/0T，census +1,025）

日期：2026-12-02（本 clone /home/lei/work/ZeroWeb-3，evidence 目录 .md 留本地不入库）

## 定谳链（探针五步，页全部跑后已删）

- **池定位**：summary-chrome.json 池地图最大单页杠杆＝domxpath/xml_xpath_runner.html
  （Chrome 1,024P；我方整页 Timeout，census 计 0）。数据文件 xml_xpath_tests.xml
  本地在库（2.3MB，1,025 个 `<test>` 元素）。
- **探针1（zz-k126-xhr-probe）**：XHR status 200 断言过、`responseXML` null——
  runner 静态回退 MIME 表（`wpt_static_resource_headers`）无 `.xml` 映射 → 响应
  无 content-type → shim responseXML 门（spec 无 MIME 不猜）恒 null → 真页
  onload `xhr.responseXML.documentElement` 抛异常 → 0 test 注册 → 整页 Timeout。
- **探针2（root tag）**：补 `.xml → text/xml` 后 root tag=tree——
  `_zwXmlParseDoc` 注释跳过用 `indexOf('>')`，本文件头注释含 `<xpath>`/`<tree>`
  文本 → `<tree>` 被当开标签压栈整树嵌错（XML 1.0 §2.5 注释止于 `-->`）。
- **探针3（chain）**：`document.implementation.createDocument` 已有（真 detached
  Document）；`_zwXmlNode` 缺 `firstElementChild`（真页 adopt 臂必需）→ 补。
- **探针4（graded basics）**：`//mu`=2、`/mu`=1、`//rho`=3 过＝XPath 引擎对
  `_zwXmlNode` 树节点模型通；`@xml:id` 前缀属性谓词 0 匹配＝`_zwXmlNode` 缺
  `hasAttribute`/`getAttributeNames`（`_zxAttrNodes` 属性轴枚举异常被吞空 → 一切
  `@` 测试 0 命中）→ 补两方法。
- **探针5（step）**：真页 test 体逐步定谳 `new_doc.getElementsByTagNameNS('','rho')`
  抛 Illegal invocation——纯 JS detached doc 原型链 native Document 方法 `this`
  非原生柄 → part06 `createDocument` 接本树平扫 JS 实现（含 WebIDL 双必参
  TypeError 门）。

## 刀面（3 文件 +71/−1）

- tests/wpt-runner/src/testharness.rs：`wpt_static_resource_headers` 补
  `.xml → text/xml`（上游 wptserve mime.types 同款）。
- crates/engine/src/js_dom_shim/part02.js：①`_zwXmlParseDoc` 注释按 `-->` 定界；
  ②`_zwXmlNode.prototype` 补 `firstElementChild`（ParentNode 成员）＋
  `hasAttribute`/`getAttributeNames`（Element 属性 API 最小面）。
- crates/engine/src/js_dom_shim/part06.js：`createDocument` 产物接
  `getElementsByTagNameNS` 本树平扫（`*` 通配、`''` ns 归一 null；WebIDL 必参
  TypeError 门——dom/idlharness「too few arguments must throw TypeError」断言面，
  首版无门 REG 一例即修）。

## 验证链（判读 bin target/release/zero-wpt-runner md5 `19bd81fb5e17933182d0283accd7e0d0`）

- domxpath 全量腿 ×3（battery2，bin 头行断言）：**1,150P/0F/0T** 三跑逐字节恒等
  ＝确定性；对 k118 锚（126P/0F/1T）python 集合 comm：removed=1（Timeout 行）、
  added=1,024（全页 Pass）＝**+1,024 干净**。
- dom 腿：**60,229P/8F/3T** vs 锚 60,304P/8F/3T——python 集合 comm removed=75
  全在 Range-mutations 双 T 页（截断抖动本轮负向，已知噪声不入 census），
  非 T 页 REG=0，F/T 集逐键恒等＝零回归（battery1 首版 idlharness gEBTNS
  必参 REG 一例，补门后 battery2 清零）。
- domparsing 腿：**1,429P/116F/1T** vs 锚 1,428P/117F/1T——唯一差=
  createContextualFragment-xhtml.xhtml「stray html head/body stripped」F→P
  ＝注释修副收益（+1，计入 census）。
- fmt --all --check 过；clippy -p zero-wpt-runner --tests 过。

## census

刀125 基 89,823P ＋ domxpath +1,024 ＋ domparsing +1 ＝ **90,848P，
距 DC-3 校准线 ≥94,093 余 3,245**。

## 日志锚

- /tmp/k126b2-leg-domxpath{1,2,3}.log（权威三跑）
- /tmp/k126b2-leg-dom.log、/tmp/k126b2-leg-domparsing.log（B 腿）
- /tmp/k118-leg-{domxpath,dom,domparsing}.log（A 锚）
- /tmp/k126-battery2-run.log（发射头行 bin md5 断言）

## 挂账

- 剩余缺口主簇（池地图）：sanitizer-javascript-url.html 783 vs 我方 42、
  domparsing stream/positional 族（~1,986）、TT set-attributes 族（~1,000）、
  webidl 语料导入（786）、dom 变体面（~75）、xml 导入（55）。
- domxpath 剩余页全绿（126→1,150 无余 F）。
- 沿承：percentage-height/line-height iframe 绑定形态（78F）、excluded-properties
  反向面（CSS 域）、registries 17F、fold vs 实测 5,393 口径分裂专项。
