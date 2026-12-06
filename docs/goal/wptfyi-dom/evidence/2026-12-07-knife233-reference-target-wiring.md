# 刀 k233：shadow-dom reference-target 接线——invoker 三连消费臂＋gethtml RT 序列化＋labels 逆臂

- 日期：2026-12-07
- 语料：`shadow-dom/reference-target/tentative/`（15 页家族；k232 电池锚内 33F＋1T）
- 目标红键 33：invoker 三连 9（commandfor/popovertarget/interestfor 各 3）＋gethtml 3＋
  form 7＋aria-labelledby 5＋event-path 9（含 1T）＋property-reflection labels 1
- 本刀收 **11**；form（7F，owner 机器域）／aria（5F，aria-utils 解析域）／event-path
  （9F＋1T，事件路径 retargeting 域）留 k234+；gethtml 余 2 挂账（见下）

## 根因谱

DC-2 首切片已落 referenceTarget IDL（part03:2330 工厂视图／part06:5831 hydrate
meta accessor／template 属性 echo part05:9355）与反射矩阵 RT 臂
（`_zwRtResolveTarget` part03:25304——label-for／list／form-getter 三接线位，矩阵
IsNull/ReflectsHost 断言全绿）。残红全在**消费面未接线**：

1. **invoker 三连**：popovertarget（part01 `_zwPopoverTargetActivate`）、
   commandfor（`_zwInvokerCommandActivate`，attr 面＋刀107 IDL store 兜底）、
   interest（part05 `_resolveTarget`，attr/store 双 return）目标解析到 shadow host
   即止——idref 指向 host 时 spec 语义须经 RT 进 shadow 树（语料三态钉死：
   RT 命中 → host 不 toggle 而内部元素 toggle；RT null → host 本身；RT `""` →
   idref 整体无效 → 双零无动作）。
2. **gethtml 序列化**：`shadowrootreferencetarget` 属性不发射（clonable 与
   customelementregistry 之间序位）；第三案另钉**命令式根带 init
   customElementRegistry 选项也发射 shadowrootcustomelementregistry**（s10 刀⑧
   「declarative 限定」为旧判读——语料无负面钉面，本刀解除）。
3. **labels 逆臂**：`for=host-id` label 的 RT 透传收集——矩阵 `.control` 反射返
   host（k221 臂既有，不动）；内元素 `.labels` 须含外层 label。

## 修复面

### 三态消费 helper——part03 `_zwRtConsumerTarget`（`_zwRtResolveTarget` 邻位）

与矩阵域 resolver 分形（矩阵 IsNull 不区分「RT 未设」与「RT 无效」，consumer
必须区分）：RT null → 原元素原样（host 既有语义）；RT `""` → null；RT 非空命中 →
shadow 内目标；miss → null。解析通道同母体（shadowRoot → referenceTarget 双域
accessor → getElementById 优先 querySelector 兜底）。

### invoker 三连接线（4 调用位）

- part01 popovertarget：目标获取块后（store 面与 attr 面汇流点）。
- part01 commandfor：`if (!target) return;`（刀107 store 兜底后）前、tSel 计算前。
- part05 interest `_resolveTarget`：attr 分支 return 与 store 分支 return 各包裹。
- 消费形统一：`_k233X === null → return`（无效无目标）；否则 target 取返回值。

### gethtml 序列化（part05 五编辑）

- `_zwResolveRoot180` 双分支返回视图补 `rt` 字段（声明式视图 own 字段直读／
  wrapper referenceTarget accessor 双域读）。
- 三发射臂各插 `shadowrootreferencetarget="…"`（null 不发射、空串发射 `=""`、
  `_zwMEscapeAttr` 转义；序位 clonable 与 adoptedstylesheets 之间）：
  `_zwGetHtmlImpl` self-pre／`_zwSerNode180` nested-mid／`_zwCloneSrTemplatePrefix`
  克隆传输臂（engine 重解析后由模板属性 echo 臂回读）。
