use std::sync::Arc;

// 行盒分割方法（break_into_lines / break_items_into_lines）— 从 mod.rs 拆分以控制文件体积
// （include! 模式，≡ apps/browser/src/app.rs → app_input.rs；零行为/可见性变更）
impl InlineFormattingContext {
    /// 将文本运行按可用宽度分割成行盒。
    ///
    /// 便捷方法：将 `Vec<TextRun>` 包装为 `InlineItem::Text` 后调用 [`break_items_into_lines`]。
    pub fn break_into_lines(&mut self, runs: Vec<TextRun>) {
        let items: Vec<InlineItem> = runs.into_iter().map(InlineItem::Text).collect();
        self.break_items_into_lines(items);
    }

    /// R4234（CSS2 §9.5 rule 8「shortened line box」）：行首空行上的原子盒放不下
    /// float 缩短后的可用宽时，行位逐步下移到最早结束的重叠 float 带底重算，直到
    /// 放得下或不再与 float 重叠。返回 (下移后行 y, 新带左缘, 新带宽)。
    ///
    /// R5216：fit 门断行产生的新空行同走此径（`atomic_postbreak_float_fit`）。
    fn shift_new_line_below_floats(&self, mut current_y: f32, est_height: f32, box_width: f32) -> (f32, f32, f32) {
        let mut left_offset;
        let mut avail_width;
        loop {
            let next_y = self
                .float_exclusions
                .iter()
                .filter(|e| e.y < current_y + est_height && e.y + e.height > current_y)
                .map(|e| e.y + e.height)
                .filter(|bottom| *bottom > current_y)
                .fold(None::<f32>, |acc, b| match acc {
                    Some(cur) if cur <= b => Some(cur),
                    _ => Some(b),
                });
            let Some(next_y) = next_y else {
                // 不再与 float 重叠：按当前带重算（入口带无重叠时 = 入口值）。
                let (lo, aw) = self.effective_content_area(current_y, est_height);
                left_offset = lo;
                avail_width = aw;
                break;
            };
            let (lo, aw) = self.effective_content_area(next_y, est_height);
            current_y = next_y;
            left_offset = lo;
            avail_width = aw;
            if box_width <= avail_width {
                break;
            }
        }
        (current_y, left_offset, avail_width)
    }

