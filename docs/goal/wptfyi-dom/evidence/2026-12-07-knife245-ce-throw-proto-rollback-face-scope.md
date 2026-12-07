# 刀k245：CE ctor 抛错原型回滚按面收窄（刀117h v4 全面对称形过射修正）

日期：2026-12-07　流：wptfyi-dom　前序：刀k244（104396e40 CE 反应域两修）

## 挂账来源

k244 收账挂账③：upgrading-enqueue-reactions 残红「failed to upgrade」1F（armA 同测同红＝既有），当时疑点＝S2 conn 门 `_ceRCtorThrew !== k` 的 k（walk 面 proxy）与 throw 标记对象（node）分属 wrapper/node 两面使 throw 门失效。

## 机制定谳链（probe 三步，k244/k245 bin 上）

1. **HEAD bin（/tmp/k245-bin `1893501a`＝k226+k244 face）残红复现** → 非 k226 域、非电池窗口伪影。
2. **probe1 身份取证**（zz-k245-probe1，扁平逐字段 try 块防栈溢出）：`Q.eq=true`（querySelector 取得元素 === ctor 内 thisRef，同一对象）且 `log.length==1` 断言过 ⇒ S2 身份门**成立**，k244 误诊排除。
3. **原型链对账**：`Pq/Pt=false/false`（既非 TestElement.prototype 也非 HTMLElement.prototype），`Qc/Tc=HTMLUnknownElement/HTMLElement/Element`，`Refc=HTMLElement/Element/Node`（createElement 基线元素）⇒ 抛错后原型被 `_k117hRollbackProto` 打回 **HTMLUnknownElement.prototype**。测试钉面（spec #upgrade-a-custom-element）＝抛错仅丢弃 reaction queue，**原型保持 custom**（`getPrototypeOf(undefinedElement) === TestElement.prototype`）。真因＝刀117h v4 全面对称形把 unknown 回滚臂应用到**所有**升级面，对 define 走查面过射。

## 规范依据（4.13.6 custom elements）

- **升级面**（#upgrade-a-custom-element）：ctor 抛错 → 升级状态机 failed 终态，step 10 仅清空 reaction queue；元素 prototype 已在升级前置（become custom 前）设定，**不回退**——upgrading-enqueue-reactions「failed to upgrade」钉面。
- **构造/解析面**（#create-an-element-for-the-token／#concept-create-element）：定义在场同步构造失败 → 回退 HTMLUnknownElement——parser-fallsback-to-unknown-element 四案钉面（returns-Text／non-Element-object／lacks-super／throws）。fragment 解析（innerHTML）同 create 语义。
- **引擎时序近似**：runner 全量树模型无解析序；主文档元素批解析先于脚本执行，define 走查是唯一升级站。刀119 `_zwK119DefAfterScript`（候选树序后于 define script ⇒ parser token 晚于 define 的同步构造形态近似）即既有判别锚，本刀复用为回滚判别。
  - script 后候选（parser-fallsback 页：head define＋body 标记）→ 构造语义 → 回滚 ✓
  - script 前候选（upgrading-parser-created-element 页：body 标记＋底部 define）→ 升级语义 → 不回滚（该页仅钉 TypeError，与本判别自洽）
  - iframe 跨文档候选（upgrading-enqueue-reactions：write 先于 define）→ compareDocumentPosition 非 FOLLOWING → 升级语义 → 不回滚 ✓

## 刀面（part03 +42/−19、part05 +2/−2）

- **throw 双臂回滚门收窄**（`_ceRunCtorInner` class/function 两臂）：`rollbackOnThrow === true` **或** `_k119WalkEntry` 在场且 `_zwK119DefAfterScript(el, entry)` 为真才执行 `_k117hRollbackProto`；其余（script 前候选／跨文档候选／无 entry 升级走查面）保持升级语义。
- **六个 create/解析面恢复显式 `true`**（HEAD 行为保持，净 delta 不含它们）：k118 写入体走查（39031）、R366 ShadowRoot.innerHTML（2787）、`_zwDocCreateElementFor` 两 create 臂（36906/36932）、`_ceUpgradeElIfRegistered` clone/插入面（16384，与 part05 6077 clone 面 true 对齐）；part05 R365 innerHTML（5641）＋k213 整子树面（5688）。
- **净行为 delta vs HEAD**＝回滚集收窄：realm define 走查（15496）、initialize 根走查（16166）、k117i/k200 attach 走查（20757）、`_ceUpgradeNode` 通用升级路径（upgrade() API／attach 子树／shadow 候选）、主文档 define 走查 script 前候选——全部收窄到 spec 升级语义。收窄集 ⊂ HEAD 回滚集（单调收窄，无新增回滚形态）。

## 验证

### solo 目标域（k245c-bin `0bb0cbc6`）

