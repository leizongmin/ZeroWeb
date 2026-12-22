---
date: 2026-12-22
modules: tests/wpt-runner, scripts
---

# A/B 电池冻结 bin 的 cp 必须幂等守卫（ETXTBSY）

## 问题

电池脚本发射段把 `target/release/zero-wpt-runner` cp 到 `evidence/*/freeze/` 作为跑腿执行件。同一 unit 被外部重启（接管重跑/`systemctl --user restart`）后，新实例从脚本头执行到 cp 段时，**上一实例的腿正以该冻结 bin 为可执行文件在跑**——`cp` 报 `Text file busy (ETXTBSY)`，脚本 `ABORT freeze-A` 退出，留下误导性的「bin 消失」表象（实际 bin 完好，12:48 ABORT freeze-A 实证：`ls`/`md5sum` 均正常，手工复现 cp 才显影 ETXTBSY）。

## 根因

Linux 对**正在执行的可执行文件**拒绝打开写（ETXTBSY），`cp` 覆盖即写打开。电池腿生命周期远长于发射段，重发/接管场景必然撞窗口。

## 解决

冻结 cp 改幂等守卫：目标已存在且 md5 与源一致则跳过 cp，不一致才 ABORT（corrupt），缺失才 cp：

```bash
if [ -e "$EV/freeze/bin-armA-$BIN_A" ]; then
  [ "$(md5sum "$EV/freeze/bin-armA-$BIN_A" | cut -c1-8)" = "$BIN_A" ] || { LOG 'ABORT freeze-A-corrupt'; exit 6; }
else
  cp "$WT_A/$RUNNER" "$EV/freeze/bin-armA-$BIN_A" || { LOG 'ABORT freeze-A'; exit 6; }
fi
```

顺带收益：重发不再覆盖冻结件＝窗内已冻结 bin 永不被置换（判读字节绑定更硬）。

## 避免方式

凡「发射段向固定路径写会被本链自身消费的执行件」的模式，一律带 `[ -e ]`＋内容校验的幂等守卫；ABORT 文案写清撞型（ETXTBSY＝前腿在跑）而非笼统 cp 失败。