    /// 将行内级条目按可用宽度分割成行盒。
    ///
    /// 支持 `InlineItem::Text`（按单词拆分行）、`InlineItem::InlineBlock`（原子盒，不可拆分）
    /// 和 `InlineItem::Br`（强制换行）。浮动排除区域会缩小每行的可用宽度。
    pub fn break_items_into_lines(&mut self, items: Vec<InlineItem>) {
        self.lines.clear();
        // R5121：段落级 UBA 计划消费（layout() 期 resolve）。take() 防跨次复用
        //（measure/竖排等无计划调用 = 零扰动，走既有 per-run bidi 路径）。
        let para_bidi_plan = self.para_bidi_plan.take();
        let plaintext_enabled = runtime_flags::plaintext_line_direction()
            && items
                .iter()
                .any(|item| matches!(item, InlineItem::Text(run) if run.is_plaintext_bidi));
        let plaintext_directions = if plaintext_enabled {
            plaintext_paragraph_directions(&items)
        } else {
            HashMap::new()
        };

        // 诊断（R2027）：`ZW_DEBUG_IFC=1` 时对含 inline-block item 的容器 dump 条目构成 +
        // 各 inline-block 的 (w, h, baseline) + 最终行盒高度。Phase A IFC 调试用（line-box
        // 高度贡献 / inline-block 度量是否 stale）。零默认开销（env 未设即跳过）。
        let debug_ifc = runtime_flags::debug_ifc();
        if debug_ifc {
            let n_text = items.iter().filter(|i| matches!(i, InlineItem::Text(_))).count();
            let n_ib = items.iter().filter(|i| matches!(i, InlineItem::InlineBlock(_))).count();
            let n_br = items.iter().filter(|i| matches!(i, InlineItem::Br)).count();
            if n_ib > 0 {
                let ib_dims: Vec<(f32, f32, f32)> = items
                    .iter()
                    .filter_map(|i| match i {
                        InlineItem::InlineBlock(b) => Some((b.width, b.height, b.baseline)),
                        _ => None,
                    })
                    .collect();
                eprintln!(
                    "[ZW_DEBUG_IFC] items: text={n_text} inline_block={n_ib} br={n_br} container_w={:.1} ib_dims(w,h,baseline)={ib_dims:?}",
                    self.container_width
                );
            }
        }

        if self.vertical {
            self.break_items_into_columns(items);
            return;
        }

        // R5325（css-text-4 §text-wrap-balance）：balance 断点规划——纯文本段在贪心
        // 行数内重排词界（最小行宽参差 DP，balance_breaks 规划面）。plan 为 None
        //（scope 外 / 贪心已参差最优）时零扰动；命中断点由词臂 fit 门之前消费。
        let balance_plan = self.balance_line_break_plan(&items);

        // R5379：OOF 锚行尾语义预扫（主循环 into_iter 消费 items，lookahead 移至此）——
        // 锚后至断行点/流尾无实质行内容（词 run / atomic）时锚位 = 行尾空白塌缩移除后
        // 光标（CSS Text §4.1.2 phase-2，remove trailing collapsible space；假想盒位 =
        // 塌缩后位，css2 §10.3.7 static position）。锚后有词/atomic → 行中空白不移除，
        // 锚位含空白 advance。纯空白 run 后继保守按实质处理（不扣，维持旧行为；
        // preserve 语境空白为实质内容，统一保守面）。软断行致锚后词溢出迁行的形态
        // 罕见无案驱动，先行落位行中语义。
        let mut oof_line_end_semantics: HashMap<usize, bool> = HashMap::new();
        for (idx, it) in items.iter().enumerate() {
            if !matches!(it, InlineItem::OofAnchor(_)) {
                continue;
            }
            // 锚后至断行点/流尾的扫描：可折叠纯空白 run 自身同属行尾移除序列
            //（跨 OOF 零宽锚的空白连续性，CSS Text §4.1 collapse），不算实质
            // 行内容——跳过继续找；preserve 语境空白为实质（占宽不移除）。
            let mut line_end = true;
            for later in &items[idx + 1..] {
                match later {
                    InlineItem::Text(run) => {
                        let preserve = run
                            .ws_override
                            .as_ref()
                            .map(|w| w.preserve)
                            .unwrap_or(self.preserve_whitespace);
                        if run.text.chars().all(char::is_whitespace) && !preserve {
                            continue;
                        }
                        line_end = false;
                        break;
                    }
                    InlineItem::InlineBlock(_) => {
                        line_end = false;
                        break;
                    }
                    InlineItem::OofAnchor(_) => continue,
                    InlineItem::Br | InlineItem::BlockBreak | InlineItem::FloatAnchor(_) => break,
                }
            }
            oof_line_end_semantics.insert(idx, line_end);
        }

        // 追踪当前行的 y 偏移量（用于计算浮动排除区域）
        let mut current_y = 0.0_f32;
        // 估算默认行高（用于初始浮动排除计算与非 preserve `<br>` 空行 strut）
        let default_line_height = 20.0_f32;
        // R5322（CSS Text 3 §5.2 / CSS2 §10.8.1）：**preserve 容器**（pre/pre-wrap）
        // 的空行 strut = 容器 used line-height（R5298 `layout()` 捕获）——strut 是
        // 块容器字体的假想盒、参与每一行盒；旧实现空行一律 20px（c548-ln-ht-000
        // 控制块 `font:30px/1` 空行 20px、行距 50 ≠ 60 实证）。只收窄到 preserve
        // 语境：非 preserve `<br>` 空行（ruby-align-001 的 inline ruby 页，0.77%）
        // 与浮动排除估算的 20px 地板为 corpus 承重近似，全量换 strut 实测
        // ruby-align-001/001a 0.77→1.02 越阈翻红（kill-switch A/B 归因）→ 回退
        // legacy，另案入账。未捕获（paint Path B/旧调用，值 0）与容器显式
        // line-height:0（R5303 两义分离，strut 0 高语义未建模 FIXME）落 20px。
        let preserved_empty_line_strut =
            if crate::inline::runtime_flags::pre_newline_strut() && self.container_strut_line_height > 0.0 {
                self.container_strut_line_height
            } else {
                default_line_height
            };

        // R3785：行盒 y 哨兵 NaN = 未定位——行盒 y 在 push 时按 current_y 记录
        // （float 垂直推压后行位非顺序累计）；末尾只为 NaN 行盒顺序补位。
        let mut current_line = LineBox {
            y: f32::NAN,
            height: 0.0,
            runs: Vec::new(),
            baseline_y: 0.0,
            ascent: 0.0,
            descent: 0.0,
        };
        // text-indent 仅作用于首行
        let mut current_x = self.text_indent;
        // R5415：当前行是否含 OofAnchor（零宽不产生 run）——br 空行 strut 臂据
        // 此收窄（锚空行 strut 取容器 strut，其余空行维持 20px legacy 判例）。
        let mut current_line_had_oof_anchor = false;
        // 跟踪当前行内最近一次贡献宽度的内容是否为可折叠空白，
        // 用于将连续纯空白 run（如 inline-block 之间被注释分隔的两个文本节点）
        // 按 CSS Text §4.1 折叠为单个空格。
        let mut last_was_collapsible_ws = false;
        // R5379：最近一次折叠空白序列保留的单空格 advance（纯空白 run 臂推进值）——
        // 行尾 OOF 锚位按行尾空白移除扣回（见 oof_line_end_semantics 预扫注）。
        let mut last_collapsible_ws_advance = 0.0_f32;
        // R5112/R5115（css-text-3 §5.5）：元素边界折行治理追踪——上一内容词所属
        // run、是否以可折叠空白结尾、该空格所属 run 的 no_wrap。跨 run 边界的断点
        // 由**空格所属 run** 治理；空白词（纯空格 word）按自身 run 治理（§5.5
        // 「box directly containing that character」；white-space-mixed-001）。
        let mut last_content_owner: Option<zero_dom::NodeId> = None;
        let mut last_ended_collapsible_ws = false;
        let mut last_ws_no_wrap = false;
        // R5161：上一内容词末字符（跨 run 词中拼接边界判定）。None = 同行无前词或
        // 邻接被原子盒（inline-block）打断——两者均不构成词中拼接。
        let mut last_word_last_char: Option<char> = None;
        // R5161：上一内容词是否在当前行（逐词 O(1) 维护，替代逐词扫
        // current_line.runs——block_layout_1000_elements bench 热路径）。换行后
        // false；原子盒/空白词不 touching（其边界由 last_word_last_char 豁免）。
        let mut last_word_on_line = false;
        // R3784：连续 float 锚继承——上一个被推行盒是否由 FloatAnchor 推行（连续 float
        // 的后继与前者同源序行槽，锚继承前 float 的锚 y）。
        let mut last_push_was_float_anchor = false;
        let mut last_float_anchor_y = 0.0f32;
        // R3786：上一个被推行盒是否由块断行（FloatAnchor/BlockBreak）产生——刚开启的
        // 新行上紧随的 `\n` 不再推空行盒（断行机会不重复）。
        let mut last_push_was_block_break = false;
        // R5165（css-text-3 §5.5 line-break-details）：刚落位的原子盒**后邻**原始文本
        // 是否 GL/WJ/ZWJ 贴端（InlineBlockBox::next_char_gl 旁带）——其后首词与原子间
        // 无软换行机会，fit 门不折行（横向溢出）。Br/BlockBreak/FloatAnchor 清除。
        let mut last_atomic_next_gl = false;

        for (item_idx, item) in items.into_iter().enumerate() {
            match item {
                InlineItem::Text(run) => {
                    // 应用 BiDi 重排序（RTL 文本需要视觉顺序）
                    // https://drafts.csswg.org/css-writing-modes-3/#valdef-unicode-bidi-plaintext
                    // plaintext 必须先按逻辑内容断行，再逐行应用段落方向；整段预重排会把
                    // 后续 Latin 词搬到 RTL 段首，改变软换行结果。
                    let logical_plaintext = plaintext_enabled && run.is_plaintext_bidi;
                    // R5121/R5122：段落级 UBA——计划在场的 run 改走段落级 level
                    // 逻辑序光标（控制符嵌入/覆盖作用域跨 run 边界，per-run 解析会
                    // 截断；不拆分 item，折行机会面不变；断行消费逻辑序文本——
                    // 视觉重排延迟到行级 reorder_lines_l2_for_para_bidi）。
                    let para_levels = para_bidi_plan
                        .as_ref()
                        .and_then(|plan| plan.item_levels[item_idx].as_deref());
                    // R3840：元素级 bidi-override 优先于容器级（自身子树强制方向，
                    // UAX #9 X2/X3；容器级 R3319 兜底其余 run）。
                    let mut source_cursor = if let Some(levels) = para_levels {
                        BidiFragmentCursor::with_levels_logical(&run.text, levels)
                    } else if let Some(is_rtl) = run.bidi_override.or(self.bidi_override_direction) {
                        BidiFragmentCursor::with_override(&run.text, is_rtl)
                    } else if logical_plaintext {
                        BidiFragmentCursor::logical(&run.text)
                    } else {
                        BidiFragmentCursor::with_direction(&run.text, run.is_rtl, run.is_plaintext_bidi)
                    };
                    // R3778：run 级有效 white-space——collect_items 已从文本节点最近祖先
                    // 声明解析（white-space 是继承属性按元素生效），None = 容器级标志
                    //（测试/旧路径）。pre 声明在 inline 包裹层（span 包裹 pre 代码块）时
                    // 容器级近似会丢失 pre → 多行折叠一行（line-clamp-014 类）。
                    let (run_preserve, run_break_at_newline, run_no_wrap) = match run.ws_override {
                        Some(ws) => (ws.preserve, ws.break_at_newline, ws.no_wrap),
                        None => (self.preserve_whitespace, self.break_at_newline, self.no_wrap),
                    };
                    let has_leading_collapsible_space =
                        !run_preserve && run.text.chars().next().is_some_and(is_collapsible_ws);
                    // 按字符类别逐字符估算宽度，替代统一 0.6 倍近似
                    // k38413：贴空格判定走 run 显式 `ws_override`（preserve＋非悬挂＝
                    // pre/break-spaces 语义行；None-override 回退 run——容器级标志
                    // 近似——维持独立词形，r5449 钉测承）。
                    let run_glue_space_after = run.ws_override.is_some_and(|ws| ws.preserve && !ws.hang_trailing);
                    let words = self.split_into_words_with_ws(
                        source_cursor.visual_text(),
                        run.is_ahem_font,
                        run_preserve,
                        run_break_at_newline,
                        run_glue_space_after,
                    );

                    // 空 inline 元素：文本为空但 line-height + padding + border 仍需贡献到行盒高度
                    if words.is_empty() && run.text.is_empty() {
                        // 空 inline 盒有几何（padding/border），打破可折叠空白连续性
                        last_was_collapsible_ws = false;
                        if run.box_height() > current_line.height {
                            current_line.height = run.box_height();
                        }
                        // 即使空元素也要消费 margin（CSS 2.1 §10.2：inline 元素的 margin 水平方向有效）。
                        // R5068 限定：负值 advance 只开放给**非空** run（下方 R5068 臂）——
                        // 空 inline 的负 margin advance 改变 word-space-transform-012
                        // （.mbp 空 span padding/margin 抵消形态，corpus 锁定零净 advance）。
                        if run.margin_left > 0.0 {
                            current_x += run.margin_left;
                        }
                        // R4299（CSS 2.1 §8.4）：空 inline 的水平 padding 同样参与 inline 轴
                        // 推进——旧实现只推进 margin，`<span class=spacer>` 的 padding-left
                        // 不推后续内容（word-spacing-characters-001 control 条短、r4134 outer
                        // 并集宽丢 spacer 贡献实证）。fragment x 记推进前位（border-box 左缘，
                        // 与非空 run「先推进后落词」的 x=content 缘口径不同，保持既有空 inline
                        // 同步路径 `child.x = fragment.x` 语义不变）；padding_right 在 fragment
                        // 落点后推进。
                        if run.padding_left > 0.0 {
                            current_x += run.padding_left;
                        }
                        // 为纯空 inline 元素保留一个零宽 fragment。
                        // 这样 layout/paint 后处理仍可感知其几何，写回真实的 inline box 尺寸，
                        // 并在需要时绘制 padding/border/background。
                        current_line.runs.push(TextFragment {
                            ws_override: run.ws_override,
                            ruby_rt_ascent: 0.0,
                            glyph_ascent: 0.0,
                            glyph_descent: 0.0,
                            x: current_x - run.padding_left,
                            y: 0.0,
                            width: 0.0,
                            height: run.line_height,
                            text: String::new(),
                            source: None,
                            node_id: run.node_id,
                            font_size: run.font_size,
                            vertical_align: run.vertical_align.clone(),
                            is_ahem: run.is_ahem_font,
                            letter_spacing: 0.0,
                            margin_left: run.margin_left,
                            margin_right: run.margin_right,
                            padding_left: run.padding_left,
                            padding_right: run.padding_right,
                            margin_top: 0.0,
                            margin_bottom: 0.0,
                            baseline: run.font_size,
                            anchored_baseline_y: 0.0,
                        });
                        // R4299：padding_right 推进（§8.4，同 padding_left）
                        if run.padding_right > 0.0 {
                            current_x += run.padding_right;
                        }
                        if run.margin_right > 0.0 {
                            current_x += run.margin_right;
                        }
                        continue;
                    }

                    // 纯空白文本节点（collapse_whitespace 折叠后的单个空格）：
                    // 作为行内级盒之间的间距贡献一个空格宽度，使后续盒在放不下时正确换行。
                    // CSS Text §4.1：行首空白（当前行为空）被移除；
                    // 连续纯空白 run 折叠为单个空格（last_was_collapsible_ws）。
                    if words.is_empty() {
                        if !current_line.runs.is_empty() && !last_was_collapsible_ws {
                            // R5323（css-text-3 §4.1 phase-1：Any space immediately
                            // following another collapsible space—even one outside the
                            // boundary of the inline containing that space，provided both
                            // spaces are within the same inline formatting context—is
                            // collapsed to a single collapsible space）：纯空白 run 的空格
                            // 与上一内容词尾随空格同属一个空白序列——只保留前者的 advance。
                            // R5297 词臂前导空格门（!last_ended_collapsible_ws）的对偶补全，
                            // 本臂当时按「纯空白 run 路径不变」收窄未覆盖；
                            // `<span>X </span> <span>X </span>` 旧实现词间双计 2 空格
                            //（white-space-007 每行 4 X 共 3 行 vs chromium 5 X 2 行）。
                            // 仅吞 advance：owner/no_wrap 状态照常更新——断行机会治理
                            //（R5115 boundary_ws_break 经 last_ws_no_wrap）维持「序列最后
                            // 一个空格所属 run」口径，折行位不变、仅间距归一。
                            // preserve run 空格不可折叠，不参与序列。
                            let collapse_with_prev_trailing =
                                !run_preserve && runtime_flags::ws_seq_pure_run_collapse() && last_ended_collapsible_ws;
                            if !collapse_with_prev_trailing {
                                // R4233（css-text-4 #letter-spacing）：空格亦为字符单元——
                                // 词间纯空白 run / run 前导可折叠空格的 advance 同样计 ls
                                //（与 R4232 词尾空格同语义；旧实现漏计 → c542-letter-sp-001
                                // 行 6 span 后空格 advance 多 15px，词右移）。
                                // R5229（css-text-3 §8 word-separator）：空格 advance 同样计
                                // word_spacing——与 paint 侧 per-char 口径（text.rs
                                // is_word_separator(ch) += frag_word_spacing）及下方词尾空格
                                // 臂同模型；旧实现漏计 → c541-word-sp-001 div5 span 前空格
                                // 25 应 0（ws -1em）。
                                current_x += self.advance_of(' ', run.font_id, run.font_size, run.is_ahem_font)
                                    + run.letter_spacing
                                    + run.word_spacing;
                                // R5379：记录本次折叠序列保留的单空格 advance（行尾
                                // OOF 锚扣回用；序列后续空格被吞不覆盖此值）。
                                last_collapsible_ws_advance =
                                    self.advance_of(' ', run.font_id, run.font_size, run.is_ahem_font)
                                        + run.letter_spacing
                                        + run.word_spacing;
                            }
                            last_was_collapsible_ws = true;
                            last_content_owner = Some(run.node_id);
                            last_ended_collapsible_ws = true;
                            last_ws_no_wrap = run_no_wrap;
                        }
                        continue;
                    }
                    if has_leading_collapsible_space
                        && !current_line.runs.is_empty()
                        && !last_was_collapsible_ws
                        // R5297（css-text-3 §4.1 collapse 跨 inline 边界）：上一内容词以
                        // 可折叠空白收尾时，本 run 前导空格与之同属一个空白序列——只保留
                        // 前者的 advance（`z z <em> x` 旧实现双计 2 空格 20px，chromium 1 空格：
                        // c42-ibx-ht-000 实证 em 首词右移 20px 全行错位）。
                        && !last_ended_collapsible_ws
                    {
                        // R5229：run 首可折叠空格 advance 计 word_spacing（同上 §8 口径，
                        // paint 侧 per-char 同源）；c541-word-sp-001 div5 ` xx` 前导空格
                        // 25 应 0（ws -1em）。
                        current_x += self.advance_of(' ', run.font_id, run.font_size, run.is_ahem_font)
                            + run.letter_spacing
                            + run.word_spacing;
                    }
                    last_was_collapsible_ws = false;

                    // 在第一个词之前添加 margin-left
                    // R5068：负值同效（CSS 2.1 §8.3）——run 带水平 padding 时保持旧口径
                    //（≡ margin_right 臂同款补偿形态判据，word-space-transform-012）。
                    if run.margin_left > 0.0
                        || (runtime_flags::inline_neg_margin_on()
                            && run.margin_left < 0.0
                            && run.padding_left <= 0.0
                            && run.padding_right <= 0.0)
                    {
                        current_x += run.margin_left;
                    }
                    // R4357 临时诊断：ruby 悬挂模型 margin 落点追踪（ZW_DEBUG_IFC=1）。
                    if debug_ifc && run.margin_left > 0.0 {
                        eprintln!(
                            "[ifc-ruby] run text={:?} ml={} mr={} base_start_x={}",
                            run.text, run.margin_left, run.margin_right, current_x
                        );
                    }
                    // R3837：inline 水平 padding 参与 inline 轴推进（CSS2.1 §8.4）——
                    // 旧实现只建模垂直 padding，水平 padding 静默丢失（bidi-box-model-028/033：
                    // span padding-left:2em 的 40px 未推进后续内容）。行内所有词共享同一
                    // padding-left，仅在首词前推进一次。
                    if run.padding_left > 0.0 {
                        current_x += run.padding_left;
                    }

                    for (word_idx, word) in words.iter().enumerate() {
                        // R5165：首词消费原子盒后邻 GL 旗标（仅 run 首词与原子直邻；
                        // 后续词的邻接对象是本 run 前词，旗标失效）。
                        let atomic_next_gl = std::mem::take(&mut last_atomic_next_gl);
                        // CSS 2.1 §16.6.1：normal/nowrap 模式下行尾空格不渲染，不计入行宽。
                        // 将尾部空格从内容宽度中分离，仅作为词间距离使用。
                        // pre/pre-wrap 模式（preserve_whitespace）空格不可折叠，不剥离。
                        let (content_word, trailing_space_width) = if !run_preserve && word.ends_with(' ') {
                            let trimmed = word.trim_end_matches(' ');
                            let space_count = word.len() - trimmed.len();
                            // R4232（css-text-4 #letter-spacing）：空格亦为字符单元——每个空格
                            // 字符后的 ls 计入词间 advance（旧实现漏计 → 词间间距逐词短 30，
                            // c542-letter-sp-000 行 4-7 各词对依次左移 30/60/90）。
                            // R5229（css-text-3 §8 word-separator）：空格 advance 同样计
                            // word_spacing——跨 run 边界空格（前 run 尾词 + span 首词
                            // word_idx==0 无 lead_gap）此前整段丢 ws：c541-word-sp-001
                            // div4 .eight span 前空格 25 应 50（ws 25px，chromium 探针
                            // SP w=50.02）。同 run 词间由下方 lead_gap 携带 ws 的旧口径
                            // 一并撤销（本臂承接，避免双计），净 advance 不变。
                            let space_w = self.advance_of(' ', run.font_id, run.font_size, run.is_ahem_font)
                                * space_count as f32
                                + run.letter_spacing * space_count as f32
                                + run.word_spacing * space_count as f32;
                            (trimmed, space_w)
                        } else {
                            (word.as_str(), 0.0f32)
                        };
                        // R4400：强制断行标记判据用**原词**（split 为每个 `\n` 推入空串）——
                        // 纯空白词（如 whitespace-only run 的兜底词 "  "）经尾部空格剥离后
                        // content_word 也为空串，旧判据 `content_word.is_empty()` 把它误判为
                        // marker → 空白 run 后多推一个空行（pre-line-with-space separated
                        // 形态 `<i> </i><i>\n</i>` 3 行实证，应 2 行）。
                        let is_forced_break_marker = (run_preserve || run_break_at_newline) && word.is_empty();

                        // R1447：制表符（preserve 模式保留为 "\t" 片段）按 tab stop 推进
                        //（CSS Text 3 §4.1.3）——下一个 tab_size 倍数，非固定 tab_size 空格。
                        // tab stop 相对内容盒起点（0）；current_x 已含 text-indent/float/前置词宽，
                        // 故直接用作行内位置。tab 是空白：无 word-spacing/autospace 前导 gap，
                        // 贡献行高，渲染为不可见（空文本片段，宽度由 current_x 序列消费）。
                        if run_preserve && content_word == "\t" {
                            let space_advance = self.advance_of(' ', run.font_id, run.font_size, run.is_ahem_font);
                            let tab_unit = if self.tab_size_is_length {
                                self.tab_size.max(space_advance)
                            } else {
                                self.tab_size.max(1.0) * space_advance
                            };
                            let pos = current_x;
                            let next_stop = ((pos / tab_unit).floor() + 1.0) * tab_unit;
                            let tab_advance = (next_stop - pos).max(space_advance);
                            if run.line_height > current_line.height {
                                current_line.height = run.line_height;
                            }
                            current_line.runs.push(crate::inline::TextFragment {
                                ws_override: run.ws_override,
                                ruby_rt_ascent: 0.0,
                                glyph_ascent: 0.0,
                                glyph_descent: 0.0,
                                x: current_x,
                                y: 0.0,
                                width: tab_advance,
                                height: run.line_height,
                                text: String::new(),
                                source: None,
                                node_id: run.node_id,
                                font_size: run.font_size,
                                vertical_align: run.vertical_align.clone(),
                                is_ahem: run.is_ahem_font,
                                letter_spacing: 0.0,
                                margin_left: 0.0,
                                margin_right: 0.0,
                                padding_left: 0.0,
                                padding_right: 0.0,
                                margin_top: 0.0,
                                margin_bottom: 0.0,
                                baseline: run.font_size,
                                anchored_baseline_y: 0.0,
                            });
                            current_x += tab_advance;
                            last_was_collapsible_ws = false;
                            // R5161：tab 是空白——其后断行合法，不构成词中拼接。
                            last_word_last_char = Some('\t');
                            continue;
                        }

                        // CSS 2.1 §16.6.1：行首空格不渲染。
                        // 当前行首的第一个词如果以空格开头，去除前导空格。
                        let content_word =
                            if current_line.runs.is_empty() && !run_preserve && content_word.starts_with(' ') {
                                content_word.trim_start_matches(' ')
                            } else {
                                content_word
                            };
                        // CSS Text §3.1：pre/pre-wrap/pre-line 模式下，换行符 `\n` 是强制断行机会。
                        // split_into_words（preserve_whitespace 或 break_at_newline 模式）为每个 `\n`
                        // 推入空字符串作为强制换行标记——此处消费它：把当前行推入结果并开始新行（同 <br>）。
                        // 旧实现在此只对空词 continue，静默丢弃标记 → 多行 <pre> 塌缩为一行。
                        // pre-line（break_at_newline）：空白序列折叠但 `\n` 仍强制断行（CSS Text 3 §4.2）。
                        if is_forced_break_marker {
                            last_was_collapsible_ws = false;
                            // R4398（css-text-3 §white-space-phase-1）：强制断行消费点剥除
                            // 行尾可折叠空格 fragment——「collapsible spaces immediately
                            // preceding a sequent break are removed」。pre-line 的 ` \n`
                            // 空格词此前整词入行（25px Ahem 实证）→ 行宽 225 vs 200、span
                            // 红底外泄（pre-line-with-space-and-newline 8.07%）。preserve
                            // 语境（pre/pre-wrap）空格非可折叠，不剥（pre-wrap 行尾空格
                            // 走既有 hang 语义）。normal 模式行尾空格已由 phase-2 trim，
                            // 此处只补强制断行这一缺口。
                            if !run_preserve {
                                while let Some(last) = current_line.runs.last() {
                                    if last.text.is_empty() || !last.text.chars().all(char::is_whitespace) {
                                        break;
                                    }
                                    current_x = (current_x - last.width).max(0.0);
                                    current_line.runs.pop();
                                }
                            }
                            // R3786：块断行（FloatAnchor/BlockBreak）刚开启的新行上，紧随的
                            // `\n` 不再推空行盒（CSS2 §9.2.1.1 / CSS Text §5.2：块边界已提供
                            // 断行机会，断行机会不重复；007：`Line 3<float>\n` 的 float 闭标签
                            // 后换行在断行产物上再推 0 高幽灵行，占掉第 4 行的 clamp 预算）。
                            // 消费一次即清标志——真连续 `\n`（空行）仍照常推空行盒。
                            if last_push_was_block_break && current_line.runs.is_empty() {
                                last_push_was_block_break = false;
                                continue;
                            }
                            last_push_was_block_break = false;
                            // R4399：强制断行标记零宽 fragment——携带 run 的 ws_override 供
                            // inline_metric_storage 按（文本节点 id + owner 元素 id）存储，
                            // paint Path B 重收集据此恢复 pre-line 断行 identity。marker 词
                            // 零宽不产 fragment 时 Path B 的 ws_overrides 永不命中（非 Ahem
                            // 容器无 stored IFC 可走），paint 仍按折叠文本渲染不断行
                            //（pre-line-with-space-and-newline 8.07% 残差根因）。空文本零宽
                            // 对几何/paint 无扰（不更新行高，draw 空串 no-op）。
                            if let Some(ws) = run.ws_override
                                && !ws.preserve
                                && ws.break_at_newline
                            {
                                current_line.runs.push(TextFragment {
                                    ws_override: Some(ws),
                                    ruby_rt_ascent: 0.0,
                                    glyph_ascent: 0.0,
                                    glyph_descent: 0.0,
                                    x: current_x,
                                    y: 0.0,
                                    width: 0.0,
                                    height: 0.0,
                                    text: String::new(),
                                    source: None,
                                    node_id: run.node_id,
                                    font_size: run.font_size,
                                    vertical_align: run.vertical_align.clone(),
                                    is_ahem: run.is_ahem_font,
                                    letter_spacing: 0.0,
                                    margin_left: 0.0,
                                    margin_right: 0.0,
                                    padding_left: 0.0,
                                    padding_right: 0.0,
                                    margin_top: 0.0,
                                    margin_bottom: 0.0,
                                    baseline: run.font_size,
                                    anchored_baseline_y: 0.0,
                                });
                            }
                            let est_height = if current_line.height > 0.0 {
                                current_line.height
                            } else {
                                preserved_empty_line_strut
                            };
                            // R5322：`\n` 强制断行的空行写回 strut 行盒 height——旧实现
                            // 只推进 current_y 不写 height，块高按行盒 height 合计时
                            // 空行蒸发（white-space-008：green pre `\n\nX` 渲染 1 行
                            // vs red `<br/><br/>X` 3 行实证）。与 R1286 `<br>` 空行
                            //（下方 Br 臂 current_line.height = est_height）同构；
                            // 非空行 est_height ≡ current_line.height，写回恒等。
                            // marker 仅存在于 preserve/break_at_newline run（见上方
                            // split 标记产出），天然限于 preserve 语境；pre-line 的
                            // marker fragment 行由 R1476 裸空塌缩接管（既有口径，
                            // 不在本刀域）。kill-switch off = 不写回（height 0 蒸发，
                            // 精确回退旧行为）。
                            if crate::inline::runtime_flags::pre_newline_strut() {
                                current_line.height = est_height;
                            }
                            current_line.y = current_y;
                            self.lines.push(current_line);
                            last_word_on_line = false;
                            current_y += est_height;
                            current_line = LineBox {
                                y: f32::NAN,
                                height: 0.0,
                                runs: Vec::new(),
                                baseline_y: 0.0,
                                ascent: 0.0,
                                descent: 0.0,
                            };
                            current_line_had_oof_anchor = false;
                            // R3785：新行落位——float 推压（新行带与 float 排除带重叠且
                            // 可用宽 ≤ 0 → 下推到带底；CSS §9.5 行盒不与 float 重叠）。
                            let (_, avail0) = self.effective_content_area(current_y, default_line_height);
                            if avail0 <= 0.0 && !self.float_exclusions.is_empty() {
                                let pushed = self
                                    .float_exclusions
                                    .iter()
                                    .filter(|e| e.y < current_y + default_line_height && e.y + e.height > current_y)
                                    .map(|e| e.y + e.height)
                                    .fold(0.0f32, f32::max);
                                if pushed > current_y {
                                    current_y = pushed;
                                }
                            }
                            let (new_left, _) = self.effective_content_area(current_y, default_line_height);
                            current_x = new_left;
                            continue;
                        }
                        // 全空格词在行首不产生任何渲染
                        if content_word.is_empty() {
                            continue;
                        }
                        // R3786：本行已有真实内容词——块断行「不重复断行」豁免结束。
                        last_push_was_block_break = false;

                        // 基础宽度 + letter-spacing（仅基于内容字符，不含尾部空格）
                        let content_char_count = content_word.chars().count();
                        // R4231（css-text-4 #letter-spacing）：spacing applies **after each
                        // typographic character unit**（含词尾字符；trailing spacing 保留，
                        // css-text-4 已废除 css-text-3 的行尾裁剪语言）——word_width = ls×count。
                        // 旧 R1450 ls×(count-1)「仅词内相邻字母」致单字词（"x x"）/词尾间隙
                        // 全部丢间距（c542-letter-sp-000 行 4-7 条纹周期 30 应 60；
                        // letter-spacing-200 四盒自洽破坏：单行盒 count-1 vs 折行盒 count
                        // [本函数 line ~824 与 break-all 逐字符臂均为 count]）。
                        // 词间相邻字母（break-all/CJK 无空格相邻）的词尾 ls 已含于本式，
                        // 下方 adjacent_ls 前导补偿随之撤销（避免双计）。
                        let word_width =
                            self.advance_run_width(content_word, &run) + run.letter_spacing * content_char_count as f32;
                        if std::env::var("ZW_LS_TRACE").is_ok() {
                            eprintln!(
                                "[ZW_LS_TRACE] word={:?} ls={} count={} ww={}",
                                content_word, run.letter_spacing, content_char_count, word_width
                            );
                        }
                        // R1086：word-spacing 作为词间前导间隙（CSS：词与词之间的额外间距）。
                        // 旧实现把 word_spacing 计入 word_width → fragment.x（=current_x，置位前）
                        // 不含 gap，仅推进 current_x 给下一词，致本词 glyph 位缺 gap
                        //（word-spacing-007 第二 x @x=40，应 @136）。现改为置位前把 gap 加到
                        // current_x。行首词（word_idx==0 或换行后 runs 空）无前导 gap。
                        // R1215：text-autospace——相邻词（上一词不以空白结尾）在 ideograph↔letter
                        // /numeric 类别边界额外插 0.125em 前导 gap（CSS Text 4 §8）。
                        // R4231：adjacent_ls 补偿撤销——R1450 count-1 语义下词尾 ls 丢失需前导
                        // 补回；count 语义下词尾 ls 已含于上一词 word_width，此处再补即双计。
                        // R5229：word-spacing 项撤销——ws 改由词尾空格 advance 臂（css-text-3
                        // §8 word-separator 自身 advance）承载，同 run 词间净 advance 不变、
                        // 跨 run 边界不再丢失；无分隔符的相邻词（CJK per-char 裸词）本就
                        // 不应施 ws（§8 只作用于 word-separator 字符）。
                        let (autospace_gap, adjacent_ls) = if word_idx > 0 && !current_line.runs.is_empty() {
                            let prev_last = words.get(word_idx - 1).and_then(|w| w.chars().last());
                            let curr_first = content_word.chars().next();
                            match (prev_last, curr_first) {
                                (Some(pc), Some(cc)) if !pc.is_whitespace() && !cc.is_whitespace() => {
                                    (autospace_gap_for(pc, cc, self.text_autospace, run.font_size), 0.0)
                                }
                                _ => (0.0, 0.0),
                            }
                        } else {
                            (0.0, 0.0)
                        };
                        let mut lead_gap = if word_idx > 0 && !current_line.runs.is_empty() {
                            autospace_gap + adjacent_ls
                        } else {
                            0.0
                        };

                        // 计算当前行的有效可用宽度（扣除浮动排除区域）
                        let est_height = if current_line.height > 0.0 {
                            current_line.height
                        } else {
                            run.line_height.max(default_line_height)
                        };
                        let (mut left_offset, mut avail_width) = self.effective_content_area(current_y, est_height);

                        // R3785：float 垂直推压（CSS §9.5）——空行（行首）落在 float 排除
                        // 带内且可用宽被吃尽（avail ≤ 0）时，行位下推到该带底（行盒不与
                        // float 重叠；auto-015：300px float 占满 200px 容器 → 带内行全部
                        // 下推到 float 底）。仅 avail ≤ 0 触发（有剩余宽的环绕不推）。
                        if current_line.runs.is_empty() && avail_width <= 0.0 && !self.float_exclusions.is_empty() {
                            let pushed = self
                                .float_exclusions
                                .iter()
                                .filter(|e| e.y < current_y + est_height && e.y + e.height > current_y)
                                .map(|e| e.y + e.height)
                                .fold(0.0f32, f32::max);
                            if pushed > current_y {
                                current_y = pushed;
                                let (lo, aw) = self.effective_content_area(current_y, est_height);
                                left_offset = lo;
                                avail_width = aw;
                            }
                        }

                        // 调整 current_x 到浮动排除区域之后（仅在行首且无 text-indent 时）
                        if current_line.runs.is_empty() && self.text_indent >= 0.0 && current_x < left_offset {
                            current_x = left_offset;
                        }

                        // 检查当前行是否放得下（含前导 word-spacing gap）
                        // R4370（css-text-3 §5 phase-2）：pre-wrap 行尾保留空格 hang——
                        // 空格词触线时不换行、原位放置（advance 越出行盒 = hang，
                        // 背景/墨迹由 paint 正常绘制；trailing-ideographic-space-* 族：
                        // chromium 实证空间序列停留首行悬挂，其余内容换行）。空格词 =
                        // 纯空白片段（ASCII " " 独立片段 / U+3000 per-char 分词片段）。
                        // 仅 PreWrap（break-spaces 空格为真实 advance 逐格换行，语义不同）。
                        // R4372：normal 模式 U+3000 词同样行尾 hang——U+3000 非 document
                        // white space 不可折叠（is_collapsible_ws 排除），phase-2 不 trim
                        // → 悬挂（trailing-ideographic-space-017..025 族；R4347 park 复评
                        // 落地，−7 墙经 ruby-overhang 模型 + 度量同源四幕后新鲜 A/B 核对）。
                        // 仅 normal（!run_preserve）：break-spaces 的 U+3000 为真实 advance
                        // 逐格换行（hang 臂首版误罩致 007/015 翻红，实证后收窄）。
                        let is_ws_word = !content_word.is_empty() && content_word.chars().all(char::is_whitespace);
                        let is_ideographic_space_word =
                            !content_word.is_empty() && content_word.chars().all(|c| c == '\u{3000}');
                        let hang_trailing_space =
                            (run_preserve && is_ws_word && run.ws_override.is_some_and(|ws| ws.hang_trailing))
                                || (is_ideographic_space_word && !run_preserve);
                        // R5115（css-text-3 §5.5）：词前断点治理——内容词的跨 run
                        // 边界（上一 run 尾空格 + 本 run 首词）由**空格所属 run**
                        // 治理；空白词与本 run 内部按自身 no_wrap。
                        // mixed-001：空白词（pre 保留空格/nowrap 内空格）误用边界
                        // 治理曾 26.20% 翻红，空白词门修复。
                        let word_is_ws = !content_word.is_empty() && content_word.chars().all(char::is_whitespace);
                        let boundary_ws_break =
                            !word_is_ws && last_ended_collapsible_ws && last_content_owner != Some(run.node_id);
                        // R5161（css-text-3 §5.2 / UAX#14）：跨 run 词中拼接边界无软
                        // 换行机会。旧实现逐 run 独立断行——`PASS<span>FAIL</span>` 的
                        // S|F 边界（无空白相邻的字母对）被当断点，FAIL 误折第 2 行
                        // （contain-paint-047 族：4ch 容器内红底外露 4.83%；chromium
                        // 单行横向溢出被 contain:paint 裁净）。判据镜像 run 内分词
                        // （collapse_split_words）：断点仅存在于空白与 CJK/SEA per-char
                        // 字符侧（is_per_char_break_script），相邻字母对（AL×AL 禁断）
                        // 拼接为同一不可拆单元，随前词横向溢出。空白词、行尾可折叠空白
                        // 之后（boundary_ws_break 已治理）、同行无前词（原子盒后/换行后）
                        // 均不适用；CJK 跨 run 断行保持。FIXME: UAX#14 全类别——连字符
                        // （HY，其后可断）等标点边界暂按 run 内分词同口径（不断），与
                        // run 内行为一致；RTL 逐字符 parity 视觉序近似逻辑序邻接。
                        let cross_run_glue = runtime_flags::cross_run_glue()
                            && !word_is_ws
                            && !last_ended_collapsible_ws
                            // run 首可折叠空白（白空格在文档序位于边界处，只是归属新
                            // run 开头）：断点在该空白之后，等同空白边界，不 glue
                            //（white-space-mixed-001：pre 容器 `…x` + normal span
                            // ` xxxxx` 的行满折行被误禁，19em 溢出搅乱图案）。
                            && !has_leading_collapsible_space
                            && last_word_last_char.is_some_and(|c| !c.is_whitespace())
                            && last_content_owner.is_some()
                            && last_content_owner != Some(run.node_id)
                            && last_word_on_line
                            && !last_word_last_char.is_some_and(is_per_char_break_script)
                            && !content_word.chars().next().is_some_and(is_per_char_break_script);
                        let wrap_allowed = if boundary_ws_break {
                            !last_ws_no_wrap
                        } else {
                            !run_no_wrap && !cross_run_glue
                        };
                        // R5165（css-text-3 §5.5 line-break-details + UAX #14）：原子盒后
                        // 直邻 GL/WJ/ZWJ 类字符（U+00A0 例外）——原子与该字符间无软换行
                        // 机会，后随首词不因 fit 门折入新行（随原子横向溢出，chromium 同；
                        // line-breaking-atomic-004/019：NNBSP/FIGURE SPACE 后词误折第 2
                        // 行露红底）。word_idx==0 = 仅首词与原子直邻。
                        let atomic_gl_first_word =
                            runtime_flags::atomic_gl_no_break() && atomic_next_gl && word_idx == 0;
                        // R5240（CSS2 §9.5 rule 8「shortened line box」）：行首词放不下
                        // float 缩短后的剩余带宽（0 < avail < 词宽，R3785 只盖 avail≤0）
                        // → 同 R4234 行首原子盒下绕：行位下移到最早结束的重叠 float 带
                        // 底重算，直到放得下或不再与 float 重叠。旧行为行首词永不折行
                        //（fit 门 !runs.is_empty() 守卫）→ 强放缩短带溢出（floats-132：
                        // 160px 词在 float 缩短的 140px 首行强放，满宽第二行本可容纳）。
                        // 行首 x 同 R4234 按下移后新带重算（FloatAnchor 预置的是旧带
                        // left_offset，只调大会保留 stale 值 → 词落回 float 右侧）。
                        if runtime_flags::first_word_float_fit()
                            && !hang_trailing_space
                            && wrap_allowed
                            && !atomic_gl_first_word
                            && current_line.runs.is_empty()
                            && word_width > avail_width
                            && !self.float_exclusions.is_empty()
                        {
                            let (new_y, lo, aw) = self.shift_new_line_below_floats(current_y, est_height, word_width);
                            current_y = new_y;
                            left_offset = lo;
                            avail_width = aw;
                            current_x = self.text_indent.max(left_offset);
                        }
                        // R5325：balance 规划断点——plan 命中（行非空）优先于贪心
                        // fit 门，把 DP 选定的词界落成推行（与下方 fit 门断行同构：
                        // 行首词自然跳过；规划面保证该位为合法软换行点、本行剩余词
                        // 在新行继续贪心收尾）。
                        if !current_line.runs.is_empty()
                            && balance_plan.as_ref().is_some_and(|p| p.contains(&(item_idx, word_idx)))
                        {
                            current_line.y = current_y;
                            self.lines.push(current_line);
                            current_y += est_height;
                            current_line = LineBox {
                                y: f32::NAN,
                                height: 0.0,
                                runs: Vec::new(),
                                baseline_y: 0.0,
                                ascent: 0.0,
                                descent: 0.0,
                            };
                            current_line_had_oof_anchor = false;
                            let (new_left, _) = self.effective_content_area(current_y, est_height);
                            current_x = new_left;
                            lead_gap = 0.0;
                        }
                        if !hang_trailing_space
                            && wrap_allowed
                            && !atomic_gl_first_word
                            // R5402（css-text-3 §letter-spacing「not applied at the start/end
                            // of a line」）：fit 门赦免词尾字符的 ls——词在「不计其行尾 ls」时
                            // 放得下则不折行（折行后词尾 ls 由 R4231 行末裁剪臂从片段宽剪除，
                            // 行宽/对齐语义一致）；行内非末词 current_x 仍按全宽（count 语义）
                            // 推进，行内施加不受影响。旧门把行尾 ls 计入行宽 → 提前折行
                            //（letter-spacing-200 盒 1「12三」应为恰 5em 一行，旧折成
                            // 「12」+「三…」行数膨胀）。kill-switch
                            // `ZW_LS_LINE_END_FIT=0`（default-on）回退旧门。
                            && current_x + lead_gap + word_width
                                - (if runtime_flags::ls_line_end_fit() { run.letter_spacing } else { 0.0 })
                                > left_offset + avail_width
                            && !current_line.runs.is_empty()
                        {
                            // 当前行放不下，开始新行
                            current_line.y = current_y;
                            self.lines.push(current_line);
                            current_y += est_height;
                            current_line = LineBox {
                                y: f32::NAN,
                                height: 0.0,
                                runs: Vec::new(),
                                baseline_y: 0.0,
                                ascent: 0.0,
                                descent: 0.0,
                            };
                            current_line_had_oof_anchor = false;
                            // 新行重新计算浮动偏移
                            let (mut new_left, new_avail) = self.effective_content_area(current_y, run.box_height());
                            // R5469（CSS2 §9.5 rule 8「shortened line box too small to
                            // contain any further content → shifted downward until it
                            // either fits or there are no more floats present」）：fit 门
                            // 断行开出的新行首词放不下 float 缩短后的新带时同 R5240 下绕——
                            // R5240 只在 loop-head 空行臂生效，fit 门 fall-through 开的新行
                            // 不经 loop-head 重评，行首词原地强放缩短带溢出（c5525-fltmrgn
                            // -000 test3：float 左 margin-top+left 30/30 时 float 带底 75，
                            // y60 新行带 15px 强放 30px 词溢出，chromium 下绕带底满宽整行，
                            // p 高 90→105）。与 loop-head R5240 共用 kill-switch
                            // `ZW_FIRST_WORD_FLOAT_FIT=0`。
                            if runtime_flags::first_word_float_fit()
                                && !hang_trailing_space
                                && wrap_allowed
                                && !atomic_gl_first_word
                                && new_avail < word_width
                                && !self.float_exclusions.is_empty()
                            {
                                let (new_y, lo, _) =
                                    self.shift_new_line_below_floats(current_y, run.box_height(), word_width);
                                current_y = new_y;
                                new_left = lo;
                            }
                            current_x = new_left;
                            lead_gap = 0.0; // 行首词无前导 gap
                        }
                        // 应用前导 gap 到 current_x（本词 glyph 位 = current_x，含 gap）
                        current_x += lead_gap;

                        // 计算当前有效宽度（可能在换行后更新）
                        let (_, avail_w) =
                            self.effective_content_area(current_y, current_line.height.max(run.box_height()));

                        // overflow-wrap: break-word / anywhere 或 word-break: break-all
                        let need_char_break = !run_no_wrap
                            && (self.break_word || self.word_break == WordBreakMode::BreakAll)
                            && current_x + word_width > current_x + avail_w
                            && !content_word.is_empty();
                        if need_char_break {
                            let fragment_height = run.line_height;
                            let chars: Vec<char> = content_word.chars().collect();
                            let mut partial_x = current_x;

                            for (ci, ch) in chars.iter().enumerate() {
                                let ch_width = self.advance_of(*ch, run.font_id, run.font_size, run.is_ahem_font)
                                    + run.letter_spacing;
                                let text = ch.to_string();
                                let source = source_cursor.take_source(&text);
                                let (frag_glyph_ascent, frag_glyph_descent) = run.fragment_glyph_verticals(&text);

                                let (_, avail) =
                                    self.effective_content_area(current_y, current_line.height.max(run.box_height()));
                                let line_limit = current_line.runs.first().map_or(partial_x, |r| r.x) + avail;

                                if partial_x + ch_width > line_limit && ci > 0 {
                                    // 当前行满了，开始新行
                                    current_line.y = current_y;
                                    self.lines.push(current_line);
                                    current_y += fragment_height;
                                    current_line = LineBox {
                                        y: f32::NAN,
                                        height: 0.0,
                                        runs: Vec::new(),
                                        baseline_y: 0.0,
                                        ascent: 0.0,
                                        descent: 0.0,
                                    };
                                    current_line_had_oof_anchor = false;
                                    let (new_left, _) = self.effective_content_area(current_y, fragment_height);
                                    partial_x = new_left;
                                }

                                current_line.runs.push(TextFragment {
                                    ws_override: run.ws_override,
                                    ruby_rt_ascent: run.ruby_rt_ascent,
                                    glyph_ascent: frag_glyph_ascent,
                                    glyph_descent: frag_glyph_descent,
                                    x: partial_x,
                                    y: 0.0,
                                    width: ch_width,
                                    height: fragment_height,
                                    text,
                                    source,
                                    node_id: run.node_id,
                                    font_size: run.font_size,
                                    vertical_align: run.vertical_align.clone(),
                                    is_ahem: run.is_ahem_font,
                                    letter_spacing: run.letter_spacing,
                                    margin_left: run.margin_left,
                                    margin_right: run.margin_right,
                                    padding_left: run.padding_left,
                                    padding_right: run.padding_right,
                                    margin_top: 0.0,
                                    margin_bottom: 0.0,
                                    baseline: run.font_size,
                                    anchored_baseline_y: 0.0,
                                });

                                partial_x += ch_width;
                                // 行盒高度需容纳 inline 元素的完整盒体（含 padding+border）
                                // R4374：回退链垂直度量（glyph_ascent+glyph_descent）参与行盒
                                // 高度（CSS2 §10.8.1 chromium 各 inline box 按实际使用字体度量
                                // 分布——CJK 回退字体 1.448em 撑开行盒，16px 行距 24px vs 主字体
                                // strut 19px 实证；gate 关闭恒 0 = 旧行为）。
                                current_line.height = current_line
                                    .height
                                    .max(run.box_height())
                                    .max(frag_glyph_ascent + frag_glyph_descent);
                            }
                            // T2（2026-10-13）：char-break 分支与正常分支（下方
                            // `current_x += word_width + trailing_space_width`）同口径——
                            // 词尾空格已在 :238-250 剥离为 trailing_space_width，此处
                            // 必须加回作词间 advance，否则断词词与后继词相贴
                            //（break-word 长词后丢空格，test_e3 实证）。
                            current_x = partial_x + trailing_space_width;
                            // R5161：断词产物同真实词——末字符参与跨 run 邻接判定。
                            last_word_last_char = content_word.chars().last();
                            last_word_on_line = true;
                        } else {
                            let fragment_height = run.line_height;
                            let (frag_glyph_ascent, frag_glyph_descent) = run.fragment_glyph_verticals(content_word);
                            // word_width 已不含尾部空格（在上方剥离），直接用作可视宽度
                            // 尾部空格作为词间距离添加到 current_x
                            current_line.runs.push(TextFragment {
                                ws_override: run.ws_override,
                                ruby_rt_ascent: run.ruby_rt_ascent,
                                glyph_ascent: frag_glyph_ascent,
                                glyph_descent: frag_glyph_descent,
                                x: current_x,
                                y: 0.0,
                                width: word_width,
                                height: fragment_height,
                                text: content_word.to_string(),
                                source: source_cursor.take_source(content_word),
                                node_id: run.node_id,
                                font_size: run.font_size,
                                vertical_align: run.vertical_align.clone(),
                                is_ahem: run.is_ahem_font,
                                letter_spacing: run.letter_spacing,
                                margin_left: run.margin_left,
                                margin_right: run.margin_right,
                                padding_left: run.padding_left,
                                padding_right: run.padding_right,
                                margin_top: 0.0,
                                margin_bottom: 0.0,
                                baseline: run.font_size,
                                anchored_baseline_y: 0.0,
                            });

                            // R5115：词级 owner/结尾空白态更新（边界判定消费于下一词）。
                            last_content_owner = Some(run.node_id);
                            last_ended_collapsible_ws = trailing_space_width > 0.0;
                            if trailing_space_width > 0.0 {
                                last_ws_no_wrap = run_no_wrap;
                            }
                            // R5161：末字符供跨 run 词中拼接判定（空白词尾即空白，自然豁免）。
                            last_word_last_char = content_word.chars().last();
                            last_word_on_line = true;
                            current_x += word_width + trailing_space_width;
                            // 行盒高度需容纳 inline 元素的完整盒体（含 padding+border）
                            // R4359（css-ruby-1）：ruby 注音行高（rt 0.5em 行盒）参与行盒高度
                            // ——chromium 行距 35 = base 23.3 + rt 11.7 实证（model gate 内非零）。
                            // R4374：回退链垂直度量同门（glyph_ascent+glyph_descent，gate 关恒 0）。
                            current_line.height = current_line
                                .height
                                .max(run.box_height() + run.ruby_rt_ascent.abs())
                                .max(frag_glyph_ascent + frag_glyph_descent);
                        }
                    }

                    // 在最后一个词之后添加 margin-right
                    // R5068（CSS 2.1 §8.3）：负值同效——但 run 带水平 padding 时保持旧
                    // 口径（padding/margin 抵消补偿形态，word-space-transform-012 .mbp
                    // 族 corpus 锁定旧净值）。
                    if run.margin_right > 0.0
                        || (runtime_flags::inline_neg_margin_on()
                            && run.margin_right < 0.0
                            && run.padding_left <= 0.0
                            && run.padding_right <= 0.0)
                    {
                        current_x += run.margin_right;
                    }
                    // R3837：inline 水平 padding 右侧推进（CSS2.1 §8.4，同 padding_left）。
                    if run.padding_right > 0.0 {
                        current_x += run.padding_right;
                    }
                }
                InlineItem::InlineBlock(box_info) => {
                    // inline-block 是原子盒，不可拆分
                    let box_width = box_info.width;
                    let box_height = box_info.height;
                    // CSS：inline-block 的 margin box 参与行内格式化——margin_left/right
                    // 推进水平位置，margin_top/bottom 计入行盒高度，margin_top 偏移盒 Y。
                    // （R5417 提升至 fit 门之前：fit 占位需同口径 ml/mr。）
                    let (m_left, m_right, m_top, m_bot) = (
                        box_info.margin_left,
                        box_info.margin_right,
                        box_info.margin_top,
                        box_info.margin_bottom,
                    );
                    // 行内级盒打破了可折叠空白的连续性
                    last_was_collapsible_ws = false;
                    // R5317（css-text-3 §4.1 collapse + §4.2 atomic inline）：原子盒中断
                    // 可折叠空白序列——前 run 尾随空格与后 run 前导空格分属两个序列，
                    // 各自保留 advance（chromium `xxxx <img> xxxx` 双空格均计）。旧实现
                    // 不复位 R5297 旁带，后 run 前导空格被同序列去重吞掉（c44-ln-box-001
                    // img 后文本 x−10、img2 x283 应 293）。inline 元素（em/span 非原子）
                    // 边界同序列语义不变（R5297 判例零扰动）。
                    last_ended_collapsible_ws = false;
                    // R5161：原子盒断开词中拼接邻接——盒前词与盒后词不直接相邻。
                    last_word_last_char = None;
                    // R5165：后邻 GL 旁带供下一 run 首词的折行抑制（§5.5 原子-GL 禁断）。
                    last_atomic_next_gl = box_info.next_char_gl;
                    // R3786：本行将有真实内容——块断行「不重复断行」豁免结束。
                    last_push_was_block_break = false;

                    let est_height = if current_line.height > 0.0 {
                        current_line.height
                    } else {
                        box_height.max(default_line_height)
                    };
                    let (mut left_offset, mut avail_width) = self.effective_content_area(current_y, est_height);

                    // R4234（CSS2 §9.5 rule 8「shortened line box」）：行首原子盒放不下
                    // float 缩短后的可用宽（0 < avail < 盒宽，非 avail≤0 的 R3785 臂）时，
                    // 行位下移到最早结束的重叠 float 带底重算，直到放得下或不再与 float
                    // 重叠（c414-flt-fit-001：2×100 float 挡路 → 100px img 下移到 p3 右侧
                    // 空槽，旧实现溢出在 left_offset 处与 float 重叠）。无重叠 float（纯
                    // 容器溢出）保持旧行为。行首 x 统一在下移后的新 left_offset 处对齐。
                    if !self.no_wrap
                        && current_line.runs.is_empty()
                        && !self.float_exclusions.is_empty()
                        && box_width > avail_width
                    {
                        let (new_y, lo, aw) = self.shift_new_line_below_floats(current_y, est_height, box_width);
                        current_y = new_y;
                        left_offset = lo;
                        avail_width = aw;
                        // 行首 x = max(text-indent, 下移后带左缘)——FloatAnchor/断行可能
                        // 已把 current_x 预置到**旧 y 带**的 left_offset（200），下移后须
                        // 重算而非只调大（max 会保留 stale 值 → img 落回 float 右侧）。
                        current_x = self.text_indent.max(left_offset);
                    }

                    // 检查当前行是否放得下（当行非空时）
                    // R5417（CSS2 §10.3.5 inline-block margin box 参排 + §9.4.2）：fit 门
                    // 占位 = margin box（= ml + border box + mr，与下方 placement advance
                    // 同口径，含负 margin 符号语义 R5068）——旧径只计 border box，原子横
                    // margin 越出行缘不折行、强留本行横向溢出（flexbox_first-line ref 页
                    // li5：li4 margin-box 终点 714 + border box 191.2 = 905.2 ≤ 908 旧门
                    // 「放得下」，margin box 969.2 > 908 应折——flex 侧 margin box 参排
                    // 正确折行，双页 4/4 vs 5/3 恒红）。
                    // kill-switch `ZW_ATOMIC_MARGIN_BOX_FIT=0` 回退 border box 口径。
                    let atomic_fit_width = if runtime_flags::atomic_margin_box_fit() {
                        m_left + box_width + m_right
                    } else {
                        box_width
                    };
                    // R5165（css-text-3 §5.5 line-break-details + UAX #14）：前邻原始字符
                    // 属 GL/WJ/ZWJ 类（U+00A0 例外，InlineBlockBox::prev_char_gl 旁带）——
                    // 原子与该字符间无软换行机会，fit 门不折行，随前词横向溢出（chromium
                    // 同；line-breaking-atomic-003/018：NNBSP/FIGURE SPACE 后原子被误挤
                    // 第 2 行、透明 span 露红底 2.0833%）。
                    if !self.no_wrap
                        && !(runtime_flags::atomic_gl_no_break() && box_info.prev_char_gl)
                        && current_x + atomic_fit_width > left_offset + avail_width
                        && !current_line.runs.is_empty()
                    {
                        // 当前行放不下，开始新行
                        current_line.y = current_y;
                        self.lines.push(current_line);
                        last_word_on_line = false;
                        current_y += est_height;
                        current_line = LineBox {
                            y: f32::NAN,
                            height: 0.0,
                            runs: Vec::new(),
                            baseline_y: 0.0,
                            ascent: 0.0,
                            descent: 0.0,
                        };
                        current_line_had_oof_anchor = false;
                        let (new_left, _) = self.effective_content_area(current_y, box_height);
                        current_x = new_left;
                        // R5216（CSS2 §9.5 rule 8）：断行产生的新空行同样按 R4234 下绕——
                        // 断行只保证原子盒离开前行 y 带，新行 y 带仍可能被 float 缩到放
                        // 不下（floats-wrap-top-below-inline-002l/r：行 2 带 50..100 被
                        // float 左缘 150/右缘 100 夹击 avail=0，span2 滞留 (150,50)/
                        // (300,50) 与 float 重叠；chromium 下绕到 float 底 y=150 行首
                        // (0,150)）。行首 x 同 R4234 须按新带重算（new_left 是旧带产物）。
                        if runtime_flags::atomic_postbreak_float_fit()
                            && !self.float_exclusions.is_empty()
                            && box_width > self.effective_content_area(current_y, est_height).1
                        {
                            let (new_y, lo, _) = self.shift_new_line_below_floats(current_y, est_height, box_width);
                            current_y = new_y;
                            current_x = self.text_indent.max(lo);
                        }
                    }

                    // inline-block 片段不使用 font_size，设为 0
                    current_x += m_left;
                    current_line.runs.push(TextFragment {
                        ws_override: None,
                        ruby_rt_ascent: 0.0,
                        glyph_ascent: 0.0,
                        glyph_descent: 0.0,
                        x: current_x,
                        y: 0.0,
                        width: box_width,
                        height: box_height,
                        text: String::new(),
                        source: None,
                        node_id: box_info.node_id,
                        font_size: 0.0,
                        vertical_align: box_info.vertical_align.clone(),
                        is_ahem: false,
                        letter_spacing: 0.0,
                        margin_left: m_left,
                        margin_right: m_right,
                        padding_left: 0.0,
                        padding_right: 0.0,
                        margin_top: m_top,
                        margin_bottom: m_bot,
                        baseline: box_info.baseline,
                        anchored_baseline_y: 0.0,
                    });

                    current_x += box_width + m_right;
                    current_line.height = current_line.height.max(box_height + m_top + m_bot);
                }
                InlineItem::OofAnchor(oid) => {
                    // R5166：记录行内流静态位（css-position-3 §static-position）——消费点
                    // 行内光标 x（假想 inline 盒 margin-box 左缘）+ 当前行盒顶 y（行构建期
                    // current_y = 行顶，push 时 line.y 同值）。零宽不断行：OOF 不参与行内
                    // 布局（css-position-3 §4.1），不触空白折叠/断行状态（对照 FloatAnchor
                    // 的断行语义）。abspos 后处理 fix_abspos_inline_static_position 消费。
                    // FIXME(line-breaking-019)：行尾空白邻接的锚未随软断行迁移到新行行首
                    //（test20 组 ref 形态），先行落位为本行行尾位。
                    if let Some(container) = self.container_node_id {
                        // R5379：行尾空白邻接的锚（last_was_collapsible_ws + 预扫行尾
                        // 语义）扣回折叠序列保留的单空格 advance——行尾可折叠空白
                        // phase-2 移除后假想盒位 = 塌缩后光标（WPT
                        // remove-block-between-inline-and-abspos：inline-block 后空白
                        // + display:none 隔断移除，锚 104 应 100）。
                        let line_end = oof_line_end_semantics.get(&item_idx).copied().unwrap_or(false);
                        let anchor_x = if last_was_collapsible_ws && line_end {
                            current_x - last_collapsible_ws_advance
                        } else {
                            current_x
                        };
                        self.oof_static_positions.insert(oid, (container, anchor_x, current_y));
                    }
                    current_line_had_oof_anchor = true;
                }
                InlineItem::Br | InlineItem::BlockBreak | InlineItem::FloatAnchor(_) => {
                    // 强制换行：将当前行推入结果，开始新行
                    // Br 总是产生一个换行，即使当前行为空
                    last_was_collapsible_ws = false;
                    // R5165：断行/浮动锚打断原子-GL 直邻（下一行行首无 fit 门）。
                    last_atomic_next_gl = false;
                    // R3784：FloatAnchor 记录 float 锚 y = **最后一个含前文内容的行盒顶**
                    //（CSS §9.5.1 规则 5：float outer top 不得高于源序前文内容所在行盒的
                    // 顶）。行首空行（FloatAnchor/BlockBreak 刚断行、current_line 空）时
                    // = current_y − 上一个被推行盒的高；行中（float 在同一行 inline 内容后）
                    // = current_y − 当前行高（floats-006：X 与 float 同行 → 锚 = 行顶 0，
                    // float 不下推）。
                    if let InlineItem::FloatAnchor(fid) = &item {
                        // 行中（同前文 inline 内容共行）→ 锚 = 当前行盒顶（floats-006：
                        // X 与 float 同行 → 锚 0）；行首空行（前文以断行收尾）→ 锚 =
                        // current_y = 下一空行槽顶（auto-015：L1-L4 后的 float 锚 128，
                        // 占 L5 的槽，L5 被推过 clamp 边界 → float 与 L5 均隐藏）。
                        // 例外：**前一条目也是 float**（连续 float，floats-006 的 f2）——
                        // 行首空行是 f1 的 FloatAnchor 推行的产物，f2 与 f1 同源序行槽，
                        // 锚继承前 float（0），非推进后的 current_y。
                        let anchor_y = if current_line.runs.is_empty() {
                            if last_push_was_float_anchor {
                                last_float_anchor_y
                            } else {
                                current_y
                            }
                        } else {
                            // R5324（CSS2 §9.5 + bugzilla 488725）：行中 float 且当前行
                            // **由 nowrap 内容溢出**（剩余带宽 < 0 且行片段 no_wrap，
                            // float-nowrap-1：290px nowrap 文本于 80px 容器后接 float）→
                            // float 不与该行共行，锚 = 本臂尾随推行后的下一行槽顶
                            //（current_y + est，与下方推行的 est_height 同式同态：
                            // FloatAnchor 路径两者间不改 current_line.height）；chromium
                            // 实证 float 降行（headless 截图：文本行下方蓝块）。
                            // 非 nowrap 行溢出不降（stack-floats-003 钉：其第二行 advance
                            // 120 含既有空白折叠偏差 20px，chromium 语义 remaining=0 共行；
                            // nowrap ∧ 溢出合取门对该类偏差免疫）。剩余 ≥ 0 维持共行锚
                            //（floats-006：X 与 float 同行 → 锚 = 行顶 0）。
                            let descent_est = if current_line.height > 0.0 {
                                current_line.height
                            } else {
                                default_line_height
                            };
                            let (band_left, band_width) = self.effective_content_area(current_y, descent_est);
                            let line_nowrap = current_line
                                .runs
                                .iter()
                                .any(|f| f.ws_override.map_or(self.no_wrap, |w| w.no_wrap));
                            let saturated = runtime_flags::float_line_overflow_descent()
                                && line_nowrap
                                && band_left + band_width - current_x < 0.0;
                            if saturated {
                                current_y + descent_est
                            } else {
                                (current_y - current_line.height).max(0.0)
                            }
                        };
                        self.float_anchor_ys.insert(*fid, anchor_y);
                        last_float_anchor_y = anchor_y;
                        // 锚行号 = float 将落入的行盒 index = 已推行数（行首空行时 float
                        // 落下一行 = lines.len()；行中时 float 同行 = 当前行 index
                        // = lines.len()）。clamp 后隐藏判据用。
                        let anchor_idx = self.lines.len();
                        self.float_anchor_line_idxs.insert(*fid, anchor_idx);
                        last_push_was_float_anchor = true;
                        // R5473（CSS2 §9.5 float 离流盒）：**行中** float 锚不产生换行
                        // ——后继 inline 内容留原行续排（行内带消费机制已把前文推到带
                        // 右侧，后文无碰撞时同行相接）。chromium oracle 定谳（001b 形
                        // `<span>Hello<span float/></span>Kitty`："HelloKitty" 同行
                        // x≈50 起＝ZW 旧径 Kitty 掉行 1 独有缺陷）。R3784「语义同
                        // BlockBreak」为借推行机制的权宜（锚行号/空行判定现成），非
                        // spec 决策。**行首锚**（空行）不在此跳过——落 R3779b 臂同效果
                        //（不推行）且必须经其 current_x 带左缘重锚（003l 形 s1 落带
                        // 右侧依赖该重锚，跳过则 s1/s2 滞留 x=0 与 float 重叠）。
                        // 锚记录照旧（行中锚 = 当前行顶）；R3786 块断行旗仅对真推行的
                        // Br/BlockBreak 成立。连续 float 锚继承保留。
                        if runtime_flags::float_anchor_no_break()
                            && !(current_line.runs.is_empty() && current_line.height <= 0.0)
                        {
                            continue;
                        }
                    } else {
                        last_push_was_float_anchor = false;
                    }
                    // R3779b：BlockBreak（block/float 子代理断行）在**行首空行**上不推 0 高
                    // 行盒——空行仅作 current_x/current_y 光标推进，无内容可断（CSS2 §9.2.1.1
                    // 匿名块拆分无 line box；float 脱流 §9.5 同理）。旧实现照 push → 幽灵
                    // 0 高行占据 line-clamp 预算（line-clamp-with-floats-001 cap=4 只剩 3 行
                    // 真文本）。Br 保持旧行为（真 <br> 的空行有 strut，R1286）。
                    if !matches!(item, InlineItem::Br) && current_line.runs.is_empty() && current_line.height <= 0.0 {
                        let (new_left, _) = self.effective_content_area(current_y, default_line_height);
                        current_x = new_left;
                        continue;
                    }
                    let est_height = if current_line.height > 0.0 {
                        current_line.height
                    } else {
                        default_line_height
                    };
                    // R1286：Br 结束的**空行**（无文本片段，如 `<p><br></p>` / `<p><br>text</p>`
                    // 的首空行）须有 strut 高度（line-height），否则 IFC 把空行计 0 高致
                    // 容器塌缩（chromium 给空 line box 一行 line-height，CSS §10.8.1 strut）。
                    // est_height 已是 strut（default_line_height）；非空行（含文本，height>0）
                    // 不受影响。与 R1285（br 在 block 间的 taffy min-height）正交——本处管
                    // br 在 IFC 内（p>br 等）的空行。kill-switch `ZW_BR_IFC_LINE=0`（default-on）。
                    // R5415：**OOF 锚空行**（唯一流内容 = OofAnchor + Br）strut 取容器 used
                    // line-height（R5298 捕获；preserved_empty_line_strut 内建 Path B 空
                    // styles/显式 0 回退 20px）——OOF 锚零宽不占行高域（css-position-3 §4.1
                    // OOF 不参与行内布局；css-inline-3 §5.2.2 线盒高不计 OOF 盒），行高
                    // = strut 而非 20px legacy（abspos-block-level-001 ref 页：锚行 20 vs
                    // test 页文本行 18 → 全页 +2px 错位，chromium oracle 双页均 18px 单行
                    // 截图实证）。门收窄到锚空行：R5322 判例（非 preserve br 空行全量换
                    // strut → ruby-align-001/001a 0.77→1.02 越阈翻红）不触——ruby 页行内
                    // 容非 OOF 锚。kill-switch `ZW_OOF_ANCHOR_LINE_STRUT=0` 回退 20px。
                    let br_empty_line =
                        matches!(item, InlineItem::Br) && current_line.height <= 0.0 && runtime_flags::br_ifc_line();
                    if br_empty_line {
                        current_line.height = if current_line_had_oof_anchor && runtime_flags::oof_anchor_line_strut() {
                            preserved_empty_line_strut
                        } else {
                            est_height
                        };
                    }
                    let br_strut_height = current_line.height;
                    current_line.y = current_y;
                    self.lines.push(current_line);
                    last_word_on_line = false;
                    current_y += if br_empty_line { br_strut_height } else { est_height };
                    current_line = LineBox {
                        y: f32::NAN,
                        height: 0.0,
                        runs: Vec::new(),
                        baseline_y: 0.0,
                        ascent: 0.0,
                        descent: 0.0,
                    };
                    current_line_had_oof_anchor = false;
                    let (new_left, _) = self.effective_content_area(current_y, default_line_height);
                    current_x = new_left;
                    // R3786：本行由块断行（FloatAnchor/BlockBreak/Br）产生——新行上紧随的
                    // `\n` 不再推空行盒（断行机会不重复）。
                    last_push_was_block_break = true;
                }
            }
        }

        // 添加最后一行（非空时）
        // CSS 2.1 §10.8.1：空 inline 元素的 line-height 仍贡献到行盒高度，
        // 即使没有文本片段，行盒高度 > 0 时也需要保留。
        if !current_line.runs.is_empty() || current_line.height > 0.0 {
            current_line.y = current_y;
            self.lines.push(current_line);
        }

        // R4231（css-text-3 §8.1「not applied at the end of the line」+ css-text-4 行尾裁剪）：
        // count 语义下每字符（含词尾）后均有 ls——行末最后一可见字符的 ls 在此裁剪，
        // 恢复行尾不参与布局的语义（letter-spacing-204：词尾 D 的行尾 ls 不膨胀行盒；
        // text-align 对齐亦按裁剪后宽）。裁剪对象 = 行末非空白结尾的词片段（空白悬挂/
        // 折叠片段不动）。
        for line in &mut self.lines {
            if let Some(last) = line.runs.last_mut()
                && last.letter_spacing != 0.0
                && last.width >= last.letter_spacing
                && last.text.chars().last().is_some_and(|c| !c.is_whitespace())
            {
                last.width -= last.letter_spacing;
            }
        }

        // R1476：CSS 2.1 §9.4.2 + WPT empty-inline-001——仅含「裸空 inline 元素」的行盒
        // 为零高（裸空 span 的 line-height 不贡献行盒高度）。判定：行内所有片段均为裸空
        // inline（text 空、width==0、水平 margin==0）。文本词片段（text 非空）/ inline-block
        // 片段（width>0）/ 带水平 margin 的空 inline 都令行盒保留正常高度（empty-inline-002
        // 带 margin 的 span / empty-inline-003 span+文本）。裸空 inline 的 line-height 仅在
        // 同行有其他显著内容时才贡献（由上方逐 run 累积的 current_line.height 保留；此处仅
        // 塌缩「全裸空 inline」的孤立行）。
        // **代理**：用 fragment 可得的「水平 margin」识别非裸空 inline（padding/border 不在
        // fragment 中）；故仅有 padding/border、无 margin 的空 inline 亦按裸空塌缩——该模式
        // 不影响 WPT（chromium-Oracle A/B 跨 CSS2 净 +2 flip、0 flip 失），属可接受近似。
        for line in &mut self.lines {
            let all_bare_empty = !line.runs.is_empty()
                && line
                    .runs
                    .iter()
                    .all(|f| f.text.is_empty() && f.width == 0.0 && f.margin_left == 0.0 && f.margin_right == 0.0);
            if all_bare_empty {
                line.height = 0.0;
            }

            // R57（M3）：仅含「可折叠空白文本 run」的行盒为零高（CSS 2.1 §10.8.1——
            // 无文本/无保留空白/无内容的行盒 0 高）。canvas-grid reftest 的
            // `<span>\n  <div>…</div>\n  <canvas>`——div 前的空白文本在 adjust IFC
            // 中独占一行（高 18.6px），canvas 被推到第 2 行 y≈19（oracle A/B 22px
            // 偏移的根因：2d.gradient.colorInterpolationMethod 等 ~15 用例）。
            // 空白 run 判定：trim 后为空 + 文本 run（font_size>0）+ 无水平 margin。
            // 同行有 canvas/文字等显著内容时保留高度（下方逐 run 累积不受影响）。
            // R4034：空白判定须用可折叠白空间集合（is_collapsible_ws 排除 U+00A0）——
            // Rust `trim()` 按 White_Space 属性剔除 nbsp，把仅含 `&nbsp;` 的行盒误判为
            // 「全可折叠空白」塌 0 高（nbsp 是 preserved 内容，行盒高 = line-height；
            // line-height-applies-to-004/014 的 2in 行 192 塌 0 实证）。
            // R5274：preserve 模式（pre/pre-wrap/break-spaces）的空白行是 §9.2.1.1
            // 「preserved white space」——行盒计 line-height，不塌 0（active-selection-
            // 063：pre 纯 tab 行选区高亮必须可见，chromium 绿满格实证；R1447 tab 片段
            // text="" 宽度由 x 推进承载，仅凭文本判据会把保留空白行误塌 0 高 → auto
            // 高块/float 盒高 0 整盒不可见）。
            let line_preserves_ws = line
                .runs
                .iter()
                .any(|f| f.ws_override.map_or(self.preserve_whitespace, |ws| ws.preserve));
            let all_collapsible_ws = !line_preserves_ws
                && !line.runs.is_empty()
                && line.runs.iter().all(|f| {
                    (f.text.is_empty() || f.text.chars().all(crate::inline::is_collapsible_ws))
                        && f.font_size > 0.0
                        && f.margin_left == 0.0
                        && f.margin_right == 0.0
                });
            if all_collapsible_ws {
                line.height = 0.0;
            }
        }

        // 计算每行的 y 坐标
        // R3785：push 时已按 current_y 记录真实 y（float 垂直推压后行位含空隙，非顺序
        // 累计）；此处只为 NaN 哨兵（未定位）行盒顺序补位。
        let mut y = 0.0f32;
        for line in &mut self.lines {
            if line.y.is_nan() {
                line.y = y;
            }
            y = line.y + line.height;
        }

        // 诊断（R2027）：dump 最终行盒高度（与上方条目构成对应）。
        if debug_ifc && !self.lines.is_empty() {
            let total: f32 = self.lines.iter().map(|l| l.height).sum();
            let heights: Vec<f32> = self.lines.iter().map(|l| l.height).collect();
            eprintln!(
                "[ZW_DEBUG_IFC] lines={} total_h={:.1} heights={:?}",
                self.lines.len(),
                total,
                heights
            );
        }

        // 应用文本对齐
        self.apply_text_alignment();
        // R4213（CSS Text 4）：行组对齐——组整体位移在 text-align（组内对齐）之后应用。
        self.apply_text_group_alignment();
        if plaintext_enabled {
            self.apply_plaintext_direction(&plaintext_directions);
        }

        // 应用 vertical-align 对齐
        // R5298（CSS2 §10.8.1 strut）：容器 strut descent 抬升的行顶平移在
        // apply_vertical_alignment 内部按归因增量完成——此处不做快照全量平移，
        // legacy 高度变化（under_need / R822 extend）保持「不下推后续行顶」的
        // 校准语义（c44-ln-box-003 / ruby-align-001 判例）。
        self.apply_vertical_alignment();
    }

