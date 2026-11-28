# html-semantics M2 兼容性守成巡查（M2 切片 soak/patrol）

> **当前轮次：s824 收账完毕（2026-11-28 22:10 收账；all.done 22:03:50）｜runner 120th 四窗 hold 五点恒 d62a446a/131,943,880＝对端 clippy 修复刀 20159aea2 落窗零字节面＝C 形恒等形判据命中（121st 候零）＝bridge 新面驻留三窗 keys 1844==b824 零差 NEW=0 GONE=0（伤亡键 execcommand 七窗 heal 未返 rcb=101）＝wob r141 双 P hold 九窗 PRIMARY＝dialog r258 dual 2P hold＝归休承恒二窗＝stable 8515/d36164e4＝s821 恒等持续二窗（disagree=0 census 8274P）＝cmp dual-EXACT hold 5ba7bb2a 廿七窗形＝ob r256 锚恒＝band 六十二连＝FLIPS 28 十四窗恒＝solos 廿九演＝批墙钟 5m23s（judge 21:58:27 load 9.5 延拓 soak 5m35s）＝窗零移九演＝六主读全命中零盲点＝下一步 s825 部署发射（b825＝1844/795a50a3 同值滚转四窗）**

## 本轮状态（s824 收账＝120th 四窗 hold＝clippy 刀零字节面）
- **窗形＝零移窗九演＋批墙钟 5m23s＋premature 卅三窗核过**：judge **21:58:27**（clean-soak 3×45s **延拓 5m35s＝host load 9.5 高位 waiter 负载门延拓＝s822 先例形**＝终过 HEAD=85e76cbb5）→legs.head **85e76cbb5** settled（**窗内 0 commits＝arm 21:50:57/85e76cbb51a5760dab64e14de116bf1e3dbad5e1 → window 21:58:27/85e76cbb5＝fire-last 三十演＝窗零移九演**＝窗 HEAD＝head 预注一致＝零顺延）＝leg1/leg2 rc=2/2 C=0/0 链静双零→bridge 23.95s FAILED→legs.done 22:03:09→analyze 22:03:17→solos/all.done 22:03:50＝**批墙钟 5m23s**（总墙钟 10m58s＝soak 延拓段）＝done 序 fresh＝premature 非复发卅三窗＝日界未跨。
- **arm 记录（fire-last 三十演）**：fetch 预检 **behind=1（对端 20159aea2 码刀）→pull --rebase（commit 前完成）→armstart 21:50:57/85e76cbb51a5760dab64e14de116bf1e3dbad5e1＝预注一致零顺延**→warm rc=0 C=log=0/err=6→probe rc=0 C=1 **十演**→arm solo rc=2/2 wall 18/18s C=0/0→armdisk+face1 **d62a446a/131,943,880＝120th 锚恒等**＝pids waiter 3233809/rearm 3233810/post 3233811＋run-legs 3246194（点火与 ps 分离调用＝三点 ppid=1 净形＝坑九零暂态）。
- **runner＝120th 四窗 hold＝C 形恒等形判据命中**：**pre=mid=post=bridge.runner=armdisk 五点恒全等 d62a446a0efc5ea180b7d7ee05f77931/131,943,880**＝**对端 clippy 修复刀 20159aea2 落窗（zero-engine animation.rs let-chain 折叠＋cfg(test) 断言改写）而产物零字节面＝语义等价＋测试面不进 release＝C 形恒等形双判据命中**（**≠臂未触发＝121st 候零**＝四窗 hold 主读命中）＝世代交替第二弧四窗承。
- **bridge＝新面驻留三窗**：「FAILED. **1844 passed**; 1 failed」23.95s＝rc=101＝keys **1844 (b824=1844) NEW=0 GONE=0**＝**1844==b824 零差＝md5 双验 795a50a34648d6679fe9b378ec927c58＝新面驻留三窗主读命中**＋**伤亡键 test_execcommand_format_apply_r3254_m3 仍在 fail=1＝伤亡形驻留七窗 heal 未返**（heal return keys 1845 分支未兑现）。
- **dialog＝r258 dual 2P hold＝归休承恒二窗**：l1 2P/l2 2P＝r257 swing-back 后 hold＝**归休承恒二窗主读命中**＝swing 弧终（r256 1F→r257 2P→r258 2P hold）＝swing 复发分支未触发。
- **stable/can＝8515/d36164e4＝s821 恒等持续二窗**：stable=8515 keys md5 **d36164e459aad1badf7336d809cb259e**＝**s824==s823==s821 三方同 md5**＝census **234 Fail/8274 Pass/6 Timeout/1 Unsupported**（后缀直读）＝disagree=0＝norms **8517/8517 l1==l2==767d441d**＝img sizes-auto 站立形承（NEW=1 GONE=3 vs s634）。
- **wob＝r141 双 P hold 延续 PRIMARY 命中**：**l1 Pass＋l2 Pass（后缀直读）＝r140 hold 延续＝驻留延续九窗＝r118 多窗先例承**（dual-F/单腿摆落空＝非盲点）。
- **cmp＝dual-EXACT hold（廿七窗形）**：**l582-1==l582-2==5ba7bb2a80b5d109c69ae5a1980b2406**＝双腿新值分支未触发＝持恒承。
- **ob＝2F/2F 锚恒＋band 六十二连**：l1/l2 各 2F/8P＝**f1k==f2k==ob.s559 a9e79b583edd6e2ae3ee9f836c7a14b3 三方恒承**；**band r257 8F/8F held＝六十二连**（band8 直读双腿全 Fail 形）。
- **哨位＝其余七项全持**：select r263 279 keys 8F/8F Fset IDENT se.577＋password r263 225 keys 0F＋mpreload r286 15P×2＋waapi r345 checkmark F/picker P×2（**checkmark heal 候八窗未发＝续 watch**）＋fd r304 121P×2＋dual-emit dup(2)×2＋rc1=2 rc2=2 rcb=101（so1/so2/sob 全 0）。
- **FLIPS＝28 c92accb1 十四窗 byte-IDENT 恒**＋**solos C=0/0 rc=2/2 廿九演**。
- **主预判落定率＝六主读全命中零盲点**：runner 120th 四窗（≠臂预注册但 clippy 刀零字节面＝hold 命中）＋bridge 新面三窗驻留＋wob r141 PRIMARY＋dialog r258 dual 2P hold＋stable 8515 恒等＋cmp dual-EXACT hold＝全命中＝日界未跨。
- **杂记**：s824 四脚本**一次全绿**（deploy rm=90 files=58 keep=26／rotate wc 245 全等／phase5 delta −930 lens58=222582 evo=win=states=139 tail=8515／head oc=(30,30) len=7124 head=85e76cbb5）＝**OS 长形消歧验证**：『load-gated extended soak』限定词使 COMMON 与 INS r139 短形分离＝OS count 1 预核通过＝s825 将用含『fire-last prescription twenty-ninth performance』COMMON 专属长形〔INS r140 interval 为短形〕＝canon/norm 后缀/前缀形直读法承。

