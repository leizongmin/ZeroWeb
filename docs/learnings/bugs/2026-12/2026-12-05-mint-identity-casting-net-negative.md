---
date: 2026-12-05
modules: engine, webview
---

# 查询返回点铸柄（刀172）净负收益回退：三层机制实证与重启条件

## 问题描述

刀172「结构路径过期串线防御」在查询返回点（shim `_zwQueryWrapIdentity` QSA 臂）为无 id parser 元素铸 `__n{n}` handle（`DomMutation::BindHandleBySelector` 入共享队列，apply 按入队时刻树态唯一解析写 NodeId 直达层），预期撬动 remove/reappend 路径页族（popover focus 页族 ~35F）。实现后定向腿（testharness-html-syntax popovers，基线 3649P/130F/5TO）两轮稳定净退化：

- 第一轮：3630P/144F/6TO（P→F 11，集中 popover-types-with-hints×7、popover-focus×3）
- 第二轮（修掉读窗口后）：3634P/140F/6TO（P→F 12，focus 域 8 个，F→P 仅 1）

整体 stash 回退（`git stash` d175 k172 WIP），回退后定向腿 3649P/130F/6TO 与基线 P/F 恒等。

## 根因分析

### 缺陷 a：FORWARD 表注册期捕获陈旧性（census v3 探针定谳）

宿主 attr 读兜底层（`__zw_get_attr_handle`/`__zw_has_attr_handle` 第三层，镜像 text/tag 的 FORWARD 锚回快照读）落地后 census 依旧 `rawByHandle=''`，而 webview 侧镜像 `__zw_selector_for_handle` 有值。分层：

- `dom_html` 快照 Arc 是**原地换代**（`sync_dom_html_bridge` 就地写内容）——注册期捕获安全（s168c 设计）。
- FORWARD 表（`publish_forward_handle_map`）是**整表换装 Arc**——注册期捕获在 publish 后永久持旧表。
- 触发放大器：`execute_script` 桥武装一次性（`dom_bridge_host_armed`，2026-10-31 回归修）——runner 探测环的换代 bump execute 不再重注册，apply→publish→无重注册窗口成立。

text/tag 两回调（`txt_sel_map`/`tag_sel_map` 注册期捕获）带同型潜伏陈旧性，仅在 publish 后恰有重注册路径（run_page_scripts/dispatch_event 逐调用注册）时被掩盖。修法：兜底读改回调体内动态读 thread_local（`sel_handle_map_snapshot()` 同线程契约）。

### 缺陷 b：mint 读窗口（apply 前锚回落空）

mint 批 apply 前（同 turn），FORWARD 表无铸柄条目 → attr 兜底 miss → *is a popover* 判 false → `showPopover: not a popover element`。popover-types-with-hints 实证：`getPopovers()` 每次 `assertState` 重新 QSA，铸柄与 `showPopover()` 同 turn，属性读全落窗口内。修法：mint 回调同步 `insert_forward_handle_binding`（原地 insert 不换装；apply 后 `merge_handle_selectors` 以 `unique_selector_for_node` 现算 sel 覆盖同 handle 条目）。sel→handle 方向（重绑源 `selector_handle_map`）不得同步插——铸柄时刻 sel 经重绑环在已变异新树重解析会自 reclaim 毒化正确绑定。

### 缺陷 c：focus 身份串线（未修，回退主因）

a+b 修复后 popover-focus/popover-focus-5 页族仍 8 个 P→F：焦点落点解析到错误节点（`popover.focus()` 落 popover 自身而非内部元素、focused element has been removed）。QSA 全量铸柄把页内所有查询换 handle 身份通道，焦点管理器/shim focus 状态机/rebind 链与 handle 直达层的交互未勘界。

## 解决方案与教训

- **净收益判据**：机制级验证全绿（census 三探针 `rawByHandle=d1`/`hasH=1`）≠ 页族收益——focus 域反退化吞掉全部收益。「读链修好了」必须以定向腿 A/B 收口，不能以探针页收口。
- **铸柄入口过宽**：查询点无法预知哪些查询需要跨变异稳定身份；全量铸柄让非 attr 域（焦点、命中测试）跟随换身份通道，行为面失控。重启条件：更窄入口（仅变异后仍存活的查询返回、或仅 popover show/hide 内部路径），且先勘界焦点身份链。
- 探针法有效：census v3 宿主真值分层（sel 直读 vs handle 读 vs webview 镜像 `__zw_selector_for_handle`）一轮区分「表没数据」与「读链断」。
- 刀173 已定谳的串线机制（docs/learnings/bugs/2026-12/2026-12-04-shim-stale-structural-selector-cross-wiring.md）不受本回退影响；防御方向需重勘界后再攻。