    /// R5122（css-writing-modes-3 §2.4 bidi box model slice·phase 2）：段落级 UBA
    /// 的**行级视觉重排**——断行已按逻辑序消费
    ///（`BidiFragmentCursor::with_levels_logical`），本 pass 在行断后把每行重排为
    /// 视觉序（规范顺序：先逻辑序断行，再逐行 bidi）。
    ///
    /// 两步，自 R5337 起按 `TextFragmentSource::visual_levels` 携带的**完整 level
    /// 值**精确化（原 parity 近似的 ≥2 层嵌套组序缺口已收口，bidi-011 实证）：
    /// ① **片段内**逐字符精确 L2（`para_bidi::exact_l2_permutation`）——按 level
    /// 值逐层反转极大 ≥L 连续段；字符集恒等 → 宽度不变，source 映射随置换同步。
    /// ② **片段序列** L2——按行最高层 L 自高到低（含中间偶层）迭代：极大连续
    /// 「全字符 ≥L」片段 run 整段反序并在原占用跨度内镜像重排 x（段间几何 gap
    /// 随反序镜像；跨度守恒 → text-align 前后皆稳定）。偶层（≥2）片段随本层
    /// 序列反序移动、内容已由 ① 在本层反转，与 ≥1 层组序反序抵消 = chrome
    /// 探针模型（`X⦿RLO RW⦿⦿LRO IL⦿` → `XILWR`）。
    ///
    /// 近似面（FIXME 谱系）：反转片段的 shaped kerning 级宽度漂移（reftest 主面
    /// Ahem 等宽零差异）；无 level 数据片段（per-run 路径产物）按 level 0 恒等——
    /// R5501 起基方向 RTL 例外：`para_base_rtl` 置位时无 level 片段（原子 inline
    /// 盒）按基 level（=1）参与序列重排（CSS2 §9.4.2 行内级盒右→左排布，chromium
    /// oracle V1/V4/v6 实测；基 LTR 维持 level 0 边界语义——LTR 行内盒本就 level 0）。
    /// UAX #9 L2：https://unicode.org/reports/tr9/#L2
    pub(crate) fn reorder_lines_l2_for_para_bidi(&mut self) {
        for line in &mut self.lines {
            // ① 片段内逐字符精确 L2（identity/无 source/无 level 数据 → 恒等）。
            for run in &mut line.runs {
                let Some(source) = run.source.as_mut() else {
                    continue;
                };
                if source.visual_levels.is_empty() {
                    continue;
                }
                let Some(perm) = para_bidi::exact_l2_permutation(&source.visual_levels) else {
                    continue;
                };
                debug_assert_eq!(
                    run.text.chars().count(),
                    source.visual_levels.len(),
                    "片段字符与 level 映射必须逐字符对齐"
                );
                let chars: Vec<char> = run.text.chars().collect();
                run.text = perm.iter().map(|&i| chars[i]).collect();
                let ranges: Vec<_> = source.visual_to_logical.clone();
                source.visual_to_logical = perm.iter().map(|&i| ranges[i].clone()).collect();
                let rtl = source.visual_is_rtl.clone();
                source.visual_is_rtl = perm.iter().map(|&i| rtl[i]).collect();
                let levels = source.visual_levels.clone();
                source.visual_levels = perm.iter().map(|&i| levels[i]).collect();
                // 宽度不变：字符集恒等（advance 求和可交换；shaped kerning 级
                // 漂移为接受近似，见函数头注）。
            }
            // ② 片段序列 L2：L 自行最高层降（含偶层），极大连续「全字符 ≥L」
            // 片段 run 反序 + x 镜像。预取各片段最低/最高 level（levels 数据 ② 期
            // 不变），借用不跨可变重排。
            // **straddle 守卫（R5337）**：≥L 字符 run 若跨片段边界（边界片段含
            // 部分字符 ≥L），字符级精确 L2 需要把该片段按 level 拆分后反序——片段
            // 原子模型表达不了（F1=[0,1] F2=[1,2] 的 ≥1 run [b,x,y] 跨界实证，
            // 无守卫时 bidi-005/006 深嵌套页回归 1.24%）。守卫 = 仅当两侧边界片段
            // **无任何字符 ≥L**（run 恰好等于片段序列）才反序；不满足 → 跳过
            // （该 run 维持逻辑序 = parity 时代行为，深嵌套页挂账拆分拆片段）。
            // **混合 level 守卫（R5337）**：run 内片段自身混合 level（min≠max）时
            // ①+② 复合 ≠ 全局 L2——片段内 ① 按「片段即整段」先完整 L2，行级 ② 再
            // 序列反序会对片段内字符双重计账（clone-nowrap-intrinsic-size-bidi 实证：
            // LRO 作用域跨元素令 F2=[2,3,4]，复合 = [efd][bca]，chromium 真值 =
            // 全局 L2 `bcdfea`，1.27% 回归）。一致 level（min==max）片段在 ①+② 下
            // 精确复合（F1=[2,2] F2=[3,3] F3=[2,2] → vubayx 与全局 L2 恒等实证），
            // 故仅对全一致 run 反序；含混合片段的 run 维持逻辑序，精确性挂账按
            // level 拆片段（= box-decoration-break:clone 拆分家族 FIXME）。
            let frag_min_max: Vec<Option<(u8, u8)>> = line
                .runs
                .iter()
                .map(|r| {
                    // R5501（CSS2 §9.4.2）：基方向 RTL 时无 level 数据片段（原子
                    // inline 盒）按基 level（1）参与——rtl 行全部内容片段 level ≥1，
                    // l=1 时序列恰为整行、straddle/uniform 守卫天然通过；基 LTR
                    // 维持 None 边界（ltr 行内盒 level 0，chromium 同）。
                    r.source
                        .as_ref()
                        .and_then(|s| {
                            (!s.visual_levels.is_empty())
                                .then(|| {
                                    let min = s.visual_levels.iter().copied().min()?;
                                    let max = s.visual_levels.iter().copied().max()?;
                                    Some((min, max))
                                })
                                .flatten()
                        })
                        .or_else(|| self.para_base_rtl.then_some((1u8, 1u8)))
                })
                .collect();
            let line_max = frag_min_max.iter().flatten().map(|&(_, max)| max).max().unwrap_or(0);
            // R5501（UAX #9 L2 恒等面）：行内**无任何奇 level 参与者**（全偶——
            // RTL 段基纯强 L 内容，两次反转抵消＝视觉序恒逻辑序，chromium
            // bidi-box-model-014 探针实测与 LTR div 逐像素一致）→ 行级序列恒等，
            // 整个降层循环跳过。此前全偶行也要跑 l=2+l=1 双次镜像，二次镜像依赖
            // 「原占用跨度内重排」的对合性——装饰感知 gap 重分配（负 gap 钳 0）破
            // 坏对合：span margin-left 2em 行双镜像后 x 净移 120px（First/Second
            // 视觉序反转实证）。奇 level 参与判定 = 片段 min/max 任一奇（原子盒
            // 基 level 1 由上方 para_base_rtl 回落提供）。
            let line_has_odd = frag_min_max
                .iter()
                .flatten()
                .any(|&(min, max)| min % 2 == 1 || max % 2 == 1);
            if !line_has_odd {
                continue;
            }
            let mut l = line_max;
            while l >= 1 {
                let in_seq: Vec<bool> = frag_min_max
                    .iter()
                    .map(|mm| mm.is_some_and(|(min, _)| min >= l))
                    .collect();
                let touches: Vec<bool> = frag_min_max.iter().map(|mm| mm.is_some_and(|mm| mm.1 >= l)).collect();
                let mut i = 0;
                while i < in_seq.len() {
                    if !in_seq[i] {
                        i += 1;
                        continue;
                    }
                    let mut j = i + 1;
                    while j < in_seq.len() && in_seq[j] {
                        j += 1;
                    }
                    // 守卫：run 两侧紧邻片段不得含任何 ≥L 字符（straddle 检测）；
                    // run 内片段须全一致 level（混合检测，见上方守卫注）。
                    let clean_left = i == 0 || !touches[i - 1];
                    let clean_right = j == touches.len() || !touches[j];
                    let all_uniform = frag_min_max[i..j]
                        .iter()
                        .all(|mm| mm.is_none_or(|(min, max)| min == max));
                    if j - i >= 2 && clean_left && clean_right && all_uniform {
                        mirror_reverse_fragment_xs(&mut line.runs[i..j]);
                    }
                    i = j;
                }
                l -= 1;
            }
        }
    }

