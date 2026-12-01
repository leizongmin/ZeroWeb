# s10k137 · 刀118 电池收账：throw-on-dynamic-markup-insertion counter 面＋3-arg open 导航＋frameElement

- 刀体：commit `5ba6886f5`（发射时号 `de8d3a04f`，push 前 pull --rebase 并入上游刀115/k209 两 commit 重放重写号，两 shim 文件 blob 恒等——part03 write/open/close counter 门＋write 解析产物同步构造走查＋3-arg open 导航臂；part01 顶层 frameElement null getter；电池判读域＝发射时树，同窗上游刀115（GlobalEventHandlers on* 面）/k209（aspect-ratio）为兄弟席各自收账域，hunk 域与本刀不相交）。
- 终形 bin：`/tmp/k118-arm.bin` md5 `6367c1c3dc352fe2072cc3d3fc03ee89`（发射器内嵌 md5＋HEAD `de8d3a04f`＝发射时号＋特征字节 `_zwThrowOnDynK118`×7 三重断言）；对照 bin `/tmp/k117state-arm.bin` md5 `8eece6607ba0d5d37d35ff426555083c`（发射时 HEAD~1 两 shim 文件 checkout 重建，树回滚后 `git status` 零残留）。

## 刀面四件

1. **write 同步构造**（part03 R5001 face）：iframe 浏览上下文文档（`__r115SetWin` 印）写入体解析产物，hyphen tag 命中本 doc realm registry（`doc._zwCERegistry`＝part01 R365 落槽）即 `_ceRunCtor`（ctor 体＋R3274 observed attr 初始派发），counter 置位窗＝走查全程 try/finally；快照先行递归，已升级章门防重放；DOMParser/parseHTMLUnsafe 零触碰。
2. **counter 门**：置位窗内本 doc open(<2 string 参)/close/write/writeln 抛 InvalidStateError；write 门先于解析（Must not insert new content 断言面）；单参 `open('text/html')` 在门内、3-arg 走导航例外（语料对照案双向覆盖）。
3. **3-arg open 导航臂**：iframe 文档 `open(url,name,feat)` 异步导航——相对 URL 以 `doc._zwURL` 为基（about: 排除落主窗 location＝srcdoc base 继承），fetch 正文清空 `_tree` 重写入，face W 通道执行导航页 script（parent.postMessage→主页 onmessage＝navigation-destination 断言面）；corpus 全查唯一 3-arg 案（usvstring-reflection）在主文档 part06 面不经此处零触碰。
4. **frameElement**（part01）：顶层恒 null getter——counter-reactions 助手 `return {frameElement, ...}` 裸引用此前 ReferenceError 整页全灭的隐藏第二根因（solo 首跑暴露后补刀）。

## 验证链

| 页 | 基线（k117h6） | k118 |
|---|---|---|
| zz-k118-probe 探针五观测点 | executed=false／exc=none／msg=TIMEOUT | executed=true＋protoOk=true／四 API InvalidStateError＋isWDOM=true＋inserted=no／msg=didNavigate（判读后已删） |
| counter-construct | 11F | **11P/0F** |
| counter-reactions | 11F | **11P/0F** |

## 电池 v3 判读（13:24–13:49Z 十腿，guard per-proc-mem 4/total-mem 8；对照批 13:56–14:11Z k117state bin 三腿）

| 腿 | k117i 锚 | k118 | 判读 |
|---|---|---|---|
| solo×2（counter 两页） | 11F×2 | 11P×2 | F2P 满收 |
| domparsing | 118F | 117F/1T | **F∪T 集 118 行字节恒等**（comm 双向空）——计数形差＝行型分布，非漂移 |
| dom | 8F/4T | 8F/3T | F=8 恒等；T 4→3＝interface-objects wobble 本轮缺席（~13% 基线）；T 页 Range-mutations ×2（已知噪声族）＋cross-origin-named-access（双 bin solo A/B 同 T＝既有环境挂起） |
| quirks | 35F | 35F | 恒等 |
| wc | 734F | 714F/12T | **FIXED=24/REG=0**，见下 |
| domxpath | 1F | 0F/1T | xml_xpath_runner 整页 T 双 bin 同形（A/B solo 实证）；行数形差＝挂起位置 wobble |
| tt | 33F | 15F/18T | **F∪T 集 33 行字节恒等**（comm 双向空） |
| san | 5F | 5F | 恒等 |
| reftest | 521/521＋204/204 | 725 跑/✗=0 | 恒等（725=521+204 同集） |
| engine lib | 4485P/4F | 4485P/4F | r138/t54/r41/r2979 既有四红签名恒等（k117i 同 4F 实证） |

**wc FIXED=24 分解（k118 vs k117state bin，F∪T 多重集 comm，probe 双侧对称剔除 `zz-k11`）**：counter-construct 11＋counter-reactions 11＋**parser-uses-registry-of-owner-document 2**（`document.write()/writeln() must not instantiate a custom element without a defined insertion point`——刀面 A 走查的域外增益：write 解析产物升级使 executed 断言翻真）。**REG=0：only-in-k118 集空**（字节级零回归）。

**ΔP 对账（wc raw P 17731→17580＝−151）**：+24＝FIXED 双射（22 counter＋2 parser-registry）−175＝shadow-dom/declarative/gethtml.html 截断抖动（既有噪声族，k117i 轮同页 −154）；`−ΔF(+24)＝ΔP_fix(+24)` 精确闭合。

**嫌疑 T 页五案定谳（双 bin solo A/B 同形＝既有挂起面非 REG）**：parser-uses-constructed-element／parser-custom-element-in-foreign-content（整页 T 零 partial）／upgrade-custom-element-error-event（2P+T 同 partial 行）／stream-html-custom-element-sanitizer（2P/1F+T 同行）／xml_xpath_runner（整页 T）。

## census

s10k136 权威 **82,835P** ＋24（wc F2P 净翻面，FIXED 双射）→ **82,859P，距 DC-3 校准线 ≥94,093 余 11,234**（k111 `2f969bef0` +1198P 腿口径仍未并入待其收账）。

## 挂账

- custom-elements/parser 整页 T 两案（parser-uses-constructed-element／parser-custom-element-in-foreign-content）＝既有挂起根因独立刀（非本刀域——k117state 同形）。
- interface-objects wobble runner 终态补形（phase 3＋pending 0＋tests==results 补 terminal 臂）；本 battery 轮该页 wobble 缺席。
- :defined gCS 通道（per-element state flag IPC，残 15F）；iframe plain-world getComputedStyle；iframe realm 升级路由；k111 +1198P 并账；DC-3 ≥94,093 全量对账验收。
- iframe 子窗 `frameElement` 元素指向面（本刀只落顶层 null）。
