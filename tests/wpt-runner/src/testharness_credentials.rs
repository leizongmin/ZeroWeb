//! W3C 身份凭证家族上游 testharness 通道（`webauthn/`、`credential-management/`、
//! `digital-credentials/`、`fedcm/`）。
//!
//! 覆盖 WebAuthn PublicKeyCredential/CredentialsContainer、Credential Management、
//! Digital Credentials 与 FedCM IdentityCredential 接口与测试。

use crate::testharness::{CorpusRunOptions, HarnessSubtestResult, run_any_js_corpus_subdirs_with_helpers_variants};
use std::path::Path;

const CREDENTIALS_SUBDIRS: &[&str] = &["webauthn", "credential-management", "digital-credentials", "fedcm"];

fn credentials_case_skipped(relative: &str, source: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    if relative.contains("/resources/")
        || relative.contains("/support/")
        || name.contains("-manual.")
        || name.ends_with("-ref.html")
        || name.ends_with(".worker.js")
        || name.ends_with(".headers")
        || name.ends_with(".ts")
    {
        return true;
    }
    if relative.ends_with(".html") && !source.contains("testharness") {
        return true;
    }
    false
}

/// Run imported identity credentials testharness corpus (`testharness-credentials`).
pub fn run_credentials_cases(wpt_root: &Path, filter: Option<&str>) -> Vec<(String, Vec<HarnessSubtestResult>)> {
    let mut cases = run_any_js_corpus_subdirs_with_helpers_variants(
        wpt_root,
        CREDENTIALS_SUBDIRS,
        filter,
        credentials_case_skipped,
        &[],
        CorpusRunOptions {
            extra_forms: true,
            worker_variants: true,
            window_lane_by_meta: true,
            inject_sidecar: Some(crate::testharness::inject_credentials_sidecar_meta),
            ..CorpusRunOptions::default()
        },
    );
    cases.sort_by(|a, b| a.0.cmp(&b.0));
    cases
}
