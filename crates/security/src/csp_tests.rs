//! CSP（内容安全策略）单元测试。

use crate::csp::*;

// ---- 解析测试 ----

#[test]
fn test_csp_parse_default_src() {
    let csp = ContentSecurityPolicy::parse("default-src 'self'");
    assert_eq!(csp.directives.len(), 1);
    assert_eq!(csp.directives[0].name, "default-src");
    assert_eq!(csp.directives[0].values, vec!["'self'"]);
}

#[test]
fn test_csp_parse_multiple_directives() {
    let csp = ContentSecurityPolicy::parse("default-src 'self'; script-src 'unsafe-inline'");
    assert_eq!(csp.directives.len(), 2);
    assert_eq!(csp.directives[0].name, "default-src");
    assert_eq!(csp.directives[1].name, "script-src");
}

#[test]
fn test_csp_parse_empty_values() {
    let csp = ContentSecurityPolicy::parse("upgrade-insecure-requests");
    assert_eq!(csp.directives.len(), 1);
    assert_eq!(csp.directives[0].name, "upgrade-insecure-requests");
    assert!(csp.directives[0].values.is_empty());
}

#[test]
fn test_csp_parse_empty_input() {
    let csp = ContentSecurityPolicy::parse("");
    assert!(csp.directives.is_empty());
}

// ---- 源列表匹配测试 ----

#[test]
fn test_is_resource_allowed_no_directive() {
    let csp = ContentSecurityPolicy::parse("img-src https://example.com");
    assert!(csp.is_resource_allowed("script", "https://evil.com/evil.js", None));
}

#[test]
fn test_is_resource_allowed_default_src() {
    let csp = ContentSecurityPolicy::parse("default-src https://example.com");
    assert!(csp.is_resource_allowed("script", "https://example.com/script.js", None));
    assert!(!csp.is_resource_allowed("script", "https://evil.com/evil.js", None));
}

#[test]
fn test_is_resource_allowed_self() {
    let csp = ContentSecurityPolicy::parse("script-src 'self'");
    let origin = crate::origin::Origin::parse("https://example.com").unwrap();
    assert!(csp.is_resource_allowed("script", "https://example.com/script.js", Some(&origin)));
}

#[test]
fn test_is_resource_allowed_none() {
    let csp = ContentSecurityPolicy::parse("script-src 'none'");
    assert!(!csp.is_resource_allowed("script", "https://example.com/script.js", None));
}

#[test]
fn test_is_resource_allowed_wildcard() {
    let csp = ContentSecurityPolicy::parse("script-src *");
    assert!(csp.is_resource_allowed("script", "https://example.com/script.js", None));
}

#[test]
fn test_is_resource_allowed_wildcard_domain() {
    let csp = ContentSecurityPolicy::parse("script-src *.example.com");
    assert!(csp.is_resource_allowed("script", "https://sub.example.com/script.js", None));
    assert!(!csp.is_resource_allowed("script", "https://notexample.com/script.js", None));
}

/// 刀wildpath-2（wptfyi-network DC-2）：wildcard 域源缺省 port-part＝隐式 scheme
/// 缺省端口——`*.example.com`（无端口）只匹配 :80/:443 形 URL，不匹配显式非缺省
/// 端口（此前 `None => true` 对 :8080/:8444 恒放行＝执法过松）；与 ParsedOriginExpr
/// 桶缺省端口规则（刀wildpath ③）同形收口。URL 无端口形（已是缺省）恒匹配。
/// 语料 wildcard 4 页全带显式端口不受影响（零位移收窄）。
/// https://www.w3.org/TR/CSP3/#match-request-to-source-list
#[test]
fn test_wildcard_domain_implicit_default_port_cspwildpath() {
    // http 形：:80 匹配、:8081 拦。
    let csp = ContentSecurityPolicy::parse("img-src *.wpt.test");
    assert!(csp.is_image_allowed("http://www.wpt.test/support/pass.png", None));
    assert!(csp.is_image_allowed("http://www.wpt.test:80/support/pass.png", None));
    assert!(!csp.is_image_allowed("http://www.wpt.test:8081/support/pass.png", None));
    // https 形：:443 匹配、:8444 拦。
    assert!(csp.is_image_allowed("https://www.wpt.test/support/pass.png", None));
    assert!(csp.is_image_allowed("https://www.wpt.test:443/support/pass.png", None));
    assert!(!csp.is_image_allowed("https://www.wpt.test:8444/support/pass.png", None));
    // `:*` 通配臂不受影响（任意端口仍放行）。
    let star = ContentSecurityPolicy::parse("img-src *.wpt.test:*");
    assert!(star.is_image_allowed("https://www.wpt.test:8444/support/pass.png", None));
    // 前导零端口剥零归一（刀baseuri 同款）。
    assert!(csp.is_image_allowed("http://www.wpt.test:0080/support/pass.png", None));
}

#[test]
fn test_is_resource_allowed_wildcard_domain_port_imgwild() {
    // 刀imgwild：`*.domain:port` 形此前整串进 host suffix 判定（`.wpt.test:8000`
    // 后缀永真假）恒不匹配——port-part 按 CSP3 §match-request-to-source-list
    // 单独比对（数字串相等 / `*` 通配 / URL 缺省端口按 scheme 默认补齐）。
    // 语料判据页：img-src/img-src-host-partial-wildcard-allowed.sub.html
    //（`img-src *.{{host}}:{{ports[http][0]}}`）。
    // https://www.w3.org/TR/CSP3/#match-host-part
    let csp = ContentSecurityPolicy::parse("img-src *.wpt.test:8000");
    assert!(csp.is_image_allowed("http://www.wpt.test:8000/support/pass.png", None));
    assert!(csp.is_image_allowed("http://www1.wpt.test:8000/support/pass.png", None));
    assert!(!csp.is_image_allowed("http://www.wpt.test:8080/support/pass.png", None));
    assert!(!csp.is_image_allowed("http://notwpt.test:8000/support/pass.png", None));
    // URL 缺省端口按 scheme 默认端口补齐：:80 端口源值匹配无端口 http URL。
    let csp = ContentSecurityPolicy::parse("img-src *.wpt.test:80");
    assert!(csp.is_image_allowed("http://www.wpt.test/support/pass.png", None));
    assert!(!csp.is_image_allowed("https://www.wpt.test/support/pass.png", None));
    // `:*` 通配任意端口。
    let csp = ContentSecurityPolicy::parse("img-src *.wpt.test:*");
    assert!(csp.is_image_allowed("http://www.wpt.test:9443/support/pass.png", None));
}

