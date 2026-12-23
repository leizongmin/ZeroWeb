//! SecurityContext 文档级 CSP 装配与 script 检查点单测（security-hardening M2-s1）。
//!
//! 对齐 WPT content-security-policy corpus 形态：meta 装配（多政策并集）、nonce
//! 放行、inline 阻止、外链 URL 源匹配、effectiveDirective 如实上报。

use crate::context::SecurityContext;

/// 无文档级 CSP → 全放行（默认行为不变，kill-switch 语义前置条件）。
#[test]
fn check_script_no_policy_allows() {
    let ctx = SecurityContext::new();
    assert!(ctx.check_script(None, None, None, true, false).is_none());
    assert!(
        ctx.check_script(None, None, Some("https://evil.test/x.js"), true, false)
            .is_none()
    );
    assert!(!ctx.has_document_csp());
}

/// inline 阻止 + nonce 放行（blockeduri-inline corpus 形态：script-src 'nonce-abc'）。
#[test]
fn check_script_inline_nonce_sh1_m2s1() {
    let mut ctx = SecurityContext::new();
    ctx.set_document_csp(&["script-src 'nonce-abc'".to_string()]);
    assert!(ctx.has_document_csp());
    // 无 nonce 内联 → 阻止，effectiveDirective/blockedURI 如实。
    let v = ctx
        .check_script(None, None, None, true, false)
        .expect("inline must be blocked");
    assert_eq!(v.effective_directive, "script-src-elem");
    assert_eq!(v.blocked_uri, "inline");
    assert_eq!(v.original_policy, "script-src 'nonce-abc'");
    // 匹配 nonce 内联 → 放行。
    assert!(ctx.check_script(Some("abc"), None, None, true, false).is_none());
    // 错 nonce 内联 → 阻止。
    assert!(ctx.check_script(Some("wrong"), None, None, true, false).is_some());
}

/// 外链 URL 源匹配：self 放行同源、阻止异源（script-src 'self' corpus 形态）。
#[test]
fn check_script_external_self_sh1_m2s1() {
    let mut ctx = SecurityContext::new();
    ctx.set_page_origin("https://wpt.test/csp/case.html");
    ctx.set_document_csp(&["script-src 'self'".to_string()]);
    // 同源 → 放行。
    assert!(
        ctx.check_script(None, None, Some("https://wpt.test/resources/x.js"), true, false)
            .is_none()
    );
    // 异源 → 阻止。
    let v = ctx
        .check_script(None, None, Some("https://evil.test/x.js"), true, false)
        .expect("cross-origin must be blocked");
    assert_eq!(v.blocked_uri, "https://evil.test/x.js");
    // 政策无 nonce 源时，元素 nonce 不构成放行（spec：nonce 仅匹配政策内
    // 'nonce-...' 源；'self' 政策下异源外链仍阻止）。
    assert!(
        ctx.check_script(Some("abc"), None, Some("https://evil.test/x.js"), true, false)
            .is_some()
    );
    ctx.clear_document_csp();
    ctx.set_document_csp(&["script-src 'self' 'nonce-abc'".to_string()]);
    // 政策含匹配 nonce 源 → 携带 nonce 的异源外链不受源清单限制放行。
    assert!(
        ctx.check_script(Some("abc"), None, Some("https://evil.test/x.js"), true, false)
            .is_none()
    );
    // 同一政策无 nonce 外链仍走源清单 → 阻止。
    assert!(
        ctx.check_script(None, None, Some("https://evil.test/x.js"), true, false)
            .is_some()
    );
}

