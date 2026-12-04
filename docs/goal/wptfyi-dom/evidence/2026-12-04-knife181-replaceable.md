# 刀181 · window [Replaceable] set 抛脸 3F 清零（2026-12-04）

WPT `webidl/ecmascript-binding/replaceable-setter-throws-if-defineownproperty-fails.html` 3F：origin／innerWidth（accessor 形）＋event（data 形）。[Replaceable] setter 规范形＝CreateDataProperty 全 desc 覆写——own non-configurable accessor/data 上 [[DefineOwnProperty]] 必败抛 TypeError。https://webidl.spec.whatwg.org/#Replaceable

## 根因（钉即探针两轮定谳）

八键两簇：self/parent/screen/length/outerHeight 5 测已过（k139 self 真 accessor＋screen/outerHeight 等数据形 set=undefined 调用即 TypeError 的偶然面）。3F 分裂三根因：

- **origin**：k174（part06 闭包尾）已装 accessor，但 set＝`_zwK174OriginSlot = String(v)` 槽写**永不抛**——non-configurable 上「did not throw」。首轮 part01 新装 accessor 被 part06 后载覆写（死代码，二轮删除）。
- **event**：k102（part05:24082）同 slot 形——`instanceof Window` 品牌门＋`_zwK102CurEv = v` 槽写，永抛面缺失。首次钉探 dump setter 源码定位（`evSetSrc` 显形 k102 代码），穷举 grep 无其他安装点。
- **innerWidth**：part01:19104 plain data 1280——`defineProperty {configurable:false}` 后赋值静默成功（数据形 writable:true 保持）。首轮 k139 配方（CreateDataProperty 覆写转 data）翻转此键，但页面赋值转 data 后 resize 钩子写不进访问器——二轮收敛 slot 形。

## 刀形（part01 +29/-1＋part01b +1/-1＋part05 +8＋part06 +9）

仓内既定 slot 形（accessor 永久保持）＋抛脸分支：

- **part05 k102 setter**：品牌门后加 `gOPD(globalThis,'event')` 检查——`!configurable` 时**真实调** `Object.defineProperty(globalThis,'event',{value,w:true,e:true,c:true})` 让原生语义裁决抛 TypeError（native defineProperty 即 spec 实现，无需自制条件）；configurable 上落槽 k102 形不变。派发 save/restore（part01b track ×2／part05 R70/R114 十余写点）经 setter 落槽零改动。
- **part06 k174 setter**：同形分支插在 `_zwK174WinRecv(this)` 门后、`String(v)` 槽写前。k174 语料（global-object-implicit-this-value setter-throws/setter-null-undef）走品牌门/宽容面不受影响。
- **part01 innerWidth**：plain data → slot accessor（`_zwK181InnerW`，初值 1280）＋同抛脸分支＋nullish 宽容品牌门（`this !== undefined/null/globalThis` 抛——is_global「Gets on a global should not require an explicit this」；`call({})` 抛）。**part01b `__zw_user_resize` 改写槽**（宿主更新保 accessor 形；页面赋值走裁决分支也不转 data——与 k102/k174 同形收敛）。

## 钉面（part229，122 行）

装载形三键 accessor `{g,s,e:true,c:true}`＋品牌门 `get/set.call({})` 三键全 TypeError＋slot 回归（innerWidth 640 落槽回读、event sentinel 落槽/还原、origin 动态读 location→槽写回读）＋抛脸三键（event data 形 desc `{v:1,w:false,e:true,c:false}` 保持、origin/innerWidth accessor 形 desc `{g,s,e:true,c:false}` 保持）。断言形状纪律同 part226-228。

## 验证链（launcher flock pid 3120728，22:57:45–23:09:12Z）

- **钉 solo**（/tmp/k181-pin3.log）：part229 首跑即绿（4590 filtered，总面 4591）。
- **靶页 solo**（/tmp/k181-solo2.log）：**8P/0F** rc=0。
- **englib 腿**（/tmp/k181-leg-englib.log）：**4586P/5F**＝恰五预存红＋part229 入册（4586+5=4591 闭合）。
- **webidl 腿**（bin `e6d29bfc`）：423→**426P** / 19→**16F** / 0T。F 集对 k180 锚（/tmp/k181-anc-webidlF.txt）comm：**REMOVED=3**（replaceable-setter ×3）/ **ADDED=0**，ΔP+3=−ΔF 闭合；逐页 P diff 仅靶页（5→8），余 35 页逐字节恒等——k174/k102 语料零扰动实证。
- **dom 腿**（同 bin）：60,282→**60,313P** / 2F / 3T。F/T 集双恒等 comm 双向空（interface-objects wobble 同态）；ΔP+31 恰 Range 双页截断带（dataChange +25＋replaceData +6），余 384 页逐页恒等＝刀零 dom collateral。
- **bin md5 三点**：BEFORE=MID=AFTER `e6d29bfc`（solo 内联重建后三腿零漂移＝工作树字节判读，提交域 a69575b50 字节恒等）。
- fmt RC=0；拼接 shim node --check 过（34 chunks）；门禁 lei-pre-commit-guard PASS（6 文件 172 新增行零发现零提醒）。

## census

本刀 **+3**（webidl）。实测轨 fold 挂账顺延：k173 基 91,424 起，k176 ~133＋k177 +3＋k178 +12＋k179 +11＋k180 +8＋本刀 +3 并轨，下轮电池轮实测收账（放大轨账面 94,138 同延）；DC-3 结论维持 s10k161 九腿判定。

## 残面与下一步

webidl 残池 **16F/12 页**：put-forwards 2F＋default-toJSON-cross-realm 2F＋allow-resizable 2F＋lpo/DefineOwnProperty 2F（k178 V8 Proxy 不变量天花板）＋iterator-prototype-object 1F（next 品牌检查）＋window-named-properties 1F＋no-regexp-special-casing 1F＋legacy-factor-function-subclass 1F＋interface-prototype-constructor-set-receiver 1F＋global-immutable-prototype 1F＋builtin-function-properties 1F＋attributes-accessors-unique-function-objects 1F。**下一刀候选：put-forwards 2F**（k173 已落 [PutForwards] relList 面，本页残面 k164b 挂账 style 内部槽域）或 default-toJSON-cross-realm 2F。

证据日志：/tmp/k181-pin-probe.log（首轮钉探 raw）、/tmp/k181-pin-probe2.log（setter 源码 dump）、/tmp/k181-pin3.log（终形钉）、/tmp/k181-solo{,2}.log、/tmp/k181-leg-{englib,webidl,dom}.log、/tmp/k181-legs-main.log（launcher）、/tmp/k181-anc-*（锚）、/tmp/k181-shim-concat2.js（拼接语法查）。
