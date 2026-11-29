# html-semantics M2 兼容性守成巡查（M2 切片 soak/patrol）

> **当前轮次：s848 收账完毕（2026-11-29 09:52 收账；all.done 09:44:19）｜runner **129th 十四证窗 hold 主读命中**＝五点恒 a15b8b34/132,128,248 SAME-BYTES＝对端零码刀十四窗承＝**probe C=1 回形命中**（单段 check 形＝s847 自伤偏差闭环）＝bridge 面零变残驻十四读＝**dialog r282 retirement-held 二窗驻留主读命中**＝**wob r165 四分支命中「单腿摆回 wob」＝双 P 五窗弧断＝corpus 预注册「再摆＝两窗隔摆形」分支命中**（l1 234F 持/l2 235F＝摆键即 wob 键＝零码刀 flake 单腿游走 r159 形第三实例＝l1u 六代不挪）＝FLIPS c92accb1 十五窗恒＋窗零移十二连主读命中（禁 pull 纪律十二演成功＋续 session 教益五演）＋band r281 八十六 carry＋长待窗态 8m45s（兄弟让位形候）＋批墙钟 5m37s｜明细见本轮状态**

## 本轮状态（s848 收账＝129th 十四证窗 hold＝窗零移十二连＝dialog r282 二窗驻留＝wob r165 单腿摆回＝corpus 两窗隔摆形命中＝残驻十四读＝probe C=1 回形）

- **窗形**：点火 09:29:57→judge 09:38:42（**8m45s 长待窗态**＝clean-soak 3×45s procs=0 load<3 让位形＝兄弟让位形候：sib 流 kb333-H 臂并发旁证 pull 带入 commit 3dbdfbf43 时间线＝s840 全让形先例族＝两形均常态承）→批 leg1 125s/leg2 128s/bridge 24.38s/solos 16s+17s→all.done 09:44:19＝**批墙钟 5m37s**（5m23s 快腿形破＝leg2 128s vs 126s＋post 链 84s vs 72s 良性墙钟差如实记）零 ABORT＝窗总长 14m22s；日界零跨。
- **窗零移十二连主读命中**：armstart b8fbb40ed/09:29:57==judge HEAD==legs.head＝b8fbb40ed＝**窗口在跑禁 pull 纪律十二演成功**（s837 首演→…→s847 十一演→s848 十二演）；**续 session 教益五演**：开工 09:30:21 先查窗态（窗在跑零 pull）→all.done 09:44:19 后才 sync＝带入 sib 流 commit 3dbdfbf43（rendering-compat 账本 1 行 docs-only 零碰头）。
- **runner 五点恒 a15b8b34/132,128,248＝129th 十四证窗 hold 主读命中**：pre=mid=post=bridge.runner=armdisk 全 SAME-BYTES（armdisk cmp s847=0＋warm md5 pre=post 直证）＝对端零码刀十四窗承；warm build rc=0/errC=6 六 crate 链 rerun 噪声承/wall 40s＝**probe rc=0 C=1＝回形命中**（单段 check 严格形＝禁 build 前置＝s847 教益执行＝zero-product-version 随 HEAD 移重编＝s834..s846 C=1 十三窗＋s848 回形）＝arm.note.s848 在册。
- **leg1 Compiling=0 Fresh=0／leg2 C=0**＝**C=0 恒承十二连**。
- **dialog r282＝retirement-held 二窗驻留主读命中**：l1 2P/l2 2P＝收口驻留形持＝dialog 稳态二窗。
- **wob r165＝四分支命中「单腿摆回 wob」分支（非主读双 P 六窗续）**：wob 键 l1 **Pass**/l2 **Fail**＝**双 P 五窗弧断（r160..r164）**＝摆位回迁 wob＝**两窗隔摆形 candidate hit**；摆键＝the-input-element/checkable-active-onblur-with-click.html :: Checkboxes should clear :active…following label with a pointing device＝wob1.keys 单键即摆键＝disagree 键＝GONE 第四键。
- **corpus 两窗隔摆形命中＝identity-hold 二窗候落空（预注册再摆分支兑现）**：norms 8517/8517 恒＝census l1 **234F 持**/l2 **234F→235F（+1 摆）**＝canon l582-1 **5ba7bb2a 持（七窗）**/l582-2 **5ba7bb2a→4850ba00**＝stable **d4ac7fb4/8515→bfa8af61/8514**＝disagree 0→**1**＝GONE 3→**4（+1＝wob 摆键出 stable；余 3 sizes-auto 常态）**＝NEW=1 IDENT 恒＝legNonly=0 恒＝**l1u cmp s847=0（l1 六代不挪）/l2u cmp s847=1（l2 单窗挪＝第 3990 行）**＝runner SAME-BYTES 零码刀＋l1 不挪＝零码刀 flake 单腿 l2 单窗游走（r159 形第三实例：s845 dialog 摆→s846 收口→s847 驻留→s848 wob 键摆）＝s845 先例一窗收口候→s849 主读。
- **bridge rc=101 1851P/4F＝残 4F 驻留主读十四窗＝面零变**：keys 1851 vs b848 1854＝GONE=4 fail=4 NEW=1（wire_container_and_condition_roundtrip）＝四族键与 NEW 逐键全同 s835..s848＝bridge 24.38s＝对端修复仍未落＝车道挂账承。
- **FLIPS＝28 键 c92accb1 carry 恒（==s848==s847==s846==s845==s844==s843==s842==s841==s840==s839==s838==s837==s836==s835==s833）**＝真值链十五窗恒＝known face-drift 零扩散。
- **band r281＝hits=8×2＝eighty-six carry 命中**（band8 八键 F 在场×双腿；1/1＝wob 行自身计数非 band 缺席）。
- **哨位 hold 全谱（摆键在 ob 锚外＝锚形持）**：select r287 279/8F IDENT se.577＋password r287 225/0F＋mpreload r310 15P×2＋waapi r369 checkmark F 双腿 **heal 三十一窗未发**＋fd r328 121P×2＋**onblur r280 l1 2F／l2 2F 锚形持**＋Fset a9e79b58 双腿 IDENT（摆键＝同文件兄弟 subtest＝ob 锚外＝家族耦合观察非锚破）＋dual-emit 4 行 dup(2) 恒＋stacks 0/0/0＋rc1=2 rc2=2 rcb=101 常态形。
- **solos 健康形 carry 十四窗**：arm 双 log md5 88988f6c 逐字节同 s847 ×2＋arm wall 16s/16s＋batch solo1 db13001b 逐字节同 s847 solo1/solo2 f62de68a 仅 Finished 计时行差（0.18→0.16s 良性构建噪声＝4F 结果行逐行同）＝崩溃形零复发。
- **读数纪律事件（无面影响）**：收账首轮误对 .md5 文件跑 md5sum＝meta-md5 伪链（s796 判例坑）＝当即按纪律改 cat 直读＋盘面直证＝五点 SAME-BYTES 结论不受影响＝坑面如实记。

