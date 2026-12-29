use super::*;

include!("js_dom_bridge_tests/part01.rs");
include!("js_dom_bridge_tests/part02.rs");
include!("js_dom_bridge_tests/part03.rs");
include!("js_dom_bridge_tests/part04.rs");
include!("js_dom_bridge_tests/part05.rs");
include!("js_dom_bridge_tests/part06.rs");
include!("js_dom_bridge_tests/part07.rs");
include!("js_dom_bridge_tests/part08.rs");
include!("js_dom_bridge_tests/part09.rs");
include!("js_dom_bridge_tests/part_s_drainsim.rs");
include!("js_dom_bridge_tests/part_s_native_route.rs");
include!("js_dom_bridge_tests/part10.rs");
include!("js_dom_bridge_tests/part11.rs");
include!("js_dom_bridge_tests/part12.rs");
include!("js_dom_bridge_tests/part13.rs");
include!("js_dom_bridge_tests/part14.rs");
include!("js_dom_bridge_tests/part15.rs");
include!("js_dom_bridge_tests/part16.rs");
include!("js_dom_bridge_tests/part17.rs");
include!("js_dom_bridge_tests/part18.rs");
include!("js_dom_bridge_tests/part19.rs");
include!("js_dom_bridge_tests/part20.rs");
include!("js_dom_bridge_tests/part21.rs");
include!("js_dom_bridge_tests/part22.rs");
include!("js_dom_bridge_tests/part23.rs");
include!("js_dom_bridge_tests/part24.rs");
include!("js_dom_bridge_tests/part25.rs");
include!("js_dom_bridge_tests/part26.rs");
include!("js_dom_bridge_tests/part27.rs");
include!("js_dom_bridge_tests/part28.rs");
include!("js_dom_bridge_tests/part29.rs");
include!("js_dom_bridge_tests/part30.rs");
include!("js_dom_bridge_tests/part31.rs");
include!("js_dom_bridge_tests/part32.rs");
include!("js_dom_bridge_tests/part33.rs");
include!("js_dom_bridge_tests/part34.rs");
include!("js_dom_bridge_tests/part35.rs");
include!("js_dom_bridge_tests/part36.rs");
include!("js_dom_bridge_tests/part37.rs");
include!("js_dom_bridge_tests/part38.rs");
include!("js_dom_bridge_tests/part39.rs");
include!("js_dom_bridge_tests/part40.rs");
include!("js_dom_bridge_tests/part41.rs");
include!("js_dom_bridge_tests/part42.rs");
include!("js_dom_bridge_tests/part43.rs");
include!("js_dom_bridge_tests/part44.rs");
include!("js_dom_bridge_tests/part45.rs");
include!("js_dom_bridge_tests/part46.rs");
include!("js_dom_bridge_tests/part47.rs");
include!("js_dom_bridge_tests/part48.rs");
include!("js_dom_bridge_tests/part49.rs");
include!("js_dom_bridge_tests/part50.rs");
include!("js_dom_bridge_tests/part51.rs");
include!("js_dom_bridge_tests/part52.rs");
include!("js_dom_bridge_tests/part56.rs");
include!("js_dom_bridge_tests/part53.rs");
include!("js_dom_bridge_tests/part57.rs");
include!("js_dom_bridge_tests/part58.rs");
include!("js_dom_bridge_tests/part59.rs");
include!("js_dom_bridge_tests/part60.rs");
include!("js_dom_bridge_tests/part61.rs");
include!("js_dom_bridge_tests/part62.rs");
include!("js_dom_bridge_tests/part63.rs");
include!("js_dom_bridge_tests/part64.rs");
include!("js_dom_bridge_tests/part65.rs");
include!("js_dom_bridge_tests/part66.rs");
include!("js_dom_bridge_tests/part67.rs");
include!("js_dom_bridge_tests/part68.rs");
include!("js_dom_bridge_tests/part69.rs");
include!("js_dom_bridge_tests/part70.rs");
include!("js_dom_bridge_tests/part71.rs");
include!("js_dom_bridge_tests/part72.rs");
include!("js_dom_bridge_tests/part73.rs");
include!("js_dom_bridge_tests/part74.rs");
include!("js_dom_bridge_tests/part75.rs");
include!("js_dom_bridge_tests/part76.rs");
include!("js_dom_bridge_tests/part77.rs");
include!("js_dom_bridge_tests/part78.rs");
include!("js_dom_bridge_tests/part79.rs");
include!("js_dom_bridge_tests/part80.rs");
include!("js_dom_bridge_tests/part81.rs");
include!("js_dom_bridge_tests/part82.rs");
include!("js_dom_bridge_tests/part83.rs");
include!("js_dom_bridge_tests/part84.rs");
include!("js_dom_bridge_tests/part85.rs");
include!("js_dom_bridge_tests/part86.rs");
include!("js_dom_bridge_tests/part87.rs");
include!("js_dom_bridge_tests/part88.rs");
include!("js_dom_bridge_tests/part89.rs");
include!("js_dom_bridge_tests/part90.rs");
include!("js_dom_bridge_tests/part91.rs");
include!("js_dom_bridge_tests/part92.rs");
include!("js_dom_bridge_tests/part93.rs");
include!("js_dom_bridge_tests/part94.rs");
include!("js_dom_bridge_tests/part95.rs");
include!("js_dom_bridge_tests/part96.rs");
// renderer 信任边界 ②C'：`__zw*` 特权 mutator counter-plugin 常驻回归（非 part 编号——
// 跨 part 面：删除策略 + 闭包化非回归 + 激活门不可旁路）。
include!("js_dom_bridge_tests/privilege_guard.rs");
// 45 号 shadow-dom-rendering M3：命令式面变异序列探针/回归（attachShadow 移动语义 +
// 分配表新鲜度）。
include!("js_dom_bridge_tests/part97_m3_shadow_probe.rs");

// 46 号 s363 mixed eager/defer 同 URL 记录共享：defer 面命中 eager 缓存零再求值钉。
include!("js_dom_bridge_tests/part98_s363_mixed_eager_defer.rs");

// 47 号 s397 module parse 失败缓存面：tag 5 同对象复抛 + tag 3 逐次新对象对照钉。
include!("js_dom_bridge_tests/part99_s397_module_parse_failure.rs");

// 48 号 s398 OBJECT contentWindow 嵌套浏览上下文面：text/html 物化 + name 快照
// + 四面 null 分类 + R5274 恒 null 面保持钉。
include!("js_dom_bridge_tests/part100_s398_object_content_window.rs");

// 49 号 s399 object 动态加载链：插入钩子 load/error 事件面 + data IDL setter
// 重启 + about:blank 嵌套上下文 + win.Window interface + image/detached 边界钉。
include!("js_dom_bridge_tests/part101_s399_object_dynamic_load.rs");

// 50 号 s400 object scheme 取回面 + window.length：data:/blob:/bare-origin 解码
// 七面 + LegacyUnforgeable 计数（iframe/object entry + destroy/移除递减）钉。
include!("js_dom_bridge_tests/part102_s400_object_schemes_window_length.rs");

// P39（siteopt github r1）：tagName/namespaceURI stamp 失配窗口永久章快道回归。
include!("js_dom_bridge_tests/part99_p39_tag_ns_stamp_memo.rs");

// 51 号 s403 object 嵌套文档脚本通道：parser 静态启航（静默）+ R206 脚本移植
// （parent 回调链）+ 嵌套导航重物化 + named access morph + replaceState 槽钉。
include!("js_dom_bridge_tests/part103_s403_object_nested_scripts.rs");

// 52 号 s404 object window[N] 索引 + javascript: 导航：WindowProperties 索引层
// （own accessor 物化序近似树序 + descriptor/越界/移除重排）+ data 属性静默
// fallback + 完成值求值通道（percent-decode → 重物化 → load 重派/静默中止）钉。
include!("js_dom_bridge_tests/part104_s404_object_window_index_javascript_nav.rs");

// 53 号 s405 embed 动态加载链：插入钩子启航（共享加载核 src 属性读）+ 失败终态
// 映射 load + javascript: 全静默 + src IDL 重启臂 + window[N] 活跃集合计入钉。
include!("js_dom_bridge_tests/part105_s405_embed_dynamic_load.rs");

// 54 号 s406 frames named access 扩 embed/object + 嵌套导航失败终态：R177 帧代理
// named face 收口（embed-network-error 子测 3/4 driving）+ 失败三臂收拢（embed
// 重派 load / object 静默保持）钉。
include!("js_dom_bridge_tests/part106_s406_frames_named_embed_nav_fail.rs");

