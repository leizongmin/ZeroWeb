# s10k139 · 刀119 实施：CE ctor return-override 构造/升级分流＋svg ns 门＋原型路由补面（两整页 T→活）

- bin：**release `target/release/zero-wpt-runner` md5 `146de24e663fd652be434d353a8b5982`**（终验收 bin；冻结 `/tmp/k119-rel.bin`）。中途 debug bin `/tmp/k119-arm.bin` md5 `ab719c7d`（v4 终形刀面）仅用于刀面字节恢复与 profile 谜团排查，其电池数含 debug profile 混杂不作验收口径。
- 刀面：`crates/engine/src/js_dom_shim/part03.js`（分流＋ns 门六升级入口）＋`part05.js`（R90 原型路由 ns 门＋SVGElement 回落）＋钉测 `crates/engine/src/js_dom_bridge_tests/part09.rs`。
- 判读域：solo 七钉面页（release k118 同窗基线，`/tmp/k119-rel-b-*.log` vs `n-*.log`）＋wc 腿全量（对 `/tmp/k118-leg-wc.log` release 基线，P=17580 F=714 T=12；k119 release 电池 `/tmp/k119-rel-leg-wc.log`）。

## 刀面三段

**A．ret-check 构造/升级分流（part03 `_ceRunCtorInner`）**：原无条件 TypeError 替换为判据分流——`_k119WalkEntry`（仅 define 两阶段循环传入）＋非 cbi＋返回值 nodeType===1＋localName 同名（lowercase）＋非 HTMLUnknownElement face＋`_zwK119HtmlNs`＋`_zwK119DefAfterScript`（候选树序后于 define script＝DOCUMENT_POSITION_FOLLOWING 位 4）全过 ⇒ 合法 override：`_ceUpgraded` 盖章（先于动树——insertBefore 同步连接面重入防护）＋removeChild+insertBefore 双原语树内替换（zz7 实证 Node.prototype.replaceChild live body 本地 splice 不达引擎树、zz8 实证双原语记账全对）＋`el = ret`；否则维持 #upgrade-a-custom-element 步 10.4 SameValue TypeError。时序近似：runner 全量树＋逐脚本模型无解析序，entry `_k119DefScript` 在 define 时捕获 `document.currentScript`；宿主 execute 无 script 上下文 ⇒ null ⇒ 分流恒升级语义（strict 臂）。

**B．HTML ns 门（part03 六升级入口）**：spec #look-up-a-custom-element-definition 步 2「namespace 非 HTML ⇒ null」——R366 innerHTML 面（2507）、init-root walk 候选（14390）、clone face（14543）、`_ceUpgradeNode`（16440）、connect face（17712）、k118 write face（33473）统一加 `_zwK119HtmlNs(n)` 门。判定走 `namespaceURI` getter（zz-k119-p-ns-probe zz2 实证解析 svg 元素该读面权威；`_zwIsSvgNsEl` sel 路径被对象型 `__zwHandle` 真值短路返回 ''——zz5 实证——不可用）；ns 缺失（undefined/null/''）保守按 HTML（保持既有行为，仅显式非 HTML ns 拦截）。

**C．原型路由补面（part05 getPrototypeOf trap）**：p2 第二根因——R90 CE 分支（1942-1968）对 defined tag 直接 `return ctor.prototype`（不跑 ctor、无 ns 门）⇒ svg 内自定义 tag `instanceof` 劫持恒真。①R90 段连字符门控 ns 探测：`_k119SvgNsEl = tag 含 '-' && _zwIsSvgNsEl(sel, handle)`，真则跳过 cbi is 分支与 autonomous registry get（无连字符 tag 非合法 CE 名，热路径零探测往返）；②词表块后补回落：`_k119SvgNsEl && SVGElement` ⇒ `SVGElement.prototype`（spec HTML element interface 表：SVG ns 表外元素接口 SVGElement；合法 CE 名含连字符永不入内建词表）。

## solo 七钉面页判读（v4 对 k118 基线）

