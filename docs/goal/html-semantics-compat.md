# html-semantics M2 兼容性守成巡查（M2 切片 soak/patrol）

> **当前轮次：s844 收账完毕（2026-11-29 08:16 收账；all.done 08:14:42）｜runner **129th 十证窗 hold 主读命中**＝五点恒 a15b8b34/132,128,248 SAME-BYTES＝对端零码刀十窗承＝bridge 面零变残驻十读＝**wob r161 双 P held re-hold 续命中**（间歇摆候落空＝r159 单窗摆收口后双 P 续）＝**corpus 恒等回形二窗**（census 234/234＋canon 5ba7bb2a 持＋stable d4ac7fb4/8515 持＋disagree=0 持＝l1u/l2u 双逐字节同 s843＝双腿零移）＋FLIPS c92accb1 十一窗恒＋窗零移八连主读命中（禁 pull 纪律八演成功＋续 session 先查窗态后 sync 教益首演）＋band r277 八十二 carry＋批墙钟 5m23s 快腿形｜明细见本轮状态**

## 本轮状态（s844 收账＝129th 十证窗 hold＝窗零移八连＝wob r161 双 P held＝corpus 恒等回形二窗＝残驻十读）

- **窗形**：点火 08:07:49→judge 08:09:19 clean-soak 3×45s clean-soaked（**90s 快形**零让位）→批 leg1 119s/leg2 123s（快腿形）/bridge/solos 17s+16s→all.done 08:14:42＝**批墙钟 5m23s** 零 ABORT；日界零跨。
- **窗零移八连主读命中**：armstart 5f0b913dc/08:07:49==judge HEAD==legs.head＝5f0b913dc＝**窗口在跑禁 pull 纪律八演成功**（s837 首演→…→s843 七演→s844 八演＝零移八连链）；**续 session 教益首演**：开工先查窗态后 sync（窗在跑零 pull，sync 延后至窗完成后零位移空转）。
- **runner 五点恒 a15b8b34/132,128,248＝129th 十证窗 hold 主读命中**：pre=mid=post=bridge.runner=armdisk 全 SAME-BYTES（s835 founding→九证承；armdisk cmp s843=0）＝对端零码刀十窗承；warm build err=6 六 crate 链 rerun 噪声承＝**probe C=1 良性十一窗连**（s834..s844）。
- **leg1 Compiling=0 Fresh=0／leg2 C=0**＝**C=0 恒承八连**。
- **wob r161＝双 P held re-hold 续命中＝间歇摆候落空**：四分支 watch **re-hold 分支命中**（l1 Pass＋l2 Pass 持）＝wob 键逐 subtest 双腿全同（2F/2F 形直证）＝r159 单窗摆收口后双 P 续＝两窗隔摆形未现＝恒等回形续窗。
- **corpus 恒等回形二窗**：norms 8517/8517 总行恒＝census **234/234 Fail 持**＝canon **双腿 5ba7bb2a 持**＝stable.canon **d4ac7fb4/8515 持**＝**disagree=0 持**＝GONE=3 持＝NEW=1（sizes-auto）IDENT＝legNonly 0＝**l1u/l2u 双逐字节同 s843**（双腿零移＝恒等全形回）＝r159 摆完全收口形。
- **bridge rc=101 1851P/4F＝残 4F 驻留主读十窗＝面零变**：keys 1851 vs b844 1854＝GONE=4 fail=4 NEW=1（wire_container_and_condition_roundtrip）＝四族键与 NEW 逐键全同 s843..s835＝bridge keys cmp s843 IDENT＝对端修复仍未落＝车道挂账承。
- **FLIPS＝28 键 c92accb1 carry 恒（==s844==s843==s842==s841==s840==s839==s838==s837==s836==s835==s833）**＝真值链十一窗恒＝known face-drift 零扩散。
- **band r277＝hits=8×2＝eighty-two carry 命中**（band8 八键在场×双腿）。
- **哨位全 hold**：dialog r278 2P/2P **归休承恒廿二窗**＋select r283 279/8F IDENT se.577＋password r283 225/0F＋mpreload r306 15P×2＋waapi r365 1F/1P **heal 廿七窗未发**＋fd r324 121P×2＋**onblur r276 l1 2F/8P／l2 2F/8P 锚形持**（回锚后续窗）＋Fset 双腿 IDENT＋dual-emit 4 行 n=2 恒＋stacks 0/0/0＋rc1=2 rc2=2 rcb=101 常态形。
- **solos 健康形 carry 十窗**：arm 18938B 逐字节同 s843 ×2（点火前预读已证）＋batch 19083B ×2 同形（solo1 唯一 Finished 0.17s→0.16s、solo2 唯一 0.16s→0.17s＝双腿仅计时行差良性构建噪声＝4F 结果行逐行同）＝崩溃形零复发。