// 55 号 s407 静态 embed 链 + fallback 子内容激活：parser 扫描扩 EMBED（src 启航
// + media/loaded-ancestor 双门）+ object 祖先门 + data: 不可渲染 essence
// 'fallback' 态（子内容激活 + 渲染失败事件映射）钉。
include!("js_dom_bridge_tests/part107_s407_embed_static_fallback.rs");

// 56 号 s408 detached 文档 style 元素 LinkStyle sheet + headEl 本地树三件套：
// non-parser-created-doc.html 红根修复（headEl appendChild 链 + plain 产物
// `sheet` 访问器 + _makeStyleSheet 门 plain owner 臂）钉。
include!("js_dom_bridge_tests/part108_s408_detached_style_sheet.rs");

// 57 号 s409 script-created link stylesheet 不阻塞 script：s163 延迟仿真相对
// URL 归一（发题侧）+ 阻塞计数门控到 parser-inserted 面（script-created-link
// 双案红根修复）钉。
include!("js_dom_bridge_tests/part109_s409_script_created_link_stylesheet.rs");

// 58 号 s411 maxlength 适用态门：maxlength 仅六文本态适用（number 不限长
// maxlength-number.html 红根修复）+ text 既有绿面 + 非法 type 值 Text 态
// invalid default 对照钉。
include!("js_dom_bridge_tests/part110_s411_input_maxlength_number.rs");

// s421 pending 视图 handle rect：createElement 产物裸 handle 身份在 mutation
// pending 窗口内的真几何（embed-allowed-schemas 5F 根因——load 同 turn 派发先于
// apply，快照无 rect 恒 0）。
include!("js_dom_bridge_tests/part111_s421_pending_handle_rect.rs");

// t-g2b R6 innerText 批量样式通道：记录流端到端渲染感知语义 + 动态节点逐元素
// 回落钉面。
include!("js_dom_bridge_tests/part112_g2b_innertext_bulk.rs");

// s422 constraint validation candidate 门：object/fieldset/output 非 candidate
// （object-constraint-validation 1F 根因——setCustomValidity 后 checkValidity
// 恒应 true，candidacy 门缺失 customError 落穿）。
include!("js_dom_bridge_tests/part112_s422_object_constraint_validation.rs");

// 编辑命令兼容 Form A 小刀：splitText 头截断欠发射面双向钉测（D2 v1 形复现，
// 红=欠发射复发按流归因 / 绿=已被 B1/D1/E1 吸收转常驻正期望）。
include!("js_dom_bridge_tests/part111_form_a_splittrim_probe.rs");

// 编辑命令兼容 ihtml 轴二行内壳刀：inserthtml 宿主直子文本门对选区锚在行内壳
// /rawtext 容器内的静默 bail 修复双向钉测（styled 壳溶解 / rawtext 壳内拼接 /
// pre 块载荷解包 / xmp markup 载荷 parser 事实钉）。
include!("js_dom_bridge_tests/part112_ihtml_shell_sel_probe.rs");

// 编辑命令兼容 ip 206 M1 主桶探针：insertParagraph 拆分边界 inline formatting
// element 复制/丢弃语义三形钉测（b 壳/span 壳 caret 拆分 + 壳全含选区空壳丢弃）。
include!("js_dom_bridge_tests/part113_ip_inline_shell_split_probe.rs");

// s423 canvas 导出编码格式面：toBlob/toDataURL type 参数接通（toBlob.jpeg 1F
// 根因——type 忽略恒产 png Blob；png+jpeg 白名单，其余 PNG fallback）。
include!("js_dom_bridge_tests/part113_s423_canvas_export_format.rs");

// T68 sel/handle 双族注册表 sync 常驻钉：t67-minrepro 复现页核心四案例语义
//（class 形态 QSA 归并 / removeChild 序列化空串 / drain 后 identity 反查 /
// fragment 视图 handle 族子宿主 wire 双臂）。
include!("js_dom_bridge_tests/part114_t68_selhandle_registry_sync.rs");

// 编辑命令兼容 ip 残 99F M3-A 探针：可编辑根层非首行裸文本 caret insertParagraph
// 拆分左段裸留语义五形钉测（行中尾位/词中切片/行首补 br/首行 wrap guard/dPS p）。
include!("js_dom_bridge_tests/part114_ip_root_bare_text_split_probe.rs");

// s423 pending 视图 selector rect：gBCR selector 身份在 mutation pending 窗口内
// 走有效视图现算布局（CSSOM View update the style and layout steps）——testharness
// 单脚本 turn 内 style 写 → offsetWidth/offsetLeft 同 turn 断言面（position-area
// 族 ~190F 根因）双向钉测（写读同值 + drain 后快照旧行为）。
include!("js_dom_bridge_tests/part115_s423_pending_selector_rect.rs");

// 编辑命令兼容 ip 残 99F M3-C C4 刀钉测：块边界拆分块级后随兄弟止步不入新块 +
// bare-br 行界双空块物化（表跨选区/bare-br 尾·首侧·尾随块级/行中窄门 guard/
// 整块选删 host 级 caret，dPS div·p 双面）。
include!("js_dom_bridge_tests/part116_c4_block_boundary_pins.rs");

// 编辑命令兼容 ip 残 59F M3-B B 族刀钉测：拆点块界空白/nbsp 归一（② sep2 同型
// 块拆臂行界折叠空格翻 `&nbsp;`/whitespace-only 段退化占位/单侧退化跳过对侧 +
// ⑦ 宿主元素边界臂尾侧 whitespace-only 留宿主、首文本行界翻 `&nbsp;`）。
include!("js_dom_bridge_tests/part117_b_split_boundary_ws_pins.rs");
include!("js_dom_bridge_tests/part118_shell_carry_pins.rs");
// T72（site-optimizer perf-mem T72/P42）：iframe win.navigator 平面对象语义常驻钉
//（part05 _zwMakeIframeWin 工厂面——原型链/品牌/Illegal constructor 双臂/
// serviceWorker 槽恒一/走链吸收五断言面；T66 主窗面钉在 part95.rs）。
include!("js_dom_bridge_tests/part119_t72_iframe_navigator_pins.rs");
include!("js_dom_bridge_tests/part119_c1_order_pins.rs");
include!("js_dom_bridge_tests/part120_ip_atomic_rawtext_pins.rs");

// ip C4 容器链垫/劈裂刀钉测（2026-11-15）：垫底 br 持行豁免——空 dt 拆分垫
// `<dt><br></dt>` 保全 + blockquote/ul 容器链尾新块物化 + 控制键恒一。
include!("js_dom_bridge_tests/part121_ip_c4_container_pad_pins.rs");

// ip C5 根层裸 br break-out 刀钉测（2026-11-15）：宿主唯一子 div 选区删净面
// div 解包（`<div>[abc]</div>` exp `<br><div><br></div>`）+ 标签 p/宿主多块
// 双控制键现役绿形恒一。
include!("js_dom_bridge_tests/part122_ip_c5_root_bare_br_pins.rs");

