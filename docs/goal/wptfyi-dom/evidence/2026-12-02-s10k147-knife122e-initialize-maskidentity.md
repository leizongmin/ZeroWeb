# 刀122e 判读（s10k147，2026-12-02）：D2 initialize 语义面＋DSR 克隆传输兜底＋idl mask 身份归一

## 目标与刀起基线

- D2 面（CustomElementRegistry-initialize.html 8F＋scoped-registry-initialize-upgrades.html 5F）收敛；registries 集群电池配对判读对 B4（刀122d arm3 `95920a45`，2326P/49F/0T）。
- census 基 82,961P（刀122d 收账权威），DC-3 校准线 ≥94,093。

## 刀面（arm5 `5b0910d0` /tmp 冻结，工作树 3 shim 文件＋1 钉测文件＋include 1 行）

1. **part04.js 克隆传输兜底**：cloneNode deep 臂 `ih` 计算后前置 `_zwCloneSrTemplatePrefix(sel, handle)` 模板形——宿主 light 子仅含已物化声明式根时 innerHTML 恒 spec-clean（引擎 serializer ShadowRoot 无条件 skip，s168），串无 `shadowrootmode` 标记 → 刀⑧物化重解析＋视图转登链短路 → clone.shadowRoot null（initialize.html 8F 共享根因）。嵌套 clonable 根经 cloneTransport 资格门递归注入（`_zwSrQualifies180` 新门 `o.cloneTransport && cl` early-return）；标记已在零 delta 不重注；命令式根不传输避免误标 declarative。
2. **part05.js**：`_zwCloneSrTemplatePrefix` 实现（`_shadowHandleMeta` clonable/declarative 门＋cer 判据＋kids 经 cloneTransport 递归序列化）；detached createElementNS 工厂臂（原 L3692）补第三参 options＋`_zwCeBindRegistry` 关联块（R115 iframe 工厂 doc 家族同语义面）。
3. **part03.js**：①`_zwCeInitialize` 根已持非 null registry 短路（element 臂走解析器；SR 臂**仅显式 own 槽**判据——arm5 订正，docDefault 回落会把 scoped initialize 对 live-default SR 的首关联误判短路）；②`_pushKids8` 嵌套影子树不下行（嵌套 SR 槽/null 印由克隆转登 DECL_NULL 承载）；③element 臂盖印统一走 `_zwCeBindRegistry`；④**`_zwCeUnwrapIdl` 身份归一**＋resolver/bind/pinnedNull/adopt 走查/stamp 走查/upgrade 走查/initialize 七入口接入。

## 定谳链（belonging 3F 根因——probe1→probe4 探针考古，探针页按刀①协议用后即删）

- probe3（intentional-fail dump）关键分离：`init-direct=null`（initialize 写后直读 null）×`Bdirect=ok`（工厂 option bind 直读可见）×`chainHit=VIA-INTERP-OTHER`（插入中间原型 getter 触发但 `this !== elN`）×`gOPD=undefined`×`hN=hB=undefined`（无 `__zwHandle`，副表假象出局）。
- 根因＝`_zwIdlOwnMask`（part06 L27741）get trap `t[p]` 读侧恒以 raw target 为 receiver——detached/XML doc createElementNS 工厂尾 `e2 = _zwIdlOwnMask(e2)` 后返回：**页面持有 mask proxy，accessor this＝raw**。工厂时 bind 键 raw（e2），页面 initialize 键 mask proxy → 读面（this=raw）查 WeakMap 恒 miss。同元素 `g.get.call(maskEl)`（this=proxy）可见、直读不可见的恒等分裂由此而来。
- 修复＝`_zwCeUnwrapIdl`（`_zwIdlMaskRev` 反查 mask→raw，part06 已有反表）在 slot/印读写七入口统一归一 raw 身份；非 mask 产物原样透传。probe3 复跑 `init-direct=ok` 实证。

## 电池（registries 集群 corpus-only 配对，探针页发射前已删）