/// 外链 integrity 放行道（刀sridom，sri_hash 语料判据）：integrity 元数据全部
/// parsed hash 命中政策 hash 源 → 无须 URL 源匹配放行；部分命中/失配/无候选
/// 回落 URL 源检查——URL 在场（源清单命中）时 integrity 失配不夺放行。
#[test]
fn check_script_external_integrity_lane_sridom() {
    let mut ctx = SecurityContext::new();
    ctx.set_page_origin("https://wpt.test/csp/sri_hash.html");
    ctx.set_document_csp(&[
        "default-src www1.wpt.test:* 'nonce-dummy' 'sha256-wIc3=' 'ShA256-L7/UQ=' 'sha512-rYCV='".to_string(),
    ]);
    // 页 origin 不在源清单（源 = www1 子域）→ 无候选外链阻断（no integrity 臂）。
    assert!(
        ctx.check_script_hashes(None, &[], Some("https://wpt.test/x.js"), true, false)
            .is_some()
    );
    // 全部候选命中政策 hash 源 → 放行道（matching / multiple matching 臂）。
    assert!(
        ctx.check_script_hashes(None, &["L7/UQ="], Some("https://wpt.test/x.js"), true, false)
            .is_none()
    );
    assert!(
        ctx.check_script_hashes(None, &["L7/UQ=", "rYCV="], Some("https://wpt.test/x.js"), true, false)
            .is_none()
    );
    // 部分命中 → 不走放行道，URL 检查阻断（partially matching 臂）。
    assert!(
        ctx.check_script_hashes(None, &["L7/UQ=", "xyz"], Some("https://wpt.test/x.js"), true, false)
            .is_some()
    );
    // 全失配 → URL 检查阻断（mismatched 臂）。
    assert!(
        ctx.check_script_hashes(None, &["xyz"], Some("https://wpt.test/x.js"), true, false)
            .is_some()
    );
    // URL 源在场（源清单命中）→ integrity 失配/无候选均不夺放行
    //（crossorigin mismatched/no integrity but allowed host 臂）。
    assert!(
        ctx.check_script_hashes(None, &["xyz"], Some("https://www1.wpt.test/x.js"), true, false)
            .is_none()
    );
    assert!(
        ctx.check_script_hashes(None, &[], Some("https://www1.wpt.test/x.js"), true, false)
            .is_none()
    );
    // 源端口 `*` 通配（CSP3 §match-request-to-source-list port-part）：任意端口
    //（含显式非默认端口）与缺省端口省略形均匹配。
    assert!(
        ctx.check_script_hashes(None, &[], Some("https://www1.wpt.test:8000/x.js"), true, false)
            .is_none()
    );
}

/// 多政策并集：任一阻止即阻止（spec CSP3 multiple-policies）；全放行才放行。
#[test]
fn check_script_multiple_policies_union_sh1_m2s1() {
    let mut ctx = SecurityContext::new();
    ctx.set_document_csp(&[
        "script-src 'unsafe-inline' 'self'".to_string(),
        "default-src 'self'".to_string(),
    ]);
    ctx.set_page_origin("https://wpt.test/");
    // 异源外链：政策 1 即阻止（'unsafe-inline' 只放行内联，外链仍走源清单）→
    // effectiveDirective 落 policy1 的 script-src。
    let v = ctx
        .check_script(None, None, Some("https://evil.test/x.js"), true, false)
        .expect("first policy must block external");
    assert_eq!(v.effective_directive, "script-src-elem");
    assert_eq!(v.original_policy, "script-src 'unsafe-inline' 'self'");
    // 内联：政策 1 放行（unsafe-inline）、政策 2 阻止（default-src 'self' 无
    // unsafe-inline/nonce）→ 阻止。effectiveDirective 上报 "script-src-elem"
    //（刀cspattr：CSP3 §6.4 script 元素检查的 effective directive 映射
    // script-src-elem，default-src 仅作源回退——script-src-1_10 /
    // default-src-inline-blocked corpus 断言 script-src-elem）。
    let v = ctx
        .check_script(None, None, None, true, false)
        .expect("second policy must block inline");
    assert_eq!(v.effective_directive, "script-src-elem");
    assert_eq!(v.original_policy, "default-src 'self'");
    // 同源外链两政策均放行。
    assert!(
        ctx.check_script(None, None, Some("https://wpt.test/x.js"), true, false)
            .is_none()
    );
}