// ip I5 pre 换行归一刀钉测（2026-11-16）：pre 劈裂空右块垫 br 臂认左块尾字面
// \n 持行已足（免视守卫 white-space 感知）→ 单 br 垫新空行免三行形 + 裸尾
// 双 br/nxt 存在四控制键现役绿形恒一。
include!("js_dom_bridge_tests/part123_ip_i5_pre_lf_pins.rs");
include!("js_dom_bridge_tests/part124_ihtml_block_pins.rs");
include!("js_dom_bridge_tests/part125_ihtml_residual_pins.rs");
// ilb C+F 外迁族刀钉测（2026-11-17）：dt/dd/pre 元素 caret 行断 br 落容器
// 内不外迁＋li 现役绿形控制键。
include!("js_dom_bridge_tests/part126_ilb_dt_dd_pre_pins.rs");
// ilb A 壳尾计数族刀钉测（2026-11-17）：壳尾可见性补断 v2 落位＋现役绿形
// 控制键。
include!("js_dom_bridge_tests/part127_ilb_shell_tail_vispad_pins.rs");
// ilb H+J 归一域刀钉测（2026-11-17）：行断面空白归一三则落位＋退化头/
// nbsp-first 控制键。
include!("js_dom_bridge_tests/part128_ilb_wscanon_pins.rs");
// ilb I flex/grid br 元素面刀钉测（2026-11-17）：声明 pre 系坍缩行断 <br>
// 占位落位＋非坍缩行断控制键。
include!("js_dom_bridge_tests/part129_ilb_flexbr_pins.rs");
// ilb B+G+E 选区删除域刀钉测（2026-11-17）：同节点元素容器下钻＋后删元素
// caret 入壳＋块界补断细化＋rawtext no-op 守卫＋现役绿形控制键。
include!("js_dom_bridge_tests/part130_ilb_seldel_pins.rs");
include!("js_dom_bridge_tests/part131_ilb_seltbl_pins.rs");
include!("js_dom_bridge_tests/part132_img_breakout_pins.rs");
include!("js_dom_bridge_tests/part133_evt_reject_pins.rs");
include!("js_dom_bridge_tests/part134_r13_cefalse_wrap_pins.rs");
include!("js_dom_bridge_tests/part129_kd_rule_inset_inline_pins.rs");
include!("js_dom_bridge_tests/part135_fs_br_pins.rs");
// indent br 边界刀钉测（2026-11-17）：块边界相邻唯一行界 br 消费（尾侧摘除
// 删／首侧直形·行内壳尾链删，run=1 判据）＋run4/caret 前 br 三守卫现绿恒一。
include!("js_dom_bridge_tests/part136_indent_br_pins.rs");
// indent 邻居合并去重刀钉测（2026-11-18 A 族刀）：ViaHtml 邻居复用臂
// prefix/suffix 复本缺陷修复＋post-rebuild 次邻合并臂（三形）。
include!("js_dom_bridge_tests/part137_indent_merge_dedup_pins.rs");
include!("js_dom_bridge_tests/part138_indent_container_hoist_pins.rs");
include!("js_dom_bridge_tests/part139_indent_ws_merge_pins.rs");
include!("js_dom_bridge_tests/part140_indent_ol_tail_pins.rs");
include!("js_dom_bridge_tests/part141_indent_table_tbody_pins.rs");
// indent F 族 li 尾 br 尾位持行刀钉测（2026-11-18）：extraneous 判定尾位
// 豁免后 li 内三形选区整 li 包裹双 br 全留＋无尾 br 基线控制键。
include!("js_dom_bridge_tests/part142_indent_li_tail_br_pins.rs");
// ip I4 族 CE-island host 本体 li/dd 拆分钉测（2026-11-18）：div 双块内嵌
// 目标键×2＋h1/dt/span 行断退化＋ul 宿主兄弟拆分＋dps 未设 'p' 面控制键。
include!("js_dom_bridge_tests/part143_ip_island_li_dd_pins.rs");
// exec2/exec3 刀钉测（2026-11-19）：unknown-command 门表外 ret=false 零事件
// 零 DOM＋递归重入门嵌套拒绝＋深度清零＋bold 已知命令控制键。
include!("js_dom_bridge_tests/part144_exec_gate_pins.rs");

// 刀 ATP 恢复道钉测（2026-11-19）：CSS 源 @property 注册喂入（R2
// note_stylesheets）＋同名重声明后者胜＋无效规则不注册＋string 值 canonical
// 双引号重串化（R1 strict 门）＋universal 无 initial 兜底。
include!("js_dom_bridge_tests/part145_atp_recovery_pins.rs");

// t-g2b impl-005 持久 StyleSystem oracle 钉面：同代暖复跑/跨代暖增量 vs 冷全量
// 逐位一致 + clear_generation_cache 复位语义（见文件头注）。
include!("js_dom_bridge_tests/part113_g2b_persisted_style_system.rs");

// t-g2b impl-006 批量属性读 oracle 钉面：`__zw_get_tag_attrs_resolved` wire 形状/
// 相对 URL 绝对化 + `__zw_dispatch_element_event` 批量路径派发语义（相对命中/
// 多元素同 URL 全派发/无匹配零派发，见文件头注）。
include!("js_dom_bridge_tests/part114_g2b_batch_attrs.rs");

// t-g2b impl-007 画像 scratch（非钉面，定去留）：bulk innertext 冷/热构成分解。
include!("js_dom_bridge_tests/part115_bulk_profile_scratch.rs");

// t-g2b impl-008 属性/ns 探测快照层钉面：map 回调 wire 形状 + shim wrap 生效
// （overlay 同批一致/removeAttribute absent/四象限/视图戳失效/get_ns 快照）。
include!("js_dom_bridge_tests/part116_attr_snapshot.rs");

// t-g2b impl-010 换代臂分段画像 scratch（定去留，P142_SNAPSHOT env 门控）：真页
// 快照 parse/compute/bulk 三段 + 换代臂与轻臂模拟（生产 heavy 臂同链）。
// 文件名 part146：part142 编号已由 main 侧 indent pins 占用（编号唯一性让位）。
include!("js_dom_bridge_tests/part146_g2b_gh_stage_scratch.rs");

// MATHFN 刀钉测：sign/abs 端到端链（IDL 写面 + gCS 读，WPT _test_math 同款
// 通道）。
include!("js_dom_bridge_tests/mathfn_pins.rs");

// G1b 刀钉测（2026-11-21）：handle 通道 gCS width/height used-value echo——
// auto 高度动态元素 used px 回填＋显式 px 零漂移＋display:none 门臂＋drain 后
// 跨批 handle 回落（CSSOM-1 §resolved value，selector 通道 S1 刀的 handle 臂镜像）。
include!("js_dom_bridge_tests/part146_g1b_handle_used_echo.rs");

// s10-registries 刀② adopt 重钉钉测（2026-11-24）：frag 展平直子补章（跨文档
// appendChild(frag) 域限定）＋SR 经 host.shadowRoot 入口续走 global-own 重钉＋
// scoped-own 持久＋null-own 保持＋同文档搬移零移五面。
include!("js_dom_bridge_tests/part147_s10_adopt_restamp_pins.rs");

// s10-registries 刀②续 DSR contents 常驻钉测（2026-11-24）：主文档模板 contents
// 的声明式 shadow root 视图三面（doc-parse 物化 / cloneNode 转登 / 入文档语义）。
include!("js_dom_bridge_tests/part148_s10k2_dsr_contents_pins.rs");

// s10-registries 刀③ 常驻钉测（2026-11-24）：no-src iframe R365 槽接线 / DSR-attr
// transfer 印记 / 跨文档 adopt 矩阵 / 主文档 hydrate r 键四面。
include!("js_dom_bridge_tests/part149_s10k3_iframe_reg_pins.rs");
include!("js_dom_bridge_tests/part150_s10k4_dsr_mirror_parent_pins.rs");
// s10-registries 刀⑤ 常驻钉测（2026-11-24）：setHTMLUnsafe DSR 直通面 / template
// contents 无 BC 文档域 null registry 克隆链两面。
include!("js_dom_bridge_tests/part151_s10k5_unsafe_dsr_nobc_pins.rs");
// s10-registries 刀⑥ 常驻钉测（2026-11-24）：define() 参数校验矩阵 / IsConstructor
// 序门 / prototype-lifecycle 校验 / cbi extends 排除集 / 正向升级面。
include!("js_dom_bridge_tests/part152_s10k6_define_validation_pins.rs");
// s10-registries 刀⑦ 常驻钉测（2026-11-24）：define() spec 步序重构＋Get/转换
// rethrow 矩阵＋per-registry running flag＋whenDefined promise 恒等＋shadow-including
// 升级序。
include!("js_dom_bridge_tests/part153_s10k7_registries_knife7_pins.rs");
// s10-registries 刀⑧ 常驻钉测（2026-11-24）：registry 创建时点 own-stamp（createElement
// 文档域印＋移动不重钉＋initialize 子树盖印＋DSR clonable 根克隆传播）。
include!("js_dom_bridge_tests/part154_s10k8_registries_knife8_pins.rs");
// s10-domparsing 刀⑨ 常驻钉测（2026-11-24）：IAH 兄弟链/校验/NMA＋ccf isEqualNode/
// appendChild 展平执行＋html context 剥壳（壳不落文档）。
include!("js_dom_bridge_tests/part155_s10k9_domparsing_knife9_pins.rs");

// s10-sanitizer 刀⑩ 常驻钉测（2026-11-24）：default policy createParserOptions 链/
// 返回值校验/回调副本隔离/TrustedParserOptions sanitizer 方法形/ccf runScripts 章。
include!("js_dom_bridge_tests/part156_s10k10_parseroptions_pins.rs");
include!("js_dom_bridge_tests/part157_s10k11_config_modifiers_pins.rs");
// s10-sanitizer 刀⑫ 常驻钉测（2026-11-25）：setHTML 写链视图恒重建（'<' 捷径
// 清空）/comments 双路径/dataAttributes:false 显式名单放行/detached doc write
// 物化快照遍历。
include!("js_dom_bridge_tests/part158_s10k12_writechain_pins.rs");