- B4（arm3 基）2326P/49F/0T → **B5（arm4 `1bd53c6b`）2338P/37F/0T**＝ΔP+12/ΔF−12 算术闭合；F 集 comm **B4-only 12 行＝本刀修复（initialize ×8＋upgrades belonging ×3＋Element-innerHTML nested-null ×1 riding），B5-only 0 行＝REG=0**；T 双臂恒 0。
- B6（arm5 门订正后复跑）2338P/37F/0T，**F 集与 B5 逐行恒等**（gate 订正 battery-neutral，预测面吻合：语料无 scoped initialize×live-default SR 组合面）。
- initialize.html solo：arm2 起 13P/0F（刀起 5F→0），arm5 复验保持；upgrades solo：arm5 10P/2F（刀起 7P/5F→10P/2F，余 2F＝挂账域）。

## 常驻回归

- 新钉 `part212_k122e_initialize_clone_transport_pins` 7 面全绿：e1 平铺 DSR 克隆传输（spec-clean light 子不短路）／e2 传输后 initialize 直读可见／e3 嵌套 DSR 传输（内根随外层模板形递归）／e4 嵌套影子树不下行（后代盖 scoped、嵌套 SR 对象不被盖）／e5 根非 null 短路（option 元素 no-op＋已初始化子树根整树 no-op）／e6 idl mask 身份归一（initialize/option/树内无串扰三读面）／e7 HTML/XML 文档族 belonging。钉测载体初始 HTML 经文档解析物化 DSR（innerHTML setter 不物化＝probe 首射 e1:noparse 定谳，改 dom_html 载体后绿）。
- 钉测捕获真 bug 一枚：SR 短路门 docDefault 回落误吞 scoped initialize（e5 首射翻红）→ arm5 收窄 own 槽判据；电池复证 neutral（B6）。

## 门禁

- 全量 lib 门 **4509P/4F＝恰刀121 在案四预存红**（r138/t54/r41/r2979 逐名核对；总数 4513＝4507 基＋part212 1＋其余 5 为基累计口径差）；clippy `-D warnings` 净；rustfmt 净（钉测文件 rustfmt 后复跑绿）；pin test 守卫入口全程。

## census

82,961＋12＝**82,973P，距 DC-3 校准线 ≥94,093 余 11,120**。

## 挂账（后续刀 custody）

- upgrades 余 2F：tree-order Document 1F＝`new Document()` 容器 innerHTML 产物（qSA fragment view 域）缺 customElementRegistry getter（undefined≠null）；declarative 1F＝initialize-before-define 面静态 DSR a-b 停 HTMLUnknownElement 桶（registry-scoped define→upgrade 关联机制，122c custody 域）。
- scoped-registry-initialize.html 余 1F＝同 fragment-view getter 缺口家族（「element created after initialize should return the registry」undefined 面）。
- attachShadow 域 SR wrapper `_zwCERegistry` live accessor——initialize 印章写静默丢＝建模缺口（语料面全 DSR 域无断言，钉测头注记挂账）。
- attachShadow 无槽嵌套 SR 内容读面经 resolver host 槽链越界（e4 判据域注记；语料嵌套面 DECL_NULL 边界承载无暴露）。
- 沿承：D3 connect/append ≈12F／face 9 append 走查／prefix-timing 3F／cbi-via-NS 2F／docns 1F／章替换／Element-innerHTML 余 3F／importNode solo 5F／CustomElementRegistry-upgrade 3F／per-document 1F／attribute 1F／order face 4 嵌套 iframe／face 6 adoption／criteria window.open。

## 探针资产

/tmp：k122e-probe*.log（probe1-4 dump 链）、build3/4/5.log、cluster-B5/B6.log、solo-upg/init 系列、libgate.log、k122e-f4/f5/f6.txt（F 集对账）；冻结臂 md5 见上（arm1 `98a80521`/arm2 `23e2ecb9`/arm3 `5c1b9f8e` 判读后已清盘，tmpfs 容量回笼）。
