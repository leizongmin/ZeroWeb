# s10k150 刀125：quirks iframe mode 页通道解锁（40P/35F → 6,870P/113F/0T，census +6,830）

日期：2026-12-02（本 clone /home/lei/work/ZeroWeb-3，evidence 目录 .md 入库、
全量日志 gitignored 本地件）

## 定谳链

- **池定位**：DC-1「未上报大池」quirks 4.8k 实测兑现——unitless-length 三 mode 页
  （quirks/no-quirks/limited-quirks）+ hashless-hex-color 三 mode 页 iframe 形态是
  测试本体：`support/test-ref-iframe.js` 在父文档内 `win.document.open()/write()/
  close()` 写 iframe 初始文档，test() 全部在**父文档**创建（`win.style.textContent`
  写样式、`win.getComputedStyle` 比对），iframe 只承载 style/test/ref/svg 元素。
- **skip 谜底**：`gap_batch1_case_skipped` 对 source 含 `<iframe` 的页面整类排除
  （「runner 无 iframe 文档执行面」旧注），六 mode 页全被 skip → quirks 腿分母只
  剩 75 行（40P/35F），~6.9k 子测零上报。
- **探针（zz-k125-iframe-probe，跑后已删）**：四测全过＝iframe 存在、
  setupIframe 全链（open/write/close + 跨帧元素绑定）、**quirks unitless width
  `1` == `1px`（getComputedStyle 比对）CSS 面已支持**——通道解锁零 CSS 域协作
  （rendering 流零触碰；excluded-properties 既有 32F 面不变，属「应拒绝而未拒」
  反向面，归 CSS 域挂账不动）。

## 刀面（tests/wpt-runner/src/testharness.rs 单文件 +26/−1）

- `quirks_case_skipped`（套件专用筛减）：基座规则保持（ref/manual/非
  testharness/Worker/SharedWorker/serviceWorker 排除，reftest 主面仍归 reftest
  通道），仅放开 `<iframe` 排除；`run_quirks_cases` 改走本谓词。
- `gap_batch1_case_skipped` 加 `zz-` 前缀探针逃逸口（其余五套件行为不变——
  scored 语料无 zz- 页，零行为差）。

## 验证链（判读 bin target/release/zero-wpt-runner md5 `fbc6409edf5b…`）

- 全量腿 rc=2（F 在场正常）：**6,870P/113F/0T**；对 s10k120 旧腿（40P/35F/0T）
  全行 comm：**removed=0**（75 行旧账逐字节恒等＝零回归）、新增 6,912 行全在
  新计页。
- 新计页 P 构成：unitless-length mode 页 1,590+1,581+1,581＝4,752（**0F**）＋
  hashless-hex-color mode 页 692+684+684＝2,060（**0F**）＋percentage-height-
  calculation 52＋line-height-calculation 23＋table-cell-width-calculation 15＋
  blocks-ignore-line-height 4。
- **确定性**：全量腿三跑（q-full / q-full2 / q-auth 探针删除后），全行排序 comm
  双向零差（探针 4 行除外）。
- 新 F（113−35=78）全在新计页：percentage-height 52（首行 `expected "184px"
  got ""`＋余 `Cannot set properties of null (setting 'textContent')`——该页
  iframe 形态与 mode 页不同，独立刀位挂账）、line-height 22、其余为既有
  excluded-properties/supports/classname 面原样。
- fmt --all 过；clippy -p zero-wpt-runner --tests 过。

## census

刀124 基 82,993P ＋ 本刀腿级 ΔP 6,830（6,874→6,870 为探针删除后权威口径：
6,870 − 40 旧基）＝ **89,823P，距 DC-3 校准线 ≥94,093 余 4,270**。

注意：本轮判读 bin 含兄弟流已落 css/layout 字节（main 组合态），quirks 腿
ΔP 全在新计页、旧 75 行逐字节恒等＝归因清洁。

## 日志锚

- /tmp/q-auth.log（权威，md5 9bf44aa3ae9195a37243f8ad56a981cf）
- /tmp/q-full.log /tmp/q-full2.log（确定性对）

## 挂账

- percentage-height-calculation 52F＋line-height-calculation 22F：iframe 文档
  元素绑定形态差异（`Cannot set properties of null`），独立刀位。
- excluded-properties 32F＋supports 2F：quirks 解析「应拒绝」反向面，CSS 域
  （rendering 流）协作挂账不动。
- 下刀候选：dom 套件 .any.js/.window.js 变体面通跑（29 变体源在册未扫，
  DC-1 估 ~2,600 池）；webidl/xml 语料导入；TT navigation 8 T 窗口页。