// s10-sanitizer 刀⑬ 常驻钉测（2026-11-25）：foreign ns 端到端保真（元素/属性
// 三元组、xmlns:foo null-ns 形、isEqualNode 配对、消毒链保真）。
include!("js_dom_bridge_tests/part159_s10k13_foreignns_pins.rs");
include!("js_dom_bridge_tests/part160_s10k14_parsehtml_skeleton_pins.rs");
include!("js_dom_bridge_tests/part161_s10k15_variadic_mutation_pins.rs");
include!("js_dom_bridge_tests/part162_s10k16_activation_gecn_pins.rs");
// s10-k17 刀⑰ 常驻钉测（2026-11-25）：激活链 MEl 区域查询并查（R517 GECN/qsa
// handle 域静态结果并入 fusion 子树 MEl 区域匹配集；R518 A/AREA href getter
// 解析绝对 URL）＋corpus 同构 stamp/filter/href/click 相位。
include!("js_dom_bridge_tests/part163_s10k17_mel_region_query_pins.rs");
// s10-k19 刀⑲ 常驻钉测（2026-11-25）：TT script 身份门（R521——声明 sink
// accessor 快照盖章 + prepare 时身份救援 + Node/HTMLElement 通用 descriptor
// bypass 判据面）＋corpus script-enforcement-001/002 同构 trust/drop/rescue 相位。
include!("js_dom_bridge_tests/part164_s10k19_tt_script_provenance_pins.rs");
include!("js_dom_bridge_tests/part165_s10k20_tt_parser_svg_pins.rs");
include!("js_dom_bridge_tests/part166_s10k20b_tt_csp_latch_pins.rs");
include!("js_dom_bridge_tests/part167_s10k21_tt_ctor_pins.rs");
// wptfyi-css k114 刀 常驻钉测（2026-11-25）：@function 定义文法 CSSOM 双通道
//（构造表 replaceSync 空体保留门 + insertRule 写面 SyntaxError——css-mixins-1
// §2.1.1 prelude 严格文法 host 单源回调）。
include!("js_dom_bridge_tests/part167_k114_fn_prelude_cssom_pins.rs");
// wptfyi-css k115 刀 常驻钉测（2026-11-25）：@function CSSOM 结构化面
//（CSSFunctionRule/CSSFunctionDeclarations/CSSFunctionDescriptors 接口面 +
// canonical cssText 序列化域——css-mixins-1 §3；回调缺席 type-1 回落臂）。
include!("js_dom_bridge_tests/part168_k115_fn_cssom_pins.rs");
// wptfyi-css k117 刀 常驻钉测（2026-11-25）：@mixin CSSOM 结构化面
//（CSSMixinRule/CSSResultRule 接口面 + canonical cssText 序列化 +
// parsing test_child/@layer 丢弃深形 + wire 通道——css-mixins-1 §cssom）。
include!("js_dom_bridge_tests/part169_k117_mixin_cssom_pins.rs");
// wptfyi-css k131 刀 常驻钉测（2026-11-26）：shadow defs——gCS 判读通道 shadow
// scopes 全集（外链条目 + 内联 `<style>`）＋shadow 表携文档级 `@mixin` 聚合
// parse（zwsh 寻址面级联缺位修复——css-mixins-1 × css-scoping）。
include!("js_dom_bridge_tests/kc5r131_shadow_defs_pins.rs");
// wptfyi-css k133 刀 常驻钉测（2026-11-26）：part-match——`::part(<ident-list>)`
// 解析＋匹配＋级联面端到端＋gCS 伪元素存储槽投影（css-shadow-parts §3.2.2）。
include!("js_dom_bridge_tests/kc5r133_part_match_pins.rs");
// wptfyi-css k118 刀 常驻钉测（2026-11-25）：`<dashed-function>` 调用实参
// 文法写面（元素 style/cssText/样式表三通道拒收矩阵 + custom property 豁免
// + 零漂移对照——css-mixins-1 §function-rule + csswg-drafts#11749）。
include!("js_dom_bridge_tests/part170_k118_dashed_fn_pins.rs");
// s10k22 刀㉒ 常驻钉测（2026-11-25）：TT secondary-document MEl plain 世界
//（createHTMLDocument 产物——setAttribute(NS) ns 印记 + node 绑定族 IDL
// String 化＋绑定域复检 + innerHTML/srcdoc/text 三名/setHTMLUnsafe/IAH/
// execCommand 双向 + AccBypass 委托让位防双门）＋无 meta 负面页。
include!("js_dom_bridge_tests/part171_s10k22_secondary_doc_pins.rs");
// s10k23 刀㉓ 常驻钉测（2026-11-25）：TT fromLiteral 静态方法（三数据接口——
// IsTemplateStringObject 近似 throws 保信 + TrustedHTML parse-then-serialize
// 归一化域 + bound method + 品牌 sink 保真）＋无 meta 负面页。
include!("js_dom_bridge_tests/part172_s10k23_from_literal_pins.rs");
// s10k24 刀㉔ 常驻钉测（2026-11-25）：Document.write 写流 body 空清重置
//（Base/buffer 重放复活钉面 + 多参拼接 + 非 body 清空不重置对照）。
include!("js_dom_bridge_tests/part173_s10k24_write_clear_reset_pins.rs");

// s10k25 刀㉕ 常驻钉测（2026-11-26）：DOMParser 产物文档 write/writeln
//（方法面 + TT 管道逐参拼接 + 隐式 open 替换 + 非 enforced 直入对照）。
include!("js_dom_bridge_tests/part174_s10k25_parsed_doc_write_pins.rs");

// s10k27 刀㉖ 常驻钉测（2026-11-26）：Report-Only CSP monitoring——RO sink 面
//（透传/变形/违规字段）、enforced 面（TypeError/违规/抛错原样）、直调包装
// 语义、WebSocket connect-src 先于宿主缺失臂。
include!("js_dom_bridge_tests/part175_s10k27_ro_sink_pins.rs");

// s10k28 刀㉗ 常驻钉测（2026-11-26）：TT 违规 sample 形——sink 面截断
//（40 单元＋高代理延至 41）与 createPolicy 名单 block 违规（directive
// 'trusted-types'＋originalPolicy=名单原文＋sample 名截断无前缀）。
include!("js_dom_bridge_tests/part176_s10k28_sample_clip_pins.rs");
include!("js_dom_bridge_tests/part177_s10k29_eval_gate_pins.rs");

// wptfyi-css k134 刀 常驻钉测（2026-11-26）：gCS 第二参 handle 通道透传——
// 动态元素伪元素读形投影（k133 selector 通道的 handle 臂镜像）＋静态 part
// 五槽 selector 通道 shim 级端到端＋槽 miss 宽容面（CSSOM-1）。
include!("js_dom_bridge_tests/kc5r134_pseudo_handle_pins.rs");

// wptfyi-css k135 刀 常驻钉测（2026-11-26）：innerHTML 物化 shadow 子元素
// gCS 读路径（单跳 shadow 地址随读上传＋视图槽解析）＋存储槽 background
// 判据扩面 shim 级端到端＋无地址零漂移对照（CSSOM-1＋css-shadow-parts）。
include!("js_dom_bridge_tests/kc5r135_slot_gate_pins.rs");

// wptfyi-css k136 刀 常驻钉测（2026-11-26）：异种伪元素槽表 gCS 读面＋
// first-line/first-letter part 通道读形＋highlight 实参归一（CSSOM-1＋
// css-pseudo-4）。
include!("js_dom_bridge_tests/kc5r136_other_slots_pins.rs");

// wptfyi-css k149 刀 常驻钉测（2026-11-28）：@mixin body CSSOM decl 写父链
// 重算（嵌套/合成 child 写后 @result/@mixin cssText 逐层重组，物化↔重组恒等
// ＋params 剥/保形头恒等）。
include!("js_dom_bridge_tests/part178_k149_mixin_invalidation_pins.rs");

// wptfyi-css k150 刀 常驻钉测（2026-11-28）：CSSStyleRule.insertRule 裸声明
// 追加（@apply at-decl 臂＋hasApply 分流重建＋错误臂＋index 头插＋at 条目
// rebuild 保形）。
include!("js_dom_bridge_tests/part179_k150_style_rule_insert_rule_pins.rs");

