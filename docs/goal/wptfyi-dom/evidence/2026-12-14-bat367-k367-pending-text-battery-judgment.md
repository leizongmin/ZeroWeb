# bat367 判读收账：k367 链（pending-text 25F 收口）双臂五腿电池

**2026-12-14 · ZeroWeb-3 clone，wptfyi-dom 席**。k367 三连刀（`c833a7151` 主刀
part01/03/04/05/06/15 → `d86fd45c7` k367b part06 textEl 回落臂 host 同步 wire →
`c3ded7421` k367.1 part06 handle 域宿主同步）12-13 已落库，solo 定谳在案
（pending-text 23F→4F→3F；commit message 引 r1 电池 dp 腿 newF stream-append-html
style 面，返修两连收口），双臂电池判读本轮补齐收账。

## 1. 臂构造（与 k368 文件翻转法的差异）

k367 链落库前后窗内兄弟流五刀（k371/k307/k308/k309/k310）触及**同一批 shim
part 文件**（part01/03/04/05/06），`c833a7151^` 文件翻转会把异流刀字节误装进
BASE 臂。故 BASE 构造改**链补丁逆序逆施**：

```
for c in c3ded7421 d86fd45c7 c833a7151; do
  git show $c -- crates/engine/src/js_dom_shim/ | git apply -R
done
```

scratch 预演三补丁全 clean（part06 两 hunk −2 行 offset，余精确）；BASE 树字节
门＝part01 `_mo_any_wants_char_old_deep` 计数归零 + `刀k367 A1` 归零 +
part06 `__zw_set_text_handle` 回落臂数 5（仅既有臂，k367.1 新增臂数已除）。
NEW 臂 `git checkout HEAD -- <6 files>` 恢复。逆施后残余 diff 全集＝k367 链
45+18+16+4+28+61 变更行（逐文件对账无异流 hunk 混入）。

## 2. 字节绑定

- 发射锚 HEAD `2284d85fe`（pull --rebase 后 origin/main tip）；树非 untracked
  零脏；发射门禁（脚本内 gate）：树净 + HEAD 恒等 + solo NEW 面确认完成。
- 探针双 sweep：domparsing 语料遗留 `zz-k367b-bisect.html`（前席 fix-verify
  残留）sweep 至 /tmp/k367b-work/probes-hold/；其余四腿语料 zz-* 零命中。
- 双臂 bin md5 逐腿 LEG-END 绑定（见 bat367-battery.log）；BASE/NEW bin 内嵌
  `_mo_any_wants_char_old_deep` marker grep 计数臂门（BASE=0/NEW≥1）见 log
  `BASE bin marker grep` / `NEW bin marker grep` 行。

## 3. 前置 solo（NEW 面）

`make testharness-domparsing FILTER=stream-html-pending-text`（00:44，bin
`7625f173`）＝**23P/3F rc=2**（余 3F＝D 族 script 阻塞 flush 时序 2 案＋
B′ template.content mock 观测面 1 案，k367 勘形定性顺延族）——对 k368 时代
BASE 面（1P/25F）恰 **22 行 F→P** 预期吻合。

## 4. 电池结果（BASE vs NEW1，bin `39931623` / `7625f173` 逐腿恒定）

| 腿 | BASE | NEW1 | 判读 |
|---|---|---|---|
| dp | 3159P/248F/7T | 3193P/214F/7T | +34P/−34F，逐行 F2P=34、P2F=0、newF=0、T 多重集恒等 |
| tt | 2963P/19F/16T | 2963P/19F/16T | 逐位恒等 |
| san | 1641P/413F/7T | 1641P/413F/7T | 逐位恒等 |
| wc | 22009P/277F/10T | 22009P/277F/10T | 逐位恒等 |
| dom | 60516P/130F/6T | 60526P/131F/6T | **1 行 P2F**（见 §5）＋P 抖动全落已知截断族 |

dp 逐行 changed-set（7 页全 stream 域、零他页漂移）：
- `stream-html-pending-text.html` **22 F→P**（刀面目标页；BASE 1P/25F → NEW 23P/3F）
- `stream-append-html.html`／`stream-append-html-unsafe.html`／`stream-fragment-context.html`／`stream-html-reentrancy.html`／`stream-html-unsafe.html`／`stream-html.html` 各 **2 F→P**（跨页增益，与 k367b commit 记录的 style 重评估 P2F 返修史吻合）

BASE 臂五腿与 k368 时代落地面逐位恒等（dp 248F 对 k368 记账 259F 的 −11 全数归因
`zz-k367-probe`/`zz-k367-probe2` 探针页 11 行——当时「双臂恒等剔除记账」项，本轮发射前
已 sweep，逐页 F 直方图 diff 恰该两行）；异流五刀（k371/k307/k308/k309/k310）对 dp 面零扰
＝BASE 构造（链补丁逆施）保真直证。

