# 刀k390 判读收档（2026-12-14）

刀体：part13-sanitizer.js 属性 allow 匹配 namespace 分流（SVG/MathML exact、HTML 保留 ci 兜底）。
判读 bin：`58be734067aadf1fafd28f636c26d6be`（release zero-wpt-runner，b-snapshot-md5.txt，盘上与冻结恒等）。
A 臂＝k389 收账 committed solo log（`/tmp/k389/solo-san-full-v4.log`，2003P/83F/T6，同 clone 语料 vintage）。

## 根因

spec canonicalize 不改大小写、属性匹配恒精确（exact）；我们的解析产物已带 SVG adjust 形真实大小写（probe2 实证：marker{viewBox,refX,markerWidth}、animate{attributeName}），而 `_zwSanListHas` allow 臂恒走 `_zwSanSameAttrCi`（刀㊻b 加的 ci 兜底，当时产物 lower 化）→ config "viewbox"/"VIEWBOX" 误命中 adjust 形产物 → adjusted-svg-attribute-names /1（期望剥除误 keep）、/2 同形＝12F（6 方法×2 案）。

## 修复（18+/7−，两处）

- localDir 派生：外来域（`_zwSanElNs`＝SVG/MathML）保留 qname 真实大小写（prefix 解析同步区分大小写）；HTML 域维持 lower。
- allow 比对器：`attrAllowCmp` 按元素 namespace 分流——SVG/MathML `_zwSanSameAttr`（exact）、HTML `_zwSanSameAttrCi`（刀㊻b 面零扰）。

## 主域 sanitizer-api（+12P/−12F）

- v1 全语料腿（k390-san-v1.log，含 zz 探针 2 页 15P）：**2002P/71F/T6** vs k389 committed 2003P/83F/T6。
- **GONE-F＝12**：sanitizer-basic-filtering adjusted-svg-attribute-names /1,/2 × 6 方法（setHTML/setHTMLUnsafe/parseHTML/parseHTMLUnsafe/ShadowRoot.setHTML/ShadowRoot.setHTMLUnsafe）——全簇、全部刀域驱动。
- **NEW-F=0**；页级 F 运动仅 basic-filtering 12→X 一行。
- ΔP/ΔF 算术闭合：2003P − 28（k389 zz 探针 3 页）+ 15（k390 zz 探针 2 页 probe1 12P＋probe2 3P）+ 12（bf 翻绿）= 2002P；83F − 12 = 71F；T 6=6 恒等。无残差。
- basic-filtering 单页 solo（k390-bf.log）：**354P/0F rc=0**（k389 基线 342P/12F）。

## 探针链（probe 定谳）

- probe2（k390-p2b.log，探针页已删）：3 案 SVG 属性 dump——marker 解析产物 viewBox/refX/markerWidth（adjust 形）、animate attributeName、a xlink:href（ans=xlink ns）＝exact 比对需要原形的实证。
- probe1（k390-p1.log）：AAA 12F 族 PRE/POST dump（12 案）＝AAA 挂档证据链，非本刀判读域。

## 回归域

- domparsing（k390-dp.log）：**3746=3746 行逐位恒等**（cmp 空，REG=0；3296P/171F/2T 与基线同数）。
- san 干净腿 v2（k390-san-v2.log，探针删除后）：**1910P/71F/T7**——judge GONE-F 同=12 条 bf 全簇、NEW-F=0、页级 F 运动仅 bf 12→X；P 算术闭合：2003 − 28（k389 探针）+ 12（bf 翻绿）− 77（trustedhtml-unvetted-parser-options-default-createHTML 页 180→103 部分上报转整页 Timeout＝k388/k389 在册负载窗双峰 wobble 族，F 集双腿恒等 bin 无判别力，不记账）= 1910 ✓；Timeout 页集 6+1＝该 wobble 页，其余恒等。
- trusted-types（k390-tt2.log）：**3541=3541 行逐位恒等**（cmp 空，REG=0；2963P/19F/16T 与基线同数，rc=1＝有 F 正常形）。首跑 k390-tt.log rc=124＝链内 test-guard 帽 460s < 健康全程 ~480s 被杀＝零结果 VOID 帽杀（非挂死证据——P=0/F=0 零行），换 860s 帽单腿重跑即逐位恒等。

## AAA 12F 族挂档（非本刀域）

sanitizer-in-adoption-agency 12F（rWC 配置案）＝解析期 vs 解析后管线语义不相交，结构刀（Rust 侧 html5ever TreeSink redirect-map）挂档 `../k390-aaa-rwc-park/AAA-RWC-PARK.md`；tc6/12/14/29/43 spec 模型推演与语料期望逐位吻合，后置模拟因触发检测假阳不采。

## 工件

- k390-san-v1.log / k390-bf.log / k390-dp.log / k390-tt.log（VOID 帽杀首跑）/ k390-tt2.log / k390-san-v2.log：六腿 log。
- k390-p1.log / k390-p2b.log：探针判读 log（探针页已删，log 按先例入库）。
- b-snapshot-md5.txt：判读 bin md5。
- 判读/腿链/tt 重跑脚本不入库（k389 先例；方法见上文判读段，本机 evidence 目录与 /tmp 留档）。
- ../k390-aaa-rwc-park/AAA-RWC-PARK.md：AAA 族挂档。