// wptfyi-css k151 刀 常驻钉测（2026-11-28）：@mixin 体 attr() 帧作用域——
// attr() 代入属性值文本 var()/env() 引用帧链改名续解（m7 判据形绿）＋元素级
// 直解＋属性缺失 IACVT＋参数遮蔽元素级同名＋字面内容不受扰。
include!("js_dom_bridge_tests/part180_k151_mixin_attr_frame_pins.rs");

// wptfyi-css k152 刀 常驻钉测（2026-11-28）：CSSGroupingRule 容器建模——
// @media 分组规则 cssRules 读面＋insertRule 写面（index 先于 parse 校验＝
// IndexSizeError／未传头插 0／@import·@namespace 组内 HierarchyRequestError）
// ＋cssText 重建保 flush 持久＋嵌套 @media 递归物化。
include!("js_dom_bridge_tests/part181_k152_grouping_insert_rule_pins.rs");

// wptfyi-css k153 刀 常驻钉测（2026-11-29）：css-mixins typed <length> 参数
// 计算值代入——展开站绑定值 zwmt 尾注＋gather 后表级计算（应用元素级联
// font-size 胜者解算 px）＋typed 强制失败删键＝m8/m15 判据形绿。
include!("js_dom_bridge_tests/part182_k153_typed_length_param_pins.rs");

// wptfyi-css k154 刀 常驻钉测（2026-11-29）：css-values-5 if() S5 常规属性
// 门窄放开——mixin 展开站 zwif 尾注源通道（直写声明门照拦＝attr-security-if
// 空洞 skip 稳持）＝m11/m11b 判据形绿＋自订属性既有面回归守卫。
include!("js_dom_bridge_tests/part183_k154_if_s5_gate_pins.rs");

// wptfyi-css k155 刀 常驻钉测（2026-11-29）：custom function 调用环判按
// 函数实例（表内规则引用地址）——同名异 scope 定义互调非环（词法链）＝
// function-shadow same name 判据形绿＋同表真环重入照判保持。
include!("js_dom_bridge_tests/part184_k155_fn_scope_cycle_pins.rs");

// wptfyi-css k156 刀 常驻钉测（2026-11-29）：@apply 展开体顶层按源序切段
// 逐段编译——裸局部居条件组后交错形 last-wins（m5 判据形绿）＝声明前置
// 恒等形零漂移＋@result 多臂＋@apply 语句形尾段守卫。
include!("js_dom_bridge_tests/part185_k156_mixin_order_pins.rs");

// wptfyi-css k157 刀 常驻钉测（2026-11-29）：shadow @keyframes 注册站字面化
// ＋动画 custom property 写达臂——function-shadow-animations 三键判据链：
// literalize scope 链查表＋cssa 咨询 width/typed/untyped 三面＋无动画回落守卫。
include!("js_dom_bridge_tests/part186_k157_shadow_anim_pins.rs");

// wptfyi-css k162 刀 常驻钉测（2026-11-29）：CSSStyleDeclaration supported
// property names 与 CSS.supports css-wide 臂同源一致性——has 面并集
// known_properties()（registry 单源）收口 CSS-supports-CSSStyleDeclaration
// 全谱 366 键：扩面代表集＋窄清单保持＋vendor 双 false＋面板语义哨。
include!("js_dom_bridge_tests/part187_k162_style_supported_pins.rs");

// wptfyi-css k166 刀 常驻钉测（2026-11-29）：getComputedStyle border-style
// 四边聚合读出——CSSOM 简写最短形去重（1/2/3/4 值）＋初始 none＋camelCase
// gCS 通道。收口 nested-query-containers 页 cs.borderStyle 空串 32F。
include!("js_dom_bridge_tests/part188_k166_border_style_gcs_pins.rs");

// wptfyi-css k167 刀 常驻钉测（2026-11-29）：@supports at-rule() 特征
//（css-conditional-5 §supports-at-rule）——replaceSync 空体保留门＋
// CSSSupportsRule conditionText canonical（at-keyword escape 重编码）＋
// CSS.supports at-rule() 求值（已知名集合单源）。收口
// at-supports-at-rule-serialization 页 26F。
include!("js_dom_bridge_tests/part189_k167_supports_at_rule_pins.rs");

// wptfyi-css k168 刀 常驻钉测（2026-11-29）：container 简写 CSSOM 写面
// 文法校验＋canonical 序列化（css-contain-3 §container-shorthand）——
// 剥 ` / normal` 默认＋`/` 空白规范化＋keyword 小写＋27 非法形拒（赋值
// 忽略保留原值）。收口 container-parsing 页 32F。
include!("js_dom_bridge_tests/part190_k168_container_shorthand_pins.rs");

// wptfyi-css 刀 A' 常驻钉测（2026-11-29）：getComputedStyle
// grid-template-columns/rows resolved used-value echo（CSS Grid §7.2.6
// #resolved-track-list）——grid 容器盒 used 全轨道 px 串（隐式轨入串、fr
// 展开、fixed repeat 展开、线名插显式边界）＋零轨道 "none"＋非 grid 容器 /
// display:none 回落 computed specified echo。收口 css-grid grid-definition
// /grid-items gCS 断言族（021 页 48 键等）。
include!("js_dom_bridge_tests/part191_k174_grid_resolved_gcs_pins.rs");
// 刀 k175（2026-11-29）：grid-template-columns/rows 轨道列表动画插值
// （css-grid-1 §7.4）——同构轨序列逐轨 lerp（px/%/fr、minmax() 递归、恒等
// token verbatim、线名恒等）、异构对 None＝离散对；transitions strict 门
// 真插值 + allow-discrete 门离散翻转端到端钉。
include!("js_dom_bridge_tests/part192_k175_grid_template_interp_pins.rs");
// 刀 k180（2026-11-30）：calc-size() 尺寸动画折叠域——is_fold_pair_domain 域门
// 矩阵、WAAPI lane calc-size 端点对 consult＋bezier 超程 eased 透出、
// fold_sizing_pair_px 双端布局折叠 lerp/负钳/外插（0*size 端点回填守卫钉）。
include!("js_dom_bridge_tests/part193_k180_calc_size_anim_fold_pins.rs");
include!("js_dom_bridge_tests/part194_k182_sizing_kw_interp_pins.rs");
include!("js_dom_bridge_tests/part195_k183_sizing_composite_pins.rs");
// 刀 k184（2026-11-30）：min/max 尺寸符号插值串化——静态承载槽 echo、组合
// 连续三形（sym⊕sym 同基/sym⊕plain/plain⊕sym）、插值页常量项序、离散翻转
// px 前置静态形、防线回落（纯数值/无 allow-keywords/width 出域/% 端点）。
include!("js_dom_bridge_tests/part196_k184_sizing_symbolic_pins.rs");

// 刀 k185（2026-11-30）：sizing composition % 通道——min/max 声明形通道独立
// lerp（u 常数叠加）、width/height used 域 % 折叠、防线回落（插值页 % 对/
// kw⊕%/纯数值对/u 折叠拒）。
include!("js_dom_bridge_tests/part197_k185_pct_channel_pins.rs");

// 刀 k186（2026-11-30）：calc-size() 插值兼容矩阵——替换式解析（% 基/复合
// 表达式/嵌套基递归）、kw⊕calc-size 连续/离散判据（无 interpolate-size 前置）、
// inherit 端点父 used px、half-down 整数化输出、域门扩臂防线。
include!("js_dom_bridge_tests/part198_k186_calc_size_matrix_pins.rs");

// 刀 k187（2026-11-30）：calc-size transition 端点捕获四件修复——definite 形
// 槽原文端到端、fit-content 基同基承接、裸 % 端点 auto 父轴 0px、width/height
// AD 离散条目入 pair 域、epsilon 折断先于 half-down。
include!("js_dom_bridge_tests/part199_k187_calc_size_endpoint_pins.rs");

// 刀 k188（2026-11-30）：逻辑尺寸属性支持性注册面——known_properties 补六
// 属性，CSS.supports(prop, val) 前置门解锁（css-logical-1 §5）。
include!("js_dom_bridge_tests/part200_k188_logical_size_supports_pins.rs");

