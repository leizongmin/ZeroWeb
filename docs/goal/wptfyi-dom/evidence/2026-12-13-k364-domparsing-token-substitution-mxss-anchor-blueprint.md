# k364 面定形蓝图：domparsing wptserve 替换补齐＋innerhtml-mxss 页锚端口化

**2026-12-13 · 勘形轮（树零码改动，纯静态取证）**。k363（scoped registry 序列化）在飞期间，
本席按接管窗纪律不碰 `js_dom_shim/`、不在本 clone 发射任何 make/构建/腿跑，仅以既有判读
工件（`evidence/k359/dom-NEW.log`、k362r4 全腿 `domparse-NEW3.log`）＋语料/runner 源码静态
对账定形下一刀。

## 1. 选面

master.md 下一刀候选三面（innerhtml-mxss 30F／stream-html-sanitizer 38F／pending-text 25F）
中，**innerhtml-mxss 30F 单机制、引擎侧已正确、修复面全在 runner 加载层**，与 k363 shim 面
（part02-06）零交集，且为三候选中唯一不触 shim 的面。stream-html-sanitizer/pending-text 均
part15 流式域，与 K 系在飞域相邻，留作后续候选不变。

## 2. 根因（两段独立缺口，均实证）

页面 `domparsing/innerhtml-mxss.sub.html`（60 子测，现 30P/30F）：innerHTML setter 前后各断
`container.innerHTML`（30 全 **Pass**＝解析实体解码＋序列化原样发射 Unicode 空白字符已正确）
与 `a.href`（30 全 **Fail**）。

**缺口①：gap-batch1 corpus 通道零页面级替换。** k362r4 全腿 Fail 行实测（k359 dom-NEW 同形）：

```
Fail domparsing/innerhtml-mxss.sub.html :: href before setter: 1680
  assert_equals: expected "http://{{host}}:{{ports[http][0]}}/domparsing/%E1%9A%80javascript:alert(1)"
                 but got "https://wpt.test/domparsing/%E1%9A%80javascript:alert(1)"
```

expected 字面残留 `{{host}}`/`{{ports[http][0]}}`＝源文件未替换。替换设施已存在：
`apply_wpt_substitutions`（testharness.rs:7030 静态表，`{{host}}`→`wpt.test`、
`{{ports[http][0]}}`→`8000` 等）＋`apply_wpt_substitutions_for_page`（:7011 location 五 token
页上下文层）。dom/ 通道已接线（刀83，:1695/:1708 两臂）；**`run_corpus_subdirs_ext`
（:4061，gap-batch1 九套件共用通道：domparsing/domxpath/quirks/sanitizer-api/trusted-types/
webidl/SRI/cors/import-maps…）读源后直跑（:4106/:4116），零替换**。

**缺口②：页锚 origin 形态撕裂。** 引擎侧 `a.href` 反射已正确：相对引用
` javascript:alert(1)` 对页 base 解析＋非 C0/非空格字符 UTF-8 百分号编码
（`%E1%9A%80`＝U+1680）全对，got 值即页锚 origin 的正确投影。但替换后 expected 为
`http://wpt.test:8000/...`（上游 wptserve http 页形态），而页锚现状 `https://wpt.test`（无端口，
testharness_page_anchor :6928 默认臂）——同源判定撕裂，替换后仍 30F。修复＝页锚端口化：
上游该页即 http://{{host}}:{{ports[http][0]}} 交付，锚 `(http, "wpt.test:8000")` 后 got 与
expected 全等。net-api 二期 M2-S3b 先例同形（`net_api_case_uses_http_page` 在 scheme 链
:6946 与 authority 链 :6987 双点生效）；`run_testharness_html_inner` :11212 自
`testharness_page_anchor(case_name)` 取文档 origin，谓词单点双链覆盖。

## 3. 刀面（两文件、三改动点，全部 tests/wpt-runner 域）

1. **`run_corpus_subdirs_ext`**（testharness.rs:4061）：`inject_sidecar` 后、`case_variants`
   前接线 `apply_wpt_substitutions_for_page(&source, page_scheme, page_authority,
   &format!("/{relative}"))`，锚取 `testharness_page_anchor(&relative)`——逐字镜像刀83 dom/
   两臂（:1695 无 variant 臂／:1708 variant 臂）。序保持：skip 判定与 variants 探测均在
   **原始 source** 上（替换只动行内 token 不动行数＝CSP sidecar 行号表与
   `csp_script_positions_prepared` 口径不受扰，刀83 同注）。trusted-types 套件
   `inject_csp_sidecar_meta` 在替换前（现序不动）。
2. **`testharness_page_anchor` scheme 链**（:6946）：新增谓词
   `domparsing_case_uses_http_ported_page(case_name)`（现仅 `domparsing/innerhtml-mxss.sub.html`）
   → `"http"`。
3. **同函数 authority 链**（:6987 段）：同谓词 → `"wpt.test:8000"`（镜像 net-api M2-S3b 双点形）。

**不改语料文件**（wpt-data 本地 pin，改语义面 = sync 回滚漂移，禁）；**不动引擎/shim**
（got 值已正确，零引擎刀面）。

## 4. 波及面普查（替换全通道开启的影响域）

