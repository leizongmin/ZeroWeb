# 刀 k510：domxpath 残池 10F 三脸全收（2026-12-22）

基线：k507 census `judge/testharness-domxpath.fail.new` 10F（k478→k507 稳定预存脸）。
终态：solo 门（domxpath 全域 34 页 ×3 语境，ZW_TIMEOUT_MULTIPLIER=3）**P=1166 F=0 T=0，
GONE-F=10 NEW-F=0**；邻域门 xml 48/13/0（NEW=0 GONE=0 恒等）、domparsing 3474/22/2
（NEW=0 GONE=0 恒等）。页集恒等 34=34（comm 零差异），P 基线 1156→1166（Δ=+10＝三脸）。
判读 bin=8299cf5cbb0cf11e5f63061f35dab2bc（solo/neighbor 双门 stamp 恒等绑定）。

## 三脸根因链（四层闭环）

- **脸 1（6F）** `evaluate-non-node-set-result-type.html`：scalar 表达式请求 node-set
  结果型（4-9）应抛 TypeError。根因 `_xpathEvaluateFull`（part06.js）无类型门，静默返
  0 长快照。现行浏览器行为＝TypeError（XPath 1.0 TYPE_ERR 已被 WebIDL 化弃用）。
- **脸 2（3F）** `fns-name-related.html`：四层根因——
  1. tokenizer（part02.js `_zwXmlParseDoc`）前缀元素 ns 只继承默认 xmlns，xmlns:pfx
     声明不消费 → 元素 ns null；
  2. converter（part03.js `_zwK363XmlToMEl`）`snap.tag = xn.localName` 把 qualified
     name 剥落 → tagName "beta"（name() 脸）；
  3. attr 合成（part06.js `_zxAttrNodes`）ns 推断只有 HTML 固定表（xlink/xml/xmlns），
     XML 前缀查空 → attr ns ''（namespace-uri(@*) 脸）；r4 探针定位第 4 层：
  4. fn 库 `namespace-uri` case `nt !== 1` 一刀切——属性节点（nt=2）有 expanded-name
     （spec XPath 1.0 §4.3 / data model §4.1），被误杀直接返空。walk 上溯修复落位后
     引擎产 attr node nsURI 已正确（探针 ATTRNODE 实证 http://example.com/gamma），
     fn 层最后米丢弃。
  修复追加：tokenizer in-scope 集含元素**自身** start tag 声明（REC-xml-names
  #scoping——`<p:e xmlns:p="u"/>` 自声明先命中；缺此步在 domparsing XMLSerializer
  「drops element prefix」子测显影为 NEW-F=1，r3 补修收回）。
- **脸 3（1F）** `absolute-location-path-attribute-context.html`：detached attribute
  （ownerElement=null）上下文 `/` 须选空集。根因 `_zxEvalPath` abs 起点 `_zxRootOf`
  对 detached attr 自返 → `/` 选 [attr] 本身。

## 刀面（五处，三文件）

- part02.js：`_zwXmlParseDoc` 开标签前缀元素 in-scope 解析（祖先链上溯＋自身 attrs
  先命中＋'xml' 预声明）；无前缀分支语义零变化。
- part03.js：`_zwK363XmlToMEl` snap.tag＝qualified name、snap.local＝prefix-stripped；
  `_zwMEl` 工厂可选 `snap.local`（缺省回落 tag＝既有调用面零变化）。
- part06.js：脸1 类型门（ANY_TYPE 归一后）；脸3 abs 起点 detached attr 空集门；
  `_zxAttrNodes` in-scope 上溯（_attrs map＋attributes 数组双形兼容——k363 seed 树
  MEl 无 _attrs）；`namespace-uri` fn 门 `nt !== 1 && nt !== 2`。

## 判读与回归证据

- r4/r5 探针（zz-k510-probe.html，临时页已删）：face1 六型全 THROW TypeError、face3
  DETACHED-/ LEN=0、face2 同页手写 walk 命中 xmlns:gamma 绑定而引擎返空 → fn 层根因
  定谳；重建后 ATTRNODE nsURI 正确＋XPATH 返回正确值。
- 邻域回归 r2：tokenizer 自身声明修复前 domparsing XMLSerializer 「drops element
  prefix」NEW-F=1（got `xmlns=""` ＝元素 ns null 显影），补自身声明后收回（P 3473→
  3474）。
- 防假绿核验：GONE 集逐条比对＝10 预存名；页集恒等 comm 零差异（防页集缩水假 GONE）；
  两门判读绑定同一 bin md5（stamp 双行 bin＋刀面 concat 恒等）。
- 事件记录：门3 静窗闸三次拦截对席负载（k509 armA build、k508 质量门/多轮 build、
  ZeroWeb-2 k90b0 css 短页循环）——过滤器按 cmdline 特征补 wptfyi-css 排除后放行。

## 遗留

- XPath 1.0 namespace 轴仍为空集近似（FIXME 挂账，语料无钉，非本刀范围）。
- k512 席已登记 part06 XPath 域 hunk 域不相交侦察（NOTICE-k512）。
