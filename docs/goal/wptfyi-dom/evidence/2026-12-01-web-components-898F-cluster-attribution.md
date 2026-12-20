# web-components 898F 簇归因（2026-12-01，离线分析·未动工作树）

样本：/tmp/k109full-leg-web-components.log（17,562P/898F/20T，pin 31597693）。

## 簇分解（归因到 shim 缺口域，按可修单一生成面排序）

### A. ElementInternals 域整域缺席 ≈ 110F

`ElementInternals` 在全部 33 个 shim 分片 **grep 零命中**——`element.attachInternals()` 无实现。覆盖：setFormValue 55F＋ElementInternals-validation 14F（willValidate/validity.customError/setValidity）＋state-css-selector 10F（`:state()` 伪类依赖 setState）＋form-associated 其余散页。

刀面：attachInternals 工厂（form-associated 检查＋NotSupportedError 重复调用面）＋setFormValue/setValidity/validation 面＋labels/`state` 伪类接线。spec: https://html.spec.whatwg.org/multipage/custom-elements.html#the-elementinternals-interface

### B. AriaMixin IDL CEReactions 56F

AriaMixin-string-attributes 40F＋element-attributes 16F。verbatim 消息全部是「must enqueue an attributeChanged reaction when adding/replacing …」——反射本身在 part01.js:2585 映射表已实现，**缺口是 IDL setter 不走 CEReactions reaction 队列**。testReflectAttribute 断言队列收到 attributeChanged reaction（custom-elements/reactions/resources/reactions.js harness）。

刀面：aria* setter（part01 aria 映射表消费点）接入与 setAttribute 同路径的 reaction enqueue。单一生成面，56F 一刀清。

### C. CEReactions 反应面缺口（各 mutation API）≈ 70F

throw-on-dynamic-markup-insertion-counter 11+11F（document.write/writeln 期间 enqueue＋counter throw）、reactions/Document 12F、reactions/DOMTokenList 12F、reactions/HTMLTableElement 10F、CSSStyleDeclaration-setProperty 2F、HTMLElement-translate 等。形态：各 mutation API 改 DOM 时 attributeChanged/connected/disconnected reaction 未 enqueue。

刀面：按 API 逐个接 reaction 队列（Document.write 族、DOMTokenList add/remove、Table caption/tHead 等结构 mutator、CSSStyleDeclaration setProperty important 面同 spec 条款）。

### D. 构造/注册面 ≈ 90F

- Document-createElement 25F：customized builtins（`is` 值）实例化
- upgrading 20F：升级时序（enqueue→upgrade 面序）
- builtin-coverage 18F：HTML 各接口 `Operator 'new' should instantiate a customized built-in element`（h5: `hN: Operator 'new' …`）
- htmlconstructor newtarget 10+10F、HTMLElement-constructor 10F：构造栈 AlreadyConstructedMarker TypeError 面＋new.target 检查

### E. `:defined` 伪类 33F

pseudo-class-defined 19F＋customized-builtins 14F——CSS 选择器 `:defined` 匹配面（匹配器域，非 shim 域——matches/querySelector 判定处）。

### F. scoped registries 41F

registries/scoped-custom-element-registry-* 18F＋Document-importNode 13F＋scoped-registry-append 10F——ShadowRoot 级 customElementRegistry（attachShadow({registry})／define 定位域）。

### G. shadow tree ownerDocument 语义 32F

shadow-dom/untriaged/upper-boundary-encapsulation ownerdocument-002 18F＋dom-tree-accessors-001 14F——「ownerDocument property of any elements in a shadow tree should match the document of the shadow host」。shim 侧 shadow tree 节点 ownerDocument 指针面。

### H. 零散 ≈ 60F

reflect-html-for.tentative 38F（template content 反射判据，待读判据体定形态）、declarative shadow DOM（shadowrootadoptedstylesheets/重复 shadowroot keep-first）、template node document、XHTML parsing 面。

## 推进序建议

B（56F 单面一刀）→ A（ElementInternals 域 110F 大刀）→ C（reaction 面 ~70F）→ E/G（选择器/ownerDocument 判定域协作面）→ D/F/H。