## 基线决策（s845）

- **s844 收账（2026-11-29 08:16）**：runner 129th 十证窗 hold 主读命中（五点恒 SAME-BYTES）＋窗零移八连（禁 pull 纪律八演成功＋续 session 先查窗态后 sync 教益首演）＋bridge 面零变残驻十读＋**wob r161 双 P held re-hold 续命中**（间歇摆候落空）＋corpus 恒等回形二窗（l1u/l2u 双逐字节同 s843）＋FLIPS c92accb1 十一窗恒＝明细见本轮状态。
- **基线轮转（s845 部署时执行）**：**b845＝cp b844.keys＝1854 keys/9f650ea7 冻结承**（残 4F 暴露面十一窗持＝全清修复 watch 锚）＝**drop b841**（KEEP 锚承：s634×2＋s477×4＋ob.s559＋s815..s844 stable/flip 对×30＋b842/b843/b844/b845＋se.577＋wob1/band8/fd121）。
- **runner 世代锚＝a15b8b34/132,128,248（129th 承）＝s845 窗＝129th 十一证窗 watch**：armdisk==a15b8b34＝十一证窗 hold 主读；≠＝**130th founding＝对端续刀归因候**（归因序承：残 4F 修复刀＞css 续刀＞build-state replay＝warm crate 名单＋bridge/corpus 面变联判＝C 计数读 stderr 承）。
- **主预判（s845）＝wob r162 四分支 watch 核心＋恒等三窗候＋零移九连候**：**wob r162 四分支**（双 P 三窗续＝re-hold 弧续 main-read＝恒等 streak 候／再单腿摆＝间歇摆 watch＝两窗隔摆形 candidate／l1 Fail+l2 Fail＝dual-F agreed 新伤＝对端刀伤 definite candidate／l1 Fail+l2 Pass＝mirror＝leg-swap watch）＋runner SAME-BYTES 下恒等＝flake 收口承＋bridge 残驻十一读候（vs b845）＋corpus 恒等三窗候（canon 5ba7bb2a＋stable d4ac7fb4/8515＋census 234/234＋l1u/l2u cmp 持）＋dialog r279 廿三窗＋ob r277 锚形＋select r284＋password r284＋mpreload r307＋waapi r366 廿八窗＋fd r325＋band r278 八十三 carry＋FLIPS c92accb1 十二窗候＋leg1 C=0 恒＋solos 健康形＋**窗零移九连候（禁 pull 纪律九演）**＋兄弟让位形 watch 承（s840 全让形＋s841..s844 零让形＝两形均常态）＋**续 session 先查窗态后 sync 教益承**＋premature 续核＋日界 watch。

## 下一步（s845 部署清单）

