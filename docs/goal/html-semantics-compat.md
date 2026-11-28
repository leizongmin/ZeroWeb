# html-semantics M2 兼容性守成巡查（M2 切片 soak/patrol）

> **当前轮次：s838 收账完毕（2026-11-29 05:24 收账；all.done 05:18:49）｜runner **129th 四证窗 hold 主读命中**＝五点恒 a15b8b34/132,128,248 SAME-BYTES＝对端零码刀四窗承＋**窗零移二连主读命中**（armstart==judge==legs.head＝5d71fee2e＝窗口在跑禁 pull 纪律二演成功）＋bridge 残 4F 驻留四窗（1851P/4F 计数键全同）＋corpus 全域恒等四连＋wob r155 双 P 四连＋band r271 七十六 carry＋solos 19083B 同形承（仅 Finished 计时行差）＋leg1 C=0 恒承｜明细见本轮状态**

## 本轮状态（s838 收账＝129th 四证窗 hold＝窗零移二连＝残 4F 驻留四窗＝哨位全 hold）

- **窗形**：点火 05:11:56→judge 05:13:26 clean-soak 3×45s clean-soaked **90s 快窗三连**（procs=0 load<3）→批 leg1 120s/leg2 125s/bridge 24.56s/solos 16s+17s→all.done 05:18:49＝**批墙钟 5m23s** 零 ABORT；日界零跨。
- **窗零移二连主读命中**：armstart 5d71fee2e/05:11:56==judge HEAD==legs.head＝5d71fee2e＝**窗口在跑禁 pull 纪律二演成功**（s837 首演承＝零移二连链）。
- **runner 五点恒 a15b8b34/132,128,248＝129th 四证窗 hold 主读命中**：pre=mid=post=bridge.runner=armdisk 全 SAME-BYTES（s835 founding→s836 二证→s837 三证→s838 四证）；warm build err=6 同六 crate 链 rerun 噪声承＝**probe C=1 良性五窗连**（s834..s838）＝对端零码刀四窗承。
- **leg1 Compiling=0 Fresh=0／leg2 C=0**＝**C=0 恒承**（零位移窗恒形二连）。
- **bridge rc=101 1851P/4F＝残 4F 驻留主读四窗**：keys 1851 vs b838 1854＝GONE=4 fail=4 NEW=1＝四族键（DOM/expando/iframe-scan/wc_m1）与 NEW（wire_container_and_condition_roundtrip）**逐键全同 s837/s836/s835**＝对端修复仍未落＝车道挂账承＝本流记录不修。
- **corpus 全域恒等承四窗**：norms 8517/8517＝census 234 Fail/8276 Pass/6 Timeout/1 Unsupported 同法同值四连＝NEW=1 GONE=3 键内容 IDENT（sizes-auto 新键＋三子测 gone 全同）＝canon 双腿 **5ba7bb2a** 恒＝stable.canon **d4ac7fb4** 恒＝disagree=0＝legNonly 0＝对端零码刀 corpus 交叉直证。
- **FLIPS＝28 键 c92accb1 carry 恒（==s838==s837==s836==s835==s833）**＝勘误后真值链五窗恒＝二十演级 carry 承。
- **wob r155＝双 P held 四连主读命中**（k1/k2 双 0F＝r152→r155＝r125-to-r130 precedent family＝hold main-read branch hit）。
- **band r271＝hits=8×2＝seventy-six-carry 命中**（band8 八键在场×双腿＝re-absent watch 落空）。
- **哨位全 hold**：dialog r272 2P/2P **归休承恒十六窗**＋select r277 279/8F IDENT se.577＋password r277 225/0F（presence 形 keys=225 F=0 双腿）＋mpreload r300 15P×2＋waapi r359 1F/1P **heal 二十一窗未发**＋fd r318 121P×2＋onblur r270 2F/8P＋Fset a9e79b58 IDENT×双腿＋dual-emit 4 行 n=2 恒＋stacks 0/0/0＋rc1=2 rc2=2 rcb=101 常态形。
- **solos 健康形 carry**：arm 4F/207/stacks=0 ×2＋batch 4F/19083B ×4 同形（与 s837 唯一差异＝Finished 计时行 0.16s→0.17s 良性构建计时噪声＝**4F 结果行逐行同**）＝崩溃形零复发；judge 90s 快窗三连。

## 基线决策（s839）

