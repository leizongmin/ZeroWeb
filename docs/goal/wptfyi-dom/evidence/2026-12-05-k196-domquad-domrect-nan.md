# 刀196 · DOMQuad 引擎级实现＋DOMRect NaN-safe 构造/派生面——geometry 617F→527F 零迁移＋djcr T2 收口（s10k196）

日期：2026-12-05。上一执行体（s10k195 同 session）在 429 限流中断前已完成刀面编写＋pre/post geometry solo 对照＋电池发射（launch 00:24:29Z pid 1274242，EXIT=0 完成形 00:35:30Z）；本执行体收养 WIP 完成判读、落库。刀面仅 JS shim 两文件，无 Rust 变更。

## 刀面（未提交 WIP md5 冻结＝判读域）

- `crates/engine/src/js_dom_shim/part01.js`（+16/−10，md5 `e44d147b2d0c88b2f1d96282634af025`）：
  - DOMRectReadOnly/DOMRect 构造器 `+x || 0` → R56 同款 `== null` 门（undefined/null 缺省 0，其余 `+x` 原样转换）——旧式把 NaN/±Infinity 入参吞成 0，违反 unrestricted double 透传。
  - `_zwDomRectProto` 派生属性改 NaN-safe min/max（spec geometry-1 §3.2：top/left 取 y/y+height、x/x+width 极值，width/height 为负即翻角）——旧简式 `this.y`/`this.x` 在 height=NaN 时漏染 NaN；toJSON 改委托四派生 getter（单一事实源）。
- `crates/engine/src/js_dom_shim/part05.js`（+65，md5 `38d00f23949cbe67870ac81adfaf0d37`）：DOMQuad 引擎级实现（geometry-1 §5）——
  - 入参字典转换 `_zwQuadDict`：undefined/null 空字典、非 object（number/NaN）TypeError（DOMQuad-001 testConstructor1-4/15 判官形）、平台对象鸭子读成员；
  - `_zwQuadPoint`：x/y/z=0、w=1 缺省，`== null` 门 NaN/±Infinity 原样保留；
  - p1-p4 [SameObject] readonly accessor（内部 `_p1.._p4` 可变）；fromRect 四角（x+w/y+h 算术负尺寸自然翻角）；fromQuad 复用 ctor 字典臂；getBounds spec 四角 min/max（NaN 随传：单点 NaN 只染本轴、−∞+∞ 角点算术自然产 NaN——DOMQuad-nan 判官形）；
  - toJSON [Default]（WebIDL §3.7.7.1.1）：p1-p4 按接口引用原样入果——djcr T2 断言 `json.p1` 原型＝DOMPoint.prototype 即此形；
  - `globalThis.DOMQuad = globalThis.DOMQuad || DOMQuad`——k195 `_k195GeoIfaces` 转发守卫 `typeof==='function'` 自动纳入，djcr 子窗面零新增刀面。

## 电池（/tmp/k196_battery.sh，四腿，test-guard 包裹）

| 腿 | rc | 结果 | 对锚 |
|---|---|---|---|
| webidl | 1 | P=446 F=8 | k195 剥探针锚 F=9 |
| geometry | 1 | P=300 F=527 | 本刀 pre solo 基 F=617 |
| dom | 1 | P=60,293 F=3 T=4 | k195 dom 59,762/3/4 |
| units | 0 | cargo test -p zero-wpt-runner 330 passed/0 failed/76 ignored | k195 330P 锚恒等 |

字节绑定：bin `1976ebd159817fb75e6a3f9da67ff627`（release）BEFORE/MID1/MID2/MID3/AFTER 五照会恒等，现树 `target/release/zero-wpt-runner` md5 复核同值；SRC-FREEZE part01 `e44d147b…`／part05 `38d00f23…` 与现工作树逐字节恒等（收养判读域＝提交域）。

## 判读

**webidl（F 集 comm，LC_ALL=C）**：k195 锚 11 行含 2 枚 zz 探针页（判读后已删语料）→ 剥探针 9F 基。REMOVED=3＝djcr 页唯一余 F（`Cross-realm [Default] toJSON() converts its interface attributes…`＝刀195 记法 T2，根因 Layer C DOMQuad 缺席）＋2 探针行；ADDED=0。净 F 9→8，ΔP+1=−ΔF 闭合。djcr 页整页清零（T1 k195 已翻、T2 本刀翻）。

**geometry（pre/post 页级 PF 对账）**：pre（刀前 bin solo）/post（刀后 bin solo，battery leg 同 bin）F+P 总量 827=827 双侧恒等＝零迁移；F 617→527＝**−90F 全翻面**：DOMQuad-001 33F→33P、DOMQuad-002 17F→17P、DOMQuad-nan 8F→8P（三页整页翻绿）、DOMRect-001 F10/P20→30P、DOMRect-nan 8F→8P、DOMRect-002 F13/P19→F3/P29、historical 19F→18F、spec-examples 6F→4F、structured-serialization 26F→25F；DOMMatrix 族 14 页 F/P 逐位恒等（本刀不触）。确定性双跑：solo post log 与 battery geometry leg log **md5 恒等**（`891cf896fae1019181bace41aa8e89ac`）＝独立两次执行逐字节一致。

**dom（零回归臂）**：F 3=3/T 4=4 测试级集逐键恒等（keypress-dispatch-crash／Event-dispatch-on-disabled-elements／idlharness @@unscopables 全既有挂账）；页级 Pass 多重集 census 385 页，唯一位移＝Range-mutations-replaceData 467→733＋dataChange 479→744（＋531，已知截断噪声族——k195 为低截断离群窗，k194 同族窗 60,252 vs 本轮 60,293＝+41 带内），其余 383 页计数逐位恒等。

## geometry 残池（527F 构成，首次整族落账）

- DOMMatrix 族 446F（14 页）：matrix 方法面（invert/transformPoint/flipX/rotate 等）、stringifier 78F、2DInit/Init validate-fixup 167F、newobject 30F——独立刀位（matrix 面未实现）。
- structured-serialization 25F：DOMPointReadOnly/DOMMatrix Structured Serialize clone 面。
- historical 18F、DOMPoint-002 21F＋DOMPoint-001 3F、DOMRectList 4F、spec-examples 4F、DOMRect-002 3F（readonly setter 语义＋`DOMRect.fromRect`/`DOMRectReadOnly.fromRect` 静态面）、WebKitCSSMatrix 3F、DOMMatrix invert 族 12F（含于上）。

## webidl 残池（8F）

wnp 6F（k193 定谳 realm 污染域挂账）＋DefineOwnProperty 2F——本刀零触碰。djcr 清零出池。

## census（fold 挂账轨）

k173 基 91,424 起：k176 ~133＋k177 +3＋k178 +12＋k179 +11＋k180 +8＋k181 +3＋k182 +2＋k183 +2＋k195 +1（前账）＋**本刀 +91**（geometry +90＋webidl +1）→ fold **91,690**，距 DC-3 校准线 ≥94,093＝2,403（原线 ≥99,947＝8,257）。实测轨 fold 汇总收账仍挂（k195 同款注记）。

## 残相挂账

- DOMMatrix 方法面/validate-fixup/stringifier＝geometry 残池主体，独立刀位。
- DOMRect-002 readonly setter 3F＋structured-serialization clone 25F＝独立刀位。
- wnp 6F＋DefineOwnProperty 2F＝realm 域挂账不变（k193/k195 判读）。