| 页 | k118 基线 | k119 v4 | 判定 |
|---|---|---|---|
| parser-uses-constructed-element | P=0 F=0 **T=1** | **P=2 F=0 T=0 rc=0** | 整页 T→活全绿 |
| parser-custom-element-in-foreign-content | P=0 F=0 **T=1** | **P=1 F=0 T=0 rc=0** | 整页 T→活全绿（!ThrowsException／!HTMLUnknownElement／instanceof SVGElement 三断言过） |
| parser-fallsback-to-unknown-element | P=4 | P=4 | 恒等 |
| upgrade-custom-element-error-event | P=2 T=1 | P=2 T=1 | 恒等 |
| Document-createElement | P=21 F=29 | P=21 F=29 | 恒等 |
| Node-cloneNode | P=5 F=5 | P=5 F=5 | 恒等 |
| upgrading-parser-created-element | P=4 F=2 | P=4 F=2 | 恒等（升级面 strict 臂 REG=0） |

5 钉面页逐页恒等＝REG=0；两目标页 net +3 pass。验收锚「两目标页 T→页活、页 1=2P／页 2=1P」精确兑现。

## 钉测（part09.rs `test_custom_element_ctor_return_override_k119`）

镜像 k117h 模式，四相：①walk 升级面 ctor return 异名已升级元素 → TypeError → unknown 回滚＋同步 error 上报；②cbi 升级面 return override → isCustomizedBuiltIn 门先拦 → TypeError → cbi 失败臂不回滚（custom 原型保留）；③walk 面 Text return → nodeType 判据 false → TypeError → unknown；④svg 子树 hyphen tag define → ns 门不升级（instanceof false）＋part05 路由 SVGElement.prototype。宿主 execute 无 currentScript ⇒ 树序判据恒 false，钉测守护 strict 臂与双门；「同名 override 放行＋树内 replace」create 臂由 WPT 常驻 corpus parser-uses-constructed-element 2P 守护（注释分工说明在案）。回归：`cargo test -p zero-engine --lib custom_element` 25 passed 0 failed（含 k117h 全相）。

## release 终验收（profile 定谳后重测；工作树字节＝v4 shim 恒等闭环 c959e350）

- bin：release `target/release/zero-wpt-runner` md5 `146de24e663fd652be434d353a8b5982`（48.9s 增量构建；发射器内嵌 md5＋刀面特征串 `_zwK119HtmlNs`＋无 `.debug_info` 三重断言；冻结 `/tmp/k119-rel.bin`）。
- 字节恢复：v4 bin 冻结 shim 首尾锚切取→对 HEAD 拼接逐文件 diff→仅 part03（+6207B/12 hunk）＋part05（+1265B/4 hunk）异，其余 30 文件恒等；恢复文件回拼 concat md5 == v4 shim md5（`c959e350b254f5f9bf67076c3746196f`）闭环；hunks 逐条审纯刀面零杂 WIP。钉测经 `/tmp/k119-knife-face.patch`（md5 7967e74e）复原。
- solo 七钉面页（k118 release 同窗基线 vs k119 release）：

| 页 | k118 release | k119 release | 判定 |
|---|---|---|---|
| parser-uses-constructed-element | P=0 T=1 rc=1 | **P=2 T=0 rc=0** | 整页 T→活全绿 |
| parser-custom-element-in-foreign-content | P=0 T=1 rc=1 | **P=1 T=0 rc=0** | 整页 T→活全绿 |
| parser-fallsback-to-unknown-element | P=4 | P=4 | 恒等 |
| upgrade-custom-element-error-event | P=2 T=1 | P=2 T=1 | 恒等 |
| Document-createElement | P=21 F=29 | P=21 F=29 | 恒等 |
| Node-cloneNode | P=5 F=5 | P=5 F=5 | 恒等 |
| upgrading-parser-created-element | P=4 F=2 | P=4 F=2 | 恒等（strict 臂 REG=0） |