    fn emit_vertical_text_runs(
        &mut self,
        runs: &[&TextRun],
        max_depth: f32,
        current_column: &mut LineBox,
        current_depth: &mut f32,
    ) {
        let Some(first) = runs.first().copied() else {
            return;
        };
        let mut spans = Vec::with_capacity(runs.len());
        let mut combined = String::new();
        for run in runs {
            let start = combined.len();
            combined.push_str(&run.text);
            spans.push(VerticalTextRunSpan {
                start,
                end: combined.len(),
                run,
                source_text: Arc::from(run.text.as_str()),
            });
        }

        // R3840：元素级 bidi-override 优先于容器级（同水平路径）。
        let mut source_cursor = if let Some(is_rtl) = first.bidi_override.or(self.bidi_override_direction) {
            BidiFragmentCursor::with_override(&combined, is_rtl)
        } else {
            BidiFragmentCursor::with_direction(&combined, first.is_rtl, first.is_plaintext_bidi)
        };
        let words = self.split_into_words(source_cursor.visual_text(), first.is_ahem_font);
        // R4440 临时探针（ZW_DEBUG_GLYPHS=1）：vertical run 度量溯源。
        // R4443：OnceLock 缓存开关读取——env::var 在热路径逐次调用有全局锁开销
        //（block_layout_1000_elements bench +39% 实证）。
        if glyph_probe_enabled() {
            eprintln!(
                "[vrun] lhs={:?} fs={:.1} ahem={} text={:?}",
                runs.iter().map(|r| r.line_height).collect::<Vec<_>>(),
                first.font_size,
                first.is_ahem_font,
                combined.chars().take(6).collect::<String>()
            );
        }

        // 空 inline 元素
        if words.is_empty() && combined.is_empty() {
            let col_width = first.line_height;
            if col_width > current_column.height {
                current_column.height = col_width;
            }
            if first.margin_left > 0.0 {
                *current_depth += first.margin_left;
            }
            return;
        }

        if first.margin_left > 0.0 {
            *current_depth += first.margin_left;
        }

        for (word_idx, word) in words.iter().enumerate() {
            // CSS Text 3 §3.1：pre/pre-wrap/pre-line 的 `\n` 是强制断行机会——水平域由
            // break_items_into_lines 消费空词标记（R4398 消费臂「同 <br>」），竖排折列
            // 旧径无对应消费点，标记词静默丢弃致多行 pre 塌缩单列（P5 探针 chrome
            // 3 列 60 vs ZW 138 实证）。门 = 标记生产条件本身（split_into_words 仅容器
            // preserve/break_at_newline 下为每个 `\n` 推空词标记）——精确消费 split
            // 产物；span 级 white-space 混入 normal 容器（R3778 run 级 split 域）无
            // 标记可产，残域同水平 FIXME。
            if word.is_empty()
                && (self.preserve_whitespace || self.break_at_newline)
                && crate::inline::runtime_flags::vertical_forced_break()
            {
                // R5322 竖排镜像：连续 `\n`/首 `\n` 产出的空列仍占行高列宽（chrome
                // oracle `a\n\nb` 3 列 60 实证，中段空行计入列数）；尾空列由
                // break_items_into_columns flush 非空门裁除（chrome `a\n` 1 列实证）。
                // pre-line 行尾悬挂空格裁剪（水平 R4398 `!preserve` 剥除臂）竖排
                // 未镜像，残留空格 fragment 走 R4433 悬挂语义（FIXME 随跨源域迁）。
                if current_column.runs.is_empty() {
                    current_column.height = current_column.height.max(first.line_height);
                }
                self.push_vertical_column(current_column, current_depth);
                continue;
            }
            let char_count = word.chars().count();
            // 垂直模式下，单词的"高度" = 水平模式的宽度
            let mut word_height = self.advance_run_width(word, first) + first.letter_spacing * char_count as f32;
            if word_idx > 0 {
                word_height += first.word_spacing;
            }

            // R4433：列断点**空格悬挂**（CSS Text 3 §7.1 行尾空格移除）——Ahem 词带尾部
            // 空格（word_spacing 载体，collapse_split_words cjk_contiguous 臂追加），
            // fit 判定须用**去尾空格词体**高：词体放得下即不换列（尾空格悬挂行尾，
            // 可越出 max_depth；下一词必然换列）。旧含空格全高判定提前换列
            //（line-box-direction-vrl-015：25 列 vs chromium 21 列实证）。
            let word_ends_with_space = word.ends_with(' ');
            let body_height = if word_ends_with_space {
                let space_w =
                    self.advance_of(' ', first.font_id, first.font_size, first.is_ahem_font) + first.letter_spacing;
                (word_height - space_w).max(0.0)
            } else {
                word_height
            };

            // 检查当前列是否放得下（深度方向；词体判定，空格悬挂）
            let fit_height = if word_ends_with_space && body_height > 0.0 {
                body_height
            } else {
                word_height
            };
            if !self.no_wrap && *current_depth + fit_height > max_depth && !current_column.runs.is_empty() {
                self.push_vertical_column(current_column, current_depth);
            }

            // overflow-wrap / word-break: break-all
            let need_char_break = !self.no_wrap
                && (self.break_word || self.word_break == WordBreakMode::BreakAll)
                && *current_depth + word_height > max_depth
                && !word.is_empty();

            if need_char_break {
                let mut partial_depth = *current_depth;

                for (ci, ch) in word.chars().enumerate() {
                    let text = ch.to_string();
                    let mapping = source_cursor.take_source_and_logical_ranges(&text);
                    let span_index = vertical_span_index_for_ranges(
                        &spans,
                        mapping
                            .as_ref()
                            .map_or(&[], |mapping| mapping.visual_to_logical.as_slice()),
                    );
                    let span = &spans[span_index];
                    let source = mapping
                        .as_ref()
                        .and_then(|mapping| vertical_local_source(mapping, span, 0, 1));
                    let run = span.run;
                    let ch_height =
                        self.advance_of(ch, run.font_id, run.font_size, run.is_ahem_font) + run.letter_spacing;

                    if partial_depth + ch_height > max_depth && ci > 0 {
                        self.push_vertical_column(current_column, &mut partial_depth);
                    }

                    current_column.runs.push(TextFragment {
                        ws_override: None,
                        ruby_rt_ascent: 0.0,
                        glyph_ascent: 0.0,
                        glyph_descent: 0.0,
                        x: 0.0,
                        y: partial_depth,
                        width: run.line_height,
                        height: ch_height,
                        text,
                        source,
                        node_id: run.node_id,
                        font_size: run.font_size,
                        vertical_align: run.vertical_align.clone(),
                        is_ahem: run.is_ahem_font,
                        letter_spacing: run.letter_spacing,
                        margin_left: run.margin_left,
                        margin_right: run.margin_right,
                        padding_left: run.padding_left,
                        padding_right: run.padding_right,
                        margin_top: 0.0,
                        margin_bottom: 0.0,
                        baseline: run.font_size,
                        anchored_baseline_y: 0.0,
                    });

                    partial_depth += ch_height;
                    current_column.height = current_column.height.max(run.line_height);
                }
                *current_depth = partial_depth;
            } else {
                let mapping = source_cursor.take_source_and_logical_ranges(word);
                let mut segment_depth = *current_depth;
                for (segment_index, segment) in vertical_word_segments(word, mapping, &spans).into_iter().enumerate() {
                    let segment_char_count = segment.text.chars().count();
                    let mut segment_height = self.advance_run_width(&segment.text, segment.run)
                        + segment.run.letter_spacing * segment_char_count as f32;
                    if word_idx > 0 && segment_index == 0 {
                        segment_height += segment.run.word_spacing;
                    }
                    current_column.runs.push(TextFragment {
                        ws_override: None,
                        ruby_rt_ascent: 0.0,
                        glyph_ascent: 0.0,
                        glyph_descent: 0.0,
                        x: 0.0,
                        y: segment_depth,
                        width: segment.run.line_height,
                        height: segment_height,
                        text: segment.text,
                        source: segment.source,
                        node_id: segment.run.node_id,
                        font_size: segment.run.font_size,
                        vertical_align: segment.run.vertical_align.clone(),
                        is_ahem: segment.run.is_ahem_font,
                        letter_spacing: segment.run.letter_spacing,
                        margin_left: segment.run.margin_left,
                        margin_right: segment.run.margin_right,
                        padding_left: segment.run.padding_left,
                        padding_right: segment.run.padding_right,
                        margin_top: 0.0,
                        margin_bottom: 0.0,
                        baseline: segment.run.font_size,
                        anchored_baseline_y: 0.0,
                    });

                    segment_depth += segment_height;
                    current_column.height = current_column.height.max(segment.run.line_height);
                }
                *current_depth += word_height;
            }
        }

        if let Some(last) = runs.last()
            && last.margin_right > 0.0
        {
            *current_depth += last.margin_right;
        }
    }