- cerEligible 去 `declarative === true` 共 conjunct（双分支）：根带自有 registry
  槽即回写（DECL_NULL 印与 init registry 实例同判）。

### labels 逆臂（part03 plain 扫描）

`_zwInternalsLabelsPlain117` 收集判定扩 RT 透传臂：ctl 非 self 时独立解析
for→host→RT（plain 标注控件面无 k221 返 host 臂），`_zwRtResolveTarget(cand) ===
hostEl` identity 比较命中收集。**trap 面扫描（part04 `_zwLabelsCollection`）同形
臂经满页二分定谳为挂起源后删除**（见下）——语料 RT 目标产物
（sr.getElementById DFS 产物，sel 身份）走 plain 通道，trap 臂零需求面。

### 语料基建：subset 清单补拉 invoker-utils.js

`interestfor.tentative.html` 引 `/html/semantics/interestfor/resources/
invoker-utils.js`（hoverOver 助手）不在显式清单 → 页脚 script 404 静默跳过 →
promise_test `ReferenceError: hoverOver` 三案全 F 形。fetch-web-components-subset.sh
`SD_REFTARGET_HELPERS` 补条目（pin 不变，raw 单文件拉取）。

## 悬案二分：trap labels 臂满页挂起（臂已删）

trap 臂（`ctl.shadowRoot` 经 `_zwRtResolveTarget` 读）在 property-reflection.html
满页（2701 测）语境把末测 labels 钉成永久 pending（TIME_LIMIT=1800 未完成）；
最小复现页（同判据体单测）则 `got-labels:1` 一次命中无挂起。二分：臂置
`false &&` 禁用 → 满页 RC=0、2701 Pass 全绿（含 labels 键）→ 挂起执行域＝trap 臂
本身。嫌疑机制（未定谳，记档）：live-query collection 刷新环——扫描 fn 内
shadowRoot 读触发镜像/注册面 engine mutation → live 集合失效 → 重扫描。处置：臂
删除（面走 plain 通道已绿，零需求面不保留风险代码）。

## 验证

- 拼接体（34 part 按 js_dom_bridge.rs include 序）`node --check` rc=0；
  特征串计数 `_zwRtConsumerTarget`×5（定义 1＋调用 4）、
  `shadowrootreferencetarget="`×3（发射位）
- 目标页 solo（test-guard 门禁，逐页）：commandfor **3P/0F**、popovertarget
  **3P/0F**、interestfor **3P/0F**（helper 补拉后）、gethtml-serialization
  **1P/2F**（第三案绿；两挂账案见下）、property-reflection **2701P/0F 整页绿**
  （labels 键绿）
- 钉面零漂移：reference-target-basics／shadowrootreferencetarget-idl-reflection／
  property-reflection-imperative-setup／label-for／label-descendant／dom-mutation
  六页 solo 零 Fail；gethtml-ordering 零 Fail
- gethtml.html：锚内即页级 Timeout（既有整页红，非本刀域）；solo 长预算显影
  923 真红体＝solo 语境预算伪影（页预算 solo vs battery 语境先例），页面无
  customelementregistry 断言（grep 零命中）＝cer 改动无涉
- 探针双页（zz-k233-probe/zz-k233-lbl，判读后删净）：Pass 行吞消息先例再现
  （DUMP 断言改 fail 形显影）；DUMP 定谳 SR childNodes 惰性视图 3 kids vs 序列化
  handle 树 6 kids＝s173 镜像臂与 s176 绑定臂双旗标独立、追加叠加
- idl-setters 页 solo Timeout＝**墙钟争抢伪影**（兄弟席 reftest-upstream 764%CPU
  负载 13.6；900s→1800s 2629→2654P 进度推进＝慢非挂）；电池双轮待静默窗发射

## 挂账（k234 候选）

