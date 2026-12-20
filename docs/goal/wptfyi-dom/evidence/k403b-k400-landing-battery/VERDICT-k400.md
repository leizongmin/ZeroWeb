# VERDICT k400 — sethtml-tree-construction rwc parse-time 路由面落库（rebase 组合态）

刀号 k400（wptfyi-dom 06 DOM 与 Shadow DOM · sanitizer-api sethtml-tree-construction 族）。
2026-12-17 落库轮（本席接手前席在飞 WIP——前席已完成刀面＋WIP 态 A/B 电池，本轮 rebase 到
origin/main 组合态后复验落库）。

## 落库线与冻结 bin

- 前席 WIP 态电池（HEAD=521dd262，bin A=802b3dd3 / B=d6fdc83f）：san +20P/−5F/−2T
  （GONE-F=5 全目标页、NEW-F=0）、domparsing/trusted-types 双臂恒等。证据
  `k400-sethtml-rwc-route/`（判读件＋solo 126P/0F）。
- 本轮 origin/main 前进 76 笔（対端 k342/k383/k403-popovers/k405/k406/k407 落库、
  k408 在飞他树），共享面 part03/part05/bridge/callbacks hunks 与本刀全部不相交，
  cherry-pick 零冲突。落库线：origin/main(3d4562ced) → k403b(30f7a3ce3) → k400(1436bd70d)。
- 本轮组合态复验电池：A=origin/main 冻结 bin `cb8613b6e6482a269ef65a2a54769ced`、
  B=HEAD 冻结 bin `9b8eb6105da0454f7fc4efd6f3dfa587`，同树先后构建、delta 恰本流两刀。
  判读件见本目录（battery-chain-{a,b}-summary.txt＋battery-fset-*.txt＋battery-gonef/newf-*.txt）。

## 根因（前席定谳，本轮复核维持）

post-parse splice＋serialize→reparse 回环无法表达路由形：tc88 期望
`[tbody[tr[td]], "x"]` 源序（foster 件 b 与 table 后 c 合并不可串域稳定达成）、
tc119 svg>div-html 经外来内容 breakout 弹出。上游 chrome/firefox/safari 语料全绿
（wptfyi-cache s=O）＝规范行为。sanitizer 规范树构建期语义须 parse-time 实现：

- unwrap 目标**正常打开**（插入模式机器完好）
- 插入路由到栈上最深目标的父（目标子树外）
- pop 时剩余子就地提升

k401 定谳（AAA 12F＝builder 物化错形、post-parse 不可达）同向印证。

## 刀面（前席字节，本轮原样落库）

- **html5ever-local tree_builder**：`TreeBuilderOpts.san_unwrap`（`SanUnwrapCfg`/
  `SanUnwrapTarget`——bare=HTML ns 精确、qualified=ns+local）；`appropriate_place_for_insertion`
  路由改道；`san_rwc_nonempty` R1 非空记账（trace 同步）；TreeBuilderOpts 去 Copy。
- **zero-dom parser**：`DomBuilder::with_san_unwrap`＋`into_document` 终树 splice
  （`san_splice_unwrap_targets` 深先序——嵌套双目标逐级提升、template contents 域、
  提升子 parent 指针同步改指接位父）。挂解析完成点而非 sink.pop：pop_until 族裸弹栈
  不通知（tc104 td 经 close_the_cell）＋EOF 未闭合目标（tc87）pop 挂点结构性漏盖，
  终树 splice 全路径闭合。
- **engine bridge**：`DomMutation::SetInnerHtmlUnsafe`/`SetInnerHtmlOnHandleUnsafe` 加
  `rwc_targets: Option<String>`（JSON `[[ns|null,"local"],…]`，`parse_san_unwrap_targets`
  反序列化失败回落 None＝常规解析）；`parse_html_fragment_with_scripting(_materialized)`
  签名加尾参，全既有调用面补 None（零漂移）。
- **shim**：part13 资格门 `_zwSanRwcEligible`（rwc-only 配置分型判据——allow 方向
  presence 即操作面、remove 方向空数组 no-op 缺省；目标全表族/svg/mathml 限定；输入
  清单干净正则保守近似，任一不确定回落既有 mock 管线＝字节安全）；`_zwSanRwcTargetsJson`
  线格式。part05 `_zwSetHtmlUnsafeImpl` 第 5 参＋写臂 `__zw_set_inner_html*_unsafe`
  第 3 变体；part03/part05 视图深臂 `_zwMBuildBodyTree`/`_zwFragmentAddedUnsafe` 第 7/4
  参透传（视图与写链同源解析——raw 视图＝视图/引擎分裂）。
- **常驻钉测**：`crates/dom/tests/k400_rwc_route_shapes.rs` 4 形（tc88 路由源序、tc87
  空目标 foster 保持、tc28 adoption tbody foster 保持、p1_b 基础 unwrap）——纯解析链
  隔离，不经 JS 桥。

## 组合态验证（本轮）