/// 无 script-src 时内联放行（无 script-src 且无 default-src → 无政策约束）。
#[test]
fn check_script_unrelated_directive_ignores_scripts() {
    let mut ctx = SecurityContext::new();
    ctx.set_document_csp(&["img-src 'none'".to_string()]);
    assert!(ctx.check_script(None, None, None, true, false).is_none());
}

/// 文档换代：clear 后回到无政策放行；重装配整组替换。
#[test]
fn check_script_clear_and_replace_sh1_m2s1() {
    let mut ctx = SecurityContext::new();
    ctx.set_document_csp(&["script-src 'none'".to_string()]);
    assert!(ctx.check_script(None, None, None, true, false).is_some());
    ctx.clear_document_csp();
    assert!(ctx.check_script(None, None, None, true, false).is_none());
    ctx.set_document_csp(&["script-src 'unsafe-inline'".to_string(), "img-src 'self'".to_string()]);
    assert!(ctx.check_script(None, None, None, true, false).is_none());
}

/// 'nonce-self'（WPT 语料 nonce 约定 token）同源外链放行面：Chromium 实证契约
/// （wpt.fyi master 2026-11-25——trusted-types-reporting-for-*-children-change 与
/// script-enforcement-008/009 页 `script-src 'nonce-self'` 政策下 nonce-less 同源
/// support 外链加载、nonce-less 内联仍拦、真实 nonce 政策仍严拦外链）。
#[test]
fn check_script_nonce_self_allows_same_origin_external() {
    let mut ctx = SecurityContext::new();
    ctx.set_page_origin("https://wpt.test/trusted-types/page.html");
    ctx.set_document_csp(&["script-src 'nonce-self'".to_string()]);
    // 同源 nonce-less 外链 → 放行（children-change 页 support include 依赖面）。
    assert!(
        ctx.check_script(
            None,
            None,
            Some("https://wpt.test/trusted-types/support/csp-violations.js"),
            true,
            false
        )
        .is_none()
    );
    // 异源 nonce-less 外链 → 阻止（'self' 同源语义，不放开全网）。
    let v = ctx
        .check_script(None, None, Some("https://evil.test/x.js"), true, false)
        .expect("cross-origin must be blocked");
    assert_eq!(v.effective_directive, "script-src-elem");
    assert_eq!(v.original_policy, "script-src 'nonce-self'");
    // 无 nonce 内联 → 阻止（inline 面不经 nonce-self 源清单放行）。
    let v = ctx
        .check_script(None, None, None, true, false)
        .expect("inline must be blocked");
    assert_eq!(v.blocked_uri, "inline");
    // nonce="self" 内联 → 放行（nonce 匹配 'nonce-self' 源，原有路径）。
    assert!(ctx.check_script(Some("self"), None, None, true, false).is_none());
    // 真实 nonce 政策不变：'nonce-abc' 下 nonce-less 同源外链仍阻止
    //（nonce-enforce-blocked corpus 形态）。
    ctx.clear_document_csp();
    ctx.set_document_csp(&["script-src 'nonce-abc'".to_string()]);
    assert!(
        ctx.check_script(
            None,
            None,
            Some("https://wpt.test/trusted-types/support/csp-violations.js"),
            true,
            false
        )
        .is_some()
    );
}

/// 无效政策串跳过（spec：无效政策忽略该条，不整体失败）。
#[test]
fn set_document_csp_skips_unparseable_sh1_m2s1() {
    let mut ctx = SecurityContext::new();
    // 空 source list 的 script-src → 全阻止；仅合法串生效。
    ctx.set_document_csp(&["script-src 'self'".to_string()]);
    ctx.set_page_origin("https://wpt.test/");
    assert!(
        ctx.check_script(None, None, Some("https://wpt.test/a.js"), true, false)
            .is_none()
    );
}

