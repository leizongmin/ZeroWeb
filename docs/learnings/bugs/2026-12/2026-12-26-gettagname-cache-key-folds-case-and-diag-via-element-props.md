---
date: 2026-12-26
modules: engine
---

# 文档级 gETB 缓存键折叠大小写：修失败项前先探针定谳「真服务面」，过滤器 diag 走元素自身属性通道

## 问题描述

刀k560 目标 Document-getElementsByTagName 6F（非 HTML ns 簇：'st'/'ST'、'te:st'/'te:ST'、
'AÇ'/'aÇ' 查询期望与实际双向错位）。首轮按「主文档 face 把 tag 当 CSS 类型选择器」假设
改了 part03 R3019 face＋part05 rootEl 参数——探针证伪后全量回滚，真根因是一行缓存键折叠，
且真服务面根本不在被改的 face 上。

## 根因分析

两层叠加：

1. **修错层**：shim 里同名方法有多个 face（part03:50572 detached-doc 工厂面与
   part06:12455 主文档 face 同带 R3019 honor-this 头注释，结构高度相似）。主文档
   gETB 实际由 part06 face 服务（R120 过滤器＋`_zwDocAllElements`＋缓存 wrapper
   `_zwDocTagCollectionCached`），part03 face 不在服务路径。按 face 注释直觉改码，
   改的是不服役的层。
2. **缓存键折叠**：`_zwDocTagCollectionCached` 键＝`asciiLower(input)`——HTML 文档
   大小写折叠属**匹配语义**（R120 过滤器按元素 ns 分臂：HTML ns 双方 ASCII 小写比较、
   非 HTML ns 恒精确），不属缓存身份。键折叠后前测 'st' 查询的 live 集合被 'ST' 查询
   假命中：假命中前测集合（小写名测试应 [] got [st]）；前测集合的 matches('st') 在
   live 维护中拒收 ST 元素（大写名测试应 [ST] got []）。

## 解决方案

**修面**：缓存键改输入原值 `String(input)`（part05 +10/−1）。同页同 tag 重复查询主
消费面（bilibili gETB('meta') 133 次/装载）原值恒同，缓存命中面不受影响。

**定谳方法论（三轮探针递进，每轮证伪一层）**：

1. **双宇宙身份＋公开读**：页面 realm 对两个枚举宇宙（`document.getElementsByTagName('*')`
   与 `body.getElementsByTagName('*')`）逐项 `===` 身份匹配目标元素并读 tagName/
   namespaceURI——读全对即排除枚举面与 wrapper 读面。
2. **过滤器 diag 走元素自身属性**：shim realm 与页面 realm 的 `globalThis` 相互隔离
   （全局标记不可见、console 静默），但**集合元素对象跨 realm 同一**——过滤器判定
   过程（payload 命中/miss、ns 解析、qn0/override/最终 qn、skip 理由）临时写到
   `el.__zwK560diag` 字符串属性，页面读回即得过滤器内部视角。断言故意失败回显
   （`assert_equals(x, "___ACTUAL___")`）是既有回显通道，此通道补足「shim 内部状态」
   这一缺失维度。
3. **集合身份对账**：连续两个不同 query 的返回集合 `===` 比较——同一对象即缓存层
   返命中（cache key 无视实参差异），一轮钉死。

## 避免方式

- 修失败项前先用探针定谳**真服务面**：同名方法多 face 并存时，face 注释不证明服役；
  行为证据（返回对象身份、diag 通道）优先于注释直觉。改错层后全量回滚、净 diff 归零
  再落真修复。
- 缓存键设计：键与匹配语义分离——凡匹配算法对某维度（大小写/ns/前缀）敏感，键必须
  保留该维度原值；「HTML 文档恒折叠」的旧假设在匹配核换精确语义后即成假命中源。
