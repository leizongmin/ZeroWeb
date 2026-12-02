# s10k146 · 刀122d 判读：升级走查顺序算法（D1）+ createElementNS 创建时点 eager 升级（REG 修复）+ 章门常驻钉面

**日期**：2026-12-02（刀122c 收账续轮；目标域 custom-elements/registries 簇 D1 升级走查排序 ≈21F 收敛）

## 机制定谳

1. **升级走查顺序算法（D1 主体，part03/04/05 三面）**：`_ceUpgradeNode` null 域早退＋参数化分支（registry.upgrade(root) 按关联实例走查——`_ceUpgradeSubtree(root, reg)` this-aware 路由＋子实例 upgrade 参数化）；shadow-including 先序（host 影子子树先于 light 子树，attach 序无关）；scoped define 主文档/影子世界走查（`_ceDefineCandidatesShadow` pendingAdded 合并＋contents 门）。 belonging 过滤：候选只被 own registry 显式 upgrade()/define 走查翻真，他 registry 同名 define＋upgrade() no-op，全局回落阻断（scoped 关联候选不被全局 define/upgrade 误升）。
2. **createElementNS HTML ns 创建时点 eager 升级（本刀 REG 修复，part06 NS face）**：s9-刀① 留刀②欠账——NS 臂曾只盖 slot 无创建时点构造，创建即注册名恒靠 R90 trap 读侧伪升级过 instanceof。刀122d 章门（part05 Fix A：`_ceUpgraded` 无章 hyphen 名 purge 全局路由，upgrade.html「must not yet be upgraded」assert_false 面要求）抑制伪升级后，registries/Document-createElementNS「global registry by default／specified global registry」两面塌陷＝B3 臂 2F REG 定谳（三 run 恒等）。修复＝与 createElement 臂（L8774-8820）同形补创建时点 `_ceRunCtor`：global 缺省臂查 `customElements.get(localName)`；option 臂仅查 effective registry 条目表（`_zwCeRegEntries.get(opt)`——scoped 实例与主实例均登记在册 part03 L14117/L16017），无全局回落（spec）；显式 null 不构造；非 HTML ns 不走查（'urn:example' 命名空间检查面零 delta）；lookup 只认 localName（'p:my-autonomous' prefix 形查 'my-autonomous'）。**章身份实证**：`_ceRunCtor` 章按 `_nsEl`（`_wrapHandle` canonical wrapper）键控＝Fix A 门 `_proxyCache[key]` 解析对象（k122c 槽门同位同解析），w10 钉面一次绿直证。
3. **riding 修复**：face 2「specified scoped registry」（s9-刀① 起预存红）经 option 臂条目表查表同门翻绿；consumption 面 outer 页 `custom-elements/Document-createElementNS.html`「create custom elements with prefixes」face（Fix A 章门外溢塌陷面，cluster 电池域外）同门修复。

## 判读链

- **REG 定谳**：B3 臂（D1 arm2 `fc019ffc…`）A-only 集外 2F 恒等三 run（runs1/runs2/B3）＝确定性 REG；根因链＝章门抑制伪升级×NS 创建面欠账，非章门身份失配（假设证伪记录：NS mask 返回对象身份分裂嫌疑——`_proxyCache[key]`≡`_nsEl` 恒等，w10 钉面与 B4 电池双证）。
- **face 9 机制分离**：「upgrade candidate ... upgraded when the element is defined」B3 臂失败断言行＝append 后 assert_true（L82）——Fix A 门已修复前半 assert_false（L79 伪升级抑制✓），append 走查升级 NS 候选面（候选机本臂覆盖域）＝留刀② 另一机制，双臂同红预存 custody 非本刀域。
- **B4 收口**：arm3（补 NS eager 门）电池 +3（REG 2 面＋riding 1 面）＝2326P/49F，B3-only 恰 3 行、B4-only 0 行、A-comm B4-only 0 行＝**REG=0 双向**。

## registries 集群电池（corpus-only tally）

腿命令：`timeout 1500 ./target/test-guard --per-proc-mem 12 --total-mem 16 --time-limit 1400 -- <bin> testharness-web-components "registries/"`；B 臂 /tmp 冻结字节发射；A 臂＝刀122c 电池 B 臂既有 log（`17b3a521…` build10）。

| 臂 | bin md5 | P | F | T | 备注 |
|---|---|---|---|---|---|
| A（刀122c build10＝刀起基线） | `17b3a521…` | 2305 | 70 | 0 | log `/tmp/k122c-cluster-B2.log` |
| B3（D1 arm2，NS 门前置定谳判读臂） | `fc019ffc…` | 2323 | 52 | 0 | log `/tmp/k122d-cluster-B3.log`；+18/−18 闭合，REG 2F 嫌疑定谳臂 |
| **B4（arm3 终版＝D1＋NS eager 门）** | `95920a45…` | **2326** | **49** | **0** | log `/tmp/k122d-cluster-B4.log`；BATTERY_RC=1（F 在案语义） |

判读（`/tmp/k122d-cluster-B4.log` vs A）：ΔP＝2326−2305＝**+21**、ΔF＝70−49＝**−21** 算术闭合；F 集 comm＝A-only **21 行**——D1 面 18（upgrade 5／define-upgrade-order 5／define-upgrade-criteria 7〔含 build10 扩门 bonus 1〕／Element-innerHTML 1／initialize-upgrades 1〔B3 臂已落〕等页分布）＋本刀收口 3（Document-createElementNS「global registry by default／specified global registry／specified scoped registry」）；**B4-only 0 行＝REG=0（对刀起基线）**；B3-only 3 行＝arm3 增量恰 REG 2＋riding 1；T 双臂恒 0；双臂尾页同名（ShadowRoot-init-customElementRegistry）＝全程跑完。

