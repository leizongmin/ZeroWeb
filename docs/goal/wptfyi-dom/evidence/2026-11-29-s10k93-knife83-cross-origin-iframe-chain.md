# 刀83 · 跨源 iframe 三跳链三缺口＋dom 页面级 wpt 替换 — 收账（s10k93）

日期：2026-11-29
刀体 commit `3a32c4e5f`（6 文件 +201/−49，guard PASS 0 发现 0 提醒）
二进制：solo 判读域 `58e68a6f1639dcfec671562c3a804785`（提交域 `-p` 形状）；电池腿内判读域 `e8787ef58b14cb872d8263bf6e2a4a18`（make recipe `--bin` 形状重建——chain13 先例「`--bin` vs `-p` 调用形状差＝语义同源」，树净 make 重建复现恒等＝provenance 闭合）

## 刀面（6 文件）

| 文件 | 职责 |
|---|---|
| `part02.js`（+37） | AbortSignal.any 真实现——part16 刀80 idl 表桩（调用即 Illegal invocation）→ `_zwDependents` 依赖级联订阅（abort steps 源先依赖后 BFS 序，与 M2-S8 Request-clone 同通道）；iterable 逐项 AbortSignal 校验先于任何 abort 处理（spec sequence 转换步）；首个已 abort 源以自身 reason 同步 abort；空 iterable → 永不 abort 裸 signal |
| `part01.js`（+19/−6） | ①R177 frames 代理工厂化 `_zwMakeFramesProxy(getDoc)`（get 现查语义逐字保留，embed/object named access 臂原样）；②R206 形参表尾加裸 `frames`＋fn.apply 实参尾加 `win.frames` |
| `part05.js`（+11） | ①win literal 加 `frames` own getter（lazy 单例 `_zwMakeFramesProxy(function(){return doc;})`，保 identity 稳定）；②R373 iframe realm AbortSignal 包装补 `.any` realm 转发（同 abort/timeout 显式转发口径） |
| `part03.js`（+18） | 合成节点 HTMLElement.click()——`_zwWireLocalEvents` 装配（docEl/body 共用）：fire click（MouseEvent bubbles+cancelable）经本节点 dispatchEvent（listener 面复用 `_zwDispatchLocalDoc`）；解析树元素不受（part04 proxy click trap R313 disabled 门已存在） |
| `testharness.rs`（+90/−37） | run_dom_cases 两分支插页面级 wpt 替换（`{{location[scheme]/[host]/[port]/[path]/[server]}}` 五 token＋既有静态 token 集委托）；锚点谓词块抽 `testharness_page_anchor()`（谓词语义逐字保留） |
| `testharness_py_routes/mod.rs`（+26/−6） | dispatch 静态回退臂扩 `.sub.js‖.sub.html` per-request 上下文替换（upstream wptserve `.sub.*` 服务端全集替换语义；html/css 池 wave 由其门哨判读） |

## 根因链（三缺口＋替换层）

四页 T 自 master.md 刀71/72/75 行（11-28，重启前）恒在——**刀81「主机重启环境回归/www1 别名失效」归因翻案：恒在语料缺口＋引擎缺口，非环境回归**。

1. **abort-signal-any-crash**（零 token 零 iframe）：页脚本首行 `AbortSignal.any(...)` 抛 TypeError → async 中断 → `classList.remove('test-wait')` 不可达 → 完成探测恒扣 → 页 Timeout。缺口①修复后 Pass。
2. **incumbent-global-1/2 三跳链**（www1/www2 跨源 iframe postMessage 回环）：链顶页 `{{location[scheme]}}://{{domains[www1]}}:...` src 无替换 → iframe 源错 → 链断（替换层补）；子帧裸 `frames` 形参无名落穿顶层集 → `frames[0]` 恒解析子帧自身 win → `getTheListener` undefined＋sendclick 错投（缺口②修复）；`frames[0].document.body.click()` TypeError（合成体全缺 click，listener 已注册不执行——m2 探针 `stage:click-throw` 实证，缺口③修复）。三跳链尾：subsub self-post "respond" → else 分支 `{actual: e.origin, expected: parent.location.origin}` → parent 塌缩 globalThis 直达链顶 → 两臂同读 `globalThis.location.origin` 恒等 → 断言过。
3. 假绿形态存档：缺口②单修后（pre-frames bin）chain1 曾「全链 Pass」——实为 `frames[0]` 错投子帧自身、listener undefined、终断言 `assert_equals(undefined, undefined)` 恒真退化通过。断言纪律优先：frames 修复落地后该假绿翻真 Pass（断言两侧塌缩恒等，语义浅化见挂账）。

