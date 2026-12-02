# 刀82 · tempo 刀㊼ per-navigation 持留态移交审计——不可复现（双字节臂）（s10k92）

日期：2026-11-29
判读域二进制：现字节 release runner md5 `8e7664f318a61974ffa45b596c68bef8`（HEAD＝2da49b71d 域，含刀81＋刀158-160）；对端字节 release runner md5 `e317a47f860e3a4219b3332b8d3d0e5e`（c9a9e4d78 全 crates checkout 重建，与今晨刀81 T 页 A 臂字节交叉恒等）

## 移交背景（对端 master.md 11-29 晚笔）

wptfyi-html 批五十一发射唯一卡点＝tempo 刀㊼ `347774e88` per-navigation 持留态：对端全页复演 10 页 subs=4,006，前 4 页满（~1,000 subs/页 × ~300s 墙＝~10× 慢）、load 5 起 setup 即崩（declared 0）；单 load 探针页 zw-cliff-onepage（slice(0,350)）6,783 subs 全速 3m44s 全 Pass——「崩崖与慢速都随 load 数走、不随 sub/case 数走＝跨 navigation 引擎态累积」移交定谳，嫌疑＝解析视图 context 激活路径持留。对端探针配方随主机重启灭失（/tmp/batch51 tmpfs 全清，B51 门哨 12h 窗至 09:46Z 一并死亡）。

## 配方重建（本流）

- 池：`tests/wpt-runner/wpt-data/editing/data/multitest.js`（`browserTests` 池）；页骨架照真实语料页（run/bold.html）：`implementation.js`＋`testsJsLibraryOnly`＋`tests.js`＋池 js＋`testharness.js/report`＋`subset-tests.js`＋`browserTests.slice(a,b).forEach(runConformanceTest)`；每页尾嵌 elapsed 探针（测试名嵌毫秒＝ground-truth-in-name 纪律）。
- 探针页：`tests/wpt-runner/wpt-data/editing/run/zz-k82-anchor.html`（slice 0-350）＋`zz-k82-p1..p10.html`（52 case/页：0-52…468-520，untracked 语料区文件）。
- 调用：单进程 `zero-wpt-runner testharness-editing-run 'zz-k82-p'`（FILTER 多页串行）；`ZW_SCRIPT_TIMEOUT_MS=3600000`（防 300s 脚本预算毁墙钟判读）；test-guard 包裹；锚页先跑保真校验。

## 锚页保真（配方正确性）

`zz-k82-anchor`：**6,784 Pass＝6,783 subs＋1 elapsed 探针，0 Fail，287,366ms**——与对端 zw-cliff-onepage 实测 **6,783 subs 逐 subs 恒等**（墙钟 287s vs 对端 224s 同量级，机态差可容）。单 load 全程无慢速无崩崖＝对端单 load 结论复现。

## 双字节臂串行判读

| 臂 | 二进制 | 结果 |
|---|---|---|
| ARM-M 现字节 | `8e7664f3…`（刀81＋刀160 在体） | 10 页串行 p1-p10＝9,069/9,005/**8,475**/9,623/9,158/9,099/9,052/10,071/10,071/12,071ms **全平坦**，6,054 Pass 0 Fail，exit 0 |
| ARM-A 对端字节 | `e317a47f…`（c9a9e4d78，对端复演同域） | 10 页串行 p1-p10＝9,678/9,588/**8,903**/10,320/10,049/9,531/9,331/11,234/10,556/12,071ms **全平坦**，零 Timeout，exit 0 |

- 全局 sub 计数达 **~10,070 ≫ 对端崩崖线 ~4,001**、load 数达 10 ≫ 对端崩点 load 5，双臂均无慢速（对端 ~30s/100subs 的 10× 形全无）无 setup 崩（declared 0 形全无）。
- solo 基线：p1 单进程 9,738ms（1,007 subs＋探针，全速）＝串行臂 p1 同速——首页即快，对端「页 1-4 即 ~10× 慢」形不出现。
- **字节双臂行为恒等**＝runner 二进制域（刀81/刀158-160 窗口）无嫌疑修复笔也无嫌疑回归笔；现象不在码域。

## 判读

移交定谳「跨 navigation 引擎态累积」**在本机现主机态不可复现**（配方保真＋双字节臂证伪）＝批五十一发射卡点**解除**：门哨重臂即自行双段验证（合成探针＋复演＋judge v2），若现象真灭将自动发射。刀㊼ `347774e88` 解析视图 context 持留嫌疑不成立（至少非当前主机态在飞机制），不入修复排期。

遗留观察（不闭案，与刀83 同窗归因）：对端全部复现证据产生于**主机重启前**；重启后 tmpfs 全清＋/etc/hosts 再生成已证一项环境回归（刀83 iframe www1 别名链失效）。不排除对端窗内的主机态因子（长开机时长资源碎片／limit 消耗类）参与其崩崖形——若对端重臂门哨后复演再揭同形，优先按主机态因子排查（对照本证据双臂基线），非引擎刀位。

## ARM-R 侧记（真实语料页形终止）

20 真实语料页一进程串行形（FILTER 首 20 页）发射 10min 后终止：零结果行产出（首页 backcolor/bold 系完整上游矩阵，delete.js 单池 3,554 行≈页权重超切片页形 60×，总耗时小时级）＋runner stdout 过管道块缓冲零可见。判：对端复演 subs=9,709/10 页≈切片页形而非原始页形，ARM-R 边际价值不足成本，终止（exit 137 自记）。教训：runner stdout 过管道块缓冲，逐页可视化须直写文件或行级 timestamper 直连。

## 工件

- 探针页 11 件：`tests/wpt-runner/wpt-data/editing/run/zz-k82-*.html`（untracked）
- 日志：/tmp/s10k92-anchor.log、/tmp/s10k92-p1-solo.log、/tmp/s10k92-serial.log（6 页首探）、/tmp/s10k92-serial10.log（ARM-M）、/tmp/s10k92-serialA.log（ARM-A）、/tmp/s10k92-corpus20.log（ARM-R 终止形）
- 时戳器：`.acceptance/dps/s10k92-timestamper.py`；发射包装：/tmp/s10k92-corpus20.sh
