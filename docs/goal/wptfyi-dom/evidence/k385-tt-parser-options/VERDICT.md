# 刀k385 判读定谳（wptfyi-dom · 2026-12-14 · session 383006a2）

刀面：TT parser options 审门＋政策通道＋runScripts 授权写（sanitizer-api 簇残 F 全谱）。

## 刀体（8 shim part＋钉测 1）

- part04：setHTMLUnsafe 语料面实服务臂（trap）options 审门前置——`_k385SinkTr` sink 审门＋`_k385ViaTr` viaPolicy 分流＋`__zwPosVetParserOptions` 审定调用＋审门缺席回退 sinkValue 旧形（~2218-2245）。
- part13：parseHTMLUnsafe 包装 strict 审门（raw 串显式 runScripts:true 抛＝既有引擎语义非本刀面）＋s-set 分支 raw 串 TT 转换补臂（empty-config createHTMLCalls 面）＋k385 WIP 净化臂 `__zwTtSinkGateBypass` 旗窗。
- part14：6.3 `_zwTtScriptExecGate`（快照等值快路径＋空体静默臂＋经 LOCAL `_zwTtSinkValue` 转换）；6.4 accessor setter（enforced 转换＋计数＋`_zwTtScriptTrustStamp` 盖章＋再 prepare）。
- part15：`_processOptions(options, sinkName, safe, vetRunScripts)`——branded 早退（audit 前）→ viaPolicy:true；无 CPO 审门＋Gap A 违规派发（`__zwTtViolation(sinkName,'','','enforce')`＋TypeError）；有 CPO `def.createParserOptions(...)` → viaPolicy:true。导出 `globalThis.__zwPosVetParserOptions`。
- part12：createParserOptions extra args 全量透传（`Array.prototype.slice.call(arguments, 3)`）＋branded 构造（`__zwTtParserOptions === true` 印）。
- part05（修复三）：`_zwUnsafeRunScripts` 收集循环补脚本体信任盖章——TT spec #enforcement-in-scripts parser 投递产物文本可信；无盖章＝createScript 政策页幻影违规（sample「HTMLScriptElement text|…」）＋执行阻断。
- part06：doc-write script-text 门 k280 免检 hunk（保留）＋解析投递盖章（仅页脚本阶段起点枚举，动态写产物不覆盖＝FIXME 挂账边界）。
- part03：shim 装配面随动。

## 验证链

拼接体生成 `/tmp/domb-gen-concat.py` → concat md5 `ee87d165c88c0a1be274cf6fb65f5fd2`（37 part，node --check PASS）。

bin（中性名）：binK-r2 `0f918e97`＝毒化作废（占窗时间戳早于真实编译尾→兄弟席 stash push 落 include_str! 读取窗→WIP-less；strings 三标记=0 实证；教训已入 NOTICE）；binK-r3 `c430f3f4903d506f6a3109ae9079f425`（r2 修复验证用）；**binK-r4 `a626c84045a9346e55d0847e3bfe08ae`＝权威刀**（修复三＋part255 钉前 shim）。锚 binA4r `78166547`（bins.txt `A=78166547 B=6fee1fe3` 为 r3 窗记录，r4 判读用锚全量 `/tmp/zwrt-san-recon/san-full.log` 重建 A2-* 集）。

### san 电池（binK-r4 × 锚 A2）

- 锚 A2：1645P/413F/6T；刀 K4：1904P/171F/6T（K4-fail 含 17 条 zz-k385 探针页 designed-F，ex-zz 残 154）。
- **Δ +259P/−259F ex-zz CLEAN**：P2F（comm -12 pass∩fail）ex-zz＝0；NEW-F（comm -13）ex-zz＝0（zz 探针 17 全为已知 designed-F）；GONE-F（comm -23）＝259；Timeout 双集恒等（0/0）。
- 本文件 A2-*/K4-*/full-A.* 即判读输入；comm 复算命令见 master.md 条目。

### TT 电池（part12 extra-args 零回归）

- 双腿全恒等：K4 腿 2963P/19F/16T＝A 腿 2963P/19F/16T；fail/timeout comm new/gone 均 0/0。

### solo 定谳链（探针五连）

- binK-r3：unvetted 83F→2F（part04 trap 审门）；default-createHTML 136F→0F（part13 raw 转换）；order face（sethtml-with-trustedhtml-createParserOptions）150P/16F 零漂移。
- 残 2F（branded runScripts:true setHTMLUnsafe 幻影违规）→ zz-k385-probe-b（sample 定位「HTMLScriptElement text|…」）→ probe-c（k280 旗窗 [true,false] 时间线＝旗检查无效）→ probe-e（空体静默臂指纹＝转换站点 part14 6.3 exec consult）→ probe-d（createScript 在席即翻绿）→ 修复三后 K4 unvetted 141P/0F 全绿。
- 探针内部函数 `globalThis.__zwTtViolation`/`__zwTtSinkValue` patch 盲区：shim 持 IIFE local 引用不经 globalThis——改行为指纹法（空体静默臂/createScript 对照/旗 accessor 时间线）定谳。

### 常驻钉测（part255，3/3 绿）

pins-green.log：`unvetted_audit_dispatch_faces_k385`＋`empty_config_createhtml_faces_k385`＋`via_policy_extra_args_faces_k385` 全 ok。三沙箱分立语境：A 无 default policy（审门 throw 域）／B default 仅 createHTML（转换计数域）／C default 双回调（viaPolicy 域）。钉面均镜像语料判据体实际形状（trustedhtml-parser-options.js sink 表＋default-createHTML 页 vettingFreeOptions＋extra-args-policy 直调面）。

## 挂账（k385b 候选）

- sethtml-with-trustedhtml-createParserOptions 16F（未动簇）
- sethtml-tt 23F 残（createParserOptions receives correct type 等 face）
- default-createParserOptions 2F
- part06 动态写产物解析投递盖章（FIXME 边界）

## 事故记档

binK-r2 毒化：占窗声明时间戳（15:00）早于真实 wall-clock 编译尾（~15:08），兄弟席按协议入场 stash push 落在 include_str! 读取窗内→bin 无 k385 字节（strings `_k385SinkTr`/`__zwTtSinkGateBypass`/`__zwPosVetParserOptions` 全=0）。教训：占窗时间戳必须取真实编译尾；编译起点补 git status/concat md5 快照；构建后 strings 标记核验强制化。
