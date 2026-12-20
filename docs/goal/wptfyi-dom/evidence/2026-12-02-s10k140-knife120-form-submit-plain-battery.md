# s10k140 · 刀120 判读：plain 世界 form.submit() 提交管线（ElementInternals-setFormValue 52F 收口）

**日期**：2026-12-02（429 中断轮收养——上轮 session `c1ba0156` 于 01:55 CST 429 阵亡，刀面/钉/发射与 A/B 双腿已其在飞完成，本轮收养完成判读＋残红归因＋门禁＋收账；无兄弟执行体在飞，ps/cwd 全 clone 核对后收养）

## 刀面（4 文件 +258/−5）

- `part01.js` +26：`__zw_reload_iframe` plain 帧回落——轻量解析节点（无 sel/handle，diag 实证 proto=HTMLElement）按元素印章合成 key（`__zwPlainKey120`，`::p` 域不入宿主注册表）；本地 getAttribute 反射读 src；contentWindow/contentDocument 读面桥（`__zwNestedEntry` 印，与 S7 静态扫描同键）。
- `part02.js` +13：multipart/form-data disposition escape 步——CRLF→%0D%0A／孤立 CR→%0D／孤立 LF→%0A（三者可区分）＋`"`→%22 防头注入（spec multipart-form-data-encoding-algorithm）。
- `part03.js` +220：`_zwFormSubmitPlain120`——spec form submission algorithm submit() 通道（跳过步 5：无校验/无 submit 事件/无 submitter）：construct-entry-list（FACE internals 臂：string/File+filename 覆盖/FormData 展开且 name 属性被忽略/null 清除/无 name 不贡献/disabled 不贡献；常规控件臂：checkbox/radio checked 面/按钮一律不贡献/textarea wrapping/SELECT value）→ formdata 事件（entry list 与事件 FormData 共享 `_p` 存储）→ cannot-navigate（form.remove() 中止）→ dialog 分支（FIXME k121 dialog close 通道）→ action/enctype（GET query 整体替换/POST body 三 enctype/multipart 走 `_zwMultipart` 字节面）→ target 命名帧解析（qSA iframe name 匹配→`__zw_reload_iframe` plain 臂；未命中挂账 FIXME k121 顶层导航）。FORM plain 工厂 own property 装 `submit`（k117d elements/length/reset 同点）。
- `js_dom_bridge_tests.rs` +4＋新钉 `part206_s10k140_form_submit_plain_pins.rs`（171 行）：方法存在＋FACE 条目七相＋USV scrub＋submit 事件跳过＋constructing flag 重入短路。钉注含选择器缺陷定谳记录（HEAD 上 document qS/qSA 组合链遍历缺陷归 k121 刀面，此处不钉）。

## 字节绑定

- 刀臂 bin `/tmp/k120-rel.bin` md5 `ddbb5de131b86c8c0ff055e3a921daa7`：内嵌当前 part01（md5 `c76f0dd4c8cd`）/part02（`e75b63d30eec`）/part03（`bd4bf73cc633`）head/mid/tail 4096B 切片全部命中（python 原始字节计数；grep 对 132MB bin 静默失效勿用）；`_k119SvgNsEl` ×5 在（post-k119 面）；k120 特征 `__zwPlainKey120` ×2。
- 基线 bin `/tmp/k119-rel-b0.bin` md5 `146de24e663fd652be434d353a8b5982`＝**刀119 验收 bin**（post-k119 无刀120 面；k120 特征 ×0）——A/B 基线正确。

## wc release 电池判读（双腿 testharness-web-components）

- 基线（b0）P=17591 F=714 T=10；刀臂（k）P=17747 F=662 T=10。
- F∪T 多重集 comm（LC_ALL=C awk）：only-in-base=**52 行全落 `custom-elements/form-associated/ElementInternals-setFormValue.html`**（刀效应恰 −ΔF）；only-in-knife=**0＝REG=0**。
- T 集双侧恒等（10 页同集，ElementInternals-submit-behavior/-dialog 两页仍整页 T）。
- ΔP +156 分离记账：+52＝真翻转（恰 −ΔF）＋+104＝gethtml.html 截断揭示（已知噪声页，非刀效应）；零探针页污染（zz-k120 计数双侧 0）。

## 目标页终态与残红归因

- 目标页 1P/52F → **53P/2F**；release solo 三抽（test-guard 包裹 frozen bin）F 集恒等＝确定性失败非抖动（debug profile solo 三抽 F 集互斥＝已知 debug 慢 50× 页预算截断抽签伪象，不作判读口径）。
- 残红两条（`Single value - Non-empty name exists`／`Null value should submit nothing`）got 完全相同＝上一子测（empty-name）URL `?name-pd1=value-pd1&name-pd2=value-pd2`。
- **根因（探针五轮插桩定谳）＝trap/plain 世界分配缺陷（预存在，k121 域）**：全量插桩副本 zz-k120c-full（已删）精确复现 53P/2F 同集。序列证据——①第 3 次 innerHTML 擦除后 `$('form')` 返回的 form **无 own submit**（submitOwned=false，fm2/fm5 均 true）→ submit 走原型/trap 臂，plain 刀面不接客；②该 form `childNodes` 服务**上一轮解析的陈旧子树**（fm7 kids=INPUT,MY-CONTROL,INPUT 恰 #2 形，#3 本应 INPUT+3×MY-CONTROL）→ trap submit 条目表=pd1+pd2（formdata 捕获实证）→ 计算出 #2 的 URL；③同轮 iframe `__zwSelector` 真值（sel=S，#1/#2 帧均 sel=-）→ reload 走 sel-key 路径跳过 plain 印章（keyNow=- entryNow=-）→ 读侧经 selector 桥回陈旧 entry。④wrapper 安装验证：fm7 `ext=true` 非冻结但 `fm.submit=` 静默不生效（原型 getter-only 形）＝世界分配错位的旁证。
- 即：残红非刀面缺陷，是 **parser 管线对含自定义元素/多控件的 form 子树分配了 trap 世界**（触发条件与 accept-charset/my-control 命名形态相关，未细究），trap 桥的子链与 submit 臂共享 stale 表。与钉注「document qS/qSA 组合链遍历缺陷归 k121」同族。挂账 k121。

## 门禁

- 钉测 `js_dom_bridge::tests::form_submit_plain_face_k120` 1 passed（test-guard 包裹）。
- 全 js_dom_bridge 面：1760P/4F——**4F 为 HEAD 预存**（checkout HEAD 对照同 4F/1759P 恒等：`test_event_proto_methods_native_overlay_r138`／`test_style_proxy_invalid_value_rejected_t54`／`test_treewalker_api_surface_r41`／`test_window_dialog_methods_r2979`；WIP 面 1760P=1759+钉测恰等）。
- `cargo fmt --all -- --check` rc=0；`cargo clippy -p zero-engine --all-targets -- -D warnings` rc=0（test-guard 包裹）。
- 诊断探针页 zz-k120b-probe.html／zz-k120c-full.html 判读后已删（gitignored 语料）。

## census

s10k120 权威 82,257P 基 + 各刀收账（至刀119 收编块 82,838P）＋52＝**82,890P**，距 DC-3 校准线 ≥94,093 余 11,203。
