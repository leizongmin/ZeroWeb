# s10k65 刀53：JS 序列化器 raw text 族 literal＋漏斗串尾 plaintext 端标签抑制——sethtml-tree-construction plaintext 1F 清零

日期：2026-11-27（UTC 链窗 18:59:59Z→19:18:32Z）。刀体 commit `9f4193ae1`（发射号 `341f421cd`，rebase 重放号变〔css 流 91a0980e8 并入〕，三 blob f57b74a94／91b5338d5／ff87ac2b6 恒等复核）（三文件 `crates/engine/src/js_dom_shim/part03.js`＋`part05.js`＋`part13-sanitizer.js`，+44/−2）。发射 bin `4179f78721b9`（提交域字节，链后 md5 复核恒等）。刀号：**刀53**（十进制续编）。

## 刀位与基线

控制面挂账池：san 残池 7F 中 `sethtml-tree-construction.html` **Testcase #9**（`<plaintext><p>text</p>`，config `{}`，期望 `| <plaintext>`＋`|   "<p>text</p>"`）（锚 771P/7F/0T＝chain64 刀52 收账态）。

## 探针定位（zz-s10k65-probe-tc，四轮，跑后已删）

D1-D3 真树 innerHTML 面＋A1 mock dump＋B/C 串接面＋E rwc 族。#9 根因两层：

1. **JS 序列化器缺 raw text literal 族**：`_zwMSerialize`（part03——innerHTML/outerHTML getter 与消毒漏斗 `__zwSanBridge.serialize` 共用）text 分支只有 noscript 条件 literal 臂，script/style/xmp/iframe/noembed/noframes/plaintext 全走 `_zwMEscapeText`。plaintext 文本被转义为 `&lt;p&gt;text&lt;/p&gt;`，reparse 时 PLAINTEXT tokenizer 态不解码字符引用→转义串成字面数据。Rust 序列化器无此洞（`is_raw_text_element` 已含 plaintext，R3216）——洞只在 JS 侧两处（part03 mock＋part05 `_zwFusedInnerHtmlSel` 融合臂）。
2. **plaintext 端标签回环吃字**：spec 序列化必发 `</plaintext>` 端标签，但 PLAINTEXT 态吞到 EOF 不识别任何端标签——漏斗 serialize→reparse 回环把端标签吃进文本数据（尾 8 字符 `</plaintext>` 入 data）。仅末位可抑制；中位 plaintext 其后内容本被吞并，结构性有损是回环固有面。

附带定谳：#71（rWC table）＝unwrap 后 table-family 子树（caption/tbody/tr/td）经 serialize→reparse 被 body-context 解析丢弃（不创建元素仅文本存活）——结构性修复需 post-write real-tree 节点移位，独立刀54，本刀不碰。

## 修复

- part03：`_ZW_RAWTEXT_TAGS` 表（script/style/xmp/iframe/noembed/noframes/plaintext）＋text 分支 unconditional literal 臂；textarea/title escapable raw text 仍转义不入表；noscript 条件臂保持既有印记语义（spec serialising-html-fragments，对齐 Rust is_raw_text_element R3216）。
- part05：`_zwFusedInnerHtmlSel` 融合臂 text 分支同表消费＋noscript 印记门——与宿主串三方一致（真元素 pending mutation innerHTML 面）。
- part13：`_zwSanPlaintextTailStrip`（末位 top-level 节点为 plaintext 时剥一个尾 `</plaintext>`，case-insensitive）挂三漏斗串接点（`_zwSanSanitizeString`／`_zwSanSetHtmlImpl`／`_zwSanParseHtmlImpl`）——只改漏斗内部净串，不触 spec 向 getter 序列化。

## 判读（chain65，18:59:59Z→19:18:32Z，pid 2715345，四腿）

| 臂 | 锚 | 实跑 | 归因 |
|---|---|---|---|
| san 全臂 | 771P/7F/0T（chain64） | **772P/6F/0T** | ΔP+1=ΔF−1 闭合；翻面恰 sethtml-tree-construction #9、**新回潮 0**；余 6F＝parseHTML 2＋svg-animate 1〔SMIL 挂账〕＋tree-construction #71〔刀54〕＋inert-document 2 |
| dom 臂 | 57451P/361F/12T（chain64） | **57467P/361F/12T** | F·T 计数恒等；P+16＝截断落位带；361F 全已知族（ranges 289＋traversal 29＋nodes 24＋events 11＋historical 4＋html 2＋window 2＋lists 1） |
| tt 臂 | 2290P/14F/18T（chain64） | **2290P/14F/18T** | 逐位恒等；14F 全 zz 探针家族（knife3b2×2＋s10k27×3＋s10k28×1＋s10k55×7＋s10k56×1）＝真实池 0F 维持 |
| ref 臂 | 725/725 | **725/725**（Layout 521/521＋Text 204/204） | 逐位恒等 |

腿 rc 留痕：san rc=2／dom rc=2／tt rc=2／ref rc=0；发射断言 `4179f78721b9` 过＋链后 md5 恒等（bin 列行在案）。提交前全 battery 快检：772P/10F（含已删探针页 4F 哨兵）＝真实池 772P/6F。单页：sethtml-tree-construction 84P/1F（#9 Pass、#10 xmp 无扰＝转义中性形、#71 唯一残 Fail）。语料页即常驻回归。

Bundle 语法：29 part 按 bridge 序拼接 node --check 过（10,453,770 B）。

census：+1 → **84,391，距 DC-3 校准线 ≥94,093＝9,702**。

## 刀54 候选（挂账）

#71 rWC table 结构性修复：unwrap 后 table-family 子树需 post-write real-tree 节点移位（serialize-reparse 架构下无字符串形态可保留——body-context 解析丢弃 caption/col/colgroup/tbody/tfoot/thead/tr/td/th）。E1 附带发现（rWC tbody verdict 未命中疑 mock 域 table-family namespaceURI 形）无语料钉面，不在刀54 范围。
