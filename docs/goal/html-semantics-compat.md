# html-semantics M2 兼容性守成巡查（M2 切片 soak/patrol）

> **当前轮次：s849 收账完毕（2026-11-29 10:16 收账；all.done 10:03:47）｜runner **129th 十五证窗 hold 主读命中**＝五点恒 a15b8b34/132,128,248 SAME-BYTES＝对端零码刀十五窗承＝**probe C=1 承**（单段 check 形）＝bridge 面零变残驻十五读＝**dialog r283 retirement-held 三窗驻留主读命中**＝**wob r166 re-hold 六窗主读命中＝s848 单腿 dup 摆一窗收口＝两窗隔摆弧闭合第二全例（s845→s846／s848→s849）＝corpus 回形五连回主读命中**（l2 235F→234F 回＋canon 双腿 5ba7bb2a＋stable bfa8af61/8514→d4ac7fb4/8515 回＋disagree 1→0 回＋GONE 4→3 回＝l1u 七代不挪/l2u 挪回 s847 形＝s848 摆实为 l2 norm dup 行 canon 8514 多一行）＝FLIPS c92accb1 十六窗恒＋窗零移十三连主读命中（禁 pull 纪律十三演成功＋续 session 教益六演＝零 op pull 承）＋band r282 八十七 carry＋零让位快形＋批墙钟 5m22s 快形回｜明细见本轮状态**

## 本轮状态（s849 收账＝129th 十五证窗 hold＝窗零移十三连＝dialog r283 三窗驻留＝wob r166 re-hold 六窗＝corpus 回形五连回＝残驻十五读＝probe C=1 承）

- **窗形**：点火 09:56:55→judge 09:58:25（**clean-soak 3×45s procs=0 load<3 零让位快形**＝s848 长待 8m45s 形回落＝兄弟负载清＝三形均常态承）→批 leg1 123s/leg2 127s/bridge 24.60s/solos 16s+17s→all.done 10:03:47＝**批墙钟 5m22s 快形回**（≈s847 5m23s 形；s848 5m37s 良性破形不续）零 ABORT＝窗总长 6m52s；日界零跨。
- **窗零移十三连主读命中**：armstart b6273fd7f/09:56:55==judge HEAD==legs.head＝b6273fd7f＝**窗口在跑禁 pull 纪律十三演成功**（s837 首演→…→s848 十二演→s849 十三演）；**续 session 教益六演**：开工 09:57:17 先查窗态（窗在跑零 pull）→all.done 10:03:47 后才 sync＝零 op pull（已最新＝免空转承）。
- **runner 五点恒 a15b8b34/132,128,248＝129th 十五证窗 hold 主读命中**：pre=mid=post=bridge.runner=armdisk 全 SAME-BYTES（armdisk cmp s848=0＋warm md5 pre=post 直证）＝对端零码刀十五窗承；warm build rc=0/errC=6 六 crate 链 rerun 噪声承/wall 40s＝**probe rc=0 C=1＝承**（单段 check 严格形＝禁 build 前置＝zero-product-version 随 HEAD b8fbb40ed→b6273fd7f docs-only 移重编＝s834..s846 C=1 十三窗＋s848..s849 承两窗）＝arm.note.s849 在册。
- **leg1 Compiling=0 Fresh=0／leg2 C=0**＝**C=0 恒承十三连**。
- **dialog r283＝retirement-held 三窗驻留主读命中**：l1 2P/l2 2P＝驻留形持＝dialog 稳态三窗。
- **wob r166＝re-hold 六窗主读命中＝单窗收口确认**：raw wob 键 Checkboxes F＋Radios F 双腿（wob1 band hits=1/1＝**与 s846/s847 held 字节形全同**；s847 re-hold 五窗同 hits=1/1 直证）＝四分支「l1 Pass+l2 Pass held」账面分支兑现＝**wob identity streak 六窗（r160..r166 除 s848 摆窗）**＝s848 单腿摆一窗收口＝r159→r160 先例＋s845 形＝**两窗隔摆弧闭合第二全例（s845 摆→s846 收→s847 驻留／s848 摆→s849 收）**。
- **corpus 回形五连回主读命中＝identity-hold 驻留回**：norms 8517/8517 恒＝census l1 **234F 持**/l2 **235F→234F 回**＝canon l582-1 **5ba7bb2a 持（八窗）**/l582-2 **4850ba00→5ba7bb2a 回**＝stable **bfa8af61/8514→d4ac7fb4/8515 回**＝disagree 1→**0 回**＝GONE 4→**3 回**＝NEW=1 IDENT 恒＝legNonly=0 恒＝**l1u cmp s848=0（l1 七代不挪）/l2u cmp s848=1 且 cmp s847=0（挪回 s847 形）**＝官方读数 stable **234 Fail**/8274 Pass＝**s848 摆实为 l2 norm 双发 dup 行（Checkboxes ×2＝canon 8514 多一行）**＝s849 dup 消失全回＝零码刀 flake 单窗游走收口（runner SAME-BYTES＋l1 七代不挪旁证）。
- **bridge rc=101 1851P/4F＝残 4F 驻留主读十五窗＝面零变**：keys 1851 vs b849 1854＝GONE=4 fail=4 NEW=1（wire_container_and_condition_roundtrip）＝四族键与 NEW 逐键全同 s835..s849＝bridge 24.60s＝对端修复仍未落＝车道挂账承。
- **FLIPS＝28 键 c92accb1 carry 恒（==s848==s847==s846==s845==s844==s843==s842==s841==s840==s839==s838==s837==s836==s835==s833）**＝真值链十六窗恒＝known face-drift 零扩散。
- **band r282＝hits=8×2＝eighty-seven carry 命中**（band8 八键 F 在场×双腿；1/1＝wob 行自身计数非 band 缺席）。
- **哨位 hold 全谱（摆族零复发＝锚形持）**：select r288 279/8F IDENT se.577＋password r288 225/0F＋mpreload r311 15P×2＋waapi r370 checkmark F 双腿 **heal 三十二窗未发**＋fd r329 121P×2＋**onblur r281 l1 2F／l2 2F 锚形持**＋Fset a9e79b58 双腿 IDENT＋dual-emit 4 行 dup(2) 恒（与 s848 逐行同＝无新 dup）＋stacks 0/0/0＋rc1=2 rc2=2 rcb=101 常态形。
- **solos 健康形 carry 十五窗**：arm 双 log md5 88988f6c 逐字节同 s848 ×2＋arm wall 16s/17s＋batch **solo1==solo2 f62de68a＝双腿同落 s848-solo2 字节形**（solo2 逐字节同 s848 solo2/solo1 仅 Finished 计时行差 0.17s→0.16s 良性构建噪声＝两形交替承＝4F 结果行逐行同）＝崩溃形零复发。