`grep -rl '{{'` 对 gap-batch1 九套件（2026-12-13 实测）：domparsing **仅 mxss 一案页**
（`resources/slow.sub.js` 为 helper，不按案扫）＋ domxpath 0 ＋ webidl 0 ＋ quirks 1 ＋
sanitizer-api 3（.sub.dat 2 案外资产）＋ trusted-types 10 ＋ SRI 2（.sub.headers 头资产）＋
cors 6 ＋ import-maps 10。**domparsing 腿 changed-set 判据可钉死＝恰 mxss 60 行
（30 F→P），newF=0，T Δ=0**；其余套件腿为保险腿。

token 案页现状三态（k359 tt 腿＋各腿现账）：mxss 30F（目标翻面）；
`trusted-types/navigate-to-javascript-url-006.sub.html` 现 **Timeout**（T→? 需判读窗）；
reporting-check-report-* 四页等现绿（**P→F 风险页**＝替换后语义真跑，可能显影既有引擎缺口
＝「vacuous green → 真 red」形）。

## 5. 门禁与判读协议

- **发射前置**：k363 收口观察（NOTICE-k363 closure＋k363 提交入库）＋本 clone 零在飞腿
  （接管窗静默判据，memory battery-ab-window-needs-seat-boundary-quiet）；BASE 臂在刀前
  HEAD 冻结 bin 捕获（七腿＝domparsing 主判＋tt/import-maps/cors/sanitizer-api/SRI/quirks
  保险，make 目标 `testharness-domparsing`/`-trusted-types`/`-import-maps`/`-cors`/
  `-sanitizer-api`/`-subresource-integrity`/`-quirks`）。
- **主判（domparsing 腿）**：changed-set 恰 mxss 30 行 F→P；domparsing 全腿
  3070P/337F/7T→**3100P/307F/7T**（+30P/−30F）；newF=0；T Δ=0。违一条即 INVALID 回勘。
- **保险腿**：changed 行必须落在 token 案页；每条新红逐名三查（①谓词误伤→收窄谓词；
  ②vacuous-green 显影真红→非本刀造成，记账 newF-deferred 挂引擎后续刀或当刀顺手收口；
  ③T 漂移→flaky 协议 ×3 复跑）。无 token 页 changed＝替换误伤，INVALID。
- **工程门禁**：cargo fmt 零 diff＋clippy `-D warnings`（`.rs` 改动两 crate）；
  wpt-runner bin 显式重建＋字节 grep（memory runner-bin-explicit-rebuild-byte-grep）；
  判读绑定运行时 bin md5 快照。

## 6. 期望收益与后续候选

主判兑现即 domparsing 面 +30P（净增计分）；保险腿 token 页（tt 10／import-maps 10／cors 6）
可能连带翻面（量未定，A/B 定谳后记账）。后续候选不变：stream-html-sanitizer 38F／
pending-text 25F（part15 域，k363 落库后重勘）＋本刀保险腿显影的真红族。

## 7. 本轮执行纪律（勘形轮边界）

本席未改任何码/语料、未发射任何构建或腿跑（本 clone 有 k363 在飞席：part02-06 WIP 未入库，
make 并发＝磁盘守卫连坐＋solo 判读墙钟毒化双险）。判读数据全部取自既有工件
（k362r4-work/domparse-NEW3.log＝k362 收账期全腿，3070P/337F/7T 与 master.md 现账一致；
mxss/pending-text/sanitizer 三页 F 集 k359→k362 恒等）。源码行号以 2a05707ee 工作树为准，
k363 落库后行号可能平移，改动点按函数名定位。

## 8. 判据 v3 收敛与落点复验（04:10 预飞轮追加）

- **cherry-pick 落点复验**：`d17ebcee2` → origin tip `6dcff6a43` 干净（+45/−4 仅
  `testharness.rs`）；origin 新增三提交（`1138afb28` xhr py-routes、`15fa8ff59`/`6dcff6a43`
  layout-engine+docs）与刀面零重叠。
- **BASE 重锚升级**：v2 的 dp/tt BASE（`dp-NEW2.log`/`tt-NEW2.log`，bin `8395634c`＝03:21
  WIP 字节）采于 k363 迭代中途；其后再迭代 11+ 轮 solo probe（`probe3-r11`、`solo-page1-r8`），
  落库字节必漂移。BASE 链升级为 7 腿（dp/tt 重锚＋5 保险腿），落库 HEAD 上先建 bin 再跑；
  两链日志头部加 `bin_md5=` 运行时字节绑定。
- **token 案页普查收敛**（语料 grep，枚举稳定）：dp 1（mxss）；tt 可跑案页 3
  （navigate-006＋Window-sink-mismatch＋Window-create-policy；DedicatedWorker 对页
  tt 腿 0 访问＝枚举不变量锚）；imp 6；cors 2；**san/sri/quirk 均 0 案页＝纯不变量腿**，
  changed-set 必须为空（替换过射即 INVALID 的强绊线）。
- **tt 参考态**（03:21 字节）：navigate-005 T（无 token，恒等必需）＋navigate-006 T＋
  Window 两页 5P。
- **发射序锁定**：k363 落库 X → pull --rebase（dedupe 984f26b73）→ X 上建 bin →
  `base-k364-base.sh`（7 BASE 腿）→ cherry-pick `d17ebcee2` → 显式重建 bin →
  `battery-k364-new.sh`（7 NEW 腿）→ 按 v3 changed-set 判据判读。
