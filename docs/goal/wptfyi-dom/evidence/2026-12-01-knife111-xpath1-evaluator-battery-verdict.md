# 刀111 XPath 1.0 求值器——domxpath 双臂电池判读

**日期**：2026-12-01（UTC）
**判读席**：k111（双席并发，兄弟席 k110 刀110' DOMParser 电池在飞——本电池仅 domxpath 单腿短窗，构建错峰）

## 提交与字节绑定

| commit（rebase 后） | 内容 |
|---|---|
| `227a4e23e` | part06 内核替换（1705–2017 → 1046 行完整求值器）＋三接线 resolver 贯通＋part16 槽守卫＋part01 rev bump＋R2981 断言更新 |
| `24cfbeb15` | runner report-only completion 盲区修（crash 页 harness 占 report 标签位） |
| `04afd78d3` | 追补：NameTest ASCII 折叠限 HTML ns＋xmlns 排除＋伪 Attr ns 推断 |

B 臂终版二进制 md5 `1bcdf0773aa76816237af4a369061710`（构建于 04afd78d3 树态，rebase 字节恒等——HEAD blob md5 0a425779 与工作树核对一致）。

## 双臂

- **A 臂（基线）**：`/tmp/k110-armA.bin` md5 `c95b1071`（e1177817b 基线，k110 兄弟席 A 臂只读复用）＝ **26P/100F/1T**——与 k109 八腿实测 domxpath 腿（26P/100F/1T）逐字节锚恒等。
- **B 臂（刀111）**：`./target/release/zero-wpt-runner` md5 `1bcdf077` ＝ **64P/62F/1T**。

发射纪律：脚本内嵌 exec 前 md5 断言（首射 B 臂被 stale WANT 拦下 ABORT——发射窗 target bin 被本席 crash 修复重建换字节，断言按设计工作；修正 WANT 后重射）。

## 判读（multiset comm）

- ΔP = 64−26 = **+38**；ΔF = −38；ΔT = 0；**FIXED=38 ADDED=0**——算术闭合、零回归。
- FIXED 分布：resolver-callback 6 / text-html-elements 5 / booleans 5 / result-iterateNext 4 / text-html-attributes 3 / resolver-non-string 2 / lexical-structure 2 / fn-normalize-space 2 / 其余 fn-* 单条。
- **T=1（xml_xpath_runner.html）为刀前既有慢页**（k109 同 Timeout），非本刀引入。
- 通过率 20.8% → 51.6%（64/125 页面窗口，页预算窗内）。

## 判读驱动迭代（B 臂 v1→v3）

1. **v1（55P/71F，ADDED=7）**：text-html-attributes 大小写谱——全 lower 兜底错配 SVG（@refx 命中 refX、@Id 命中 foreign id）。修：ASCII 折叠限 HTML 命名空间（DOM L3 XPath 附录 C）。
2. **v2（62P/64F，ADDED=1）**：ASCII-only 折叠（JS toLowerCase 是 Unicode 折叠降 Ä→ä，nonÄsciiattribute vs nonäsciiattribute 必须不匹配）＋ xmlns 声明排除（data model §5）＋ 伪 Attr ns 推断（adjust-foreign-attributes 固定表）。
3. **v3（64P/62F，ADDED=0）**：终态。

## 附带收编

- `xpath-evaluate-crash.html`（orphaned Attr ctx 六表达式）：刀前 Fail（旧内核不认 ancestor::*）→ 刀后曾 Timeout（runner completion 盲区）→ `24cfbeb15` 修后 Pass。orphaned Attr 本体引擎面经 Rust probe 核验无环无卡（ancestor 链 parentNode=null 正常终止），临时 probe 测试已删（WPT 页即常驻回归）。
- R2981/R2990 Rust 双绿（追补后复跑确认）。

## 判读后追修：numbers 5F 根因（node-set 去重同键并 1）

判读当日离线解剖（Rust probe 二分）：静态真 DOM 上 `count((./span)[1])=1` 等 5 表达式全对——求值器无辜；innerHTML 动态注入产物上 `count(*)=1`（应 5）复现页面 Fail。二分定位：

- `_zxKey`（dedup 身份键）元素分支 = `'e:' + (n.__zwSelector || '')`——innerHTML host-handle 产物 wrapper（part04 SetInnerHtmlOnHandle 路径）**全部无 `__zwSelector` 标**，5 个兄弟键同空串 → node-set 去重并成 1。静态 DOM 节点有 selector 标故全对。
- 修复（part06.js）：`_zxKey` 各分支 `__zwSelector` 缺席时 fallback WeakMap 对象身份键（同对象同键、异对象异键）；元素/属性/文本/其他四分支全补。
- 验证：probe 修复后 `ih:count(*)=5`、`ih:count(./span)=3`、snap=3；语义烟测 112/112；Rust xpath 族 3 绿。
- 常驻回归：`test_xpath_node_set_dedup_r5440`（part11.rs，静态+innerHTML 双形态断言，与修复同提交）。

## 遗留

- domxpath 残簇 62F：构成待新归因（s10k121 预估刀111' ~55-60F 落地 38F 修复＋runner 修——残簇面与预估偏差待重分解；含 fn-lang（XML doc evaluate）、expression-different-document/evaluator-different-document/cross-realm tentative 族、text-html-elements/attributes 残条、numbers 残条等）。numbers 5F 已根因修复（见上节）——实页复核待 runner 重建。
- dom 腿回归验证（XPath 直接页 xpath-result-single-node-value-nullable + idlharness 面）：待兄弟 k110 电池静默窗后单臂 B 对 k109 基线 dom 腿日志判读（挂下一步）。