## 基线决策（s850）

- **s849 收账（2026-11-29 10:16）**：runner 129th 十五证窗 hold 主读命中（五点恒 SAME-BYTES＋armdisk cmp s848=0）＋窗零移十三连（禁 pull 纪律十三演成功＋续 session 教益六演＝零 op pull）＋bridge 面零变残驻十五读＋dialog r283 三窗驻留＋**wob r166 re-hold 六窗主读命中＝s848 单腿 dup 摆一窗收口＝两窗隔摆弧闭合第二全例**＋corpus 回形五连回（234F/234F＋canon 双腿 5ba7bb2a＋d4ac7fb4/8515＋disagree=0＋GONE=3＝l1u 七代不挪/l2u 挪回 s847 形＝s848 摆实为 l2 norm dup 行）＋FLIPS c92accb1 十六窗恒＋probe C=1 承＋批墙钟 5m22s 快形回＝明细见本轮状态。
- **基线轮转（s850 部署时执行）**：**b850＝cp b849.keys＝1854 keys/9f650ea7 冻结承**（残 4F 暴露面十六窗持＝全清修复 watch 锚）＝**drop b846**（KEEP 锚承：s634×2＋s477×4＋ob.s559＋s815..s849 stable/flip 对×35＋b847/b848/b849/b850＋se.577＋wob1/band8/fd121）。
- **runner 世代锚＝a15b8b34/132,128,248（129th 承）＝s850 窗＝129th 十六证窗 watch**：armdisk==a15b8b34＝十六证窗 hold 主读；≠＝**130th founding＝对端续刀归因候**（归因序承：残 4F 修复刀＞css 续刀＞build-state replay＝warm crate 名单＋bridge/corpus 面变联判＝C 计数读 stderr 承）。
- **主预判（s850）＝wob r167 恒候（identity streak 六窗→七窗续＝wob held 字节形 hits=1/1 承）＋dialog r284 四窗驻留候＋corpus identity-hold 驻留候＋零移十四连候**：**wob r167**（held 形续＝七窗主读／l2 单腿 dup 再现＝摆族复发 watch＝两窗隔摆形候（s849 收→s851 摆隔一窗形承）／dual-F 新伤＝runner 面变联判／l1 摆＝leg-swap watch）＋**dialog r284**（l1 2P/l2 2P 驻留＝retirement-held 廿八窗 watch 主读／单腿再摆／dual-F／leg-swap 分支承）＋**corpus identity-hold 驻留候**（l1/l2 234F 恒＋canon 双腿 5ba7bb2a 恒＋stable d4ac7fb4/8515 恒＋disagree=0 恒＋GONE=3 恒＝驻留主读；任何动＝face-change watch＝摆族扩散 watch＝对端码刀 cross-proof）＋bridge 残驻十六读候（vs b850）＋select r289＋password r289＋mpreload r312＋waapi r371 三十三窗＋fd r330＋band r283 八十八 carry＋FLIPS c92accb1 十七窗候＋leg1 C=0 恒＋solos 健康形＋**窗零移十四连候（禁 pull 纪律十四演）**＋probe C=1 承（check 单段形续承）＋兄弟让位形 watch 承（s840 全让形＋s848 长待 8m45s＋s849 零让形＝三形均常态）＋**续 session 先查窗态后 sync 教益承**＋premature 续核＋日界 watch。

