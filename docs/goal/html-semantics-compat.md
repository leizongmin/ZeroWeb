# html-semantics M2 兼容性守成巡查（M2 切片 soak/patrol）

> **当前轮次：s840 收账完毕（2026-11-29 07:04 收账；all.done 06:55:56）｜runner **129th 六证窗 hold 主读命中**＝五点恒 a15b8b34/132,128,248 SAME-BYTES＝对端零码刀六窗承＋**窗零移四连主读命中**（armstart==judge==legs.head＝c9a9e4d78＝窗口在跑禁 pull 纪律四演成功）＋bridge 残 4F 驻留六窗（1851P/4F 计数键全同）＋corpus 全域恒等六连＋wob r157 双 P 六连＋band r273 七十八 carry＋solos 19083B 同形承（仅 Finished 计时行差）＋judge 兄弟让位 64m18s 全候形如实记＝批墙钟 5m16s 快腿形｜明细见本轮状态**

## 本轮状态（s840 收账＝129th 六证窗 hold＝窗零移四连＝残 4F 驻留六窗＝哨位全 hold）

- **窗形**：点火 05:46:22→judge 06:50:40 clean-soak 3×45s clean（**兄弟让位 64m18s 全候形如实记**：候窗期间兄弟流 batch50 probe＋bench 编译＋4 包 release build 高负载，judge 按设计形轮询让位至 load<3，pgrep 白名单不杀纪律承）→批 leg1 120s/leg2 124s（快腿形）/bridge/solos 16s+17s→all.done 06:55:56＝**批墙钟 5m16s** 零 ABORT；日界零跨。
- **窗零移四连主读命中**：armstart c9a9e4d78/05:46:22==judge HEAD==legs.head＝c9a9e4d78＝**窗口在跑禁 pull 纪律四演成功**（s837 首演→s838 二演→s839 三演→s840 四演＝零移四连链）。
- **runner 五点恒 a15b8b34/132,128,248＝129th 六证窗 hold 主读命中**：pre=mid=post=bridge.runner=armdisk 全 SAME-BYTES（s835 founding→五证承；armdisk cmp s839=0）＝对端零码刀六窗承；warm build err=6 六 crate 链 rerun 噪声承＝**probe C=1 良性七窗连**（s834..s840）。
- **leg1 Compiling=0 Fresh=0／leg2 C=0**＝**C=0 恒承四连**（零位移窗恒形）。
- **bridge rc=101 1851P/4F＝残 4F 驻留主读六窗**：keys 1851 vs b840 1854＝GONE=4 fail=4 NEW=1＝四族键（DOM/expando/iframe-scan/wc_m1）与 NEW（wire_container_and_condition_roundtrip）**逐键全同 s839..s835**＝对端修复仍未落＝车道挂账承＝本流记录不修。
- **corpus 全域恒等承六窗**：norms 8517/8517＝census 234 Fail/8276 Pass/6 Timeout/1 Unsupported 同法同值六连＝NEW=1（sizes-auto）GONE=3 键内容 IDENT（cmp s839 双 IDENT）＝canon 双腿 **5ba7bb2a** 恒＝stable.canon **d4ac7fb4** 恒＝disagree=0＝legNonly 0＝对端零码刀 corpus 交叉直证。
- **FLIPS＝28 键 c92accb1 carry 恒（==s840==s839==s838==s837==s836==s835==s833）**＝勘误后真值链七窗恒。
- **wob r157＝双 P held 六连主读命中**（k1/k2 双 0F＝r152→r157＝r125-to-r130 precedent family＝hold main-read branch hit）。
- **band r273＝hits=8×2＝seventy-eight-carry 命中**（band8 八键在场×双腿＝re-absent watch 落空）。
- **哨位全 hold**：dialog r274 2P/2P **归休承恒十八窗**＋select r279 279/8F IDENT se.577＋password r279 225/0F（presence 形 keys=225 F=0 双腿）＋mpreload r302 15P×2＋waapi r361 1F/1P **heal 二十三窗未发**＋fd r320 121P×2＋onblur r272 2F/8P＋Fset a9e79b58 IDENT×双腿＋dual-emit 4 行 n=2 恒＋stacks 0/0/0＋rc1=2 rc2=2 rcb=101 常态形。
- **solos 健康形 carry**：arm 4F/207/stacks=0 ×2（**arm 日志与 s839 逐字节同**）＋batch 4F/19083B ×2 同形（与 s839 唯一差异＝Finished 计时行 0.49s→0.16s 良性构建计时噪声＝**4F 结果行逐行同**）＝崩溃形零复发。

## 基线决策（s841）