- **slotchange-event.html release k119 solo：32P 全绿 rc=0**——debug「REG」＝构建 profile 伪象的终局钉面（k117state release／k118 release／k119 release 三代 bin 全绿，debug 全红）。
- fmt/clippy（`-p zero-engine --all-targets -D warnings`）净；debug CE 家族 25 测试绿。

## wc 腿全量 REG（订正版：slotchange 红＝构建 profile 伪象，REG=0）

v4 电池（debug bin）：P=18098 F=715 T=21（基线 k118 release bin：P=17580 F=714 T=12）。F∪T 多重集 comm：

- **only-in-base 2 行**＝两目标页整页 Timeout 消失（本刀修复兑现）。
- **only-in-new 12 行中 11 行**＝zz-k119-\* 前置轮探针页（瞬态语料增量，probe 对称剔除）。
- **第 12 行 slotchange-event.html 整页 T＝伪 REG，非刀119 非任何源码域**——十三臂 bisect＋字节提取定谳：
  1. 双 bin solo A/B 表象：k118 release bin 32P 全绿（4/4 跨窗），v4 bin 16P＋整页 T 稳定 3/3 抽（挂点＝第 17 子测＝第一个 fire 类）。
  2. 逐臂排除：v4 刀119 双 shim／兄弟 v5／R366 撤除复合臂／part03 净＋part05 刀／双 shim 全净（HEAD 树）／5ba6886f5 shim 全目录／＋k212 engine／6 非 docs 文件全回／de8d3a04f crates/ 全回／touch 强制重编（rlib 混链排除）——**13 臂全红，REG 不在任何可 checkout 源码域**。
  3. 内嵌 shim 字节提取（首尾锚切取 11,209,928 B）：k118 bin == debug 重建臂 bin == de8d3a04f 理论拼接，md5 `d4324723f6cac68d4836449957365d7d` 三方恒等——**绿红两 bin shim 字节零差**。
  4. profile 差异实锤：k118 bin 无 `.debug_info`（132 MB，**release**）；全部重建臂有（986 MB，**debug**）。release k117state 对照 bin（8eece660，k118 刀之前源码域）solo slotchange **32P 全绿 rc=0**——release 域全绿、debug 域全红，与源码域无关。
  5. 机制（插桩页 async dump）：fire 链活着非事件灭——每层 setTimeout(1ms) 实耗 ~20-30 ms（debug V8 ~50× 劣化）→ runner 页预算截断 → 已完成 16P＋整页 T。终态签名 `state={"loaded":false,"pending":16,"phase":3,...}`＝预算截断形非 wobble 形（wobble 是 pending:0）。
- 结论：**净 REG=0**；debug bin 电池数（P=18098 F=715 T=21）含 profile 混杂不作验收口径。

## wc 腿 release 终电池（对 k118 release 基线判读）

k119 release 电池：**P=17631 F=714 T=10**（基线 P=17580 F=714 T=12）。F∪T 多重集 comm（LC_ALL=C awk＋sort＋uniq -c 剥计数＋comm）：

- **only-in-base 2 行**＝两目标页整页 Timeout 消失（本刀修复兑现）。
- **only-in-new＝空 ⇒ REG=0**（F∪T 多重集零新增）。
- T tally 12→10＝−2 与 comm 闭合；F 714→714 恒等；P +51＝两目标页 +3P＋gethtml 截断落位浮动族（k118 判读既有噪声族）。
- 验收口径：**wc 域 F2P=2（两目标页 T→页活 net +3P）、P2F=0**。

## 挂账

- upgrading-parser test2（after-super TypeError）FIXME in-flight ctor guard；createElement 面分流（Document-createElement NotSupportedError 跨名面）FIXME；el 带 markup 属性未迁移 FIXME（刀面注释在案）。
- interface-objects wobble runner 终态补形；:defined gCS 通道；iframe plain-world gCS；iframe realm 升级路由；k111 +1198P census 并账；DC-3 ≥94,093 全量对账验收。