| 页 | k244 face | k245 face | 判 |
|---|---|---|---|
| upgrading/upgrading-enqueue-reactions.html | 4P/1F | **5P/0F** | ✅ +1F（挂账③销案） |
| parser/parser-fallsback-to-unknown-element.html | 4P/T0 | **4P/0F** | ✅ 回退面保持（初版无差别收窄曾 0P/4F，判别臂修复） |
| upgrading/upgrade-custom-element-error-event.html | 2P/T1 | **2P/T1** | ✅ 恒等（T＝k244 双臂恒等形） |
| custom-element-reaction-queue.html | 5P/1F | **5P/1F** | ✅ 恒等（T6 挂账不变） |

### solo 回归 sweep（k245c-bin，122 页逐页对账 k244 armB 电池基线）

覆盖变更面消费域：upgrading/、parser/、htmlconstructor/、registries/、document-write、throw-on-dynamic、attribute-changed-callback、connected/disconnected-callbacks、microtasks-and-constructors、reactions/、Document、upgrading.html、reaction-queue。**唯一 delta＝目标页 +1F，REG=0**。

初版探路教训：无差别收窄（仅 `rollbackOnThrow===true`）使 parser-fallsback 0P/4F——主文档 define 走查（`_ceUpgradeNode`，18299 传 entry）是批解析元素的唯一升级站，判别臂修复后回绿。sweep 过滤器子串交叠（connected-callbacks 匹配 disconnected 页、document-write 双匹配）先按日志分文件取 max 去重再对账。

### 电池 A/B（arm A＝/tmp/k245-bin `1893501a`＝pre-knife face；arm B＝/tmp/k245c-bin `0bb0cbc6`＝k245 face）

四腿串行 guard 包裹（`/tmp/k245-ab.sh`，双 bin md5 门禁断言＋zz-k245 probe 预检），10:04:05Z 发射 → 10:44:39Z 完跑（总 40m34s：wc armA 8m16s / wc armB 8m36s / dom armA 11m04s / dom armB 12m38s，全 rc=1 完成形）。判读器＝k244-judge2 口径（页键＝status 行 token 2 `\S+`；教训在案：`([^:]*?) :: ` 后段搜索会落测试名伪页键）。

**wc 腿（363 页，页集 GONE=0/NEW=0 恒等）**：armA 18156P/189F/8T → armB 17937P/188F/8T。F/T 页 diff 恰 1 页＝**upgrading-enqueue-reactions.html A P4/F1/T0 → B P5/F0/T0**（增益精确闭合，零 P2F）；F 页多重集 95→94 仅目标键 −1；全绿 >300P 页零漂移。P 总差 −219 全落两页：gethtml.html −220（A 3605P→B 3385P，双臂 T1 恒等＝已知截断浮动族：k242 +107 / k243 −1148 / k244 −94 / 本轮 −220）＋目标页 +1。

**dom 腿（388 页，页集恒等）**：armA 60282P/3F/4T → armB 59963P/3F/4T。**F/T 页集双臂恒等（3F/4T），F 页多重集 SAME＝REG=0**。P 总差 −319 恰两页＝Range-mutations-replaceData −254（A 741P→B 487P）＋Range-mutations-dataChange −65（A 725P→B 660P），双臂 T1 恒等＝已知截断伪影族（k244 同页 +469 同形）。本轮 interface-objects 无 wobble（双臂 T 恒等）。

**电池判定＝PASS**：增益 +1F（census 头数口径）与 solo 精确闭合，回归面零未解释项。**census 92,684 → 92,685，距 DC-3 ≥94,093 = 1,408**。（判读双源：本席独立判读器与兄弟席 auto-judge 等待器〔pid 1942732〕各自产出，数字逐项一致后采信。）

## 挂账

1. **reaction-queue T6 adopt 前拉**（1F）：完整 spec 反应栈（per-element queue＋CEReactions 帧栈＋backup queue＋microtask 排空）。
2. **enqueue-custom-element-callback-reactions-inside-another-callback.html 8F**：iframe realm 内直接构造反应管线全死（`got [] length 0`）——base 派发面＋队列语义两层。
3. **isSameNode 栈溢出**：probe 链式对账触发递归到 `Maximum call stack size exceeded`（潜 shim 缺陷，独立挂账）。
4. **attribute-changed-callback 3F**：define snapshot 机制（observedAttributes 返回后 define 的入队时点）。
5. **held-strongly 4F**：GC/WeakRef 时敏面。
6. **microtasks-and-constructors 1F**：parser microtask 时点。

## 环境备注

- 判读 bin：`systemd-run --user --scope -p MemoryMax=8G -p MemorySwapMax=2G env RUSTY_V8_ARCHIVE=$HOME/work/v8-anchor/librusty_v8.a cargo build --release -p zero-wpt-runner`；shim 拼接 34 part `node --check` 过（12,740,866 字节）。
- 双臂 bin 均本轮构建、冻结于 /tmp；incoming 两提交（s968 收账/kb459 docs）均 docs-only，engine 字节零变化 ⇒ 双臂对锚有效，A/B delta＝纯刀面。
- 探针页 zz-k245-probe1 跑后已删除（wpt-data gitignored 不入库）。