字节绑定：BASE bin 内嵌 `_mo_any_wants_char_old_deep` marker grep **0**、NEW bin **11**
（battery log `BASE/NEW bin marker grep` 行）；双臂 bin md5 各自五腿恒定。

## 5. dom 腿唯一实质漂移＝PI 属性写重记录 P2F（k367.2 收口）

`dom/nodes/processing-instruction-attributes.html :: Processing instruction attribute
mutation from html-parser`：BASE/k368-base 两代 Pass → NEW 恒 Fail（solo 复跑确定性
Fail；其余 ±28P 全落 Range-mutations dataChange/replaceData 双页已知截断抖动族，
F 多重集恒等、T 恒等）。失败形态 `assert_equals: expected 1 but got 4`＝PI
setAttribute 单 op 投 4 条 characterData record。

归因链（探针＋双级 bisect）：
1. 探针页 `zz-bat367-pi-probe.html`（判据体恒 F 形带 dump）：4 条记录全
   characterData/target≡pi/oldValue=null/data 已更新。
2. 链内 commit bisect：BASE(+链逆施)=**records=1** → +`c833a7151`=**records=4** →
   +`d86fd45c7`/`c3ded7421` 恒 4＝**单提交归属 c833a7151**。
3. 文件级 bisect（part01 前置 + 单文件）：**part01+part03 即 4**＝part03 `_write`
   k367 新臂（plain/M 家族 CharacterData 写穿透记录面）为唯一多发射源——解析面 PI
   一次 setAttribute 三次穿 `_write`（BASE 该臂静默，仅 PI 伪属性层发恰 1 条）；
   part04/05 深化 oldValue 判定、part06 textEl 回落臂均不触发。

根因＝该臂对 PI（nodeType 7）无让位门：PI 属性写的记录面归 PI 伪属性层
（part04 PI setAttribute 显式 `_mo_notify` 等），`_write` 臂的父身份动态投递对
PI 数据重写属重复发射。修复（刀k367.2，刀体 `07cd86d74`＝rebase 前
`ab2a6d3dc` 同字节）＝臂内 `n.nodeType === 7` 早退让位，Text/Comment 增益面
不入此分支零扰。

fix-verify 三绿（02:39–02:42，固定树）：探针 records=1；PI 判据行 Pass（页余
1F＝BASE 已有 `Valid pseudo-attribute "a=\">\""` 在案旧红）；`FILTER=stream-` 七页
逐页与电池 NEW 臂恒等（pending-text 23P/3F ＋ 六增益页逐页恒等）。

## 6. NEW2 终形臂（固定树＋k367.2，bin `71c22a11` 五腿恒定，02:42–03:23）

| 腿 | BASE | NEW2 | 判读 |
|---|---|---|---|
| dp | 3159P/248F/7T | 3193P/214F/7T | **+34P/−34F 与 NEW1 逐行同集**（pending-text 22＋六 stream 页各 2），零漂移 |
| tt | 2963P/19F/16T | 2963P/19F/16T | 逐位恒等 |
| san | 1641P/413F/7T | 1641P/413F/7T | 逐位恒等 |
| wc | 22009P/277F/10T | 22009P/277F/10T | 逐位恒等（zz-k362-probe＝k362 轮遗留语料页，双臂同在恒等，记账非本轮污染） |
| dom | 60516P/130F/6T | 60513P/130F/6T | **F 多重集与 BASE 恒等（newF=0/F2P=0）**，PI 行 Pass；dP=−3 全落 Range-mutations dataChange(+28)/replaceData(−31) 双页已知截断抖动族；T 6=6 |

PI 行三重锚直证（`Processing instruction attribute mutation from html-parser`）：
BASE **Pass** → NEW1 **Fail**（k367 唯一 P2F）→ NEW2 **Pass**（k367.2 让位守卫复位）。
NEW2 bin 内嵌 `_mo_any_wants_char_old_deep` ×11（k367 增益字节在）＋守卫后字节，
LEG-END md5 `71c22a11` 五腿恒定＝判读域闭合。

## 7. 终裁

k367 链（三连刀）＋k367.2 收口定谳 **CLEAN**：
- domparsing 面 **+34P 净增**（25F 目标页 22F→P＋跨页增益 12F→P；dp 3159P/248F/7T→3193P/214F/7T），newF=0、newT=0；
- k367 主刀引入的唯一 P2F（PI 属性写重记录）由 k367.2 nodeType 7 让位守卫消除，dom 保险腿 F 多重集对 BASE 恒等；
- tt/san/wc 三保险腿逐字节恒等＝绊线零触发；
- k367.2 修复不入 dp 增益面（NEW2 dp 与 NEW1 逐行同集）＝守卫零误伤直证。

