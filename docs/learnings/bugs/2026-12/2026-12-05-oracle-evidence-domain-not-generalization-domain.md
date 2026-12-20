---
date: 2026-12-05
modules: layout-engine
---

# oracle 证据域≠泛化域——兼容臂按证据树形谓词收域，旧套件绿≠语义正确

## 问题

R5467 正交 viv 臂（域 A 塌 0、域 B strut heal、域 C 列宽＋2¹⁶ fold）在 chrome oracle
m1-m10 十案验证通过后，应用于所有 vertical 树。R4453 排查 marker 案 li 塌 0 时发现：
ICB 根链（html 显式 vertical、body principal 传播形，无 htb 祖先）的纯文本叶被塌 0，
而 chrome 对同形走 fill。旧全量 reftest 39210 案对此零翻红——错误语义在套件里隐身
数轮。

## 根因分析

两个独立机制叠加：

1. **证据域窄于应用域**。oracle 十案全部是 htb 祖先下的 vertical 子树（正交边界链），
   「chrome 塌 0」是该边界域的 quirk。臂没有编码这个树形谓词，ICB 根链一并塌 0；
   oracle 复测（C1-C12）证明 chrome 在 ICB 根链走 fill 正常语义（叶 fill 视口行内
   extent、definite 叶按列断折行、auto 容器 fill 不收缩）。
2. **旧绿掩盖分歧**。全量套件两案依赖臂执行才过：slr-066 靠 fold 塌容器＋根层底锚臂
   合作把子盒贴到页面底；clearance-008 靠臂把叶塌 h=0 让页面近全白，落入宽容差近似
   通过。臂收敛到正确域后这两案翻红——像素层面是回归，语义层面是暴露。

## 解决方案

1. 兼容臂的应用域显式谓词化，谓词取自 oracle 证据的树形（本例＝父帧 htb ∧ 子 style
   vertical 的边界标志，walk 递归下穿），不做「vertical 树全体」式泛化。
2. 「案分中性／旧绿」不作语义证据；用 HEAD 二进制 layout-dump＋chrome oracle 三方对
   几何。像素过案可能来自锚定合作或宽容差巧合。
3. 翻红归因先做差分判别：kill-switch 全关对照、新旧二进制坐标逐字节比对，区分「本刀
   回归」与「既有缺陷被遮掩后的暴露」；后者挂账新刀域，不回滚本刀。
4. 域臂保留 kill-switch（`ZW_MIXED_EXTENT`／`ZW_VIV_EXTENT`），单案复跑即可判别臂
   参与度，秒级完成上述判别。