    fn push_vertical_column(&mut self, current_column: &mut LineBox, current_depth: &mut f32) {
        self.lines
            .push(std::mem::replace(current_column, empty_inline_line_box()));
        *current_depth = 0.0;
    }
}

/// R5122（phase 2）：反序片段序列并在原占用跨度内镜像重排 x——新序
/// `[n-1, n-2, …, 0]`，新相邻对 (old k+1, old k) 的物理 gap = 原 (k, k+1) 间隙
/// （gap 序列随反序镜像）；宽度序列不变 → 占用跨度守恒，后续内容零位移。
///
/// R5337 装饰感知：水平装饰（margin+padding；R5248 口径 horizontal border
/// advance 已折进 margin 字段）随**属主片段**移动，不再按 gap 镜像分给邻居
/// ——bidi-011 span（margin 1em ×2 + padding 1em ×2）原 gap 镜像把 span 盒
/// 左装饰遗留在原位、盒与内容错位 64px 实证。单元 = [左装饰|内容|右装饰]，
/// 链起点 = 首单元装饰外缘；净 gap = 相邻内容间隙剥去两侧装饰（钳 0）。
fn mirror_reverse_fragment_xs(runs: &mut [TextFragment]) {
    let n = runs.len();
    let left_ext: Vec<f32> = runs.iter().map(|r| r.margin_left + r.padding_left).collect();
    let right_ext: Vec<f32> = runs.iter().map(|r| r.padding_right + r.margin_right).collect();
    let widths: Vec<f32> = runs.iter().map(|r| r.width).collect();
    // 相邻内容间隙 − 右片段左装饰 − 左片段右装饰 = 装饰外净间隙（负 = 装饰
    // 重叠/紧贴，钳 0——反序后仍紧贴）。
    let plain_gaps: Vec<f32> = (1..n)
        .map(|k| (runs[k].x - (runs[k - 1].x + runs[k - 1].width) - right_ext[k - 1] - left_ext[k]).max(0.0))
        .collect();
    let mut cursor = runs[0].x - left_ext[0];
    for new_pos in 0..n {
        let old = n - 1 - new_pos;
        if new_pos > 0 {
            cursor += plain_gaps[old];
        }
        runs[old].x = cursor + left_ext[old];
        cursor += left_ext[old] + widths[old] + right_ext[old];
    }
}

