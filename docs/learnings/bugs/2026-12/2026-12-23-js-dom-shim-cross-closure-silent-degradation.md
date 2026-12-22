---
date: 2026-12-23
modules: engine
---

# shim 跨闭包段直引私有名被 catch 吞——修复静默退化为旧路径同形

## 问题描述

刀k518 r2（elementFromPoint shadow 树下钻）在 part06.js 直接引用 part01.js 闭包私有表 `_shadowRoots`/`_elKey`/`_wrapHandle`。运行结果与 r1（无下钻版）逐字节相同：solo 残余失败集完全一致，修复"未生效"。无报错、无异常日志。

## 根因分析

js_dom_shim 拼接体各 part 段是独立 IIFE 大闭包（bridge 注释「part06 经 globalThis 单点调用」同因），part06 代码段不可见 part01 的闭包私有名。裸引用触发 ReferenceError，而读取点外层恰有 `try { sr = ... } catch (_e) {}` 兜底臂——异常被吞、`sr` 落 null，控制流退化为"元素无 shadow root"，恰好复现修复前的行为路径。诊断假象是"刀面语义错了"，真因是"刀面代码根本没被执行到主臂"。同类风险面：任何「跨 part 段引用 + catch 兜底」组合都会把缺名错误静默翻译成旧语义。

## 解决方案

在私有名声明点旁（part01，同闭包内可直引）挂 globalThis 单点桥，跨段消费方只调桥：

```js
globalThis.__zw_shadow_root_of = function (el) {
  try { var reg = _shadowRoots[_elKey(el.__zwSelector, el.__zwHandle)];
    if (reg && reg.handle && typeof _wrapHandle === 'function') return _wrapHandle(reg.handle);
  } catch (_e) {} return null; };
```

规避要点：①跨 part 段需要私有表时，桥挂在声明点旁而非消费点（保持闭包内直引的合法性）；②消费点 catch 臂必须区分「桥缺失/引用错」与「真无值」——桥调用前 `typeof globalThis.__zw_xxx === 'function'` 门（k518 r3 后所有 `_zwEfp518*` 跨段调用统一带此门），必要时在 catch 臂留一次性 marker 供探针直读；③修复"未生效"先验证主臂真的被执行（探针页直读桥存在性），再排查语义。
