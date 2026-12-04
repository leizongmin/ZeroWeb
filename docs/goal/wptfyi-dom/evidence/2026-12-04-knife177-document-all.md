# 刀177 · document.all HTMLAllCollection 落形（2026-12-04）

执行体：s10 续轮（k176 收账同 session）；基座 HEAD `b96ef4353`（k176 docs 收账后）。

## 根因链

WPT `webidl/ecmascript-binding/global-object-implicit-this-value.any` 3F（getter/setter/operation 以 `document.all` 为 this 须 TypeError，spec：attribute-getter 1.1.2.1 / attribute-setter 4.5.1 / create-operation-function 2.1.2.1）。

- shim 无 `document.all`（读恒 `undefined`）→ ES sloppy 函数 this-rule 在函数入口把 nullish this 替换为 globalThis → window [Global] 三成员既有门（document/name 恒等门 part06:14345/part01:18629、focus k139 门 part01b:1136）恒看不到裸 undefined → `"did not throw"`。
- 定谳路径：静态考古矛盾死路（门代码字面应对 undefined this 抛，与实测 F 矛盾）→ 转 solo 运行时探针（`dom/zz-k177-probe-dall.html` 三页轮）定谳＝`dall=ok / undef=ok / obj=THROW:TypeError` 三分裂，sloppy nullish 替换承担 spec nullish 臂。
- 推论：`document.all` 落对象后三成员既有门自然抛，**零新门**。

## 刀形

`crates/engine/src/js_dom_shim/part06.js` 三处：

1. `~14263` `_docTarget` 后新增刀177 注释块＋`var _zwDocAllColl = null;`（spec 链接＋FIXME [[IsHTMLDDA]] 引擎级挂账＋iframe 子文档 proxy 未挂本臂注记）。
2. get trap 顶部 `'all'` own 臂：单例 `_liveQueryCollection(null, function () { return _zwDocAllElements(); })`（own IDL 属性优先于 named properties；`_liveQueryCollection` part03:36982 全形 length/item/namedItem/iterator，`_zwDocAllElements` part05:20954 memoized）。
3. has trap 顶部：`if (prop === 'all') return true;`。

常驻钉 `crates/engine/src/js_dom_bridge_tests/part225_k177_document_all_pins.rs`（17 键五组断言）＋ `js_dom_bridge_tests.rs` include。

## 验证链（三腿门禁批，launcher `/tmp/k177-legs-launcher.sh` flock 串行，bin md5 `f382fad7ace5f0c2dffd9067cab34e6f` BIN-BEFORE=MID=AFTER 零 drift）

**solo 判据页**：12P/3F → **15P/0F**（6 子测行全 Pass，+3P/−3F）。

**webidl 腿**（`make testharness-webidl`，/tmp/k177-leg-webidl.log）：389→**392P** / 53→**50F** / 0T。F 集对 k176 锚（/tmp/k176-V6-webidl-F-new.txt 53F）全行同形 comm：ADDED=**0**，REMOVED=**3**＝document.all getter/setter/operation 三子测。ΔP=+3=−ΔF 算术闭合。首判读教训：$2 提取对锚全行形状错位假 diff（comm-baseline 形状纪律），重提全行后闭合。

**englib 腿**（`cargo test -p zero-engine --lib`，test-guard 包裹）：

- 首跑 4581P/6F：5 预存红（r138/t54/r41/r2979/wc_m1＝k176 红集恒等）＋**本刀 pin 自红**——part225:93 断言绑空集合假设（`lenEmpty=0`/`item0=null`），实际 harness 默认文档 `<html><body></body></html>` 解析含 html/head/body 三元素（panic raw `lenEmpty":"3"`/`item0":"[object HTMLHtmlElement]"`）。钉面假设错非刀面错（invalid-this 三面 TypeError、nullish 零漂移、对象零漂移全过）。
- 修钉：不绑 harness 文档元素数，改集合形状（`item(999)` 越界 `"null"`、`namedItem` miss `"null"`、`item(0)` 元素 nodeType `"1"`）。
- 复跑（/tmp/k177-leg-englib2.log）：**4582P/5F**，`test_document_all_k177_pins ... ok`，FAILED 集＝5 预存红恒等。

**dom 腿**（`make testharness-dom`，/tmp/k177-leg-dom.log，11.2min）：**60,047→60,156P（+109）/2F**。F 集 comm-3 双向空＝恒等（2/2 预存红零迁移）。逐页 Pass 计数 diff 仅两页非零：Range-mutations-dataChange +79、replaceData +30＝已知截断噪声带精确闭合（余 384/386 页零漂移）。T+1＝interface-objects.html 整页 Timeout 标记（在案 wobble 基线 ~13%，子测行全在案、该页 Pass 计数与锚恒等＝零内容漂移）。

**fmt**：`cargo fmt --all -- --check` RC=0。探针页跑后删净（wpt-data 零 k177/k176 残留）。

## 挂账与下一步

- FIXME：[[IsHTMLDDA]] 语义（typeof `'undefined'`/ToBoolean false/宽松等值 null）纯 JS 不可仿真＝引擎级 DDA 刀（k174 起在案）。
- iframe 子文档 proxy 未挂本臂（主文档 only）。
- 下一步刀位＝legacy-platform-object 内方法簇 ~14F（Set 5＋DefineOwnProperty 4＋OwnPropertyKeys 3＋GetOwnProperty 2；GetOwnProperty 含 `Cannot read properties of undefined (reading 'hasOwnProperty')` 崩形 Fail）。