## 下一步（s850 部署清单）

1. 目录复制与 drop 清单：/tmp/s850＝copytree /tmp/s849＋stale s849 窗 artifacts 清除（flow markers＋三链 pids/logs＋legs stamps/logs＋runner 五点+armdisk+bridge.runner+face1+face2＋warm.build×6＋probe×4＋solo 双组全套（含 arm wall 快照）＋norms/canons/stable.canon＋new/gone/flip/disagree/both/k1/k2/s1/s2/legNonly＋s849.bridge.*＋s849-bridge.*＋se.cur/ob.* 窗值＋ignition.stamp/armstart/window.s849.judge）＝**b850.keys=cp b849.keys＝1854/9f650ea7 冻结承**（md5 双验＋1854 行核）＝drop b846.keys＝KEEP 锚承（s815..s849 对×35）＝arm.note.s849 归档保留。
2. 轮转 rotate-s850.py（已预写）：s849→s850 全量行枚举＋排除行 verbatim 双锚（bridge-extract.sh:1 头注 s849 形＋analyze2.sh:58 wob 头 wob1 r166 轮转前现行标签＝锚匹配轮转前内容、phase5 后才换 r167）＝九坑 b849→b850 三处显式（**锚形用 post-blanket 形**：blanket 只换 `/tmp/s849/` 目录 token＝`/tmp/s850/b849.keys`，bNNN 键 token 存活由九坑显式换＝s843..s849 承）＋rearm 改名＋wc -l 全等审计（245）＋bash -n ×11＋chmod。
3. head-s850.py：bridge-extract.sh 头注整行重写（s849 窗账 condensed＋**wob r166 re-hold 六窗如实记（held 字节形 hits=1/1＝dup 消失判据＝两窗隔摆弧闭合第二全例）**＋129th 十五证窗 hold＝零移十三连＝教益六演（零 op pull）＝残驻十五读＝dialog r283 三窗驻留＝corpus 回形五连回（census 234F/234F＋canon 双腿 5ba7bb2a＋stable d4ac7fb4/8515＋disagree=0＋GONE=3＋l1u 七代不挪/l2u 挪回 s847 形＝s848 摆实为 l2 norm dup 行 canon 8514 多一行）＝**probe C=1 承如实记（单段 check 形）**＝judge 零让位快形＝批墙钟 5m22s 快形回＝FLIPS c92accb1 十六窗恒＋band r282 八十七＋solos 健康形十五窗＋s850 预注册 incl. 十六证窗 watch＋bridge vs b850 watch（残驻十六读/全清/深化三分支）＋**wob r167 恒候（identity streak 六窗→七窗续）**＋dialog r284 四窗驻留候＋corpus identity-hold 驻留候（任何动＝face-change＝摆族扩散 watch）＋select r289＋password r289＋mpreload r312＋waapi r371 三十三窗＋fd r330＋band r283 八十八＋FLIPS 十七窗候＋零移十四连＝禁 pull 纪律十四演＋教益承；gate：129th≥2/130th≤2/b850≥4/a15b8b34+9f650ea7+收账后 HEAD 命名/fire-last 命名＝幂等重写形承）。
4. phase5_s850.py（配方第一百零六轮）：标签 bump（dialog r284 廿八窗 retirement-held watch 形/select r289/password r289/mpreload r312/waapi r371 三十三窗/fd r330/onblur r282/band r283 八十八）＋realization tokens（「r283 retirement-held realized at s849 = l1 2P/l2 2P 三窗驻留」「8F IDENT held realized at s849」「0F held realized at s849」「r310→r311」「thirty-third」「r281 ob anchor-form hold realized at s849」「eighty-six realized at s849」）＋wob r167 前缀（**r166 re-hold held realized at s849 = held 字节形 hits=1/1 = s848 单腿 dup 摆一窗收口 = wob identity streak 六窗 = 两窗隔摆弧闭合第二全例**）＋COMMON swap（OS＝s848 COMMON 长形 '(interval at-window b8fbb40ed..b8fbb40ed zero-move window = judge 09:38:42 clean-soak 3x45s clean-soaked long-wait form = '＋OES 'batch wall 5m37s zero ABORT form)'；NEW COMMON＝s849 实况：judge 09:58:25 零让位快形＋零移十三连窗 b6273fd7f＋129th 十五证窗 hold＋probe C=1 承十五窗（单段 check 形）＋残驻十五读＋wob r166 re-hold 六窗单窗收口＋dialog r283 三窗驻留＋corpus 回形五连回（census l1 234F 持/l2 234F 回＋canon 双腿 5ba7bb2a＋stable d4ac7fb4/8515＋disagree=0＋GONE=3＋l1u 七代不挪/l2u 挪回）＋批墙钟 5m22s）＝ENTRY r166 insert（TS＝现行尾戳「arm 09:29:57/b8fbb40edae8f1ac212a79c79accbf675c617918 to window 09:38:42/b8fbb40ed 0 commits no-move」＋')'*32＝INS 尾接新尾戳「arm 09:56:55/b6273fd7f…(full) to window 09:58:25/b6273fd7f 0 commits no-move」＋')'*32＝(o_ins,c_ins−32)=(5,3) 契约＝delta −1680→−1710）＋**states append /8515**（stable 8515 本轮回值）；'0 commits no-move' 53→54；evo/win 164→165 tail r166/s849；states tail 8515；TS COMMON 位置锚承（tp=s847 戳先于 TS=s848 戳）；line-58 锚形部署时现核（old_delta==−1680＋wob1 r166==2/r167==0＋'0 commits no-move'==53＋evo 锚 /r164/r165＋win 锚 /s847/s848＋states 锚 /8514/8515 join states）＋Part A 锚形部署时现核（lines[15] dialog r283→r284＋realization r282 二窗→r283 三窗；lines[18] select r288→r289；lines[26] password 同形；lines[32] mpreload r310→r311→r312；lines[35] waapi r369→r370→r371 三十二→三十三；lines[39] fd r328→r329→r330；lines[42] ob r280→r281→r282 realized 形；lines[56] band r281→r282→r283 eighty-six→eighty-seven；wob 前缀 a/b/c 三段 r165→r166 realized 形；final asserts r167==2/r166==0/'0 commits no-move'==54/evo 165 tail r166/win 165 tail s849/states 165 tail 8515/probe 标签八枚）。
5. fire-last 处方五十六演：master 收账 commit/push 完成→fetch 预检（behind=0 零 pull 形承；behind>0＝deferral 形承＝pull 全在点火前）→warm build（129th 十六证窗预期＝SAME-BYTES 三读并记＝C 读 stderr）→**probe＝cargo check 单段严格形（禁 build 前置＝s847 教益承＝C=1 承）**→arm solo ×2（repo 根起 LC_ALL=C FILTER timeout 300）→armdisk 读 cmp s849＝十六证窗形回填→armstart 两行；**续 session 开工先查窗态后 sync**（窗在跑零位移 pull 空转亦避＝教益 s844..s849 六演承）。
6. 三链点火：绝对路径字面量直形承＋ps 字段法分离核（launcher-transient recheck 判据承）。
7. 本提交不含 s850 臂记录（收账-点火解耦承）：点火事实盘面为准＝s850 收账轮开读 pids.s850.*/armstart 核。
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