- **s840 收账（2026-11-29 07:04）**：runner 129th 六证窗 hold 主读命中（五点恒 SAME-BYTES）＋窗零移四连（禁 pull 纪律四演成功）＋bridge 残 4F 驻留六窗＋corpus 全域恒等六连＋FLIPS c92accb1 七窗恒＋wob r157 双 P 六连＋judge 兄弟让位 64m18s 全候形如实记＝明细见本轮状态。
- **基线轮转（s841 部署时执行）**：**b841＝cp b840.keys＝1854 keys/9f650ea7 冻结承**（残 4F 暴露面七窗持＝全清修复 watch 锚）＝**drop b837**（KEEP 锚承：s634×2＋s477×4＋ob.s559＋s815..s840 stable/flip 对×26＋b838/b839/b840/b841＋se.577＋wob1/band8/fd121）。
- **runner 世代锚＝a15b8b34/132,128,248（129th 承）＝s841 窗＝129th 七证窗 watch**：armdisk==a15b8b34＝七证窗 hold 主读；≠＝**130th founding＝对端续刀归因候**（归因序承：残 4F 修复刀＞css 续刀＞build-state replay＝warm crate 名单＋bridge/corpus 面变联判＝C 计数读 stderr 承）。
- **主预判（s841）＝残驻窗七读＋恒等承＋零移五连候**：bridge vs b841（残驻主读／keys 1854 零差＝全清兑现 watch／GONE 深化 watch／NEW 候）＋corpus 恒等七连候＋wob r158 watch（双 P 七连候＝r125-to-r130 形／摆/dual-F watch）＋dialog r275 十九窗＋ob r273＋select r280＋password r280＋mpreload r303＋waapi r362 二十四窗＋fd r321＋band r274 七十九 carry＋FLIPS c92accb1 八窗候＋canon 5ba7bb2a＋stable d4ac7fb4＋leg1 C=0 恒＋solos 健康形＋**窗零移五连候（禁 pull 纪律五演）**＋**兄弟让位形 watch 承**（s840 候 64m18s＝设计形，judge deadline 9000s 余量足）＋premature 续核＋日界 watch。

## 下一步（s841 部署清单）

1. 目录复制与 drop 清单：/tmp/s841＝copytree /tmp/s840＋stale s840 窗 artifacts 清除（flow markers＋三链 pids/logs＋legs stamps/logs＋runner 五点+armdisk+bridge.runner+face1＋warm.build×6＋probe×4＋solo 双组全套（含 arm wall 快照）＋norms/canons/stable.canon＋new/gone/flip/disagree/both/k1/k2/s1/s2/legNonly＋s840.bridge.*＋s840-bridge.*＋se.cur/ob.* 窗值＋ignition.stamp/armstart.s840/window.s840.judge）＝**b841.keys=cp b840.keys＝1854/9f650ea7 冻结承**（md5 双验＋1854 行核）＝drop b837.keys＝KEEP 锚承。
2. 轮转 rotate-s841.py：s840→s841 全量行枚举＋排除行 verbatim 双锚（bridge-extract.sh:1 头注 s840 形＋analyze2.sh:58 wob 头 wob1 r157）＝九坑 b840→b841 三处显式＋rearm 改名＋wc -l 全等审计＋bash -n ×11＋chmod。
3. head-s841.py：bridge-extract.sh 头注整行重写（s840 窗账 condensed＋129th 六证窗 hold＝零移四连＝残驻六窗＝judge 兄弟让位 64m18s 全候形＝批墙钟 5m16s 快腿形＝FLIPS c92accb1 七窗恒＋s841 预注册 incl. 七证窗 watch＋bridge vs b841 watch＋wob r158 四分支＋dialog r275 十九窗＋零移五连＝禁 pull 纪律五演；gate：129th≥2/130th≤2/b841≥4/a15b8b34+9f650ea7+收账后 HEAD 命名/fire-last 命名＝幂等重写形承）。
4. phase5_s841.py（配方第九十七轮）：标签 bump（dialog r275/select r280/password r280/mpreload r303/waapi r362 二十四窗/fd r321/onblur r273/band r274 七十九 carry）＋realization tokens（「eighteenth realized at s840」「8F IDENT held realized at s840」「0F held realized at s840」「r301→r302」「twenty-third」「r272 hold realized at s840」「seventy-eight realized at s840」）＋wob r158 前缀（r157 双 P held realized at s840＝六连）＋COMMON swap（s840 实况：judge 06:50:40 clean-soak 兄弟让位 64m18s 全候形＋零移四连窗 c9a9e4d78＋129th 六证窗 hold＋残驻六窗＋批墙钟 5m16s 快腿形）＝ENTRY r157 insert（TS＝现行尾戳「arm 05:29:59/ce7b7c6c053c61160ad5b8d685d5958e6f31ab96 to window 05:31:59/ce7b7c6c0 0 commits no-move」＋')'*32＝INS 尾接新尾戳「arm 05:46:22/c9a9e4d78366f2611459cf521c1ca4c6037c519d to window 06:50:40/c9a9e4d78 0 commits no-move」＋')'*32＝(o_ins,c_ins−32)=(5,3) 契约＝delta −30/轮承）。
5. fire-last 处方四十七演：master 收账 commit/push 完成→fetch 预检（behind=0 零 pull 形承；behind>0＝deferral 形承＝pull 全在点火前）→warm build（129th 七证窗预期＝SAME-BYTES 三读并记＝C 读 stderr）→probe→arm solo ×2（repo 根起 LC_ALL=C FILTER timeout 300）→armdisk 读＝七证窗形回填→armstart 两行。
6. 三链点火：绝对路径字面量直形承＋ps 字段法分离核（launcher-transient recheck 判据承）。
7. 本提交不含 s841 臂记录（收账-点火解耦承）：点火事实盘面为准＝s841 收账轮开读 pids.s841.*/armstart.s841 核。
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
