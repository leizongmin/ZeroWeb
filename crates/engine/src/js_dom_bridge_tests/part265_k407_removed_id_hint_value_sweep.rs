// 刀k407（wptfyi-html，2026-12-16）回归常驻钉：sel 域 `removeAttribute('id')` 的
// **值域对账 sweep**——journal RemoveAttr 以位置 selector（上次 apply-ack 冻结键）
// 寻址，同 turn 结构性移动使 apply 时刻解析 miss/误中无 id 占位节点/k233f detach
// 补写只达尸体节点 → `doc.remove_attribute` 未达真 carrier → host byId 索引条目
// 永生（qSA('#id') ghost，wptfyi C 病根链第 4 层）。修法：shim 经
// `__zw_note_id_removal` 登记注销旧值（`_k405RmId` 同源），apply 臂在寻址破损面
// 排空同批 pending 值集并 sweep 全部 carrier（值域而非 selector 键——戳记与清理
// 可经不同 proxy 落 journal，冻结 selector 互异但值恒同，K407 fix2 实测 div:13
// miss 条目零同键 hint）。重放上下文（`apply_dom_mutations` 包装器——视图重建/
// 镜像 apply）不消费不清口，防止中途偷走 live apply 的对账输入。
// https://dom.spec.whatwg.org/#dom-element-removeattribute

#[test]
fn k407_removed_id_hint_value_sweep_on_addressing_miss() {
    use std::collections::HashMap;

    let html = r#"<!doctype html><html><body><div id="gone">x</div><div id="keep">y</div></body></html>"#;
    let mut doc = zero_dom::parse_html(html);
    // 寻址必然 miss 的位置键（页面结构移动后的冻结键形态）＋注销旧值提示。
    let miss_sel = "html:nth-child(1) > body:nth-child(2) > div:nth-child(99)";
    note_removed_id_hint_for_test(miss_sel, "gone");
    let muts = vec![DomMutation::RemoveAttr {
        selector: miss_sel.to_string(),
        name: "id".to_string(),
    }];
    let out = apply_dom_mutations_full(&mut doc, &muts, None, None, None, None).expect("batch must apply");
    assert!(
        doc.get_element_by_id("gone").is_none(),
        "hint 值域对账必须 sweep 掉位置键 miss 的真 carrier（ghost 永生即本 bug）"
    );
    assert!(
        doc.get_element_by_id("keep").is_some(),
        "同值之外的 id 不得被 sweep 误伤"
    );
    assert!(out.is_empty());
}

#[test]
fn k407_removed_id_hint_value_sweep_on_wrong_node_hit() {
    // 命中节点不携带注销旧值（占位节点误中/同位置键换主）——直摘空转面。
    let html = r#"<!doctype html><html><body><div id="ghost">g</div><p id="placeholder">p</p></body></html>"#;
    let mut doc = zero_dom::parse_html(html);
    note_removed_id_hint_for_test("#placeholder", "ghost");
    let muts = vec![DomMutation::RemoveAttr {
        selector: "#placeholder".to_string(),
        name: "id".to_string(),
    }];
    apply_dom_mutations_full(&mut doc, &muts, None, None, None, None).expect("batch must apply");
    assert!(
        doc.get_element_by_id("ghost").is_none(),
        "误中无旧值节点时必须按值域对账 sweep 真 carrier"
    );
    assert!(
        doc.get_element_by_id("placeholder").is_some(),
        "被误中节点的自身 id 不是注销对象，不得摘除"
    );
}

#[test]
fn k407_removed_id_hint_clean_hit_removes_exactly_own_value() {
    // 定位成功（命中节点携带旧值）＝pop 精确消费＋原路直摘；批内各条目各自对账，
    // 未提示值的节点不受扰（批尾孤儿排空是设计行为——本批各条目均已 clean-pop，
    // 尾排空表已空，无孤儿可 sweep）。
    let html = r#"<!doctype html><html><body><div id="k">k</div><div id="other">o</div><div id="keep">p</div></body></html>"#;
    let mut doc = zero_dom::parse_html(html);
    note_removed_id_hint_for_test("#k", "k");
    note_removed_id_hint_for_test("#other", "other");
    let muts = vec![
        DomMutation::RemoveAttr {
            selector: "#k".to_string(),
            name: "id".to_string(),
        },
        DomMutation::RemoveAttr {
            selector: "#other".to_string(),
            name: "id".to_string(),
        },
    ];
    apply_dom_mutations_full(&mut doc, &muts, None, None, None, None).expect("batch must apply");
    assert!(doc.get_element_by_id("k").is_none(), "定位成功照常直摘");
    assert!(
        doc.get_element_by_id("other").is_none(),
        "第二条目 clean-pop 后照常直摘"
    );
    assert!(
        doc.get_element_by_id("keep").is_some(),
        "未提示值的 id 不得被误摘"
    );
}

#[test]
fn k407_removed_id_hint_tail_drain_flushes_orphans() {
    // 孤儿提示（journal 条目被上游门禁丢弃/从未落 journal 的注销面）批尾排空
    // ＋sweep——值集＝页面本批显式 removeAttribute 过的 id，carrier 同属 ghost 域。
    let html = r#"<!doctype html><html><body><div id="orphan">o</div></body></html>"#;
    let mut doc = zero_dom::parse_html(html);
    note_removed_id_hint_for_test("#never-in-journal", "orphan");
    let muts = vec![DomMutation::SetText {
        selector: "body".to_string(),
        text: "t".to_string(),
    }];
    apply_dom_mutations_full(&mut doc, &muts, None, None, None, None).expect("batch must apply");
    assert!(
        doc.get_element_by_id("orphan").is_none(),
        "批尾孤儿提示值必须排空 sweep（防跨批滞留误伤后续对账）"
    );
}

#[test]
fn k407_removed_id_hint_replay_context_does_not_consume() {
    // 重放上下文（`apply_dom_mutations` 包装器——视图重建/镜像 apply）不消费不清口：
    // 中途消费会把 live journal apply 的对账输入偷走（live 臂 miss → sweep 缺席）。
    use std::collections::HashMap;

    let html = r#"<!doctype html><html><body><div id="live-target">x</div></body></html>"#;
    let miss_sel = "html:nth-child(1) > body:nth-child(2) > div:nth-child(99)";
    // ① 重放批：提示在表，寻址 miss → drain 恒空 → carrier 不动。
    {
        let mut doc = zero_dom::parse_html(html);
        note_removed_id_hint_for_test(miss_sel, "live-target");
        let muts = vec![DomMutation::RemoveAttr {
            selector: miss_sel.to_string(),
            name: "id".to_string(),
        }];
        apply_dom_mutations(&mut doc, &muts).expect("replay batch must apply");
        assert!(
            doc.get_element_by_id("live-target").is_some(),
            "重放上下文不得消费提示（偷走 live 对账输入）"
        );
    }
    // ② 后续 live 批：同提示仍在表（重放未偷走），live 臂 miss → sweep 达成。
    {
        let mut doc = zero_dom::parse_html(html);
        note_removed_id_hint_for_test(miss_sel, "live-target");
        let muts = vec![DomMutation::RemoveAttr {
            selector: miss_sel.to_string(),
            name: "id".to_string(),
        }];
        apply_dom_mutations_full(&mut doc, &muts, None, None, None, None).expect("live batch must apply");
        assert!(
            doc.get_element_by_id("live-target").is_none(),
            "live apply 臂必须消费提示并 sweep（重放门不得误伤 live 面）"
        );
    }
}
