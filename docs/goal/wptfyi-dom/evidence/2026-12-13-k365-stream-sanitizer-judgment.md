# k365 判读收账：流式 sanitizer×template 三族 36F 收口

蓝图/勘形：[2026-12-13-k365-stream-sanitizer-pending-text-survey.md](2026-12-13-k365-stream-sanitizer-pending-text-survey.md)（含 k366 候选勘形 §5）。
电池工件：tmpfs 源 `/tmp/k363-work/k365-{base,new}-{dp,tt,wc,dom}.log|.err|.exit`＋链日志 `k365-battery.log`＋发射/判读脚本＋2 solo 日志＋landing solo 三件已复制入 [k365-battery/](k365-battery/)（38 件，4.1MB——大件 dom/wc 腿日志 gzip、小件平文，`add -f` 入库——k364 先例，跨轮 comm/锚核对依赖历史电池日志在库；判读数已全文转录本档）。发射脚本归档件为路径规范化形（line 5 `cd "$(git rev-parse --show-toplevel)"`，余字节与运行原件恒等；运行原件含本机路径不入库，md5 `5d3fffe3` 于发射时记档）。

## 字节绑定链（双 bin）

| bin md5 | 树 | 证据 |
|---|---|---|
| `b3de22609462e7b349bf582bab87ec59` | BASE＝`f095b9903` shim（pre-knife；与现谱系 `e063bf5eb` 该文件字节恒等，git diff 空） | BASE 四腿 bin 恒等（链日志 06:47–07:24） |
| `c4113fdc1f42143bfec7e7b0c7d98327` | NEW＝`29adc1b4c`＝`6ce3f5d53`（rebase 后刀体，patch 字节恒等） | NEW 四腿 bin 恒等（07:24–08:01） |

链全 8 腿完跑（exit=2＝runner F>0 计数出口，两臂一致）；臂内零重建（四腿同 bin）；
臂间唯一差异＝`part15-positional.js` 单文件翻转（脚本 checkout 控制），上游混入字节
（k366 css-align types.rs 等）两臂同等不可见。发射前置本 clone 静默（pgrep 逐条核）。
电池期间工作树翻转换臂，完跑后 `git checkout HEAD --` 复原（git status 核净）。

## 主判（domparsing 腿）

- P 3101→**3137**（+36）；F 306→270（−36，**newF=0**）；T 7→7（Δ=0）。
- changed-set 面检：comm −36 行**全部** `domparsing/stream-html-sanitizer.html`，
  恰三族×12 方法（stream[HTML/AppendHTML/PrependHTML/BeforeHTML/AfterHTML/
  ReplaceWithHTML]×[safe/Unsafe]）：①"sanitize template contents"（contents 槽
  分流修复）②"escaping template"（unwrap 子弃修复）③"replaced template inside a
  table drops contents"（同②族 table 上下文）——三族各 12 行＝36。
- 残余 2F＝AAA（adoption agency）两子测，与 solo 预测逐数一致（页 38F→2F）。
- solo A/B 前证：stream-html-sanitizer 366P/2F、pending-text 25F 恒等（survey §3）；
  本轮 NEW-dp pending-text 25F 恒等复核。

## 保险腿（三腿）

- tt：2963P/19F/16T **逐字节恒等**（F/T comm 双侧零差异）。
- wc：22009P/277F/10T **逐字节恒等**。
- dom：F 集恒等（removed=0/added=0）；两族已知噪声非 REG：①T 6→7＝
  `dom/interface-objects.html` 整页 Timeout wobble（既有 wobble，P/F 行两臂恒等
  仅页尾超时抖动，solo 必不复现先例）；②P 60630→60351（−279）＝Range-mutations
  双页（dataChange −142／replaceData −137）±150 级截断抖动族，F 构成恒等。

## 落库树 solo 复认（第三 bin 链闭合）

电池收口后 tree=HEAD（刀字节），盘上 bin `c4113fdc` 即落库字节。`FILTER=
stream-html-sanitizer` solo：**366P/2F/0T**（`k365-land-solo-san.log`），与电池前
NEW solo 逐数一致；余 2F＝AAA 族（adoption agency `TypeError: reading 'length'`，
独立机制）。make exit=2（F>0 计数出口）非异常；工件已入 `k365-battery/`。

## 刀面与记账

- 刀体 `6ce3f5d53`（rebase 后；三修复点＋60/−19 单文件）：①stash 子级 contents 槽
  分流（HTML ns TEMPLATE 检查）②sanMockTreeS 双列走（childNodes＋_zwTplContentKids）
  ③template unwrap 子弃（dropFids 静默弃链）。
- 计分：domparsing 面 **+36P**（pin 31597693 口径）。
- 工程门禁：刀体为纯 `.js` 单文件提交（`.rs` 零改动，fmt/clippy 门禁不适用）；本判读为 docs 提交。
- 下一步候选（survey §5 已勘形）：k366＝custom-element-sanitizer 20F 两族
  （A 族 scoped attachShadow key 槽碰撞 18F＋B 族 plain setHTMLUnsafe 丢 options 2F）
  ＋img-ctor 3F 顺带勘形。