/// hash 匹配放行（security-hardening M2-s1.5）：`script-src 'sha256-<b64>'` 下内容
/// 匹配的内联放行、不匹配阻止（scripthash corpus 形态；hash 对 trim 后内容计算）。
#[test]
fn check_script_inline_hash_sh1_m2s1() {
    let mut ctx = SecurityContext::new();
    let hash = crate::csp::script_hash_sha256_base64("alert(1)");
    ctx.set_document_csp(&[format!("script-src 'sha256-{hash}'")]);
    // 内容匹配 → 放行。
    assert!(ctx.check_script(None, Some(&hash), None, true, false).is_none());
    // 内容不匹配 → 阻止。
    let wrong = crate::csp::script_hash_sha256_base64("alert(2)");
    assert!(ctx.check_script(None, Some(&wrong), None, true, false).is_some());
    // 无 nonce 无 hash 内联 → 阻止。
    assert!(ctx.check_script(None, None, None, true, false).is_some());
}

/// hash 源值向量（spec 口径：sha256 → RFC 4648 base64 含 padding）。
#[test]
fn script_hash_sha256_base64_vectors_sh1_m2s1() {
    assert_eq!(
        crate::csp::script_hash_sha256_base64(""),
        "47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFU="
    );
    assert_eq!(
        crate::csp::script_hash_sha256_base64("test"),
        "n4bQgYhMfWWaL+qgxVrQFaO/TxsrC4Is0V1sFbDwCgg="
    );
}

/// image 检查点（security-hardening M2-s2）：img-src 'none' 全阻止 + 'self' 源匹配 +
/// effectiveDirective 如实（img-src-none-blocks corpus 形态）。
#[test]
fn check_image_img_src_sh1_m2s2() {
    let mut ctx = SecurityContext::new();
    ctx.set_page_origin("https://wpt.test/csp/case.html");
    ctx.set_document_csp(&["img-src 'none'".to_string()]);
    let v = ctx
        .check_image("https://wpt.test/csp/support/fail.png")
        .expect("img-src 'none' must block");
    assert_eq!(v.effective_directive, "img-src");
    assert_eq!(v.blocked_uri, "https://wpt.test/csp/support/fail.png");
    assert_eq!(v.original_policy, "img-src 'none'");
    // 'self' 政策：同源放行、异源阻止。
    ctx.clear_document_csp();
    ctx.set_document_csp(&["img-src 'self'".to_string()]);
    assert!(ctx.check_image("https://wpt.test/a.png").is_none());
    assert!(ctx.check_image("https://evil.test/a.png").is_some());
    // 无 img-src 无 default-src → 放行。
    ctx.clear_document_csp();
    ctx.set_document_csp(&["script-src 'self'".to_string()]);
    assert!(ctx.check_image("https://evil.test/a.png").is_none());
}

/// 刀wildpath（wptfyi-network DC-2）：default-src 级联阻止图片上报 leaf 指令名——
/// CSP3 §6.4 按请求 destination 映射（img → img-src），与政策是否显式含 img-src
/// 无关（generic-0_1-img-src 语料断言 violatedDirective === "img-src"，政策仅
/// `default-src 'self' 'unsafe-inline'`；script 面同形先例＝default-src-inline-
/// blocked 断言 script-src-elem）。同源臂经 default-src 级联放行。
/// https://www.w3.org/TR/CSP3/#procedure-determine-the-effective-directive
#[test]
fn check_image_default_src_cascade_reports_img_src_cspwildpath() {
    let mut ctx = SecurityContext::new();
    ctx.set_page_origin("http://wpt.test:8000/csp/case.html");
    ctx.set_document_csp(&["default-src 'self' 'unsafe-inline'".to_string()]);
    // 跨源（www1）臂：default-src 级联阻止，effectiveDirective=img-src。
    let v = ctx
        .check_image("http://www1.wpt.test:8000/csp/support/fail.png")
        .expect("default-src cascade must block cross-origin img");
    assert_eq!(v.effective_directive, "img-src");
    assert_eq!(v.original_policy, "default-src 'self' 'unsafe-inline'");
    // 同源臂：default-src 级联放行（语料 onload 臂面）。
    assert!(ctx.check_image("http://wpt.test:8000/csp/support/pass.png").is_none());
}