## 基线决策（s825）
- **s824 收账（2026-11-28 22:10）**：runner 120th 四窗 hold 五点恒 d62a446a/131,943,880＝对端 clippy 修复刀 20159aea2 落窗零字节面＝C 形恒等形判据命中＋bridge 新面驻留三窗 1844==b824 零差（伤亡驻留七窗 heal 未返）＋wob r141 九窗驻留＋dialog r258 dual 2P hold（归休承恒二窗＝swing 弧终）＋stable 8515/d36164e4＝s821 恒等持续二窗＋cmp dual-EXACT hold 5ba7bb2a＋ob/band/哨位全持＋批墙钟 5m23s＝明细见本轮状态。
- **基线轮转（s825 部署时执行）**：**b825＝cp s824.bridge.keys＝1844/795a50a34648d6679fe9b378ec927c58 桥键新面同值滚转四窗**〔s825 窗 keys 1844==b825 零差 rcb=0＝**新面驻留四窗主读**／fail=1 同伤亡键＝**伤亡驻留八窗续（键在册）**／**heal return watch＝keys 1845 fail=0 rc=0 NEW=1＝刀侧回归修复候（归 peer 流）**／GONE watch；cp 先行后 rm＝md5 双验 795a50a34648d6679fe9b378ec927c58/1844 行〕＋b824 kept one-round control〔1844/795a50a3 对照＝s826 drop 预注〕＋**b823 drop**（s634 keys/canon＋s817..s824 stable keys×8＋flips ×8 保留＝滚动窗承＝KEEP 28 锚）。
- **runner 世代锚＝d62a446a0efc5ea180b7d7ee05f77931/131,943,880（120th 四窗 hold 承＝clippy 刀零字节面 C 形恒等形先例）**＝s825 窗五点恒此值＝**五窗 hold 主读**；≠＝对端新码刀分支＝真链新世代 next-ordinal 候＝读数后回填派生；**C 形恒等形判据承**（clippy/docs 类刀零字节面先例＝armdisk 恒等即可判 hold，不对端码刀面变才开真世代）。
- **主预判（s825）＝120th 五窗 hold＋dialog 归休承恒三窗**：**runner 120th 五点恒五窗 watch**（armdisk==d62a446a＝五窗 hold＝主读／≠＝对端新码刀＝真新世代候）＋**bridge 新面驻留四窗 watch**（1844==b825 零差 rcb=0＝主读／fail=1 同键＝伤亡八窗续／heal return 1845／GONE watch）＋**wob r142 hold 延续 watch PRIMARY**（r141 双 P hold→l1P+l2P hold 十窗驻留主读／dual-F＝FLIPS 29＋census watch／单腿摆 watch）＋**dialog r259 watch**（**dual 2P hold＝归休承恒三窗主读**／l1 1F swing 复发 watch＝transient 弧回放／l1+l2 双 Fail agreed＝stable 8513 census 235F／leg-swap l2-only Fail）＋**stable 8515/d36164e4 三窗 watch**（s821 恒等持续主读／新动 watch）＋**cmp watch**（dual-EXACT 5ba7bb2a hold 主读＝廿八窗形／双腿新值 watch）＋**ob r257 watch**（2F/2F 锚 IDENT 持＝主读／计数变 watch）＋band r258 六十三连＋select r264 8F IDENT＋password r264 0F＋mpreload r287 15P＋waapi r346 checkmark heal 候九窗＋fd r305 121P＋dual-emit dup(2)×2＋FLIPS 28 十五窗 carry watch＋**solos C=0/0 卅演**＋**fire-last 卅一演核**＋premature 卅四窗核＋日界 watch＋**img sizes-auto 回摆 watch 续**。

