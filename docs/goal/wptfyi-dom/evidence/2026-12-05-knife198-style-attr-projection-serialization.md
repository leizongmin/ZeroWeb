# 刀k198 · style 内容属性序列化 Blink 形＋attr 读投影（双席合并刀）

日期：2026-12-05。双席合并刀：写者席（callbacks.rs 刀面）＋核验席（shim plain 臂／电池判读）。COORD 信道 `/tmp/k198-COORD-two-seat-notice.md`（14:36 起，含 15:25/15:30 两追加回执）。终版电池 bin `dd3473e8`（v5，含双席全部 hunks）。

## 目标与根因

- custom-elements reactions CSSStyleDeclaration.html actualValue 13F：per-prop 变更只落 host 内部 style 面，attr 读侧不投影 → handle/sel 元素 getAttribute(NS)/hasAttribute(NS) 恒回写前值/absent。
- css-style-attr-decl-block test2/4/5：cssText 序列化无逐声明尾分号（Blink 形）、MO oldValue 缺捕获、removeProperty no-op 伪 record。
- domparsing style_attribute_html 4F：plain（DOMParser 文档）臂 cssText 原文透传＋writeDecl 无尾分号＋读面无效声明未弃。

## 刀面（按席位归属）

写者席：

- `callbacks.rs` `resolved_attr_lw`（sel 面）style fold：逆序 latest SetAttr/RemoveAttr 定基底＋per-prop 合并；absent 基底无 per-prop 落回 sel_attr_override。
- `callbacks.rs` `shared_state_attr`（handle 面）：styles entry 存在即权面（含 '' present-empty）；absent 语义由 attrs tombstone 承担（apply RemoveAttrOnHandle style 臂改 `styles.remove(handle)`）。
- `callbacks.rs` 新 raw 契约面 `__zw_get_attr_handle_raw`（attrs-only，语义＝k198 前 `shared_state_attr`）——修复 fs_br 回归（下节）。
- `part01d.js` `_zwVaSetStyleProp` 读回换 raw 面（唯一内部消费者）＋契约注记更新。
- `part03.js` setProp 空值门（`raw.trim()==='' && !readProp(name)`）＋removeProperty no-op 门（`!prev` 真值判）＋`_k182Write` 写前捕获 `_k198MoOld`（MO oldValue 面）。

核验席：

- `bridge.rs` `merge_style_property` 幸存段统一尾分号再 join。
- `part03.js` plain 臂：`_k198PlainCssText` 读/写双臂 parse-reserialize、writeDecl 逐段尾分号、读面无效声明弃（`_zwNormalizeDeclValue===null → 视同缺席`）。
- `part04.js` getAttributeNS style 特判接 `__zw_get_style_lw_handle`＋R122 实例层 miss 改 host live 读。
- `part06.js` display 臂 canonical core 回拼 `!important` 尾旗（v5 抓到的形状交换回归，4 important 面 4/4 Pass）。
- `tests/wpt-runner/src/reftest/tests.rs` r2000 print 页 DOCTYPE（standards 域归位；独立 hunk 随核验席收账提交）。

## fs_br 载体丢 style 回归与修复

`_zwVaSetStyleProp` 写核验以 attr 为权威（part01d:373-424 契约），读回原走 `__zw_get_attr_handle`——k198 投影化后读回误见 pending SetStyleOnHandle → `cur==valS` 跳过 attr 合并 → 载体 span 丢 style。实证：fs-T `<span>`（应 `font-size:large`）＋fc-T `<span><br>`（应 `color:rgb(0, 0, 255)` 裹 br）双载体同形；fs 断言全负形/计数形故 18 红前未单列。修复后三载体形齐 Chrome 录形，钉绿。

## 验证

- **lib 终态 4608P/11F**＝恰 HEAD 既红名册（7 bridge：npo_s37/r138/iframe-sw-brand/t54-k200-stale/r41/r2979/wc_m1_ce_clone＋4 pipeline：dirty_rect/fixed_positioned/inline quirks 600/608，全他流域）＝k198 新红清零、零回归。18 红中 7 枚 k198 新红全清：fs_br（根因修复）＋6 尾分号钉更新（T50/T50fix/T51/T54/T55 41 字段机械验证全部纯尾分号形 0 非分号差异＋kd 8 形同验证）。
- **domparsing v5（bin dd3473e8）1441P/104F/1T**：ΔP+4=ΔF−4 恰 style_attribute_html 4 面；T=1 为 stream-html-custom-element-sanitizer（非 k198 域，T 锚与 before 恒等）。日志 `/tmp/k198-domparsing-v5.log`。
- **web-components v5**：F2P=27（CSSStyleDeclaration 26＋attribute-changed 1）／P2F=0（v4 判读；v5 复核见 master.md 行）。日志 `/tmp/k198-webcomponents-v5.log`。
- **dom 腿维持 v4 after 判读**（核验席：display 臂爆炸半径＝display+important cssText 读面，dom 语料零命中；raw face 仅编辑引擎读回，dom 语料零暴露）：Timeout −2 页（EventListener-invoke-legacy＋Event-dispatch-on-disabled 解锁，后者 solo 双抽稳定）、真实 +6 Pass、+1 新达深层红挂账（Real clicks disabled 门）。Range +42＝census 噪声不计。日志 `/tmp/k198-dom-after.log`。
- fmt：全树 `cargo fmt --all -- --check` 零 diff。