/// R3342：CSP 源表达式须按主机名精确/通配符匹配，禁止纯字符串前缀匹配。
///
/// 修复前 `check_source_list` 用 `url.starts_with(value)` 做前缀匹配——攻击者注册
/// `example.com.evil.com` 域名，`script-src https://example.com` 策略下其脚本
/// `https://example.com.evil.com/x.js` 因 `starts_with("https://example.com")` 为 true
/// 被错误允许（CSP 绕过，可加载任意跨源脚本）。CSP 规范要求源表达式按 host 匹配，
/// `https://example.com` 只匹配 host 恰为 example.com（或显式 `*.example.com` 子域）。
#[test]
fn test_is_resource_allowed_no_prefix_bypass_r3342() {
    // 策略仅允许 https://example.com。
    let csp = ContentSecurityPolicy::parse("script-src https://example.com");

    // 合法：host 恰为 example.com。
    assert!(csp.is_resource_allowed("script", "https://example.com/script.js", None));
    // 绕过尝试 1：攻击者域 example.com.evil.com（修复前 starts_with 误匹配）。
    assert!(
        !csp.is_resource_allowed("script", "https://example.com.evil.com/x.js", None),
        "CSP 源表达式不得前缀匹配，example.com.evil.com 不应被 example.com 策略允许"
    );
    // 绕过尝试 2：攻击者域 evilexample.com（前缀含 example.com 但 host 不同）。
    assert!(
        !csp.is_resource_allowed("script", "https://evilexample.com/x.js", None),
        "evilexample.com 不应被 example.com 策略允许"
    );
    // 合法子路径仍允许（host 不变）。
    assert!(csp.is_resource_allowed("script", "https://example.com/a/b/c.js", None));

    // 裸主机名源表达式（无 scheme）：`script-src example.com`。
    let csp2 = ContentSecurityPolicy::parse("script-src example.com");
    assert!(csp2.is_resource_allowed("script", "https://example.com/s.js", None));
    assert!(csp2.is_resource_allowed("script", "http://example.com/s.js", None));
    assert!(
        !csp2.is_resource_allowed("script", "https://example.com.evil.com/s.js", None),
        "裸主机名源表达式同样不得前缀匹配"
    );
}

// ---- 内联脚本/样式测试 ----

#[test]
fn test_inline_script_unsafe_inline() {
    let csp = ContentSecurityPolicy::parse("script-src 'unsafe-inline'");
    assert!(csp.is_inline_script_allowed(None, None));
}

#[test]
fn test_inline_script_nonce() {
    let csp = ContentSecurityPolicy::parse("script-src 'nonce-abc123'");
    assert!(csp.is_inline_script_allowed(Some("abc123"), None));
    assert!(!csp.is_inline_script_allowed(Some("wrong"), None));
}

#[test]
fn test_inline_script_hash() {
    let csp = ContentSecurityPolicy::parse("script-src 'sha256-base64hash'");
    assert!(csp.is_inline_script_allowed(None, Some("base64hash")));
}

#[test]
fn test_inline_style_unsafe_inline() {
    let csp = ContentSecurityPolicy::parse("style-src 'unsafe-inline'");
    assert!(csp.is_inline_style_allowed(None, None));
}

#[test]
fn test_inline_style_nonce() {
    let csp = ContentSecurityPolicy::parse("style-src 'nonce-abc123'");
    assert!(csp.is_inline_style_allowed(Some("abc123"), None));
}

// ---- 导航/文档指令测试 ----

#[test]
fn test_base_uri_allowed() {
    let csp = ContentSecurityPolicy::parse("base-uri 'self'");
    let origin = crate::origin::Origin::parse("https://example.com").unwrap();
    assert!(csp.is_base_uri_allowed("https://example.com/base", Some(&origin)));
}

#[test]
fn test_base_uri_no_directive() {
    let csp = ContentSecurityPolicy::parse("default-src 'none'");
    assert!(csp.is_base_uri_allowed("https://example.com/base", None));
}

// 刀baseuri：port-part 剥前导零（CSP3 §match-request-to-source-list——policy
// `:08000` 放行 URL `:8000`，base-uri-allow-leading-zero-port 语料判据；此前
// 串相等假拦）。含 host-source path-part 形与 'self' 邻近面零漂移。
#[test]
fn test_base_uri_leading_zero_port_baseuri() {
    let csp = ContentSecurityPolicy::parse("base-uri https://example.com:08000/");
    assert!(csp.is_base_uri_allowed("https://example.com:8000/", None));
    // 反向：URL 带零、表达式不带。
    let csp2 = ContentSecurityPolicy::parse("base-uri https://example.com:8000/");
    assert!(csp2.is_base_uri_allowed("https://example.com:08000/", None));
    // 全零形归 "0"。
    let csp3 = ContentSecurityPolicy::parse("base-uri https://example.com:0000/");
    assert!(csp3.is_base_uri_allowed("https://example.com:0/", None));
    // 不等端口仍拦。
    assert!(!csp2.is_base_uri_allowed("https://example.com:8080/", None));
    // 裸 wildcard 域 + 端口（wildcard_idxs 桶 → port_part_matches 同款剥零）。
    let csp4 = ContentSecurityPolicy::parse("base-uri *.example.com:0443");
    assert!(csp4.is_base_uri_allowed("https://sub.example.com:443/", None));
}

#[test]
fn test_form_action_allowed() {
    let csp = ContentSecurityPolicy::parse("form-action 'self'");
    let origin = crate::origin::Origin::parse("https://example.com").unwrap();
    assert!(csp.is_form_action_allowed("https://example.com/submit", Some(&origin)));
}

#[test]
fn test_frame_ancestors_none() {
    let csp = ContentSecurityPolicy::parse("frame-ancestors 'none'");
    let embedder = crate::origin::Origin::parse("https://evil.com").unwrap();
    assert!(!csp.is_frame_ancestor_allowed(&embedder));
}

#[test]
fn test_frame_ancestors_self() {
    let csp = ContentSecurityPolicy::parse("frame-ancestors 'self'");
    let embedder = crate::origin::Origin::parse("https://example.com").unwrap();
    assert!(csp.is_frame_ancestor_allowed(&embedder));
}

#[test]
fn test_sandbox_flags() {
    let csp = ContentSecurityPolicy::parse("sandbox allow-scripts allow-forms");
    let flags = csp.sandbox_flags().unwrap();
    assert_eq!(flags.len(), 2);
}

#[test]
fn test_sandbox_empty() {
    let csp = ContentSecurityPolicy::parse("sandbox");
    let flags = csp.sandbox_flags().unwrap();
    assert!(flags.is_empty());
}

// R3389：CSP directive name / sandbox token 须 ASCII 大小写不敏感匹配，空源列表等价 'none'。
// 三处 CSP spec 合规修复回归锁定。

#[test]
fn test_sandbox_token_case_insensitive_r3389() {
    // 全大写 token 须识别（CSP §6.3.2 sandbox token 大小写不敏感，与 HTML iframe 同根）
    let csp = ContentSecurityPolicy::parse("sandbox ALLOW-SCRIPTS ALLOW-FORMS");
    let flags = csp.sandbox_flags().unwrap();
    assert_eq!(flags.len(), 2, "全大写 sandbox token 须识别");
    // 首字母大写（HTML/CSP 常见书写）
    let csp = ContentSecurityPolicy::parse("sandbox Allow-Same-Origin Allow-Top-Navigation");
    let flags = csp.sandbox_flags().unwrap();
    assert_eq!(flags.len(), 2, "首字母大写 sandbox token 须识别");
    // 小写回归保护
    let csp = ContentSecurityPolicy::parse("sandbox allow-scripts allow-forms");
    assert_eq!(csp.sandbox_flags().unwrap().len(), 2);
}

