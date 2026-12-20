# s10k118 · 刀106' — 叶工厂 handle 品牌面（Stringification ×3 残簇根修）

日期：2026-11-30 · 授权：上轮 CONTINUE「刀106'——Stringification ×3 残簇（fragment/text/comment own-tag 病面，solo 余 4F 之 3）与 dom 余 10 散单聚类（…），沿用 probe 定谳→修复→五腿电池判读→guard→commit→pull --rebase→push 链」

## 病面定位链（probe 定谳）

判据面（resources/idlharness.js:2849-2858）：`Stringification of <obj>` 双断言——`assert_class_string`（Object.prototype.toString.call → 读 `obj[Symbol.toStringTag]`）＋`String(obj)`（ToPrimitive → 读 `obj[Symbol.toPrimitive]`，回落 `toString`）。四接口（Text/Comment/ProcessingInstruction/DocumentFragment）无 stringifier，期望恒 `'[object <Iface>]'`。

probe v1/v3（zz-k106diag，判读后已删）before 态（BIN `1e367a469d3396287409c2ef410242ba`，HEAD 刀105'）：

| 面 | 工厂产物 mask | 构造器产物 `new Text('q')` |
|---|---|---|
| Object.prototype.toString.call | `[object HTMLDivElement]` | `[object Text]` ✓ |
| String() / toString() / `''+x` | `[object HTMLDivElement]` | `[object Text]` ✓ |
| `x[Symbol.toStringTag]` | `'HTMLDivElement'` | `'Text'` ✓（刀101' 安装器） |

排除项：原型链无插桩（`getPrototypeOf(tx) === Text.prototype` true）；刀101' toStringTag 安装器正确（Text.prototype 真身 tag 'Text'）；`_zwMText`（detached doc/plain 形）产物非 proxy 不受累；xmlDoc PI Stringification 过＝detached plain 对象路径。

根因（part03 get trap 载体体三 branding 分支，36820-36865 原位）：`Symbol.toPrimitive`/`toString`/`Symbol.toStringTag` 三分支对**一切** handle proxy 统一走 `__zwHtmlTagIface[_realTag(sel, handle).toLowerCase()]` 元素接口表查询；叶工厂 handle（createTextNode/createComment/createProcessingInstruction/createDocumentFragment 的 `_zwIdlOwnMask(_wrapHandle(handle))` 产物）在 `_realTag` 的 `handle && !sel` 臂命中 `_textHandles` 后直接落 `_tagFromSel(null)`＝'DIV' 兜底（part03:23318-23319，miss 链保旧语义注释）→ 接口表 `div` → serve `'HTMLDivElement'`。

## 刀面（三处同形叶直答臂）

| 位置 | 形 |
|---|---|
| part03 `Symbol.toPrimitive` 臂（现 36820 区） | 臂头先查 `_textHandles`/`_commentHandles`/`_piHandles`/`_fragmentHandles` 四登记表 → 命中返 `'[object Text]'` 等常串函数；未登记零变化 |
| part03 `toString` 臂（现 36837 区） | 同上（String() ToPrimitive 回落与显式 toString 的实际供给面） |
| part03 `Symbol.toStringTag` 臂（现 36862 区） | 同上直答接口名字符串（assert_class_string 读面） |

登记表键空间核实：`_textHandles`（part01:5023；写点 part01c:799/part06:8096/part05:17733,18004,18131 全为叶工厂与解析物化路径）、`_commentHandles`（part01:5020；写点仅 part06:8110）、`_piHandles`（part01:5027；写点仅 part06:8162）、`_fragmentHandles`（part01:3129；写点仅 part06:9592）——与元素 handle（`__zwHandleCreateTag` 印章域）不相交；三臂均在 prop 精确等值分支内内联，其余属性读零新增成本。PI 臂同刀落（main-doc PI 工厂产物同一病面，idlharness 无 main-doc PI 案，无判定翻面预期）。

## 判读

BIN `d8833088f76e10182f85c4c4bb889991`（重建 37s，BUILD-RC=0），发射器内嵌 MD5 断言未漂。probe after：tx 四面全 `[object Text]`、cm `[object Comment]`、df `[object DocumentFragment]`；ctor 产物与 nodeType/data/tagName 面零扰动。

| 腿 | k106 | 基线（k105b3/HEAD） | 判读 |
|---|---|---|---|
| solo（idlharness） | 2716P/1F | 2713P/4F | 总数 2717 恒等闭合；F 集全行 comm **R=3/A=0**（Stringification createComment/createDocumentFragment/createTextNode 三案全清；余 1F＝any.js unscopables worker 仿真 artifact，刀105' 已定谳接受） |
| dom | 60426P/11F | 60200P/14F | F 集全行 comm **R=3/A=0**（同三 Stringification 案；P 总数截断落位浮动，F 集权威） |
| tt | 2289P/15F | 2289P/15F | 计数恒等＋F 集 comm 空 ✓ |
| san | 773P/5F | 773P/5F | 计数恒等＋F 集 comm 空 ✓ |
| ref | exit 0，Layout 521/521＋Text 204/204 | 同 | 恒等 ✓ |

腿 rc：solo/dom/tt/san=1（残余 F 留痕）、ref=0；判读以计数为准。

## 净结果

solo R=3/A=0＋dom R=3/A=0——Stringification 残簇双腿清空，solo F 收敛到已定谳接受的 1 artifact；tt/san/ref 三腿与刀105' 基线恒等（零漂移）。dom 余 10 散单（MutationObserver-document ×2／cross-realm ×2 优先）待后续刀。
