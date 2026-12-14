# 刀k392b VERDICT — sanitizer-custom-elements-is parseHTML 臂栈溢出双修（k93 壳防环＋graft docEl own attr 族）（2026-12-15 01:1x）

## 根因定谳链（栈轨迹实证）
CE-is 页 6 脸全「Maximum call stack size exceeded」（element=html 特定，body/div Pass）：
1. 逐差探针五连（stack1/2/3/4/5）全过——排除了 parseHTML 本体/CE 定义/setHTML 前置/升级前置的单因子；
2. 语料页改版全行 wrap（zz-ceis2）定位炸行＝`parsed_element.hasAttribute("is")`，栈轨迹 `wrapperK129.hasAttribute` 拼接体 226395↔228013 无限互调；
3. probe6/7 原型链定证：parseHTML docEl **own hasAttribute/getAttribute 双缺席**（body mock own-has=true＝body/div 特定性），链上唯一 own 实现＝Element.prototype 的 **k93 最短重载壳**（`_zwK93Arity`，228139 函数体）；
4. 环机制：k93 装壳捕获的 `old`＝`_defOp` 路由 fn（bin 226390≈_defOp 定义/226395≈apply 行）→ 调用链 docEl.hasAttribute→壳→old.apply=路由→路由 `_f=this.hasAttribute` 原型链重解析撞回壳（壳无 route 标记）→壳→路由互调无限。

## 刀面（+2 文件）
1. **part16-interface-proto.js k93 壳继承路由标记**（防环崩溃）：`old.__zwK80Route===true → fn.__zwK80Route=true`——转发器撞壳判 route 短路 throw 不再 apply 成环；90-D 先例同构（part18:1032 壳继承形）。
2. **part03.js k389 graft docEl 补 own hasAttribute/getAttribute**（CE-is 行为面翻绿）：直读 graft htmlAttrs 表，R292 detHtml 站同构（docEl.getAttribute own 形先例 125085）；序列化/查询机器走 attributes getter 视图不受影响。

## 判读绑定
- B bin `cbcd267415f40a3b6a5303cea400718b`：chain 头部 echo＝发射时盘上值＝**完跑后 HEAD 43dbbc5f7 重建 md5 恒等**（决定性正证：电池域≡当前落库字节）；HEAD 35cacc04a 起跑（k394 落库后被同 clone rebase 并入，字节恒等未改写）。
- A 臂＝k392 committed 干净腿（k392-san.log 3340P/61F/T6 等）。
- 电池链 /tmp/k392b-battery.sh pid 2510892 detached，00:50:16→01:05:58 san→dp→tt guarded。
- judge /tmp/k392b-judge.sh（md5 2e2c3cb1）。

## 结果
| 腿 | A（k392 committed） | B（k392b bin） | 判定 |
|---|---|---|---|
| san | 3340P/61F/T6 | **3347P/44F/T6** | GONE-F=18 全归因（见下）、NEW-F=**0**、ΔP 闭合零残差 |
| dp | 3296P/171F/T2 | 3296P/171F/T2 | **cmp 空＝逐位恒等** |
| tt | 2963P/19F/T71 | 2963P/19F/T71 | **cmp 空＝逐位恒等** |

- GONE-F 18 分解：**CE-is 6 脸**（本刀②graft own 族直翻）；**javascript-url 1 脸**（「javascript: URLs preserved in unsafe methods when javascriptURLs is true」＝[*|href] any-ns selector 兜底断言——归属**兄弟席刀k394** `4eae17ab1` selector [*|attr] any-ns 三臂，其 commit message 自证「k392 composite 残差清账」；非本刀域）；**zz-k393-probe 10 设计恒 F**（兄弟席探针页已从语料扫出，非行为运动）。
- ΔP 闭合：3340＋6（CE-is）＋1（jsurl）＝3347，零残差；T 6=6 恒等。
- CE-is solo 复验（HEAD 字节）：**32P/0F**（26P+6F 算术闭合，k392b-ceis-solo.log）。
- 壳防环面（k93 表 78 签名全集）零回归：dp/tt 逐位恒等＋san NEW-F=0＋sanitizer-parseHTML solo 49P/0F（k389 graft 消费者）。

## 计分
san 语料 +7P/−7F 实域（61−10 zz＝51→44；raw 44 含 zz 移除效应已对账）；本刀贡献 +6P/−6F（CE-is 6F 全簇），jsurl 1F 归 k394；计分 sanitizer-api 6。

## 挂账承接
- san 残簇余：AAA 12F（挂档）、tree-construction 6F（k393 兄弟席在飞）、quirks-mode 5F（fragment 解析 quirks 继承——解析器域）、custom-element-reactions 4F、dup-html-body 4F、script-tokenizer/processing-instructions 各 3F、sethtml-with-declarative-shadow-root 2F、散 1F×6、svg-animate 1F、stream-* 577F。
- `[*|href]` selector 缺口已由 k394 收账（本 VERDICT 记账其增益归属）。