#[test]
fn test_directive_name_case_insensitive_r3389() {
    // mixed-case 指令名须按大小写不敏感匹配（CSP §2.2.1 parse step 4 小写化 directive name）。
    // 旧实现：`Script-Src 'none'` 被当未知指令丢弃 → 回退 default-src（缺省）→ 放行 = CSP 绕过。
    let csp = ContentSecurityPolicy::parse("Script-Src 'none'");
    assert!(
        !csp.is_resource_allowed("script", "https://evil.com/evil.js", None),
        "mixed-case 指令名须识别，'none' 应阻断脚本"
    );
    // 首字母大写 + 小写混合（用 host 而非 'self'，避免依赖 document_origin）
    let csp = ContentSecurityPolicy::parse("DEFAULT-SRC https://example.com");
    assert!(csp.is_resource_allowed("script", "https://example.com/s.js", None));
    assert!(!csp.is_resource_allowed("script", "https://evil.com/s.js", None));
    // 解析后指令名须规范化为小写
    let csp = ContentSecurityPolicy::parse("Script-Src 'none'");
    assert_eq!(csp.directives[0].name, "script-src");
}

// 刀hdrcsp2（wptfyi-network generic header 双生 16 臂）：CSP3 §parse-serialized-policy
// ASCII whitespace 分隔 + 名/值非 ASCII 丢整指令语义回归锁定（WPT
// only-valid-whitespaces-are-allowed / invalid-characters-in-policy 判据面）。

#[test]
fn test_ascii_whitespace_and_non_ascii_directive_drop_hdrcsp2() {
    let img = "https://wpt.test/content-security-policy/support/pass.png";
    // NBSP (U+00A0) / VT (U+000B) 非 ASCII whitespace——`img-src\u{a0}'none'`
    // 名字段含非 ASCII → 丢指令 → 放行（旧 split_whitespace Unicode 语义误拆阻断）。
    assert!(
        ContentSecurityPolicy::parse("img-src\u{a0}'none'").is_resource_allowed("img", img, None),
        "NBSP 名字段须丢指令放行"
    );
    assert!(
        ContentSecurityPolicy::parse("img-src\u{b}'none'").is_resource_allowed("img", img, None),
        "VT 名字段须丢指令放行"
    );
    // TAB (U+0009) / FF (U+000C) 有效分隔——img-src 生效，'none' 阻断。
    assert!(!ContentSecurityPolicy::parse("img-src\u{9}'none'").is_resource_allowed("img", img, None));
    assert!(!ContentSecurityPolicy::parse("img-src\u{c}'none'").is_resource_allowed("img", img, None));
    // TAB 在值内为源分隔符——源列表不含 wpt.test → 阻断。
    assert!(
        !ContentSecurityPolicy::parse("img-src http://example.com\u{9}http://example2.com")
            .is_resource_allowed("img", img, None)
    );
    // 值含非 ASCII（坏 token 混入）→ 丢整指令 → 放行（旧实现保留 'none' 误阻断）。
    assert!(
        ContentSecurityPolicy::parse("img-src 'none' \u{a1}invalid-source; style-src 'none'")
            .is_resource_allowed("img", img, None)
    );
    // 非 ASCII 引号源形（‘none’）同理丢整指令。
    assert!(ContentSecurityPolicy::parse("img-src \u{2018}none\u{2019}").is_resource_allowed("img", img, None));
    // 名含非 ASCII → 丢该指令；同政策其他指令不受影响（img-src 照常阻断）。
    assert!(
        !ContentSecurityPolicy::parse("img-src 'none'; style\u{a1}-src 'none'").is_resource_allowed("img", img, None)
    );
    // 其他指令坏值不连坐 img-src（「should not affect other directives」）。
    assert!(
        !ContentSecurityPolicy::parse("img-src 'none'; style-src \u{a1}invalid-source 'none'")
            .is_resource_allowed("img", img, None)
    );
}

// 刀hdrcsp3（wptfyi-network only-valid-whitespaces VT-in-value 双臂）：CSP3
// §parse-serialized-source-list 非 ASCII whitespace 毒化形「丢整指令」回归锁定。
// 刀rpnnt（nonce 尾随字符簇）收窄——引号开头残缺 token 跳过保留指令（下方
// 刀rpnnt 群断言），非引号非法形维持 fatal-drop。

#[test]
fn test_invalid_source_expression_drops_directive_hdrcsp3() {
    let img = "https://wpt.test/content-security-policy/support/pass.png";
    // VT (U+000B) 非 ASCII whitespace → 单 token host-source 含非法 host
    // 字符 → 丢指令放行（本机 chromium oracle：Chrome 毒化整列表为 block-all，
    // 该 WPT 判据面期望 fatal-drop 形放行）。
    assert!(
        ContentSecurityPolicy::parse("img-src http://example.com\u{b}http://example2.com")
            .is_resource_allowed("img", img, None),
        "VT-in-value 须按 fatal-drop 丢指令放行"
    );
    // fatal-drop 连坐同列表有效 token（'self' 不幸存——spec 语义非 Chrome 毒化形）。
    assert!(
        ContentSecurityPolicy::parse("img-src 'self' http://example.com\u{b}http://example2.com")
            .is_resource_allowed("img", img, None),
        "坏 token 须丢整指令，'self' 不幸存"
    );
    // 丢指令后回退 default-src——刀rpnnt 收窄后仅控制字符/非引号非法形保此语义；
    // 引号形残缺 token 走跳过保留（下方引号形群）。
    let origin = crate::origin::Origin::parse("https://wpt.test").unwrap();
    assert!(
        ContentSecurityPolicy::parse("img-src http://:8080; default-src 'self'").is_resource_allowed(
            "img",
            img,
            Some(&origin)
        ),
        "img-src（非引号非法形）丢弃后须回退 default-src"
    );
    // 非引号非法形 → 指令整条丢弃（hdrcsp3 语义保真）。
    for (policy, why) in [
        ("img-src http://:8080", "空 host"),
        ("img-src https://example.com?a=b", "host 含 ?"),
        ("img-src http://example.com:", "空 port"),
    ] {
        assert!(
            ContentSecurityPolicy::parse(policy).directives.is_empty(),
            "{why} 须丢整指令: {policy}"
        );
    }
    // 刀rpnnt：引号开头残缺 token（keyword/hash/nonce 源形）→ 跳过 token、保留
    // 指令（nonce-with-trailing-characters-blocked 判据——'nonce-driver' 须幸存，
    // 丢整指令＝零政策全放行假 Timeout）。指令幸存但残缺 token 不参与匹配：
    // 'nonce-abc'X 不匹配 nonce abc；'bogus!' 不匹配任何源＝img-src 全阻断（无
    // default-src 回退——指令在场）。
    let origin_kept = crate::origin::Origin::parse("https://wpt.test").unwrap();
    let pol = ContentSecurityPolicy::parse("img-src 'bogus!'; default-src 'self'");
    assert_eq!(pol.directives.len(), 2, "引号形残缺 token 不丢指令");
    assert!(
        !pol.is_resource_allowed("img", img, Some(&origin_kept)),
        "'bogus!' 幸存后 img-src 全阻断（无 default-src 回退）"
    );
    let pol = ContentSecurityPolicy::parse("script-src 'nonce-driver' 'nonce-abc'X");
    assert_eq!(pol.directives.len(), 1, "nonce 尾随字符 token 不丢指令");
    assert!(
        !pol.is_inline_script_allowed_hashes(Some("abc"), &[]),
        "'nonce-abc'X 尾随字符不注册 nonce abc"
    );
    assert!(
        pol.is_inline_script_allowed_hashes(Some("driver"), &[]),
        "'nonce-driver' 幸存照常注册"
    );
    // 语料合法形保全（任一误判都会把现行 Pass 面翻成放行）。
    for policy in [
        "img-src 'trusted-types-eval'",
        "img-src 'nonce-self'",
        "script-src 'SHA256-abc=' 'Sha512-abc='",
        "img-src 'sha256-fRoLYKuw-uj65N-txt0='",
        "img-src 'nonce-noncy+/nonce='",
        "img-src *:*/content-security-policy/support/resource.py",
        "img-src about: blob: data:",
        "img-src https://example.com",
        "img-src http://*:8080/path",
        "img-src http://[::1]:8080",
        "base-uri https://www1%2Ewpt.test:80/",
        "img-src http://under_score.example.com",
        // runner 模板残留容差：{{domains[]}} 未展开形按语料既有惰性语义保留。
        "base-uri {{location[scheme]}}://www1%2E{{domains[]}}:{{ports[http][0]}}/",
        "frame-ancestors 'self' http://example.com",
        "img-src http://example.com http://example2.com",
    ] {
        assert!(
            !ContentSecurityPolicy::parse(policy).directives.is_empty(),
            "语料合法形不得误判丢弃: {policy}"
        );
    }
    // 非源列表指令不经本谓词（sandbox/require-trusted-types-for 值非源表达式）。
    assert!(
        !ContentSecurityPolicy::parse("sandbox allow-scripts 'bogus!'")
            .directives
            .is_empty(),
        "sandbox 值不做源表达式校验"
    );
    assert!(
        !ContentSecurityPolicy::parse("require-trusted-types-for 'script'")
            .directives
            .is_empty(),
        "require-trusted-types-for 值不做源表达式校验"
    );
    // 有效列表仍照常阻断（放行方向翻转不得波及阻断面）。
    assert!(
        !ContentSecurityPolicy::parse("img-src http://example.com http://example2.com")
            .is_resource_allowed("img", img, None),
        "有效 host-source 列表仍须阻断 wpt.test 资源"
    );
}

