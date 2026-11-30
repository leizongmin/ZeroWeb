# domxpath 簇归因（2026-12-01，离线分析·未动工作树）

样本：/tmp/k109full-leg-domxpath.log（26P/100F/1T，pin 31597693，HEAD 82b2bb6a9 bin dc0df882）。

## 根因（主簇 ~55F）

shim 求值器（part06.js:1705 起）是**路径子集**架构，非 XPath 1.0 表达式求值器。语料判据形态超出能力面：

- **二元运算符**：`'or' operator` 族——`(./span)[4] or ./br[2]`（booleans.html 7F：or/=/!=/</>/">="/"<=*" 全七种）
- **算术运算符**：`count((./span)[1]) + count(./br)`（numbers.html 5F：+ - * div mod）
- **带括号 FilterExpr**：`(./span)[4]`——`_xpathParsePath` 遇 `(` 开头 token 解析失败 → throw TypeError「not a valid XPath expression」
- **核心函数库缺席**：count/contains/id/lang/normalize-space/concat/substring*/starts-with/translate（fn-* 12 页 13F＋fn-id 8F＋fn-lang 7F）
- **显式结果类型求值**：helpers.js 三入口全走 `evaluate(expr, ctx, null, BOOLEAN_TYPE/NUMBER_TYPE/STRING_TYPE, null)`——现 `_xpathMakeResult` 对任意类型只回节点集快照＋首节点 string 近似；`booleanValue`=「节点集非空」而非「表达式求值结果经 boolean() 转换」。故即使表达式能解析，显式类型面仍错。

## 刀设计（XPath 1.0 表达式求值器，候选刀111'）

1. 词法+递归下降语法：OrExpr→AndExpr→EqualityExpr→RelationalExpr→AdditiveExpr→MultiplicativeExpr→UnaryExpr→UnionExpr→PathExpr→FilterExpr→PrimaryExpr（https://www.w3.org/TR/1999/REC-xpath-19991116/#NT-Expr）
2. 值域四类型 node-set/string/number/boolean＋类型转换（boolean(nodeset)=非空；string(nodeset)=首节点 string-value；number(string)=trim 后 parseFloat、非法 NaN）
3. 比较语义：节点集参与时 existential（任一对成立即真），≠/≠ 数值或字符串按类型提升序
4. 核心函数库 23 个（§4 core function library）＋ lang/id 特例
5. `_xpathMakeResult` 接线显式类型：求值按 resultType 收敛（NUMBER_TYPE 断言数值结果否则 throw；BOOLEAN_TYPE 返 boolean 转换；STRING_TYPE 同理；首序/任意节点类型仍走节点集）

预估收敛：booleans 7＋numbers 5＋fn-* 12 页 13F＋fn-id 8＋fn-lang 7＋text-html-* 12＋predicates/node-sets/tree-order/lexical ~6＋normalize-space 2 ≈ **55-60F**；对真实页面抓取/遗留代码能力面为实质能力升级（count/position/last/contains 为页内高频）。

## API 面残簇（候选刀112'，~26F）

- expression/evaluator-cross-realm＋different-document 24F：createExpression/createNSResolver 跨文档/跨 realm 复用（ExpressionImpl 需绑定编译不绑文档；getter 跨 realm 可见性——刀107'v 同族面）
- result-iterateNext 4F：iterateNext 在 DOM 修改后 throw INVALID_STATE_ERR（iterator invalidation 检测）；non-iterable 类型调 iterateNext 的 TypeError 面
- resolver 族 16F：NSResolver 回调接口（lookupNamespaceURI 传参面、非字符串返回值处理）
- 零散 3F：elements-are-parents-of-attributes（伪 Attr parentNode=ownerElement）、xpath-shadow-dom、evaluate-crash
