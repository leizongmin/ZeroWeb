---
date: 2026-12-20
modules: engine,css-parser
---

# pull 后 bindeps artifact rlib 指纹漏判——同源码同 flags 双树行为分叉

## 问题描述

刀k470 接手重验时，englib（`cargo test -p zero-engine --lib`）在主树恒红
`srcset_sizes_parser_r5277`（MQ `(max-width: 0px) or (min-height: 0px)` 求值
false → sizes 回落 800），cp -al 克隆树（cargo clean 全量重建）恒过。两树
crates/ 源码递归 diff 为空、内嵌 shim 字节同偏移同内容、rustc flags 逐 token
相同、`--extern` 指向同名 rlib——"一切验同却行为不同"。

## 根因分析

- 该测试与 MQ4 `or` 连接词支持同在刀k462 `744d98d22` 入库（2026-12-20
  00:53）。主树 debug `zero_css_parser` rlib 的 mtime 是 2026-12-19 23:20——
  早于提交，是 pull 之前的陈旧产物。
- zero-css-parser 以 bindeps artifact 方式被消费，rlib 落在
  `target/debug/build/<hash>/out/` 而非 `deps/`；`git pull` 更新源码后 cargo
  指纹漏判该单元未重建（与跨 crate rmeta 陈旧同族），下游 unittest 二进制
  链接旧 rlib，`or` 连接词解析不被支持。
- rlib 文件名 hash（`--extern` 路径里的 metadata hash）相同不代表内容相同：
  排查时 md5 对比两树 rlib 才暴露差异（两份不同 md5、不同 inode，clone 侧
  mtime 晚 13h）。同名仅说明 metadata（名称/版本/flags）一致，源码内容不在
  其中。

## 解决方案

- 判别锚点：先对 rlib 做 `md5sum` + mtime 与最近一次触及上游源码的提交时间
  对线；`build/<hash>/out/` 布局的 artifact 单元是指纹漏判高发位。
- 处置：`touch` 上游 `src/lib.rs` 与涉事源文件后 `cargo test -p zero-engine
  --lib --no-run` 强制重建（本次 engine 链 1m26s），重建后 cargo 以新单元
  重编 css-parser 并链入，测试即过。万不得已用 `cargo clean`（分钟级）。
- 行为分叉且静态全同时，先核对二进制实际链接的各 rlib 字节一致性，再怀疑
  代码本身；同 hash 文件名不是内容同一性的证据。