#[test]
fn test_empty_source_list_blocks_all_r3389() {
    // 空源列表等价只含 'none'，须阻断全部（CSP §6.7.2.7）。
    // 旧实现：`script-src`（无值）空列表返回 true（放行全部）= CSP 绕过。
    let csp = ContentSecurityPolicy::parse("script-src");
    assert!(
        !csp.is_resource_allowed("script", "https://example.com/s.js", None),
        "空源列表应阻断全部资源"
    );
    assert!(
        !csp.is_resource_allowed("script", "https://evil.com/s.js", None),
        "空源列表应阻断全部资源"
    );
}

#[test]
fn test_none_ignored_when_other_source_present_r3389() {
    // 'none' 与其它源共存时须被忽略（CSP §6.7.2.7 注：'none' ignored if other source present）。
    // 旧实现：`script-src 'none' 'self'` 因 'none' 在场而阻断 self（过度阻断，非 spec 语义）。
    let origin = crate::origin::Origin::parse("https://example.com").unwrap();
    let csp = ContentSecurityPolicy::parse("script-src 'none' 'self'");
    assert!(
        csp.is_resource_allowed("script", "https://example.com/s.js", Some(&origin)),
        "'none' 与 'self' 共存时应忽略 'none'，放行 self"
    );
    assert!(
        !csp.is_resource_allowed("script", "https://evil.com/s.js", Some(&origin)),
        "非 self 仍应阻断"
    );
    // 'none' 独占时仍阻断全部（回归保护）
    let csp = ContentSecurityPolicy::parse("script-src 'none'");
    assert!(!csp.is_resource_allowed("script", "https://example.com/s.js", None));
}

#[test]
fn test_navigate_to_allowed() {
    let csp = ContentSecurityPolicy::parse("navigate-to 'self'");
    let origin = crate::origin::Origin::parse("https://example.com").unwrap();
    assert!(csp.is_navigate_to_allowed("https://example.com/page", Some(&origin)));
}

// ---- 资源类型便捷方法测试 ----

#[test]
fn test_connect_src() {
    let csp = ContentSecurityPolicy::parse("connect-src https://api.example.com");
    assert!(csp.is_connect_allowed("https://api.example.com/data", None));
    assert!(!csp.is_connect_allowed("https://evil.com/api", None));
}

#[test]
fn test_font_src() {
    let csp = ContentSecurityPolicy::parse("font-src https://fonts.example.com");
    assert!(csp.is_font_allowed("https://fonts.example.com/font.woff", None));
}

#[test]
fn test_media_src() {
    let csp = ContentSecurityPolicy::parse("media-src https://media.example.com");
    assert!(csp.is_media_allowed("https://media.example.com/video.mp4", None));
}

#[test]
fn test_object_src() {
    let csp = ContentSecurityPolicy::parse("object-src 'none'");
    assert!(!csp.is_object_allowed("https://example.com/flash.swf", None));
}

#[test]
fn test_frame_src_fallback() {
    let csp = ContentSecurityPolicy::parse("child-src https://child.example.com");
    assert!(csp.is_frame_allowed("https://child.example.com/frame.html", None));
}

#[test]
fn test_worker_src_fallback() {
    let csp = ContentSecurityPolicy::parse("script-src https://scripts.example.com");
    assert!(csp.is_worker_allowed("https://scripts.example.com/worker.js", None));
}

#[test]
fn test_manifest_src() {
    let csp = ContentSecurityPolicy::parse("manifest-src https://app.example.com");
    assert!(csp.is_manifest_allowed("https://app.example.com/manifest.json", None));
}

#[test]
fn test_is_script_element_allowed() {
    let csp = ContentSecurityPolicy::parse("script-src https://scripts.example.com");
    assert!(csp.is_script_element_allowed("https://scripts.example.com/app.js", None));
}

#[test]
fn test_is_script_element_allowed_port_wildcard() {
    // CSP3 port-part `*`：任意端口匹配（含缺省端口省略形）——`host:*` 形源值
    //（刀sridom sri_hash 语料 `{{domains[www]}}:*`）此前端口字面比对恒不匹配。
    // https://www.w3.org/TR/CSP3/#match-request-to-source-list
    let csp = ContentSecurityPolicy::parse("script-src scripts.example.com:*");
    assert!(csp.is_script_element_allowed("https://scripts.example.com:8443/app.js", None));
    assert!(csp.is_script_element_allowed("https://scripts.example.com/app.js", None));
    let csp = ContentSecurityPolicy::parse("script-src scripts.example.com:8443");
    assert!(!csp.is_script_element_allowed("https://scripts.example.com/app.js", None));
}

#[test]
fn test_is_script_element_allowed_fallback() {
    let csp = ContentSecurityPolicy::parse("default-src https://example.com");
    assert!(csp.is_script_element_allowed("https://example.com/script.js", None));
}