1. **gethtml 声明式含内容序列化双缺口**（本刀余 2F）：①序列化视图 whitespace
   发射——NodeIterator 移除不达序列化读侧视图；②shadow 内容双拷贝——
   `_zwDeclarativeShadowEnsureMirrors`（s173 镜像 appendChild）与
   `_zwDeclarativeShadowEnsureContent`（s176 绑定整表替换）双旗标独立、先绑后镜像
   时 `_handleChildren` 叠加 6 kids。绿页（gethtml-ordering）全为相对比较不受累。
2. **form 7F**：form owner 机器域 RT 臂（association 更新/嵌套树/FACE）。
3. **aria-labelledby 5F**：aria-utils 解析域 RT 透传。
4. **event-path 9F+1T**：事件路径 retargeting 域。
5. trap labels 臂挂起机制定谳（若未来 trap 通道出现 RT 需求面，先探
   live-collection 刷新环）。

## census

GONE 11 刀键（invoker 9＋labels 1＋gethtml 第三案 1）＝11 子测翻绿：
**92,578 + 11 → 92,589，距 DC-3 校准线 ≥94,093 = 1,504**。

## 电池收账（双轮＋A/B 基线字节仲裁，2026-12-07）

**首轮电池**（HEAD c063082a3，bin aff3c9ac，clean worktree `/home/lei/work/zw3-k233-clean` 双轮；s1↔s2 除 1 行 wobble Timeout 恒等）：

- GONE 13×2 轮：11 刀键（invoker 9＋labels 1＋gethtml case-3 1）＋event-path 1 跨流红利＋per-document about:blank 1 环境形。
- **重大回归：gethtml.html 矩阵页 1236P/1145F/1T（锚 2254P/0F）**——失败区起点＝命令式半区首案（imperative shadow, serializable=undefined），锚轮同区间全绿。

**根因（本刀 cerEligible slot-only 误判）**：s10 刀④ attachShadow 缺席默认（part05 k197 else 臂 `_zwCeDocDefault` 盖槽，域语义）与 part03 adopt 走查无 slot 臂把 registry 槽盖到**选项缺席根**上；slot-only 判据把域槽误读为发射资格 → 命令式根整块发射 `shadowrootcustomelementregistry` → 矩阵 assert_equals 整块翻红。solo 期「语料无负面钉面」判定证伪——负面钉＝矩阵命令式半区全量期望串（期判定经 ugrep 陷阱污染，awk 复核仍漏动态构建期望）。

**A/B 基线仲裁**（0a44d452c＝锚电池同源字节，干净 worktree bin c4c73173 双轮，s1↔s2 除 slotchange 1 行 wobble 恒等）：

- gethtml.html 矩阵 2543P/**0F**/1T 双轮 → 矩阵回归＝HEAD-only 字节域，坐落本刀。
- 13 gone 键基线全红 → 刀增益字节级坐实。
- **时域红束（字节无关）**：constructor `constructor` 1F、form-disabled-callback 1F、per-document 整页死、reflect-html-for 整页死（`mergeElements` ReferenceError）、declarative-shadow-dom-opt-in 4F——基线字节今日同形，非本刀账。

**收账修正**（part05 四点，bin 7c6a3b50）：attachShadow 两臂（factory / k197）显式 `customElementRegistry` 选项时盖 `_zwCeRegExplicit = true`；两 cerEligible 位恢复 `declarative === true || _zwCeRegExplicit === true` 并集判据。刀④默认盖槽域语义原样保留。solo：gethtml-serialization 1P/2F（case-3 仍绿）＋commandfor 3P/0F（RT 臂零扰动）。

**修正后电池**（双轮，s1↔s2 **严格恒等**）：

