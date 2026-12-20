# 刀k391 VERDICT — sanitizer 默认配置 MathML a 条目（2026-12-14 23:5x）

## 刀面
part13-sanitizer.js raw 默认元素表 +7/−0（一处）：补 `["a",1,["href","hreflang","type"]]`（MathML 域 a）。spec 默认配置 a 三域齐备（XHTML/MathML/SVG 各 [href,hreflang,type]，ns null）。
- 语料对账：sanitizer-default-config 期望 config 122 条目，与本引擎表逐项 diff——唯一缺员＝MathML a（元素表/全局属性表/标量键零二差，python 逐项脚本实算）。
- 根因实证：解析产物 ns 正确（probe2 P7 `<a> ns=MathML`＝mo 同域），verdict/attr 过滤管线零改动；缺条目时 elements 允许方向整元素删除（probe1 P1-P3 `<math></math>`）。修复后 probe1/3 四臂形全吻合期望树（setHTML/parseHTML：href/hreflang/type 保、xlink:href 剥、download/ping/target 剥；get() 三域 a 齐）。

## 判读绑定
- B bin `9f9b6bc6d9401603b9eba690eea7b031`（23:41 build 自刀体 worktree；launch 时链 echo 同值；完跑后现值恒等＝窗内零重建）。
- A 臂＝k390 committed 干净腿（k390-san-v2.log 1910P/71F/T7；k390-dp.log；k390-tt2.log），HEAD e291651a9 == origin/main。
- 电池链 /tmp/k391-battery.sh（md5 d90be0d5）pid 2382924 detached，san→dp→tt 串行 guarded，23:42:07→23:57:29。

## 结果
| 腿 | A（k390 committed） | B（k391 bin） | 判定 |
|---|---|---|---|
| san | 1910P/71F/T7 | 1998P/60F/T6 | GONE-F=11 全兑现、NEW-F=0、P2F=0 |
| dp | 3296P/171F/T2 | 3296P/171F/T2 | cmp 空＝逐位恒等 |
| tt | 2963P/19F/T71(行) | 2963P/19F/T71(行) | cmp 空＝逐位恒等 |

- GONE-F 11 脸＝sanitizer-mathml-elements 9（setHTML/ShadowRoot.setHTML/Document.parseHTML × [all]#0/[safe]#0/[safe]#1）＋a-navigation?target=mathml 2（[SAFE] setHTML/ShadowRoot.setHTML href-only）。judge comm 双向：NEW-F 空、页级 F 运动仅两刀页（9→0、2→0）。
- san ΔP 算术闭合：1910＋11（刀脸）＋77（trustedhtml-unvetted-parser-options-default-createHTML 页 103→180 完跑＝k388/k389/k390 在册 CSP observer 负载窗双峰 wobble 族，F 集零运动 bin 无判别力，不记账）＝1998，无残差。
- T 页集：B＝report-only×3＋a-navigation 变体×3（六页全部 A 臂同席在册整页超时家族）；A 多出的 1 页＝unvetted-default-createHTML 本轮完跑转绿（上条）。
- zz 探针扫描＝0；mathml 单页 solo 84P/0F rc=0（基线 75P/9F）；default-config 页 0P/1F 前后恒等（余 1F＝get() 缺 javascriptURLs:false 键——assert_config 标量臂要求该键，属 javascriptURLs 字段族非本刀面）。

## 计分
san 语料 +11P/−11F，计分 sanitizer-api 11。

## 挂账承接
- javascriptURLs 字段族 4F（default-config get 键＋boolean-defaults javascript URLs＋config.html javascriptURLs field＋javascript-url 整页）＝k392 候选（canon 字段＋get() 发射＋javascript: 值面行为）。
- AAA 12F（已挂档 k390-aaa-rwc-park）、CE-is 6F、tree-construction 6F、quirks-mode 5F、dup-html-body 4F、script-tokenizer 3F、removeUnsafe 3F、processing-instructions 3F、modifiers 3F；stream-* 577F。