- **s838 收账（2026-11-29 05:24）**：runner 129th 四证窗 hold 主读命中（五点恒 SAME-BYTES）＋窗零移二连（禁 pull 纪律二演成功）＋bridge 残 4F 驻留四窗＋corpus 全域恒等四连＋FLIPS c92accb1 五窗恒＋wob r155 双 P 四连＋solos 同形承＝明细见本轮状态。
- **基线轮转（s839 部署时执行）**：**b839＝cp b838.keys＝1854 keys/9f650ea7 冻结承**（残 4F 暴露面五窗持＝全清修复 watch 锚）＝**drop b835**（KEEP 锚承：s634×2＋s477×4＋ob.s559＋s815..s838 stable/flip 对×24＋b836/b837/b838/b839＋se.577＋wob1/band8/fd121）。
- **runner 世代锚＝a15b8b34/132,128,248（129th 承）＝s839 窗＝129th 五证窗 watch**：armdisk==a15b8b34＝五证窗 hold 主读；≠＝**130th founding＝对端续刀归因候**（归因序承：残 4F 修复刀＞css 续刀＞build-state replay＝warm crate 名单＋bridge/corpus 面变联判＝C 计数读 stderr 承）。
- **主预判（s839）＝残驻窗五读＋恒等承＋零移三连候**：bridge vs b839（残驻主读／keys 1854 零差＝全清兑现 watch／GONE 深化 watch／NEW 候）＋corpus 恒等五连候＋wob r156 watch（双 P 五连候＝r125-to-r130 形／摆/dual-F watch）＋dialog r273 十七窗＋ob r271＋select r278＋password r278＋mpreload r301＋waapi r360 二十二窗＋fd r319＋band r272 七十七 carry＋FLIPS c92accb1 carry＋canon 5ba7bb2a＋stable d4ac7fb4＋leg1 C=0 恒＋solos 健康形＋**窗零移三连候（禁 pull 纪律三演）**＋premature 续核＋日界 watch。

## 下一步（s839 部署清单）

1. 目录复制与 drop 清单：/tmp/s839＝copytree /tmp/s838＋stale s838 窗 artifacts 清除（flow markers＋三链 pids/logs＋legs stamps/logs＋runner 五点+armdisk+bridge.runner+face1＋warm.build×6＋probe×4＋solo 双组全套＋norms/canons/stable.canon＋new/gone/flip/disagree/both/k1/k2/s1/s2/legNonly＋s838.bridge.*＋s838-bridge.*＋se.cur/ob.* 窗值＋ignition.stamp/armstart.s838/window.s838.judge）＝**b839.keys=cp b838.keys＝1854/9f650ea7 冻结承**（md5 双验＋1854 行核）＝drop b835.keys＝KEEP 锚承。
2. 轮转 rotate-s839.py：s838→s839 全量行枚举＋排除行 verbatim 双锚（bridge-extract.sh:1 头注 s838 形＋analyze2.sh:58 wob 头 wob1 r155）＝九坑 b838→b839 三处显式＋rearm 改名＋wc -l 全等审计＋bash -n ×11＋chmod。
3. head-s839.py：bridge-extract.sh 头注整行重写（s838 窗账 condensed＋129th 四证窗 hold＝零移二连＝残驻四窗＝FLIPS c92accb1 五窗恒＋s839 预注册 incl. 五证窗 watch＋bridge vs b839 watch＋wob r156 四分支＋dialog r273 十七窗；gate：129th≥2/130th≤2/b839≥4/a15b8b34+9f650ea7+收账后 HEAD 命名/fire-last 命名＝幂等重写形承）。
4. phase5_s839.py（配方第九十五轮）：标签 bump（dialog r273/select r278/password r278/mpreload r301/waapi r360 二十二窗/fd r319/onblur r271/band r272 七十七 carry）＋realization tokens（「sixteenth realized at s838」「8F IDENT held realized at s838」「0F held realized at s838」「r299→r300」「twenty-first」「r270 hold realized at s838」「seventy-six realized at s838」）＋wob r156 前缀（r155 双 P held realized at s838＝四连）＋COMMON swap（s838 实况：judge 05:13:26 clean-soak 90s 快窗＋零移二连窗 5d71fee2e＋129th 四证窗 hold＋残驻四窗＋批墙钟 5m23s）＝ENTRY r155 insert（TS＝现行尾戳「arm 04:52:51/54872571c06c328f3a99012f06fc9f7a41899239 to window 04:54:21/54872571c 0 commits no-move」＋')'*32＝INS 尾接新尾戳「arm 05:11:56/5d71fee2e9557f889dde77a2263d585cf0f1aab5 to window 05:13:26/5d71fee2e 0 commits no-move」＋')'*32＝(o_ins,c_ins−32)=(5,3) 契约＝delta −30/轮承）。
5. fire-last 处方四十五演：master 收账 commit/push 完成→fetch 预检（behind=0 零 pull 形承；behind>0＝deferral 形承＝pull 全在点火前）→warm build（129th 五证窗预期＝SAME-BYTES 三读并记＝C 读 stderr）→probe→arm solo ×2（repo 根起 LC_ALL=C FILTER timeout 300）→armdisk 读＝五证窗形回填→armstart 两行。
6. 三链点火：绝对路径字面量直形承＋ps 字段法分离核（launcher-transient recheck 判据承）。
7. 本提交不含 s839 臂记录（收账-点火解耦承）：点火事实盘面为准＝s839 收账轮开读 pids.s839.*/armstart.s839 核。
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
