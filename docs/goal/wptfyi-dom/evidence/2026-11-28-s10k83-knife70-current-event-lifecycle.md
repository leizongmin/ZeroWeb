# s10k83 · 刀70 · events current-event 生命周期（2026-11-28）

- commit：`44f1a4f32`〔rebase 重放号变，原 `d94c992cb`，四 blob 恒等〕（4 files, +180/−7：part01 +35 / part03 +30 / part05 +107 / part06 +15）
- bin 绑定：`fd5ab3abcbe6`（发射断言＋链尾恒等，log `/tmp/s10k83-chain83.log`）
- 目标簇：Event-dispatch-throwing-multiple-globals 2F ＋
  event-global-is-still-set-when-reporting-exception-onerror 1F ＋
  event-global-is-still-set-when-coercing-beforeunload-result 1F

## 判读（chain83 四腿）

| 腿 | 结果 | 对锚 |
|---|---|---|
| san | 773 Pass / 5 Fail | 恒 |
| dom | 失败行 26→22（Fail 12＋Timeout 10） | multiset REMOVED 恰 4，ADDED 0 |
| tt | 2290 Pass / 14 Fail / 18 Timeout | Pass sorted md5 `3f6d0b180a89a8ed3b034ff4c0be19bb` 恒 |
| ref | Layout 521/521＋Text 204/204 | 恒 |

REMOVED 恰 4：
1. `/dom/events/Event-dispatch-throwing-multiple-globals.html`（两行）
2. `/dom/events/event-global-is-still-set-when-coercing-beforeunload-result.html`
3. `/dom/events/event-global-is-still-set-when-reporting-exception-onerror.html`

solo 回归：dom/events 全目录 600 Pass / 7 Fail（7 项均既有）。

## 修复面（六处）

1. **part03 21262 SELF 修正**：`_dispatchWithBubble` 入口 20780-20781 已把主槽
   set 成本 event，R33 区 prevEvent 原样读 `globalThis.event` 得 SELF，
   R372 per-realm 臂恢复时等于没恢复。改取 `_prevGlobalEvent`（真外层）。
2. **part05 20818 prototype.dispatchEvent**：进入挂 `event._zwOuterEvent`，
   fn/handleEvent 两 listener 臂加 R372 in-flight 判定（印记/`__zwRealmOf`
   反查非本 realm → 主槽恢复外层），finally 配对复原＋尾部 delete。
3. **part05 R356 iframe win dispatchEvent（7035）**：`_zwOuterEvent` 挂载；
   frame 槽非空不覆盖（案4 report 嵌套期一级槽保持）；印记门控主槽恢复
   （臂进快照 `_r70GPrev`）；beforeunload 返回值 coerce。
4. **part06 onerror adapter**：`_zwRealmWin` 印记转发＋`__zwRealmOf` 入表。
5. **part01 R206 exportSuffix**：隐式赋值臂导出带 typeof 守卫＋win 印记＋
   `__zwRealmOf` 入表（C1+C2）。
6. **part01 `__zw_reload_iframe`**：导航前对旧 win fire beforeunload（G）＋
   part03 load 特例（D，21451/21479 双点）。

## 排查要点（复用价值）

- window dispatchEvent 真入口是 `_zwEtRoute`→`_zwWinDispatchEvent`（part06），
  prototype.dispatchEvent（part05 20818）只服务非 window target——两层都要修。
- **桩必须先建 `globalThis.__zzProbeLog`**：桩体 `if (__zzProbeLog)` 门控在
  探针页未建数组时全静默，易误判「代码没执行」（本轮浪费多轮）。
- include_str! 嵌入的 .js 改动 cargo fingerprint 不总触发——`touch
  crates/engine/src/lib.rs` 强制重编，`Finished 0.32s cached` 即未生效。
- R356 frame 槽语义：无条件 set 但**非空不覆盖**——report 嵌套在一级
  dispatch 的 per-realm 窗口内时一级槽保持（案4 `eventDuringSecondOnError
  === myEvent` 断言）。

## 挂账（不在本刀）

- Document-URL redirect（net 层 redirect.py）
- remove-and-adopt-thcrash（window.open）
- MO-document 2F（架构域）；events 跨 realm 残余＋nodes 残余（架构域）
- T 10 超时簇

census：84,739 → **84,743**（+4），距 DC-3 线 94,093 差 **9,350**。