## 基线决策（s849）

- **s848 收账（2026-11-29 09:52）**：runner 129th 十四证窗 hold 主读命中（五点恒 SAME-BYTES＋armdisk cmp s847=0）＋窗零移十二连（禁 pull 纪律十二演成功＋续 session 教益五演）＋bridge 面零变残驻十四读＋dialog r282 二窗驻留＋**wob r165 单腿摆回（双 P 五窗弧断＝预注册两窗隔摆形分支兑现＝摆键即 wob 键）**＋corpus l2 单窗摆（235F/4850ba00/bfa8af61 8514/disagree=1/GONE=4＝l1u 六代不挪）＋FLIPS c92accb1 十五窗恒＋probe C=1 回形＝明细见本轮状态。
- **基线轮转（s849 部署时执行）**：**b849＝cp b848.keys＝1854 keys/9f650ea7 冻结承**（残 4F 暴露面十五窗持＝全清修复 watch 锚）＝**drop b845**（KEEP 锚承：s634×2＋s477×4＋ob.s559＋s815..s848 stable/flip 对×34＋b846/b847/b848/b849＋se.577＋wob1/band8/fd121）。
- **runner 世代锚＝a15b8b34/132,128,248（129th 承）＝s849 窗＝129th 十五证窗 watch**：armdisk==a15b8b34＝十五证窗 hold 主读；≠＝**130th founding＝对端续刀归因候**（归因序承：残 4F 修复刀＞css 续刀＞build-state replay＝warm crate 名单＋bridge/corpus 面变联判＝C 计数读 stderr 承）。
- **主预判（s849）＝wob r166 单窗收口候（r159→r160 先例承＝s845 dialog 摆一窗收口先例）＋dialog r283 三窗驻留候＋corpus 回形候＋零移十三连候**：**wob r166 四分支**（l1 Pass+l2 Pass＝**单窗收口主读**＝r159→r160 先例＋s845 形＝两窗隔摆形一窗闭合确认／l2 再 Fail＝双窗摆 watch（r162 形）／dual-F agreed＝对端刀伤 definite＝runner 面变联判／l1 Fail＝leg-swap watch）＋**dialog r283**（l1 2P/l2 2P 驻留＝retirement-held 廿七窗 watch 主读／单腿再摆／dual-F／leg-swap 分支承）＋**corpus 回形候**（l2 235F→234F 回＝canon l582-2 4850ba00→5ba7bb2a 回＝stable bfa8af61/8514→d4ac7fb4/8515 回＝disagree 1→0 回＝GONE 4→3 回＝l2u 挪回；再摆他键＝摆族扩散 watch／l1 动＝l1 首挪 face-change）＋bridge 残驻十五读候（vs b849）＋select r288＋password r288＋mpreload r311＋waapi r370 三十二窗＋fd r329＋band r282 八十七 carry＋FLIPS c92accb1 十六窗候＋leg1 C=0 恒＋solos 健康形＋**窗零移十三连候（禁 pull 纪律十三演）**＋probe C=1 承（check 单段形续承）＋兄弟让位形 watch 承（s840 全让形＋s848 长待 8m45s＋s841..s847 零让形＝三形均常态）＋**续 session 先查窗态后 sync 教益承**＋premature 续核＋日界 watch。

