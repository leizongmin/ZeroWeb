# s10k119 · 刀109' dom 散单四页四刀面——双臂 A/B 电池收账证据（2026-12-01）

## 刀体

- 提交 `aacde74bc`（发射/判读号 `e30bfdbf6`，基 `a0dae8b39`＝origin/main；commit-first＋lei-pre-commit-guard 子执行体扫描 6 文件 245 新增行 0 发现 0 提醒 PASS）。**rebase 号变补注**：判读后上游 `b4c3126e6`（刀106 command/commandfor）并入致 pull --rebase 号变 `aacde74bc`——六刀面文件中仅 part01.js blob 变（`88e981783c`→`a5118d1fce`，上游 command 激活 hunks ~2105-2340 与 Face A ~3163/4616 域不相交），HEAD 复验 bin `dc0df88205a6` 四靶页 solo `Document-URL` 1P／`remove-and-adopt-thcrash` 1P／`no-focus-events` 2P／`click-on-absolute-pseudo` 1P 全 0F rc=0×4＝判读自动闭合（刀107' 补注先例）
- 六文件：`part01.js`（Face A）/`part01b.js`（Face C）/`part06.js`（Face B＋Face D）/`script_gen.rs`/`pipeline/mod.rs`（Face D 引擎侧）/`testharness.rs`（Face D runner 侧）

## 双臂 bin 与字节绑定

- arm A（父基 `a0dae8b39` detached 构建）：`ed4034050f163dbd3537991272c91d3b` → /tmp/k109-armA.bin
- arm B（刀体 `e30bfdbf6` 重建）：`6d146949dc1e1338a59c3e771c6e73ce` → /tmp/k109-armB.bin
- 两臂构建日志均含 `zero-engine`+`zero-wpt-runner` Compiling 行（buildA 8 行 41.7s / buildB 6 行 48.0s，非缓存陈旧）
- 字节绑定断言（python 原始字节计数；**grep 对该 132MB bin 静默失效零输出——grep -c 形态返回空，勿用于 bin 特征串核**）：

| 特征串 | A | B | 归属 |
|---|---|---|---|
| `zwiframehop` | 0 | 2 | Face A hop 前缀 |
| `@zwpw=` | 0 | 1 | Face D runner 编码 |
| `data-zw-pseudo` | 0 | 2 | Face D pipeline 属性 |
| `_fzAnc` | 0 | 8 | Face B 祖先链 |
| `_zwOpenDoc` | 0 | 10 | Face C 弹窗 stub |
| `_zwPseudoTarget` | 2 | 9 | A 侧 2＝父基 part05.js:19906 reader 既有；producer（part06 6 处）仅 B |
| `X-Zero-Final-URL` | 4 | 7 | 双臂均有＝R360 既有头，Face A 复用非新名 |
| `CSSPseudoElement` | 1 | 9 | A 侧 1＝CSSOM 既有 |

- 发射器 /tmp/k109-ab-battery.sh md5 `bf712b19b3492471594ea950f9090821` chmod400 mtime 00:46 先于发射；腿序 solo/dom/uievents/tt/san/ref，test-guard 每腿限流；真脚本 pid 3231407，A 臂 00:46:26→01:23:58Z、B 臂 01:23:58→18:00:41Z（总 ~75min）
- 中途 CC 老实例退出误标任务 stopped（通知称未完成）——进程树实际存活按原计划推进完毕（孤儿推进＝预期协议现象）

## 六腿判读（B−A）

| 腿 | A | B | F 集 comm | 判 |
|---|---|---|---|---|
| solo | 2716P/1F | 2716P/1F | R=0/A=0 | 恒等零漂移 |
| dom | 60212P/16F/3T | 60419P/7F/3T | **R=9/A=0** | 4/4 目标翻绿 |
| uievents | 2035P/192F/85T | 2035P/192F/85T | R=0/A=0 | 恒等零回归 |
| tt | 2289P/15F/18T | 2289P/15F/18T | R=0/A=0 | 恒等零回归 |
| san | 773P/5F | 773P/5F | R=0/A=0 | 恒等零回归 |
| ref | 725P/0F（Layout 521/521＋Text 204/204） | 同计数 | — | 恒等零回归（字节差＝计时行噪声，计数面恒等） |

## dom ΔP=+207 全量归因（闭合）

- **+198＝已知截断噪声**：`dom/ranges/Range-mutations-dataChange.html` +100（695→795）＋`Range-mutations-replaceData.html` +98（696→794）——逐页 Pass 行数 diff 定位，属 dom 腿逐文件判读基线既有的巨页截断抖动（±150+），非回归
- **+9＝刀效应**（与 F 集 comm R=9 恰闭合，−ΔF==ΔP 对转恒等）：
  - 4 目标页各 +1（F→P 对转）：`dom/nodes/Document-URL.html`（Face A）、`dom/nodes/remove-and-adopt-thcrash.html`（Face C）、`dom/events/no-focus-events-at-clicking-editable-content-in-link.html`（Face B）、`dom/events/click-on-absolute-pseudo.html`（Face D）
  - 探针页翻绿行：`zz-k109-pseudo-probe` 3 行（`intel:Element.pseudo=undefined→function`、`intel:pseudo-call=method-missing→object`、主子测 `Click on pseudo-element that disappears on mousedown`）、`zz-k109-redirect-probe` +1、`zz-k109-focus-link-probe` +1

## dom B 臂残余 7F 构成（全部非刀目标）

- 2 既有红：`keypress-dispatch-crash`、`idlharness.any.js @@unscopables`（已定谳接受）
- 5 探针 intel 行（页已删）：`zz-pseudo-probe intel:zw-pseudo-count=2`＋second/shape 两页 4 行 intel（合成节点 shim 树可见性双视图不一致面——qSA 双计 vs childNodes 单计 vs outerHTML 排除 synthetic，已知保留面非上游语料行为）

## 探针页处置

5 页（redirect/focus-link/pseudo/pseudo-shape/pseudo-second）判读后全删（wpt-data gitignored，未入库）；树净。

## census 口径

DC-3 census 87,646（快照口径未重跑）；本轮方向增益 **+9 行**（4 目标＋2 探针页 5 行——探针行不入上游语料口径，入快照口径的真实增益以 4 目标页 +4 行计＝census 87,646+4→**87,650**；距验收线 ≥94,093 余 6,443〔＝94,093−87,650〕）。tt 上游 1 行跨流挂账不变。

## 附：电池日志（/tmp，易失）

k109{A,B}-run.log 六腿 EXIT 行已转录上表；dom/uievents 腿 F 集明细在判读窗口 comm 产出（R/A 集计数已录）。B 臂 uievents 腿 19min 贴 1200s 限完成（A 臂 18min）——限值再紧会被杀成空日志假绿，后续 uievents 腿建议 1500s。