## 下一步（s825 部署清单）
1. 目录复制与 drop 清单：/tmp/s825＝cp -a /tmp/s824＋stale markers 清除执行项（rm legs.done/analyze.done/solos.done/all.done＋legs.head/judge/armstart.s824/pids.s824.*/三链日志＋runner 四点+armdisk+bridge.runner＋armdisk.face1.bin＋solo markers+logs+walls+快照＋probe 产物＋warm.build×6（含 C）＋norms+canons+stable.canon＋new/gone/disagree/leg1only/leg2only/both/k1/k2/s1/s2＋s824.bridge.*＋se.cur*/ob.* 窗值＝premature cluster 防复发承）＝**b825.keys=cp s824.bridge.keys**（cp 先行后 rm＝md5 双验 795a50a34648d6679fe9b378ec927c58/1844 行＝同值滚转）＝drop b823.keys（KEEP 28 锚：s634 keys/canon＋s817..s824 stable keys×8＋flips ×8＋b824.keys 对照＋b825.keys＋wob1/band8/fd121＋五哨锚 s477×4+ob.s559）。
2. 轮转 rotate-s825.py：s824→s825 全量行枚举＋排除行 verbatim 双锚（analyze2.sh:58 wob 头 wob1 r141＋bridge-extract.sh:1 头注 s824 形）＝九坑 b824→b825 三处显式替换（comm 基线指针×2/label echo/wc target）＋body stray 零残留核＋rearm-s824→rearm-s825 改名＋wc -l 全等审计（245 总行）＋bash -n ×11＋chmod。
3. head-s825.py：bridge-extract.sh 头注整行重写（s824 窗账 condensed＋**runner 120th 四窗 hold 五点恒 d62a446a/131,943,880＝对端 clippy 修复刀 20159aea2 落窗零字节面＝C 形恒等形判据命中**＝bridge 新面驻留三窗 keys 1844==b824 NEW=0 GONE=0 伤亡驻留七窗 fail=1 同键 rc=101＝wob r141 九窗驻留＝**dialog r258 dual 2P hold＝归休承恒二窗**＝stable 8515/d36164e4＝s821 恒等持续二窗 disagree=0＝cmp dual-EXACT hold 5ba7bb2a 廿七窗形＝ob 锚恒＝band 六十二＝FLIPS 十四窗恒＝solos 廿九演＝judge load 9.5 延拓 soak 5m35s 注记＝窗零移九演＝s825 预注册 incl. wob r142 hold 延续 watch PRIMARY＝dialog r259 归休承恒三窗四分支（dual 2P hold 主读／l1 1F swing 复发 watch＝transient 弧回放／dual-F agreed 8513/235F／leg-swap）＝bridge 新面驻留四窗 watch（1844==b825／fail=1 同键伤亡八窗续／heal 1845）＝runner 五窗 watch〔≠＝对端新码刀＝真新世代候＝C 形恒等形判据承〕＝stable 8515 三窗 watch＝cmp dual-EXACT hold watch＝b825 同值滚转注记；gate：**120th≥1＝d62a446a 命名＝121st==0**＝b825≥4＝795a50a3＋**收账 commit 后实际 HEAD 命名**〔以 commit 后 git rev-parse 短值为准＝清单不预写 hash〕＝fire-last 命名；幂等重写形承〔old 断言容 s824/s825 双形〕）。
4. phase5_s825.py（配方第八十一轮）：标签 r259/r264/r264/r287/r346/r305/r257(ob)＋band r258＋realization tokens：dialog 「; r257 re-surge back dual-2P realized at s823 = dialog-overlay none key dual 2P restored =」→「; r258 dual 2P hold = retirement-held second form realized at s824 = swing arc closed =」〔watch 头句同步改归休承恒三窗形〕／mpreload 「; r285 15Px2 hold-continued realized at s823」→「; r286 15Px2 hold-continued realized at s824」／waapi 「seventh window carried」→「eighth window carried」〔r345→r346〕／onblur 「; r255 anchor hold realized at s823」→「; r256 anchor hold realized at s824」〔r256→r257〕／band 「sixty-one-carry realized at s823」→「sixty-two-carry realized at s824」〔r257→r258〕＋ob 子句（r256 2F/2F 锚 a9e79b58 恒承）＋wob r142 前缀（**r141 双 P hold realized＝驻留延续九窗承**）＝COMMON 首尾锚对提取（**首锚 OS＝「(interval at-window 1dacbc063..1dacbc063 zero-move window = judge 21:28:29 clean-soak 3x45s = zero commits fire-last prescription twenty-ninth performance = 」COMMON 专属长形〔INS r140 interval 为短形『3x45s = batch wall』＝count 2 陷阱承＝部署时先读行 58 现值核 count==1〕＋TAIL_POS「arm 19:07:45/e659713c33c3f7f140c1fca9a72eaecc1b32a836 to window 19:11:39/e659713c3 0 commits no-move」前位约束〔ENTRY r135 尾〕＋尾锚「batch wall 5m46s zero ABORT)」恰 1 次〔INS r140 为逗号形『ABORT,』不冲突〕＋sanity 特征词〔s823 COMMON＝`120th hold THIRD window`＋`casualty-form residency sixth window` 校验承〕）＝NEW_COMMON（s824 实况＝judge 21:58:27 clean-soak 3×45s **load 9.5 延拓 soak 5m35s 注记**＝窗零移九演 fire-last 三十演零顺延形＝**runner 120th 四窗 hold 五点恒 d62a446a/131,943,880＝clippy 刀 20159aea2 落窗零字节面 C 形恒等形命中**＝bridge 新面驻留三窗 1844==b824 零差 伤亡驻留七窗 fail=1 同键 rc=101＝stable 8515/d36164e4 s821 恒等持续二窗 dialog r258 dual 2P hold disagree=0 census 234F/8274P/6T/1U＝FLIPS 28 十四窗恒＝cmp dual-EXACT hold 5ba7bb2a 廿七窗形＝wob r141 hold 九窗＝dialog r258 dual 2P hold＝solos 廿九演＝批墙钟 5m23s）＝paren 平衡即断＝ENTRY r141 insert（**TAIL_STAMP＝ENTRY r140 尾戳「arm 21:25:15/1dacbc063f5a0ad7865fcd2492708b007f52ab7c to window 21:28:29/1dacbc063 0 commits no-move」＋')'*32**＝r141＝wob 九窗驻留＋bridge 新面驻留三窗＋stable 8515 恒等二窗 dialog hold＋120th 四窗 hold group＝(o_ins,c_ins−32)=(5,3)＝新尾戳「arm 21:50:57/85e76cbb51a5760dab64e14de116bf1e3dbad5e1 to window 21:58:27/85e76cbb5 0 commits no-move」＋')'*32）＝delta −930→−960＝chains r2..r141/s685..s824/counts 139 值尾 8515＝states 位置法核证。
5. fire-last 处方卅一演：master 收账 commit/push 完成→fetch 预检（对端刀候＝有则 pull --rebase 后 arm 顺延＝armstart 记新 HEAD；**先 pull 后 arm 承**＝窗零移候选）→warm build make zero-wpt-runner-release（120th 五窗预期 C 计数非判据＋产物字节恒等 d62a446a＝C 形恒等形判据续承／对端新码刀＝真链新世代 next-ordinal 候）→probe（C=1 十演常形承／C 方差记账）→arm solo ×2（LC_ALL=C FILTER=select-home-end-pagedown-pageup.optional make testharness-html-semantics＝**repo 根起**＝rc/wall/C 快照）→armdisk 读＝120th 五窗形预期：d62a446a/131,943,880 恒＝五窗 hold；≠＝对端新码刀＝真新世代候读数后回填。
6. 三链点火：**直接形绝对路径字面量承（坑九加固形＝禁 cd 前缀复合形）**＝nohup /tmp/s825/wait-and-run.sh & 形＋armstart 两行纪律＋ps 字段法权威核（点火与 ps 分离调用＝ppid=1＋args 字面量；点火同调用内 ps 读数若遇 launcher 暂态＝壳退后复测为凭）＝窗零 .git 移候选。
7. 本提交不含 s825 臂记录（收账-点火解耦承）：点火事实（pids/armstart/时间）盘面为准＝s825 收账轮开读 pids.s825.*＋armstart.s825 核；fetch 预检在 commit 前执行。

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
