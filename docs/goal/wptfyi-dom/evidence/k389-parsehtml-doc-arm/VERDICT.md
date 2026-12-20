# 刀k389 判读收档（2026-12-14）

刀体 commit：`53c5f82be`（fix(engine): 刀k389 parseHTMLUnsafe/parseHTML 全文档解析臂＋骨架站嫁接）。
判读 bin：`8eaa4f8e72a733ac20b1a870fc5c53da`（release zero-wpt-runner，b-snapshot-md5-v4.txt）。
A 臂＝k388 收账 committed B2 电池 log（bin bf0d2409 face，同 clone 语料 vintage）。

## 主域 sanitizer-api（+22P/−22F）

- solo（solo-san-full-v4.log）：2003P/83F/T6；剔除本刀 zz 探针 3 页 28P 后实数 **1975P/83F/T5** vs 基线 1837P/105F/T7。
- GONE-F＝22：sanitizer-parseHTML 16F 全簇（parseHTML tc8/9/10/20 ＋ parseHTMLUnsafe tc8/9/10/11/12/17/19/20/21/22/23/24）＋dup-html-body 5F＋CE-is 1F，全部 parse 族＝刀域驱动。
- **NEW-F=0 / P2F=0**；页集 49=49（探针页另有 3 页判读后已删）。
- ΔP 算术闭合：22（F→P）＋116（unvetted wobble 页 64→180 部分上报转完跑）＝+138 精确吻合，无残差。
- Timeout 7→6：trustedhtml-unvetted-parser-options-default-createHTML 整页 Timeout 消失＝k388 master 在案负载窗双峰 wobble 族（solo 双臂 6 腿 A 挂 2/3 vs B 3/3 绿、bin 无判别力），不记账。
- sanitizer-parseHTML 单页：49 测试 **49P/0F rc=0**（基线 33P/16F）。

## 回归域（全净）

- **domparsing**：3746 行＝3746 行，diff 空＝逐位恒等（REG=0）。
- **trusted-types**：3541 行＝3541 行，diff 空＝逐位恒等（REG=0；F 多重集恒等、T 页集 16=16 恒等）。
- **dom**：语料枚举零暴露——唯一引用面 dom/nodes/moveBefore/moveBefore-shadow-root.html 在 DOM_TEST_SUBDIRS 平铺枚举（无递归）外，k388 电池同未枚举＝双臂零运行。
- **referrer-policy** spot：meta-referrer-domparser.html 3P/0F rc=0。
- **css/shadow-dom/custom-elements**：引用面审计＝普通 `Element.setHTMLUnsafe`（无 config）＝element fragment 路径非本刀面（Document.parseHTMLUnsafe s180＋sanitize parse 漏斗），零暴露；shadow declarative 页（shadowrootmode）由 `_zwK389BuildDocKids` 门回落 write 物化臂。

## 判读链（probe 定谳）

- probe1（probe1-v3.log）：16 案 ACTUAL dump 与语料 #document 期望树逐案吻合（noscript 空壳＋body p"xy"＝语料 scripting 形、script rawtext 在 head、doc 级注释三位置、html/body onload 属性、rWC meta 提升、frameset merge/div 保留全对）。伪影修复三形：工厂 title 清除（嫁接换血）、站重复（docEl.childNodes 预挂 [headEl,body] 清空＋有序重挂）、doc 级注释序（docKids 有序走查）。
- probe3（probe3.log）：tc14/tc18 新 F 定谳＝相邻 text 合并缺失（旧管线 serialize→re-parse 免费形）→ `_zwSanCoalesceTexts` 显式补齐 → 单页 49P/0F。

## 工件

- solo-san-full-v4.log / solo-dp-v4.log / solo-tt-v4.log：三腿新 bin 完整 log。
- probe1-v3.log / probe3.log：探针判读 log（探针页已删，不入库）。
- b-snapshot-md5-v4.txt：判读 bin md5。
- zw-k389-NOTICE-round.txt：本轮认领 NOTICE。
