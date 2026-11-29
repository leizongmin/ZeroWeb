# html-semantics M2 兼容性守成巡查（M2 切片 soak/patrol）

> **当前轮次：s843 收账完毕（2026-11-29 07:59 收账；all.done 07:55:41）｜runner **129th 九证窗 hold 主读命中**＝五点恒 a15b8b34/132,128,248 SAME-BYTES＝对端零码刀九窗承＝bridge 面零变残驻九读＝**wob r160 swing closed re-hold 命中**（l1 Pass/l2 Pass＝r159 单窗摆一窗闭合＝swing-closed 分支）＝**corpus 恒等回形**（census 双腿 234/234＋canon 合腿 5ba7bb2a＋stable 回 d4ac7fb4/8515＋disagree=0＝l1u 三代逐字节同＝摆仅 l2 一窗游走）＋FLIPS c92accb1 十窗恒＋窗零移七连主读命中（禁 pull 纪律七演成功）＋band r276 八十一 carry＋批墙钟 5m23s 快腿形｜明细见本轮状态**

## 本轮状态（s843 收账＝129th 九证窗 hold＝窗零移七连＝wob r160 swing closed＝corpus 恒等回形＝残驻九读）

- **窗形**：点火 07:48:48→judge 07:50:18 clean-soak 3×45s clean-soaked（**90s 快形**零让位）→批 leg1 118s/leg2 127s（快腿形）/bridge/solos 17s+16s→all.done 07:55:41＝**批墙钟 5m23s** 零 ABORT；日界零跨。
- **窗零移七连主读命中**：armstart 18d13298d/07:48:48==judge HEAD==legs.head＝18d13298d＝**窗口在跑禁 pull 纪律七演成功**（s837 首演→…→s842 六演→s843 七演＝零移七连链）；开工 sync pull 07:49:20 为零位移空转（behind=0 HEAD 未动＝零移动实质条件持＝续轮教益：先查窗态后 sync）。
- **runner 五点恒 a15b8b34/132,128,248＝129th 九证窗 hold 主读命中**：pre=mid=post=bridge.runner=armdisk 全 SAME-BYTES（s835 founding→八证承；armdisk cmp s842=0）＝对端零码刀九窗承；warm build err=6 六 crate 链 rerun 噪声承＝**probe C=1 良性十窗连**（s834..s843）。
- **leg1 Compiling=0 Fresh=0／leg2 C=0**＝**C=0 恒承七连**。
- **wob r160＝swing closed re-hold 命中＝r159 单窗摆一窗闭合**：四分支 watch **swing-closed 分支命中**（l1 Pass＋l2 Pass）＝wob 键逐 subtest 双腿全同（2F/2F 形）＝r159 l2 游走 Fail 闭合＝**单窗摆形**（非二窗 confirm；与 r125-to-r130 family 多窗形对比如实记）＝runner SAME-BYTES 联证 flake 形收口。
- **corpus 恒等回形**：norms 8517/8517 总行恒＝census **l1 234/l2 234 Fail**（l2 回落）＝canon **双腿 5ba7bb2a 合腿回**（腿劈消失）＝stable.canon **d4ac7fb4/8515 回**（wob 键回 stable）＝**disagree=0 回**＝GONE=3（wob 键出 gone）＝NEW=1（sizes-auto）IDENT＝legNonly 0＝**l1u 三代逐字节同 s841/s842/s843**（l1 从未动＝摆仅 l2 一窗游走）＝恒等七连断后一窗回形。
- **bridge rc=101 1851P/4F＝残 4F 驻留主读九窗＝面零变**：keys 1851 vs b843 1854＝GONE=4 fail=4 NEW=1（wire_container_and_condition_roundtrip）＝四族键与 NEW 逐键全同 s842..s835＝bridge keys cmp s842 IDENT＝对端修复仍未落＝车道挂账承（4 panicked 行＝4 残测正常 panic 输出形非崩溃）。
- **FLIPS＝28 键 c92accb1 carry 恒（==s843==s842==s841==s840==s839==s838==s837==s836==s835==s833）**＝真值链十窗恒＝摆键不在 flip 集＝known face-drift 零扩散。
- **band r276＝hits=8×2＝eighty-one carry 命中**（band8 八键在场×双腿）。
- **哨位全 hold**：dialog r277 2P/2P **归休承恒廿一窗**＋select r282 279/8F IDENT se.577＋password r282 225/0F＋mpreload r305 15P×2＋waapi r364 1F/1P **heal 廿六窗未发**＋fd r323 121P×2＋**onblur r275 l1 2F/8P 锚／l2 2F/8P 回锚**（s842 l2 3F/7P 摆可见回锚＝swing-closed echo）＋Fset 双腿 IDENT＋dual-emit 4 行 n=2 恒＋stacks 0/0/0＋rc1=2 rc2=2 rcb=101 常态形。
- **solos 健康形 carry 九窗**：arm 18938B 逐字节同 s842 ×2（点火前预读已证）＋batch 19083B ×2 同形（solo1 与 s842 唯一差异＝Finished 计时行 0.16s→0.17s 良性构建计时噪声；solo2 逐字节同）＝崩溃形零复发。

