# s10k107 · 刀94：own 方法副本域 mask＋身份族短路修复

**日期** 2026-11-30\
**刀位** own 方法副本域——工厂产物 own 面补齐（idlharness `assert_own_property`/`assert_inherits` 接收者解析到工厂 own 方法副本时前置红）\
**刀体提交** `158c02594`（rebase 后定锚；rebase 前本地号 `55848b7cd`，patch-id `a272a7e4a37b` 重放保真。part02 +21 / part03 +40 / part05 +5 / part06 +257 / part16-interface-proto 2，共 +310/−15）\
**判读二进制** BIN_MD5 `4cc6da06d4f427e703cbe333ba591266`（v6 终形）\
**基线锚** k93（刀93 收编形，solo F 325 / dom F 335 / TT F 14 / SAN F 5）

## 背景与刀位

刀93 收编后残 325F 三族：too-few-args 余 152 行（own 方法副本域）＋proper-type 90＋other 83。刀93 判读已定谳「卡住行＝接收者解析到 own 方法副本（engine 实例 own 方法／工厂字面量／proxy 面），assert_inherits 前置先红」，归 mask/原型化扩展刀位。本刀实现该刀位：给工厂产物挂 own 方法副本并经 `_zwIdlOwnMask` proxy 门壳统一枚举/arity 面。

## 刀体构成

1. **`_zwIdlOwnMask(obj)` proxy 门壳**（part06 ~26107）：快照 hide（toString/valueOf/constructor/`_` 前缀/canonical 索引除外）＋动态 hide（own 函数且链上同名函数→gOPD undefined）＋get 门壳（`_zwK93Arity` 标记驱动 req 检查、WeakMap memoized、足参 v.apply 零变化）。
2. **配对注册表** `_zwIdlMaskRev`（WeakMap proxy→raw）＋`_zwMaskRawOf(p)`。**惰性初始化必须**：part03 顶层 init 先于 part06 eval，模块态 eager `new WeakMap()` 赋值太晚→v5 首射全腿 P=0 崩（`undefined (reading 'set')`）；改声明 null＋函数内惰性创建。
3. **工厂出口 mask**（text/comment/PI/df/range/doctype/walker/impl/classList/attr/NS/createElementNS 尾）＋供值簇（NodeList.item 弱品牌守卫、XPathExpression 非枚举安装、PI→CharacterData 原型改链、df getElementById 真 k93 壳、AbortController.prototype.abort 双钉 name/length）。
4. **撤销两处**（v4）：qSA R198 NL proxy 出口 mask（NodeList-static-length-tampered 六页合法紧循环 ~5M 次属性读×陷阱税→dom 腿 900s 超时；净负 −2 idl 行）；createElement 出口 mask（NS 工厂出口 mask 已覆盖 element 接收者，此处纯性能税）。
5. **v6 修复**（part03 `sameNode260Verified`）：身份族（`===`＋`_zwMaskRawOf` 双向归一）先于 `_zwDeadContainer352`/`_zwEntryRootOf` 守卫短路返回 true。守卫只护键族（handle/sel 字符串可跨树巧合同值）；对象级同一无跨树误命中可能，且 detached 节点 root=自身，proxy 与 raw 的 root 恒不等，复核会把真实命中否决。

## 演化史（v1→v6）

| 版 | 形 | 结果 |
|---|---|---|
| v1 | 首射 solo 全谱 | comm 全错配假象（新提取 awk 带页前缀与 v1 纯名格式零交集）；改 v1 配方 `sub(/^Fail [^ ]+ :: /, "")` 后 REMOVED=187 |
| v2 | +name/length 钉 | abort 行仍红：断言序 length 先行，v1 死 length 遮蔽 name 面；本仓引擎无 name 推断（k88 先例），双 defineProperty 钉 |
| v3 | 六 variadic 供值＋df 壳 | **solo 定形 REMOVED=187/ADDED=0，P 2344→2531**；电池 dom/TT 腿 900s 超时零输出（runner 尾缓冲＋mask 税） |
| v4 | 撤 qSA/createElement mask | dom 900s 内完成；**ADDED=49**（detached 数据变更 30＋df 5＋HierarchyRequest 7＋cac 3＋PI 1 等） |
| v5 | +mask 配对注册表 eager | 全腿 P=0 崩（惰性初始化教训） |
| v5b | 惰性 init＋sameNode260 内归一 | ADDED 57（零修复+8）；探针定谳 adjuster 被调（calls=__n0）但 rgEndBaseAfter=3 不写 |
| v6 | 身份族短路（本刀终形） | **ADDED 27，30 行数据族全修绿、零新红**；探针翻面 endOffset=1 |

## v6 根因定谳链（临时插桩一轮闭环）

