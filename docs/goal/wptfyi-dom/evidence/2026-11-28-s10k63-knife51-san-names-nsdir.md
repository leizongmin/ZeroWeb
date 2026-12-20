# s10k63 刀51：san 残池 names 簇——sanitizer-names Namespaced #2/#5 清零

日期：2026-11-28。刀体 commit `6d8b97c0b`（发射号 `e56b461d0`，rebase 重放号变，part13 blob `fb4514baf` 恒等）（单文件 `crates/engine/src/js_dom_shim/part13-sanitizer.js`，+29/−19）。发射 bin `27f701764aa6`（提交域字节，链后 md5 复核恒等）。刀号：㊿（=50）已被 s10k62 占用，circled 整数集用满，本刀起十进制续编（**刀51**）。

## 刀位与基线

控制面挂账池：san 残池 11F 中 `sanitizer-names.html` Namespaced attributes **#2/#5**（锚 767P/11F/0T＝chain62 刀㊿ 收账态）。

corpus ground truth（10 案矩阵，模板 `template.setHTML`＋`template.content.firstElementChild.outerHTML` 断言）：

- #2：config `attributes:[{name:"xlink:href"}]`＋probe `<p xlink:href="bla">`（HTML 内容）→期望**保留**（HTML 内容无 adjust：`xlink:href`＝字面量 null-ns 局部名，整名精确匹配配置）。实跑被剥（`<p></p>`）。
- #5：config `attributes:[{name:"href"}]`＋probe `<p xlink:href='bla'>`（HTML 内容）→期望**剥除**（`href` 配置不得命中字面量 `xlink:href`）。实跑保留。
- 对照锚定：#3/#4（显式 `namespace: XLINK_NS` 配置）与 #6-#9（SVG 外来内容面）全 P——前缀派生臂与显式 ns 精确匹配臂完好。

## 根因

`_zwSanFilterElementAttrs` 臂 5（用户配置方向）的**名字侧解析对一切属性无条件剥冒号前缀**（`local = lower.slice(ci+1)`）：

- #5：attr `xlink:href` 剥成 `href`＋ansDir null →与配置 `{href, null}` 撞车→误 keep。
- #2：attr 剥成 `href` →与配置整名 `{xlink:href}` 失配→误 strip。

spec 域：HTML 内容解析器**无** adjust-foreign-attributes——带冒号 qname 即字面量 null-ns 局部名，配置匹配按整名；前缀→ns 派生只属外来内容（SVG/MathML，per adjust 表）。旧代码注释已记「HTML 内容保留 qname 且 ns 为 null（spec #3 形）」但名字侧未分流——#3 之所以过，是 ns 失配（XLINK≠null）恰好兜住，名字失配被掩盖。

## 修复

臂 5 名字/ns 解析分流（`localDir`/`ansDir`）：

- **HTML 内容**（`ans == null` 且宿主非 SVG/MathML）：`localDir = lower` 整名、`ansDir = null`——{href} 不命中 xlink:href（#5）、{xlink:href} 命中字面量（#2）。
- **外来内容/真实 ns**（`ans != null` 或宿主 SVG/MathML）：保持前缀剥离＋adjust 近似派生（xlink/xml/xmlns 三前缀表，SVG 语料「xlink:href inside SVG tree」锚面不变）。
- remove/allow 两向同用解析结果（remove `_zwSanSameAttr` exact／allow `_zwSanSameAttrCi`——语料无前缀形 remove/allow 字符串钉面，未前缀名 `localDir≡local` 行为零变）。
- 安全基线 on*/data-*/javascript: 门（臂 1-4）仍用剥离形 `local` 判定不过桥（js-url 剥离面不变——HTML 内容 `xlink:href="javascript:…"` 仍走臂 3 内建剥离）。

## 判读（chain63，17:55:54Z→18:14:45Z，pid 2586279，四腿）

| 臂 | 锚 | 实跑 | 归因 |
|---|---|---|---|
| san 全臂 | 767P/11F/0T（chain62） | **769P/9F/0T** | ΔP+2=ΔF−2 闭合；翻面恰 names #2/#5、**新回潮 0**；余 9F＝parseHTML 2＋svg-animate 1〔SMIL 挂账〕＋boolean-defaults 2＋tree-construction 2＋inert-document 2 |
| dom 臂 | 57488P/361F/12T（k61 锚） | **57222P/361F/12T** | F·T 计数恒等；P−166＝Range-mutations 截断噪声带（±150+ 既知形，289F 全 ranges 族）；prefix 字样 F 键 1＝`dom/historical.html :: Node member must be removed: prefix` 既有池 |
| tt 臂 | 2290P/14F/18T（k61 锚） | **2290P/14F/18T** | 逐位恒等；非 zz F 键 0＝真实池 0F 维持 |
| ref 臂 | 725/725 | **725/725**（Layout 521/521＋Text 204/204） | 逐位恒等 |

腿 rc 留痕：san rc=2／dom rc=2／tt rc=2／ref rc=0；发射断言 `27f701764aa6` 过＋链后 md5 恒等。语料页即常驻回归（sanitizer-names.html 10/10 Pass）。

census：+2 → **84,388，距 DC-3 校准线 ≥94,093＝9,705**。