#[test]
fn test_is_style_element_allowed() {
    let csp = ContentSecurityPolicy::parse("style-src https://styles.example.com");
    assert!(csp.is_style_element_allowed("https://styles.example.com/style.css", None));
}

#[test]
fn test_is_style_element_allowed_fallback() {
    let csp = ContentSecurityPolicy::parse("default-src https://example.com");
    assert!(csp.is_style_element_allowed("https://example.com/style.css", None));
}

// ---- upgrade-insecure-requests / report 测试 ----

#[test]
fn test_upgrade_insecure_requests() {
    let csp = ContentSecurityPolicy::parse("upgrade-insecure-requests");
    assert!(csp.has_upgrade_insecure_requests());
}

#[test]
fn test_report_uri() {
    let csp = ContentSecurityPolicy::parse("report-uri /csp-report");
    assert_eq!(csp.report_uri(), Some("/csp-report"));
}

#[test]
fn test_report_to() {
    let csp = ContentSecurityPolicy::parse("report-to csp-endpoint");
    assert_eq!(csp.report_to(), Some("csp-endpoint"));
}

// ---- script-src-attr / style-src-attr 测试 ----

#[test]
fn test_script_src_attr_allows_unsafe_inline() {
    let csp = ContentSecurityPolicy::parse("script-src 'unsafe-inline'");
    assert!(csp.is_script_attr_allowed(None, None));
}

#[test]
fn test_script_src_attr_blocks_no_directive() {
    let csp = ContentSecurityPolicy::parse("default-src 'none'");
    assert!(!csp.is_script_attr_allowed(None, None));
}

#[test]
fn test_script_src_attr_allows_nonce() {
    let csp = ContentSecurityPolicy::parse("script-src 'nonce-abc123'");
    assert!(csp.is_script_attr_allowed(Some("abc123"), None));
}

#[test]
fn test_script_src_attr_blocks_wrong_nonce() {
    let csp = ContentSecurityPolicy::parse("script-src 'nonce-abc123'");
    assert!(!csp.is_script_attr_allowed(Some("wrong"), None));
}

#[test]
fn test_script_src_attr_unsafe_hashes_allows_hash() {
    let csp = ContentSecurityPolicy::parse("script-src 'sha256-base64hash'");
    assert!(!csp.is_script_attr_allowed(None, Some("base64hash")));

    let csp2 = ContentSecurityPolicy::parse("script-src 'unsafe-hashes' 'sha256-base64hash'");
    assert!(csp2.is_script_attr_allowed(None, Some("base64hash")));
}

#[test]
fn test_script_src_attr_fallback_to_script_src() {
    let csp = ContentSecurityPolicy::parse("script-src 'unsafe-inline'");
    assert!(csp.is_script_attr_allowed(None, None));
}

#[test]
fn test_script_src_attr_explicit_directive() {
    let csp = ContentSecurityPolicy::parse("script-src 'unsafe-inline'; script-src-attr 'none'");
    assert!(!csp.is_script_attr_allowed(None, None));
}

#[test]
fn test_style_src_attr_allows_unsafe_inline() {
    let csp = ContentSecurityPolicy::parse("style-src 'unsafe-inline'");
    assert!(csp.is_style_attr_allowed(None, None));
}

#[test]
fn test_style_src_attr_blocks_default_none() {
    let csp = ContentSecurityPolicy::parse("default-src 'none'");
    assert!(!csp.is_style_attr_allowed(None, None));
}

#[test]
fn test_style_src_attr_allows_nonce() {
    let csp = ContentSecurityPolicy::parse("style-src 'nonce-xyz789'");
    assert!(csp.is_style_attr_allowed(Some("xyz789"), None));
}

#[test]
fn test_style_src_attr_unsafe_hashes() {
    let csp = ContentSecurityPolicy::parse("style-src 'unsafe-hashes' 'sha256-abc123'");
    assert!(csp.is_style_attr_allowed(None, Some("abc123")));
}

// ---- unsafe-eval / wasm-unsafe-eval 测试 ----

#[test]
fn test_eval_blocked_with_self() {
    let csp = ContentSecurityPolicy::parse("default-src 'self'");
    assert!(!csp.is_eval_allowed());
}

#[test]
fn test_eval_allowed_with_unsafe_eval() {
    let csp = ContentSecurityPolicy::parse("script-src 'unsafe-eval'");
    assert!(csp.is_eval_allowed());
}

#[test]
fn test_eval_blocked_without_unsafe_eval() {
    let csp = ContentSecurityPolicy::parse("script-src 'self'");
    assert!(!csp.is_eval_allowed());
}

#[test]
fn test_eval_allowed_with_wildcard() {
    let csp = ContentSecurityPolicy::parse("script-src *");
    assert!(csp.is_eval_allowed());
}

#[test]
fn test_wasm_eval_allowed_by_unsafe_eval() {
    let csp = ContentSecurityPolicy::parse("script-src 'unsafe-eval'");
    assert!(csp.is_wasm_eval_allowed());
}

#[test]
fn test_wasm_eval_allowed_by_wasm_unsafe_eval() {
    let csp = ContentSecurityPolicy::parse("script-src 'wasm-unsafe-eval'");
    assert!(csp.is_wasm_eval_allowed());
    assert!(!csp.is_eval_allowed());
}

#[test]
fn test_wasm_eval_blocked_by_default() {
    let csp = ContentSecurityPolicy::parse("script-src 'self'");
    assert!(!csp.is_wasm_eval_allowed());
}

#[test]
fn test_wasm_eval_allowed_with_wildcard() {
    let csp = ContentSecurityPolicy::parse("script-src *");
    assert!(csp.is_wasm_eval_allowed());
}

#[test]
fn test_wasm_eval_fallback_to_default_src() {
    let csp = ContentSecurityPolicy::parse("default-src 'unsafe-eval'");
    assert!(csp.is_wasm_eval_allowed());
}

// ---- strict-dynamic 测试 ----

#[test]
fn test_strict_dynamic_not_set_by_default() {
    let csp = ContentSecurityPolicy::parse("script-src 'self'");
    assert!(!csp.has_strict_dynamic());
}

#[test]
fn test_strict_dynamic_detected() {
    let csp = ContentSecurityPolicy::parse("script-src 'strict-dynamic' 'nonce-abc'");
    assert!(csp.has_strict_dynamic());
}

#[test]
fn test_strict_dynamic_in_default_src() {
    let csp = ContentSecurityPolicy::parse("default-src 'strict-dynamic'");
    assert!(csp.has_strict_dynamic());
}

#[test]
fn test_strict_dynamic_not_in_other_directives() {
    let csp = ContentSecurityPolicy::parse("style-src 'strict-dynamic'");
    assert!(!csp.has_strict_dynamic());
}

#[test]
fn test_strict_dynamic_with_nonce_trust_chain() {
    let csp = ContentSecurityPolicy::parse("script-src 'strict-dynamic' 'nonce-abc123'");
    assert!(csp.has_strict_dynamic());
    assert!(csp.is_inline_script_allowed(Some("abc123"), None));
}

#[test]
fn test_strict_dynamic_url_matching() {
    let csp = ContentSecurityPolicy::parse("script-src 'strict-dynamic' https://trusted.com");
    assert!(csp.is_resource_allowed("script", "https://trusted.com/script.js", None));
}

// ---- report-sample 测试 ----

