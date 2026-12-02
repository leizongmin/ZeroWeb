# s10k64 刀52：san 残池 boolean-defaults 簇——comments/data attributes 2F 清零

日期：2026-11-28。刀体 commit `cc021b151`（发射号 `05c48e3a7`，rebase 重放号变，part13 blob `3e642d5a0` 恒等复核）（单文件 `crates/engine/src/js_dom_shim/part13-sanitizer.js`，+35/−49）。发射 bin `5dd6b6c23b04`（提交域字节，链后 md5 复核恒等）。刀号：**刀52**（s10k63 起十进制续编）。

## 刀位与基线

控制面挂账池：san 残池 9F 中 `sanitizer-boolean-defaults.html` **comments＋data attributes 两 test**（锚 769P/9F/0T＝chain63 刀51 收账态）。

corpus ground truth（`comments` 4 断言组＋`data attributes` 13 断言组，`div.setHTML/setHTMLUnsafe` 双脸）：

- comments：L36 `try_safe({sanitizer:{}})` 期望**剥**（canon `get({}).comments===true` 是 get() 钉面但 runtime 期望剥除）。
- data attributes：L69 `try_unsafe({sanitizer:{}})` 期望**保**（data 测试现行首停点）；L70 `try_safe({sanitizer:{}})` 期望**保**；L91/L92 `{attributes:[]}` unsafe 保／safe **剥**（canon 补写 `dataAttributes:true` 与 runtime 期望错位）。

## 探针定位（zz-s10k63-probe-bool，跑后已删）

18 断言 C1-C8/D1-D10 solo 跑：真失败 C6（safe `{}` comment 保留，期望剥）／D5（unsafe `{}` data-foo 剥，期望保）／D6（safe `{}` data-foo 剥，期望保）／D10（safe `{attributes:[]}` data-foo 保，期望剥）；C2/C5/C1/C4/D1/D9 为 dump/极性伪影。三键根因同一：**runtime 漏斗消费 canon 布尔而 corpus 按 raw dict 显式真值/方向判定**。

## 根因

1. canon 对 `{}` 缺省补写 `removeAttributes=[]`（get() 方向面钉，对应 corpus L86 注释「empty dictionary adds a removeAttributes key」）＋`comments=true`——共享过滤臂 comments 按 `cfg.comments` 判→safe `{}` 误保留。
2. canon 对 `{attributes:[]}` 补写 `dataAttributes=true`（L398，get() 方向面钉）——data 臂按 `cfg.dataAttributes !== true` 判→safe 误保留／unsafe `{}`（`dataAttributes` undefined）误剥除。
3. k⑭（s10k14）parseHTML 漏斗已用 marks 语义（`__zwCommentsExplicitTrue`／`__zwDataAttrExplicitTrue`）局部覆写，setHTML 共享臂未跟进。

## 修复

- canon 新增 `__zwNoAttrDirection` 印记（raw 无 attributes/removeAttributes 成员——`{}` 形）。
- comments 臂 safe 面按 `!cfg.__zwCommentsExplicitTrue` 判，unsafe 面保留 canon 布尔（unsafe `{}` 期望保留、显式 false 剥除）。
- data 臂双漏斗分流：safe＝`__zwDataAttrExplicitTrue || __zwNoAttrDirection || allowHit(全局/per-element)`；unsafe＝`dataAttributes !== false || allowHit`（basic-filtering 四脸同期望树：`{attributes:[], da:false}` 全剥、`{attributes:['data-x'], da:false}` 仅 data-x 保留）。
- k⑭ parseHTML 漏斗 `_zwK14StripComments` 预剥离与局部 `dataAttributes` 覆写失去消费臂，删除（共享臂承接同语义；parseHTMLUnsafe unsafe 脸走 canon 门保留不变）。

## 判读（chain64，18:26:42Z→18:44:55Z，pid 2661188，四腿）

| 臂 | 锚 | 实跑 | 归因 |
|---|---|---|---|
| san 全臂 | 769P/9F/0T（chain63） | **771P/7F/0T** | ΔP+2=ΔF−2 闭合；翻面恰 boolean-defaults comments＋data attributes、**新回潮 0**；余 7F＝parseHTML 2＋svg-animate 1〔SMIL 挂账〕＋tree-construction 2＋inert-document 2 |
| dom 臂 | 57222P/361F/12T（chain63） | **57451P/361F/12T** | F·T 计数恒等；P+229＝Range-mutations 截断落位带（361F 全 ranges 族既知形） |
| tt 臂 | 2290P/14F/18T（chain63） | **2290P/14F/18T** | 逐位恒等；14F 全 zz 探针家族（s10k27/28/55/56＋knife3b2）＝真实池 0F 维持 |
| ref 臂 | 725/725 | **725/725**（Layout 521/521＋Text 204/204） | 逐位恒等 |

腿 rc 留痕：san rc=2／dom rc=2／tt rc=2／ref rc=0；发射断言 `5dd6b6c23b04` 过＋链后 md5 恒等。提交前单页快检：boolean-defaults 2 test 全 Pass＋blast radius 三页（basic-filtering 162P/0F／config 71P/0F／parseHTML 26P/2F 既知残面）零漂移。语料页即常驻回归（sanitizer-boolean-defaults.html 全绿）。

census：+2 → **84,390，距 DC-3 校准线 ≥94,093＝9,703**。