/// R4443：ZW_DEBUG_GLYPHS 探针开关（OnceLock 缓存，热路径零 env::var 开销）。
pub(crate) fn glyph_probe_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("ZW_DEBUG_GLYPHS").as_deref() == Ok("1"))
}

fn vertical_text_group_end(items: &[InlineItem], start: usize) -> usize {
    let InlineItem::Text(first) = &items[start] else {
        return start;
    };
    if !vertical_text_run_can_group(first) {
        return start + 1;
    }

    let mut end = start + 1;
    while let Some(InlineItem::Text(next)) = items.get(end) {
        if vertical_text_run_can_group(next) && vertical_text_runs_are_compatible(first, next) {
            end += 1;
        } else {
            break;
        }
    }
    end
}

struct VerticalTextRunSpan<'a> {
    start: usize,
    end: usize,
    run: &'a TextRun,
    source_text: Arc<str>,
}

struct VerticalTextSegment<'a> {
    text: String,
    source: Option<TextFragmentSource>,
    run: &'a TextRun,
}

fn vertical_span_index_for_ranges(
    spans: &[VerticalTextRunSpan<'_>],
    ranges: &[Option<std::ops::Range<usize>>],
) -> usize {
    ranges
        .iter()
        .flatten()
        .find_map(|range| {
            spans
                .iter()
                .position(|span| range.start >= span.start && range.end <= span.end)
        })
        .unwrap_or(0)
}

fn vertical_word_segments<'a>(
    word: &str,
    mapping: Option<BidiFragmentMapping>,
    spans: &[VerticalTextRunSpan<'a>],
) -> Vec<VerticalTextSegment<'a>> {
    if word.is_empty() {
        return vec![VerticalTextSegment {
            text: String::new(),
            source: mapping.and_then(|mapping| mapping.source),
            run: spans[0].run,
        }];
    }

    let chars = word.chars().collect::<Vec<_>>();
    let mut segments = Vec::new();
    let mut start = 0usize;
    let ranges = mapping
        .as_ref()
        .map_or(&[] as &[Option<std::ops::Range<usize>>], |mapping| {
            mapping.visual_to_logical.as_slice()
        });
    let mut current_span_index = vertical_span_index_for_char(spans, ranges, 0);
    for index in 1..chars.len() {
        let span_index = vertical_span_index_for_char(spans, ranges, index);
        if span_index != current_span_index {
            segments.push(vertical_word_segment(
                &chars,
                mapping.as_ref(),
                start,
                index,
                &spans[current_span_index],
            ));
            start = index;
            current_span_index = span_index;
        }
    }
    segments.push(vertical_word_segment(
        &chars,
        mapping.as_ref(),
        start,
        chars.len(),
        &spans[current_span_index],
    ));
    segments
}

