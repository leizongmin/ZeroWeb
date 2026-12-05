# 刀 k208：M-world qSA 全语法本树求值器（2026-12-06）

## 目标

k207 挂账另刀：UBE test-009 T10-T16 共 7F——`querySelectorAll` 属性选择器/结构伪类/组合器形在 detached 文档域（M-world）与 ShadowRoot 域全空/错巢。max簇收割（同页 7F 为 UBE 余红全量）。

## 根因链（27 探针行双机制）

- **d 域（document 级）**：queryBody 对 compound 解析不了的形态走 JSON roundtrip（`__zw_parse_html_query` = 宿主解析**序列化 HTML**）。宿主 HTML tree builder 按 p-containment 规则在块级开标签前自动闭 `<p>`（JS 树 `p1>div2` 序列化重解析后 div2 出来成 p1 兄弟）→ 命中集错巢＋身份桥键（tag+id+outer）在重巢边界祖先失配 → SPLIT 包装（`assert_nodelist_contents_equal_noorder` 内容对身份败）。
- **s1/s2 域（ShadowRoot 级）**：R366 单 compound 匹配器（regex 快道 tag/`*`/#id/.class＋prequote unquoted attr＋`_zwParseCompoundSel`），伪类/组合器总拒 → 既有空集语义（含 `[test=…]` 其实已过——prequote 先行，probe 纠正了静态预判）。
- 探针 27 行（9 选择器×3 作用域＋6 qS 身份行）全 dump 形：真值嵌 assert 消息。

## 刀面（1 文件：part03.js +280/−1）

自包含 IIFE 暴露 `globalThis._zwK208QueryAll(rootLike, sel)`——M-world 纯 JS 对象树上的全语法本树求值器：

- `_k208SplitComplex`：深度计数 []/() 内不拆；显式 `>` 覆盖空白后代 pending；`+`/`~` → null（挂账）。
- `_k208ParseCompound`：tag 仅位 0／`*` 裸／#id／.class*／[attr]*（op 仅 `=` 精确，引号/无引号皆收，无引号含空白 → null）；裸伪类 first-child|last-child|only-child|empty 仅此四，函数形伪类 → null（挂账）。
- `_k208Parse`：空/顶层逗号 → null；任 compound 含 html/body/head 容器 → null。
- `_k208Compound`：tag toLowerCase／id／class 按空白分割／attr 精确／:empty＝无元素子且无非空文本子；兄弟伪类沿 parentOf Map 枚举父 childNodes。
- `_k208Up`：右→左爬升，parentOf 缺席即 query 根边界（UBE 保持：shadow 内容只在自身 shadowRoot 子树内可达）；`>` 严父；后代带回溯；guard 64。
- 入口 DFS rootLike.childNodes（跳模板 contents 下降＝R366/WC-M3 先例），parentOf.has 去重。
- 接线两处，均只在**既有解析双双拒绝**时发射：R366 `!_r366comp` 臂（null＝文法不接 → 维持空集旧路）；queryBody `!comp165` 臂（**空数组真值＝文法理解且 0 命中，直接返回不落 JSON**——这是 d 域身份修复的关键；null 才落 JSON 旧路）。
- Element-context `_zwMQueryAll` 保持 JSON 不动（R171 身份敏感挂账）。

## 验证（终版 bin `b72c003c8bb9e0f17b8b90dfcd9e78f7`，电池 23:48–23:58 +08:00）

- probe1 27 行全对：命中集正确＋全真节点身份（qS `p div` null→d_div2；attr/伪类行 SPLIT→真）。探针停车 `/tmp/k208-parked/`。
- test-009：7P/7F → **14P/0F**（+7；solo exit=0 固化 `/tmp/k208-solo-test-009.log`）。
- 邻域 sweep：UBE 余 13 页对 k207 battery 逐页恒等（test-007 1P/1F、test-011 0P/1F、wNP-001 0P/1F 既有红，三页 F 行测试名逐字节同）；title 族 3 页（testharness-html-semantics）1P/11P/1P 全绿恒等。
- 电池 wc：k207 17870P/422F/10T → k208 **17733P/415F/11T**；F∪T multiset comm **GONE=7 恰刀面键**；NEWIN=1＝prop-reflection-idl-setters 整页 Timeout（**判定＝争抢尾部伪影非 REG**，四证：① 该页选择器仅 #id/裸 tag，k208 两接线门均不可达；② 三抽 solo 卡位 2837/2845/2854 各不同＝负载签名非确定性挂死；③ `ZW_TIMEOUT_MULTIPLIER=3000` 预算×3 后 k208 bin 完跑 **2910P/0F/0T 与三电池基线行数精确恒等**；④ k205/k206/k207 三电池该页全 2910P 完跑——本电池窗三方兄弟负载〔ZeroWeb-2 css 语料＋ZeroWeb clone build/reftest〕为本日最重）。
- ΔP −137 闭合分解：**+7 刀面**（test-009）**−26 伪影页尾部短量**（2910→2884）**−118 gethtml 截断漂移**（F/T 恒等已知摆动页）＝零未解释项。
- **REG=0**；census **92,374＋7→92,381，距 DC-3 校准线 ≥94,093 余 1,712**。

## 挂账

- `+`/`~` 兄弟组合器不收（null → 旧路）；attr op 仅 `=` 精确（`~=`/`^=`/`$=`/`*=`/`|=` 不收）；函数形伪类（`:not/:is/:where/:has` 等）不收。
- `:empty` 语义按宿主 dom crate 近似（空白文本子非空判断细节）。
- Element-context `_zwMQueryAll` 维持 JSON roundtrip（R171 身份敏感）。
- prop-reflection-idl-setters＝预算尾部哨兵页：三方负载窗电池再现整页 Timeout 时先 `ZW_TIMEOUT_MULTIPLIER` ×3 仲裁再归因（本轮判例）。

## 质量门

本轮零 .rs 变更（仅 part03.js）＝fmt/clippy 门不适用；34 部件拼接 `node --check` SYNTAX-OK（concat md5 `70725c8ada06f9f4c6f26d4ac2d8bd9a`）；bin 刀体特征串 `_zwK208QueryAll` ×5 门断言过。