## 集群域外消费面 solo 配对（baseline bin 配对判读）

基线 bin＝HEAD（`4d1e6fe6c` 码域）targeted stash transit 构建（`8bfa88b6…`，pop 后 `git status` 5 文件恢复核对＋stash list 复原）：

| 页 | 基线（HEAD） | arm3 | comm |
|---|---|---|---|
| `custom-elements/Document-createElementNS.html` | 2P/2F | **3P/1F**（+1：prefixes face 翻绿） | arm3-only 0＝无 REG；残余 1F＝「not HTMLUnknownElement」（未定义 hyphen 名落 Unknown 桶＝刀122c 在案 plain 路由缺口 custody，双臂同红） |
| `Document-createElementNS-prefix-timing.html` | 0P/3F | 0P/3F | F 名集恒等＝预存红（本刀后 ctor 已运行，失败原因演进为 spec 5.1.3.9 prefix-after-ctor 时序＋NS 重入身份（ctor `this`＝canonical wrapper vs 返回 mask 对象 `outerElement !== el`）——挂账下刀） |
| `Document-createElementNS-customized-builtins.html` | 1P/2F | 1P/2F | F 名集恒等＝cbi-via-NS 族预存红（s10k136 在案 14F 族独立刀 custody） |

## 常驻钉面（part211 `k122d_upgrade_walk_pins`，10 面全绿 `/tmp/k122d-pin7.log`）

w1 章门（detached 候选读侧不伪升级＋append/upgrade() 物理翻真 ctor×2）；w2/w3/w9 contents 恒不升级（净世界 upgrade(template)/upgrade(template.content)／createElement 模板 innerHTML 产物 define 候选抑制／影子世界 `_ceDefineCandidatesShadow` pendingAdded 门）；w4 shadow-including 先序（log 序 a,b attach 序无关）；w5 registry.upgrade belonging（own 翻真／他 registry no-op／scoped 拒全局）；w6 scoped define 主文档走查；w7 attachShadow 关联根（树内创建升级＋文档域移入恒创建域「移动不重钉」）；w8 零回归（plain 升级＋user proto 优先）；**w10 createElementNS HTML ns eager 升级（本刀 REG 修复钉面：全局默认／scoped option instanceof 真＋显式 null 不构造）**。

## 验证汇总

- fmt：净（`cargo fmt --all -- --check` rc=0 零输出＝`/tmp/k122d-fmt2.log`）。
- 钉测单跑：`k122d_upgrade_walk_pins` 1 passed / 4506 filtered（`/tmp/k122d-pin7.log`，`--compile-first` 编译 15.41s）。
- clippy：`cargo clippy -p zero-engine --all-targets -- -D warnings` rc=0（`/tmp/k122d-clippy2.log`）。
- 全量 lib 门：`cargo test -p zero-engine --lib` **4503P/4F＝恰刀121 在案四预存红**（r138/t54/r41/r2979 逐名核对；4503＋4＝4507 总数＝4506 filtered 基＋part211 1；`/tmp/k122d-libgate.log`，LIB_RC=101＝F 在案语义）。
- census（刀122c 权威 82,939P 基）：82,939 + 21（集群电池）+ 1（docns prefixes face，solo 绝对判定）＝**82,961P，距 DC-3 校准线 ≥94,093 余 11,132**。

## 挂账更新（后续刀 custody）

- **face 9 append 走查升级 NS 候选**（registries/Document-createElementNS「upgrade candidate ... upgraded when the element is defined」）：候选机 pendingAdded 对 NS 产物臂未覆盖（前半 assert_false 已由章门修复）。
- **prefix-timing 3F**：spec 5.1.3.9 prefix-after-ctor 时序（ctor 内 prefix 已置）＋NS 重入身份（ctor `this` wrapper vs 返回 mask——`outerElement !== el`）。
- **cbi-via-NS 2F**（customized-builtins 族，s10k136 14F 族独立刀）；**docns 1F**（plain 路径未定义 hyphen Unknown 桶＝122c custody 不变）。
- D2 initialize ≈14F／D3 connect/append ≈12F／章替换（重升级 ctor 体真实执行）——前置定谳切分不变（[s10k145 scoping](2026-12-02-s10k145-knife122d-scoping.md)）。
- 其余 122c custody 顺延：Element-innerHTML 4F／importNode solo 5F／CustomElementRegistry-upgrade 3F（clone.elementInternals）／scoped-registry-* 余面／per-document 1F／attribute.html 1F。

## 字节绑定

- A 臂 `17b3a5215ce953c6419224fde7218078`（刀122c build10，log `/tmp/k122c-cluster-B2.log`）；B3 臂 `fc019ffc4f12e4c8cda960002960ca90`（/tmp/k122d-arm2.bin，log `/tmp/k122d-cluster-B3.log`）；**B4 臂 `95920a459285a90420261ec98b6583bb`**（/tmp/k122d-arm3.bin，log `/tmp/k122d-cluster-B4.log`）；域外基线 `8bfa88b6b2ebe2b55054187c25ec4a4d`（/tmp/k122d-base.bin＝HEAD stash-transit，basebuild log `/tmp/k122d-basebuild.log`）。
- 源码态：part03/04/05/06 四文件 D1 刀面＋part211 新钉＋bridge_tests include；fmt/clippy/libgate 晚于末次源码编辑＝终版字节绑定有效。
