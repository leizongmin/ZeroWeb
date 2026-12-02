# s10k82 刀69 收账——selector 组合器转义感知＋removeAttributeNS 空 ns 归一＋gEBI pending 树序对照

日期：2026-11-28（chain82 电池 04:55:57Z–05:14:00Z，墙钟 18m03s）
提交：e46c2aa14（fix，3 files +61/−8：query.rs +13、part04.js +5/−1、part06.js +43/−7；发射时为 e6bb6ff5a，rebase 后漂移订正，三文件 blob 恒等）
基座：0ef657441（刀68 收编）；bin md5 f2019bf589a9（EXPECT_BIN 恒等）

## 判定

- san：773P/5F 恒（rc=2 既有失败聚合，只留痕）
- dom：失败行 29→26（Fail 16＋Timeout 10 恒）；multiset comm REMOVED 恰 3、ADDED 0：
  - `dom/nodes/attributes.html :: Entities in attributes should have been expanded while parsing.`
  - `dom/nodes/attributes.html :: getAttributeNames tests`
  - `dom/nodes/Document-getElementById.html :: in tree order, within the context object's tree`
- tt：2290P/14F/18T 恒；Pass 多重集 sorted md5 `3f6d0b180a89a8ed3b034ff4c0be19bb` 恒（chain80/81/82 三份 log 362,885 B 字节同大）
- ref：725/725（Layout 521/521＋Text 204/204）
- 链尾 bin md5 f2019bf589a9==EXPECT_BIN；EXIT=1＝既有失败聚合常态
- census：84,736 → 84,739（+3），距 DC-3 校准线（pin 31597693，≥94,093）9,354
- solo 预验：attributes.html 67P/0F；Document-getElementById.html 全绿（含 in tree order）
- guard：PASS（子代理隔离扫描，3 文件 61 行 0 发现 0 提醒）；fmt --all --check 零 diff

## 结构定谳

### A. tokenize_combinators 无转义感知拆链（Entities + Entities 连带的元素属性丢失）

- 生成侧 js_dom_bridge escape_css_ident（917-928）对 class token 非 `[A-Za-z0-9_-]` 字节全转义 `\x`；StableSelParts::TagClass selector_string（950）产出 `tag.a\>b` 形。
- 成分层 find_unescaped_delim＋unescape_css_ident（query.rs 2131-2142）转义感知正确；唯 tokenize_combinators（1104）组合器分割层无感知——`\>` 居中时未转义判定走 `b'>' if depth==0` 拆链，左段尾悬挂 `\` 成分解析 miss → 元素定位空壳。
- 分界解释：`\>` 收尾时 tokenize 尾部 pending（1166）丢弃 → 单段整串 → 成分解析正确幸存。故 class=`a>b`（居中）挂而 `>`/`x>`（收尾）不挂。
- 探针五轮（zz-k69-probe.html，单实体→&gt;→class 变体→路径对账→wire dump→sel dump）定谳：getElementsByTagName 产物在 class 居中 `>` 时丢属性＝sel 拆链 miss，非实体展开层。
- 修复：`b'\\'` arm 置 last_was_segment_char 并 i+=1 跳过转义字节对；段内两字节均普通字符，悬挂 `\`（串尾）只计自身不改语义。

### B. removeAttributeNS 空 ns 未归一（getAttributeNames tests）

- part04 setAttributeNS/get/getAttributeNodeNS/has 四臂均已 `ns === '' ? null : ns` 归一；唯 removeAttributeNS host 删除路径 eff-ns 守卫（5545 slice26 D2）用未归一原始 ns。
- `removeAttributeNS("", "FOO")` 经 validate-and-extract 空 namespace → null（DOM spec）；实例层 (null,FOO) 已剔，而守卫 null !== "" 提前 return 跳过 host 删除 → readNames 融合序仍多 1（断言 710 expected 3 got 4）。
- 修复：一行对齐 `ns == null || ns === '' ? null : String(ns)`。

### C. gEBI pending 候选未比树序（in tree order）

- 判据页静态 div#test5[data-name=1st] > p#test5[2nd] + input#test5[3rd]；test5 块 append element4[4th] 后仍应返 "1st"（spec tree order 首个）。
- shim pendingEarly 单候选 fast path 直返 pending 池候选——静态解析元素不入 `_zwPendingAddedById` 表，同 id 静态元素树序在前时返错。
- 修复：单/多候选臂 pe69Hit 开关＋静态候选 st69 过门链（!_zwPRSet().has && !_r125AncestorRemoved && !_r125Overridden && _zwMutationInDoc）后 `_r4006TreeFirst([pen1, st69])`。
- T8G 约束：`_r125Overridden`/`_r125AncestorRemoved` 是 gEBI 函数体内局部 function 声明（模块级不可见）——修复全用体内内联代码（var+if，零新增 function 声明），避免高频路径闭包实例化税。首版模块级 helper 报 `_r125AncestorRemoved is not defined` 已回滚。

## 刀面

- e46c2aa14：query.rs `b'\\' if depth == 0` arm（i+1<len 时 i+=1）；part04.js:5545 slice26 D2 守卫归一；part06.js 单候选臂 pen69Hit＋多候选臂 pe69First 同构（约+55 行含注释）。
- 29-part shim 拼接 node --check OK（10,537,441 B）。
- 探针页已删。

## 挂账

- Document-URL redirect：需 net 层执行 redirect.py 302 语义（runner 静态语料面，跨域架构）。
- remove-and-adopt-thcrash：window.open 未实现（popup/browsing context 架构域）。
- MO-document 2F：viewport-advance synthesis＋shared-record sibling（架构域，刀69 前已挂）。

## 残池（刀69 后 dom 26 行：Fail 16＋Timeout 10）

- events 跨 realm 簇 6F；nodes 残余 4F（含上述挂账两案）；MO-document 2F；traversal/keypress 散点；T 10 超时簇。
