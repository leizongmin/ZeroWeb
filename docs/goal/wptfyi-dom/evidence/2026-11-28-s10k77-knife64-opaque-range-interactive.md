# s10k77 刀64：OpaqueRange 交互/选区刀＝26F 清翻＋ueo 页级 Timeout 消解（活选区 stamp＋原子 ForwardDelete＋listener 桶迁移）

- 日期：2026-11-28（UTC 02:16 chain77 发射）
- 基线：chain76（刀63 后 dom 失败行 82＝Fail 71＋Timeout 11；bin `2e211023a070`）
- 刀体：四文件（part01 `_zwLiveSel`/`_zwUserEditValue`/`__zw_text_forward_delete`/采纳 override listener 迁移/`__zw_text_control_state`；part03 mEl selection IDL 面＋setSelectionRange 升级＋setRangeText 补齐；script_gen 快照 helper 前置＋forward_delete 生成器；user_actions ForwardDelete 原子臂＋良性 NothingToDelete），bin `87e45ed4c374`（发射锚断言＋链尾 md5 恒等）

## 判定（chain77，02:16:26-02:35:32Z 四腿 19m06s，链尾 md5 `87e45ed4c374`==EXPECT_BIN 恒等）

- **san 773P/5F**＝与 chain76 锚同构成恒等（5F＝san-parseHTML 2＋svg-animate 1＋inert-document 2 已知基线；rc=2 为既有常态非本刀产物）。
- **dom 失败行 82 → 55＝Fail 71→45＋Timeout 11→10**：multiset comm **ADDED 0**、REMOVED 恰 27＝interactive-basic 16F＋overlap-and-selection 10F＋update-event-order 页级 Timeout 1（页 Timeout→4P 组成迁移，非回归）。
- 目标页 ΔP **恰 +30**（basic +16／overlap +10／ueo +4 pending→pass）；dom P 总量 −64＝目标 +30＋Range-mutations 截断噪声带 **−94**（dataChange −42＋replaceData −52，两页 F 构成零差排除＝已知页预算截断浮动）。
- **tt 2290P/14F/18T**：F/T 集恒等＋Pass 多重集 md5 逐字节恒等（`3f6d0b180a89…`）。
- **ref 725/725**（Layout 521/521＋Text 204/204）恒等，0 Error。
- **census：+30 → 84,710，距 DC-3 校准线 ≥94,093＝9,383**。
- 争抢注记：ZeroWeb-2 兄弟 clone css 批（/tmp/r64000，独立 target）与我方 dom/tt 腿并发，腿墙钟 8m45s→10m18s 拉长（900s 限额内），判读不受影响（负载争抢伪象只侵墙钟敏感测量）。

## 结构定谳（pre-fix solo＋双 zz 探针）

- pre-fix solo（`FILTER=OpaqueRange-interactive`）26 Fail 恰两形：插入族 8＝`startOffset expected 1 but got 0`（`_textSelection` stale＋ReplaceAll collapse）；删除族 18＝`action was not applicable: Some(NothingToDelete)`（send_keys reject）。
- 探针一（FORCE-DUMP 定谳）：mEl `element.value` 读 'ABCDE' 正常、`selectionStart` undefined（刀63 面无 getter）→ 宿主快照 `(value,0,0)`。
- 探针二（typing 'q' at caret 2）：值落 `'q'`（非 'ABqCDE'／非 'ABCDEq'）＝`_controlValue(sel,…)` 对 mEl 返回空串（mEl attr 写 JS 本地影子，host store 不可达）→ caret-0 全值替换。**querySelector 同样命中 store 读空对象（apply 前缓存 proxy→死节点）→ 宿主快照 value 恒空 → 删除族 plan（'ABC…'×(0,0) 应 Ok）实际全 NothingToDelete＝删除族 18F 唯一自洽解释。**
- ueo 页级 Timeout 根因（源码定谳＋刀后翻面直证）：mEl listener 存 `node._zwMEvLs`（`_zwMElAddEventListener` 扁平数组），s328 采纳 override 派发走 `_dispatchWithBubble`→`_listenerStore[key]` 站桶恒空 → beforeinput/input listener 全 miss → `inputPromise` 永挂。
- ueo 断言形状核验：caret 0 插入 [1,3]→[2,4] 与 `_zwOpaqueRangeAdjust` replaceData 边界规则一致（interactive ① caret1→[1,5] 同规则不同 caret，非矛盾）；beforeinput 旧值/input 新值序＝adjust 须发生在两事件之间；preventDefault→早退无 input。

## 刀面（四文件）

1. **part01**：`_zwLiveSel(el,key,len)` stamp 新者胜（`_zwSelStamp` 单调序 vs `_textSelection._zwStamp`；槽缺省 0/0）；`_zwUserEditValue` 值写抑制窗（`__zwOpaqueRangeSuppress` save/restore）＋窗外精细 `_zwOpaqueRangeAdjust(key,start,delLen,insLen)`（number 臂跳过、外层抑制窗不重复发布）＋槽同步；`__zw_text_input`/`__zw_text_delete` 三点接线（RAW 读空时 `el.value` 回落、活选区读、写走 helper）；新增 `__zw_text_forward_delete`（镜像 delete：选区非空删选区、collapsed 删 caret 后一 UTF-16 单元含代理对成对、caret 吸附原位、beforeinput('deleteContentForward') 取消→'prevented'、末位/空值静默）；采纳 override 派发前 `_zwMEvLs`（扁平）＋`_zwEvLs`（type-map）**move** 进站桶（once 站桶统一承载、双注册保序、station-native 条目不受影响、派发后新增下次拾取）；`__zw_text_control_state(sel)` td registry mEl 活对象快照（value/selectionStart/End 同形 JSON，非 mEl 返 null）。
2. **part03**：mEl `selectionStart/End/Direction` own getter（非文本类 input null＝R2844 口径）；`setSelectionRange` 升级（direction 恒等采纳、changed-check→`_zwScheduleSelectionChange`＋`_zwScheduleSelectEvent`、`_zwSelStamp=++__zwUserSelSeq`）；`setRangeText` FIXME 消化（start/end 缺省取槽选区〔spec 步 3-4〕＋selectMode 重定〔spec 步 8：select/start/end/preserve，R3245 方法表同式〕＋stamp＋事件排程）。
3. **script_gen.rs**：`script_text_control_snapshot` helper 前置（mEl 活态，否则原 querySelector 路径零变化）；`script_text_forward_delete` 生成器。
4. **user_actions.rs**：ForwardDelete 原子臂（javascript_enabled 门，禁用保持计划管线落穿）；DeleteBackward/ForwardDelete 的 NothingToDelete 良性面（resolve 无效果——真浏览器 backspace 无删除面静默成功，interactive-basic「backspace at control start is no-op」断言面；ReadOnlyTarget 等其余原因面维持 reject）。

## 挂账（OR 残账收敛后＝刀后 55 行）

1. 残 19 高亮（OpaqueRange-highlight 8＋highlightsFromPoint 11＝Highlight/CSS.highlights registry 独立域，shim 0 命中，需整面特性刀位评估；电池日志该两页行受页预算截断不显行）。
2. 散池 26F＋T 10（nodes 24 族／events 11 等既有分域，见刀56 残池构成口径）。
3. 语料未钉面（沿刀55/56/62 挂账）：insertNode 元素容器 collapsed startOffset 形／R255 无 body 臂／family is= 假想形 accepted 近似。
