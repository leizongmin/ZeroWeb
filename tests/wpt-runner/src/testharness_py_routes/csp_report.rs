//! CSP 违规 report 端点族（刀cspreport，wptfyi-network 2026-12-25）——
//! `/reporting/resources/report.py`（上游 wptserve 端点 1:1 消费语义，语料
//! content-security-policy/inheritance 与 object-src 簇 `.sub.headers` 的
//! `report-uri` 全指向此路径；checkReport.sub.js `op=retrieve_report` XHR 断言
//! report 到达）。上游参考：
//! https://github.com/web-platform-tests/wpt/blob/315976933870/reporting/resources/report.py
//!
//! 案级语义（`report_stash`，`(reportID uuid)` 键 → report JSON 体列表）：
//! - `op=put`：report-uri 投递臂（shim SPV 派发点 POST csp-report JSON 体）——
//!   体原样 append（同一 reportID 多违规保序；`report_count` 断言面依赖多目）。
//!   上游 `stash.put()` 覆写语义对本刀消费面（单 report 页）不可观察，append
//!   面向多违规页保序更贴浏览器行为（CSP3 §report-violation 每违规独立上报）。
//! - `op=retrieve_report`：checkReport retrieve 臂——有 report 回
//!   `[{"csp-report": <体>}, ...]` JSON 数组并取走清空（上游 retrieve-and-clear
//!   语义）；无 report 回 `{"error": "..."}`（checkReport `data.error` truthy
//!   分支——`reportExists=false` 页走 `assert_equals("false","false")` 绿、期望
//!   report 页恒败）。无长轮询（runner 同步 fetch 契约不可 sleep 等待——时序由
//!   shim 侧投递先于 retrieve 的 task 序保证：blob 帧同步 finish 链内 SPV 同步
//!   派发，checkReport 走 async/defer 外链脚本加载宏任务，恒晚于帧内投递）。
//! - `op=retrieve_cookies` / `op=retrieve_count`：checkReport `noCookies`/
//!   `reportCount` 参数页的第二/第三 XHR 兜底——本刀翻绿面（inheritance 4 页、
//!   object-src allowed 族、blob-url-in-main-window）不带这些参数，回 error
//!   JSON 使该分支退 data.error 臂（与缺端点时 404 空体 JSON.parse 异常形
//!   相比，async_test 可达收卷不挂）。
//!
//! 响应带 `Access-Control-Allow-Origin: *`：retrieve XHR 与投递臂来自
//! `http://wpt.test:8000` 模板 URL（{{ports[http][0]}} 替换值），页锚 origin
//! `https://wpt.test`（runner 默认锚恒 http :8000、页 https——跨源面），响应无
//! ACAO 则 shim 跨源读面拒（fetch 漏斗 CORS 门）。投递臂走 shim `__zw_fetch`
//! 同步桥（host 直通，不经页面 fetch() CORS 漏斗），ACAO 仅为 retrieve 通道。
//! per-case 构建、案内键自清、跨案零泄漏（metadata_net 先例同款）。

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// report stash——reportID uuid 键 → csp-report JSON 体列表（put append /
/// retrieve take）。HashMap 语义足够（uuid 键），BTreeMap 与 case jar 同款
/// 确定性排序防跨平台遍历差（无遍历消费面，纯键查）。
pub(crate) type CspReportStash = Arc<Mutex<BTreeMap<String, Vec<String>>>>;

/// `/reporting/resources/report.py` 臂——query `op` 三分：put（投递）/retrieve
/// （retrieve_report 取走）/其余（retrieve_cookies / retrieve_count 兜底）。
pub(crate) fn route_csp_report_py(
    ctx: &super::PyEndpointCtx,
    _clean: &str,
    path_part: &str,
    req: &zero_engine::fetch_bridge::FetchRequest,
) -> Option<Result<zero_engine::fetch_bridge::FetchResponse, String>> {
    let query = path_part.split_once('?').map(|(_, q)| q).unwrap_or("");
    let op = super::wpt_query_value(query, "op").unwrap_or_default();
    let report_id = super::wpt_query_value(query, "reportID").unwrap_or_default();
    if report_id.is_empty() {
        // 上游 stash 键缺失即 "report not found" error 形（checkReport data.error
        // 分支同消费）。
        return Some(Ok(csp_report_json_response(req, "{\"error\": \"report not found\"}")));
    }
    let mut stash = match ctx.report_stash.lock() {
        Ok(s) => s,
        Err(_) => {
            return Some(Ok(csp_report_json_response(
                req,
                "{\"error\": \"stash lock poisoned\"}",
            )));
        }
    };
    match op.as_str() {
        "put" => {
            // report-uri 投递臂——体 = csp-report JSON（shim SPV 派发点构造）。
            // 恒 append；响应体空（上游 write_status(200) 形）。体取文本槽、
            // 字节槽兜底（shim __zw_fetch 文本 POST 面）。
            let report_body = req
                .body
                .clone()
                .or_else(|| {
                    req.body_bytes
                        .as_deref()
                        .map(|b| String::from_utf8_lossy(b).into_owned())
                })
                .unwrap_or_default();
            stash.entry(report_id).or_default().push(report_body);
            Some(Ok(zero_engine::fetch_bridge::FetchResponse {
                status: 200,
                status_text: super::wpt_status_text(200).to_string(),
                headers: vec![("Access-Control-Allow-Origin".into(), "*".into())],
                body: String::new(),
                body_bytes: Some(Vec::new()),
            }))
        }
        "retrieve_report" => {
            let body = match stash.remove(&report_id) {
                Some(reports) if !reports.is_empty() => {
                    // checkReport 消费形：`data[0]["csp-report"]`（report-uri 通道
                    // 体形；report-to 通道体形 `data[0]["body"]` 不在本端点）。
                    // 投递体本身即 `{"csp-report": {...}}` 完整对象（上游浏览器
                    // POST 体形 1:1），直接作数组元素返回（此前二次包裹致
                    // reportBody 变 JSON 串、violated-directive 字段查不到——
                    // solo1 判例）。
                    format!("[{}]", reports.join(","))
                }
                _ => "{\"error\": \"No report data found\"}".to_string(),
            };
            Some(Ok(csp_report_json_response(req, &body)))
        }
        _ => {
            // retrieve_cookies / retrieve_count / 未知 op 兜底——error JSON。
            Some(Ok(csp_report_json_response(req, "{\"error\": \"report not found\"}")))
        }
    }
}

/// JSON 响应壳（CT application/json + ACAO `*`——retrieve 跨源读面；无
/// fetch-metadata 头需求：checkReport 只断言体 JSON）。
fn csp_report_json_response(
    req: &zero_engine::fetch_bridge::FetchRequest,
    body: &str,
) -> zero_engine::fetch_bridge::FetchResponse {
    let mut headers: Vec<(String, String)> = Vec::new();
    headers.push(("Content-Type".into(), "application/json".into()));
    headers.push(("Access-Control-Allow-Origin".into(), "*".into()));
    super::wpt_add_fetch_metadata(&mut headers, req, 200);
    zero_engine::fetch_bridge::FetchResponse {
        status: 200,
        status_text: super::wpt_status_text(200).to_string(),
        headers,
        body: body.to_string(),
        body_bytes: None,
    }
}
