# k402 VERDICT — namespace-selector 5F 刀（XML mime face 限定名查询）

日期：2026-12-16 · seat 2f0b70e1（k401 席续刀）· 判读 bin：见下（A 臂 = 冻结 k398 bin）

## 目标页

`dom/nodes/ParentNode-querySelector-namespace-tagname-attribute.html`（k394 parked 域）。
页形：`DOMParser().parseFromString(inline-XML, "application/xml")` → `_zwParsedDoc`（XML mime，
`_htmlDoc=false`）→ `querySelector` 8 子测。

## 根因（三族）

HTML 解析器重解析 XML 源串：tokenizer 视 `:` 为名字字符——元素 local=`cp:coreProperties`
（限定名整名）、attr local=`xml:lang`（前缀不拆）。

1. **F1/F2（tag any-ns miss）**：`matches()` tag 臂 `eq_ignore_ascii_case` 对限定名恒 miss
   ——`coreProperties`／`*|coreProperties` 返 null。
2. **F6（`[*|lang]` miss）**：node.rs any-ns 臂对 `xml:lang` local 整名比对恒 miss。
3. **F3/F7（应抛未抛）**：`_zwParsedDoc` qS 无 validity 门；`[xml|lang]` parse 层
   valid-never-match（返 null 而非 SyntaxError）。

## 刀面（五文件）

- `zero-dom query.rs`：thread-local `QUALIFIED_SPLIT` 守卫（默认关＝HTML 面逐点恒等）；
  tag 臂守卫下按 `:` 后 local 拆分；attr 名段命名 ns 前缀 parse 层拒（match 面不变、
  validity 面变 invalid、`:is()` forgiving 自然丢弃）；`selector_is_valid_dom_strict`
  ＝`:is()`/`:where()` 实参中性化（`*` 占位）后走既有全链。
- `zero-dom node.rs`：`any_ns_local_eq`（守卫＋存储 local 含 `:` → local 部比对）。
- `engine js_dom_bridge.rs`：`parse_html_element_json_qualified`（私有 impl 加
  qualified_split 参数，查询包 `with_qualified_name_split_if`）。
- `engine callbacks.rs`：新注册 `__zw_parse_html_query_xml`（url 恒 None——独立回调而非
  arg[5] 旗：宿主桥 filter_map 序列化无缺省参形态，跳槽位传 `''` 会翻 url 语义）＋
  `__zw_selector_valid_strict`。
- `engine part02.js`：`_zwQueryK402` 共享通道——XML mime（`!_htmlDoc`）strict 门
  （`DOMException SyntaxError`）＋ qualified 回调；raw 面（gEBI/gETN）绕门走旧回调；
  HTML mime 逐点恒等。

## A 臂基线（frozen bin 802b3dd3，k402-solo-a-baseline.log）

5F/3P：F = match selector without prefix / match namespace selector with universal prefix /
throws on specified namespace selector / match namespace attriubte selector with universal
prefix / throws on specified namespace attriubte selector；P = does not throw…if forgiven ×2 /
does not match attribute selector without prefix。

## 刀中途二度发现（solo 迭代实测）

1. **R186 根检测炸页（第一轮 B solo declared tests: 0）**：`parseFromString` XML 分支
   的根元素定位（part02 R186 段）以正则提取**根标签名**直查
   `d.querySelector('cp:coreProperties')`——tag 名非选择器文法，撞新 strict 门抛
   SyntaxError，页脚本顶层死（8 test 全不声明）。刀前该查询静默 miss → 冒号回退
   getElementsByTagName('*') walk 定位真根。修＝R186 站点走 raw 旗（守旧回调，
   A 臂行为逐字节恒等：前缀根 miss→回退 walk、非前缀根直查命中同旧）。全件扫描
   确认无其余 XML-mime 内部 tag 名查询点。
2. **doc 级 identity 断言（第二轮 B solo 5P/3F）**：throw 门 3 子测全绿后，3 个
   match 子测仍 F——`assert_equals(doc.querySelector("coreProperties"), target)`
   期望**同节点同对象**，而 doc 级 face 每查询产全新快照代理（gEBI 亦然）——
   R158 per-element wrapper 缓存（`_zwQWrapMap`，键 tag␟id␟outer）缺 doc 级臂。
   修＝`_zwDocWrapGet/Set`（XML mime face only；HTML mime 不缓存保持既有行为
   逐点恒等；gEBI/gETN 委托 qS/qSA 同池归一；上限 512 R158 同形）。

## B 臂 solo（bin c16c85b1，k402-solo-b.log）

**8P/0F rc=0**——目标页整页翻绿。A 臂同页 5F/3P（k402-solo-a-baseline.log）。

## A/B 电池（dom + domparsing 双腿）

发射纪律记档：CC 后台任务两次清理级联（600s 默认帽杀首发＋TaskStop 级联杀重发），
attempt1 残档存 `k402-a-chain.attempt1.out`（dom rc=143 零页无效腿）；attempt3 起
**setsid detached** 发射，双腿完跑。

| 腿 | A 臂（bin 802b3dd3） | B 臂（bin c16c85b1） |
|---|---|---|
| dom | rc=1 P=60680 F=129 T=6 | rc=1 P=59720 F=123 T=6 |
| domparsing | rc=1 P=3304 F=163 T=2 pages=88 | rc=1 P=3304 F=163 T=2 pages=88 |

判读（`k402-judge.sh`，`/^Fail /` 页键 comm）：

- **dom NEWF=0；GONEF=6**＝目标页
  `ParentNode-querySelector-namespace-tagname-attribute.html` ×5（solo 同 5F
  逐条恒等）＋同族页 `ParentNode-querySelectorAll-namespace.html` ×1（qSA 通道
  同刀修复的额外收成，B 臂 Pass `querySelectorAll with namespaced XML elements`
  确认）。**计分 −6F**（129→123）。
- **domparsing NEWF=0 GONEF=0**＝邻域零触碰，双腿完全恒等。
- Timeout 双臂恒等（dom 6/6、domparsing 2/2）。
- 目标页电池语境：A 5F/3P（与 solo A 逐条恒等）→ B **8P/0F** 整页翻绿。
- ΔP=−960 算术闭合：+5（目标页）+1（qSA 页）+2（idlharness 组合态增益，F 恒等
  3/3）−968（`Range-mutations-dataChange/replaceData` 双页截断抖动＝已知噪声页，
  FailA=0 FailB=0 纯 Pass 行数差）。

## 归因注记

B bin（c16c85b1）＝**组合态**：本刀 5 文件＋k400 席同 clone 在飞 WIP
（html5ever-local tree_builder 选项＋parser.rs 签名扩参＋engine Cargo.toml 依赖，
编译期两度撞他们中间态：let-chain edition 错、6 参调用点未跟上——守望器轮询至
其修复后构建）。电池 NEW-F 若越出本刀面域，按兄弟流漂移归因（battery-leg-red-
crossstream-rebase-drift 判例：solo 绿＋改动面＋时序三证）。本席提交仅含本刀
5 文件 hunk（bridge/callbacks 分 hunk 暂存，其余 4 文件全 k400 域不碰）。

