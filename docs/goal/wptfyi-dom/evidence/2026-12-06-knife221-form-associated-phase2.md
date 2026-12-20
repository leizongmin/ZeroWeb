# 刀k221 判读证据：form-associated 簇二期（setValidity live 引用＋anchor ns 门＋label FACE 臂＋plain .form accessor）

日期：2026-12-06（s10k221）　bin：单 bin `12731f6b2dbffb8ff2d69204019fce2b`（发射前 v1 探针钉面 7 测全绿，双轮同 bin）
基线锚：k220-s4 = 16680P/273F/10T（F∪T 283 键，规范化键形 `page :: name`）

## 刀面（part03 四处，全部真实页钉面驱动）

1. **setValidity 写穿 live 引用**：新增共享同步 `_zwSyncValidity117(host)`——把
   `_ceValidityStore`（flags/message/any/has）投影回 `_ceValidityStateCache` 缓存的
   ValidityState 对象（k220 引入），十键 `!!(st.has && st.flags[k])` 逐一回写＋`valid`
   聚合重算；setValidity 尾写穿＋validity getter 读前同步双向。判据钉面：判据体取一次
   `const validity = control.i.validity` 引用跨多次 setValidity 断言（k220 的纯缓存
   getter 不回写→持有引用恒旧值）。
2. **anchor 双门序**：spec 步序修正——anchor 非 null 时先 namespaceURI 非 XHTML →
   TypeError（判据 `createElementNS('some-random-namespace','foo')` 钉面），再
   shadow-including 后代走查 → NotFoundError（k220 无条件走查抛 NotFoundError＝
   "did not throw"）。
3. **label FACE 臂×2**（trap 世界）：`_zwLabeledControl` for 臂＋子树 walk 臂各加
   `_zwCeIsFace117(cand)` 判定（`_zwIsLabelableSelTag` 七内建 tag 不含 CE；plain 版
   `_zwIsLabelablePlain117` k220 已有 FACE 臂）→ label.control／label→control 点击
   转发两面同修（labels 页 2F）。
4. **plain 世界 own form accessor CE 臂＋attr owner 文档树门**：innerHTML 解析产物
   `_zwMEl` 节点构造期安装 own `form` accessor（get: `_zwFormGet`）恒遮蔽 CE 类 getter
   → CE 臂前置 `if (_zwCeIsFace117(this)) return _zwCeFormOwner117(this)`；
   `_zwCeFormOwner117` attr 臂加文档树/摘除门——el 不在文档树（`_elCut` 命中 cutEl 或
   parentNode 走查 ≤64 跳不达 document/documentElement）→ 返 null（Disassociation
   remove 后 owner 滞留旧 form 的根因；spec #form-owner 步 1＝内容属性在节点树内按 id
   命中，摘除元素 getElementById 恒命中旧 form）。

## 核心发现：plain 世界 own accessor 遮蔽（三层探针定谳，zz-k221-d1/d2/d3 已删）

innerHTML 形四测试红点根因：static 解析与 createElement 产物走 trap 世界（proxy），
innerHTML 解析产物是 plain 对象且构造期 own accessor 遮蔽类 getter。d3 探针钉面：
`Object.getOwnPropertyDescriptor(el,'form').get !== CE 类 getter`（own property 在案）
＋ `delete el.form` 后 `.form` 复原走类 getter＝遮蔽铁证。d1/d2 侧写：owner 路径全
null（attr 臂在摘除态）＋upgrade 形 host 身份正常＋解析祖先 null。

**挂账（无语料钉，未修）**：innerHTML pre-registered CE 的 ctor 在 parse 期跑、连接时
应派发 formAssociatedCallback——shim pending 窗无连接时首派（`_ceApplyConn` insert 臂
不达 plain fragment apply）。真实页无语料钉面，归 k222 顺带。

## 电池判读（launcher 单例 flock＋bin md5 内嵌断言＋TIME_LIMIT=1800 双轮）

**s1 = 17760P/273F/10T；s2 = 17305P/273F/10T(+2 wobble Timeout 键)。**

对 k220-s4 锚 comm：

- **GONE=4 与发射前预测精确一致**（零 surprise）：validity and setValidity（live 写
  穿）＋LABEL association＋LABEL click（FACE 臂）＋Parsed, connected, then upgraded
  （attr owner 文档树门）。form-associated 族键集 s1≡s2 恒等，残面键无一变化。
