# s10k155 · positional 132F 根因定谳与刀127.2 修复（2026-12-04）

s10k154 bisect 把 positional 簇 132F 归因到刀127 主体（`273f2b7c6`）联动组（part03/05/06 键域重定义绑死、组内不可分剥）后，本轮探针二分＋静态精读把根因定位到 **R155 sweep memo 的失效契约漏洞**，落刀127.2 修复（part04 模板 contents 视图 mutation 三点 bump 父链代际），132F 全部回摆。

## 1. 探针二分（zz-k128-probe.html，gitignored 用后即删）

修正版探针（真实链）逐环断言，当前 HEAD 域 vs anchor（fbcd5e546）域双跑：

| 测 | 内容 | anchor | 修复前 HEAD | 修复后 |
|---|---|---|---|---|
| F | innerHTML 装填 ref + `ref.beforeHTML` | 绿 | 绿 | 绿 |
| G1 | ref.parentNode === content 视图 | **红（返 template 本体）** | 同红 | 同红（既有 mock 语义） |
| J | **WPT fixture**：`target.append(ref)` + beforeHTML | 绿 | **红 J1: childNodes=1** | 绿 |
| K | 直接 `target.insertBefore(s, ref)`（同 mock ref 锚） | 绿 | 绿 | 绿 |
| L | J 最小形 | 绿 | **红 L1: got "ref;"**（与 WPT 断言一字不差） | 绿 |
| M1 | mock ref parentNode 非 null | 绿 | **红（null）** | 绿 |
| M2/N2 | parentNode nodeType | 1（template 本体） | null / 1 | 1（anchor 同形） |

关键收窄：K 绿＋L 红同域同 ref 身份 → 破坏在 beforeHTML 链内而非 insertBefore 原语；F 绿（innerHTML 装填）＋J 红（`target.append` 装填）→ 装填路径决定成败；M1（anchor 非 null / cur null）→ **父读链被打断**。

## 2. bisect 补刀（k1652 worktree，探针页域）

文件级单剥在联动组上全页崩（part04/part05/part06/part01 单剥探针页均 0P）——D2 大页页崩结论推广到探针页。换轴二分：

- **shim 1652 + 引擎 Rust anchor**（bridge.rs/callbacks.rs/document mod/snapshot 回 fbcd5e546）：J/L/M 仍红 → **引擎 Rust 侧排除，破坏在 shim JS 联动组内**。
- part01 diff 仅 5 处 `_zwTagFast` 机械替换 → 排除。

## 3. 根因链（静态精读定谳）

part03 `_parentNodeFor` 的 **R155 sweep 臂被刀127 memo 化**（`_zwR155Memo`，按 `_zwParentLinkGen` 代际失效，miss 落 null 缓存；注释自认契约边界「registry 写若绕过 childList/apply 汇流点则既有消费方同样 stale」）。时序：

1. `target.append(ref)` → 模板 contents 视图 appendChild（part04:2525）**pre-insert 摘旧父步先读 `c.parentNode`** → `_parentNodeFor` → R155 sweep miss（此刻 registry `_handleChildren[tplHandle]` 尚无 ref）→ **memo 落 null**。
2. 随后 `_r145SelKids().push(ref)`（handle 形态就地建册＝R155 sweep 扫描的同一 registry，part04:2306-2309）——**registry 直写不 bump `_zwParentLinkGen`**。
3. `ref.parentNode` 读 → 命中 **stale null memo** → R51 fallback 返 null。
4. part15 `_posHtml` before/after/replaceWith 分支 `if (parent == null) return;`（part15:407）→ **静默丢插** → `expected "html;" got "ref;"` 132F。

波及面收窄解释：只有 template.content 变体走 handle 形态 mock 视图（R155 sweep 消费面）；Element 变体走引擎 `__zw_parent`/`_zwNodeParent` 记账，ShadowRoot 变体走 R5241 容器槽——均不经 sweep，故只 96F（before/after/replaceWith×template.content）；append/prepend 走 receiver 直插不经 parent 判定，恒绿。

## 4. 刀127.2 修复（本提交）

part04 模板 contents 视图 mutation 三点（appendChild/insertBefore/removeChild 的 registry 手术后）显式 `if (typeof _zwParentLinkBump === 'function') _zwParentLinkBump();`——视图 registry 直写绕过 `_mo_notify` 汇流点，按 R155 memo 失效契约补 bump（`_zwParentLinkBump`＝part01:10355，同 IIFE 词法可达，part03 直接读 `_zwParentLinkGen` 先例）。+11/-1 行。

注记：s10k155 轮曾发射一版丢 `return c;` 的 removeChild 修改（坏 bin `ee0f787f`），domparsing 腿 1,436P/119F（含探针 7P/3F，剥探针 ≈1,429P/116F 与 anchor 恒等——返回值在语料无断言消费，无行为影响）；当即补 `return c;` 重建（本收账域 bin `39c1dabc`）。

## 5. 验证（bin `39c1dabc…`，主 clone HEAD＋修复域）

| 门 | 结果 |
|---|---|
| positional-methods solo | 348P/**0F**（修复前 96F） |
| -with-parser-options solo | 160P/**0F**（30F） |
| -with-trusted-types solo | 37P/**0F**（6F） |
| **domparsing 全量腿（净语料）** | **1,429P/116F＝anchor 逐键恒等（F 键集 comm diff=0）** |
| dom spot：Node-contains 1482P / Node-parentNode 5P / ParentNode-append 25P / Node-insertBefore 40P / Range-deleteContents 125P | 全 0F |
| cargo test -p zero-wpt-runner | 329 passed / 0 failed |
| clippy -p zero-wpt-runner / cargo fmt --all -- --check | 干净 |

三页合计 545P/0F＝anchor 域完全一致；132F 全部回摆。

## 6. census 影响（放大轨口径）

93,091 + 132 = **93,223**（缺 870）。严格轨 90,324 + 132 = 90,456。

## 7. 挂账

- `cargo test -p zero-engine --lib` 编译失败 E0308 ×4 ＝ `part146_g2b_gh_stage_scratch.rs`（html 流 merge `f07f06fe6`/刀150 域 scratch 测试遗留，main 既有状态，非本刀引入）——html 流收口项。
- R155 memo 失效契约的其他 registry 直写点（若存在）为刀127 注释自认的既有边界，本刀只修本回归面，未扩面。

## 附：日志

`/tmp/zzprobe*.log`（探针九轮）、`/tmp/zzprobe5-p04.log` 等（bisect 补刀）、`/tmp/fix-*.log`（solo/spot）、`/tmp/fix2-domparsing-full.log`（全量腿）、`/tmp/f-{fix2,anchor}-dp.txt`（F 键集对账中间件）。