## 基线决策（s844）

- **s843 收账（2026-11-29 07:59）**：runner 129th 九证窗 hold 主读命中（五点恒 SAME-BYTES）＋窗零移七连（禁 pull 纪律七演成功）＋bridge 面零变残驻九读＋**wob r160 swing closed re-hold 命中＝corpus 恒等回形**（r159 单窗摆一窗闭合＝census 234/234＋canon 合腿＋stable 回 8515＋disagree=0＝l1u 三代逐字节同）＋FLIPS c92accb1 十窗恒＝明细见本轮状态。
- **基线轮转（s844 部署时执行）**：**b844＝cp b843.keys＝1854 keys/9f650ea7 冻结承**（残 4F 暴露面十窗持＝全清修复 watch 锚）＝**drop b840**（KEEP 锚承：s634×2＋s477×4＋ob.s559＋s815..s843 stable/flip 对×29＋b841/b842/b843/b844＋se.577＋wob1/band8/fd121）。
- **runner 世代锚＝a15b8b34/132,128,248（129th 承）＝s844 窗＝129th 十证窗 watch**：armdisk==a15b8b34＝十证窗 hold 主读；≠＝**130th founding＝对端续刀归因候**（归因序承：残 4F 修复刀＞css 续刀＞build-state replay＝warm crate 名单＋bridge/corpus 面变联判＝C 计数读 stderr 承）。
- **主预判（s844）＝wob r161 四分支 watch 核心＋恒等续读＋零移八连候**：**wob r161 四分支**（双 P 持＝re-hold 续＝dual-P 弧续 main-read＝恒等回形续窗候／再单腿摆＝间歇摆 watch＝两窗隔摆形 candidate／l1 Fail+l2 Fail＝dual-F agreed 新伤＝对端刀伤 definite candidate／l1 Fail+l2 Pass＝mirror＝leg-swap watch）＋runner SAME-BYTES 下恒等＝flake 收口承＋bridge 残驻十读候（vs b844）＋corpus 恒等回形二窗候（canon 5ba7bb2a＋stable d4ac7fb4/8515＋census 234/234 持）＋dialog r278 廿二窗＋ob r276 锚形＋select r283＋password r283＋mpreload r306＋waapi r365 廿七窗＋fd r324＋band r277 八十二 carry＋FLIPS c92accb1 十一窗候＋leg1 C=0 恒＋solos 健康形＋**窗零移八连候（禁 pull 纪律八演）**＋兄弟让位形 watch 承（s840 全让形＋s841..s843 零让形＝两形均常态）＋premature 续核＋日界 watch。

## 下一步（s844 部署清单）

