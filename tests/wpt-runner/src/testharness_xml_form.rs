//! XML 文档形态 testharness 页的装载前处理（过渡实现）。
//!
//! 背景：runner 测试文档装载只有 HTML 解析器（`RenderPipeline` 两处
//! `parse_html_query_view`），reftest 的 `xml_form`（刀k448）只分流 `xml:lang`
//! 不切解析器。XHTML testharness 页的 `<script><![CDATA[ … ]]></script>` 在 HTML
//! 解析下 CDATA 定界符成为脚本文本 → SyntaxError → 整页零注册。首例
//! `dom/nodes/ParentNode-querySelector-All-xht.xht`（1,975 子测，HTML 孪生
//! 1975/1975 全过）。
//!
//! 本模块按 XML 规范对 CDATA 节的定义只剥离 `<script>` 元素内的 `<![CDATA[` /
//! `]]>` 定界符，内容原样保留——等价于 XML 解析器对 script 元素文本的处理
//! （[XML 1.0 §2.7 CDATA Sections](https://www.w3.org/TR/xml/#sec-cdata-sectors)；
//! [HTML §4.12.1 The script element](https://html.spec.whatwg.org/multipage/scripting.html#the-script-element)
//! XHTML 下 script 内容即文本节点）。
//!
//! FIXME(xml-parser): 这是引擎 XML 解析路径落地前的过渡面——仅覆盖「HTML 解析
//! 与 XML 解析同 DOM」的页（无自闭合非空元素、无大小写敏感标签）。引擎 XML
//! 解析器接入 `RenderPipeline` 后应替换为真实形态分流并删除本模块。

/// `case_path` 为 `.xht`/`.xhtml`（[`crate::wpt_file_loader::is_xml_form_path`]）时
/// 剥离 `<script>…</script>` 内的 CDATA 定界符，否则原样返回。
pub(crate) fn xml_form_testharness_source(case_path: &str, source: &str) -> String {
    if !crate::wpt_file_loader::is_xml_form_path(&std::path::PathBuf::from(case_path)) {
        return source.to_string();
    }
    if !source.contains("<![CDATA[") {
        return source.to_string();
    }
    let lower = source.to_ascii_lowercase();
    let mut out = String::with_capacity(source.len());
    let mut cursor = 0usize;
    while let Some(open_rel) = lower[cursor..].find("<script") {
        let open = cursor + open_rel;
        // 定位开标签结束 `>`；无则非规范形态，原样保留余量。
        let Some(tag_end_rel) = lower[open..].find('>') else {
            break;
        };
        let tag_end = open + tag_end_rel + 1;
        let Some(close_rel) = lower[tag_end..].find("</script") else {
            break;
        };
        let close = tag_end + close_rel;
        out.push_str(&source[cursor..tag_end]);
        out.push_str(&strip_cdata_delims(&source[tag_end..close]));
        cursor = close;
    }
    out.push_str(&source[cursor..]);
    out
}

/// 只删 CDATA 定界符，内容不动（含内部的 `<`/`>`/`&`，XML 解析器同样不转义）。
fn strip_cdata_delims(script_body: &str) -> String {
    script_body.replace("<![CDATA[", "").replace("]]>", "")
}

#[cfg(test)]
mod tests {
    use super::{strip_cdata_delims, xml_form_testharness_source};

    const XHT: &str = "dom/nodes/ParentNode-querySelector-All-xht.xht";
    const XHTML: &str = "html/webappapis/document.write-01.xhtml";

    #[test]
    fn html_case_is_returned_untouched() {
        let src = "<script><![CDATA[ var x = 1 < 2; ]]></script>";
        assert_eq!(xml_form_testharness_source("dom/nodes/a.html", src), src);
    }

    #[test]
    fn xht_strips_cdata_delims_only_inside_script() {
        let src = "<body><![CDATA[ keep ]]><script type=\"text/javascript\"><![CDATA[\n\
                   async_test(function() { assert_true(1 < 2); });\n\
                   ]]></script><p><![CDATA[ also keep ]]></p>";
        let out = xml_form_testharness_source(XHT, src);
        assert!(out.starts_with("<body><![CDATA[ keep ]]>"), "script 外不动: {out}");
        assert!(
            out.contains(
                "<script type=\"text/javascript\">\nasync_test(function() { assert_true(1 < 2); });\n</script>"
            )
        );
        assert!(out.ends_with("<p><![CDATA[ also keep ]]></p>"));
        // 定界符删除后字节长度精确减少两处定界符长度。
        assert_eq!(src.len() - out.len(), "<![CDATA[".len() + "]]>".len());
    }

    #[test]
    fn xhtml_extension_is_also_xml_form() {
        let src = "<script><![CDATA[x]]></script>";
        assert_eq!(xml_form_testharness_source(XHTML, src), "<script>x</script>");
    }

    #[test]
    fn unclosed_script_keeps_remainder_verbatim() {
        let src = "<script><![CDATA[ x";
        assert_eq!(xml_form_testharness_source(XHT, src), src);
    }

    #[test]
    fn multiple_scripts_each_handled() {
        let src = "<script><![CDATA[a]]></script><div></div><SCRIPT><![CDATA[b]]></SCRIPT>";
        assert_eq!(
            xml_form_testharness_source(XHT, src),
            "<script>a</script><div></div><SCRIPT>b</SCRIPT>"
        );
    }

    #[test]
    fn strip_helper_is_literal() {
        assert_eq!(strip_cdata_delims("<![CDATA[1 < 2 && 3 > 2]]>"), "1 < 2 && 3 > 2");
    }
}
