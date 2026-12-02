# s10k81 刀68：window named access browsing-context-name 通道＝window-named-properties Dynamic/Ghost 2F 清翻

- 日期：2026-11-28（UTC，chain81 发射收口）
- 基线：chain80（刀67 后 dom 失败行净 31＝Fail 21＋Timeout 10；bin `81b911059bd7`）
- 刀体：三文件（part01 +34、part04 +23/−5、part05 +55，净 +107/−5），bin `81b911059bd7`（发射锚断言＋链尾 md5 恒等）
- 提交：60000da0b（guard PASS：0 critical/0 warning/0 advisory，三 blob 核验）

## 判定（chain81 四腿，链尾 md5 `81b911059bd7`==EXPECT_BIN 恒等）

- **san 773P/5F** 恒等（rc=2 既有常态）。
- **dom 失败行 31 → 29＝Fail 21→19＋Timeout 10 恒**：multiset comm **REMOVED 恰 2**（window-named-properties「Dynamic name」＋「Ghost name」两行）、**ADDED 0**。
- **tt 2290P/14F/18T**：F/T 集恒等＋Pass 多重集 md5 逐字节恒等（`3f6d0b180a89…`）。
- **ref 725/725** 恒等（Layout 521＋Text 204），0 Error。
- **census：+2 → 84,736，距 DC-3 校准线 ≥94,093（pin 31597693）＝9,357**。
- OR 残账刀后＝散池 19F＋T 10＝29。

## 结构定谳（判据体＋探针四轮）

- window-named-properties.html：5 静态 iframe（bar/baz×2/constructor/quux-id）＋Dynamic（async_test：`iframe.setAttribute('srcdoc',…)` 后期望 `window.bar` 指新 doc 内值）＋Ghost（async_test：换 win 后期望旧名槽不残留新 win 的旧值链）。
- 旧接线三链：
  1. shim `win.name` 是普通数据槽——setter 不写 browsing context 名，named access 收集侧永远读不到 setter 后值；
  2. `_zwNPOIfrScan` 枚举臂与 part04 R139 lazy 注册两臂均按 **iframe 元素 name attr** 收集——spec 按「child navigable 的 browsing context 名」（nav-history-objects#dom-window-name：attr 仅创建时定初值，后改不反射；named property 位于 WindowProperties 原型层 NPO，WebIDL §3.7.4）；
  3. **毒种通道**（探针4 双断言定谳）：srcdoc 导航 defer 时序下，预读 `window['bar']` 物化 no-src fallback win0f → backing.bar=win0f → 导航建 win2 → 旧 setter 语义无清理 → Ghost 残留。
- 探针迭代：单 iframe/复刻页语义全对，仅加同步预读复现——排除 attr 面与扫描面，锁定换 win 残留链。

## 刀面（三文件四面）

1. **part05 `_zwMakeIframeWin`**：`win.name` accessor——getter 惰性 `_zwBcNameInit68()`（首读/首写按创建时 attr 兜底）；setter 更新 bc 名＋旧名≠新名时按旧名清 backing（wired 腿 `__zwNPO.back`）与 `__zwNamedAccessInstalled` 双面＋NPO `bump()`（DOMString IDL：null/undefined 字面化）。
2. **part05 `_zwNPOIfrScan` 枚举臂**：bc 名优先——attr 读后加 `_e68i.win.name` 现值覆盖（`_iframeDocCache` entry.win 字段读零物化）。
3. **part04 R139 两臂**：注册名改读 `_r115Entry.win.name` 现值，空则回退 attr（fallback 分支 `_r139FbName` 同形）。
4. **part01 换 win 清理**：`__zw_reload_iframe`（`previous.win` 在手）＋`_zwObjectMaterializeDoc`（`_objPrevWin`）两处——按旧 win 身份全量清 backing＋Installed 残留（仅 wired 腿）。

## 验证（solo＋电池）

- 29-part 拼接 `node --check` OK（10,534,808 B）。
- 探针4（zz-k68-probe4）：FORCE-DUMP 双断言 bar_eq_pre0=true＋gPN_bar=false 定谳毒种；修复后探针页全通（已删）。
- post-fix solo：window-named-properties **7P/0F rc=0**（pre 2F）；全目录 46P＋cross-origin T（chain80 既有）；object-attributes 4P/0F（html-semantics 入口）；handleEvent-cross-realm 5P；multiple-globals 2F＝k80 既有行。
- 编辑事故两次当轮修正（R139 裸赋值缺 var；A' 修复位无效因 reload 链新建 entry 拿不到旧 win——删除，修复移 `__zw_reload_iframe` previous 变量位），未进发射域。

## 挂账

- 散池残余 19F（按簇）：events 跨 realm 簇 6F（Event-dispatch-throwing-multiple-globals 2＋Event-timestamp-cross-realm-getter＋event-global-is-still-set 两页——incumbent/error-event 结构面）、nodes 簇 7F（Document-URL redirect 1＋getElementById tree order 1＋attributes 2＋remove-and-adopt 1＋MO-document 2——MO 两案需解析视口推进合成（R387 架构域）＋共享 record sibling 面改造，单页清一半页仍红，挂账）、traversal/keypress 散点。
- T 10 页结构性（webkit-animation 族 5＝CSS 动画时钟缺席、incumbent-global 2、abort-signal-any-crash、Range-mutations 2＝已知截断噪声带、cross-origin-named-access）。
- 渲染集成挂账继承（刀65）：绘制层高亮几何＋跨节点 Range 逐字形几何 FIXME。
