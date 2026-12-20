---
date: 2026-12-05
modules: engine/js_dom_shim
---

# CE 双升级站：shim 连接面抢跑 host 解析器升级站会静默丢 host 侧语义

## 问题

刀 k200 为修 `custom-elements/upgrading.html` 18F 放宽了 shim 连接面
（`_ceApplyConn`）的 k117i 主文档门，允许 per-realm registry 文档域的
元素在插入时升级。单页验证全绿后，哨兵页
`custom-elements/throw-on-dynamic-markup-insertion-counter-construct.html`
从 11P/0F 回归到 6P/5F（`exception=null`，五个 `assert_throws_dom` 面全挂）。
中间态加「apply 在飞守卫」压不住——回归源不是守卫缺失，而是门放宽本身。

## 根因分析

counter-construct 的测试 iframe 走 `create_window_in_test`，其文档是
**host 真文档**（open/write/close 由宿主引擎解析器承载）。同一 custom
element 存在两个可升级站点：

1. **host 解析器升级站**：throw-on-dynamic counter 由这里置位——ctor 内
   `document.open()` 抛 `InvalidStateError` 是 host 解析器行为，shim 的
   `open()` 没有这段逻辑。
2. **shim 连接面**（`_ceApplyConn`）：插入时查 registry 直接跑 ctor。

门放宽后 shim 连接面**抢跑**：先盖 `_ceUpgraded` 章 → host 站看到已升级
跳过 → counter 永不置位 → 页面读到的 exception 为 null。失效是静默的：
升级本身成功了（元素仍是 custom），丢的只是 host 站特有的副作用语义，
所以 target 页（upgrading.html）全绿、只有依赖 host 站语义的哨兵页翻红。

区分两个域的判据：iframe 是 host 真文档还是合成树。合成树（R177
synthetic docEl，about:blank iframe 的 documentElement）没有解析器，无
host 站可言；host 真文档必有解析器接管升级。

## 解决方案

不加守卫压制症状，而是**收窄 shim 站作用域**：门放宽只对 synthetic 树
生效——`_ceApplyConn` 加第 5 参 `_k200Synthetic`，全 shim 唯一传点是
R177 synthetic appendChild；host 写流物化站不传标记，连接面维持 k117i
主文档门，host 解析器站继续承载升级与 counter。修复后两页同时全绿
（upgrading 28P/0F、counter-construct 11P/0F）。

## 判读要点

- 放宽任何「插入时做 X」类门之前，先查目标页族里有没有**依赖另一站点
  做同一件事**的哨兵页（counter 系列、parser 系列都是解析器站的观测面）；
  有则先 A/B，别只跑 target 页。
- 回归源排查时，「加守卫无效」是重要信号：说明丢的不是竞态窗口而是
  被抢站的语义本身，方向应从「防竞态」转为「让位给正确站点」。
- 判定某文档是否该由 shim 站升级，看它**有没有自己的解析器升级站**，
  而不是看 registry 是否可查——registry 可查只说明「能升级」，不说明
  「该由这一站升级」。

## 同刀第二实例：面特定语义不能经共享原语的既有参数穿透

同一天第二起同族 REG：disable-shadow 升级前置检查（NotSupportedError，
仅显式 `customElements.upgrade()` 调用才应触发）经第 6 参 entry 穿透
共享升级原语 `_ceUpgradeNode` 的所有调用面 → parser 页
`declarative-with-disabled-shadow.html`（disabledFeatures CE + engine
DSR 物化不查 disabledFeatures 的在册缺口）元素升级时已带 shadow root
→ 检查命中 return 不盖章 → 元素留为永久候选，双站重试 → **整页挂死**
（`tests:0 loaded:false`，解析中断）。

两点补强：

- **挂死签名判读**：`tests:0` + `loaded:false` ＝解析中途中断，不是
  测试失败。首轮窄化（全摘除）曾把 target 页子测回退 1F——共享原语
  的真实调用拓扑（`_ceUpgradeSubtree`→`_ceUpgradeNode` 才是 upgrade()
  API 面；名字像 API 的 `_zwCeUpgradeByNameInRoot` 只服务 initialize）
  与直觉相反，收窄前先用实测面（solo 一页）验证拓扑，别按函数名归位。
- **修法**：独立旗标（`_k200Api`）从 API 入口显式穿透走查与递归级联，
  共享面缺省关。二分定位用最小内容变体页（两条件各删其一）比逐行读
  代码快得多——本例两条件（disabledFeatures⊥DSR）单缺均不挂。