1. 目录复制与 drop 清单：/tmp/s844＝copytree /tmp/s843＋stale s843 窗 artifacts 清除（flow markers＋三链 pids/logs＋legs stamps/logs＋runner 五点+armdisk+bridge.runner+face1＋warm.build×6＋probe×4＋solo 双组全套（含 arm wall 快照）＋norms/canons/stable.canon＋new/gone/flip/disagree/both/k1/k2/s1/s2/legNonly＋s843.bridge.*＋s843-bridge.*＋se.cur/ob.* 窗值＋ignition.stamp/armstart.s843/window.s843.judge）＝**b844.keys=cp b843.keys＝1854/9f650ea7 冻结承**（md5 双验＋1854 行核）＝drop b840.keys＝KEEP 锚承。
2. 轮转 rotate-s844.py：s843→s844 全量行枚举＋排除行 verbatim 双锚（bridge-extract.sh:1 头注 s843 形＋analyze2.sh:58 wob 头 wob1 r160）＝九坑 b843→b844 三处显式（**锚形用 post-blanket 形**：blanket 只换 `/tmp/s843/` 目录 token＝`/tmp/s844/b843.keys`，bNNN 键 token 存活由九坑显式换＝s843 首演承）＋rearm 改名＋wc -l 全等审计＋bash -n ×11＋chmod。
3. head-s844.py：bridge-extract.sh 头注整行重写（s843 窗账 condensed＋摆窗回形如实记＋129th 九证窗 hold＝零移七连＝残驻九读＝wob r160 swing closed＝judge 90s 快形＝批墙钟 5m23s 快腿形＝FLIPS c92accb1 十窗恒＋s844 预注册 incl. 十证窗 watch＋bridge vs b844 watch＋wob r161 四分支（间歇摆 watch 核心）＋dialog r278 廿二窗＋零移八连＝禁 pull 纪律八演；gate：129th≥2/130th≤2/b844≥4/a15b8b34+9f650ea7+收账后 HEAD 命名/fire-last 命名＝幂等重写形承）。
4. phase5_s844.py（配方第一百轮）：标签 bump（dialog r278/select r283/password r283/mpreload r306/waapi r365 二十七窗/fd r324/onblur r276/band r277 八十二）＋realization tokens（「twenty-first realized at s843」「8F IDENT held realized at s843」「0F held realized at s843」「r304→r305」「twenty-sixth」「r275 ob l2 回锚 swing-closed echo realized at s843」「eighty-one realized at s843」）＋wob r161 前缀（**r160 双 P swing closed realized at s843＝单窗摆回形＝swing-closed 分支命中**）＋COMMON swap（OS＝s842 窗 COMMON 长形 unique 锚含 3x45s clean-soaked；NEW COMMON＝s843 回形窗实况：judge 07:50:18 90s 快形＋零移七连窗 18d13298d＋129th 九证窗 hold＋残驻九读＋wob r160 swing closed＋census 234/234＋canon 合腿 5ba7bb2a＋stable d4ac7fb4/8515＋disagree=0＋批墙钟 5m23s 快腿形）＝ENTRY r160 insert（TS＝现行尾戳「arm 07:24:58/4149d654ecc46de6aab6179c0bbf07e3d3aa1236 to window 07:26:28/4149d654e 0 commits no-move」＋')'*32＝INS 尾接新尾戳「arm 07:48:48/18d13298d0cf060737033fbbe25b024d2705325a to window 07:50:18/18d13298d 0 commits no-move」＋')'*32＝(o_ins,c_ins−32)=(5,3) 契约＝delta −1500→−1530）＋**states append /8515**（stable 8515 本轮回值＝s841 形承）；'0 commits no-move' 47→48；evo/win 158→159 tail r160/s843；states tail 8515；TS COMMON 位置锚 'arm 03:32:06/15a5515fb…'。
5. fire-last 处方五十演：master 收账 commit/push 完成→fetch 预检（behind=0 零 pull 形承；behind>0＝deferral 形承＝pull 全在点火前）→warm build（129th 十证窗预期＝SAME-BYTES 三读并记＝C 读 stderr）→probe→arm solo ×2（repo 根起 LC_ALL=C FILTER timeout 300）→armdisk 读＝十证窗形回填→armstart 两行；**续 session 开工先查窗态后 sync**（窗在跑零位移 pull 空转亦避＝s843 轮教益承）。
6. 三链点火：绝对路径字面量直形承＋ps 字段法分离核（launcher-transient recheck 判据承）。
7. 本提交不含 s844 臂记录（收账-点火解耦承）：点火事实盘面为准＝s844 收账轮开读 pids.s844.*/armstart.s844 核。
---

## Mission

以 WPT html/semantics corpus 分域为验收标准，按子域切片推进（建议序：forms
约束与控件状态 → tabular-data → document-metadata/grouping/text-level →
embedded-content → links/microdata），每域独立收口出数字。

**关键约束**：
1. **WPT 标尺先行**：M1 纯资产切片零源码改动
2. **分域收口制**：一个子域一个数字，不设总通过率门禁（corpus 太大）
3. **轻量修复优先**：约束校验/IDL 面走 shim；触 DOM parser 核心的深结构改动
   单独立项征询