// 刀 k114'（2026-12-01）：DOMParser XML mime well-formedness 前置校验＋
// parsererror 错误文档合成常驻钉（畸形谱 error-doc 形/DOCTYPE SystemLiteral/
// PI-only firstChild/CDATA 代理归一化/内部子集 doctype face＋实体展开/
// HTML mime 零变化守卫）。
include!("js_dom_bridge_tests/part201_k114_parsererror_pins.rs");

// 刀 k115（2026-12-01）：aria* IDL setter CEReactions attributeChanged reaction
// 常驻钉（枚举族早退补派发/Element 反射假名映射/同值仍派发 force 门/null 移除
// 单派/plain 存量零回归/错型零派发/非 observed 过滤守卫）。
include!("js_dom_bridge_tests/part202_k115_aria_reaction_pins.rs");

// 刀 k116'（2026-12-01）：XMLSerializer 命名空间序列化全机常驻钉（前缀替换/最近
// 声明检索/生成 ns${index}＋#44 撞名/XLink 信任形/#47 redundant-inconsistent 剥除/
// 自闭合三判别/default-reset/xml: 前缀/Document 遍历＋转义回归）。
include!("js_dom_bridge_tests/part203_k116_xmlserial_pins.rs");

// 刀 k117b（2026-12-01，wptfyi-dom；k117/k118 已被 css 流 mixin/dashed-fn 占用按
// ㊻b 后缀先例消歧）：attachInternals/ElementInternals 常驻钉（检查序列 instanceof
// ＋NotSupportedError 三面/构造章门三态/shadowRoot available-to-internals 直读/
// CustomStateSet 全面）。
include!("js_dom_bridge_tests/part204_k117b_element_internals_pins.rs");
// 刀117e（wptfyi-dom C 簇 reaction 面）：R98 路由 setter 让位/全局枚举反射 handle
// 路径 moAttr/classList CEReactions/ChildNode connector 派发四钉（面注释见文件头）。
include!("js_dom_bridge_tests/part205_k117e_reflection_reaction_pins.rs");
// 刀120（wptfyi-dom s10k140）：plain 世界 form.submit() 提交管线——方法存在＋
// FACE internals 条目（string/File+filename/FormData 展开/null/无 name/disabled）
// ＋USV scrub＋submit 事件跳过＋constructing flag 短路（面注释见文件头）。
include!("js_dom_bridge_tests/part206_s10k140_form_submit_plain_pins.rs");
// 刀121（wptfyi-dom s10k141 翻转窗）：document 级 qS/qSA 的 pending SIH stale
// 命中过滤——基线旧树/重写后新代/qSA 单计/容器与无关子树不过滤/latest-wins
// 二次写（面注释见文件头）。
include!("js_dom_bridge_tests/part207_k121_query_sih_stale_pins.rs");
// 刀 k229（wptfyi-css css-sizing block-height-011）：pending 视图门族别限制撤除
//（窗口非空即现算）＋cv:hidden 目标 LRS 排除臂（回落快照臂）——classList 写经
// shim queue 入 DomMutation 队列，011 checkLayout 页 class＋data-*＋结构混窗同
// turn 几何读落写前快照为根因；快照快路径/同 turn 现算/混合窗/cv 排除五钉
// （面注释见文件头）。
include!("js_dom_bridge_tests/part207_k229_live_dom_rect_pins.rs");
// 刀122a（wptfyi-dom s10k142 翻转窗）：registries 克隆/域印/升级走查六面——
// R145 槽位 noBc 同域 null＋E6 显式槽传递（null/scoped/global 三向）＋刀⑧守卫
// ＋R168 裸属性＋E9 body 视图路由＋iframe 工厂克隆传递＋per-realm define 走查
// （面注释见文件头）。
include!("js_dom_bridge_tests/part208_k122_registries_clone_pins.rs");
// 刀122b（wptfyi-dom s10k143）：importNode options 字典＋registry 重钉/升级/pin
// 配对走查钉面（面注释见文件头）。
include!("js_dom_bridge_tests/part209_k122b_importnode_pins.rs");
// 刀122c（wptfyi-dom s10k144）：innerHTML 重建臂 createElement option 域传递＋
// 模板 contents null 域＋R90 getPrototypeOf trap 槽门钉面（面注释见文件头）。
include!("js_dom_bridge_tests/part210_k122c_regtrap_pins.rs");
// 刀122d（wptfyi-dom s10k146）：升级走查顺序算法＋registry.upgrade 参数化
// belonging＋contents 域 define 候选抑制＋scoped define 主文档走查＋章门常驻
// 回归钉面＋createElementNS HTML ns 创建时点 eager 升级（REG 修复钉面）
//（面注释见文件头）。
include!("js_dom_bridge_tests/part211_k122d_upgrade_walk_pins.rs");
// 刀122e（wptfyi-dom s10k147）：DSR 克隆传输兜底（clonable 位模板形注入＋嵌套根
// 递归）＋initialize 语义门（根非 null 短路／嵌套影子树不下行）＋idl mask 身份
// 归一（slot/印读写统一 raw 键——belonging 三文档族修复面）常驻回归钉面
//（面注释见文件头）。
include!("js_dom_bridge_tests/part212_k122e_initialize_clone_transport_pins.rs");
// 刀123（wptfyi-dom s10k148）：DSR 转登深克隆（跨 face 污染修复）＋克隆件
// DECL_NULL 盖印（null 域语义保持）＋cer-less 克隆根宿主文档默认盖章
//（initialize no-op 门显式槽可见）常驻回归钉面（面注释见文件头）。
include!("js_dom_bridge_tests/part213_k123_dsr_clone_transfer_pins.rs");
// 刀124（wptfyi-dom s10k149）：scoped registries 残面四族收敛（主文档 getter
// 身份域／importNode options 形真克隆＋期望域重钉＋影树下行／CCF 域盖章＋查询
// 方法面）常驻回归钉面（面注释见文件头）。
include!("js_dom_bridge_tests/part214_k124_registries_face_pins.rs");
// 刀127（wptfyi-dom s10k152）：pending 变异面四鲸修复（消零印记 adjust 快筛／
// tag 索引挂载翻转／gEBI 选择器化快道）常驻回归钉面（面注释见文件头）。
include!("js_dom_bridge_tests/part215_k127_hedge_gebi_tagidx_pins.rs");
// 刀 k264（wptfyi-css，2026-12-04）：注册 custom property math 函数族三站收敛
//（sign/abs 叶＋端点折叠＋supports 臂＋computed Angle 兜底＋CT strict `--` 臂
// ＋transition-property dashed-ident）常驻回归钉面（面注释见文件头）。
include!("js_dom_bridge_tests/part216_k264_regprop_math_pins.rs");
// 刀164b（wptfyi-dom，2026-12-04）：接口对象 ctor 链全域终修常驻钉面（七链
// 恒等＋k126 既有域不回退，面注释见文件头）。
include!("js_dom_bridge_tests/part217_k164b_iface_chain_pins.rs");
// 刀165b（wptfyi-dom，2026-12-04）：Document.prototype XPathEvaluatorBase 三操作
// name/length 描述符面常驻钉（面注释见文件头）。
include!("js_dom_bridge_tests/part218_k165b_xpath_proto_ops_pins.rs");
// 刀173（wptfyi-dom，2026-12-04）：setter-argument 四面常驻钉——Animation id
// accessor／Document.prototype body 真算法／window [Replaceable] 写侧／relList
// [PutForwards] 写侧（面注释见文件头）。
include!("js_dom_bridge_tests/part219_k173_setter_argument_pins.rs");
include!("js_dom_bridge_tests/part220_k174_implicit_this_pins.rs");
// 刀175（wptfyi-dom，2026-12-04）：frame win [Global] 成员品牌门＋per-frame
// implicit-this 常驻钉（面注释见文件头）。
include!("js_dom_bridge_tests/part221_k175_frame_realm_pins.rs");
// 刀 k271（wptfyi-css，2026-12-04）：简写属性 css-wide 关键字支持面常驻钉
//（decl_supported 关键字臂 is_shorthand_property 补齐，面注释见文件头）。
include!("js_dom_bridge_tests/part222_k271_shorthand_supports_pins.rs");
// 刀 k273（wptfyi-css，2026-12-04）：attr() fallback revert 族关键字 supports
// 窄门常驻钉（面注释见文件头）。
include!("js_dom_bridge_tests/part223_k273_ifattr_revert_supports_pins.rs");
// 刀176（wptfyi-dom，2026-12-04）：真平台对象身份注册表——invalid-this-value-
// cross-realm 12 断言面主域等形常驻钉（面注释见文件头）。
include!("js_dom_bridge_tests/part222_k176_invalid_this_pins.rs");
// 刀177（wptfyi-dom，2026-12-04）：document.all HTMLAllCollection 落形——
// global-object-implicit-this-value document.all 3 断言面常驻钉（面注释见文件头）。
include!("js_dom_bridge_tests/part225_k177_document_all_pins.rs");
// 刀178（wptfyi-dom，2026-12-04）：legacy-platform-object 四内方法簇 14F 落形——
// Set/DefineOwnProperty/GetOwnProperty/OwnPropertyKeys 六站点行为面常驻钉（面注释见文件头）。
include!("js_dom_bridge_tests/part226_k178_lpo_pins.rs");
// 刀179（wptfyi-dom，2026-12-04）：es-exceptions 簇 11F 落形——stack accessor/
// is-error/docEl pre-insert 守卫三站点行为面常驻钉（面注释见文件头）。
include!("js_dom_bridge_tests/part227_k179_es_exceptions_pins.rs");
// 刀180（wptfyi-dom，2026-12-04）：WebIDL iterator prototype object 规范形落形——
// per-interface 原型 @@toStringTag/M2-S2 链/live 语义常驻钉（面注释见文件头）。
include!("js_dom_bridge_tests/part228_k180_iter_proto_pins.rs");
// 刀181（wptfyi-dom，2026-12-04）：window [Replaceable] accessor 三键落形——
// origin/innerWidth/event Replaceable set 抛 TypeError 面常驻钉（面注释见文件头）。
include!("js_dom_bridge_tests/part229_k181_replaceable_pins.rs");
// 刀182（wptfyi-dom，2026-12-04）：CSSStyleDeclaration 全局构造器落形——
// put-forwards F2/F5 根因面＋F2/F5/F7 重放常驻钉（面注释见文件头）。
include!("js_dom_bridge_tests/part230_k182_style_decl_pins.rs");
// 刀183（wptfyi-dom，2026-12-04）：BufferSource [AllowResizable] 边界——
// allow-resizable 2F 根因面＋Response/Request/encodeInto 门重放常驻钉（面注释见文件头）。
include!("js_dom_bridge_tests/part231_k183_allow_resizable_pins.rs");
// 刀184（wptfyi-dom，2026-12-05）：interface prototype object constructor own 遮蔽——
// constructor-set-receiver 子测②根因面＋原型直设保形/live/delete 重放常驻钉（面注释见文件头）。
include!("js_dom_bridge_tests/part232_k184_ctor_set_receiver_pins.rs");
// 刀185（wptfyi-dom，2026-12-05）：Blob.prototype own size accessor 缺位——
// builtin-function-properties 子测③根因面＋枚举序/实例遮蔽/File 链重放常驻钉（面注释见文件头）。
include!("js_dom_bridge_tests/part233_k185_blob_proto_size_pins.rs");
// 刀186（wptfyi-dom，2026-12-05）：iterator prototype object next 品牌门——
// ineligible receiver TypeError 判据面＋eligible 委托/跨接口双向回归常驻钉（面注释见文件头）。
include!("js_dom_bridge_tests/part234_k186_iter_proto_next_pins.rs");
// 刀187（wptfyi-dom，2026-12-05）：global 原型链不可变面收口——
// global-immutable-prototype 子测①根因面（globalThis/EventTarget.prototype 异值
// 拒设包装）＋透传/接线保形/链快照复刻重放常驻钉（面注释见文件头）。
include!("js_dom_bridge_tests/part235_k187_global_immutable_proto_pins.rs");
// 刀188（wptfyi-dom，2026-12-05）：webidl 残池双散单——legacy 工厂 NewTarget
// 原型装配（Image/Audio/Option 子类面）＋MessageEventInit.ports @@iterator 序列
// 转换常驻钉（面注释见文件头）。
include!("js_dom_bridge_tests/part236_k188_legacy_factory_and_seq_pins.rs");
// 刀189（wptfyi-dom，2026-12-05）：attributes accessors 唯一函数对象——
// 全窗口接口原型 accessor get/set 身份普查常驻钉（面注释见文件头）。
include!("js_dom_bridge_tests/part237_k189_accessor_unique_pins.rs");
// 刀191（wptfyi-dom，2026-12-05）：WindowProperties NPO 三面——ownKeys
// @@toStringTag＋子窗名查找 gOPD own 槽兜底＋枚举源空洞守卫冒烟常驻钉（面注释见文件头）。
include!("js_dom_bridge_tests/part238_k191_npo_pins.rs");
// 刀192（wptfyi-dom，2026-12-05）：共享原型 [[Set]] 分流防护——污染下集合三面
// （gETB/document.scripts/qSA）槽位稠密＋ownKeys 完整＋页面侧分流边界钉常驻（面注释见文件头）。
include!("js_dom_bridge_tests/part239_k192_hole_writer_pins.rs");
// 刀306（wptfyi-css，2026-12-06）：random() 动画端点/注册支持面——注册 custom
// SENTINEL 预替换支持门＋CSSA/WAAPI 关键帧端点入钟替换常驻钉（面注释见文件头）。
include!("js_dom_bridge_tests/part240_k306_random_anim_pins.rs");
// 刀307（wptfyi-css，2026-12-06）：shim WAAPI 注册门 random() 豁免＋属性索引形
// 标准属性展开——dict 标准属性/random 端点注册面常驻钉＋normal 端点零漂对照
//（面注释见文件头）。
include!("js_dom_bridge_tests/part241_k307_shim_waapi_dict_pins.rs");
// 刀308（wptfyi-css，2026-12-06）：url-request-modifiers @import/@font-face
// CSSOM 通道——specs 词法核提条目＋条目解耦取回＋canonical 序列化＋font-face
// src getPropertyValue 常驻钉（面注释见文件头）。
include!("js_dom_bridge_tests/part242_k308_import_mods_pins.rs");
// 刀309（wptfyi-css，2026-12-06）：条件分组规则 CSSOM 面——@supports wire
// 条目＋CSSGroupingRule/CSSConditionRule 接口链＋deleteRule 常驻钉（面注释
// 见文件头）。
include!("js_dom_bridge_tests/part243_k309_grouping_pins.rs");
// 刀310（wptfyi-css，2026-12-06）：@supports conditionText 原文形——
// GeneralFunction/Parens 变体＋shim 顶层花括号扫描常驻钉（面注释见文件头）。
include!("js_dom_bridge_tests/part244_k310_sct_form_pins.rs");
// 刀314（wptfyi-css，2026-12-06）：calc-size 插值代数 transition 流诊断钉——
// expansion 页 case1/2 复刻（登记→pair→fold→k314 串化四站打印）。
include!("js_dom_bridge_tests/part245_k314_calc_size_interp_pins.rs");
// 刀k336（wptfyi-css，2026-12-10）：offset-path 动画 canonicalize 写达钉——
// ray()/none/path()/非法 ray 在 apply+串化往返的采纳/拒收面（面注释见文件头）。
include!("js_dom_bridge_tests/part246_k336_offset_path_anim_canonicalize_pins.rs");
// 刀k338（wptfyi-css，2026-12-10）：offset-distance 分项插值 canonicalize 写达钉——
// calc 混合形发射/端点声明在 apply+串化往返的采纳/拒收面＋零 % 项保留发射
//（面注释见文件头）。
include!("js_dom_bridge_tests/part247_k338_offset_distance_terms_pins.rs");
// 刀k340（wptfyi-css，2026-12-10）：offsetParent handle-only 链解析钉测——k339 定谳
// abspos 012/013 整页 P→0 机制根因的修后面（身份恒等/偏移值/fixed null/body 回落/
// parsed 静态链零漂移；面注释见文件头）。
include!("js_dom_bridge_tests/part248_k340_offsetparent_handle_pin.rs");
include!("js_dom_bridge_tests/part249_r6920_offset_bodyicb_pin.rs");
// 刀k362（wptfyi-dom，2026-12-13）：innerHTML=/setHTMLUnsafe 对 template 的 replace
// 对象路由钉测——contents redirect 三方同 target（面注释见文件头）。
include!("js_dom_bridge_tests/part250_k362_template_replace_contents_pins.rs");
// 刀k378（wptfyi-css，2026-12-14）：width/height 动画 echo 纯 px 中间值静态
// used 口径 half-down 整数化钉测——亚位恒差根因修后面（面注释见文件头）。
include!("js_dom_bridge_tests/part251_k378_used_px_echo_integerize_pins.rs");
// 刀k383（wptfyi-dom，2026-12-14）：DOMParser 产物 thin doc styleSheets 装配
// 钉测——CSSOM 读面六判据＋style-eligible 门＋sheet 身份稳定（面注释见文件头）。
include!("js_dom_bridge_tests/part252_k383_thindoc_stylesheets_pins.rs");
// 刀k382（wptfyi-dom，2026-12-14）：DOMParser 产物文档 inert script 出生章
// 钉测——五形转移 inert＋动态 script 负控＋rootElement 访问器＋R186 前缀回落
//（面注释见文件头）。
include!("js_dom_bridge_tests/part253_k382_inert_script_seal_pins.rs");
// 刀k315（wptfyi-html，2026-12-14）：check popover validity fullscreen 臂钉测——
// fullscreen 元素 showPopover 抛 InvalidStateError＋非栈员不牵连＋出栈恢复
//（面注释见文件头）。
include!("js_dom_bridge_tests/part254_k315_fullscreen_showpopover_invalid_state_pins.rs");
// 刀k384（wptfyi-dom，2026-12-14）：模板接收者流写落位钉测——宿主清容＋contents
// 独立槽＋写拒轻中止保内容（面注释见文件头）。
include!("js_dom_bridge_tests/part254_k384_stream_template_pins.rs");
// 刀k385（wptfyi-dom，2026-12-14）：审门前置＋政策通道＋runScripts 授权写钉测
// ——unvetted 违规派发/解析 sink runScripts 免审/extra args 透传/viaPolicy 跳
// createHTML/empty-config 转换（面注释见文件头）。
include!("js_dom_bridge_tests/part255_k385_tt_parser_options_pins.rs");
// 刀k383⑥（wptfyi-css，2026-12-14）：getComputedStyle grid-template-columns/rows
// resolved 非 grid 容器内在 auto-repeat 整列塌缩 "none"（tentative 臂）＋定值/
// 固定次数/无 repeat 回显零漂移控制臂（面注释见文件头）。
include!("js_dom_bridge_tests/part256_k3836_nongrid_resolved_pins.rs");
// 刀k383⑦（wptfyi-css，2026-12-14）：getComputedStyle grid-template-columns/rows
// computed 轨道串 font 相对长度解析（em→px；%/fr/线名/rem 原样、calc 体跳过）
// ＋px 现值恒等控制臂（面注释见文件头）。
include!("js_dom_bridge_tests/part257_k3837_tracklist_emresolve_pins.rs");
// 刀k383⑧（wptfyi-css，2026-12-14）：getComputedStyle grid-auto-columns/rows
// computed 接线＋无 % 平铺 calc 体折叠（负和钳 0px；%/嵌套 raw 挂账）
// ＋恒等控制臂（面注释见文件头）。
include!("js_dom_bridge_tests/part258_k3838_autotrack_calcfold_pins.rs");
include!("js_dom_bridge_tests/part259_k3839_calctrack_mixed_basis_pins.rs");
// k383⑩ 连续线名组 CSSOM 写面拒收（组间必有轨尺寸；拒收不入存储 + 合法
// 交替形 raw echo 不回潮）。
include!("js_dom_bridge_tests/part260_k38310_nameseq_pins.rs");
// 刀k383⑪（wptfyi-css，2026-12-15）：grid 轨道定寸双缺陷——裸 min-content max
// 侧＝MIN_CONTENT（§7.2.1/§11.2）＋distribute 分轮分配扣已累积 increase
// （§11.5.1；上游 taffy 同缺陷本地修复）；无文本 minmax 形判别臂零字体依赖
// （面注释见文件头）。
include!("js_dom_bridge_tests/part261_k38311_track_sizing_pins.rs");
include!("js_dom_bridge_tests/part260_editing_adopt_identity_and_attr_cache_pins.rs");
// 刀k383⑫（wptfyi-css，2026-12-15）：grid-auto-* 裸内容关键字臂——min-content/
// max-content 不再 AUTO 回退（§7.2.1/§11.2 同关键字映射，⑪ 刀 grid-template-*
// 通道先例）；同文本双容器隐式列判别臂（面注释见文件头）。
include!("js_dom_bridge_tests/part262_k38312_autocontent_pins.rs");
// 刀k383⑮（wptfyi-css，2026-12-16）：gCS grid-template-* subgrid resolved 通道
// 正交书写模式物理轴映射——本/父轴互换＋span 同步换父网格放置轴（面注释见文件头）。
include!("js_dom_bridge_tests/part263_k38315_orthosubgrid_pins.rs");
// 刀k383⑯（wptfyi-css，2026-12-16）：grid-template-* repeat 体文法——体空组
// 透明丢弃＋canonical 串化＋体内连续线名组拒（FIXME(k38310) 兑现；面注释见文件头）。
include!("js_dom_bridge_tests/part264_k38316_repeatbody_pins.rs");
// 刀k407（wptfyi-html，2026-12-16）：sel 域 id 注销值域对账 sweep——寻址破损面
//（位置键 miss/误中无旧值节点/detach 尸体补写）排空同批 pending 注销值集 sweep
// 全部 carrier，重放上下文不消费（面注释见文件头）。
include!("js_dom_bridge_tests/part265_k407_removed_id_hint_value_sweep.rs");
// 刀k421（wptfyi-html，2026-12-17）：writingSuggestions 反射常驻钉——字符串态
// getter（invalid 即停＋缺省 true）＋原样反射 setter＋DOMParser 继承走查
//（spellcheck 同族三分歧，面注释见文件头）。
include!("js_dom_bridge_tests/part266_k421_writingsuggestions_pins.rs");
// 刀k422（wptfyi-html，2026-12-17）：编辑域反射簇常驻钉——contentEditable 枚举
// setter 规范化＋isContentEditable 继承/designMode＋autocapitalize/autocorrect
// form-owner 继承＋spellcheck 默认语义＋hidden until-found 字符串态（面注释见文件头）。
include!("js_dom_bridge_tests/part267_k422_editing_reflection_pins.rs");
include!("js_dom_bridge_tests/part268_k425_beforematch_reveal_pins.rs");
// k38347：CSS.supports 通道通用简写值文法臂（展开 oracle 同 @supports 通道）。
include!("js_dom_bridge_tests/part112_s424_observer_entry_proto.rs");
include!("js_dom_bridge_tests/part269_k38347_shorthand_value_supports_pins.rs");
// 刀k564（wptfyi-cssom-view）：scroll-behavior smooth/abort/属性赋值回归钉。
include!("js_dom_bridge_tests/part270_k564_scroll_behavior_pins.rs");
// 刀k564（wptfyi-network）：document base URL 动态 base href 缓存失效回归钉。
include!("js_dom_bridge_tests/part271_k564_base_href_cache.rs");
// 刀k564（wptfyi-network）：Streams WebIDL 原型面回归钉。
include!("js_dom_bridge_tests/part272_k564_streams_idl.rs");
// 刀k564（wptfyi-mathml）：IAH 后 getElementsByClassName 去重与 pending MathML ns/逻辑属性。
include!("js_dom_bridge_tests/part273_k564_mathml_pending_dedup.rs");