- solo（B bin）：目标页 sethtml-tree-construction **126P/0F**；k403b 面
  stream-html-with-trusted-types-adopt 24P/0F＋zz-k403-probe 7/7P（rebase 无扰）。
- 常驻钉测 4/4；k362 template pins 1/1；k407 上游新钉测 5/5；subtree_deep_json 3/3。
- 拼接体 node --check 过（37 part bridge 序，13.8MB）。
- A/B 电池三腿（san/dp/tt）：见下节（本轮实测填）。

## 电池判读（组合态，本轮）

三臂数字（P/F/T）：

| 腿 | A `cb8613b6`（origin/main 3d4562ced） | B `9b8eb610`（＋k403b＋k400） | B' `1d7380cb`（B＋同 realm 回归修复） |
|----|----|----|----|
| sanitizer-api | 3373/81/6 | 3380/74/6 | 3372/74/7 |
| domparsing | 3304/163/2 | 3317/150/2 | 3322/145/2 |
| trusted-types | 2946/26/18 | 2946/26/18 | 2946/26/18 |

ΔP 判读（A vs B，落库双刀净效果）：

- san +7P/−7F：GONE-F=7＝sethtml-tree-construction 5 子测（tc88/89/90/91/119，
  k400 面）＋zz-k403-probe 2 行（P1/P6——k403b 探针在 A 臂预期 Fail＝双面翻绿
  直证）、**NEW-F=0**。
- dp +13P/−13F：GONE-F=18 全部为 stream-html-with-trusted-types-adopt.tentative.html
  （k403b 面）；NEW-F=5＝all-stream-methods-with-trusted-types-no-policy.html
  head/html 惰性文档接收者——k403b per-doc head meta 轻扫把 noBC 文档误判出域
  （语料契约「enforcement still applies since it's the same global」＝noBC 文档
  继承创建侧 settings object）→ 同 realm 回归修复（见下）。
- tt 双臂 F/T 多重集逐字节恒等（本流两刀不触 tt corpus 面）。

B' 终态判读（回归修复 `part06` 两工厂盖 `_zwDocSameRealm` 章＋part14 门恒等
比对分支；链 battery-chain-b2-summary.txt，判读件 battery-{fset,tset,gonef,newf}-b2-*.txt）：

- **dp GONE-F=18 / NEW-F=0（vs A）**，F 集＝B 减去恰 5 条回归行、Timeout 恒等
  ——回归完全闭合。
- san F 多重集与 B 逐字节恒等（NEW-F=0 维持）；P−8/T+1＝
  `trustedhtml-unvetted-parser-options-default-createHTML.html` 单页整页超时
  （兄弟 workspace cargo test＋clippy 质量门禁链争抢窗 01:47–01:55，已知
  wobble 族非回归——F 恒等为权威，页与本流刀面无关）。
- tt F/T 多重集与 B 逐字节恒等（2946/26/18）。

修复后 solo（fix bin 1d7380cb）：no-policy 页 38P/0F（原 33P/5F）、
stream-TT-adopt 24P/0F 保持、zz-k403-probe 7/7P 保持。

补遗（收账 commit 后追加）：

- wobble 页 solo 复跑实锤：fix bin 单独跑
  `trustedhtml-unvetted-parser-options-default-createHTML`＝**180P/0F/0TO**
  （`solo-fix-wobble-page-180P.log`）——电池 b2 臂该页 Timeout 确证为争抢窗
  伪影（A/B 臂同页均 180P），非 bin 行为差异。
- 笔误记档：回归修复 commit `c639e948b` message 验证段「san/tt 与 B 臂逐字节
  恒等」表述不精确——san 腿实为 **F 集与 B 逐字节恒等**（T+1/P−8 见上节
  wobble 定性），tt 腿才是全行逐字节恒等；精确数字以本 VERDICT 与 master.md
  为权威（已推送，不强推改写）。

bin↔source 绑定：A=3d4562ced、B=1436bd70d 组合态、B'=f47f97143 内容（B＋
part06/part14 修复；bin 构建时该内容尚在工作树未提交，落库后 tree diff 15da5ba12
vs f47f97143 为空＝内容恒等）。

## 边界与挂账

- AAA 12F（sanitizer-in-adoption-agency）**不在本刀**：builder 物化 AA 错形仍待
  parse-time builder 面修复；zz-k401-aaa-probe 16 子测仍为后续验证语料（挂账承接）。
- 挂账探针缺陷记档：zz-k400-probe.html 4/5 子测 assert 用数组恒等比较（GOT==EXP 仍
  Fail）——探针页为本地未跟踪 scratch，不以之为绿信号；目标页与电池判读为权威。
- dom corpus 腿本轮回路未跑（本刀资格门缺省回落＝既有面字节不变；domparsing 腿覆盖
  innerHTML 族；组合态 dom 面由例行 watch 轮全量腿覆盖）。
- engine Cargo.toml 新增 `html5ever = { workspace = true }`＋`markup5ever = "0.38"`
  （rwc 目标表类型，与 dom crate 同版本对齐）。
