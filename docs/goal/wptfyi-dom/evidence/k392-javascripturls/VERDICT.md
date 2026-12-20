# 刀k392 VERDICT — sanitizer javascriptURLs 字段族（canon＋get()＋旗门＋setters＋removeUnsafe）＋语料补全 mathml-fragments.js（2026-12-15 00:3x）

## 刀面
part13-sanitizer.js 六处 +73/−6：
1. `_zwSanCanonConfig`：dict 形 `javascriptURLs` canon——缺省 true（WebIDL dictionary 缺省）、显式值 ToBoolean（null→false、undefined 视缺席）。
2. `_zwSanBuildDefaultCfg`：default（safe）配置 `javascriptURLs=false`。
3. `get()`：`javascriptURLs` 恒在席发射（语料 boolean-defaults dataAttributes 注释明示两标量键 get() 形不对称——dataAttributes 缺席省键、javascriptURLs 恒真值）。
4. setters：`setComments`/`setDataAttributes` 返回值改为「有变化」（modifiers 同族语义）；新增 `setJavascriptURLs`（同形）。setDataAttributes 的有效 prev 对 canon 缺席形（{} 移除方向）取 dictionary 缺省 true。
5. `_zwSanFilterElementAttrs` 臂 3（javascript: 值剥离）与臂 4（animating attributeName）加旗门：`safe || cfg.javascriptURLs === false`——safe 方法恒剥（语料 javascript-url 段 1 注释明示），unsafe 方法按旗（dict 缺省 true 保留、default 配置 false 剥除、显式 false 剥除）。
6. `removeUnsafe`：javascriptURLs 强制 false ＋ 返回值「有变化」（跨五臂变化追踪）。

## 判读绑定
- B bin `e89d8b4f39963a7b3716fa6c378547da`（guarded rebuild rc=0；嵌入符号 grep setJavascriptURLs×2/javascriptURLs×20；chain 头部 echo 同值；launch 后零重建）。
- A 臂＝k391 committed 干净腿（k391-san.log 1998P/60F/T6；k391-dp.log；k391-tt.log），HEAD b21b68560 == origin/main。
- 电池链 /tmp/k392-battery.sh（md5 d16e0375）pid 2425744 detached，00:13:10→00:30:05，san→dp→tt 串行 guarded。
- judge /tmp/k392-judge.sh（md5 c8f0670e）。
- 字节同一性双证：原 /tmp 腿日志名在完跑后被后续执行体改名为 `*-prewalker.log`/`*-prewalker.out`（chain.out→chain-prewalker.out 同批）；入库 k392-{san,dp,tt}.log 即改名件，三腿 Fail 多重集与 00:30 判读工件 fset（自原始 log 提取）cmp 逐字节恒等＝判读字节同一。
- 00:28 他席 rebuild（build2.log：engine/page-runtime/webview/zero-wpt-runner 全链 39.61s rc=0）把盘上 bin 换为 f9ae816c（含其 WIP node.rs/query.rs/part02.js 字节）。电池三腿 exec 均先于该 rebuild（san 00:13:10 / dp 00:17→00:21:16 / tt 00:21:16 起），运行进程持旧 inode＝判读域仍为 e89d8b4f；盘上现 bin 已混入兄弟 WIP，禁用于本刀任何复跑。

## 结果
| 腿 | A（k391 committed） | B（k392 bin） | 判定 |
|---|---|---|---|
| san | 1998P/60F/T6 | 3340P/61F/T6（剔除 zz-k393 10 设计恒 F 后实域 3340P/**51F**） | GONE-F=10 全兑现、实域 NEW-F=1（[*|href] 残差，见下）、ΔP 算术闭合零残差 |
| dp | 3296P/171F/T2 | 3296P/171F/T2 | cmp 空＝逐位恒等 |
| tt | 2963P/19F/T71 | 2963P/19F/T71 | cmp 空＝逐位恒等 |

- GONE-F 10 脸＝default-config「Get the expected default config」＋boolean-defaults「javascript URLs」＋config.html「SanitizerConfig javascriptURLs field.」＋removeUnsafe ×3＋modifiers ×3（setComments/setDataAttributes/setJavascriptURLs）＋javascript-url 整页 wholesale F（语料补全后消失）。
- san ΔP 闭合：1998＋1333（javascript-url 页真行，A 臂 wholesale 时 0P）＋9（五页翻面）＝3340，零残差；T 6=6 恒等（trustedhtml wobble 页双臂同窗，零运动）。
- javascript-url 页细账：A-form-with-corpus solo（bin 9f9b6bc6，/tmp/k392-jsurl-a-solo.log）1292P/42F → B 1333P/1F＝41 脸翻绿＋1 残。
- 语料补全：`mathml/support/mathml-fragments.js`（md5 53aac618，fetch 于 WPT_REV pin 315976933870b34d6ea30e3f6643403edae678ba，gitignored 本地件）——此前缺席致 `Object.keys(MathMLFragments)` 页级抛错＝javascript-url 整页 wholesale 1F 根因。A-form-with-corpus solo 证明该页原本 1292P 能力。
- 残 1F 根因（非 sanitizer 域）：jsurl 段 4 子测对 mathml `xlink:href` 探针的保留断言走 `div.querySelector("a, mrow")?.hasAttributeNS(...)` 主路、`[*|href]` any-namespace 属性选择器兜底；annotation 等非 a/mrow 元素落入兜底，而本引擎 selector 不支持 `[*|attr]`（返回 null）→ 断言 false。消毒行为本身已由同 bin probe2 B4 实证正确（`<math><annotation xlink:href="javascript:alert(1)">` 经 setHTMLUnsafe {sanitizer:{}} 逐字节保留）。selector 域刀候选，k392 不扩面。
- 席位污染记账：san 腿扫入兄弟席探针页 zz-k393-probe.html（00:16 落盘，rWC/tree-construction 簇，10 设计恒 F 行、0 Pass 行）——剔除记账不重跑；本刀页级运动表不含该页（X→10 显式可见）。
- solo 门（B bin 五页）：removeUnsafe 8P/0F、boolean-defaults 3P/0F、default-config 1P/0F、config 72P/0F、modifiers 22P/0F——恰 A 臂 +9P/−9F。

## 计分
san 语料 +1342P（1998→3340），实域 −9F（60→51；raw 61 含兄弟席 10 设计 F）；计分 sanitizer-api 1342。

## 挂账承接
- `[*|href]` any-namespace 属性选择器缺口（selector 域，jsurl 段 4 兜底断言 1F）＝k39x 候选。
- san 残簇（k391 承接不变）：AAA 12F（挂档）、CE-is 6F、tree-construction 6F（兄弟席 k393 在做）、quirks-mode 5F、dup-html-body 4F、script-tokenizer/removeUnsafe? 已清、processing-instructions 3F、modifiers 其余 0、stream-* 577F。
- svg-animate 1F（SMIL beginEvent/animation 语义）维持挂账。
- trustedhtml wobble 族（CSP observer 负载窗双峰）在册不记账。
