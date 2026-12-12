# 刀k359 · 流式物化 scoped registry 关联＋连接派发 scoped 反查蓝图与判读（2026-12-12）

- 刀面：domparsing `stream-html-custom-element.html` 29P/30F → 51P/8F（**+22P/−22F，newF=0**）；dom 全腿 3052P/368F/7T → 3061P/346F/7T，**changed=1/90 regression_rows=0**（另 zz-k356/zz-k357 残页 REMOVAL 记账＝判读后 sweep 出语料）。
- 刀体：两文件 +71/−4（part03.js 三处＋part15-positional.js 三处），终 bin `1eba1f807001b5045289813b49f0df66` @ 构建树＝k358 末树 `f0c735bfa`＋k359 刀面（amend 树 `496c3a73e`）；A/B 两腿同 bin 同窗。落库提交 `311d43f09`（rebase 并入对端 k300/xhre 五笔后推）。

## 1. 定谳（探针四轮，`evidence/k359-probes/` 存档）

BASE 30F 分五组（zz-k359-probe{,2,3,4} 四页 26 探针定谳；probe1/probe2 首轮 mkCE 漏 `define` 的假象经 probe3 bisect＋probe4 带 define 重勘证伪——探针子测逐个自带 define，勿依赖共享 helper 侧效应）：

- **A 组 ×18**（6 方法 × {replaceWithChildrenElements 保留 scoped / should use scoped / ShadowRoot registry}）＋**C 组 ×4**（detached scoped 前置构造 close 后 append）＝流式物化 registry 缺口：`_p15Materialize`/`_p15CloneSubtree` 壳创建恒 `createElement(tagK)` 落文档默认 registry，scoped 定义页构造不发生。
- **D 组 ×4**（misnested `<b><div><my-ce></b></div>` AAR 反应序）：树形重放正确（D1/D4c final tree 过）但移动反应零派发——会话 op 协议无 MV（move/reparent）op，`parser.rs` seen 表只发 unseen 的 E/T/C，已见节点父变更（AAR 重排）永不重发＝shim 活树不感知移动。引擎侧改造位（k360 候选）。
- **E 组 ×2**（adopted mid-stream registry ×2）：翻 ownerDocument 已对（probe E4b 过）但反应零派发＋物化 docK fallback 主文档；同 D 组 MV 缺口域。
- **B1r ×1**：`iframeWin.WritableStream` 未定义（per-realm 窗构造器暴露缺口）；B1d ownerDocument 断言独立过。
- **B2 ×1**：DOMParser 文档 ownerDocument 身份（B3：parsedDoc 目标 ownerDocument 读主文档）——与 E1 同根：plain-world ownerDocument getter 域。

## 2. 刀体（六处编辑）

修法选型：**createElement-with-option 创建时直构**优于 `__zwCeAttachForAdded` 事后升级（双 ctor 险；`_ceRunCtorInner` 幂等章已核）。

- part03 `_ceApplyConn` ns/nh 分支（k200 synthetic 臂后）＋plain 分支（k117f 臂后）各加 **scoped 反查臂**：主表/synthetic 域/doc-default 全 miss 后按元素生效 registry（own slot → 祖先 slot → shadow slot → doc default，`_zwCeResolveElementRegistry`）直取 ctor——createElement `{customElementRegistry}` 关联产物（own slot）与 scoped 容器未绑定子（解析走祖先 slot）的连接/断开派发面；主表与文档默认命中页零触碰（resolve 只在双 miss 后走）。
- part03 尾 `globalThis.__zwCeResolveRegistryOf` 导出桥（part01–06 闭包域函数不可跨域直达；undefined＝解析异常零 delta、null＝null registry 钉扎）。
- part15 `_p15Materialize`：container/docK 双 resolve，`regC359 !== regD359` 才设 regK359，createElement 显式 `{customElementRegistry}`（null 钉扎同制）；detached plain、模板 contents null 域、全局定义页同域零 delta。
- part15 `_p15CloneSubtree` regK 线程化（模板 contents 克隆位传 undefined＝inert 永不升级）。

探针验证（bin 1eba1f80）：S1/A2/A3/A1/C1/S3b/S3c/E2 全绿；S2/B1d/D1/P2 零 delta 面保持绿；递延面（D/E/B）照旧红——与定谳一一对应。

## 3. 判读（dom 全腿 A/B，同窗同语料）

judge（`judge-dom.txt`）：TOTALS 3052P/368F/7T → 3061P/346F/7T；changed 页仅目标页 +22P/−22F（newF=0 goneF=22）＋zz 残页 ×2 REMOVAL；**regression rows = 0**。目标页残 8F＝D×4＋E×2＋B1r×1＋B2×1（递延面，见 §1）。

## 4. 跨流挂账新发现（k360 候选，BASE 已在席非本刀造成）

k358R 验证锚 `7b8cfd1a9` **非当前 HEAD `f0c735bfa` 祖先**——k358R 后 pull 并入对端 k294..k299 引擎刀（part01 +245/part03 +305/part04 +100/part06 +61/script_gen.rs/testharness.rs +295/fetch_security.rs 新增）。BASE 腿（HEAD 树构建）关键页对账：fragment-context 70/11、insertion-logic 148/5、positional 132/10、custom-element 29/30 与 k358 账面恒等；**DSR 页 43P/6F（账面 49/0，−6P/+6F）＋sanitizer 300P/38F（账面 312/26，−12P/+12F）**＝合计 −18P/+18F（子测数同 49/338 仅 P/F 翻转＝非语料 vintage，k298 模板 contents 槽刀正中 DSR 页域）。BASE↔NEW 两页恒等＝k359a 零触碰；跨流回归挂 k360 刀（时序＋改动面＋BASE 在席三证，solo 复验待新刀窗）。

## 5. 保险腿与门禁

- tt 腿：**2963P/19F/16T——对 k358 账面逐位恒等**（守卫 EXIT=2＝腿内存在 F 的既有退出码；k355..k358 四连轮 tt 全恒等谱承，totals 锚＋dom 腿 regression_rows=0 双证）。
- 引擎 lib 测试（registry 钉扎面 part149/part162 等）：**stash 法 A/B 逐名恒等**——NEW 4640P/39F（98.28s）vs BASE（stash 退刀重跑）4640P/39F（52.89s），39 失败名 `comm -3` 空＝家基底（k294 账面 39F==39F 同章）非本刀造成；刀面恢复后 md5 双文件复核 OK。
- 探针页全 sweep 后全腿（zz-* 0 残留核过）；dom-NEW.log rc=1＝腿内存在 F 的正常退出码，按计数判读。