1. 目录复制与 drop 清单：/tmp/s845＝copytree /tmp/s844＋stale s844 窗 artifacts 清除（flow markers＋三链 pids/logs＋legs stamps/logs＋runner 五点+armdisk+bridge.runner+face1＋warm.build×6＋probe×4＋solo 双组全套（含 arm wall 快照）＋norms/canons/stable.canon＋new/gone/flip/disagree/both/k1/k2/s1/s2/legNonly＋s844.bridge.*＋s844-bridge.*＋se.cur/ob.* 窗值＋ignition.stamp/armstart.s844/window.s844.judge）＝**b845.keys=cp b844.keys＝1854/9f650ea7 冻结承**（md5 双验＋1854 行核）＝drop b841.keys＝KEEP 锚承（s815..s844 对×30）。
2. 轮转 rotate-s845.py：s844→s845 全量行枚举＋排除行 verbatim 双锚（bridge-extract.sh:1 头注 s844 形＋analyze2.sh:58 wob 头 wob1 r162 前缀）＝九坑 b844→b845 三处显式（**锚形用 post-blanket 形**：blanket 只换 `/tmp/s844/` 目录 token＝`/tmp/s845/b844.keys`，bNNN 键 token 存活由九坑显式换＝s843/s844 首演承）＋rearm 改名＋wc -l 全等审计（245）＋bash -n ×11＋chmod。
3. head-s845.py：bridge-extract.sh 头注整行重写（s844 窗账 condensed＋恒等回形二窗如实记＋129th 十证窗 hold＝零移八连＋教益首演＝残驻十读＝wob r161 双 P held＝judge 90s 快形＝批墙钟 5m23s 快腿形＝FLIPS c92accb1 十一窗恒＋solos 健康形十窗＋s845 预注册 incl. 十一证窗 watch＋bridge vs b845 watch（残驻十一读/全清/深化三分支）＋wob r162 四分支（恒等 streak 候＋间歇摆 watch 核心）＋corpus 恒等三窗候＋dialog r279 廿三窗＋ob r277 锚形＋select r284＋password r284＋mpreload r307＋waapi r366 廿八窗＋fd r325＋band r278 八十三＋FLIPS 十二窗候＋零移九连＝禁 pull 纪律九演＋续 session 先查窗态后 sync 教益承；gate：129th≥2/130th≤2/b845≥4/a15b8b34+9f650ea7+收账后 HEAD 命名/fire-last 命名＝幂等重写形承）。
4. phase5_s845.py（配方第一百零一轮）：标签 bump（dialog r279 廿三窗/select r284/password r284/mpreload r307/waapi r366 二十八窗/fd r325/onblur r277/band r278 八十三）＋realization tokens（「twenty-second realized at s844」「8F IDENT held realized at s844」「0F held realized at s844」「r305→r306」「twenty-seventh」「r276 ob anchor-form hold realized at s844」「eighty-two realized at s844」）＋wob r162 前缀（**r161 双 P held realized at s844＝re-hold 续＝间歇摆候落空**）＋COMMON swap（OS＝s843 COMMON 长形 '(interval at-window 18d13298d..18d13298d zero-move window = judge 07:50:18 clean-soak 3x45s clean-soaked 90s fast form = '＋OES 'batch wall 5m23s zero ABORT fast-leg form)'；NEW COMMON＝s844 实况：judge 08:09:19 90s 快形＋零移八连窗 5f0b913dc＋129th 十证窗 hold＋残驻十读＋wob r161 双 P held＋census 234/234＋canon 5ba7bb2a＋stable d4ac7fb4/8515＋disagree=0＋l1u/l2u 双同＋批墙钟 5m23s 快腿形）＝ENTRY r161 insert（TS＝现行尾戳「arm 07:48:48/18d13298d0cf060737033fbbe25b024d2705325a to window 07:50:18/18d13298d 0 commits no-move」＋')'*32＝INS 尾接新尾戳「arm 08:07:49/5f0b913dc8cd8b7b9148e91e9913634d500e2f0e to window 08:09:19/5f0b913dc 0 commits no-move」＋')'*32＝(o_ins,c_ins−32)=(5,3) 契约＝delta −1530→−1560）＋**states append /8515**（stable 8515 持）；'0 commits no-move' 48→49；evo/win 159→160 tail r161/s844；states tail 8515；TS COMMON 位置锚 'arm 03:32:06/15a5515fb…'；**line-58 锚形已核**（old_delta==−1530＋wob1 r161==2/r162==0＋'0 commits no-move'==48＋evo 锚 /r159/r160＋win 锚 /s842/s843＋states 锚 8514/8515 join states）＋**Part A 锚形已核**（lines[15] dialog r278→r279 廿二 realized→廿三＋lines[18] select r282→r283 realized→r283→r284＋lines[26] password r282→r283 同形＋lines[32] mpreload r305→r306→r307＋lines[35] waapi r364→r365→r366 二十七→二十八＋lines[39] fd r323→r324→r325＋lines[42] ob r275→r276 realized 形换 r276 anchor-form hold→r277＋lines[56] band r276→r277→r278 eighty-one→eighty-two；wob 前缀 a/b/c 三段 r160→r161 realized 形；final asserts r162==2/r161==0/'0 commits no-move'==49/evo 160 tail r161/win 160 tail s844/states 160 tail 8515/probe 标签八枚）。
5. fire-last 处方五十一演：master 收账 commit/push 完成→fetch 预检（behind=0 零 pull 形承；behind>0＝deferral 形承＝pull 全在点火前）→warm build（129th 十一证窗预期＝SAME-BYTES 三读并记＝C 读 stderr）→probe→arm solo ×2（repo 根起 LC_ALL=C FILTER timeout 300）→armdisk 读 cmp s844＝十一证窗形回填→armstart 两行；**续 session 开工先查窗态后 sync**（窗在跑零位移 pull 空转亦避＝s843 轮教益 s844 首演成功承）。
6. 三链点火：绝对路径字面量直形承＋ps 字段法分离核（launcher-transient recheck 判据承）。
7. 本提交不含 s845 臂记录（收账-点火解耦承）：点火事实盘面为准＝s845 收账轮开读 pids.s845.*/armstart.s845 核。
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