- gethtml.html **0F 双轮**（s1 2198P / s2 3446P，预算截断浮动）——回归清除。
- vs 锚 239 键：anchor-only 13（＝11 刀键＋2 红利）＋fixup-only 8（＝时域红束全量）——**零未解释残差**；修正后 HEAD-only vs 基线今日＝空集。
- 电池总 Pass（锚 16681 / 修正 s1 16287 / s2 17535）：时域红束（reflect-html-for 死＝−364 级）＋页预算浮动污染绝对计数；census 暂记 92,589（+11 刀增量字节仲裁成立）维持，红束消解前不重测绝对线。

**时域翻转观察（未定因挂账）**：reflect-html-for 锚电池 16:22Z 364P 全绿 → 同源 bin 基线 18:44Z 整页死；语料页/helper mtime 10-30 未变；窗口内语料变化＝兄弟席 zz-k233-probe* 迭代（19 文件）＋本席 invoker-utils.js 补拉。constructor/per-document/opt-in 同束。待探针清理后复跑基线电池定因。

**工具纪要**：launcher `|| echo RC=` 吞 make 失败仍写 EXIT=0（RC 行权威，本轮 RC=2＝页脚本错常态）；多文件 awk NR 跨文件累积（FILENAME:NR 标签虚高，逐文件用 FNR）；ugrep 大日志静默零输出陷阱（提取一律 LC_ALL=C awk）。

## 核验席补遗：时域红束定因闭环（2026-12-07，独立核验轮）

上文「时域翻转观察（未定因挂账）」由核验席 corpus 取证闭环，结论＝**换树非时域**：

- 16:22Z 锚电池 launcher cd 至本流主 clone 工作区根（`k232-battery-launch.sh` `cd` 行可查，主 clone corpus，helper 全在）；
  18:44Z 基线/修正电池跑 `zw3-ab-prek215`/`zw3-k233-clean`——两树 `wpt-data` 均为
  独立目录（非符号链接，launcher 头注「corpus symlinked to main clone」不成立），
  subset 清单此前不含以下 5 helper，主 clone 历史拉取含之＝按 clone 漂移。
- 逐键归因（各页 src 实引 × 主 clone 有/电池树 ENOENT × k232 基线字节同形，三证闭合）：
  per-document 整页死←缺 `common/object-association.js`；reflect-html-for
  `mergeElements` 整页死←缺 `html/dom/original-harness.js`（mergeElements 定义处）
  ＋`new-harness.js`；CER-constructor `constructor` 1F←缺 `common/gc.js`；
  form-disabled-callback 1F←缺 `html/semantics/forms/form-submission-0/resources/targetted-form.js`。
  declarative-shadow-dom-opt-in 4F＝截断落位（页级 Timeout 两树共有；锚轮挂死点更早
  未到达该 4 案，本树跑到更晚才挂＝暴露既有红；页与 support/declarative-child-frame.html
  跨树逐字节恒等）。zz-k233-probe* 迭代与 invoker-utils 补拉与本红束无因果。
- 处置：`fetch-web-components-subset.sh` SHARED 数组补 5 项（pin `31597693` raw 全 200
  探针；fetch_raw 失败非致命，旧文件保留）＋两 worktree corpus 离线复制完毕。
  红束消解后重测电池绝对线（本轮 census 92,589 维持刀可归因 +11 口径）。
- 独立判读对账：修正后电池双轮 F/T 集严格恒等（`/tmp/k233-b{1,2}-ft-sorted.txt` 各
  234 键 comm 双空）；vs 锚 GONE=13＝11 刀键＋per-document about:blank（页死遮蔽，非
  刀红利）＋event-path 1（F→P 与 k233 字节精确相关：k232 锚/基线四轮恒 F，修正后双轮
  恒 P，页在 reference-target 语料＝刀域内，可计红利）；NEWIN=8 全量归因如上＝零未解释
  残差，与本席收账「11 刀键＋2 红利＋红束全量」算术相容（per-document 遮蔽键计入红利
  口径差一行，以本补遗逐键表为准）。
