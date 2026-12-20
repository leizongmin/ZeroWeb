---
date: 2026-12-19
modules: build-gates, zero-wpt-runner
---

# rust-lld unknown relocation 瞬态读族——盘上静态扫描全绿与链接期坏字节并存，cargo clean -p 通杀两族

## 问题描述

刀k442c 电池 r1（2026-12-19）两度 BUILD-FAIL：round1 `libzero_net-*.rlib`、round2 `target/debug/build/fontdue/5ab26c64a1b41f82/out/libfontdue-*.rlib` 成员 cgu.1.rcgu.o `(.debug_info+0x8825): unknown relocation (56586)`。round2 后对同一路径 rlib 做全库静态扫描（1241 个归档）**零命中**：cgu.1 成员 614 节全界内、237 个 rela 节 r_type 全在 x86-64 合法域（max=10）、节表完好——链接期读到的坏字节在盘上不可复现。第三度发射前 `cargo clean -p fontdue` 强制重写后链接持续绿（A/B 双臂构建 rc=0）。

## 根因分析

1. **rust-lld 链接失败有两族损坏签名**：持久节表越界族（k433b tiny-skia-path，`sh_offset+sh_size > 文件大小`，盘上可复现）与瞬态读/陈旧页缓存族（本案，坏字节只在读取窗出现，WSL2 vhd 高发）。「静态扫描没命中」不能否定链接期失败——扫描结论只证「此刻盘上无持久损坏」。
2. **惰性加载窗随 codegen 漂移**：A 臂（净 HEAD）链接读同 rlib 成功、B 臂（补丁改一个 JS 字符串常量）失败——成员仅在引用符号命中时解析，嵌入字节变化即可翻动懒加载窗，使瞬态读只在某一臂暴露。
3. **扫描器错位自伤**：AR 成员头解析错位时会把代码 ASCII 当 ELF 头（off/size 解码成 "rust" 等文本值，产生 4.6MB 假阳海）；SHT_NOBITS（.bss）的 sh_offset 合法超文件尾，不排除会把健康成员误报越界。

## 解决方案与避免方式

- 两族通杀处置：`cargo clean -p <包名>` 强制重写（删 build-out＋deps 全部产物），重写即新字节，预飞行构建 rc=0 收口后再发射电池。禁全量 clean。
- 扫描器定位为**库存清点不作否证**：严格 AR 走法＝60 字节成员头 fmag 必须是 `` `\n ``（0x60 0x0A），size 字段须纯数字，任一失配即 WALK-DESYNC 停走（不猜进）；成员数据以 `\x7fELF` 开头才解析 ELF64 节表，越界判定 `sh_offset+sh_size > 成员大小` 且 **sh_type==8 (SHT_NOBITS) 排除**；unknown relocation 族加 `.rela`（SHT_RELA, entsz==24）节 r_type 校验（x86-64 合法域 0..=43）。
- 报告分辨率分级：静态命中＝持久族；链接失败＋扫描全绿＝瞬态族（处置相同，归因不同——瞬态族记「读取路径坏字节」，勿徒劳修文件内容）。
- 无人值守构建一律直捕 rc＋全量日志（与 k433b 判例同款纪律）；电池发射前对已知脆弱包可做预飞行链接验证，避免 B 臂烧完 A 腿 30 分钟才炸构建。
