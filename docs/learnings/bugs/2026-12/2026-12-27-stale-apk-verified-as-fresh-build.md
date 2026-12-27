---
date: 2026-12-27
modules: apps/android-browser, scripts/android
---

# 旧 APK 被当新包验证——构建尾部输出与退出码必须显式核验

## 问题

Android 滚动修复（Kotlin 侧 scrollPage 异步化改造）引入了 `lastPreviewUpdateMs` 重复声明——`compileArm64DebugKotlin` 编译失败。但构建脚本尾部输出是 `32 actionable tasks: 2 executed, 25 up-to-date`，形似正常进度；后续多轮「构建→安装→真机验证」全部把**旧 APK 当新包**反复验证，制造了「修复无效」「真机又复现」的连环假象（ANR 修复实际从未上过设备），直到排查其它的过程中发现 Kotlin 编译失败才揭穿。

## 根因

1. Kotlin 重复声明 → 编译失败（真因）。
2. 构建脚本以管道尾部截断输出（`Select-Object -Last 2`），FAILURE 行被吞；验证只看「是否打印了 APK 路径」而不看**退出码**与**产物时间戳**。
3. `install -r` 对旧包同样返回 `Success`——安装成功 ≠ 安装的是新产物。

## 解决

- 删除重复声明，编译恢复。
- 建立构建后的产物核验动作：APK `LastWriteTime` 必须晚于构建起点，`$LASTEXITCODE` 必须 = 0，并 grep 构建日志中的 `FAILURE|error`；三者齐备才进入安装与真机验证。

```powershell
$apk = Get-Item $apkPath
if ($apk.LastWriteTime -lt $buildStart) { throw "APK 未更新（构建失败？）" }
```

## 避免方式

- 任何「构建→部署→验证」链，部署前必须断言产物 mtime 已刷新与构建退出码为 0；尾部输出只能当参考不能当结论。
- Kotlin/Rust 多轮修改后，先跑一次增量编译（`compile*DebugKotlin`/`cargo check`）确认语法，再做完整打包——语法错误要在最快反馈环暴露。
- 真机「修复无效」的投诉，先核对设备上包的版本/时间戳与修复提交的对应关系，再怀疑修复本身。