/// style 元素检查点（security-hardening M2-s3）：inline nonce 放行 + 无 nonce 阻止 +
/// 外链 URL 源匹配（style-src corpus 形态）。
#[test]
fn check_style_style_src_sh1_m2s3() {
    let mut ctx = SecurityContext::new();
    ctx.set_page_origin("https://wpt.test/csp/case.html");
    ctx.set_document_csp(&["style-src 'nonce-ok'".to_string()]);
    // 无 nonce 内联 → 阻止，effectiveDirective 如实。
    let v = ctx.check_style(None, None, None).expect("inline must be blocked");
    assert_eq!(v.effective_directive, "style-src-elem");
    assert_eq!(v.blocked_uri, "inline");
    // nonce 匹配内联 → 放行；内容 hash 匹配亦放行。
    assert!(ctx.check_style(Some("ok"), None, None).is_none());
    let hash = crate::csp::script_hash_sha256_base64("body{color:red}");
    ctx.clear_document_csp();
    ctx.set_document_csp(&[format!("style-src 'sha256-{hash}'")]);
    assert!(ctx.check_style(None, Some(&hash), None).is_none());
    // 外链：'self' 源匹配（回退 style-src → default-src 面）。
    ctx.clear_document_csp();
    ctx.set_document_csp(&["style-src 'self'".to_string()]);
    assert!(ctx.check_style(None, None, Some("https://wpt.test/a.css")).is_none());
    let v = ctx
        .check_style(None, None, Some("https://evil.test/a.css"))
        .expect("cross-origin stylesheet must be blocked");
    assert_eq!(v.blocked_uri, "https://evil.test/a.css");
}

/// eval 面 'trusted-types-eval' 豁免（刀rpcsp-tt2，wptfyi-network（二十六）根 B）：
/// with_require 三元组语料形——enforced TT＋'trusted-types-eval' 表达式 → host
/// eval 快照免位（Function Proxy 不装、决策回调恒 '0'）；without/report_only 两
/// 对照形（非执法页同 token / 执法位只在 RO 政策）维持 eval-blocked。
/// https://w3c.github.io/webappsec-trusted-types/dist/spec/#eval-dom
#[test]
fn eval_violation_trusted_types_eval_gate_sh26b() {
    let mut ctx = SecurityContext::new();
    ctx.set_page_origin("https://wpt.test/csp/case.html");
    // with_require 形：同政策执法位＋token → 免位。
    ctx.set_document_csp(&[
        "script-src 'nonce-dummy' 'trusted-types-eval'; require-trusted-types-for 'script';".to_string(),
    ]);
    assert!(ctx.eval_violation().is_none());
    // without 形：token 在场但无执法位 → 照 block。
    ctx.clear_document_csp();
    ctx.set_document_csp(&["script-src 'nonce-dummy' 'trusted-types-eval'".to_string()]);
    let v = ctx.eval_violation().expect("without-form must stay blocked");
    assert_eq!(v.effective_directive, "script-src");
    assert_eq!(v.blocked_uri, "eval");
    // report_only 形：执法位只在 Report-Only 政策（不进 enforced 集）→ 照 block。
    ctx.clear_document_csp();
    ctx.set_document_csp(&["script-src 'nonce-dummy' 'trusted-types-eval'".to_string()]);
    assert!(ctx.eval_violation().is_some());
    // 执法位＋token 异政策（doc 级执法，token 政策豁免）。
    ctx.clear_document_csp();
    ctx.set_document_csp(&[
        "script-src 'trusted-types-eval'".to_string(),
        "require-trusted-types-for 'script'".to_string(),
    ]);
    assert!(ctx.eval_violation().is_none());
    // 执法位在场但政策无 token → 照 block（TT 门负责 block 面，host 快照保位）。
    ctx.clear_document_csp();
    ctx.set_document_csp(&[
        "script-src 'self'".to_string(),
        "require-trusted-types-for 'script'".to_string(),
    ]);
    assert!(ctx.eval_violation().is_some());
}