## solo 判读（`58e68a6f`）

- m2 仪器链（zz-k83-m2-parent/subframe/subsub，stage 嵌测试名）：frames 修复前 stall 断点序列 `getTheListener=function → click-listener-added → click-throw:TypeError`（定位缺口③）；修复后全站通终断言 Pass。
- 三真语料页：abort-signal-any-crash **Pass**、incumbent-global-1 **Pass**、incumbent-global-2 **Pass**（基线全 Timeout）。

## canonical 电池（chain83，2026-11-29T06:34:35Z–06:54:16Z，四腿 rc 全符合形，腿内 md5 恒等）

- **san 腿**（2m18s，rc=2）：773P/5F/0T 对 chain81 基线逐键恒等＝零漂移。
- **dom 腿**（9m08s，rc=2）：**58,521P/1,554F/3T** vs 基线 58,860P/1,550F/6T——
  - F/T 多重集 comm：删除恰 3 靶 Timeout 行（abort-crash＋incumbent-1/2）、新增恰 4 行 zz-k83 探针 F（gitignored 探针混入电池，刀57 先例噪声）、公共 1,553 行恒等＝**语料 F 名册零漂移**；
  - 逐页 P 差分：378 页比对 376 页零差，仅 Range-mutations-dataChange −214＋replaceData −148＝截断噪声带（±300 立档族，本刀带内）；
  - ΔP 算术闭合：58,860 −362（截断带）＋20（探针 Pass 行）＋3（三靶 T→P）＝58,521 ✓；
  - T 6→3（余 3＝html cross-origin-named-access＋Range-mutations 截断族 2 页常态）。
- **tt 腿**（8m05s，rc=2）：2,288P/14F/18T，F/T 名册 32 行 diff 空＝逐位恒等。
- **ref 腿**（10s，rc=0）：Layout 521/521＋Text 204/204 全绿。

## census

+3（三页 T→P，各 1 test）→ **86,243**，距 DC-3 ≥94,093＝**7,850**。

## 挂账与登记

1. **incumbent-origin 断言面（新刀位）**：本刀三页 Pass 经 parent 塌缩（R206 `parent: globalThis`）＋e.origin 读宿主 global origin 的浅化通路——realm 正确 parent 绑定＋postMessage source/e.origin sender 归因未实现，`{{domains[www1/www2]}}` 跨源语义在断言域未真验。修复需 realm 树＋MessageEvent source 归因，另立刀位（语料面：EventListener-incumbent 家族 origin 断言＋cross-origin-named-access.sub html 套件页〔对端流工作面〕）。
2. **run_testharness_html chokepoint 泛化挂账**：页面级替换只接 dom 路径（run_dom_cases）＋dispatch .sub.html 回退臂，不接 run_testharness_html 全 chokepoint——避免翻对端 html 套件工作面；泛化时须其门哨判读。
3. **abort-signal-any.any.js 语料缺口（观察）**：`dom/abort/abort-signal-any.any.html` 缺 `resources/abort-signal-any-tests.js`（.any.js 不在 dom 扫描面＋support 文件未入库），不入本刀。
4. 探针 24 页跑后已删（zz-k83-*，gitignored 语料域）。