/// Install the forward handle mapping the web view publishes after a drain.
struct TestForwardHandleMap;

impl TestForwardHandleMap {
    fn publish(handle: &str, selector: &str) -> Self {
        use std::collections::HashMap;
        use std::sync::{Arc, Mutex};
        crate::js_dom_bridge::callbacks::publish_forward_handle_map(Some(Arc::new(Mutex::new(HashMap::from([(
            handle.to_owned(),
            selector.to_owned(),
        )])))));
        Self
    }
}

impl Drop for TestForwardHandleMap {
    fn drop(&mut self) {
        crate::js_dom_bridge::callbacks::publish_forward_handle_map(None);
    }
}

/// Use the native document installed during browser navigation in V8 tests.
struct TestNativeDocument;

impl TestNativeDocument {
    fn install(sandbox: &mut zero_script_sandbox::V8Sandbox, html: &str) -> Self {
        crate::dom_bindings::reset_native_state();
        let cleanup = Self;
        let html = html.to_owned();
        assert!(sandbox.install_native_bindings(Box::new(move |scope, context| {
            crate::dom_bindings::install_dom_bindings_from_html(scope, context, &html);
        })));
        cleanup
    }
}

impl Drop for TestNativeDocument {
    fn drop(&mut self) {
        crate::dom_bindings::reset_native_state();
    }
}