#[test]
fn test_report_sample_not_set_by_default() {
    let csp = ContentSecurityPolicy::parse("script-src 'self'");
    assert!(!csp.has_report_sample());
}

#[test]
fn test_report_sample_in_script_src() {
    let csp = ContentSecurityPolicy::parse("script-src 'report-sample' 'self'");
    assert!(csp.has_report_sample());
}

#[test]
fn test_report_sample_in_style_src() {
    let csp = ContentSecurityPolicy::parse("style-src 'report-sample'");
    assert!(csp.has_report_sample());
}

#[test]
fn test_report_sample_in_default_src() {
    let csp = ContentSecurityPolicy::parse("default-src 'report-sample'");
    assert!(csp.has_report_sample());
}

// ---- report-only 模式正确区分测试 ----

#[test]
fn test_report_only_never_blocks_resource() {
    let csp_only = ContentSecurityPolicyReportOnly::parse("script-src 'none'");
    assert!(csp_only.check_resource("script", "https://evil.com/evil.js", None, None));
}

#[test]
fn test_report_only_calls_callback_on_violation() {
    use std::sync::{Arc, Mutex};
    let violations = Arc::new(Mutex::new(Vec::new()));
    let violations_clone = violations.clone();
    let callback = move |url: &str, directive: &str, blocked: &str| {
        violations_clone
            .lock()
            .unwrap()
            .push((url.to_string(), directive.to_string(), blocked.to_string()));
    };
    let csp_only = ContentSecurityPolicyReportOnly::parse("script-src 'none'");
    let allowed = csp_only.check_resource("script", "https://evil.com/evil.js", None, Some(&callback));
    assert!(allowed);
    let v = violations.lock().unwrap();
    assert_eq!(v.len(), 1);
    assert_eq!(v[0].0, "https://evil.com/evil.js");
    assert_eq!(v[0].1, "script-src");
}

#[test]
fn test_report_only_no_callback_when_allowed() {
    use std::sync::{Arc, Mutex};
    let violations = Arc::new(Mutex::new(Vec::new()));
    let violations_clone = violations.clone();
    let callback = move |url: &str, directive: &str, blocked: &str| {
        violations_clone
            .lock()
            .unwrap()
            .push((url.to_string(), directive.to_string(), blocked.to_string()));
    };
    let csp_only = ContentSecurityPolicyReportOnly::parse("script-src 'self'");
    let allowed = csp_only.check_resource("script", "/local.js", None, Some(&callback));
    assert!(allowed);
    assert!(violations.lock().unwrap().is_empty());
}

// ---- CSP 多策略组合和 scheme-source 测试 ----

#[test]
fn test_multiple_csp_policies_most_restrictive_wins() {
    let csp1 = ContentSecurityPolicy::parse("script-src https://a.com");
    let csp2 = ContentSecurityPolicy::parse("script-src https://b.com");
    assert!(csp1.is_resource_allowed("script", "https://a.com/lib.js", None));
    assert!(!csp2.is_resource_allowed("script", "https://a.com/lib.js", None));
    assert!(!csp1.is_resource_allowed("script", "https://b.com/lib.js", None));
    assert!(csp2.is_resource_allowed("script", "https://b.com/lib.js", None));
}

#[test]
fn test_scheme_source_https() {
    let csp = ContentSecurityPolicy::parse("script-src https:");
    assert!(csp.is_resource_allowed("script", "https://any.com/script.js", None));
    assert!(!csp.is_resource_allowed("script", "http://any.com/script.js", None));
}

#[test]
fn test_data_uri_blocked_by_default() {
    let csp = ContentSecurityPolicy::parse("default-src 'self'");
    assert!(!csp.is_resource_allowed("img", "data:image/png;base64,abc", None));
}

#[test]
fn test_blob_uri_blocked_by_default() {
    let csp = ContentSecurityPolicy::parse("default-src 'self'");
    assert!(!csp.is_resource_allowed("script", "blob:https://example.com/uuid", None));
}

// ---- 刀rpcsp-media：host-source path-part 匹配（CSP3 §6.6.2.6 path matching）----
// 语料 pathed host-source（`http://host:port/` 尾斜杠与精确路径形）此前整体回退
// 整串相等恒不匹配——media-src-redir-bug / gen script-tag 页误阻实证（run3→run4
// 全量 A/B +21P/−17F/−4T 零回退）。

#[test]
fn test_host_source_trailing_slash_path_prefix() {
    let csp = ContentSecurityPolicy::parse("media-src http://www2.example.com:8000/ 'self'");
    assert!(csp.is_resource_allowed("media", "http://www2.example.com:8000/media/A4.webm", None));
    assert!(csp.is_resource_allowed("media", "http://www2.example.com:8000", None));
    assert!(!csp.is_resource_allowed("media", "http://other.example.com:8000/media/A4.webm", None));
    assert!(!csp.is_resource_allowed("media", "https://www2.example.com:8000/media/A4.webm", None));
    assert!(!csp.is_resource_allowed("media", "http://www2.example.com:8001/media/A4.webm", None));
}

#[test]
fn test_host_source_exact_path_segment_boundary() {
    let csp = ContentSecurityPolicy::parse("script-src http://a.example.com:8000/resources/testharness.js");
    assert!(csp.is_resource_allowed("script", "http://a.example.com:8000/resources/testharness.js", None));
    // 前缀后须紧跟 '/'（不得吞半段 segment）。
    assert!(!csp.is_resource_allowed("script", "http://a.example.com:8000/resources/testharness.js.map", None));
    // query 不参与 path 匹配（CSP3 §6.6.2.6）。
    assert!(csp.is_resource_allowed("script", "http://a.example.com:8000/resources/testharness.js?x=1", None));
}

// ---- 刀rpjsnav：javascript: URL 导航 inline 检查（unsafe-hashes/javascript_src_
// denied_*-href 语料判据：hash 需 'unsafe-hashes' 在场、nonce 不适用导航面；
// hash 输入＝整条 URL 串含 scheme 前缀——'sha256-l0Wx...' =
// sha256("javascript:navigated();")）----

#[test]
fn test_javascript_url_unsafe_hashes_allows_matching_hash() {
    // allowed-href 形：'unsafe-hashes' + 匹配 hash → 放行。
    let csp = ContentSecurityPolicy::parse(
        "script-src 'unsafe-hashes' 'nonce-abc' 'sha256-l0Wxf12cHMZT6UQ2zsQ7AcFSb6Y198d37Ki8zWITecM='",
    );
    assert!(csp.is_javascript_url_allowed(Some("l0Wxf12cHMZT6UQ2zsQ7AcFSb6Y198d37Ki8zWITecM=")));
}

#[test]
fn test_javascript_url_missing_unsafe_hashes_blocks_matching_hash() {
    // denied_missing_unsafe_hashes-href 形：nonce 源在场 + 匹配 hash、缺
    // 'unsafe-hashes' → 仍阻（导航面 nonce 不构成放行）。
    let csp =
        ContentSecurityPolicy::parse("script-src 'nonce-abc' 'sha256-l0Wxf12cHMZT6UQ2zsQ7AcFSb6Y198d37Ki8zWITecM='");
    assert!(!csp.is_javascript_url_allowed(Some("l0Wxf12cHMZT6UQ2zsQ7AcFSb6Y198d37Ki8zWITecM=")));
}