- **NEWIN=0（4 键回流＝在册摆动族非回归）**：declarative-shadow-dom-opt-in 四键
  （DOMParser/document.write/iframe×2）——k220 收账在册「GONE 摆动族 4 ... k214/
  k215/k216 截断摆动族」同一批键：k220-r2 截断浅未跑到（GONE 形），k221 两轮页跑得深
  （+29P 同页）暴露既有红。三证：页级 Timeout 键三轮恒在（页死法不变）；刀面零
  declarative 触点；同页 +29P＝子测通过更深非破坏。
- **s1≢s2 三键差**（reference-target/tentative 两页）：s2 中 property-reflection＋
  property-reflection-idl-setters 双双整页 Timeout（s1 两页跑完：1 真 Fail .labels
  ＋全过隐形）——发射窗内兄弟流 802% CPU 多核负载（异 clone 非本仓路径）
  撞墙钟＝wallclock-contention 整页 wobble 在册形态，s1 形为准。
- **ΔP 双轮精确闭合**：
  - s1 对锚 +1080 = +4（GONE 翻绿）+29（opt-in 页深度）+1047（gethtml 页深度抖动，
    页级 Timeout 恒在）✓
  - s2 对锚 +625 = +4 +29 +620（gethtml）−21−7（s2 wobble 两页截断）✓
  - gethtml 深度三轮 0/+1047/+620 巨幅摆动＝在册巨页截断噪声（±千级），不记账。

**census 记账 +4**（92,514 → 92,518；DC-3 ≥94,093 余 1,575）：仅 GONE 4 键稳定翻绿，
截断深度摆动不记账（P 总量随负载浮动 ±千级不可作簿记口径）。

## solo 终态（同 bin，电池发射前）

- form-associated 族 F/T 23→19（−4F）：翻绿四键与电池 GONE 四键一致；v1 探针镜像
  真实页钉形 7 测全绿（static owner＋dispatch／static remove disassociation／
  innerHTML attr 序列／upgrade owner／label FACE／held validity live／anchor TypeError）。
- 残面重定谳（k222 候选，见下）。

## k222 候选归因图（本轮电池窗只读定谳，未落刀）

1. **anchor walk 身份分裂**（validation `"anchor" argument` 1F——同键形状变化：
   TypeError 门已修好，现败于 walk 侧 "given anchor is not a descendant"）：
   `control.querySelector('light-child')` 产物视图 parentNode 链不含 host 视图 →
   合法后代误判。修＝anchor 归一（handle/plainCeId 身份比对或规范视图解析）后走查。
2. **D 面 dispatch 残三形**（form-associated-callback 3F）：
   - Disassociation history 缺 null＝remove-sweep `_ceApplyConn(c,false)` cutEl
     身份 miss（pd2.remove() 后期望 [form2,null] 实得 [form2]）；
   - Updating-form 容器清空双派 [X,null]（`container.innerHTML=''` 尾段）；
   - Updating-id identity mismatch（`pd1.form === form2` 打印同形身份分裂——
     forms 集合/getElementById 产物 wrapper 身份不一致）。
3. **formDisabledCallback 状态机**（form-disabled 8F）：`:disabled`/`:enabled` FACE
   臂（part04 `_rdAble` 七内建＋FACE 判定）；升级尾初派＋attr/fieldset.disabled/
   插拔 sweep 有效态变化派发（祖先已 disabled 时 own attr 翻转不派＝判据钉面）；
   FormData/submit 排除 disabled FACE。
4. **owner form checkValidity CE 臂＋:valid :invalid CE 臂**（validation 2F）：R57
   收集面 CE 臂（form.checkValidity 消费 FACE customError）＋part04 伪类
   `_validityState` CE 臂。
5. **delegatesFocus 链**（label-delegatesFocus 2F）：label 转发已通（k221 FACE 臂），
   focus 委托未达 shadow delegate——focus 转发面待修。
6. **target-element GC**（1F）：时敏族在册，低优。
7. **pending 窗连接时首派缺口**（无语料钉，顺带）。

## 收尾留痕

fmt rc=0 零 .rs 变更（纯 .js 刀面）；探针页电池前删净（`grep -c zz-` = 0 验证）；
判读键形统一 `page :: name` 双侧同提取式（LC_ALL=C awk）；Pass 计数用 awk 不用 grep
（wptlog-grep 二进制失效假绿在册）；s1-vs-anchor 首版逐页 ΔP 表因相对路径重定向落空
（CWD 非 /tmp），绝对路径重建闭合。
