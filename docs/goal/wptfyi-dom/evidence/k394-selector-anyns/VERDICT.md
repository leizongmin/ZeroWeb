# 刀k394 VERDICT — selector `[*|attr]` any-namespace 属性选择器三臂（real-tree qSA＋k388 mock walker＋R2928 handle matcher）（2026-12-15 01:0x）

## 刀面（k392 收尾通报挂账「[*|href] selector 域」承接）

三臂同一语义（CSS Namespaces §attribute selectors——any-ns 按 local name 命中，限定名 `xlink:href` 的 local=href 命中；`ns|attr` 限定前缀形维持既有 unsupported/never-match 语义不扩面）：

1. `crates/dom/src/query.rs`＋`node.rs`（real-tree qSA 臂）：`AttributeSelector` 加 `any_ns: bool`（解析侧 `[*|` 前缀识别，两构造点）；`get_attribute_any_ns`/`has_attribute_any_ns` 分派（any_ns→attr `name.local` 比对经 `attr_name_effective`；false→既有 `get_attribute`/`has_attribute` 恒等路径＝零行为漂移证）。`[*|attr]` 旧解析名含 `*|` 字面量＝恒 miss 形，本刀后按 local 命中。
2. `part02.js` k388 mock 树 walker 两 matcher（`querySelector`/`querySelectorAll`）：`_zwK392AttrHit` helper，仅接管 `[*|…]` Exists 形（`null`＝非 attr 形不接管），attributes 枚举 `localName`（缺席回落 name 冒号后段）。
3. `part05.js` R2928 handle-world 匹配器（probe6 定谳的 setHTMLUnsafe div face 真身）：`_parseAttrInner` 接 `*|` 前缀（`anyNs` 旗）＋`_matchAttrOf` any-ns 枚举臂（Exists 与值运算符同路——local 命中后按 qualified name 回落既有运算符形）。

## 三臂归因谱（probe6 实证，修正前期「composite 走 k388」误判）

- setHTMLUnsafe div face → part04:16854 R158 守卫 wrapper → handle-based → **R2928**（本刀臂 3）。
- Document.parseHTMLUnsafe 产物 body face → k388 mock walker（本刀臂 2；writer 电池该 face 已绿＝k388 臂先落之效）。
- 真实文档 doc face → 刀176 主文档臂 → host `__zw_query_match` → real tree（本刀臂 1）。

## 判读绑定

- B bin `92b4c91d714d2a9358dc83f269ca2579`（build3.log rc=0 35.85s；嵌入符号 `_zwK392AttrHit`×3/`_k388ah`×5 grep 实证；chain 头部 echo 同值）。
- A 臂＝k391 committed 干净腿（`k391-san.log` 1998P/60F/T6），HEAD b21b68560＋worktree WIP（本刀 4 文件＋k392 席 part13 未提交态；电池发射 00:35:48，k392 席收口提交 35cacc04a 于其后落地＝B 臂不含其 bin，但其 part13 刀体字已在 00:29 build3 工树——92b4c91d 实含 part13+k394 双刀，见「归因分账」）。
- 电池链 `/tmp/k392-battery.sh`（md5 d16e0375）pid 2483994 detached 00:35:48→00:51:38，san→dp→tt 串行 guarded。
- 语料 zz sweep：zz-k392-probe.html 归档 `pages/`、zz-k393-probe.html（兄弟席）移 `/tmp/k392-corpus/` 未删——发射前双清，判读域零探针行。
- build3 后他席追加 WIP（part03.js/part16-interface-proto.js，mtime 00:48）**晚于 bin 构建（00:29）**＝不在判读域；本刀提交显式路径不含该二文件。

## 结果

| 腿 | A（k391 committed） | B（92b4c91d） | 判定 |
|---|---|---|---|
| san | 1998P/60F/T6 | 3341P/**50F**/T6 | GONE-F=10 恰 k392 预期脸集、**NEW-F=0**（k392 域残 1F `[*|href]` composite 本刀清账）、ΔP +1343 零残差、T 6=6 |
| dp | 3296P/171F/T2 | 3296P/171F/T2 | **cmp 逐位恒等** |
| tt | 2963P/19F/T71 | 2963P/19F/T71 | **cmp 逐位恒等** |

- san ΔP 闭合：1998＋1334（javascript-url 页真行——writer 域 1333P/1F，本刀 composite 子测翻绿 +1P）＋9（五页翻面 1+1+1+3+3）＝3341，零残差。
- javascript-url 页：solo（92b4c91d）**1334P/0F/0T** rc=0；四脸页全 0F（boolean-defaults 3P、config 72P、modifiers 22P、removeUnsafe 8P、default-config 1P）；svg-animate 1F＝k391 A 臂 Fail 逐字节恒等（SMIL begin 帧既知非本刀域）。
- **归因分账**：92b4c91d ＝ part13（k392 席刀体，工树继承）＋本刀三臂。对 k391 基线的 +1343P/−10F 为双刀联合净值；k392 席已对其 bin（e89d8b4f，−9F）独立判读并先收口（35cacc04a 计分 +1342）；本刀边际贡献＝−1F（composite）＋1P（同子测）＋real-tree any-ns 臂。**k394 计分按边际记 sanitizer-api +1**（直流域），避免双计。

## real-tree 臂 dom 语料 spot（arm 1 直接验证）

- `ParentNode-querySelectors-namespaces` 1P/0F、`Element-matches-namespaced-elements` 6P/0F（含 `*|` 用形页绿）。
- `ParentNode-querySelector-namespace-tagname-attribute` 3P/5F——逐条归因：①`coreProperties` 无前缀 tag、②`*|coreProperties` universal **tag** 前缀、③`cp|coreProperties` 应抛未抛、⑤`[xml|lang]` 应抛未抛＝**tag/throw 形族，本刀不动，既存失败**；④`[*|lang]` any-ns 属性形＝本刀臂 1 域内**仍 miss**（XML 文档属性 local 名提取或解析器差异，未深挖）——与①②③⑤同属 namespace-selector 完整面（tag universal-prefix＋specified-prefix throw＋XML 属性 local 语义），**挂账 k39x 候选**（5F 簇独立成刀，不扩本刀范围）。

## 挂账承接

- namespace-selector 完整面（上节 5F：无前缀 tag 匹配 XML 前缀元素、`*|tag`、`pfx|tag` throw、`[xml|lang]` throw、`[*|lang]` XML doc miss）＝k39x 候选，本刀 only-fix `[*|attr]` Exists/值形三臂。
- svg-animate 1F（SMIL begin 帧既知）、san 残簇（k392 VERDICT 承接清单不变）。