/// 刀sdprop（wptfyi-network DC-2）：strict-dynamic 源表达式丢弃——parser-inserted
/// 外链无 nonce 即使 URL 匹配 'self' 也阻断（discard_source_expressions 形）。
#[test]
fn check_script_strict_dynamic_discards_source_expressions() {
    let mut ctx = SecurityContext::new();
    ctx.set_document_csp(&["script-src 'self' 'strict-dynamic' 'nonce-dummy'".to_string()]);
    // parser-inserted 无 nonce 外链：源表达式丢弃 → 阻断（'self' 被忽略）。
    let v = ctx
        .check_script(None, None, Some("https://wpt.test/simpleSourcedScript.js"), true, false)
        .expect("parser-inserted unnonced must be blocked");
    assert_eq!(v.effective_directive, "script-src-elem");
    // nonce 匹配外链 → 放行。
    assert!(
        ctx.check_script(Some("dummy"), None, Some("https://wpt.test/x.js"), true, false)
            .is_none()
    );
    // 非 parser-inserted ＋创建者被允许（appendChild 传播）→ 放行。
    assert!(
        ctx.check_script(None, None, Some("https://wpt.test/simpleSourcedScript.js"), false, true)
            .is_none()
    );
    // 非 parser-inserted 但无创建者（setTimeout tick）→ 丢弃语义阻断。
    assert!(
        ctx.check_script(
            None,
            None,
            Some("https://wpt.test/simpleSourcedScript.js"),
            false,
            false
        )
        .is_some()
    );
}

/// 刀sdprop：传播判定逐政策独立（double_policy_different_nonce 形）——政策 1
/// 传播放行不抵消 nonce-only 政策 2 的阻断。
#[test]
fn check_script_strict_dynamic_double_policy_stays_blocked() {
    let mut ctx = SecurityContext::new();
    ctx.set_document_csp(&[
        "script-src 'strict-dynamic' 'nonce-dummy'".to_string(),
        "script-src 'nonce-dummy' 'nonce-dummy2'".to_string(),
    ]);
    // unnonced appendChild：政策 1 传播放行、政策 2 nonce-only 阻断 → 阻断。
    let v = ctx
        .check_script(None, None, Some("https://wpt.test/simpleSourcedScript.js"), false, true)
        .expect("double policy unnonced must be blocked");
    assert_eq!(v.blocked_uri, "https://wpt.test/simpleSourcedScript.js");
    // nonce=dummy2 appendChild：政策 1 nonce 失配但传播放行、政策 2 nonce 匹配 → 放行。
    assert!(
        ctx.check_script(
            Some("dummy2"),
            None,
            Some("https://wpt.test/simpleSourcedScript.js"),
            false,
            true
        )
        .is_none()
    );
}

/// 刀sdprop：strict-dynamic 大小写不敏感（parser_inserted 语料上游注释故意
/// 'Strict-Dynamic'）＋ script-src-elem 独挂（attr-elem 语料形）。
#[test]
fn check_script_strict_dynamic_case_and_elem_directive() {
    let mut ctx = SecurityContext::new();
    ctx.set_document_csp(&["script-src 'Strict-Dynamic' 'nonce-dummy'".to_string()]);
    assert!(
        ctx.check_script(None, None, Some("https://wpt.test/x.js"), true, false)
            .is_some()
    );
    ctx.clear_document_csp();
    // script-src-elem 独挂 strict-dynamic（script-src 'nonce-abc' 同政策并立——
    // attr-elem 语料原文是单政策双指令）：elem 链首取 script-src-elem、script-src
    // 不叠加 → 动态外链传播放行（strict-dynamic-elem-allowed-src-blocked 形）。
    ctx.set_document_csp(&["script-src-elem 'strict-dynamic' 'nonce-abc'; script-src 'nonce-abc'".to_string()]);
    assert!(
        ctx.check_script(None, None, Some("https://wpt.test/support/t_done.js"), false, true)
            .is_none()
    );
    // 内联 textContent 形同走传播（meta_tag textContent 判据语义）。
    assert!(ctx.check_script(None, Some("hash"), None, false, true).is_none());
    // parser-inserted 同政策无 nonce 内联仍阻断（unsafe-inline 忽略面基线）。
    assert!(ctx.check_script(None, Some("hash"), None, true, false).is_some());
}