fn vertical_span_index_for_char(
    spans: &[VerticalTextRunSpan<'_>],
    ranges: &[Option<std::ops::Range<usize>>],
    index: usize,
) -> usize {
    if let Some(range) = ranges.get(index) {
        vertical_span_index_for_ranges(spans, std::slice::from_ref(range))
    } else {
        0
    }
}

fn vertical_word_segment<'a>(
    chars: &[char],
    mapping: Option<&BidiFragmentMapping>,
    start: usize,
    end: usize,
    span: &VerticalTextRunSpan<'a>,
) -> VerticalTextSegment<'a> {
    let text = chars[start..end].iter().collect::<String>();
    let source = mapping.and_then(|mapping| vertical_local_source(mapping, span, start, end));
    VerticalTextSegment {
        text,
        source,
        run: span.run,
    }
}

fn vertical_local_source(
    mapping: &BidiFragmentMapping,
    span: &VerticalTextRunSpan<'_>,
    start: usize,
    end: usize,
) -> Option<TextFragmentSource> {
    mapping.source.as_ref()?;
    let visual_to_logical = mapping
        .visual_to_logical
        .get(start..end)?
        .iter()
        .map(|range| {
            range.as_ref().map_or(Some(None), |range| {
                (range.start >= span.start && range.end <= span.end)
                    .then(|| Some(range.start - span.start..range.end - span.start))
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(TextFragmentSource {
        text: span.source_text.clone(),
        visual_to_logical,
        visual_is_rtl: mapping.source.as_ref()?.visual_is_rtl.get(start..end)?.to_vec(),
        visual_levels: mapping
            .source
            .as_ref()?
            .visual_levels
            .get(start..end)
            .map(|levels| levels.to_vec())
            .unwrap_or_default(),
    })
}

fn vertical_text_run_can_group(run: &TextRun) -> bool {
    !run.text.is_empty() && run.margin_left == 0.0 && run.margin_right == 0.0
}

fn vertical_text_runs_are_compatible(a: &TextRun, b: &TextRun) -> bool {
    a.font_size == b.font_size
        && a.line_height == b.line_height
        && a.vertical_align == b.vertical_align
        && a.letter_spacing == b.letter_spacing
        && a.word_spacing == b.word_spacing
        && a.padding_top == b.padding_top
        && a.padding_bottom == b.padding_bottom
        && a.border_top == b.border_top
        && a.border_bottom == b.border_bottom
        && a.is_ahem_font == b.is_ahem_font
        && a.font_id == b.font_id
        && a.is_rtl == b.is_rtl
        && a.is_plaintext_bidi == b.is_plaintext_bidi
}

fn empty_inline_line_box() -> LineBox {
    LineBox {
        y: 0.0,
        height: 0.0,
        runs: Vec::new(),
        baseline_y: 0.0,
        ascent: 0.0,
        descent: 0.0,
    }
}

fn plaintext_paragraph_directions(items: &[InlineItem]) -> HashMap<NodeId, bool> {
    fn flush(text: &mut String, nodes: &mut Vec<NodeId>, directions: &mut HashMap<NodeId, bool>) {
        let rtl = plaintext_base_is_rtl(text);
        for node in nodes.drain(..) {
            directions.insert(node, rtl);
        }
        text.clear();
    }

    let mut directions = HashMap::new();
    let mut paragraph = String::new();
    let mut nodes = Vec::new();
    for item in items {
        match item {
            InlineItem::Text(run) if run.is_plaintext_bidi => {
                paragraph.push_str(&run.text);
                nodes.push(run.node_id);
            }
            InlineItem::Br | InlineItem::BlockBreak | InlineItem::FloatAnchor(_) => {
                flush(&mut paragraph, &mut nodes, &mut directions)
            }
            _ => {}
        }
    }
    flush(&mut paragraph, &mut nodes, &mut directions);
    directions
}