#[test]
fn test_javascript_url_wrong_hash_blocks() {
    // denied_wrong_hash-href 形：'unsafe-hashes' 在场但 hash 不匹配 → 阻。
    let csp = ContentSecurityPolicy::parse(
        "script-src 'unsafe-hashes' 'nonce-abc' 'sha256-wrongwrongwrongwrongwrongwrongwrongwrongwro='",
    );
    assert!(!csp.is_javascript_url_allowed(Some("l0Wxf12cHMZT6UQ2zsQ7AcFSb6Y198d37Ki8zWITecM=")));
}

#[test]
fn test_javascript_url_unsafe_inline_allows() {
    let csp = ContentSecurityPolicy::parse("script-src 'unsafe-inline'");
    assert!(csp.is_javascript_url_allowed(Some("does-not-matter")));
}

#[test]
fn test_javascript_url_elem_chain_fallback() {
    // 元素面链：显式 script-src-elem 首取；无任一 script 指令回 default-src。
    let csp = ContentSecurityPolicy::parse(
        "script-src-elem 'unsafe-hashes' 'sha256-l0Wxf12cHMZT6UQ2zsQ7AcFSb6Y198d37Ki8zWITecM='",
    );
    assert!(csp.is_javascript_url_allowed(Some("l0Wxf12cHMZT6UQ2zsQ7AcFSb6Y198d37Ki8zWITecM=")));
    let csp_default = ContentSecurityPolicy::parse(
        "default-src 'unsafe-hashes' 'sha256-l0Wxf12cHMZT6UQ2zsQ7AcFSb6Y198d37Ki8zWITecM='",
    );
    assert!(csp_default.is_javascript_url_allowed(Some("l0Wxf12cHMZT6UQ2zsQ7AcFSb6Y198d37Ki8zWITecM=")));
    let csp_style_only = ContentSecurityPolicy::parse("style-src 'unsafe-hashes'");
    assert!(csp_style_only.is_javascript_url_allowed(Some("l0Wxf12cHMZT6UQ2zsQ7AcFSb6Y198d37Ki8zWITecM=")));
}

#[test]
fn test_javascript_url_no_directive_allows() {
    // 无 script/default-src 指令（如独立 frame-ancestors 政策）→ 放行。
    let csp = ContentSecurityPolicy::parse("frame-ancestors 'self'");
    assert!(csp.is_javascript_url_allowed(Some("anything")));
}

// ==== 刀cspwild（2026-12-22）：source-matching 语义三钉面 ====
// 语料判据页：script-src-wildcards-disallowed / scripthash-base64url-converts-
// to-base64 / scripthash-case-insensitive / scriptnonce-ignore-unsafeinline /
// script-src-1_2（`script-src *` 下 inline script 与 attr handler 均须拦）。
// https://www.w3.org/TR/CSP3/#match-request-to-source-list
// https://www.w3.org/TR/CSP3/#match-name-to-source-list

#[test]
fn test_wildcard_not_match_local_scheme_cspwild() {
    // `*` host 通配不匹配 blob/data/filesystem（CSP3 §6.7.2.2 locally-defined
    // scheme 例外）；http(s) 照常放行；显式 `data:` scheme-source 仍匹配 data: URL。
    let csp = ContentSecurityPolicy::parse("script-src 'nonce-nonce' *; connect-src 'self';");
    assert!(csp.is_resource_allowed("script", "https://wpt.test/support/x.js", None));
    assert!(!csp.is_resource_allowed("script", "data:application/javascript,", None));
    assert!(!csp.is_resource_allowed("script", "blob:https://wpt.test/uuid", None));
    assert!(!csp.is_resource_allowed("script", "filesystem:https://wpt.test/f.js", None));
    assert!(!csp.is_resource_allowed("script", "BLOB:https://wpt.test/uuid", None));
    let csp_explicit = ContentSecurityPolicy::parse("script-src * data:");
    assert!(csp_explicit.is_resource_allowed("script", "data:application/javascript,", None));
    // 'self' 与 `*` 并存：local scheme 仍拦（wildcard 不放行，'self' 亦不匹配）。
    let csp_mixed = ContentSecurityPolicy::parse("script-src 'self' *");
    assert!(!csp_mixed.is_resource_allowed("script", "data:application/javascript,", None));
}

#[test]
fn test_hash_source_normalized_match_cspwild() {
    // §6.6.2.6 hash 归一：base64url 字符折回 base64、ASCII casefold、尾 '=' 忽略。
    let std_hash = "l0Wxf12cHMZT6UQ2zsQ7AcFSb6Y198d37Ki8zWITecM=";
    let csp = ContentSecurityPolicy::parse(&format!("script-src 'self' 'sha256-{std_hash}'"));
    // 入参 base64url 形（'-'/'_'）与去 padding 形均须匹配标准 base64 源。
    let b64url_form = "l0Wxf12cHMZT6UQ2zsQ7AcFSb6Y198d37Ki8zWITecM";
    assert!(csp.is_inline_script_allowed(None, Some(b64url_form)));
    assert!(csp.is_inline_script_allowed(None, Some(std_hash)));
    // 政策源侧 base64url／大小写变形同样匹配标准入参。
    let csp_policy_b64url =
        ContentSecurityPolicy::parse("script-src 'sha256-l0Wxf12cHMZT6UQ2zsQ7AcFSb6Y198d37Ki8zWITecM'");
    assert!(csp_policy_b64url.is_inline_script_allowed(None, Some(std_hash)));
    let csp_policy_upper =
        ContentSecurityPolicy::parse("script-src 'SHA256-L0WXF12CHMZT6UQ2ZSQ7ACFSB6Y198D37KI8ZWITECM='");
    assert!(csp_policy_upper.is_inline_script_allowed(None, Some(std_hash)));
    // 不匹配 hash 仍拦（归一不改判异能力）。
    assert!(!csp.is_inline_script_allowed(None, Some("AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=")));
}

#[test]
fn test_unsafe_inline_suppressed_by_nonce_or_hash_cspwild() {
    // §6.6.2.7：nonce/hash 源在场时 'unsafe-inline' 被忽略；`*` 不是 inline 通道。
    let csp_both = ContentSecurityPolicy::parse(
        "script-src 'self' 'unsafe-inline' 'nonce-noncynonce' 'nonce-noncy+/nonce=' 'unsafe-inline'",
    );
    assert!(csp_both.is_inline_script_allowed(Some("noncynonce"), None));
    assert!(!csp_both.is_inline_script_allowed(None, None));
    assert!(!csp_both.is_script_attr_allowed(None, Some("anything")));
    // hash 在场同样抑 'unsafe-inline'。
    let std_hash = "l0Wxf12cHMZT6UQ2zsQ7AcFSb6Y198d37Ki8zWITecM=";
    let csp_hash = ContentSecurityPolicy::parse(&format!("script-src 'unsafe-inline' 'sha256-{std_hash}'"));
    assert!(csp_hash.is_inline_script_allowed(None, Some(std_hash)));
    assert!(!csp_hash.is_inline_script_allowed(None, None));
    // 纯 'unsafe-inline'（无 nonce/hash）保持放行；`*` 不放 inline 与 attr。
    assert!(ContentSecurityPolicy::parse("script-src 'unsafe-inline'").is_inline_script_allowed(None, None));
    let csp_star = ContentSecurityPolicy::parse("script-src *;");
    assert!(!csp_star.is_inline_script_allowed(None, None));
    assert!(!csp_star.is_script_attr_allowed(None, Some("does-not-matter")));
    // style 面维持旧形（本刀不触——语料无 style ignore-unsafeinline 驱动页）。
    // FIXME(compat): style-src 面 nonce 抑 'unsafe-inline' 随语料补齐再收。
    let csp_style = ContentSecurityPolicy::parse("style-src 'unsafe-inline' 'nonce-x'");
    assert!(csp_style.is_inline_style_allowed(None, None));
}