## 下一步（s849 部署清单）

1. 目录复制与 drop 清单：/tmp/s849＝copytree /tmp/s848＋stale s848 窗 artifacts 清除（flow markers＋三链 pids/logs＋legs stamps/logs＋runner 五点+armdisk+bridge.runner+face1+face2＋warm.build×6＋probe×4＋solo 双组全套（含 arm wall 快照）＋norms/canons/stable.canon＋new/gone/flip/disagree/both/k1/k2/s1/s2/legNonly＋s848.bridge.*＋s848-bridge.*＋se.cur/ob.* 窗值＋ignition.stamp/armstart.s848/window.s848.judge）＝**b849.keys=cp b848.keys＝1854/9f650ea7 冻结承**（md5 双验＋1854 行核）＝drop b845.keys＝KEEP 锚承（s815..s848 对×34）＝arm.note.s848 归档保留。
2. 轮转 rotate-s849.py：s848→s849 全量行枚举＋排除行 verbatim 双锚（bridge-extract.sh:1 头注 s848 形＋analyze2.sh:58 wob 头 wob1 r165 轮转前现行标签＝锚匹配轮转前内容、phase5 后才换 r166）＝九坑 b848→b849 三处显式（**锚形用 post-blanket 形**：blanket 只换 `/tmp/s848/` 目录 token＝`/tmp/s849/b848.keys`，bNNN 键 token 存活由九坑显式换＝s843..s848 首演承）＋rearm 改名＋wc -l 全等审计（245）＋bash -n ×11＋chmod。
3. head-s849.py：bridge-extract.sh 头注整行重写（s848 窗账 condensed＋**wob r165 单腿摆回如实记（双 P 五窗弧断＝摆键即 wob 键＝disagree 键＝GONE 第四键）**＋129th 十四证窗 hold＝零移十二连＝教益五演＝残驻十四读＝dialog r282 二窗驻留＝corpus l2 单窗摆（census l1 234F 持/l2 235F/canon l582-2 4850ba00/stable bfa8af61 8514/disagree=1/GONE=4/l1u 六代不挪）＝**probe C=1 回形如实记（单段 check 形＝s847 自伤偏差闭环＝arm.note.s848）**＝judge 长待窗态 8m45s（兄弟让位形候）＝批墙钟 5m37s＝FLIPS c92accb1 十五窗恒＋band r281 八十六＋solos 健康形十四窗＋s849 预注册 incl. 十五证窗 watch＋bridge vs b849 watch（残驻十五读/全清/深化三分支）＋**wob r166 四分支（单窗收口主读候＝r159→r160 先例＝s845 形）**＋dialog r283 三窗驻留候＋corpus 回形候（l2 234F 回/canon 回 5ba7bb2a/stable 回 d4ac7fb4 8515/disagree=0 回/GONE 回 3）＋select r288＋password r288＋mpreload r311＋waapi r370 三十二窗＋fd r329＋band r282 八十七＋FLIPS 十六窗候＋零移十三连＝禁 pull 纪律十三演＋教益承；gate：129th≥2/130th≤2/b849≥4/a15b8b34+9f650ea7+收账后 HEAD 命名/fire-last 命名＝幂等重写形承）。
4. phase5_s849.py（配方第一百零五轮）：标签 bump（dialog r283 廿七窗 retirement-held watch 形/select r288/password r288/mpreload r311/waapi r370 三十二窗/fd r329/onblur r281/band r282 八十七）＋realization tokens（「r282 retirement-held realized at s848 = l1 2P/l2 2P 二窗驻留」「8F IDENT held realized at s848」「0F held realized at s848」「r309→r310」「thirty-second」「r280 ob anchor-form hold realized at s848」「eighty-five realized at s848」）＋wob r166 前缀（**r165 单腿摆 realized at s848 = l1 Pass/l2 Fail = 双 P 五窗弧断（r160..r164）= 摆位回迁 wob = 两窗隔摆形 candidate hit**）＋COMMON swap（OS＝s847 COMMON 长形 '(interval at-window b8fbb40ed..b8fbb40ed zero-move window = judge 09:12:41 clean-soak 3x45s clean-soaked 90s fast form = '＋OES 'batch wall 5m23s zero ABORT fast-leg form)'；NEW COMMON＝s848 实况：judge 09:38:42 长待窗态 8m45s 让位形＋零移十二连窗 b8fbb40ed＋129th 十四证窗 hold＋probe C=1 回形十四窗（单段 check 形）＋残驻十四读＋wob r165 单腿摆双 P 五窗弧断＋dialog r282 二窗驻留＋corpus l2 单窗摆（census l1 234F 持/l2 235F＋canon l582-2 4850ba00＋stable bfa8af61/8514＋disagree=1＋GONE=4＋l1u 六代不挪）＋批墙钟 5m37s）＝ENTRY r165 insert（TS＝现行尾戳「arm 09:11:11/b8fbb40edae8f1ac212a79c79accbf675c617918 to window 09:12:41/b8fbb40ed 0 commits no-move」＋')'*32＝INS 尾接新尾戳「arm 09:29:57/b8fbb40ed…(full) to window 09:38:42/b8fbb40ed 0 commits no-move」＋')'*32＝(o_ins,c_ins−32)=(5,3) 契约＝delta −1650→−1680）＋**states append /8514**（stable 8514 本轮新值）；'0 commits no-move' 52→53；evo/win 163→164 tail r165/s848；states tail 8514；TS COMMON 位置锚承（tp=s846 戳先于 TS=s847 戳）；**line-58 锚形已核**（old_delta==−1650＋wob1 r165==2/r166==0＋'0 commits no-move'==52＋evo 锚 /r163/r164＋win 锚 /s846/s847＋states 锚 /8515/8515 join states）＋**Part A 锚形已核**（lines[15] dialog r282→r283＋realization r281 驻留形→r282 二窗驻留形；lines[18] select r287→r288 realized→r287→r288；lines[26] password 同形；lines[32] mpreload r309→r310→r311；lines[35] waapi r368→r369→r370 三十一→三十二；lines[39] fd r327→r328→r329；lines[42] ob r279→r280→r281 realized 形；lines[56] band r280→r281→r282 eighty-five→eighty-six；wob 前缀 a/b/c 三段 r164→r165 realized 形；final asserts r166==2/r165==0/'0 commits no-move'==53/evo 164 tail r165/win 164 tail s848/states 164 tail 8514/probe 标签八枚）。
5. fire-last 处方五十五演：master 收账 commit/push 完成→fetch 预检（behind=0 零 pull 形承；behind>0＝deferral 形承＝pull 全在点火前）→warm build（129th 十五证窗预期＝SAME-BYTES 三读并记＝C 读 stderr）→**probe＝cargo check 单段严格形（禁 build 前置＝s847 教益承＝C=1 承）**→arm solo ×2（repo 根起 LC_ALL=C FILTER timeout 300）→armdisk 读 cmp s848＝十五证窗形回填→armstart 两行；**续 session 开工先查窗态后 sync**（窗在跑零位移 pull 空转亦避＝教益 s844..s848 五演承）。
6. 三链点火：绝对路径字面量直形承＋ps 字段法分离核（launcher-transient recheck 判据承）。
7. 本提交不含 s849 臂记录（收账-点火解耦承）：点火事实盘面为准＝s849 收账轮开读 pids.s849.*/armstart.s849 核。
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