覆盖范围（十个初始子域，fetch 脚本 DIRS 同清单）：forms（最大，含深层子目录
按 web-animations 先例追加）/ embedded-content / document-metadata /
grouping-content / text-level-semantics / tabular-data / interactive-elements /
scripting-1 / links / microdata。

### 排除（明确不在范围内）

- **table/multicol 等布局渲染差异** — rendering-compat 域
- **iframe 浏览上下文树** — navigation-compat M3 门控域
- **媒体元素播放语义** — media 系已归档 goal 域（embedded-content 中的媒体
  元素属性面归本 goal，播放管线不碰）
- **ARIA/无障碍映射** — 未立项域，挂账

---

## Support Envelope

### 在范围内

| 领域 | 具体内容 | 说明 |
|------|----------|------|
| engine shim | 元素 IDL 面/约束校验/状态机语义 | part 系 JS 语义 |
| dom/style-system | 属性解析与反射（不碰 parser 核心与布局） | 轻量优先 |
| WPT 资产 | html/semantics 十子域导入（分批） | fetch 脚本 + 账本回填 |

### 依赖约束（run-rules §9 碰撞管理）

- **与 rendering-compat**：布局/绘制差异记账回流（table 布局是其活跃工作面），
  本 goal 不越界修渲染
- **与 navigation-compat M3**：embedded-content 的 iframe 面只做元素属性，
  frame 树语义挂其门控
- **与 css-parser 流（本会话 fuzz 修复侧）**：CSS 解析面零交集

---

## Done Criteria

- **DC-1** 十子域导入 + 分域基线 + csv planned 行回填（每域独立数据行）
- **DC-2** 逐域收口：forms / tabular-data / document-metadata / grouping /
  text-level / interactive-elements / scripting-1 / links / microdata /
  embedded-content 各自"分级通过率不再下行两个连续轮次 + 余案归因挂账"
- **DC-3** 回归测试账本纪律（imported-tests.txt）；make test 全绿、make reftest
  零回归、product-smoke 逐字节恒值

## 里程碑

M1 导入与分域基线（✅ 2026-10-15）→ M2 forms 域（最大杠杆，多切片）→
M3 其余九域依序推进 → M4 总收口归档。

## 轮次账
- **2026-11-13 M2 切片 415**：ior jQuery append() 新红根因修复收口轮
  （driving 1F→P，shim 四件套：part01 链接臂逐子真锚 + part05
  TreeOrderSync 倒序/BaseIdxShift prev 回落 + part04 iAH 槽锚逐子
  真锚）——四腿勘根闭环：round-1「同源翻转」系树误标（s413 批构建
  20:04 早于 B1 5d26a28eb 20:13 与收账 commit 22:04，实为异源）、
  腿 1 rustc 非确定性真实但退出因果链、腿 2 native 排空假说
  kill-switch 证伪 + 探针 ts 缺失误绑撤回、腿 3 视图源探针定谳
  B1 record 级 prevSibling 逐子镜像 → 同锚顺插 LIFO 倒转批视图。
  首轮 maketest 暴 t8e 多节点批新红（共享/真锚双读方语义冲突）→
  消费方全量审计四件套收口。验证：ior ×3 全 Pass + t8e 7/7；终稿
  sweep ×2 join 双腿恰 2 state-diff（ior F→P + home-end 族内换位）
  new=0 gone=0、cross 仅族内漂移、数字闭合无残差；make test 155 腿
  154 绿 + engine lib 3911P/7F 逐名 IDENTICAL 零位移。
  **在册红 213F+16T→212F+16T**（−1F ior 解挂）。挂账新增 bucket
  重复条目 parentSel 字符串 "null"。详
  evidence/2026-11-13-m2s415-ior-jquery-append-attribution.md（腿 3
  节 + 卷首/腿 2 更正注）。
- **历史轮次账（2026-10-15 M1 至 2026-11-12 M2 切片 413）**：完整原文已按原样迁至 [html-semantics-compat/archive/round-ledger-2026-10-to-11-13.md](html-semantics-compat/archive/round-ledger-2026-10-to-11-13.md)。

## 依赖约束备注

form-validation 遗产为 forms 域起点；html-syntax-compat（编号 40，已收口）的
parser 面资产为消费基础。
