# 刀k468 席位契约（wptfyi-dom · xml suite F 族收刀）

- 席位：xml suite 认领席（k464 侦察席，前轮注册 xml suite 并收首跑基线 P=16 F=38 T=1）
- 认领域：**crates/engine/src/js_dom_shim/part02.js 的 114' XML face 域（_zwXmlWf114/_zwXmlNorm114/parseFromString 门口，约 8373–8900 区）**
- 刀面：六 hunk（res 初始化 attlists/attlistInj＋_subset ATTLIST 提取臂＋XML 声明 version 严格校验＋开标签缺省注入收集＋Norm 注入拼装＋parseFromString BOM/EOL 前置归一）——收 xml suite 四族 35F（ATTLIST 23F＋BOM 5F＋prolog version 4F＋EOL 3F）
- 不收：xml-innerHTML-unpaired-surrogate 2F（innerHTML XML 分支另一刀位，另案）；onreadystatechange-crash-on-stop.xhtml T=1（stop 语义域挂账）
- 波及面静态论证：语料 20 xml-mime 页零 \r 断言；ATTLIST 仅目标页 attlist-defaults.html；`<?xml version=` 全语料 583×1.0＋2×1.1＋1.2/1.7 期望接受＝/^1\.[0-9]+$/ 吻合
- **同文件兄弟字节**：part02.js 另有兄弟席 刀k460s3 字节（6000–6110 区，ownerDocument 域锚）未提交——与本刀 hunk 域不相交；落库时按 knife 协议走精确补丁/临时索引，不 pathspec 提交
- 验收链：/tmp/k468-chain.sh（systemd unit k468-chain）＝等 k467 电池 marker→quiet 门→build release→冻结 /tmp/k468-bin-cur（md5 记 progress）→solo1 testharness-xml（绝对判定 vs evidence/xml-suite/first-run.log 基线，GONE-F 应=38）→solo2 testharness DOMParser 域（波及回归，NEW-F 逐条归因：XML mime 解析面→k468、ownerDocument 面→k460s3）→/tmp/k468-judge-out.txt＋/tmp/k468-chain-done.marker
- 回执唯一出口：/tmp/k468-judge-out.txt + /tmp/k468-chain-done.marker 双门
- 落库等 judge 零回归后走精确补丁提交（guard PASS 先行）
