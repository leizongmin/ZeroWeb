# s10k109 · 刀96：`_zwPageFace` 工厂产物页面形注册表

**日期** 2026-11-30\
**刀位** 刀95 挂账①——parentElement docfrag 2＋getRootNode fragment 1 身份分裂；cac 族 3 行意外顺带\
**刀体提交** `2219544f9`（rebase 后定锚；rebase 前本地号 `da3bb9833`，patch-id `4a9af50748d05dddf3cff65dae5cd5d0c78a3cb2` 重放保真。part03 +23（注册表底座＋`_parentNodeFor` 消费端）＋part06 +12/−2（df/createElementNS 两登记点）＝+33/−2。rebase 并入上游 06 css 流刀100 `951a8e277`（R51 反链缺失回退臂＋[SecureContext] 门）——part02/part04 与本刀 part03/part06 **文件域零相交**；HEAD 复验 bin `fe3b1d5a0a49ee229fef16757d1df707` solo 2529P/140F 恒等 R=0/A=0、页 census 66=66）\
**判读二进制** BIN_MD5 `559e87b5f7a02d71cea711f3136b0add`\
**基线锚** 刀95 定锚形（solo F 140 / dom F 171）

## 背景与根因

刀95 挂账①（3 行）：工厂出口 mask proxy（df/createElementNS 每次 `_zwIdlOwnMask` 产新 Proxy）被页面持有；节点 parentNode 反链（part04 R84 `_r84Parent = _makeProxy(null, handle)`、handle 子臂）经 `_zwNodeParent` 返 `_wrapHandle(handle)` **缓存 wrapper 形**——`assert_equals(el.parentNode, frag)` 身份分裂。

k96diag 探针定谳链：`ident=false`（页面 frag ≠ 反链返回形）＋`handleEq=true`（handle 域同值）→ 根因确认非数据错、纯身份形分裂。

**this 形 defineProperty 方案证伪**：R84 plain 子臂记 `this` 形（调用形保真）已绿，候选修＝handle 子臂同款在 wrapper target 上 defineProperty parent getter——探针 `dp=no`：wrapper 的 get trap 不消费 target own accessor（target own accessor 不进读面），方案在机制层不可行，改注册表。

## 修形

三件套（part03:23950 底座＋23995 消费端；part06:8026/9570 登记）：

```js
// part03：注册表底座（惰性初始化——刀94 v5 eager WeakMap 全腿崩先例）
var _zwPageFace = null;
function _zwPageFaceOf(handle) { if (!_zwPageFace) return undefined; return _zwPageFace[handle]; }
function _zwPageFacePut(handle, face) { if (!_zwPageFace) _zwPageFace = {}; _zwPageFace[handle] = face; }

// _parentNodeFor handle 父分支：页面形优先，数据槽转发同值（_zwSameNode 归一已通）
var _k96face = _zwPageFaceOf(_npl.parentHandle);
if (_k96face !== undefined) return _k96face;
return _wrapHandle(_npl.parentHandle);

// part06 登记（df ~9570 / createElementNS ~8026）：只登记「能作父且被 mask」工厂
try { if (typeof _zwPageFacePut === 'function' && handle) _zwPageFacePut(handle, _k96dfMask); } catch (_e96df) {}
```

- **登记点收窄**：df/createElementNS 两处（能作父且被 mask）；叶子工厂（text/comment/PI）与非 Node（range/walker）不登记——消费点仅 `_parentNodeFor` 父分支单处，无热路径 mask 税（刀95 曾以「全树热路径 mask 税」否决注册表，本形登记面收窄后该否决前提不再成立）。
- **意外顺带修复**：`Range.commonAncestorContainer`×3——LCA 计算沿 parent 链走同一条 `_parentNodeFor`，页面形闭合后链上身份命中（刀94 残量④的另一面），非本刀预期靶面。

## 判读（五腿，BIN_MD5 `559e87b5`）

| 腿 | k95 基线 | k96 | 判定 |
|---|---|---|---|
| solo idlharness | 2529P/140F | 2529P/140F | R=0/A=0 恒等（REMOVED=185/ADDED=0 不动） |
| dom 电池 | 60,404P/171F | 60,404P/165F | **R=6/A=0**（parentElement 2＋getRootNode 1＋cac 3） |
| TT | 2289P/15F | 2289P/15F | 恒等（+1 行系上游刀95 归因，s10k107 已落账） |
| SAN | 773P/5F | 773P/5F | 恒等 |
| reftest | exit 0 | exit 0 | 恒等 |

探针页 `zz-k96diag-probe.html` 判读后已删（备份 `/tmp/k96diag-probe-backup.html`）。

## 残挂账（下一刀输入）

刀94 残量对 k93 基线余 **15 行**：

1. **HierarchyRequestError appendChild 7 行**——masked child 经工厂 mask 后 appendChild 类型判定/identity 域失配，下一刀首选。
2. **childList Range mutations 4 行＋characterData (2) 2 行**——R262 childList 调整器另层失落。
3. Split child 1 行＋PI attribute mutation 1 行。
4. 上游刀95 TT 1 行（`SVGScriptElement.innerText` sink）跨流协调仍挂。