zz-k94diag-probe.html（createTextNode→createRange→setStart/setEnd→deleteData(1,2)→断言 endOffset=1；真值嵌测试名）v5b 真值：`regs=2 rg=found base=3 after=3 calls=__n0 endOffset=3`——wrapper 读 `n.__zwHandle` 成功而调整不写。给 `sameNode260Verified`/adj260 加 `globalThis.__k94dbg` 计数插桩一轮：真值 `dbg={"sameMiss":2,"rootMiss":2}`——sameNode260 经 rawOf 归一返回 true（2 次正确放行），但身份族继续走 `cont === node260` 失败→`_zwEntryRootOf(...) === nodeRoot260` 失败（detached proxy vs 裸对象 root 恒不等）→真实命中被守卫否决。v5b 归一加错了层：sameNode260 说 yes、验证层 re-veto。修复＝身份族短路提到验证器顶部（守卫只护键族）。插桩后复跑探针 `after=1 endOffset=1` 翻面，插桩全数移除（grep __k94dbg 全零闭合）。

## 判读（五腿，BIN_MD5 `4cc6da06`）

| 腿 | k93 基线 | v6 | comm 判定 |
|---|---|---|---|
| solo idlharness | 2344P/325F | 2529P/140F | **REMOVED=185/ADDED=0** |
| dom 电池 | 60,129P/335F | 60,206P/177F | **REMOVED=185/ADDED=27**（v5b 57→27） |
| TT | 14F | 14F | R=0/A=0 恒等 |
| SAN | 5F | 5F | R=0/A=0 恒等 |
| reftest | exit 0 | exit 0 | 0 Fail 恒等 |

- solo 140F 集与 v4/v5b md5 恒等（`7f284862a3dd8083e71c198d3b123996`）——v6 零 idl 面影响。
- dom ADDED 迁移三方 comm：v5b→v6 修绿 30（detachedComment/detachedTextNode deleteData/insertData/replaceData unselected range 变体全族）、新红 0、延续 149 uniq（→27 multiset 对 k93）。
- P 对账：solo 2529＝v3 2531−2（qSA NL mask 撤销已知代价）；dom 60,206 vs v5b 60,246（−40＝F 净变+P 截断落位，F 集恒等口径为准）。

## 残量 27 行五族挂账（下一刀输入）

1. contains/compareDocumentPosition/getRootNode/parentElement detached 族 9：方法体 this 经 get trap 解绑到 target，页面侧同为 proxy 的 arg 与 target 身份比对跨形（Node-contains/Node-compareDocumentPosition 页）。
2. HierarchyRequestError appendChild/prepend 族 7：masked child 经工厂 mask 后类型判定/identity 域失配。
3. childList Range mutations 5＋characterData (2) 变体 2：R262 childList 调整器同形失落（sameNode262Verified 已有 rawOf 归一，失落点在键读/352/根校验另层）。
4. Range.commonAncestorContainer×3＋Split child 1：parent 链遍历身份比对。
5. PI attribute mutation from html-dom 1：PI 工厂 mask 次生。

## 事故记录

- **基线 F 集误覆盖**：判读时手打 `/tmp/k93-v1-leg-solo.log`（正确名为 `/tmp/k93-v1-solo.log`），awk 空输出却已重定向截断 `/tmp/k93-v1-soloF.t`（325→0 行），首判 ADDED=140 全假。原始日志完好，重提取恢复 325 行闭合（REMOVED=185/ADDED=0）。教训：判读产物重生成前先核源日志存在（`wc -l` 对账在提取后立即做）。
- 探针页 zz-k94diag-probe.html 判读后已删（备份 /tmp/k94diag-probe-backup.html）；发射器内置 BIN_MD5 断言。

## census

**+185 → 87,646，距 DC-3 ≥94,093 余 6,447**。残面挂账：五族 27 行（上文）＋too-few-args 余 152 行之 own 副本域部分＋proper-type 90＋other 83。

## rebase 与 HEAD 复验（bin `a13441714ec2eb3fb850e28df1a6ec5b`）

推送前 `pull --rebase` 并入上游 05 html 流刀94-99 与 06 css 流 k180（12 提交，shim 面 part01 +263/part02 +162/part03 +9/part04 +99/part14-trusted-sinks +118）。三项闭合后重放有效：

1. **patch-id 恒等**（`a272a7e4a37b`）＝刀94 patch 重放字节保真；
2. **hunk 域不相交**：part03 上游 @18199/@18380 vs 本刀 @20162/@28245/@28262/@28440/@34904；part02 上游 @7086/@9877 vs 本刀 @1482；
3. **HEAD 五腿复验**（bin `a13441714`）：solo 140F 对 v6 R=0/A=0、dom 177F 对 v6 R=0/A=0（对 k93 REMOVED=185/ADDED=27 恒等）、san 5F 恒等、ref 0 Fail——上游兄弟刀零本流面影响。

**可归因回退一笔**：TT 腿 14→15，新增 1 行 `block-string-assignment-to-text-and-url-sinks.html :: Setting SVGScriptElement.innerText to a plain string`——归因上游刀95 `c48b4456e`（innerText setter 重写触碰 TT sink 块赋值路径），非刀94 机制（v6 与 k93 TT 14F 恒等）。留账跨流协调（innerText setter 归 html 流刀95 写面），待下轮修复或上游收编。