#[test]
fn test_inline_hash_multi_algorithm_cspwild() {
    // 刀cspwild-hashalg：静态内联 hash 候选按三算法族并立（CSP3
    // §source-list-hash-matching；scripthash-case-insensitive 政策 sha256/sha384/
    // sha512 各源对应不同 script——单 sha256 候选使 sha384/sha512 放行面恒失配）。
    let body = "\n        alert_assert('PASS (2/6)');\n\n    ";
    let h256 = style_hash_base64("sha256", body);
    let h384 = style_hash_base64("sha384", body);
    let h512 = style_hash_base64("sha512", body);
    // 各算法源均放行对应算法候选（大小写混合前缀同归一）。
    for (prefix, digest) in [
        ("SHA256", h256.as_str()),
        ("shA384", h384.as_str()),
        ("Sha512", h512.as_str()),
    ] {
        let csp = ContentSecurityPolicy::parse(&format!("script-src 'self' '{prefix}-{digest}' 'nonce-x'"));
        assert!(
            csp.is_inline_script_allowed_hashes(None, &[h256.as_str(), h384.as_str(), h512.as_str()]),
            "{prefix} source must admit matching digest"
        );
    }
    // 候选含政策 hash 即放行（其余候选异值不参与判异）。
    let csp_mixed = ContentSecurityPolicy::parse(&format!("script-src 'self' 'sha384-{h384}'"));
    assert!(csp_mixed.is_inline_script_allowed_hashes(None, &[&h256, &h384, &h512]));
    // 三候选均不匹配仍拦。
    let csp_other =
        ContentSecurityPolicy::parse("script-src 'self' 'sha256-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA='");
    assert!(!csp_other.is_inline_script_allowed_hashes(None, &[&h256, &h384, &h512]));
    // 政策无 nonce 源时元素 nonce 不放行（nonce 仅匹配政策内 'nonce-...' 源）。
    assert!(!csp_other.is_inline_script_allowed_hashes(Some("x"), &[]));
    // check_script_hashes（context 层）多候选并集 + 异值仍拦。
    let mut ctx = crate::context::SecurityContext::new();
    ctx.set_document_csp(&[format!("script-src 'sha384-{h384}'")]);
    assert!(
        ctx.check_script_hashes(None, &[&h256, &h384, &h512], None, true, false)
            .is_none()
    );
    assert!(
        ctx.check_script_hashes(None, &[&h256, &h512], None, true, false)
            .is_some()
    );
    // strict-dynamic 政策分支候选任一命中放行。
    let mut ctx_sd = crate::context::SecurityContext::new();
    ctx_sd.set_document_csp(&[format!("script-src 'strict-dynamic' 'sha384-{h384}'")]);
    assert!(ctx_sd.check_script_hashes(None, &[&h384], None, true, false).is_none());
    assert!(ctx_sd.check_script_hashes(None, &[&h256], None, true, false).is_some());
}

// ==== 刀wildpath（2026-12-23）：pathed host-source 语义三钉面 ====
// 语料判据页：source-list-wildcard-host-and-port.https.sub.html（`*:*` 带
// path 政策三源允许臂）、generic-0_10_1（缺省 port-part 隐式缺省端口）、
// generic-0_2_3/0_8（无 scheme host-source 带 path 解析）。
// https://www.w3.org/TR/CSP3/#grammardef-host-source
// https://www.w3.org/TR/CSP3/#match-host-part
// https://www.w3.org/TR/CSP3/#match-request-to-source-list

#[test]
fn test_wildcard_host_and_port_pathed_cspwildpath() {
    // `*:*/path`（无 scheme host-source 带 path）host-part 裸 `*` 通配任意
    // host、port-part `*` 通配任意端口，path-part 照常约束（此前 parse 对
    // 无 scheme 带路径形整串相等回退 + host 精确相等恒假＝允许臂整簇假拦）。
    let csp = ContentSecurityPolicy::parse("connect-src *:*/content-security-policy/support/resource.py");
    assert!(csp.is_resource_allowed(
        "connect",
        "https://wpt.test:8444/content-security-policy/support/resource.py?same-origin",
        None
    ));
    assert!(csp.is_resource_allowed(
        "connect",
        "https://wpt.test:8443/content-security-policy/support/resource.py?other-port",
        None
    ));
    assert!(csp.is_resource_allowed(
        "connect",
        "https://alt.wpt.test:8444/content-security-policy/support/resource.py?other-host",
        None
    ));
    // path 不符仍拦。
    assert!(!csp.is_resource_allowed("connect", "https://wpt.test:8443/common/blank.html", None));
}

#[test]
fn test_implicit_default_port_only_cspwildpath() {
    // 缺省 port-part＝隐式 scheme 缺省端口：host-only 源只匹配 :80/:443 形
    // URL，显式非缺省端口仍拦。
    let csp = ContentSecurityPolicy::parse("script-src 'self' www.wpt.test");
    assert!(csp.is_resource_allowed("script", "http://www.wpt.test/x.js", None));
    assert!(!csp.is_resource_allowed("script", "http://www.wpt.test:8081/x.js", None));
    let csp_https = ContentSecurityPolicy::parse("script-src www.wpt.test");
    assert!(csp_https.is_resource_allowed("script", "https://www.wpt.test/x.js", None));
    assert!(!csp_https.is_resource_allowed("script", "https://www.wpt.test:8444/x.js", None));
}

#[test]
fn test_schemeless_pathed_host_source_cspwildpath() {
    // 无 scheme host-source 带 path：`example.com/path` 按 host+port+path
    // 解析（host 精确、缺省端口、path 前缀边界）；'/' 起头纯 path 源维持
    // 整串相等回退。
    let csp = ContentSecurityPolicy::parse("img-src example.com/images/");
    assert!(csp.is_resource_allowed("img", "http://example.com/images/a.png", None));
    // 缺省 scheme-part＝http/https 双匹配（CSP3 §6.7.2.4）。
    // https://www.w3.org/TR/CSP3/#match-scheme
    assert!(csp.is_resource_allowed("img", "https://example.com/images/a.png", None));
    assert!(csp.is_resource_allowed("img", "http://example.com/images/sub/b.png", None));
    assert!(!csp.is_resource_allowed("img", "http://example.com:8080/images/a.png", None));
    assert!(!csp.is_resource_allowed("img", "http://evil.com/images/a.png", None));
    assert!(!csp.is_resource_allowed("img", "http://example.com/other/a.png", None));
}
