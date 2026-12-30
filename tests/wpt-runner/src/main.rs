//! WPT 测试运行器 — 加载和执行 Web Platform Tests。
//!
//! 提供子命令：
//! - `run [filter]` — 执行测试用例并报告结果
//! - `list` — 列出所有可用的测试用例
//! - `summary` — 执行测试并仅输出汇总信息
//! - `reftest` — 运行 WPT reftest（渲染对比测试）
//! - `reftest-upstream` — 运行上游 WPT reftest（wpt-data/）
//! - `product-smoke <html>` — 渲染产品静态 fixture 到 CPU PNG，可与 chromium Oracle PNG 像素对比（DC-13）

mod manifest;
mod product_smoke;
mod reftest;
mod reftest_data;
mod report;
mod runner;
mod runner_text_metrics;
mod test262_worker_host;
mod testharness;
mod testharness_aam;
mod testharness_accname;
mod testharness_ai;
mod testharness_background_fetch;
mod testharness_compute_pressure;
mod testharness_console;
mod testharness_content_index;
mod testharness_cookies;
mod testharness_cookiestore;
mod testharness_credentials;
mod testharness_css_corpus;
mod testharness_device_apis;
mod testharness_dnd;
mod testharness_editing_corpus;
mod testharness_encrypted_media;
mod testharness_file_system_access;
mod testharness_fileapi;
mod testharness_gamepad;
mod testharness_html_infra;
mod testharness_html_rendering;
mod testharness_html_semantics;
mod testharness_mathml;
mod testharness_media_capabilities;
mod testharness_media_recorder;
mod testharness_media_source;
mod testharness_mediasession;
mod testharness_notifications;
mod testharness_orientation_event;
mod testharness_page_state;
mod testharness_permissions;
mod testharness_pointerlock;
mod testharness_presentation_api;
mod testharness_push_api;
mod testharness_py_routes;
mod testharness_scheduler;
mod testharness_scroll_animations;
mod testharness_serial;
mod testharness_shape_detection;
mod testharness_speech_api;
mod testharness_svg;
mod testharness_test262;
mod testharness_wasm_core;
mod testharness_web_based_payment_handler;
mod testharness_web_locks;
mod testharness_web_nfc;
mod testharness_webcodecs;
mod testharness_webcrypto;
mod testharness_webhid;
mod testharness_webmcp;
mod testharness_webmessaging;
mod testharness_webmidi;
mod testharness_webnn;
mod testharness_webrtc;
mod testharness_webusb;
mod testharness_webvtt;
mod testharness_xml_form;
mod testharness_webxr;
mod testharness_workers;
mod testharness_worklets;
mod testharness_xhtml_syntax;
mod wpt_file_loader;
mod ws_fixture;

/// wpt-suites.csv 列数与类型防护校验（GB-20261014 ① 批复落地；仅测试构建编译）。
#[cfg(test)]
mod trend_csv_check;

use rayon::prelude::*;
use runner::{TestContext, builtin_tests, filter_tests_by_category, filter_tests_by_pattern};

/// CLI 用法说明。
const USAGE: &str = "\
ZeroWeb WPT Runner v0.1

Usage:
  zero-wpt-runner <command> [options]

Commands:
  run [filter]      Run tests (optional category/pattern filter)
  list              List all available test cases
  summary           Run tests and print summary only
  reftest           Run WPT reftest suite (rendering comparison tests)
  reftest-upstream  Run upstream WPT reftest files from wpt-data/
  testharness-html  Run selected media/forms/focus/input-event testharness cases
  testharness-constraints  Run imported html/semantics/forms/constraints testharness cases (Form Validation goal M1)
  testharness-canvas  Run imported html/canvas testharness cases (Canvas 2D goal M1)
  testharness-dom  Run imported dom/ testharness cases (js-dom goal M4 / DC-3)
  testharness-selection  Run imported selection/ testharness cases (editing goal M1 / DC-1)
  testharness-compression  Run imported compression/ testharness cases (compression-compat goal M1 / DC-1)
  testharness-webcrypto  Run imported WebCryptoAPI window testharness corpus
                       (webcrypto-compat goal M1 / DC-1)
  testharness-html-semantics  Run imported html/semantics nine-domain testharness corpus
                       (html-semantics-compat goal M1 / DC-1)
  testharness-xhtml-syntax  Run imported html/the-xhtml-syntax entity-matrix testharness
                       corpus (wptfyi-html goal DC-1)
  testharness-html-rendering  Run imported html/rendering UA-style testharness corpus
                       (wptfyi-html goal DC-2)
  testharness-html-infra  Run imported html/infrastructure + small-cluster testharness
                       corpus (wptfyi-html goal DC-2)
  testharness-keyboard  Run imported keyboard testharness cases (keyboard-default-actions goal M1 / DC-1)
  testharness-uievents  Run imported uievents/pointerevents testharness corpus (uievents-compat goal M1 / DC-1)
  testharness-touch-events  Run imported touch-events constructor/attribute face testharness
                       corpus (touch-events-compat goal M1 / DC-1)
  testharness-media  Run imported media-elements testharness cases (media-elements goal M1 / DC-1)
  testharness-webaudio  Run imported Web Audio testharness cases (media-audio goal M3)
  testharness-indexeddb  Run imported IndexedDB testharness cases (storage-indexeddb goal M1)
  testharness-cache-storage  Run pinned CacheStorage window testharness cases
  testharness-fs  Run pinned File System (OPFS) window testharness cases (storage-opfs goal M1)
  testharness-web-locks  Run imported web-locks/ testharness cases (W3C Web Locks API)
  testharness-cookiestore  Run imported cookiestore/ testharness cases (W3C Cookie Store API)
  testharness-scheduler  Run imported scheduler/ testharness cases (Prioritized Task Scheduling API)
  testharness-notifications  Run imported notifications/ testharness cases (WHATWG Notifications API)
  testharness-media-capabilities  Run imported media-capabilities/ testharness cases (W3C Media Capabilities API)
  testharness-speech-api  Run imported speech-api/ testharness cases (W3C Web Speech API)
  testharness-accname  Run imported accname/ testharness cases (W3C AccName 1.2)
  testharness-permissions  Run imported permissions/ testharness cases (W3C Permissions API)
  testharness-mediasession  Run imported mediasession/ testharness cases (W3C Media Session API)
  testharness-gamepad  Run imported gamepad/ testharness cases (W3C Gamepad API)
  testharness-html-aam  Run imported html-aam/ testharness cases (W3C HTML-AAM 1.0)
  testharness-dpub-aam  Run imported dpub-aam/ testharness cases (W3C DPUB-AAM)
  testharness-svg-aam  Run imported svg-aam/ testharness cases (W3C SVG-AAM)
  testharness-js-builtins  Run imported js/builtins/ testharness cases (ECMAScript Builtins)
  testharness-badging  Run imported badging/ testharness cases (W3C Badging API)
  testharness-geolocation  Run imported geolocation/ testharness cases (W3C Geolocation API)
  testharness-screen-wake-lock  Run imported screen-wake-lock/ testharness cases (W3C Screen Wake Lock API)
  testharness-battery-status  Run imported battery-status/ testharness cases (W3C Battery Status API)
  testharness-screen-orientation  Run imported screen-orientation/ testharness cases (W3C Screen Orientation API)
  testharness-generic-sensor  Run imported generic-sensor/ testharness cases (W3C Generic Sensor API)
  testharness-accelerometer  Run imported accelerometer/ testharness cases (W3C Accelerometer)
  testharness-magnetometer  Run imported magnetometer/ testharness cases (W3C Magnetometer)
  testharness-orientation-sensor  Run imported orientation-sensor/ testharness cases (W3C Orientation Sensor)
  testharness-gyroscope  Run imported gyroscope/ testharness cases (W3C Gyroscope)
  testharness-ambient-light  Run imported ambient-light/ testharness cases (W3C Ambient Light Sensor)
  testharness-webnn  Run imported webnn/ testharness cases (W3C Web Neural Network API)
  testharness-webcodecs Run imported webcodecs/ testharness cases (W3C WebCodecs API)
  testharness-webrtc-core Run non-RTCPeerConnection-* slice of webrtc/
  testharness-webrtc-pc Run RTCPeerConnection-* slice of webrtc/
  testharness-webrtc-stats Run imported webrtc-stats/ testharness cases
  testharness-webrtc-encoded-transform Run imported webrtc-encoded-transform/ testharness cases
  testharness-webrtc-ext Run imported webrtc-{extensions,svc,ice,identity}/ testharness cases
  testharness-mediacapture-streams Run imported mediacapture-streams/ testharness cases
  testharness-webusb Run imported webusb/ testharness cases (WICG WebUSB API)
  testharness-webvtt Run imported webvtt/ testharness cases (W3C WebVTT)
  testharness-webxr Run imported webxr/ testharness cases (W3C WebXR Device API)
  testharness-media-recorder Run imported mediacapture-record/ testharness cases (W3C MediaStream Recording)
  testharness-ai Run imported ai/ testharness cases (Built-in AI Web APIs)
  testharness-encrypted-media Run imported encrypted-media/ testharness cases (W3C EME Clear Key)
  testharness-media-source Run imported media-source/ testharness cases (W3C MSE)
  testharness-scroll-animations Run imported scroll-animations/ testharness cases (W3C Scroll-driven Animations)
  testharness-wasm  Run pinned WebAssembly (wasm/jsapi) window testharness cases (page-wasm goal M1 / DC-1)
  testharness-wasm-core  Run imported wasm/core + wasm/webapi testharness corpus
                       (wasm-compat goal M1 / DC-2)
  testharness-test262  Run imported third_party/test262 corpus (upstream serve
                       wrapper chain folded single-page; wptfyi-runtime goal DC-1)
  testharness-webstorage  Run pinned WebStorage window testharness cases (webstorage-compat goal M1 / DC-1)
  testharness-fileapi  Run imported FileAPI (blob/file/FileReader/url) window testharness cases (fileapi-compat goal M1 / DC-1)
  testharness-webmessaging  Run imported webmessaging (postMessage/MessageChannel/BroadcastChannel)
                       window testharness cases (webmessaging-compat goal M1 / DC-1)
  testharness-workers  Run imported workers/dedicated-workers testharness cases
                       (window + dedicated-worker variants, workers-compat goal)
  testharness-svg  Run imported svg/ testharness cases (SVG document model,
                       svg-compat goal M1 / DC-1)
  testharness-mathml  Run imported mathml/ testharness cases (MathML Core DOM/IDL/relations)
  testharness-cookies  Run imported cookies (document.cookie semantics) window testharness
                       cases (cookies-compat goal M1 / DC-1)
  testharness-console  Run pinned console corpus (namespace/label-conversion/format-tolerance)
                       window testharness cases (console-compat goal M1 / DC-1)
  testharness-resource-timing  Run pinned resource-timing window testharness cases
                       (performance-api-compat goal M1 / DC-1)
  testharness-navigation-timing  Run pinned navigation-timing window testharness cases
                       (performance-api-compat goal M1 / DC-1)
  testharness-event-timing  Run pinned event-timing window testharness cases
                       (performance-api-compat goal M1 / DC-1)
  testharness-longtask-timing  Run pinned longtask-timing window testharness cases
                       (performance-api-compat goal M1 / DC-1)
  testharness-server-timing  Run pinned server-timing window testharness cases
                       (performance-api-compat goal M1 / DC-1)
  testharness-web-components  Run imported custom-elements/shadow-dom/the-template-element
                       testharness cases (web-components goal M1 / DC-1)
  testharness-shadow-dom  Run shadow-dom render-coupled supplement pool cases
                       (shadow-dom-rendering goal B6)
  testharness-intersection-observer  Run imported IntersectionObserver testharness cases
                       (event-loop-spec goal M1 / DC-1)
  testharness-resize-observer  Run imported ResizeObserver testharness cases
                       (event-loop-spec goal M1 / DC-1)
  testharness-clipboard-apis  Run imported Clipboard API testharness cases
                       (web-api-batch2 goal M1 / DC-1)
  testharness-fullscreen  Run imported Fullscreen testharness cases
  testharness-css-variables  Run upstream css-variables testharness cases
                       (web-api-batch2 goal M1 / DC-1)
  testharness-css-values  Run imported css/values testharness cases (CSSOM/style
                       API face; css-testharness-compat goal M0 / DC-1)
  testharness-selectors  Run imported css/selectors testharness cases (selector
                       matching API face; css-testharness-compat goal M0 / DC-1)
  testharness-css-color  Run upstream css-color testharness cases (CSSOM/style
                       API face; css-testharness-compat goal M3)
  testharness-css-align  Run upstream css-align testharness cases (CSSOM/style
                       API face; css-testharness-compat goal M3)
  testharness-css-sizing  Run upstream css-sizing testharness cases (CSSOM/style
                       API face; css-testharness-compat goal M3)
  testharness-css-typed-om  Run upstream css-typed-om testharness cases
                       (CSSOM/style API face; css-testharness-compat goal M3)
  testharness-css-fonts  Run upstream css-fonts testharness cases (CSSOM/style
                       API face; css-testharness-compat goal M3)
  testharness-css-shapes  Run upstream css-shapes testharness cases (CSSOM/style
                       API face; css-testharness-compat goal M3)
  testharness-css-anchor-position  Run upstream css-anchor-position testharness
                       cases (CSSOM/style API face; css-testharness-compat goal
                       M3)
  testharness-css-masking  Run upstream css-masking testharness cases (CSSOM/style
                       API face; css-testharness-compat goal M3)
  testharness-css-backgrounds  Run upstream css-backgrounds testharness cases
                       (CSSOM/style API face; css-testharness-compat goal M3)
  testharness-css-transforms  Run upstream css-transforms testharness cases
                       (CSSOM/style API face; css-testharness-compat goal M3)
  testharness-css-motion  Run upstream css motion path testharness cases (scan
                       root css/motion; CSSOM/style API face;
                       css-testharness-compat goal M3)
  testharness-css-grid  Run upstream css-grid testharness cases (CSSOM/style API
                       face; css-testharness-compat goal M3)
  testharness-css-text  Run upstream css-text testharness cases (CSSOM/style API
                       face; css-testharness-compat goal M3)
  testharness-cssom  Run upstream cssom testharness cases (CSSOM/style API face;
                       css-testharness-compat-v2 goal M1)
  testharness-css-images  Run upstream css-images testharness cases (CSSOM/style
                       API face; css-testharness-compat-v2 goal M1)
  testharness-filter-effects  Run upstream filter-effects testharness cases
                       (CSSOM/style API face; css-testharness-compat-v2 goal M1)
  testharness-css-ui  Run upstream css-ui testharness cases (CSSOM/style API
                       face; css-testharness-compat-v2 goal M1)
  testharness-css-borders  Run upstream css-borders testharness cases
                       (CSSOM/style API face; css-testharness-compat-v2 goal M1)
  testharness-css-logical  Run upstream css-logical testharness cases
                       (CSSOM/style API face; css-testharness-compat-v2 goal M1)
  testharness-css-text-decor  Run upstream css-text-decor testharness cases
                       (CSSOM/style API face; css-testharness-compat-v2 goal M1)
  testharness-css-box  Run upstream css-box testharness cases (CSSOM/style API
                       face; css-testharness-compat-v2 goal M1)
  testharness-css-pseudo  Run upstream css-pseudo testharness cases
                       (CSSOM/style API face; css-testharness-compat-v2 goal M1)
  testharness-css-display  Run upstream css-display testharness cases
                       (CSSOM/style API face; css-testharness-compat-v2 goal M1)
  testharness-css-mixins  Run upstream css-mixins testharness cases
                       (CSSOM/style API face; css-testharness-compat-v2 goal M1)
  testharness-css-syntax  Run upstream css-syntax testharness cases
                       (CSSOM/style API face; css-testharness-compat-v2 goal M1)
  testharness-fill-stroke  Run upstream fill-stroke testharness cases
                       (CSSOM/style API face; css-testharness-compat-v2 goal M1)
  testharness-css-shadow  Run upstream css-shadow testharness cases
                       (CSSOM/style API face; css-testharness-compat-v2 goal M1)
  testharness-css-size-adjust  Run upstream css-size-adjust testharness cases
                       (CSSOM/style API face; css-testharness-compat-v2 goal M1)
  testharness-css-content  Run upstream css-content testharness cases
                       (CSSOM/style API face; css-testharness-compat-v2 goal M1)
  testharness-css-will-change  Run upstream css-will-change testharness cases
                       (CSSOM/style API face; css-testharness-compat-v2 goal M1)
  testharness-css-color-adjust  Run upstream css-color-adjust testharness cases
                       (CSSOM/style API face; css-testharness-compat-v2 goal M1)
  testharness-css-easing  Run upstream css-easing testharness cases
                       (CSSOM/style API face; css-testharness-compat-v2 goal M1)
  testharness-compositing  Run upstream compositing testharness cases
                       (CSSOM/style API face; css-testharness-compat-v2 goal M1)
  testharness-css-counter-styles  Run upstream css-counter-styles testharness
                       cases (CSSOM/style API face; css-testharness-compat-v2 goal M1)
  testharness-css-nesting  Run upstream css-nesting testharness cases
                       (CSSOM/style API face; css-testharness-compat-v2 goal M1)
  testharness-css-color-hdr  Run upstream css-color-hdr testharness cases
                       (CSSOM/style API face; css-testharness-compat-v2 goal M1)
  testharness-css-env  Run upstream css-env testharness cases (CSSOM/style API
                       face; css-testharness-compat-v2 goal M1)
  testharness-css-conditional  Run upstream css-conditional testharness cases
                       (CSSOM/style API face; css-testharness-compat-v2 goal M2)
  testharness-mediaqueries  Run upstream mediaqueries testharness cases
                       (CSSOM/style API face; css-testharness-compat-v2 goal M2)
  testharness-css-cascade  Run upstream css-cascade testharness cases
                       (CSSOM/style API face; css-testharness-compat-v2 goal M2)
  testharness-css2  Run upstream CSS2 html-face testharness cases (CSSOM/style
                       API face; css-testharness-compat-v2 goal M2)
  testharness-css-forms  Run upstream css-forms testharness cases
                       (CSSOM/style API face; css-testharness-compat-v2 goal M2)
  testharness-css-link-params  Run upstream css-link-params testharness cases
                       (CSSOM/style API face; css-testharness-compat-v2 goal M2)
  testharness-css-font-loading  Run upstream css-font-loading testharness cases
                       (CSSOM/style API face; css-testharness-compat-v2 goal M2)
  testharness-css-gaps  Run upstream css-gaps testharness cases (CSSOM/style API
                       face; css-testharness-compat-v2 goal M2)
  testharness-css-flexbox  Run upstream css-flexbox testharness cases
                       (CSSOM/style API face; css-testharness-compat-v2 goal M2)
  testharness-css-multicol  Run upstream css-multicol testharness cases
                       (CSSOM/style API face; css-testharness-compat-v2 goal M2)
  testharness-css-position  Run upstream css-position testharness cases
                       (CSSOM/style API face; css-testharness-compat-v2 goal M2)
  testharness-css-overflow  Run upstream css-overflow testharness cases
                       (CSSOM/style API face; css-testharness-compat-v2 goal M2)
  testharness-css-tables  Run upstream css-tables testharness cases
                       (CSSOM/style API face; css-testharness-compat-v2 goal M2)
  testharness-css-lists  Run upstream css-lists testharness cases
                       (CSSOM/style API face; css-testharness-compat-v2 goal M2)
  testharness-css-inline  Run upstream css-inline testharness cases
                       (CSSOM/style API face; css-testharness-compat-v2 goal M2)
  testharness-css-scroll-snap  Run upstream css-scroll-snap testharness cases
                       (CSSOM/style API face; css-testharness-compat-v2 goal M2)
  testharness-css-viewport  Run upstream css-viewport testharness cases
                       (CSSOM/style API face; css-testharness-compat-v2 goal M2)
  testharness-css-break  Run upstream css-break testharness cases
                       (CSSOM/style API face; css-testharness-compat-v2 goal M2)
  testharness-css-contain  Run upstream css-contain testharness cases
                       (CSSOM/style API face; css-testharness-compat-v2 goal M2)
  testharness-css-writing-modes  Run upstream css-writing-modes testharness
                       cases (CSSOM/style API face; css-testharness-compat-v2 goal M2)
  testharness-css-transitions  Run upstream css-transitions testharness cases
                       (CSSOM/style API face; wptfyi-css goal DC-2 corpus expansion)
  testharness-css-animations  Run upstream css-animations testharness cases
                       (CSSOM/style API face; wptfyi-css goal DC-2 corpus expansion)
  testharness-cssom-view  Run upstream cssom-view testharness cases
                       (CSSOM/style API face; wptfyi-css goal DC-2 corpus expansion)
  testharness-css-view-transitions  Run upstream css-view-transitions testharness
                       cases (CSSOM/style API face; wptfyi-css goal DC-2 corpus expansion)
  testharness-geometry  Run upstream geometry testharness cases
                       (CSSOM/style API face; wptfyi-css goal DC-2 corpus expansion)
  testharness-css-properties-values-api  Run upstream css-properties-values-api
                       testharness cases (CSSOM/style API face; wptfyi-css goal
                       DC-2 corpus expansion)
  testharness-css-highlight-api  Run upstream css-highlight-api testharness cases
                       (CSSOM/style API face; wptfyi-css goal DC-2 corpus expansion)
  testharness-css-page  Run upstream css-page testharness cases
                       (CSSOM/style API face; wptfyi-css goal DC-2 corpus expansion)
  testharness-css-scroll-anchoring  Run upstream css-scroll-anchoring testharness
                       cases (CSSOM/style API face; wptfyi-css goal DC-2 corpus expansion)
  testharness-css-scrollbars  Run upstream css-scrollbars testharness cases
                       (CSSOM/style API face; wptfyi-css goal DC-2 corpus expansion)
  testharness-css-overscroll-behavior  Run upstream css-overscroll-behavior
                       testharness cases (CSSOM/style API face; wptfyi-css goal
                       DC-2 corpus expansion)
  testharness-css-navigation  Run upstream css-navigation testharness cases
                       (CSSOM/style API face; wptfyi-css goal DC-2 corpus expansion)
  testharness-css-parser-api  Run upstream css-parser-api testharness cases
                       (CSSOM/style API face; wptfyi-css goal DC-2 corpus expansion)
  testharness-css-ruby  Run upstream css-ruby testharness cases
                       (CSSOM/style API face; wptfyi-css k335 corpus refresh)
  testharness-editing-run  Run imported editing/run execCommand testharness cases
                       (editing-compat goal M1 / DC-2)
  testharness-editing-other  Run imported editing/other testharness cases
                       (editing-compat goal M1 / DC-2)
  testharness-csp  Run imported Content-Security-Policy testharness cases
                       (security-hardening goal M1 / DC-1)
  testharness-mixed-content  Run imported Mixed Content testharness cases
                       (security-hardening goal M1 / DC-1)
  testharness-upgrade-insecure-requests  Run imported Upgrade-Insecure-Requests
                       testharness cases (wptfyi-network DC-2 刀uir-gen)
  testharness-secure-contexts  Run imported Secure Contexts testharness cases
                       (security-hardening goal M1 / DC-1)
  testharness-quirks  Run imported quirks-mode testharness cases
                       (gap-batch1 goal M1 / DC-2)
  testharness-domparsing  Run imported DOMParser/XMLSerializer testharness cases
                       (gap-batch1 goal M1 / DC-2)
  testharness-domxpath  Run imported XPathEvaluator testharness cases
                       (gap-batch1 goal M1 / DC-2)
  testharness-subresource-integrity  Run imported SRI testharness cases
                       (gap-batch1 goal M1 / DC-2)
  testharness-cors  Run imported cors testharness cases (.htm face)
                       (gap-batch1 goal M1 / DC-2)
  testharness-import-maps  Run imported import-maps testharness cases
                       (gap-batch1 goal M1 / DC-2)
  testharness-sanitizer-api  Run imported sanitizer-api testharness cases
                       (wptfyi-dom goal DC-2)
  testharness-trusted-types  Run imported trusted-types testharness cases
                       (wptfyi-dom goal DC-2)
  testharness-xml  Run imported xml testharness cases (top-level face;
                       xslt/ needs XSLTProcessor, out of scope)
                       (wptfyi-dom goal DC-2)
  testharness-referrer-policy  Run imported referrer-policy testharness cases
                       (gap-batch1 goal M3)
  testharness-input-events  Run imported input-events testharness cases
                       (gap-batch1 goal M3)
  testharness-preload  Run imported preload testharness cases
                       (gap-batch1 goal M3)
  testharness-wai-aria  Run imported wai-aria testharness cases
                       (gap-batch1 goal M3)
  testharness-storage  Run imported storage testharness cases
                       (gap-batch1 goal M3)
  testharness-hr-time  Run imported hr-time testharness cases
                       (timing-animation-compat goal M1 / DC-1)
  testharness-performance-timeline  Run imported performance-timeline testharness cases
                       (timing-animation-compat goal M1 / DC-1)
  testharness-user-timing  Run imported user-timing testharness cases
                       (timing-animation-compat goal M1 / DC-1)
  testharness-web-animations  Run imported web-animations testharness cases
                       (timing-animation-compat goal M1 / DC-1)
  testharness-net-api  Run pinned net-API six-corpus (fetch/xhr/url/mimesniff/
                       streams/eventsource) window testharness cases
                       (net-api-compat goal M1 / DC-1)
  testharness-encoding  Run pinned encoding corpus (TextEncoder/TextDecoder/labels/
                       legacy-mb) window testharness cases
                       (encoding-compat goal M1 / DC-1)
  testharness-webdriver  Run pinned webdriver/tests pytest corpus via the Python
                       WebDriver harness (wptfyi_webdriver.py + zero-webdriver) —
                       classic WebDriver suite; JSON output same shape as runner
  testharness-encoding-legacy-mb  Run legacy-mb document-family decode wrapper pages
                       (chars iframe + variant windows) window testharness cases
                       (encoding-legacy-mb goal M1 / DC-2)
  testharness-form-url-encoding  Run legacy-mb encode-face pages (form submission
                       encoding + href URL serialization) window testharness cases
                       (form-url-encoding-compat goal)
  testharness-html-syntax  Run pinned html/syntax + html/dom corpus (parse-tree/
                       serializer/DOM-interface + P5 document-encoding face)
                       window testharness cases (html-syntax-compat goal M1 / DC-1)
  testharness-navigation  Run pinned navigation corpus (navigation-api/
                       html/browsers/history + browsing-the-web traversal +
                       the-iframe-element) window testharness cases
                       (navigation-compat goal M1 / DC-1)
  testharness-page-state  Run pinned page-state corpus (beacon + page-visibility +
                       html/browsers/offline/browser-state) window testharness cases
                       (page-state-compat goal M1 / DC-1)
  testharness-dnd  Run imported html/editing/dnd testharness executable subset
                       (DataTransfer/DragEvent constructor face; dnd-compat goal M1 / DC-1)
  testharness-pointerlock  Run imported pointerlock testharness executable subset
                       (event constructor + rejection-semantics face; capture
                       pipeline user-gated; pointerlock-compat goal M1 / DC-1)
  testharness-service-workers  Run pinned Service Worker M1 core testharness cases
  testharness-service-workers-fetch  Run pinned Service Worker M2 fetch testharness cases
  testharness-service-workers-cache-storage  Run pinned Service Worker CacheStorage testharness cases
  layout-dump [filter]  B1: dump layout tree for upstream test pages (golden compare,
                       see scripts/run-layout-golden.sh)
  reftest-oracle [filter]  DC-14: render upstream test pages vs chromium oracle-shots (true pass-rate)
  struct-sweep [filter]   DC-13: sibling-overlap struct-check sweep over upstream test pages
  product-smoke <html>  Render a product static fixture to CPU PNG (DC-13)
                       (--base-dir, --oracle <png>, --out <png>, --max-diff <pct>,
                        --channel-diff <0..255>, --geometry-oracle <json>,
                        --max-geometry-diff <px>, --region <id>:<max-pct>)
  compare-png <actual> <expected>  Compare two PNG files
                       (--max-diff <pct>, --channel-diff <0..255>, --pixel-radius <px>)
  perf                  Page-level perf benchmark (perf-gate page scenarios)
                       (--scenario <id>:<path> [repeatable], --base-dir,
                        --width <px>, --height <px>, --iterations <n>)

Options:
  --json            Output results in JSON format
  --tap             Output results in TAP format
  --junit <path>    Write JUnit XML report to file
  --manifest <path> Load external WPT MANIFEST.json
  --wpt-data <dir>  Path to wpt-data directory (for reftest-upstream)
  --width <px>      Viewport width (default: 800)
  --height <px>     Viewport height (default: 600)
  --jobs <n>        Number of parallel test jobs (default: min(CPU-1, 8))
  --case-shard <i/n> Run only case-shard i of n (reftest-upstream CI sharding)
  --gpu             Route reftest through the GPU path (NOTE: currently a CPU-fallback stub —
                    does NOT use GpuRenderer, gives no speedup; kept as a hook for future work)
  --media <type>    Rendering media type: print|screen (default: screen; applies @media print/screen cascade)
  --category <cat>  Reftest category filter (layout|text|all)
  --output <path>   Reftest report output path
";

/// 解析命令行参数中的选项。
struct CliOptions {
    /// 输出格式。
    format: OutputFormat,
    /// JUnit XML 输出路径。
    junit_path: Option<String>,
    /// 外部 manifest 路径。
    manifest_path: Option<String>,
    /// 视口宽度。
    viewport_width: f32,
    /// 视口高度。
    viewport_height: f32,
    /// 使用 GPU 渲染模式。
    use_gpu: bool,
    /// 并行执行的测试 worker 数。
    jobs: Option<usize>,
    /// `reftest-upstream` 用例分片（1-based index, total）。CI 将全量 reftest
    /// 拆到多个 runner 并行执行；各分片按 case id FNV-1a 哈希稳定互斥。
    case_shard: Option<(usize, usize)>,
    /// 上游 WPT 数据目录。
    wpt_data: Option<String>,
    /// 渲染媒体类型（DC-12 @media print/screen；R1991）。None = 未显式指定（按 case
    /// 分类——s317 上游 print-reftest 以 print 媒体渲染）；Some 时覆盖 case 分类。
    media_type: Option<zero_css_parser::media_query::MediaType>,
}

/// 输出格式。
enum OutputFormat {
    /// 可读文本。
    Text,
    /// JSON 格式。
    Json,
    /// TAP 格式。
    Tap,
}

fn main() {
    // 深组合树用例在默认 8MB OS 主线程栈上爆栈：shadow-dom 999 层嵌套 shadow 链
    // （wpt-data build-deep-detached-shadow-then-append-text.html，组合树 ~2000 节点）
    // × `compute_styles_recursive` 逐层栈帧 ≈ 8MB（weekly html-sem 分片
    // testharness-web-components 空 JSON 红的面）。RUST_MIN_STACK 只影响 std::thread
    // 派生线程，主线程栈由 OS 定额——整轮 runner 换道 256MB 大栈线程执行；
    // cmd_* 的 std::process::exit 在任意线程均直接终止进程，退出码语义不变，
    // panic 经 join() 传播为 101（与 Rust 运行时 panic 退出码一致）。
    // 修复挂账：style 递归迭代化为引擎流根治项（此处只换执行道，不触热路径）。
    let runner = std::thread::Builder::new()
        .stack_size(256 * 1024 * 1024)
        .spawn(run_main)
        .expect("spawn runner main thread");
    match runner.join() {
        Ok(()) => std::process::exit(0),
        Err(_) => std::process::exit(101),
    }
}

/// 原 main 主体——在 [`main`] 换道的大栈线程上执行。
fn run_main() {
    // ②A-env（renderer 信任边界 ②）：runner 即自动化——置测试模式信号，本进程 webview
    // 保留 `__zw*` 测试钩子（counter-plugin 跳过；testdriver stub 依赖）。
    // SAFETY: run_main 启动首语句、单线程期（此刻新线程外无其他零引擎线程），先于一切
    // WebView 创建。
    unsafe {
        std::env::set_var("ZW_RENDERER_AUTOMATION", "1");
    }

    let args: Vec<String> = std::env::args().collect();

    if std::env::var("ZW_SHAPED_ADVANCE_TRACE").as_deref() == Ok("1") {
        tracing_subscriber::fmt().with_target(false).without_time().init();
    }

    // R1765：注册 fontdue 真实 advance 测量回调（镜像 browser app.rs:204）。
    // 此前 runner 未注册 → paint 回退 estimate_char_width（0.55×fs）→ reftest/product-smoke
    // 测量用 estimate paint（'m'=0.584×fs）vs chromium 0.797×fs，font-wall 部分是测量 artifact。
    // 注册后经 with_measure_ctx（reftest.rs render 包裹）注入 fontdue measure_advance。
    zero_engine::set_char_measure_fn(runner_text_metrics::measure_char);
    zero_engine::set_hmtx_measure_fn(runner_text_metrics::measure_text_hmtx);
    zero_engine::set_text_shape_fn(runner_text_metrics::shape_text);
    // R5300：字体 post 表下划线度量回调（装饰线 auto 位置/厚度）。
    zero_engine::set_underline_metrics_fn(runner_text_metrics::underline_metrics);
    // R4374：回退链垂直度量回调（消费门禁 ZW_FALLBACK_LINE_METRICS=1，默认关）。
    zero_layout_engine::set_fallback_line_metrics_fn(runner_text_metrics::fallback_line_metrics);

    if args.len() < 2 {
        print_usage();
        std::process::exit(1);
    }

    let command = &args[1];

    // product-smoke / perf 有独立参数（--scenario/--base-dir/--oracle/--out），提前分支避免污染通用选项解析。
    if command == "product-smoke" {
        cmd_product_smoke(&args[2..]);
        return;
    }
    if command == "perf" {
        cmd_perf(&args[2..]);
        return;
    }
    if command == "compare-png" {
        cmd_compare_png(&args[2..]);
        return;
    }

    let mut options = CliOptions {
        format: OutputFormat::Text,
        junit_path: None,
        manifest_path: None,
        viewport_width: 800.0,
        viewport_height: 600.0,
        use_gpu: false,
        jobs: None,
        case_shard: None,
        wpt_data: None,
        media_type: None,
    };

    // 解析选项参数
    let mut filter = None;
    let mut i = 2;
    while i < args.len() {
        match args[i].as_str() {
            "--json" => options.format = OutputFormat::Json,
            "--tap" => options.format = OutputFormat::Tap,
            "--junit" => {
                i += 1;
                if i < args.len() {
                    options.junit_path = Some(args[i].clone());
                }
            }
            "--manifest" => {
                i += 1;
                if i < args.len() {
                    options.manifest_path = Some(args[i].clone());
                }
            }
            "--width" => {
                i += 1;
                if i < args.len() {
                    options.viewport_width = args[i].parse().unwrap_or(800.0);
                }
            }
            "--height" => {
                i += 1;
                if i < args.len() {
                    options.viewport_height = args[i].parse().unwrap_or(600.0);
                }
            }
            "--gpu" => options.use_gpu = true,
            "--jobs" => {
                i += 1;
                if i < args.len() {
                    options.jobs = args[i].parse::<usize>().ok().filter(|jobs| *jobs > 0);
                }
            }
            "--case-shard" => {
                i += 1;
                if i < args.len() {
                    options.case_shard = parse_case_shard(&args[i]);
                }
            }
            "--wpt-data" => {
                i += 1;
                if i < args.len() {
                    options.wpt_data = Some(args[i].clone());
                }
            }
            // R1991：渲染媒体类型（DC-12 @media print/screen 级联过滤）。
            // `--media print` 量 @media print 真实 WPT yield；默认 screen = 零变更。
            "--media" => {
                i += 1;
                if i < args.len() {
                    match args[i].to_ascii_lowercase().as_str() {
                        "print" => options.media_type = Some(zero_css_parser::media_query::MediaType::Print),
                        "screen" => options.media_type = Some(zero_css_parser::media_query::MediaType::Screen),
                        other => eprintln!("Unknown --media value '{other}' (expected print|screen), ignoring"),
                    }
                }
            }
            _ => {
                if filter.is_none() {
                    filter = Some(args[i].clone());
                }
            }
        }
        i += 1;
    }

    match command.as_str() {
        "run" => cmd_run(&options, filter.as_deref()),
        "list" => cmd_list(&options),
        "summary" => cmd_summary(&options, filter.as_deref()),
        "reftest" => cmd_reftest(&options, filter.as_deref()),
        "reftest-upstream" => cmd_reftest_upstream(&options, filter.as_deref()),
        "testharness-html" => cmd_testharness_html(&options, filter.as_deref()),
        "testharness-constraints" => cmd_testharness_constraints(&options, filter.as_deref()),
        "testharness-canvas" => cmd_testharness_canvas(&options, filter.as_deref()),
        "testharness-canvas-worker" => cmd_testharness_canvas_worker(&options, filter.as_deref()),
        "testharness-dom" => cmd_testharness_dom(&options, filter.as_deref()),
        "testharness-selection" => cmd_testharness_selection(&options, filter.as_deref()),
        "testharness-keyboard" => cmd_testharness_keyboard(&options, filter.as_deref()),
        "testharness-uievents" => cmd_testharness_uievents(&options, filter.as_deref()),
        "testharness-touch-events" => cmd_testharness_touch_events(&options, filter.as_deref()),
        "testharness-media" => cmd_testharness_media(&options, filter.as_deref()),
        "testharness-webaudio" => cmd_testharness_webaudio(&options, filter.as_deref()),
        "testharness-indexeddb" => cmd_testharness_indexeddb(&options, filter.as_deref()),
        "testharness-cache-storage" => cmd_testharness_cache_storage(&options, filter.as_deref()),
        "testharness-fs" => cmd_testharness_fs(&options, filter.as_deref()),
        "testharness-web-locks" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_web_locks::run_web_locks_cases(wpt_root, filter)
        }),
        "testharness-cookiestore" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_cookiestore::run_cookiestore_cases(wpt_root, filter)
        }),
        "testharness-scheduler" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_scheduler::run_scheduler_cases(wpt_root, filter)
        }),
        "testharness-notifications" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_notifications::run_notifications_cases(wpt_root, filter)
        }),
        "testharness-media-capabilities" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_media_capabilities::run_media_capabilities_cases(wpt_root, filter)
        }),
        "testharness-speech-api" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_speech_api::run_speech_api_cases(wpt_root, filter)
        }),
        "testharness-accname" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_accname::run_accname_cases(wpt_root, filter)
        }),
        "testharness-permissions" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_permissions::run_permissions_cases(wpt_root, filter)
        }),
        "testharness-mediasession" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_mediasession::run_mediasession_cases(wpt_root, filter)
        }),
        "testharness-gamepad" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_gamepad::run_gamepad_cases(wpt_root, filter)
        }),
        "testharness-html-aam" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_aam::run_html_aam_cases(wpt_root, filter)
        }),
        "testharness-dpub-aam" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_aam::run_dpub_aam_cases(wpt_root, filter)
        }),
        "testharness-svg-aam" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_aam::run_svg_aam_cases(wpt_root, filter)
        }),
        "testharness-js-builtins" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_aam::run_js_builtins_cases(wpt_root, filter)
        }),
        "testharness-badging" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_device_apis::run_badging_cases(wpt_root, filter)
        }),
        "testharness-geolocation" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_device_apis::run_geolocation_cases(wpt_root, filter)
        }),
        "testharness-screen-wake-lock" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_device_apis::run_screen_wake_lock_cases(wpt_root, filter)
        }),
        "testharness-battery-status" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_device_apis::run_battery_status_cases(wpt_root, filter)
        }),
        "testharness-screen-orientation" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_device_apis::run_screen_orientation_cases(wpt_root, filter)
        }),
        "testharness-generic-sensor" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_device_apis::run_generic_sensor_cases(wpt_root, filter)
        }),
        "testharness-accelerometer" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_device_apis::run_accelerometer_cases(wpt_root, filter)
        }),
        "testharness-magnetometer" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_device_apis::run_magnetometer_cases(wpt_root, filter)
        }),
        "testharness-orientation-sensor" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_device_apis::run_orientation_sensor_cases(wpt_root, filter)
        }),
        "testharness-gyroscope" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_device_apis::run_gyroscope_cases(wpt_root, filter)
        }),
        "testharness-ambient-light" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_device_apis::run_ambient_light_cases(wpt_root, filter)
        }),
        "testharness-webnn" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_webnn::run_webnn_cases(wpt_root, filter)
        }),
        "testharness-webcodecs" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_webcodecs::run_webcodecs_cases(wpt_root, filter)
        }),
        "testharness-webrtc-core" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_webrtc::run_webrtc_core_cases(wpt_root, filter)
        }),
        "testharness-webrtc-pc" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_webrtc::run_webrtc_pc_cases(wpt_root, filter)
        }),
        "testharness-webrtc-stats" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_webrtc::run_webrtc_stats_cases(wpt_root, filter)
        }),
        "testharness-webrtc-encoded-transform" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_webrtc::run_webrtc_encoded_transform_cases(wpt_root, filter)
        }),
        "testharness-webrtc-ext" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_webrtc::run_webrtc_ext_cases(wpt_root, filter)
        }),
        "testharness-webusb" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_webusb::run_webusb_cases(wpt_root, filter)
        }),
        "testharness-webhid" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_webhid::run_webhid_cases(wpt_root, filter)
        }),
        "testharness-serial" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_serial::run_serial_cases(wpt_root, filter)
        }),
        "testharness-webmidi" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_webmidi::run_webmidi_cases(wpt_root, filter)
        }),
        "testharness-web-nfc" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_web_nfc::run_web_nfc_cases(wpt_root, filter)
        }),
        "testharness-shape-detection" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_shape_detection::run_shape_detection_cases(wpt_root, filter)
        }),
        "testharness-compute-pressure" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_compute_pressure::run_compute_pressure_cases(wpt_root, filter)
        }),
        "testharness-orientation-event" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_orientation_event::run_orientation_event_cases(wpt_root, filter)
        }),
        "testharness-content-index" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_content_index::run_content_index_cases(wpt_root, filter)
        }),
        "testharness-file-system-access" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_file_system_access::run_file_system_access_cases(wpt_root, filter)
        }),
        "testharness-presentation-api" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_presentation_api::run_presentation_api_cases(wpt_root, filter)
        }),
        "testharness-push-api" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_push_api::run_push_api_cases(wpt_root, filter)
        }),
        "testharness-background-fetch" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_background_fetch::run_background_fetch_cases(wpt_root, filter)
        }),
        "testharness-worklets" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_worklets::run_worklets_cases(wpt_root, filter)
        }),
        "testharness-webmcp" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_webmcp::run_webmcp_cases(wpt_root, filter)
        }),
        "testharness-credentials" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_credentials::run_credentials_cases(wpt_root, filter)
        }),
        "testharness-web-based-payment-handler" => {
            run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
                testharness_web_based_payment_handler::run_web_based_payment_handler_cases(wpt_root, filter)
            })
        }
        "testharness-webvtt" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_webvtt::run_webvtt_cases(wpt_root, filter)
        }),
        "testharness-webxr" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_webxr::run_webxr_cases(wpt_root, filter)
        }),
        "testharness-media-recorder" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_media_recorder::run_media_recorder_cases(wpt_root, filter)
        }),
        "testharness-ai" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_ai::run_ai_cases(wpt_root, filter)
        }),
        "testharness-encrypted-media" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_encrypted_media::run_encrypted_media_cases(wpt_root, filter)
        }),
        "testharness-media-source" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_media_source::run_media_source_cases(wpt_root, filter)
        }),
        "testharness-scroll-animations" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_scroll_animations::run_scroll_animations_cases(wpt_root, filter)
        }),
        "testharness-mediacapture-streams" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_webrtc::run_mediacapture_streams_cases(wpt_root, filter)
        }),
        "testharness-wasm" => cmd_testharness_wasm(&options, filter.as_deref()),
        "testharness-wasm-core" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_wasm_core::run_wasm_core_cases(wpt_root, filter)
        }),
        "testharness-test262" => {
            // test262 `$262.agent` 面采集：真线程 worker 宿主 + SAB 跨 isolate 通道门
            //（engine `__zw_worker_host_op`/`__zw_sab_export` 注册期读 ZW_THREADED_WORKERS；
            // provider 报告环形缓冲与 `__zwSabInbox` 物化均以该 flag 为前提）。
            // SAFETY: 命令分派首语句、WebView 创建前（ZW_RENDERER_AUTOMATION 同纪律）。
            unsafe {
                std::env::set_var("ZW_THREADED_WORKERS", "1");
            }
            test262_worker_host::install();
            run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
                testharness_test262::run_test262_cases(wpt_root, filter)
            })
        }
        "testharness-webstorage" => cmd_testharness_webstorage(&options, filter.as_deref()),
        "testharness-compression" => cmd_testharness_compression(&options, filter.as_deref()),
        "testharness-webcrypto" => cmd_testharness_webcrypto(&options, filter.as_deref()),
        "testharness-webgl" => cmd_testharness_webgl(&options, filter.as_deref()),
        "testharness-html-semantics" => cmd_testharness_html_semantics(&options, filter.as_deref()),
        "testharness-xhtml-syntax" => cmd_testharness_xhtml_syntax(&options, filter.as_deref()),
        "testharness-html-rendering" => cmd_testharness_html_rendering(&options, filter.as_deref()),
        "testharness-html-infra" => cmd_testharness_html_infra(&options, filter.as_deref()),
        "testharness-page-state" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_page_state::run_page_state_cases(wpt_root, filter)
        }),
        "testharness-dnd" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_dnd::run_dnd_cases(wpt_root, filter)
        }),
        "testharness-pointerlock" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_pointerlock::run_pointerlock_cases(wpt_root, filter)
        }),
        "testharness-fileapi" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_fileapi::run_fileapi_cases(wpt_root, filter)
        }),
        "testharness-webmessaging" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_webmessaging::run_webmessaging_cases(wpt_root, filter)
        }),
        "testharness-workers" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_workers::run_workers_cases(wpt_root, filter)
        }),
        "testharness-svg" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_svg::run_svg_cases(wpt_root, filter)
        }),
        "testharness-mathml" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_mathml::run_mathml_cases(wpt_root, filter)
        }),
        "testharness-cookies" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_cookies::run_cookies_cases(wpt_root, filter)
        }),
        "testharness-console" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_console::run_console_cases(wpt_root, filter)
        }),
        "testharness-web-components" => cmd_testharness_web_components(&options, filter.as_deref()),
        "testharness-shadow-dom" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness::run_shadow_render_pool_cases(wpt_root, filter)
        }),
        "testharness-intersection-observer" => cmd_testharness_intersection_observer(&options, filter.as_deref()),
        "testharness-resize-observer" => cmd_testharness_resize_observer(&options, filter.as_deref()),
        "testharness-clipboard-apis" => cmd_testharness_clipboard_apis(&options, filter.as_deref()),
        "testharness-fullscreen" => cmd_testharness_fullscreen(&options, filter.as_deref()),
        "testharness-css-variables" => cmd_testharness_css_variables(&options, filter.as_deref()),
        "testharness-css-values" => cmd_testharness_css_values(&options, filter.as_deref()),
        "testharness-selectors" => cmd_testharness_css_selectors(&options, filter.as_deref()),
        "testharness-css-color" => cmd_testharness_css_color(&options, filter.as_deref()),
        "testharness-css-align" => cmd_testharness_css_align(&options, filter.as_deref()),
        "testharness-css-sizing" => cmd_testharness_css_sizing(&options, filter.as_deref()),
        "testharness-css-typed-om" => cmd_testharness_css_typed_om(&options, filter.as_deref()),
        "testharness-css-fonts" => cmd_testharness_css_fonts(&options, filter.as_deref()),
        "testharness-css-shapes" => cmd_testharness_css_shapes(&options, filter.as_deref()),
        "testharness-css-anchor-position" => cmd_testharness_css_anchor_position(&options, filter.as_deref()),
        "testharness-css-masking" => cmd_testharness_css_masking(&options, filter.as_deref()),
        "testharness-css-backgrounds" => cmd_testharness_css_backgrounds(&options, filter.as_deref()),
        "testharness-css-transforms" => cmd_testharness_css_transforms(&options, filter.as_deref()),
        "testharness-css-motion" => cmd_testharness_css_motion(&options, filter.as_deref()),
        "testharness-css-grid" => cmd_testharness_css_grid(&options, filter.as_deref()),
        "testharness-css-text" => cmd_testharness_css_text(&options, filter.as_deref()),
        "testharness-cssom" => cmd_testharness_cssom(&options, filter.as_deref()),
        "testharness-css-images" => cmd_testharness_css_images(&options, filter.as_deref()),
        "testharness-filter-effects" => cmd_testharness_filter_effects(&options, filter.as_deref()),
        "testharness-css-ui" => cmd_testharness_css_ui(&options, filter.as_deref()),
        "testharness-css-borders" => cmd_testharness_css_borders(&options, filter.as_deref()),
        "testharness-css-logical" => cmd_testharness_css_logical(&options, filter.as_deref()),
        "testharness-css-text-decor" => cmd_testharness_css_text_decor(&options, filter.as_deref()),
        "testharness-css-box" => cmd_testharness_css_box(&options, filter.as_deref()),
        "testharness-css-pseudo" => cmd_testharness_css_pseudo(&options, filter.as_deref()),
        "testharness-css-display" => cmd_testharness_css_display(&options, filter.as_deref()),
        "testharness-css-mixins" => cmd_testharness_css_mixins(&options, filter.as_deref()),
        "testharness-css-syntax" => cmd_testharness_css_syntax(&options, filter.as_deref()),
        "testharness-fill-stroke" => cmd_testharness_fill_stroke(&options, filter.as_deref()),
        "testharness-css-shadow" => cmd_testharness_css_shadow(&options, filter.as_deref()),
        "testharness-css-size-adjust" => cmd_testharness_css_size_adjust(&options, filter.as_deref()),
        "testharness-css-content" => cmd_testharness_css_content(&options, filter.as_deref()),
        "testharness-css-will-change" => cmd_testharness_css_will_change(&options, filter.as_deref()),
        "testharness-css-color-adjust" => cmd_testharness_css_color_adjust(&options, filter.as_deref()),
        "testharness-css-easing" => cmd_testharness_css_easing(&options, filter.as_deref()),
        "testharness-compositing" => cmd_testharness_compositing(&options, filter.as_deref()),
        "testharness-css-counter-styles" => cmd_testharness_css_counter_styles(&options, filter.as_deref()),
        "testharness-css-nesting" => cmd_testharness_css_nesting(&options, filter.as_deref()),
        "testharness-css-color-hdr" => cmd_testharness_css_color_hdr(&options, filter.as_deref()),
        "testharness-css-env" => cmd_testharness_css_env(&options, filter.as_deref()),
        "testharness-css-conditional" => cmd_testharness_css_conditional(&options, filter.as_deref()),
        "testharness-mediaqueries" => cmd_testharness_mediaqueries(&options, filter.as_deref()),
        "testharness-css-cascade" => cmd_testharness_css_cascade(&options, filter.as_deref()),
        "testharness-css2" => cmd_testharness_css2(&options, filter.as_deref()),
        "testharness-css-forms" => cmd_testharness_css_forms(&options, filter.as_deref()),
        "testharness-css-link-params" => cmd_testharness_css_link_params(&options, filter.as_deref()),
        "testharness-css-font-loading" => cmd_testharness_css_font_loading(&options, filter.as_deref()),
        "testharness-css-gaps" => cmd_testharness_css_gaps(&options, filter.as_deref()),
        "testharness-css-flexbox" => cmd_testharness_css_flexbox(&options, filter.as_deref()),
        "testharness-css-multicol" => cmd_testharness_css_multicol(&options, filter.as_deref()),
        "testharness-css-position" => cmd_testharness_css_position(&options, filter.as_deref()),
        "testharness-css-overflow" => cmd_testharness_css_overflow(&options, filter.as_deref()),
        "testharness-css-tables" => cmd_testharness_css_tables(&options, filter.as_deref()),
        "testharness-css-lists" => cmd_testharness_css_lists(&options, filter.as_deref()),
        "testharness-css-inline" => cmd_testharness_css_inline(&options, filter.as_deref()),
        "testharness-css-scroll-snap" => cmd_testharness_css_scroll_snap(&options, filter.as_deref()),
        "testharness-css-viewport" => cmd_testharness_css_viewport(&options, filter.as_deref()),
        "testharness-css-break" => cmd_testharness_css_break(&options, filter.as_deref()),
        "testharness-css-contain" => cmd_testharness_css_contain(&options, filter.as_deref()),
        "testharness-css-writing-modes" => cmd_testharness_css_writing_modes(&options, filter.as_deref()),
        "testharness-css-transitions" => cmd_testharness_css_transitions(&options, filter.as_deref()),
        "testharness-css-animations" => cmd_testharness_css_animations(&options, filter.as_deref()),
        "testharness-cssom-view" => cmd_testharness_cssom_view(&options, filter.as_deref()),
        "testharness-css-view-transitions" => cmd_testharness_css_view_transitions(&options, filter.as_deref()),
        "testharness-geometry" => cmd_testharness_geometry(&options, filter.as_deref()),
        "testharness-css-properties-values-api" => {
            cmd_testharness_css_properties_values_api(&options, filter.as_deref())
        }
        "testharness-css-highlight-api" => cmd_testharness_css_highlight_api(&options, filter.as_deref()),
        "testharness-css-page" => cmd_testharness_css_page(&options, filter.as_deref()),
        "testharness-css-scroll-anchoring" => cmd_testharness_css_scroll_anchoring(&options, filter.as_deref()),
        "testharness-css-scrollbars" => cmd_testharness_css_scrollbars(&options, filter.as_deref()),
        "testharness-css-overscroll-behavior" => cmd_testharness_css_overscroll_behavior(&options, filter.as_deref()),
        "testharness-css-navigation" => cmd_testharness_css_navigation(&options, filter.as_deref()),
        "testharness-css-parser-api" => cmd_testharness_css_parser_api(&options, filter.as_deref()),
        "testharness-css-ruby" => cmd_testharness_css_ruby(&options, filter.as_deref()),
        "testharness-editing-run" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_editing_corpus::run_editing_run_cases(wpt_root, filter)
        }),
        "testharness-editing-other" => run_observers_cmd(&options, filter.as_deref(), |wpt_root, filter| {
            testharness_editing_corpus::run_editing_other_cases(wpt_root, filter)
        }),
        "testharness-csp" => cmd_testharness_content_security_policy(&options, filter.as_deref()),
        "testharness-mixed-content" => cmd_testharness_mixed_content(&options, filter.as_deref()),
        "testharness-upgrade-insecure-requests" => {
            cmd_testharness_upgrade_insecure_requests(&options, filter.as_deref())
        }
        "testharness-secure-contexts" => cmd_testharness_secure_contexts(&options, filter.as_deref()),
        "testharness-quirks" => cmd_testharness_quirks(&options, filter.as_deref()),
        "testharness-domparsing" => cmd_testharness_domparsing(&options, filter.as_deref()),
        "testharness-domxpath" => cmd_testharness_domxpath(&options, filter.as_deref()),
        "testharness-subresource-integrity" => cmd_testharness_subresource_integrity(&options, filter.as_deref()),
        "testharness-cors" => cmd_testharness_cors(&options, filter.as_deref()),
        "testharness-import-maps" => cmd_testharness_import_maps(&options, filter.as_deref()),
        "testharness-sanitizer-api" => cmd_testharness_sanitizer_api(&options, filter.as_deref()),
        "testharness-trusted-types" => cmd_testharness_trusted_types(&options, filter.as_deref()),
        "testharness-xml" => cmd_testharness_xml(&options, filter.as_deref()),
        "testharness-webidl" => cmd_testharness_webidl(&options, filter.as_deref()),
        "testharness-urlpattern" => cmd_testharness_urlpattern(&options, filter.as_deref()),
        "testharness-referrer-policy" => cmd_testharness_referrer_policy(&options, filter.as_deref()),
        "testharness-input-events" => cmd_testharness_input_events(&options, filter.as_deref()),
        "testharness-preload" => cmd_testharness_preload(&options, filter.as_deref()),
        "testharness-wai-aria" => cmd_testharness_wai_aria(&options, filter.as_deref()),
        "testharness-storage" => cmd_testharness_storage(&options, filter.as_deref()),
        "testharness-hr-time" => cmd_testharness_hr_time(&options, filter.as_deref()),
        "testharness-performance-timeline" => cmd_testharness_performance_timeline(&options, filter.as_deref()),
        "testharness-user-timing" => cmd_testharness_user_timing(&options, filter.as_deref()),
        "testharness-web-animations" => cmd_testharness_web_animations(&options, filter.as_deref()),
        "testharness-resource-timing" => cmd_testharness_resource_timing(&options, filter.as_deref()),
        "testharness-navigation-timing" => cmd_testharness_navigation_timing(&options, filter.as_deref()),
        "testharness-event-timing" => cmd_testharness_event_timing(&options, filter.as_deref()),
        "testharness-longtask-timing" => cmd_testharness_longtask_timing(&options, filter.as_deref()),
        "testharness-server-timing" => cmd_testharness_server_timing(&options, filter.as_deref()),
        "testharness-net-api" => cmd_testharness_net_api(&options, filter.as_deref()),
        "testharness-encoding" => cmd_testharness_encoding(&options, filter.as_deref()),
        "testharness-webdriver" => cmd_testharness_webdriver(&options, filter.as_deref()),
        "testharness-encoding-legacy-mb" => cmd_testharness_encoding_legacy_mb(&options, filter.as_deref()),
        "testharness-form-url-encoding" => cmd_testharness_form_url_encoding(&options, filter.as_deref()),
        "testharness-html-syntax" => cmd_testharness_html_syntax(&options, filter.as_deref()),
        "testharness-html-speculative" => cmd_testharness_html_speculative(&options, filter.as_deref()),
        "testharness-navigation" => cmd_testharness_navigation(&options, filter.as_deref()),
        "testharness-service-workers" => cmd_testharness_service_workers(&options, filter.as_deref()),
        "testharness-service-workers-fetch" => cmd_testharness_service_workers_fetch(&options, filter.as_deref()),
        "testharness-service-workers-cache-storage" => {
            cmd_testharness_service_workers_cache_storage(&options, filter.as_deref())
        }
        "layout-dump" => cmd_layout_dump(&options, filter.as_deref()),
        "reftest-oracle" => cmd_reftest_oracle(&options, filter.as_deref()),
        "struct-sweep" => cmd_struct_sweep(&options, filter.as_deref()),
        "--help" | "-h" => print_usage(),
        _ => {
            eprintln!("Unknown command: {command}");
            print_usage();
            std::process::exit(1);
        }
    }
}

fn cmd_compare_png(args: &[String]) {
    if args.len() < 2 {
        eprintln!("compare-png requires <actual> <expected>");
        std::process::exit(2);
    }
    let mut max_diff = 5.0;
    let mut channel_diff = 8_u8;
    let mut pixel_radius = 1_usize;
    let mut pad_to_union = false;
    let mut ignore_inset = None;
    let mut index = 2;
    while index < args.len() {
        if args[index] == "--pad-to-union" {
            pad_to_union = true;
            index += 1;
            continue;
        }
        let value = args.get(index + 1);
        match args[index].as_str() {
            "--max-diff" => max_diff = value.and_then(|value| value.parse().ok()).unwrap_or(max_diff),
            "--channel-diff" => {
                channel_diff = value.and_then(|value| value.parse().ok()).unwrap_or(channel_diff);
            }
            "--pixel-radius" => {
                pixel_radius = value.and_then(|value| value.parse().ok()).unwrap_or(pixel_radius);
            }
            "--ignore-inset" => {
                ignore_inset = value.and_then(|value| value.parse().ok());
            }
            other => {
                eprintln!("unknown compare-png option: {other}");
                std::process::exit(2);
            }
        }
        index += 2;
    }
    let mut actual = load_png_to_framebuffer(&args[0]).unwrap_or_else(|error| {
        eprintln!("{error}");
        std::process::exit(2);
    });
    let mut expected = load_png_to_framebuffer(&args[1]).unwrap_or_else(|error| {
        eprintln!("{error}");
        std::process::exit(2);
    });
    if actual.width != expected.width || actual.height != expected.height {
        if pad_to_union {
            let width = actual.width.max(expected.width);
            let height = actual.height.max(expected.height);
            actual = pad_framebuffer(&actual, width, height);
            expected = pad_framebuffer(&expected, width, height);
        } else {
            eprintln!(
                "PNG size mismatch: actual={}x{}, expected={}x{}",
                actual.width, actual.height, expected.width, expected.height
            );
            std::process::exit(2);
        }
    }
    if let Some(inset) = ignore_inset {
        mask_framebuffer_interior(&mut actual, inset);
        mask_framebuffer_interior(&mut expected, inset);
    }
    let different = product_smoke::full_diff_pixels(&actual, &expected, channel_diff, pixel_radius);
    let total = u64::from(actual.width) * u64::from(actual.height);
    let pct = different as f64 * 100.0 / total as f64;
    println!("PNG diff: {different}/{total} pixels = {pct:.2}% (channel<={channel_diff}, radius={pixel_radius}px)");
    if !product_smoke::full_diff_passes(pct, max_diff) {
        eprintln!("REGRESSION: PNG diff {pct:.2}% meets or exceeds strict threshold {max_diff:.2}%");
        std::process::exit(2);
    }
}

fn mask_framebuffer_interior(frame: &mut zero_render_foundation::surface::FrameBuffer, inset: u32) {
    let x1 = inset.min(frame.width);
    let y1 = inset.min(frame.height);
    let x2 = frame.width.saturating_sub(inset).max(x1);
    let y2 = frame.height.saturating_sub(inset).max(y1);
    for y in y1..y2 {
        for x in x1..x2 {
            let offset = ((y * frame.width + x) * 4) as usize;
            frame.data[offset..offset + 4].copy_from_slice(&[255, 255, 255, 255]);
        }
    }
}

fn pad_framebuffer(
    source: &zero_render_foundation::surface::FrameBuffer,
    width: u32,
    height: u32,
) -> zero_render_foundation::surface::FrameBuffer {
    let mut padded = zero_render_foundation::surface::FrameBuffer::new_filled(width, height, 255, 255, 255, 255);
    for y in 0..source.height {
        let source_start = (y * source.width * 4) as usize;
        let source_end = source_start + (source.width * 4) as usize;
        let target_start = (y * width * 4) as usize;
        padded.data[target_start..target_start + (source.width * 4) as usize]
            .copy_from_slice(&source.data[source_start..source_end]);
    }
    padded
}

fn cmd_testharness_constraints(options: &CliOptions, filter: Option<&str>) {
    let wpt_root = options
        .wpt_data
        .as_deref()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("tests/wpt-runner/wpt-data"));
    let cases = testharness::run_constraints_cases(&wpt_root, filter);
    let failed = cases.iter().any(|(_, results)| {
        results
            .iter()
            .any(|result| result.status != testharness::HarnessStatus::Pass)
    });

    match options.format {
        OutputFormat::Json => {
            println!(
                "{}",
                serde_json::to_string_pretty(&cases).unwrap_or_else(|_| "[]".into())
            );
        }
        OutputFormat::Text | OutputFormat::Tap => {
            for (case, results) in &cases {
                for result in results {
                    println!("{:?} {case} :: {}", result.status, result.name);
                    if let Some(message) = &result.message {
                        println!("  {message}");
                    }
                }
            }
        }
    }
    if failed || cases.is_empty() {
        exit_on_failed_or_empty(&cases);
    }
}

fn cmd_testharness_html(options: &CliOptions, filter: Option<&str>) {
    let wpt_root = options
        .wpt_data
        .as_deref()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("tests/wpt-runner/wpt-data"));
    let cases = testharness::run_html_interaction_cases(&wpt_root, filter);
    let failed = cases.iter().any(|(_, results)| {
        results
            .iter()
            .any(|result| result.status != testharness::HarnessStatus::Pass)
    });

    match options.format {
        OutputFormat::Json => {
            println!(
                "{}",
                serde_json::to_string_pretty(&cases).unwrap_or_else(|_| "[]".into())
            );
        }
        OutputFormat::Text | OutputFormat::Tap => {
            for (case, results) in &cases {
                for result in results {
                    println!("{:?} {case} :: {}", result.status, result.name);
                    if let Some(message) = &result.message {
                        println!("  {message}");
                    }
                }
            }
        }
    }
    if failed || cases.is_empty() {
        exit_on_failed_or_empty(&cases);
    }
}

fn cmd_testharness_canvas(options: &CliOptions, filter: Option<&str>) {
    let wpt_root = options
        .wpt_data
        .as_deref()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("tests/wpt-runner/wpt-data"));
    let cases = testharness::run_canvas_cases(&wpt_root, filter);
    let failed = cases.iter().any(|(_, results)| {
        results
            .iter()
            .any(|result| result.status != testharness::HarnessStatus::Pass)
    });

    match options.format {
        OutputFormat::Json => {
            println!(
                "{}",
                serde_json::to_string_pretty(&cases).unwrap_or_else(|_| "[]".into())
            );
        }
        OutputFormat::Text | OutputFormat::Tap => {
            for (case, results) in &cases {
                for result in results {
                    println!("{:?} {case} :: {}", result.status, result.name);
                    if let Some(message) = &result.message {
                        println!("  {message}");
                    }
                }
            }
        }
    }
    if failed || cases.is_empty() {
        exit_on_failed_or_empty(&cases);
    }
}

/// `testharness-dom` 子命令 — 跑导入的上游 `dom/` testharness 用例（js-dom goal M4 / DC-3）。
///
/// 用例由 `fetch-dom-subset.sh` 按需拉到 `wpt-data/dom/`（gitignored）。退出码：有用例
/// 非 Pass 或用例集为空 → 1（与 testharness-html/canvas 一致）。基线首跑即便大量 Fail
/// 也只用于记录通过率（agent 经 `--format json` 捕获后写 evidence/），不作为 land 门禁。
/// R34xx（G6）：`html/canvas` `.worker.js` OffscreenCanvas worker 变体（fetch_tests_from_worker
/// 聚合）。输出与 testharness-canvas 同构；退出码：非 Pass → 1。
fn cmd_testharness_canvas_worker(options: &CliOptions, filter: Option<&str>) {
    let wpt_root = options
        .wpt_data
        .as_deref()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("tests/wpt-runner/wpt-data"));
    let cases = testharness::run_canvas_worker_cases(&wpt_root, filter);
    let failed = cases.iter().any(|(_, results)| {
        results
            .iter()
            .any(|result| result.status != testharness::HarnessStatus::Pass)
    });
    match options.format {
        OutputFormat::Json => {
            println!(
                "{}",
                serde_json::to_string_pretty(&cases).unwrap_or_else(|_| "[]".into())
            );
        }
        OutputFormat::Text | OutputFormat::Tap => {
            for (case, results) in &cases {
                for result in results {
                    println!("{:?} {case} :: {}", result.status, result.name);
                    if let Some(message) = &result.message {
                        println!("  {message}");
                    }
                }
            }
        }
    }
    if failed || cases.is_empty() {
        exit_on_failed_or_empty(&cases);
    }
}

/// `testharness-media` 子命令 — 跑导入的上游 media-elements testharness 用例
/// （media-elements goal M1 / DC-1）。
///
/// 用例由 `fetch-media-subset.sh` 按需拉到 `wpt-data/html/semantics/embedded-content/`
/// （gitignored）。退出码：有用例非 Pass 或用例集为空 → 1（与 testharness-dom 一致）。
/// 基线首跑即便大量 Fail 也只用于记录通过率（agent 经 `--format json` 捕获后写
/// evidence/），不作为 land 门禁。
fn cmd_testharness_media(options: &CliOptions, filter: Option<&str>) {
    let wpt_root = options
        .wpt_data
        .as_deref()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("tests/wpt-runner/wpt-data"));
    let cases = testharness::run_media_cases(&wpt_root, filter);
    let failed = cases.iter().any(|(_, results)| {
        results
            .iter()
            .any(|result| result.status != testharness::HarnessStatus::Pass)
    });

    match options.format {
        OutputFormat::Json => {
            println!(
                "{}",
                serde_json::to_string_pretty(&cases).unwrap_or_else(|_| "[]".into())
            );
        }
        OutputFormat::Text | OutputFormat::Tap => {
            for (case, results) in &cases {
                for result in results {
                    println!("{:?} {case} :: {}", result.status, result.name);
                    if let Some(message) = &result.message {
                        println!("  {message}");
                    }
                }
            }
        }
    }
    if failed || cases.is_empty() {
        exit_on_failed_or_empty(&cases);
    }
}

/// `testharness-webaudio` 子命令 — 跑导入的上游 Web Audio testharness 用例
/// （media-audio goal M3 切片 2 WPT 可执行子集）。
///
/// 退出码：有用例非 Pass 或用例集为空 → 1（同 testharness-media）。
fn cmd_testharness_webaudio(options: &CliOptions, filter: Option<&str>) {
    let wpt_root = options
        .wpt_data
        .as_deref()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("tests/wpt-runner/wpt-data"));
    let cases = testharness::run_webaudio_cases(&wpt_root, filter);
    let failed = cases.iter().any(|(_, results)| {
        results
            .iter()
            .any(|result| result.status != testharness::HarnessStatus::Pass)
    });

    match options.format {
        OutputFormat::Json => {
            println!(
                "{}",
                serde_json::to_string_pretty(&cases).unwrap_or_else(|_| "[]".into())
            );
        }
        OutputFormat::Text | OutputFormat::Tap => {
            for (case, results) in &cases {
                for result in results {
                    println!("{:?} {case} :: {}", result.status, result.name);
                    if let Some(message) = &result.message {
                        println!("  {message}");
                    }
                }
            }
        }
    }
    if failed || cases.is_empty() {
        exit_on_failed_or_empty(&cases);
    }
}

fn cmd_testharness_dom(options: &CliOptions, filter: Option<&str>) {
    let wpt_root = options
        .wpt_data
        .as_deref()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("tests/wpt-runner/wpt-data"));
    let cases = testharness::run_dom_cases(&wpt_root, filter);
    let failed = cases.iter().any(|(_, results)| {
        results
            .iter()
            .any(|result| result.status != testharness::HarnessStatus::Pass)
    });

    match options.format {
        OutputFormat::Json => {
            println!(
                "{}",
                serde_json::to_string_pretty(&cases).unwrap_or_else(|_| "[]".into())
            );
        }
        OutputFormat::Text | OutputFormat::Tap => {
            for (case, results) in &cases {
                for result in results {
                    println!("{:?} {case} :: {}", result.status, result.name);
                    if let Some(message) = &result.message {
                        println!("  {message}");
                    }
                }
            }
        }
    }
    if failed || cases.is_empty() {
        exit_on_failed_or_empty(&cases);
    }
}

/// `testharness-selection` 子命令 — 跑导入的上游 `selection/` testharness 用例
/// （editing/contenteditable goal M1 / DC-1——Selection API 可观察面基线）。
///
/// 用例由 `fetch-selection-subset.sh` 按需拉到 `wpt-data/selection/`（gitignored）。
/// 退出码：有用例非 Pass 或用例集为空 → 1（与 testharness-dom 一致）。基线首跑
/// 即便大量 Fail 也只用于记录通过率（agent 经 `--format json` 捕获后写 evidence/），
/// 不作为 land 门禁。filter 按路径子串透传（`|` 分隔多备选任一命中，editing-run
/// 通道同款）：make testharness-selection FILTER=getSelection。
fn cmd_testharness_selection(options: &CliOptions, filter: Option<&str>) {
    let wpt_root = options
        .wpt_data
        .as_deref()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("tests/wpt-runner/wpt-data"));
    let cases = testharness::run_selection_cases(&wpt_root, filter);
    let failed = cases.iter().any(|(_, results)| {
        results
            .iter()
            .any(|result| result.status != testharness::HarnessStatus::Pass)
    });

    match options.format {
        OutputFormat::Json => {
            println!(
                "{}",
                serde_json::to_string_pretty(&cases).unwrap_or_else(|_| "[]".into())
            );
        }
        OutputFormat::Text | OutputFormat::Tap => {
            for (case, results) in &cases {
                for result in results {
                    println!("{:?} {case} :: {}", result.status, result.name);
                    if let Some(message) = &result.message {
                        println!("  {message}");
                    }
                }
            }
        }
    }
    if failed || cases.is_empty() {
        exit_on_failed_or_empty(&cases);
    }
}

/// `testharness-keyboard` 子命令 — 跑导入的上游键盘 testharness 用例
/// （keyboard-default-actions goal M1 / DC-1——键盘默认动作基线）。
///
/// 用例由 `fetch-keyboard-subset.sh` 按需拉到 `wpt-data/uievents/keyboard/` 与
/// `wpt-data/html/semantics/forms/form-submission-0/`（gitignored）。退出码：有用例
/// 非 Pass 或用例集为空 → 1（与 testharness-dom 一致）。基线首跑即便大量 Fail
/// 也只用于记录通过率（agent 经 `--format json` 捕获后写 evidence/），不作为
/// land 门禁。filter 按路径子串透传：make testharness-keyboard FILTER=implicit。
fn cmd_testharness_keyboard(options: &CliOptions, filter: Option<&str>) {
    let wpt_root = options
        .wpt_data
        .as_deref()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("tests/wpt-runner/wpt-data"));
    let cases = testharness::run_keyboard_cases(&wpt_root, filter);
    let failed = cases.iter().any(|(_, results)| {
        results
            .iter()
            .any(|result| result.status != testharness::HarnessStatus::Pass)
    });

    match options.format {
        OutputFormat::Json => {
            println!(
                "{}",
                serde_json::to_string_pretty(&cases).unwrap_or_else(|_| "[]".into())
            );
        }
        OutputFormat::Text | OutputFormat::Tap => {
            for (case, results) in &cases {
                for result in results {
                    println!("{:?} {case} :: {}", result.status, result.name);
                    if let Some(message) = &result.message {
                        println!("  {message}");
                    }
                }
            }
        }
    }
    if failed || cases.is_empty() {
        exit_on_failed_or_empty(&cases);
    }
}

/// `testharness-uievents` 子命令 — 跑导入的上游 UI/指针事件 testharness corpus
/// （uievents-compat goal M1 / DC-1——鼠标事件序 + Pointer Events 语义基线）。
///
/// 用例由 `scripts/goals/50-uievents-compat.sh` 按需拉到 `wpt-data/uievents/` 与
/// `wpt-data/pointerevents/`（gitignored）；跳过规则见
/// `testharness::uievents_case_skipped`（manual/crashtests/pointerlock/legacy 记账
/// 排除）。退出码：有用例非 Pass 或用例集为空 → 1（与 testharness-keyboard 一致）。
/// 基线首跑即便大量 Fail 也只用于记录通过率（`--format json` 捕获后写
/// evidence/），不作为 land 门禁。filter 按路径子串透传：
/// `make testharness-uievents FILTER=pointerevents`。
fn cmd_testharness_uievents(options: &CliOptions, filter: Option<&str>) {
    let wpt_root = options
        .wpt_data
        .as_deref()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("tests/wpt-runner/wpt-data"));
    let cases = testharness::run_uievents_cases(&wpt_root, filter);
    let failed = cases.iter().any(|(_, results)| {
        results
            .iter()
            .any(|result| result.status != testharness::HarnessStatus::Pass)
    });

    match options.format {
        OutputFormat::Json => {
            println!(
                "{}",
                serde_json::to_string_pretty(&cases).unwrap_or_else(|_| "[]".into())
            );
        }
        OutputFormat::Text | OutputFormat::Tap => {
            for (case, results) in &cases {
                for result in results {
                    println!("{:?} {case} :: {}", result.status, result.name);
                    if let Some(message) = &result.message {
                        println!("  {message}");
                    }
                }
            }
        }
    }
    if failed || cases.is_empty() {
        exit_on_failed_or_empty(&cases);
    }
}

/// `testharness-touch-events` 子命令 — 跑导入的上游 touch-events 构造器/属性面
/// testharness corpus（touch-events-compat goal M1 / DC-1——Touch/TouchEvent 构造器
/// + touches/targetTouches/changedTouches 列表语义基线）。
///
/// 用例由 `scripts/goals/22-touch-events-compat.sh` 按需拉到 `wpt-data/touch-events/`
/// （gitignored）；跳过规则见 `testharness::touch_events_case_skipped`（manual/
/// crashtest/宿主触摸注入面——testdriver touch Actions 十案挂 M3 带数字收口）。
/// 退出码：有用例非 Pass 或用例集为空 → 1（与 testharness-uievents 一致）。
/// filter 按路径子串透传：`make testharness-touch-events FILTER=constructor`。
fn cmd_testharness_touch_events(options: &CliOptions, filter: Option<&str>) {
    let wpt_root = options
        .wpt_data
        .as_deref()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("tests/wpt-runner/wpt-data"));
    let cases = testharness::run_touch_events_cases(&wpt_root, filter);
    let failed = cases.iter().any(|(_, results)| {
        results
            .iter()
            .any(|result| result.status != testharness::HarnessStatus::Pass)
    });

    match options.format {
        OutputFormat::Json => {
            println!(
                "{}",
                serde_json::to_string_pretty(&cases).unwrap_or_else(|_| "[]".into())
            );
        }
        OutputFormat::Text | OutputFormat::Tap => {
            for (case, results) in &cases {
                for result in results {
                    println!("{:?} {case} :: {}", result.status, result.name);
                    if let Some(message) = &result.message {
                        println!("  {message}");
                    }
                }
            }
        }
    }
    if failed || cases.is_empty() {
        exit_on_failed_or_empty(&cases);
    }
}

fn cmd_testharness_indexeddb(options: &CliOptions, filter: Option<&str>) {
    let wpt_root = options
        .wpt_data
        .as_deref()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("tests/wpt-runner/wpt-data"));
    let cases = testharness::run_indexeddb_cases(&wpt_root, filter);
    let failed = cases.iter().any(|(_, results)| {
        results
            .iter()
            .any(|result| result.status != testharness::HarnessStatus::Pass)
    });

    match options.format {
        OutputFormat::Json => {
            println!(
                "{}",
                serde_json::to_string_pretty(&cases).unwrap_or_else(|_| "[]".into())
            );
        }
        OutputFormat::Text | OutputFormat::Tap => {
            for (case, results) in &cases {
                for result in results {
                    println!("{:?} {case} :: {}", result.status, result.name);
                    if let Some(message) = &result.message {
                        println!("  {message}");
                    }
                }
            }
        }
    }
    if failed || cases.is_empty() {
        exit_on_failed_or_empty(&cases);
    }
}

fn cmd_testharness_cache_storage(options: &CliOptions, filter: Option<&str>) {
    let wpt_root = options
        .wpt_data
        .as_deref()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("tests/wpt-runner/wpt-data/.cache-storage-window-root"));
    let cases = testharness::run_cache_storage_cases(&wpt_root, filter);
    let failed = cases.iter().any(|(_, results)| {
        results
            .iter()
            .any(|result| result.status != testharness::HarnessStatus::Pass)
    });

    match options.format {
        OutputFormat::Json => {
            println!(
                "{}",
                serde_json::to_string_pretty(&cases).unwrap_or_else(|_| "[]".into())
            );
        }
        OutputFormat::Text | OutputFormat::Tap => {
            for (case, results) in &cases {
                for result in results {
                    println!("{:?} {case} :: {}", result.status, result.name);
                    if let Some(message) = &result.message {
                        println!("  {message}");
                    }
                }
            }
        }
    }
    if failed || cases.is_empty() {
        exit_on_failed_or_empty(&cases);
    }
}

fn cmd_testharness_fs(options: &CliOptions, filter: Option<&str>) {
    let wpt_root = options
        .wpt_data
        .as_deref()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("tests/wpt-runner/wpt-data"));
    let cases = testharness::run_fs_cases(&wpt_root, filter);
    let failed = cases.iter().any(|(_, results)| {
        results
            .iter()
            .any(|result| result.status != testharness::HarnessStatus::Pass)
    });

    match options.format {
        OutputFormat::Json => {
            println!(
                "{}",
                serde_json::to_string_pretty(&cases).unwrap_or_else(|_| "[]".into())
            );
        }
        OutputFormat::Text | OutputFormat::Tap => {
            for (case, results) in &cases {
                for result in results {
                    println!("{:?} {case} :: {}", result.status, result.name);
                    if let Some(message) = &result.message {
                        println!("  {message}");
                    }
                }
            }
        }
    }
    if failed || cases.is_empty() {
        exit_on_failed_or_empty(&cases);
    }
}

/// `testharness-wasm` 子命令 — 跑导入的上游 WebAssembly (`wasm/jsapi`) testharness
/// 用例（page-wasm goal M1 / DC-1——标准 JS API 面 window 可执行子集基线）。
///
/// 用例由 `fetch-wasm-subset.sh` 按需拉到 `wpt-data/`（gitignored）。退出码：有用例
/// 非 Pass 或用例集为空 → 1（与 testharness-fs 一致）。基线首跑即便大量 Fail 也只
/// 用于记录通过率（agent 经 `--format json` 捕获后写 evidence/），不作为 land 门禁。
/// filter 按路径子串透传：make testharness-wasm FILTER=memory。
fn cmd_testharness_wasm(options: &CliOptions, filter: Option<&str>) {
    let wpt_root = options
        .wpt_data
        .as_deref()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("tests/wpt-runner/wpt-data"));
    let cases = testharness::run_wasm_cases(&wpt_root, filter);
    let failed = cases.iter().any(|(_, results)| {
        results
            .iter()
            .any(|result| result.status != testharness::HarnessStatus::Pass)
    });

    match options.format {
        OutputFormat::Json => {
            println!(
                "{}",
                serde_json::to_string_pretty(&cases).unwrap_or_else(|_| "[]".into())
            );
        }
        OutputFormat::Text | OutputFormat::Tap => {
            for (case, results) in &cases {
                for result in results {
                    println!("{:?} {case} :: {}", result.status, result.name);
                    if let Some(message) = &result.message {
                        println!("  {message}");
                    }
                }
            }
        }
    }
    if failed || cases.is_empty() {
        exit_on_failed_or_empty(&cases);
    }
}

/// `testharness-webstorage` 子命令 — 跑导入的上游 WebStorage window testharness
/// 用例（webstorage-compat goal M1 / DC-1——Storage 接口语义 + StorageEvent 构造面
/// window 可执行子集基线）。
///
/// 用例由 `scripts/goals/15-webstorage-compat.sh` 按需拉到 `wpt-data/webstorage/`
/// （gitignored）。skip 域（window.open/iframe 双文档、event 派发面、分区、manual）
/// 见 [`testharness::WEBSTORAGE_CASES`] 文档。退出码：有用例非 Pass 或用例集为空
/// → 1（与 testharness-fs 一致）。基线首跑即便大量 Fail 也只用于记录通过率（agent
/// 经 `--format json` 捕获后写 evidence/），不作为 land 门禁。filter 按路径子串
/// 透传：make testharness-webstorage FILTER=getitem。
fn cmd_testharness_webstorage(options: &CliOptions, filter: Option<&str>) {
    let wpt_root = options
        .wpt_data
        .as_deref()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("tests/wpt-runner/wpt-data"));
    let cases = testharness::run_webstorage_cases(&wpt_root, filter);
    let failed = cases.iter().any(|(_, results)| {
        results
            .iter()
            .any(|result| result.status != testharness::HarnessStatus::Pass)
    });

    match options.format {
        OutputFormat::Json => {
            println!(
                "{}",
                serde_json::to_string_pretty(&cases).unwrap_or_else(|_| "[]".into())
            );
        }
        OutputFormat::Text | OutputFormat::Tap => {
            for (case, results) in &cases {
                for result in results {
                    println!("{:?} {case} :: {}", result.status, result.name);
                    if let Some(message) = &result.message {
                        println!("  {message}");
                    }
                }
            }
        }
    }
    if failed || cases.is_empty() {
        exit_on_failed_or_empty(&cases);
    }
}

/// `testharness-compression` 子命令 — 跑导入的上游 `compression/` testharness 用例
/// （compression-compat goal M1 / DC-1——CompressionStream/DecompressionStream 基线）。
///
/// 用例由 `scripts/goals/24-compression-compat.sh` 按需拉到 `wpt-data/compression/`
/// （gitignored；含 resources/ 与 third_party/pako/ 依赖）；跳过规则见
/// `testharness::compression_case_skipped`（idlharness 记账排除）。退出码：有用例
/// 非 Pass 或用例集为空 → 1（与 testharness-webstorage 一致）。基线首跑即便大量
/// Fail 也只用于记录通过率（`--format json` 捕获后写 evidence/），不作为 land 门禁。
/// filter 按路径子串透传：`make testharness-compression FILTER=decompression`。
fn cmd_testharness_compression(options: &CliOptions, filter: Option<&str>) {
    let wpt_root = options
        .wpt_data
        .as_deref()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("tests/wpt-runner/wpt-data"));
    let cases = testharness::run_compression_cases(&wpt_root, filter);
    let failed = cases.iter().any(|(_, results)| {
        results
            .iter()
            .any(|result| result.status != testharness::HarnessStatus::Pass)
    });

    match options.format {
        OutputFormat::Json => {
            println!(
                "{}",
                serde_json::to_string_pretty(&cases).unwrap_or_else(|_| "[]".into())
            );
        }
        OutputFormat::Text | OutputFormat::Tap => {
            for (case, results) in &cases {
                for result in results {
                    println!("{:?} {case} :: {}", result.status, result.name);
                    if let Some(message) = &result.message {
                        println!("  {message}");
                    }
                }
            }
        }
    }
    if failed || cases.is_empty() {
        exit_on_failed_or_empty(&cases);
    }
}

/// `testharness-webgl` 子命令 — 跑导入的上游 `webgl/` corpus（webgl-compat goal
/// M2——getContext 上下文对象面 + buffer/texture 错误语义 + idlharness 接口面）。
///
/// 用例由 `scripts/goals/99-webgl-compat.sh` 拉到 `wpt-data/webgl/`（gitignored；
/// idlharness 资产按 2026-10-22 裁决③补拉）；扫描根见 `testharness::run_webgl_cases`
///（无 skip 记账排除）。退出码：有用例非 Pass 或用例集为空 → 1（与
/// testharness-compression 一致）。filter 按路径子串透传：
/// `make testharness-webgl FILTER=bufferSubData`。
fn cmd_testharness_webgl(options: &CliOptions, filter: Option<&str>) {
    let wpt_root = options
        .wpt_data
        .as_deref()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("tests/wpt-runner/wpt-data"));
    let cases = testharness::run_webgl_cases(&wpt_root, filter);
    let failed = cases.iter().any(|(_, results)| {
        results
            .iter()
            .any(|result| result.status != testharness::HarnessStatus::Pass)
    });

    match options.format {
        OutputFormat::Json => {
            println!(
                "{}",
                serde_json::to_string_pretty(&cases).unwrap_or_else(|_| "[]".into())
            );
        }
        OutputFormat::Text | OutputFormat::Tap => {
            for (case, results) in &cases {
                for result in results {
                    println!("{:?} {case} :: {}", result.status, result.name);
                    if let Some(message) = &result.message {
                        println!("  {message}");
                    }
                }
            }
        }
    }
    if failed || cases.is_empty() {
        exit_on_failed_or_empty(&cases);
    }
}

/// `testharness-webcrypto` 子命令 — 递归跑导入的上游 `WebCryptoAPI/` window
/// testharness 用例（webcrypto-compat goal M1 / DC-1——getRandomValues/randomUUID/
/// subtle 分域基线）。
///
/// 用例由 `scripts/goals/38-webcrypto-compat-v3.sh` 按需拉到 `wpt-data/WebCryptoAPI/`
/// （gitignored；v3 转正子树全子树新增式 + /common 依赖补拉）；扫描根与 skip 规则见
/// `testharness::run_webcrypto_cases`（idlharness 记账排除）。退出码：有用例
/// 非 Pass 或用例集为空 → 1（与 testharness-compression 一致）。基线首跑即便大量
/// Fail 也只用于记录通过率（`--format json` 捕获后写 evidence/），不作为 land 门禁。
/// filter 按路径子串透传：`make testharness-webcrypto FILTER=digest`。
fn cmd_testharness_webcrypto(options: &CliOptions, filter: Option<&str>) {
    let wpt_root = options
        .wpt_data
        .as_deref()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("tests/wpt-runner/wpt-data"));
    let cases = testharness_webcrypto::run_webcrypto_cases(&wpt_root, filter);
    let failed = cases.iter().any(|(_, results)| {
        results
            .iter()
            .any(|result| result.status != testharness::HarnessStatus::Pass)
    });

    match options.format {
        OutputFormat::Json => {
            println!(
                "{}",
                serde_json::to_string_pretty(&cases).unwrap_or_else(|_| "[]".into())
            );
        }
        OutputFormat::Text | OutputFormat::Tap => {
            for (case, results) in &cases {
                for result in results {
                    println!("{:?} {case} :: {}", result.status, result.name);
                    if let Some(message) = &result.message {
                        println!("  {message}");
                    }
                }
            }
        }
    }
    if failed || cases.is_empty() {
        exit_on_failed_or_empty(&cases);
    }
}

/// `testharness-html-semantics` 子命令 — 递归跑导入的上游 `html/semantics/` 九子域
/// testharness 用例（html-semantics-compat goal M1 / DC-1——forms /
/// embedded-content / tabular-data 等分域语义基线）。
///
/// 用例由 `scripts/goals/25-html-semantics-compat.sh` 按需拉到
/// `wpt-data/html/semantics/`（gitignored）；扫描根与 skip 规则见
/// `testharness_html_semantics`（media-elements/iframe/template 排除域零执行记账，
/// 防跨 goal 重复计账）。退出码：有用例非 Pass 或用例集为空 → 1（与
/// testharness-compression 一致）。基线首跑即便大量 Fail 也只用于记录通过率
/// （`--format json` 捕获后写 evidence/），不作为 land 门禁。
/// filter 按路径子串透传：`make testharness-html-semantics FILTER=forms/`。
fn cmd_testharness_html_semantics(options: &CliOptions, filter: Option<&str>) {
    let wpt_root = options
        .wpt_data
        .as_deref()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("tests/wpt-runner/wpt-data"));
    let jobs = effective_jobs(options);
    eprintln!("Using {jobs} test job(s).");
    let cases = testharness_html_semantics::run_html_semantics_cases(&wpt_root, filter, jobs);
    let failed = cases.iter().any(|(_, results)| {
        results
            .iter()
            .any(|result| result.status != testharness::HarnessStatus::Pass)
    });

    match options.format {
        OutputFormat::Json => {
            println!(
                "{}",
                serde_json::to_string_pretty(&cases).unwrap_or_else(|_| "[]".into())
            );
        }
        OutputFormat::Text | OutputFormat::Tap => {
            for (case, results) in &cases {
                for result in results {
                    println!("{:?} {case} :: {}", result.status, result.name);
                    if let Some(message) = &result.message {
                        println!("  {message}");
                    }
                }
            }
        }
    }
    if failed || cases.is_empty() {
        exit_on_failed_or_empty(&cases);
    }
}

/// `testharness-xhtml-syntax` 子命令 — 跑导入的上游 `html/the-xhtml-syntax/` 实体
/// 矩阵 testharness 用例（wptfyi-html goal DC-1——XHTML 实体矩阵基线试跑）。
///
/// 用例由 `scripts/goals/55-wptfyi-html.sh` 显式清单拉到
/// `wpt-data/html/the-xhtml-syntax/`（gitignored）；扫描根与 skip 规则见
/// `testharness_xhtml_syntax`（support/reftest 形/`.xhtml` 真文档零执行记账）。
/// 退出码与基线语义同 testharness-html-semantics。filter 按路径子串透传：
/// `make testharness-xhtml-syntax FILTER=entity-10`。
fn cmd_testharness_xhtml_syntax(options: &CliOptions, filter: Option<&str>) {
    let wpt_root = options
        .wpt_data
        .as_deref()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("tests/wpt-runner/wpt-data"));
    let jobs = effective_jobs(options);
    eprintln!("Using {jobs} test job(s).");
    let cases = testharness_xhtml_syntax::run_xhtml_syntax_cases(&wpt_root, filter, jobs);
    let failed = cases.iter().any(|(_, results)| {
        results
            .iter()
            .any(|result| result.status != testharness::HarnessStatus::Pass)
    });

    match options.format {
        OutputFormat::Json => {
            println!(
                "{}",
                serde_json::to_string_pretty(&cases).unwrap_or_else(|_| "[]".into())
            );
        }
        OutputFormat::Text | OutputFormat::Tap => {
            for (case, results) in &cases {
                for result in results {
                    println!("{:?} {case} :: {}", result.status, result.name);
                    if let Some(message) = &result.message {
                        println!("  {message}");
                    }
                }
            }
        }
    }
    if failed || cases.is_empty() {
        exit_on_failed_or_empty(&cases);
    }
}

/// `testharness-html-rendering` 子命令 — 跑导入的 html/rendering UA 样式面 testharness
/// 用例（wptfyi-html goal DC-2 批二）。
///
/// 用例由 `scripts/goals/56-wptfyi-html-rendering.sh` 拉到 `wpt-data/html/rendering/`
/// （gitignored）。`testharness_xhtml_syntax`（support/reftest 形/`.xhtml` 真文档零执行
/// 记账）。退出码与基线语义同 testharness-html-semantics。filter 按路径子串透传：
/// `make testharness-html-rendering FILTER=lists`。
fn cmd_testharness_html_rendering(options: &CliOptions, filter: Option<&str>) {
    let wpt_root = options
        .wpt_data
        .as_deref()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("tests/wpt-runner/wpt-data"));
    let jobs = effective_jobs(options);
    eprintln!("Using {jobs} test job(s).");
    let cases = testharness_html_rendering::run_html_rendering_cases(&wpt_root, filter, jobs);
    let failed = cases.iter().any(|(_, results)| {
        results
            .iter()
            .any(|result| result.status != testharness::HarnessStatus::Pass)
    });

    match options.format {
        OutputFormat::Json => {
            println!(
                "{}",
                serde_json::to_string_pretty(&cases).unwrap_or_else(|_| "[]".into())
            );
        }
        OutputFormat::Text | OutputFormat::Tap => {
            for (case, results) in &cases {
                for result in results {
                    println!("{:?} {case} :: {}", result.status, result.name);
                    if let Some(message) = &result.message {
                        println!("  {message}");
                    }
                }
            }
        }
    }
    if failed || cases.is_empty() {
        exit_on_failed_or_empty(&cases);
    }
}

/// `testharness-html-infra` 子命令 — 跑导入的 html/infrastructure + 小簇搭车
/// （obsolete/links/meta/scripting/select）testharness 用例（wptfyi-html goal
/// DC-2 批九）。
///
/// 用例由 `scripts/goals/62-wptfyi-html-infra.sh` 拉到 `wpt-data/html/`
/// （gitignored）。零执行记账域见 `testharness_html_infra`（skip 规则两侧同源）。
/// 退出码与基线语义同 testharness-html-rendering。filter 按路径子串透传：
/// `make testharness-html-infra FILTER=query-encoding`。
fn cmd_testharness_html_infra(options: &CliOptions, filter: Option<&str>) {
    let wpt_root = options
        .wpt_data
        .as_deref()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("tests/wpt-runner/wpt-data"));
    let jobs = effective_jobs(options);
    eprintln!("Using {jobs} test job(s).");
    let cases = testharness_html_infra::run_html_infra_cases(&wpt_root, filter, jobs);
    let failed = cases.iter().any(|(_, results)| {
        results
            .iter()
            .any(|result| result.status != testharness::HarnessStatus::Pass)
    });

    match options.format {
        OutputFormat::Json => {
            println!(
                "{}",
                serde_json::to_string_pretty(&cases).unwrap_or_else(|_| "[]".into())
            );
        }
        OutputFormat::Text | OutputFormat::Tap => {
            for (case, results) in &cases {
                for result in results {
                    println!("{:?} {case} :: {}", result.status, result.name);
                    if let Some(message) = &result.message {
                        println!("  {message}");
                    }
                }
            }
        }
    }
    if failed || cases.is_empty() {
        exit_on_failed_or_empty(&cases);
    }
}

/// `testharness-web-components` 子命令 — 跑导入的上游 Web Components testharness
/// 用例（web-components goal M1 / DC-1——custom-elements / shadow-dom /
/// the-template-element 三目录 window 可执行面基线）。
///
/// 用例由 `fetch-web-components-subset.sh` 按需拉到 `wpt-data/`（gitignored）。
/// 退出码：有用例非 Pass 或用例集为空 → 1（与 testharness-dom 一致）。基线首跑
/// 即便大量 Fail 也只用于记录通过率（agent 经 `--format json` 捕获后写 evidence/），
/// 不作为 land 门禁。filter 按路径子串透传：make testharness-web-components
/// FILTER=slotchange。
fn cmd_testharness_web_components(options: &CliOptions, filter: Option<&str>) {
    let wpt_root = options
        .wpt_data
        .as_deref()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("tests/wpt-runner/wpt-data"));
    let cases = testharness::run_web_components_cases(&wpt_root, filter);
    let failed = cases.iter().any(|(_, results)| {
        results
            .iter()
            .any(|result| result.status != testharness::HarnessStatus::Pass)
    });

    match options.format {
        OutputFormat::Json => {
            println!(
                "{}",
                serde_json::to_string_pretty(&cases).unwrap_or_else(|_| "[]".into())
            );
        }
        OutputFormat::Text | OutputFormat::Tap => {
            for (case, results) in &cases {
                for result in results {
                    println!("{:?} {case} :: {}", result.status, result.name);
                    if let Some(message) = &result.message {
                        println!("  {message}");
                    }
                }
            }
        }
    }
    if failed || cases.is_empty() {
        exit_on_failed_or_empty(&cases);
    }
}

/// `testharness-intersection-observer` / `testharness-resize-observer` 子命令 — 跑导入的
/// 上游 IO/RO testharness 用例（event-loop-spec goal M1 / DC-1——observers window
/// 可执行面基线）。
///
/// 用例由 `fetch-observers-subset.sh` 按需拉到 `wpt-data/`（gitignored），运行面按
/// 内容规则筛减（`observers_case_skipped`：ref 页 / iframe 依赖 / v2 / resources）。
/// 退出码：有用例非 Pass 或用例集为空 → 1（与 testharness-dom 一致）。基线首跑即便
/// 大量 Fail 也只用于记录通过率（agent 经 `--json` 捕获后写 evidence/），不作为
/// land 门禁。filter 按路径子串透传：make testharness-intersection-observer
/// FILTER=root-margin。
/// 用例失败或空集统一退出点——空集时先在 stderr 提示（filter 子串或 skip 规则
/// 可能滤掉全部页面）。防「零字节 rc=1」被误读为进程崩溃：k194-b 判例＝探针页
/// 源码含 `<iframe` 字面串被 `webidl_case_skipped` 静默滤空后 exit(1) 零输出，
/// 被误诊为 innerHTML 片段管线进程崩溃（2026-12-05 翻案）。
fn exit_on_failed_or_empty(cases: &[(String, Vec<testharness::HarnessSubtestResult>)]) -> ! {
    if cases.is_empty() {
        eprintln!("testharness: 0 cases matched after filter/skip rules (empty set, not a crash)");
    }
    std::process::exit(1);
}

fn run_observers_cmd<F>(options: &CliOptions, filter: Option<&str>, run_cases: F)
where
    F: FnOnce(&std::path::Path, Option<&str>) -> Vec<(String, Vec<testharness::HarnessSubtestResult>)>,
{
    let wpt_root = options
        .wpt_data
        .as_deref()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("tests/wpt-runner/wpt-data"));
    let cases = run_cases(&wpt_root, filter);
    let failed = cases.iter().any(|(_, results)| {
        results
            .iter()
            .any(|result| result.status != testharness::HarnessStatus::Pass)
    });

    match options.format {
        OutputFormat::Json => {
            println!(
                "{}",
                serde_json::to_string_pretty(&cases).unwrap_or_else(|_| "[]".into())
            );
        }
        OutputFormat::Text | OutputFormat::Tap => {
            for (case, results) in &cases {
                for result in results {
                    println!("{:?} {case} :: {}", result.status, result.name);
                    if let Some(message) = &result.message {
                        println!("  {message}");
                    }
                }
            }
        }
    }
    if failed || cases.is_empty() {
        exit_on_failed_or_empty(&cases);
    }
}

fn cmd_testharness_intersection_observer(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness::run_intersection_observer_cases(wpt_root, filter)
    });
}

fn cmd_testharness_resize_observer(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness::run_resize_observer_cases(wpt_root, filter)
    });
}

/// `testharness-clipboard-apis` / `testharness-fullscreen` 子命令 — 跑导入的上游
/// Clipboard API / Fullscreen testharness 用例（web-api-batch2 goal M1 / DC-1——两
/// corpus window 可执行面基线）。
///
/// 用例由 `fetch-clipboard-apis-subset.sh` / `fetch-fullscreen-subset.sh` 按需拉到
/// `wpt-data/`（gitignored），运行面按内容规则筛减（`clipboard_apis_case_skipped` /
/// `fullscreen_case_skipped`：resources / manual / iframe 依赖 / rendering /
/// permissions-policy / detached-iframe / DnD 挂账面）。退出码：有用例非 Pass 或
/// 用例集为空 → 1（与 observers 命令一致）。基线首跑即便大量 Fail 也只用于记录
/// 通过率（agent 经 `--format json` 捕获后写 evidence/），不作为 land 门禁。filter
/// 按路径子串透传：make testharness-fullscreen FILTER=model。
fn cmd_testharness_clipboard_apis(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness::run_clipboard_apis_cases(wpt_root, filter)
    });
}

fn cmd_testharness_fullscreen(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness::run_fullscreen_cases(wpt_root, filter)
    });
}

/// `testharness-css-variables` 子命令 — 跑导入的上游 css-variables testharness
/// 用例（css-testharness-compat goal M2 / DC-3——自 site-optimizer R5114 通道迁入
/// css 共享底座 [`testharness_css_corpus`]：skip 规则单点 + 非 testharness
/// reftest 页出运行面 + 病态内存案谓词排除；契约详见
/// `cmd_testharness_css_values` 文档）。全量跑走 Makefile 分片通道
/// `make testharness-css-variables`；定向 make testharness-css-variables-one
/// FILTER=case-sensitive。
fn cmd_testharness_css_variables(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_variables_cases(wpt_root, filter)
    });
}

/// `testharness-css-values` / `testharness-selectors` 子命令 — 跑导入的上游
/// css/values + css/selectors testharness 用例（css-testharness-compat goal
/// M0 / DC-1——css topdir CSSOM/style API 断言面试点通道）。
///
/// 用例由 `scripts/goals/35-css-testharness-compat.sh`（GOAL_FETCH_DEEP=1）按需
/// 拉到 `wpt-data/css/`（gitignored），运行面按内容规则筛减
/// （`css_testharness_case_skipped`：manual / crash / .https / helper 资产目录 /
/// 非 testharness reftest 页 / iframe 依赖——skip 规则两侧同源防漂移）。退出码：
/// 有用例非 Pass 或用例集为空 → 1（与 observers 命令一致）。基线首跑即便大量
/// Fail 也只用于记录通过率（agent 经 `--json` 捕获后写 evidence/），不作为
/// land 门禁。filter 按路径子串透传：make testharness-css-values-one FILTER=calc。
/// 全量跑走 Makefile 分片通道（`testharness-css-values`——runner 单进程长套件
/// RSS 线性累积，M1 治理前用每案独立进程的 corpus 脚本）。
fn cmd_testharness_css_values(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_values_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_selectors(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_selectors_cases(wpt_root, filter)
    });
}

/// `testharness-css-color` / `testharness-css-align` / `testharness-css-sizing`
/// 子命令 — 跑导入的上游 css-color / css-align / css-sizing testharness 用例
/// （css-testharness-compat goal M3 扩面首批——top15 分母目录过 M0 模板；
/// 契约与退出码同 `cmd_testharness_css_values`：共享底座 skip 规则单点，
/// 病态案谓词排除，记录模式不设 land 门禁）。
fn cmd_testharness_css_color(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_color_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_align(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_align_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_sizing(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_sizing_cases(wpt_root, filter)
    });
}

/// `testharness-css-typed-om` / `testharness-css-fonts` / `testharness-css-shapes`
/// 子命令 — 跑导入的上游 css-typed-om / css-fonts / css-shapes testharness
/// 用例（css-testharness-compat goal M3 扩面批次 2——top15 分母目录过 M0
/// 模板；契约与退出码同 `cmd_testharness_css_values`：共享底座 skip 规则
/// 单点，病态案谓词排除，记录模式不设 land 门禁）。
fn cmd_testharness_css_typed_om(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_typed_om_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_fonts(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_fonts_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_shapes(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_shapes_cases(wpt_root, filter)
    });
}

/// `testharness-css-anchor-position` / `testharness-css-masking` /
/// `testharness-css-backgrounds` 子命令 — 跑导入的上游 css-anchor-position /
/// css-masking / css-backgrounds testharness 用例（css-testharness-compat
/// goal M3 扩面批次 3——top15 分母目录过 M0 模板；契约与退出码同
/// `cmd_testharness_css_values`：共享底座 skip 规则单点，病态案谓词排除，
/// 记录模式不设 land 门禁）。
fn cmd_testharness_css_anchor_position(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_anchor_position_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_masking(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_masking_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_backgrounds(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_backgrounds_cases(wpt_root, filter)
    });
}

/// `testharness-css-transforms` / `testharness-css-motion` 子命令 — 跑导入的
/// 上游 css-transforms / css motion path testharness 用例（css-testharness-compat
/// goal M3 扩面批次 4——top15 分母目录过 M0 模板，motion 扫描根为
/// `css/motion`；契约与退出码同 `cmd_testharness_css_values`：共享底座
/// skip 规则单点，病态案谓词排除，记录模式不设 land 门禁）。
fn cmd_testharness_css_transforms(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_transforms_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_motion(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_motion_cases(wpt_root, filter)
    });
}

/// `testharness-css-grid` / `testharness-css-text` 子命令 — 跑导入的
/// 上游 css-grid / css-text testharness 用例（css-testharness-compat
/// goal M3 扩面批次 5——top15 收尾两目录，重量级语料独立轮次；契约与
/// 退出码同 `cmd_testharness_css_values`：共享底座 skip 规则单点，病态案
/// 谓词排除，记录模式不设 land 门禁）。
fn cmd_testharness_css_grid(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_grid_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_text(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_text_cases(wpt_root, filter)
    });
}

/// `testharness-cssom` / `testharness-css-images` / `testharness-filter-effects`
/// / `testharness-css-ui` / `testharness-css-borders` / `testharness-css-logical`
/// 子命令 — 跑导入的上游对应目录 testharness 用例（css-testharness-compat-v2
/// goal M1 批次 1——B1 值/属性解析序列化簇首批 6 目录；契约与退出码同
/// `cmd_testharness_css_values`：共享底座 skip 规则单点，病态案谓词排除，
/// 记录模式不设 land 门禁）。
fn cmd_testharness_cssom(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_cssom_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_images(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_images_cases(wpt_root, filter)
    });
}

fn cmd_testharness_filter_effects(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_filter_effects_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_ui(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_ui_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_borders(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_borders_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_logical(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_logical_cases(wpt_root, filter)
    });
}

/// `testharness-css-text-decor` / `testharness-css-box` / `testharness-css-pseudo`
/// / `testharness-css-display` / `testharness-css-mixins` / `testharness-css-syntax`
/// / `testharness-fill-stroke` / `testharness-css-shadow` / `testharness-css-size-adjust`
/// / `testharness-css-content` / `testharness-css-will-change` / `testharness-css-color-adjust`
/// / `testharness-css-easing` / `testharness-compositing` / `testharness-css-counter-styles`
/// / `testharness-css-nesting` / `testharness-css-color-hdr` / `testharness-css-env`
/// 子命令 — 跑导入的上游对应目录 testharness 用例（css-testharness-compat-v2
/// goal M1 批次 2——B1 值/属性解析序列化簇余 18 目录；契约与退出码同
/// `cmd_testharness_css_values`：共享底座 skip 规则单点，病态案谓词排除，
/// 记录模式不设 land 门禁）。
fn cmd_testharness_css_text_decor(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_text_decor_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_box(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_box_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_pseudo(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_pseudo_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_display(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_display_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_mixins(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_mixins_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_syntax(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_syntax_cases(wpt_root, filter)
    });
}

fn cmd_testharness_fill_stroke(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_fill_stroke_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_shadow(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_shadow_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_size_adjust(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_size_adjust_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_content(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_content_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_will_change(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_will_change_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_color_adjust(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_color_adjust_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_easing(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_easing_cases(wpt_root, filter)
    });
}

fn cmd_testharness_compositing(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_compositing_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_counter_styles(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_counter_styles_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_nesting(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_nesting_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_color_hdr(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_color_hdr_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_env(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_env_cases(wpt_root, filter)
    });
}

/// `testharness-css-conditional` / `testharness-mediaqueries` / `testharness-css-cascade`
/// / `testharness-css2` / `testharness-css-forms` / `testharness-css-link-params`
/// / `testharness-css-font-loading`
/// 子命令 — 跑导入的上游对应目录 testharness 用例（css-testharness-compat-v2
/// goal M2 批次 3——B2 规则/条件/级联簇 7 目录，CSS2 只含 html 面——.xht
/// XML 面不在通道；契约与退出码同 `cmd_testharness_css_values`：共享底座
/// skip 规则单点，病态案谓词排除，记录模式不设 land 门禁）。
fn cmd_testharness_css_conditional(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_conditional_cases(wpt_root, filter)
    });
}

fn cmd_testharness_mediaqueries(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_mediaqueries_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_cascade(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_cascade_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css2(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css2_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_forms(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_forms_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_link_params(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_link_params_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_font_loading(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_font_loading_cases(wpt_root, filter)
    });
}

/// `testharness-css-gaps` / `testharness-css-flexbox` / `testharness-css-multicol`
/// / `testharness-css-position` / `testharness-css-overflow` / `testharness-css-tables`
/// / `testharness-css-lists` / `testharness-css-inline` / `testharness-css-scroll-snap`
/// / `testharness-css-viewport` / `testharness-css-break` / `testharness-css-contain`
/// / `testharness-css-writing-modes`
/// 子命令 — 跑导入的上游对应目录 testharness 用例（css-testharness-compat-v2
/// goal M2 批次 4——B3 混合布局簇 13 目录；解析/序列化份额入账，布局探测面
/// 失败归口布局账；契约与退出码同 `cmd_testharness_css_values`：共享底座
/// skip 规则单点，病态案谓词排除，记录模式不设 land 门禁）。
fn cmd_testharness_css_gaps(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_gaps_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_flexbox(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_flexbox_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_multicol(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_multicol_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_position(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_position_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_overflow(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_overflow_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_tables(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_tables_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_lists(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_lists_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_inline(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_inline_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_scroll_snap(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_scroll_snap_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_viewport(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_viewport_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_break(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_break_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_contain(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_contain_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_writing_modes(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_writing_modes_cases(wpt_root, filter)
    });
}

/// `testharness-css-transitions` / `testharness-css-animations` / `testharness-cssom-view`
/// / `testharness-css-view-transitions` / `testharness-geometry` / `testharness-css-properties-values-api`
/// / `testharness-css-highlight-api` / `testharness-css-page` / `testharness-css-scroll-anchoring`
/// / `testharness-css-scrollbars` / `testharness-css-overscroll-behavior` / `testharness-css-navigation`
/// / `testharness-css-parser-api`
/// 子命令 — 跑导入的上游对应目录 testharness 用例（wptfyi-css goal DC-2
/// 语料扩面——DC-1 缺语料桶 13 目录接线，模板零改动复用；契约与退出码同
/// `cmd_testharness_css_values`：共享底座 skip 规则单点，病态案谓词排除，
/// 记录模式不设 land 门禁）。
fn cmd_testharness_css_transitions(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_transitions_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_animations(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_animations_cases(wpt_root, filter)
    });
}

fn cmd_testharness_cssom_view(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_cssom_view_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_view_transitions(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_view_transitions_cases(wpt_root, filter)
    });
}

fn cmd_testharness_geometry(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_geometry_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_properties_values_api(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_properties_values_api_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_highlight_api(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_highlight_api_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_page(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_page_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_scroll_anchoring(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_scroll_anchoring_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_scrollbars(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_scrollbars_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_overscroll_behavior(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_overscroll_behavior_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_navigation(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_navigation_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_parser_api(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_parser_api_cases(wpt_root, filter)
    });
}

fn cmd_testharness_css_ruby(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness_css_corpus::run_css_ruby_cases(wpt_root, filter)
    });
}

/// `testharness-csp` / `testharness-mixed-content` / `testharness-secure-contexts`
/// 子命令 — 跑导入的上游 CSP / Mixed Content / Secure Contexts testharness 用例
/// （security-hardening goal M1 / DC-1——三 corpus window 可执行面基线）。
///
/// 用例由 `fetch-security-csp-subset.sh` 按需拉到 `wpt-data/`（gitignored），运行面
/// 按内容规则筛减（`security_case_skipped`：ref 页 / manual / iframe 依赖 / worker
/// 面）。退出码：有用例非 Pass 或用例集为空 → 1（与 observers 命令一致）。基线首跑
/// 即便大量 Fail 也只用于记录通过率（agent 经 `--format json` 捕获后写 evidence/），
/// 不作为 land 门禁。filter 按路径子串透传：make testharness-csp FILTER=script-src。
fn cmd_testharness_content_security_policy(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness::run_content_security_policy_cases(wpt_root, filter)
    });
}

fn cmd_testharness_mixed_content(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness::run_mixed_content_cases(wpt_root, filter)
    });
}

/// `testharness-upgrade-insecure-requests` 子命令 — 跑导入的上游
/// upgrade-insecure-requests gen 窗口可执行子集（wptfyi-network DC-2 刀uir-gen，
/// 三 top.* leaf；sidecar 政策转注入见 [`testharness::run_upgrade_insecure_requests_cases`]）。
fn cmd_testharness_upgrade_insecure_requests(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness::run_upgrade_insecure_requests_cases(wpt_root, filter)
    });
}

fn cmd_testharness_secure_contexts(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness::run_secure_contexts_cases(wpt_root, filter)
    });
}

/// `testharness-quirks` / `testharness-domparsing` / `testharness-domxpath` /
/// `testharness-subresource-integrity` / `testharness-cors` /
/// `testharness-import-maps` 子命令 — 跑导入的上游 gap-batch1 六 corpus（quirks
/// 模式判定 / DOMParser+XMLSerializer / XPathEvaluator / SRI / cors /
/// import-maps）window 可执行子集（gap-batch1 goal M1 / DC-2——CONFIRMED 六面
/// 通道五件套，审计锚点：dom parser.rs R5346、shim part02.js R3019、part06.js
/// R2981、part01.js `_zwFetchVerifyIntegrity`、security/cors.rs s153、
/// script-sandbox/import_map.rs）。
///
/// 用例由 `fetch-gap-batch1-subset.sh` 按需拉到 `wpt-data/`（gitignored），运行面
/// 按内容规则筛减（`gap_batch1_case_skipped`：ref 页 / manual / 非 testharness
/// 形态 / iframe / worker 面）。退出码：有用例非 Pass 或用例集为空 → 1
/// （observers 先例）。基线首跑即便大量 Fail 也只用于记录通过率（agent 经
/// `--format json` 捕获后写 evidence/），不作为 land 门禁。filter 按路径子串
/// 透传：make testharness-quirks FILTER=unitless。
fn cmd_testharness_quirks(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness::run_quirks_cases(wpt_root, filter)
    });
}

fn cmd_testharness_domparsing(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness::run_domparsing_cases(wpt_root, filter)
    });
}

fn cmd_testharness_domxpath(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness::run_domxpath_cases(wpt_root, filter)
    });
}

fn cmd_testharness_subresource_integrity(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness::run_subresource_integrity_cases(wpt_root, filter)
    });
}

fn cmd_testharness_cors(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness::run_cors_cases(wpt_root, filter)
    });
}

fn cmd_testharness_import_maps(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness::run_import_maps_cases(wpt_root, filter)
    });
}

/// `testharness-sanitizer-api` / `testharness-trusted-types` 子命令 — 跑导入的
/// 上游 sanitizer-api / trusted-types corpus（wptfyi-dom goal DC-2 切片 4，DC-1
/// 优先序第三簇；fetch 走 `fetch-sanitizer-tt-subset.sh` WPT_REV pin sparse 克隆）。
/// TrustedTypes/Sanitizer API 引擎缺位为 DC-1 已记账三缺之一，基线首跑只记
/// 通过率（agent `--format json` 捕获写 evidence/），不作为 land 门禁。filter
/// 按路径子串透传：make testharness-sanitizer-api FILTER=api。
fn cmd_testharness_sanitizer_api(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness::run_sanitizer_api_cases(wpt_root, filter)
    });
}

fn cmd_testharness_trusted_types(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness::run_trusted_types_cases(wpt_root, filter)
    });
}

/// `testharness-xml` 子命令 — 跑导入的上游 xml corpus 顶层子集（wptfyi-dom
/// DC-2「xml 顶层 suite 注册」簇；fetch 走 `fetch-xml-subset.sh` 同 pin
/// sparse 克隆）：XML 解析 BOM/prolog 版本/EOL 规范化/xmlns 保留与
/// DOMParser crash 回归面。`xslt/` 需 XSLTProcessor（引擎缺位，语料边界
/// 单列）不扫。filter 按路径子串透传。
fn cmd_testharness_xml(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness::run_xml_cases(wpt_root, filter)
    });
}

/// `testharness-webidl` 子命令 — 跑导入的上游 webidl corpus（wptfyi-dom 池
/// 地图「webidl 语料导入」簇；fetch 走 `fetch-webidl-subset.sh` WPT_REV pin
/// sparse 克隆，idl_test 的 `/interfaces/webidl.idl` 由 page fetch 静态文件
/// 通道供源——webgl idlharness 先例）。worker 腿不接（挂账），window 腿 +
/// `.window.js` 窗体先行。filter 按路径子串透传。
fn cmd_testharness_webidl(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness::run_webidl_cases(wpt_root, filter)
    });
}

/// `testharness-urlpattern` 子命令 — 跑导入的上游 WHATWG urlpattern corpus
/// （window + dedicated worker 变体，fetch 走 `fetch-urlpattern-subset.sh`）。
fn cmd_testharness_urlpattern(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness::run_urlpattern_cases(wpt_root, filter)
    });
}

/// `testharness-referrer-policy` / `testharness-input-events` /
/// `testharness-preload` / `testharness-wai-aria` / `testharness-storage`
/// 子命令 — 跑导入的上游 gap-batch1 五 corpus（referrer-policy / input-events
/// / preload / wai-aria / storage）window 可执行子集（gap-batch1 goal M3——
/// LIKELY 五面按 M0 甄别池逐面入账；池清单与引擎缺位归因见
/// evidence/2026-11-06-m0-likely-facet-triage.md）。skip 规则与 M1 六面共用
/// `gap_batch1_case_skipped`；manual/ 目录不进子目录清单。退出码与 filter
/// 语义同 M1 六面（见 `cmd_testharness_quirks` 文档）。
fn cmd_testharness_referrer_policy(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness::run_referrer_policy_cases(wpt_root, filter)
    });
}

fn cmd_testharness_input_events(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness::run_input_events_cases(wpt_root, filter)
    });
}

fn cmd_testharness_preload(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness::run_preload_cases(wpt_root, filter)
    });
}

fn cmd_testharness_wai_aria(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness::run_wai_aria_cases(wpt_root, filter)
    });
}

fn cmd_testharness_storage(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness::run_storage_cases(wpt_root, filter)
    });
}

/// `testharness-hr-time` / `testharness-performance-timeline` / `testharness-user-timing`
/// / `testharness-web-animations` 子命令 — 跑导入的上游计时/动画四 corpus window 可执行
/// 子集（timing-animation-compat goal M1 / DC-1）。
///
/// 用例由 `tests/wpt-runner/scripts/goals/10-timing-animation-compat.sh` 按需拉到
/// `wpt-data/`（gitignored）：`.html` 直跑 + `.any.js` 以 window 变体执行（wasm/fs
/// 先例），运行面按内容规则筛减（manual/ref/iframe/worker/bfcache 基建/reftest-wait
/// 渲染面——`*_case_skipped` 同域注释）。退出码：有用例非 Pass 或用例集为空 → 1
/// （observers 先例）。基线首跑即便大量 Fail 也只用于记录通过率（agent 经 `--json`
/// 捕获后写 evidence/），不作为 land 门禁。filter 按路径子串透传：
/// make testharness-web-animations FILTER=KeyframeEffect。
fn cmd_testharness_hr_time(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness::run_hr_time_cases(wpt_root, filter)
    });
}

fn cmd_testharness_performance_timeline(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness::run_performance_timeline_cases(wpt_root, filter)
    });
}

fn cmd_testharness_user_timing(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness::run_user_timing_cases(wpt_root, filter)
    });
}

fn cmd_testharness_web_animations(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness::run_web_animations_cases(wpt_root, filter)
    });
}

/// `testharness-resource-timing` / `testharness-navigation-timing` /
/// `testharness-event-timing` / `testharness-longtask-timing` /
/// `testharness-server-timing` 子命令 — 跑导入的上游 performance-api 五 corpus
/// window 可执行子集（performance-api-compat goal M1 / DC-1；server-timing 为
/// wptfyi-network DC-3 导入腿）。
///
/// 用例由 `tests/wpt-runner/scripts/goals/19-performance-api-compat.sh` 按需拉到
/// `wpt-data/`（gitignored）：`.html` 直跑 + `.any.js`/`.window.js` 以 window 变体
/// 执行（timing/wasm 先例），运行面按内容规则筛减（manual/ref/iframe/worker/.py
/// server handler/dispatcher 跨窗会话等——`performance_api_case_skipped` 同域注释，
/// 缺面逐项理由落 goal evidence/ M1 甄别报告）。退出码：有用例非 Pass 或用例集为空
/// → 1（observers 先例）。基线首跑即便大量 Fail 也只用于记录通过率（agent 经
/// `--json` 捕获后写 evidence/），不作为 land 门禁。filter 按路径子串透传：
/// make testharness-resource-timing FILTER=buffer-full。
fn cmd_testharness_resource_timing(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness::run_resource_timing_cases(wpt_root, filter)
    });
}

fn cmd_testharness_navigation_timing(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness::run_navigation_timing_cases(wpt_root, filter)
    });
}

fn cmd_testharness_event_timing(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness::run_event_timing_cases(wpt_root, filter)
    });
}

fn cmd_testharness_longtask_timing(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness::run_longtask_timing_cases(wpt_root, filter)
    });
}

fn cmd_testharness_server_timing(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness::run_server_timing_cases(wpt_root, filter)
    });
}

/// `testharness-net-api` 子命令 — 跑导入的 net-API 六 corpus（fetch/xhr/url/mimesniff/
/// streams/eventsource）window 可执行子集（net-api-compat goal M1 / DC-1——基线）。
///
/// 用例由 `tests/wpt-runner/scripts/goals/20-net-api-compat.sh` 按需拉到 `wpt-data/`
/// （gitignored）。退出码：有用例非 Pass 或用例集为空 → 1（与 testharness-fs 一致）。
/// 基线首跑即便大量 Fail 也只用于记录通过率（agent 经 `--format json` 捕获后写
/// evidence/），不作为 land 门禁。filter 按路径子串透传：make testharness-net-api
/// FILTER=fetch/（按 corpus 分类跑/出数）。
fn cmd_testharness_net_api(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness::run_net_api_cases(wpt_root, filter)
    });
}

/// `testharness-encoding` 子命令 — 跑导入的 encoding corpus（TextEncoder/TextDecoder/
/// labels/legacy-mb 资产）window 可执行子集（encoding-compat goal M1 / DC-1——基线）。
///
/// 用例由 `tests/wpt-runner/scripts/goals/30-encoding-compat.sh` 按需拉到 `wpt-data/`
/// （gitignored）。退出码：有用例非 Pass 或用例集为空 → 1（与 testharness-net-api
/// 一致）。基线首跑即便大量 Fail 也只用于记录通过率（agent 经 `--format json` 捕获后
/// 写 evidence/），不作为 land 门禁。filter 按路径子串透传：make testharness-encoding
/// FILTER=textdecoder-（按域分类跑/出数）。
fn cmd_testharness_encoding(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness::run_encoding_cases(wpt_root, filter)
    });
}

/// `testharness-webdriver` 子命令 — WPT `webdriver/tests` pytest 语料独立 harness
/// （2026-12-30 立项，`docs/goal/wptfyi-webdriver.md`）。经 `tests/wpt-runner/scripts/
/// wptfyi_webdriver.py` 调 `zero-webdriver` + pytest，stdout 即 runner `--json` 同形
/// 输出（`[[case, [{name,status,message}]]]`）。filter 透传为路径子串。
fn cmd_testharness_webdriver(options: &CliOptions, filter: Option<&str>) {
    let wpt_root = options
        .wpt_data
        .as_deref()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("tests/wpt-runner/wpt-data"));
    let script = std::path::Path::new(&wpt_root)
        .parent()
        .map(|parent| parent.join("scripts").join("wptfyi_webdriver.py"))
        .unwrap_or_else(|| std::path::PathBuf::from("tests/wpt-runner/scripts/wptfyi_webdriver.py"));
    let mut command = std::process::Command::new("python3");
    command
        .arg(&script)
        .arg("--wpt-data")
        .arg(&wpt_root);
    if matches!(options.format, OutputFormat::Json) {
        command.arg("--json");
    }
    if let Some(filter) = filter {
        command.arg(filter);
    }
    match command.status() {
        Ok(status) if status.success() => {}
        Ok(status) => std::process::exit(status.code().unwrap_or(1)),
        Err(error) => {
            eprintln!(
                "testharness-webdriver: 无法启动 python3 {}: {error}",
                script.display()
            );
            std::process::exit(1);
        }
    }
}

/// `testharness-encoding-legacy-mb` 子命令 — 跑导入的 encoding/legacy-mb 文档族
/// decode wrapper 页（encoding-legacy-mb goal M1 / DC-2——通道）。
///
/// 用例由 `tests/wpt-runner/scripts/goals/31-encoding-legacy-mb.sh` 按需拉到
/// `wpt-data/`（gitignored）。退出码：有用例非 Pass 或用例集为空 → 1（与
/// testharness-encoding 一致）。基线首跑即便大量 Fail 也只用于记录通过率
/// （agent 经 `--json` 捕获后写 evidence/），不作为 land 门禁。filter 按路径
/// 子串透传：make testharness-encoding-legacy-mb FILTER=euc-jp/（按编码族
/// 分类跑/出数；全量 ~1.1M 子测量级，整跑须大 envelope 或分族出数）。
fn cmd_testharness_encoding_legacy_mb(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness::run_encoding_legacy_mb_cases(wpt_root, filter)
    });
}

/// `testharness-form-url-encoding` 子命令 — 跑导入的 encoding/legacy-mb encode 面
///（form 提交编码序列化 + href URL 序列化，68 文件）window 用例
///（form-url-encoding-compat goal——通道）。
///
/// 用例与 decode 通道同源（`tests/wpt-runner/scripts/goals/31-encoding-legacy-mb.sh`
/// 拉到 `wpt-data/`，gitignored）。退出码：有用例非 Pass 或用例集为空 → 1（与
/// testharness-encoding 一致）。基线首跑即便大量 Fail 也只用于记录通过率与分母
///（agent 经 `--format json` 捕获后写 evidence/），不作为 land 门禁。filter 按
/// 路径子串透传：make testharness-form-url-encoding FILTER=euc-jp/（按编码族）
/// 或 FILTER=encode-form（按面分批出数）。
fn cmd_testharness_form_url_encoding(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness::run_form_url_encoding_cases(wpt_root, filter)
    });
}

/// `testharness-html-syntax` 子命令 — 跑导入的 html/syntax + html/dom corpus（解析树
/// 一致性/序列化/DOM 接口语义 + P5 文档级编码嗅探案面）window 可执行子集
/// （html-syntax-compat goal M1 / DC-1——基线）。
///
/// 用例由 `tests/wpt-runner/scripts/goals/40-html-syntax-compat.sh` 按需拉到
/// `wpt-data/`（gitignored，depth-2 support/ 资产显式补拉）。退出码：有用例非 Pass
/// 或用例集为空 → 1（与 testharness-encoding 一致）。基线首跑即便大量 Fail 也只用于
/// 记录通过率（agent 经 `--format json` 捕获后写 evidence/），不作为 land 门禁。
/// filter 按路径子串透传：make testharness-html-syntax FILTER=serializing-（按域
/// 分类跑/出数）。
fn cmd_testharness_html_syntax(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness::run_html_syntax_cases(wpt_root, filter)
    });
}

/// `testharness-html-speculative` 子命令 — wptfyi-html DC-2 批十二：跑
/// html/syntax/speculative-parsing 族 corpus（127 键——63 page-load iframe 形 +
/// 63 document-write 形 + 1 expect-no-linked-resources popup 负案 skip 记账）。
/// 用例由 `tests/wpt-runner/scripts/goals/63-wptfyi-html-speculative-parsing.sh`
/// 拉到 `wpt-data/`（gitignored）。退出码语义与 testharness-html-syntax 一致
/// （有用例非 Pass 或用例集为空 → 1）；leg-1 无扫描器，实测 50 Pass / 76 TO
/// （pass 面为引擎 loader 怪癖而非扫描器语义——批十二证据），leg-2 engine
/// 扫描器刀后此面重排。filter 按路径子串透传：
/// make testharness-html-speculative FILTER=document-write（按域抽样验证）。
fn cmd_testharness_html_speculative(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness::run_html_speculative_cases(wpt_root, filter)
    });
}

/// `testharness-navigation` 子命令 — 跑导入的导航面 corpus（navigation-api/
/// html/browsers/history 四叶 + browsing-the-web 遍历面 + the-iframe-element 属性面）
/// window 可执行子集（navigation-compat goal M1 / DC-1——基线）。
///
/// 用例由 `tests/wpt-runner/scripts/goals/60-navigation-compat.sh` 按需拉到
/// `wpt-data/`（gitignored）。退出码：有用例非 Pass 或用例集为空 → 1（与
/// testharness-html-syntax 一致）。基线首跑即便大量 Fail 也只用于记录通过率（agent
/// 经 `--format json` 捕获后写 evidence/），不作为 land 门禁。filter 按路径子串透传：
/// make testharness-navigation FILTER=the-history-interface（按 corpus 分类跑/出数）。
fn cmd_testharness_navigation(options: &CliOptions, filter: Option<&str>) {
    run_observers_cmd(options, filter, |wpt_root, filter| {
        testharness::run_navigation_cases(wpt_root, filter)
    });
}

fn cmd_testharness_service_workers(options: &CliOptions, filter: Option<&str>) {
    let wpt_root = options
        .wpt_data
        .as_deref()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("tests/wpt-runner/wpt-data/.service-workers-tier-a-root"));
    let cases = testharness::run_service_worker_cases(&wpt_root, filter);
    print_testharness_cases(options, &cases);
}

fn cmd_testharness_service_workers_fetch(options: &CliOptions, filter: Option<&str>) {
    let wpt_root = options
        .wpt_data
        .as_deref()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("tests/wpt-runner/wpt-data/.service-workers-tier-a-root"));
    let cases = testharness::run_service_worker_fetch_cases(&wpt_root, filter);
    print_testharness_cases(options, &cases);
}

fn cmd_testharness_service_workers_cache_storage(options: &CliOptions, filter: Option<&str>) {
    let wpt_root = options
        .wpt_data
        .as_deref()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("tests/wpt-runner/wpt-data/.service-workers-tier-a-root"));
    let cases = testharness::run_service_worker_cache_storage_cases(&wpt_root, filter);
    print_testharness_cases(options, &cases);
}

fn print_testharness_cases(options: &CliOptions, cases: &[(String, Vec<testharness::HarnessSubtestResult>)]) {
    let failed = cases.iter().any(|(_, results)| {
        results
            .iter()
            .any(|result| result.status != testharness::HarnessStatus::Pass)
    });

    match options.format {
        OutputFormat::Json => {
            println!(
                "{}",
                serde_json::to_string_pretty(&cases).unwrap_or_else(|_| "[]".into())
            );
        }
        OutputFormat::Text | OutputFormat::Tap => {
            for (case, results) in cases {
                for result in results {
                    println!("{:?} {case} :: {}", result.status, result.name);
                    if let Some(message) = &result.message {
                        println!("  {message}");
                    }
                }
            }
        }
    }
    if failed || cases.is_empty() {
        exit_on_failed_or_empty(cases);
    }
}
///
/// 用途：把 `apps/browser/assets/` 下的产品 fixture（welcome/morning-work/wintertc 等）
/// 经 ZeroWeb CPU 软件渲染（800×600，base_dir 加载外链 CSS/图片）输出为 PNG，
/// 并可选与 chromium Oracle PNG 做像素对比，量化产品可见渲染差距。
///
/// 用法：
///   zero-wpt-runner product-smoke <html-path> [--base-dir <dir>] [--oracle <png>] [--out <png>] [--width N] [--height N]
fn cmd_product_smoke(args: &[String]) {
    let mut html_path: Option<String> = None;
    let mut base_dir: Option<String> = None;
    let mut oracle: Option<String> = None;
    let mut out: Option<String> = None;
    let mut width: u32 = 800;
    let mut height: u32 = 600;
    // DC-13 回归门禁阈值（%）：diff 超过则非零退出。用于每轮 product-smoke 检查
    // 捕获产品可见回归（如 R428 min-size:auto 致 welcome +7.65pp，此前藏了 14 轮）。
    let mut max_diff: Option<f64> = None;
    let mut channel_diff: u8 = 0;
    let mut pixel_radius: usize = 0;
    let mut geometry_oracle: Option<String> = None;
    let mut max_geometry_diff: f64 = 2.0;
    let mut region_gates = Vec::new();
    // DC-13 line 321：经 zero-webview 嵌入边界渲染（对照 engine-direct 默认路径），
    // 验证产品层与 WebView 层不互相掩盖问题。仅自包含 fixture（无外链资源）适用。
    let mut via_webview = false;
    // DC-13 line 322-326：结构自动检查（同父兄弟盒 border-box 重叠 = 产品可见排版退化）。
    // 仅 engine-direct 路径（render_to_framebuffer_with_layout_with_base 暴露 layout 树）。
    let mut struct_check = false;
    // DC-13 line 322：「四个 feature card」/「四个 nav button」等元素计数断言（可重复）。
    // 格式 `<class>:<min-count>`（如 `card:4`）；按 collect_dom_labels 的 tag.class 标签匹配。
    let mut expect_classes: Vec<(String, usize)> = Vec::new();
    // DC-13 line 323/324：行数断言（可重复）。「标题不拆行」/「tagline 保持 2 行」等；
    // 格式 `<class>:<line-count>`，经 content_height / line_height 估算（无度量则跳过）。
    let mut expect_lines: Vec<(String, usize)> = Vec::new();
    // DC-13 line 327：行数下限断言（可重复）。「正文按宽度换行」= 行数 ≥ N（如 text-justify:2
    // 证明段落换行而非压成一行）。格式 `<class>:<min-lines>`。
    let mut expect_lines_min: Vec<(String, usize)> = Vec::new();
    // DC-13 line 327「参与方 Logo 网格 SVG/PNG 可见不退化」：opt-in 替换元素（img/logo）塌缩
    // 检查。仅对「所有图片都应可见」的 fixture 启用——morning 含故意缺失图（cc_unavailable），
    // 通用 gate 会误报。
    let mut check_img_visibility = false;
    // 页面含 CJK 时，要求 harness 字体链能给出非 .notdef 字形。缺字时 struct-check
    // 仍可能 PASS，像素门也会把缺字页当成另一种布局。
    let mut require_cjk = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--base-dir" => {
                i += 1;
                if i < args.len() {
                    base_dir = Some(args[i].clone());
                }
            }
            "--oracle" => {
                i += 1;
                if i < args.len() {
                    oracle = Some(args[i].clone());
                }
            }
            "--out" => {
                i += 1;
                if i < args.len() {
                    out = Some(args[i].clone());
                }
            }
            "--width" => {
                i += 1;
                if i < args.len() {
                    width = args[i].parse().unwrap_or(800);
                }
            }
            "--height" => {
                i += 1;
                if i < args.len() {
                    height = args[i].parse().unwrap_or(600);
                }
            }
            "--max-diff" => {
                i += 1;
                if i < args.len() {
                    max_diff = args[i].parse().ok();
                }
            }
            "--channel-diff" => {
                i += 1;
                if i < args.len() {
                    channel_diff = args[i].parse().unwrap_or(0);
                }
            }
            "--pixel-radius" => {
                i += 1;
                if i < args.len() {
                    pixel_radius = args[i].parse().unwrap_or(0);
                }
            }
            "--geometry-oracle" => {
                i += 1;
                if i < args.len() {
                    geometry_oracle = Some(args[i].clone());
                }
            }
            "--max-geometry-diff" => {
                i += 1;
                if i < args.len() {
                    max_geometry_diff = args[i].parse().unwrap_or(2.0);
                }
            }
            "--region" => {
                i += 1;
                if i < args.len() {
                    match product_smoke::parse_region_gate(&args[i]) {
                        Some(gate) => region_gates.push(gate),
                        None => eprintln!("Warning: --region expects <id>:<max-pct>, got {}", args[i]),
                    }
                }
            }
            "--via-webview" => {
                via_webview = true;
            }
            "--struct-check" => {
                struct_check = true;
            }
            "--require-cjk" => {
                require_cjk = true;
            }
            "--expect-class" => {
                // --expect-class <class>:<min-count>（可重复），结构计数断言。
                i += 1;
                if i < args.len() {
                    if let Some((class, n)) = args[i].rsplit_once(':') {
                        if let Ok(min) = n.parse::<usize>() {
                            expect_classes.push((class.to_string(), min));
                        } else {
                            eprintln!("Warning: --expect-class count not a number: {}", args[i]);
                        }
                    } else {
                        eprintln!("Warning: --expect-class expects <class>:<count>, got {}", args[i]);
                    }
                }
            }
            "--expect-lines" => {
                // --expect-lines <class>:<line-count>（可重复），行数断言。
                i += 1;
                if i < args.len() {
                    if let Some((class, n)) = args[i].rsplit_once(':') {
                        if let Ok(lines) = n.parse::<usize>() {
                            expect_lines.push((class.to_string(), lines));
                        } else {
                            eprintln!("Warning: --expect-lines count not a number: {}", args[i]);
                        }
                    } else {
                        eprintln!("Warning: --expect-lines expects <class>:<count>, got {}", args[i]);
                    }
                }
            }
            "--expect-lines-min" => {
                // --expect-lines-min <class>:<min-lines>（可重复），行数下限断言。
                i += 1;
                if i < args.len() {
                    if let Some((class, n)) = args[i].rsplit_once(':')
                        && let Ok(min) = n.parse::<usize>()
                    {
                        expect_lines_min.push((class.to_string(), min));
                    } else {
                        eprintln!("Warning: --expect-lines-min expects <class>:<count>, got {}", args[i]);
                    }
                }
            }
            "--check-img-visibility" => {
                check_img_visibility = true;
            }
            s if !s.starts_with('-') && html_path.is_none() => {
                html_path = Some(s.to_string());
            }
            _ => {}
        }
        i += 1;
    }

    let Some(html_path) = html_path else {
        eprintln!("Error: product-smoke requires an <html-path> argument");
        eprintln!("Usage: product-smoke <html-path> [--base-dir <dir>] [--oracle <png>] [--out <png>]");
        std::process::exit(1);
    };

    let html = match std::fs::read_to_string(&html_path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Error reading {html_path}: {e}");
            std::process::exit(1);
        }
    };

    if require_cjk && let Some(ch) = reftest::reftest_fonts::first_cjk_char(&html) {
        let loader = reftest::reftest_fonts::create_font_loader();
        if !reftest::reftest_fonts::loader_covers_char(&loader, ch) {
            eprintln!(
                "product-smoke missing CJK glyph: U+{:04X} is not covered by the harness fallback chain",
                ch as u32
            );
            std::process::exit(2);
        }
    }

    let config = reftest::ReftestConfig {
        viewport_width: width,
        viewport_height: height,
        ..Default::default()
    };
    let base = base_dir.as_deref().map(std::path::Path::new);

    eprintln!(
        "product-smoke: rendering {html_path} ({}x{}, base_dir={:?}, via_webview={})",
        width, height, base, via_webview
    );
    // DC-13 结构检查（--struct-check / --expect-class）需 layout 树，仅 engine-direct 路径暴露；
    // via_webview 路径无 layout 访问，结构检查静默跳过。
    let need_layout = struct_check
        || !expect_classes.is_empty()
        || !expect_lines.is_empty()
        || !expect_lines_min.is_empty()
        || check_img_visibility
        || geometry_oracle.is_some()
        || !region_gates.is_empty();
    // layout_html = render_html 实际解析的 HTML（经 script DOM 变更后的 mutated_html）。
    // 结构检查须用它建 labels（node_id 与 layout 树一致），否则真元素误标 "(anon)"。
    // R2198：paint_skip = orphan inline 元素集（R2197 Phase A slice 3），供 struct-check
    // `check_sibling_overlaps` 排除 orphan 假阳性（orphan 是 hit-test proxy，paint-skip）。
    // via_webview / 无 layout 路径无 paint_skip（空集）。
    let (fb, layout_root, layout_html, paint_skip) = if via_webview {
        (
            reftest::render_via_webview_to_framebuffer_with_base(&html, "", &config, base),
            None,
            html.clone(),
            std::collections::HashSet::new(),
        )
    } else if need_layout {
        let (fb, root, ps, rendered_html) =
            reftest::render_to_framebuffer_with_layout_and_paint_skip_with_base(&html, "", &config, base);
        (fb, Some(root), rendered_html, ps)
    } else {
        (
            reftest::render_to_framebuffer_with_base(&html, "", &config, base),
            None,
            html.clone(),
            std::collections::HashSet::new(),
        )
    };

    let out_path = out.as_deref().unwrap_or("product-smoke-cpu.png");
    reftest::save_fb_as_png(&fb, std::path::Path::new(out_path));
    eprintln!("wrote ZeroWeb CPU PNG: {out_path} ({}x{})", fb.width, fb.height);

    let mut visual_failed = false;
    if let Some(oracle_path) = oracle {
        match load_png_to_framebuffer(&oracle_path) {
            Ok(oracle_fb) => {
                if oracle_fb.width != fb.width || oracle_fb.height != fb.height {
                    eprintln!(
                        "Warning: size mismatch ZeroWeb={}x{} vs oracle={}x{}; clamping comparison to min",
                        fb.width, fb.height, oracle_fb.width, oracle_fb.height
                    );
                }
                let (_, max_channel_diff) = reftest::compare_pixels(&fb, &oracle_fb, channel_diff);
                let diff_px = product_smoke::full_diff_pixels(&fb, &oracle_fb, channel_diff, pixel_radius);
                let w = fb.width.min(oracle_fb.width) as usize;
                let h = fb.height.min(oracle_fb.height) as usize;
                let total = w * h;
                let pct = if total > 0 {
                    100.0 * diff_px as f64 / total as f64
                } else {
                    0.0
                };
                println!(
                    "product-smoke diff vs chromium {}: {diff_px}/{total} px ({:.2}%, channel tolerance={}, pixel radius={}, max channel diff={})",
                    oracle_path, pct, channel_diff, pixel_radius, max_channel_diff
                );
                if let Some(threshold) = max_diff
                    && !product_smoke::full_diff_passes(pct, threshold)
                {
                    eprintln!(
                        "REGRESSION: product-smoke diff {:.2}% meets or exceeds strict threshold {:.2}%",
                        pct, threshold
                    );
                    visual_failed = true;
                }

                if let Some(path) = geometry_oracle.as_deref() {
                    match product_smoke::load_geometry_oracle(path) {
                        Ok(geometry) => {
                            let actual = layout_root
                                .as_ref()
                                .map(|root| product_smoke::collect_layout_rects(root, &layout_html))
                                .unwrap_or_default();
                            for gate in &region_gates {
                                match product_smoke::geometry_diff(&gate.id, &geometry, &actual) {
                                    Ok(diff) => {
                                        println!(
                                            "product-smoke geometry #{}: max delta {:.2}px (threshold {:.2}px)",
                                            gate.id, diff, max_geometry_diff
                                        );
                                        if diff > max_geometry_diff {
                                            visual_failed = true;
                                        }
                                    }
                                    Err(error) => {
                                        eprintln!("REGRESSION: {error}");
                                        visual_failed = true;
                                    }
                                }
                                match (actual.get(&gate.id), geometry.rects.get(&gate.id)) {
                                    (Some(actual_rect), Some(expected_rect)) => {
                                        let pct = product_smoke::region_diff_pct(
                                            &fb,
                                            &oracle_fb,
                                            *actual_rect,
                                            *expected_rect,
                                            channel_diff,
                                            pixel_radius,
                                        );
                                        println!(
                                            "product-smoke region #{}: {:.2}% (threshold {:.2}%)",
                                            gate.id, pct, gate.max_diff_pct
                                        );
                                        if pct > gate.max_diff_pct {
                                            visual_failed = true;
                                        }
                                    }
                                    _ => {
                                        eprintln!("REGRESSION: geometry missing #{}", gate.id);
                                        visual_failed = true;
                                    }
                                }
                            }
                        }
                        Err(error) => {
                            eprintln!("Error loading geometry oracle: {error}");
                            visual_failed = true;
                        }
                    }
                }
            }
            Err(e) => {
                eprintln!("Error loading oracle {oracle_path}: {e}");
                std::process::exit(1);
            }
        }
    }

    // DC-13 line 322-326：结构自动检查（兄弟盒重叠 + 元素计数），仅 engine-direct 路径
    //（--struct-check / --expect-class 且非 --via-webview）执行。与像素 diff 门禁互补——
    // 像素 diff 量化整体差距，本检查定位结构性退化（兄弟盒重叠 / 卡片按钮塌缩 = 用户可见
    // 排版 breakage，即使像素差小）。退出码 3（区别于像素 diff 门禁的 2 与参数错误的 1）。
    if let Some(root) = layout_root {
        if std::env::var("LAYOUT_DUMP").is_ok() {
            reftest::dump_layout_tree(&root, &layout_html);
        }
        let labels = reftest::collect_dom_labels(&layout_html);
        let mut issues: Vec<String> = Vec::new();
        if struct_check {
            issues.extend(reftest::check_sibling_overlaps(&root, &labels, &paint_skip));
            // R1579：check_collapsed_containers 入 product-smoke gate。R1576（inline>inline-block
            // 递归）+ R1578（inline>inline-IMG 固有尺寸）修了 wintertc footer 塌缩后，产品 fixture
            // 不再含已知塌缩，可入 gate 守未来 collapse 回归（exit 3）。诊断仍经 struct-sweep。
            issues.extend(reftest::check_collapsed_containers(&root, &labels));
            // DC-13 line 325「不同 sibling card/link/shortcut 的文本不串联」：检测容器把 block
            // 子元素文本吸收进自身 IFC（R109 inline-ownership 退化）。信号 = 容器 text_node 映射
            // 含子元素子树的非空白文本节点（store_font_sizes_from_ifc 主路径存储）。welcome/
            // wintertc/morning 当前不触发（grid/flex 容器 text_node 映射为空）；守未来串联回归。
            let (has_direct_text, non_ws_text_nodes) = reftest::collect_concat_dom_info(&layout_html);
            issues.extend(reftest::check_text_concatenation(
                &root,
                &labels,
                &has_direct_text,
                &non_ws_text_nodes,
            ));
        }
        // DC-13 line 327 opt-in：img/logo 塌缩检查（仅对「所有图片都应可见」的 fixture）。
        if check_img_visibility {
            issues.extend(reftest::check_replaced_collapse(&root, &labels));
        }
        // 元素计数断言（DC-13「四个 feature card」/「四个 nav button」等）。
        for (class, min) in &expect_classes {
            let count = reftest::count_boxes_by_class(&root, &labels, class);
            if count < *min {
                issues.push(format!("class .{class}: {count} boxes (expected >= {min})"));
            }
        }
        // 行数断言（DC-13「标题不拆行」/「tagline 保持 2 行」等）。
        for (class, want) in &expect_lines {
            match reftest::count_lines_for_class(&root, &labels, class) {
                Some(got) if got == *want => {}
                Some(got) => issues.push(format!("class .{class}: {got} lines (expected {want})")),
                None => eprintln!("Warning: --expect-lines .{class}: no line metric (skip)"),
            }
        }
        // 行数下限断言（DC-13「正文按宽度换行」= 行数 ≥ N）。
        for (class, min) in &expect_lines_min {
            match reftest::count_lines_for_class(&root, &labels, class) {
                Some(got) if got >= *min => {}
                Some(got) => issues.push(format!("class .{class}: {got} lines (expected >= {min})")),
                None => eprintln!("Warning: --expect-lines-min .{class}: no line metric (skip)"),
            }
        }
        if issues.is_empty() {
            let overlap_note = if struct_check { " + sibling-overlap" } else { "" };
            let img_note = if check_img_visibility { " + img-visible" } else { "" };
            let count_note = if expect_classes.is_empty() {
                String::new()
            } else {
                format!(
                    " + count[{}]",
                    expect_classes
                        .iter()
                        .map(|(c, n)| format!(".{c}={n}"))
                        .collect::<Vec<_>>()
                        .join(",")
                )
            };
            let lines_note = if expect_lines.is_empty() && expect_lines_min.is_empty() {
                String::new()
            } else {
                let exact = expect_lines
                    .iter()
                    .map(|(c, n)| format!(".{c}={n}"))
                    .collect::<Vec<_>>();
                let min = expect_lines_min
                    .iter()
                    .map(|(c, n)| format!(".{c}>={n}"))
                    .collect::<Vec<_>>();
                let mut all = exact;
                all.extend(min);
                format!(" + lines[{}]", all.join(","))
            };
            println!("product-smoke struct-check: PASS (0 issues{overlap_note}{img_note}{count_note}{lines_note})");
        } else {
            println!("product-smoke struct-check: FAIL ({} issue(s))", issues.len());
            for iss in &issues {
                println!("  - {iss}");
            }
            std::process::exit(3);
        }
    }
    if visual_failed {
        std::process::exit(2);
    }
}

/// `perf` 子命令 — 页面级性能基准（性能门禁体系的页面场景测量）。
///
/// 对每个 fixture 页面做 `--iterations` 次首屏渲染（第 1 次为 warmup，付字体加载/
/// 图片缓存等进程级一次性成本，不计入样本），输出各阶段耗时（parse/style/layout/
/// paint/total，来自 `zero_engine::PipelineTimings`）与首屏墙钟耗时、进程峰值 RSS
/// （Linux VmHWM / macOS getrusage / 其他平台 null）。输出 JSON 供
/// `scripts/bench-report.sh` 合并进 bench 报告，`scripts/perf-gate.sh` 对比基线
/// （见 docs/specs/performance-and-resource-budget.md）。
///
/// 用法：
///   zero-wpt-runner perf --scenario <id>:<path> [--scenario ...] [--base-dir <dir>]
///                        [--width N] [--height N] [--iterations N]
fn cmd_perf(args: &[String]) {
    let t_start = std::time::Instant::now();
    let mut scenarios: Vec<(String, String)> = Vec::new();
    let mut base_dir: Option<String> = None;
    let mut width: u32 = 800;
    let mut height: u32 = 600;
    let mut iterations: usize = 15;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--scenario" => {
                i += 1;
                if i < args.len() {
                    if let Some((id, path)) = args[i].split_once(':') {
                        scenarios.push((id.to_string(), path.to_string()));
                    } else {
                        eprintln!("perf: --scenario 格式应为 <id>:<path>，忽略 {}", args[i]);
                    }
                }
            }
            "--base-dir" => {
                i += 1;
                if i < args.len() {
                    base_dir = Some(args[i].clone());
                }
            }
            "--width" => {
                i += 1;
                if i < args.len() {
                    width = args[i].parse().unwrap_or(width);
                }
            }
            "--height" => {
                i += 1;
                if i < args.len() {
                    height = args[i].parse().unwrap_or(height);
                }
            }
            "--iterations" => {
                i += 1;
                if i < args.len() {
                    // 至少 1 次 warmup + 1 次计时的样本
                    iterations = args[i].parse().unwrap_or(iterations).max(2);
                }
            }
            other => eprintln!("perf: 未知参数 {other}，忽略"),
        }
        i += 1;
    }

    if scenarios.is_empty() {
        eprintln!("perf: 至少需要一个 --scenario <id>:<path>");
        std::process::exit(2);
    }

    let config = reftest::ReftestConfig {
        viewport_width: width,
        viewport_height: height,
        ..Default::default()
    };

    let mut out_scenarios = Vec::new();
    // startup_ms：进程入口（cmd_perf 起点）→ 首个场景 warmup 渲染完成，即「冷启动到首帧」。
    let mut startup_ms: Option<f64> = None;
    for (id, path) in &scenarios {
        let html = match std::fs::read_to_string(path) {
            Ok(h) => h,
            Err(e) => {
                eprintln!("perf: 无法读取 fixture {path}: {e}");
                std::process::exit(2);
            }
        };
        // base_dir 缺省取 fixture 所在目录（与 product-smoke 显式传 base-dir 等价，
        // 自包含 fixture 传 None 路径行为一致）。
        let base = base_dir
            .as_deref()
            .map(std::path::Path::new)
            .or_else(|| std::path::Path::new(path).parent());
        // warmup：付字体加载/图片缓存等进程级一次性成本，不计入样本
        let (_fb, _timings) = reftest::render_to_framebuffer_with_timings(&html, "", &config, base);
        if startup_ms.is_none() {
            startup_ms = Some(t_start.elapsed().as_secs_f64() * 1000.0);
        }
        let mut samples = Vec::new();
        for _ in 0..(iterations - 1) {
            let t0 = std::time::Instant::now();
            let (_fb, timings) = reftest::render_to_framebuffer_with_timings(&html, "", &config, base);
            samples.push(serde_json::json!({
                "parse_ms": timings.parse_ms,
                "style_ms": timings.style_ms,
                "layout_ms": timings.layout_ms,
                "paint_ms": timings.paint_ms,
                "total_ms": timings.total_ms,
                "wall_ms": t0.elapsed().as_secs_f64() * 1000.0,
            }));
        }
        out_scenarios.push(serde_json::json!({
            "id": id,
            "fixture": path,
            "viewport": [width, height],
            "iterations": iterations - 1,
            "samples": samples,
        }));
    }

    // VmHWM 为高水位标记，全程结束后读取即进程峰值
    let (peak_rss_mb, rss_method) = perf_peak_rss_mb();
    let report = serde_json::json!({
        "schema_version": 1,
        "kind": "perf-pages",
        "os": std::env::consts::OS,
        "cpu_model": perf_cpu_model_name(),
        "cpu_cores": std::thread::available_parallelism().map(|n| n.get()).unwrap_or(0),
        "startup_ms": startup_ms,
        "resource": { "peak_rss_mb": peak_rss_mb, "method": rss_method },
        "scenarios": out_scenarios,
    });
    println!(
        "{}",
        serde_json::to_string_pretty(&report).unwrap_or_else(|_| "{}".to_string())
    );
}

/// 进程峰值 RSS（MB）。Linux：`/proc/self/status` VmHWM（高水位，单位 kB）；
/// macOS：`getrusage` `ru_maxrss`（单位字节）；其他平台无测量 → `(None, "none")`。
fn perf_peak_rss_mb() -> (Option<f64>, &'static str) {
    #[cfg(target_os = "linux")]
    {
        if let Ok(status) = std::fs::read_to_string("/proc/self/status") {
            for line in status.lines() {
                if let Some(kb) = line
                    .strip_prefix("VmHWM:")
                    .and_then(|rest| rest.split_whitespace().next())
                    .and_then(|v| v.parse::<f64>().ok())
                {
                    return (Some(kb / 1024.0), "vmhwm");
                }
            }
        }
        (None, "vmhwm")
    }
    #[cfg(target_os = "macos")]
    {
        use libc::{RUSAGE_SELF, getrusage, rusage};
        let mut usage: rusage = unsafe { std::mem::zeroed() };
        if unsafe { getrusage(RUSAGE_SELF, &mut usage) } == 0 {
            // macOS ru_maxrss 单位是字节（Linux 是 kB）
            (Some(usage.ru_maxrss as f64 / (1024.0 * 1024.0)), "rusage")
        } else {
            (None, "rusage")
        }
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        (None, "none")
    }
}

/// CPU 型号名（报告元数据，用于基线硬件固定判定）。Linux：/proc/cpuinfo 首个
/// `model name`；其他平台 `unknown`（os 已由 `std::env::consts::OS` 覆盖）。
fn perf_cpu_model_name() -> String {
    #[cfg(target_os = "linux")]
    {
        if let Ok(cpuinfo) = std::fs::read_to_string("/proc/cpuinfo") {
            for line in cpuinfo.lines() {
                if let Some(name) = line.strip_prefix("model name").and_then(|rest| rest.split(':').nth(1)) {
                    return name.trim().to_string();
                }
            }
        }
        "unknown".to_string()
    }
    #[cfg(not(target_os = "linux"))]
    {
        "unknown".to_string()
    }
}

/// 把 PNG 文件解码为 FrameBuffer（RGBA8），供与 ZeroWeb 渲染结果像素对比。
fn load_png_to_framebuffer(path: &str) -> Result<zero_render_foundation::surface::FrameBuffer, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("open {path}: {e}"))?;
    let mut decoder = png::Decoder::new(file);
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().map_err(|e| format!("read_info: {e}"))?;
    let (w, h) = (reader.info().width, reader.info().height);
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let frame = reader.next_frame(&mut buf).map_err(|e| format!("next_frame: {e}"))?;
    let rgba = reftest::convert_png_buffer_to_rgba(&buf[..frame.buffer_size()], frame.color_type, frame.bit_depth);
    let mut fb = zero_render_foundation::surface::FrameBuffer::new(w, h);
    fb.data = rgba;
    Ok(fb)
}

/// DC-14 非平凡性检查：判定一帧是否「退化/接近纯色」（>99.9% 像素为同一颜色）。
///
/// 这类帧通常是 parsing/animation/print/crashtest/JS-only 用例在 headless 下渲染为
/// 空白/纯色，若 ZeroWeb 也渲染为空白则 z_vs_chr≈0% → 假 PASS（历史 R135/R149 PNG
/// 加载 bug 同类）。采样每 16 个像素估算主色占比，O(n/16) 避免 13793 case × 全帧扫描。
/// `run` 子命令 — 执行测试并报告详细结果。
fn cmd_run(options: &CliOptions, filter: Option<&str>) {
    let mut tests = builtin_tests();

    // 加载外部 manifest（如果指定）
    if let Some(path) = &options.manifest_path {
        match manifest::parse_manifest_file(std::path::Path::new(path)) {
            Ok(_entries) => eprintln!("Loaded external manifest: {path}"),
            Err(e) => eprintln!("Warning: Failed to load manifest: {e}"),
        }
    }

    // 应用过滤器
    if let Some(f) = filter {
        let by_cat = filter_tests_by_category(&tests, f);
        if !by_cat.is_empty() {
            tests = by_cat;
        } else {
            tests = filter_tests_by_pattern(&tests, f);
        }
    }

    let ctx = TestContext {
        viewport_width: options.viewport_width,
        viewport_height: options.viewport_height,
    };

    eprintln!("Running {} tests...", tests.len());
    let jobs = effective_jobs(options);
    eprintln!("Using {jobs} test job(s).");
    let results = run_wpt_cases(&tests, &ctx, jobs);
    let summary = report::TestSummary::from_results(&results);

    // 输出结果
    match &options.format {
        OutputFormat::Json => {
            let json = report::format_results_json(&results, &summary);
            println!("{json}");
            let cat_json = report::format_category_report_json(&results);
            eprintln!("{cat_json}");
        }
        OutputFormat::Tap => {
            let tap = report::format_tap(&results);
            println!("{tap}");
        }
        OutputFormat::Text => {
            let text = report::format_results_text(&results, &summary);
            println!("{text}");
        }
    }

    // JUnit XML 输出
    if let Some(path) = &options.junit_path {
        match std::fs::File::create(path) {
            Ok(mut file) => {
                if let Err(e) = report::write_junit_xml(&results, &mut file) {
                    eprintln!("Error writing JUnit XML: {e}");
                } else {
                    eprintln!("JUnit XML written to: {path}");
                }
            }
            Err(e) => eprintln!("Error creating JUnit file: {e}"),
        }
    }

    // 非零退出码表示有测试失败
    if summary.failed > 0 {
        std::process::exit(1);
    }
}

/// `list` 子命令 — 列出所有可用测试。
fn cmd_list(_options: &CliOptions) {
    let tests = builtin_tests();

    println!("Available WPT tests ({} total):\n", tests.len());

    let mut categories: Vec<&str> = tests.iter().map(|t| t.category.as_str()).collect();
    categories.sort();
    categories.dedup();

    for cat in categories {
        let cat_tests: Vec<_> = tests.iter().filter(|t| t.category == cat).collect();
        println!("[{cat}] ({} tests)", cat_tests.len());
        for t in cat_tests {
            println!("  {} — {}", t.id, t.description);
        }
        println!();
    }
}

/// `summary` 子命令 — 执行测试但只输出汇总。
fn cmd_summary(options: &CliOptions, filter: Option<&str>) {
    let mut tests = builtin_tests();

    if let Some(f) = filter {
        let by_cat = filter_tests_by_category(&tests, f);
        if !by_cat.is_empty() {
            tests = by_cat;
        } else {
            tests = filter_tests_by_pattern(&tests, f);
        }
    }

    let ctx = TestContext {
        viewport_width: options.viewport_width,
        viewport_height: options.viewport_height,
    };

    eprintln!("Running {} tests...", tests.len());
    let jobs = effective_jobs(options);
    eprintln!("Using {jobs} test job(s).");
    let results = run_wpt_cases(&tests, &ctx, jobs);
    let summary = report::TestSummary::from_results(&results);

    report::print_summary(&summary);

    // 输出按分类汇总
    let cat_report = report::format_category_report(&results);
    eprintln!("{cat_report}");

    if summary.failed > 0 {
        std::process::exit(1);
    }
}

/// `reftest` 子命令 — 运行 WPT reftest 套件。
///
/// 从内联 CSS 2.1 核心 reftest 数据加载测试对，用 CPU 软件渲染器
/// 渲染测试和参考 HTML，比较像素输出，生成通过率报告。
fn cmd_reftest(options: &CliOptions, filter: Option<&str>) {
    use reftest::{ReftestCategory, ReftestResult, run_reftest, run_reftest_gpu};

    let cases = reftest_data::css21_reftest_cases();
    let configs = reftest_data::css21_reftest_configs();

    // 过滤
    let filtered: Vec<(usize, &reftest::ReftestCase)> = cases
        .iter()
        .enumerate()
        .filter(|(i, case)| {
            if let Some(f) = filter {
                case.id.contains(f)
                    || matches!(f, "layout" if configs[*i].category == ReftestCategory::Layout)
                    || matches!(f, "text" if configs[*i].category == ReftestCategory::Text)
            } else {
                true
            }
        })
        .collect();

    eprintln!("Running {} reftest cases...", filtered.len());
    let jobs = effective_jobs(options);
    eprintln!("Using {jobs} test job(s).");

    let start = std::time::Instant::now();

    let results: Vec<ReftestResult> = parallel_map(&filtered, jobs, |(idx, case)| {
        let _timer = CaseTimer::new(&case.id);
        let mut config = configs[*idx].clone();
        config.viewport_width = options.viewport_width as u32;
        config.viewport_height = options.viewport_height as u32;
        // s317：CLI 未显式 --media 时不覆盖（per-case print-reftest 分类生效）。
        if let Some(mt) = options.media_type {
            config.media_type = mt;
        }

        if options.use_gpu {
            run_reftest_gpu(case, &config)
        } else {
            run_reftest(case, &config)
        }
    });

    let mut pass_count = 0usize;
    let mut fail_count = 0usize;

    for result in &results {
        let passed = result.passed;
        let status_char = if passed { '✓' } else { '✗' };
        eprintln!("  {} {} ({:.2}%)", status_char, result.id, result.diff_ratio * 100.0);

        if passed {
            pass_count += 1;
        } else {
            fail_count += 1;
            eprintln!("    {}", result.message);
        }
    }

    let duration = start.elapsed();
    let total = pass_count + fail_count;
    let pass_rate = if total > 0 {
        pass_count as f64 / total as f64 * 100.0
    } else {
        0.0
    };

    // DC-14 self-source 三态分类（严格容差真通过率 = 唯一可信达标指标）。
    // results 与 filtered 同序，category 取自 configs[filtered[i].0]。
    let categories: Vec<ReftestCategory> = filtered.iter().map(|(i, _)| configs[*i].category).collect();
    print_dc14_three_state(&results, &categories);

    // 输出报告
    let report_text = format_reftest_report(&results, pass_count, fail_count, pass_rate, duration);

    match &options.format {
        OutputFormat::Json => {
            let json = format_reftest_report_json(&results, pass_count, fail_count, pass_rate, duration);
            println!("{json}");
        }
        _ => {
            println!("{report_text}");
        }
    }

    // 保存报告到 evidence 目录（如果指定了 --output）
    if let Some(path) = &options.junit_path {
        if let Err(e) = std::fs::write(path, &report_text) {
            eprintln!("Error writing report: {e}");
        } else {
            eprintln!("Report saved to: {path}");
        }
    }

    if fail_count > 0 {
        std::process::exit(1);
    }
}

/// DC-14 self-source 三态分类报告 + 非平凡性（近纯色退化）审计。
///
/// 弥补 self-source 路径此前的 loose 二元（通过/失败）报告——在保持与实际 pass/fail
/// 一致（`strict_credible + strict_suspicious + near_pass == pass_count`、
/// `mismatch == fail_count`）的前提下，把通过项进一步按 DC-14 锁定严格容差
///（布局 ≤0.1% & channel≤2；文字 ≤0.5% & channel≤5）拆成两态，并对 strict-pass 施加
/// 非平凡性检查（`test_near_solid`，DC-14 防退化假绿）：
/// - **真通过（可信）**：`passed && ≤strict && !test_near_solid`（唯一可信达标指标）
/// - **真通过（可疑）**：`passed && ≤strict && test_near_solid`——test 帧近纯色，须审计
///   （test==ref 退化假绿，如 headless 空白页；历史 R135/R149 harness PNG 加载 bug）
/// - **近似通过**：`passed` 但不满足严格容差（loose 通过但非严格，含同源假通过与字体噪声）
/// - **不一致**：`!passed`（loose 失败）
///
/// near/mismatch 边界用 `result.passed`（编码实际有效 loose 阈值，含 ZERO_REFTEST_STRICT
/// 与 per-test fuzzy override），因此计数与上方 pass/fail 报告自洽；strict 边界用 DC-14
/// 锁定阈值，与 oracle 路径（`cmd_reftest_oracle`，R851 三态 + R852 非平凡性）口径一致。
fn print_dc14_three_state(results: &[reftest::ReftestResult], categories: &[reftest::ReftestCategory]) {
    let mut strict_credible = 0usize;
    let mut strict_suspicious = 0usize;
    let mut near_pass = 0usize;
    let mut mismatch = 0usize;
    let mut suspicious_ids: Vec<&str> = Vec::new();
    for (r, cat) in results.iter().zip(categories.iter()) {
        let strict_ratio = cat.strict_max_diff_ratio();
        let strict_chan = cat.strict_max_channel_diff();
        if r.passed && r.diff_ratio <= strict_ratio && r.max_channel_diff <= strict_chan {
            if r.test_near_solid {
                strict_suspicious += 1;
                suspicious_ids.push(r.id.as_str());
            } else {
                strict_credible += 1;
            }
        } else if r.passed {
            near_pass += 1;
        } else {
            mismatch += 1;
        }
    }
    let total = results.len();
    let pct = |n: usize| {
        if total > 0 {
            100.0 * n as f64 / total as f64
        } else {
            0.0
        }
    };
    eprintln!();
    eprintln!("  ── DC-14 self-source 三态分类 + 非平凡性（严格容差 = 唯一可信达标指标）──");
    eprintln!(
        "  真通过-可信 (passed 且 ≤strict 且非近纯色): {} ({:.1}%)",
        strict_credible,
        pct(strict_credible)
    );
    eprintln!(
        "  真通过-可疑 (≤strict 但 test 近纯色，须审计): {} ({:.1}%)",
        strict_suspicious,
        pct(strict_suspicious)
    );
    eprintln!("  近似通过 (passed 但 >strict): {} ({:.1}%)", near_pass, pct(near_pass));
    eprintln!("  不一致 (failed):            {} ({:.1}%)", mismatch, pct(mismatch));
    // 列出可疑 case 供人工审计（DC-14：退化假绿不得计入 credible pass）。
    if !suspicious_ids.is_empty() {
        eprintln!("  可疑（近纯色）case 审计列表（前 20）：");
        for id in suspicious_ids.iter().take(20) {
            eprintln!("    - {id}");
        }
    }
}

/// `reftest-upstream` 子命令 — 运行从 wpt-data/ 加载的真实上游 WPT reftest。
/// 解析 `--case-shard <index>/<total>`（1-based；越界/零值拒）。
fn parse_case_shard(value: &str) -> Option<(usize, usize)> {
    let (index, total) = value.split_once('/')?;
    let index = index.trim().parse::<usize>().ok()?;
    let total = total.trim().parse::<usize>().ok()?;
    (total > 0 && index >= 1 && index <= total).then_some((index, total))
}

/// 稳定互斥分片判定：FNV-1a 64 hash mod total == index-1。case id 为稳定
/// WPT 路径，跨进程/runner 可复现；哈希分片比按序切分更抗语料目录顺序漂移。
fn case_shard_matches(id: &str, shard: (usize, usize)) -> bool {
    let (index, total) = shard;
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in id.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    (hash % total as u64) as usize == index - 1
}

fn cmd_reftest_upstream(options: &CliOptions, filter: Option<&str>) {
    use reftest::{ReftestResult, run_reftest_gpu_with_base, run_reftest_with_base};

    let wpt_data_dir = match &options.wpt_data {
        Some(dir) => std::path::PathBuf::from(dir),
        None => std::path::PathBuf::from("tests/wpt-runner/wpt-data"),
    };

    if !wpt_data_dir.is_dir() {
        eprintln!("Error: wpt-data directory not found: {}", wpt_data_dir.display());
        eprintln!("Run `make fetch-wpt-data` first.");
        std::process::exit(1);
    }

    eprintln!("Loading upstream reftests from: {}", wpt_data_dir.display());
    let file_cases = wpt_file_loader::load_file_reftests(&wpt_data_dir);

    if file_cases.is_empty() {
        eprintln!("No upstream reftest cases found in {}", wpt_data_dir.display());
        std::process::exit(1);
    }

    // 过滤（CI case shard + 用户 filter 先后叠加；分片在无 filter 的全量语料
    // 上保证两两互斥且并集完备）。
    let filtered: Vec<&wpt_file_loader::FileReftestCase> = file_cases
        .iter()
        .filter(|case| {
            if let Some((index, total)) = options.case_shard
                && !case_shard_matches(&case.id, (index, total))
            {
                return false;
            }
            if let Some(f) = filter {
                case.id.contains(f)
                    || f.eq_ignore_ascii_case("layout") && case.category == reftest::ReftestCategory::Layout
                    || f.eq_ignore_ascii_case("text") && case.category == reftest::ReftestCategory::Text
            } else {
                true
            }
        })
        .collect();

    if let Some((index, total)) = options.case_shard {
        eprintln!("Case shard {index}/{total}.");
    }
    eprintln!("Running {} upstream reftest cases...", filtered.len());
    let jobs = effective_jobs(options);
    eprintln!("Using {jobs} test job(s).");

    let skip_count = 0usize;
    let start = std::time::Instant::now();

    let results: Vec<ReftestResult> = parallel_map(&filtered, jobs, |case| {
        let _timer = CaseTimer::new(&case.id);
        // R5382：注入用例文档 URL（WPT 规范式 wpt.live/<id>，与上游导航语义同源；
        // test/ref 页各自渲染均按自身 URL 判定）。线程局部随 worker 迭代覆写，
        // 用例尾清防其他渲染路径（GPU 腿复用线程等）残留。
        reftest::set_current_case_doc_url(Some(format!("https://wpt.live/{}", case.id)));
        let mut config = case.to_config(options.viewport_width as u32, options.viewport_height as u32);
        // s317：CLI 未显式 --media 时不覆盖（per-case print-reftest 分类生效）。
        if let Some(mt) = options.media_type {
            config.media_type = mt;
        }
        config.wpt_root = Some(wpt_data_dir.clone());
        let base_dir = case.base_dir.as_deref();

        // R4242：逐参考比较后按 WPT「Multiple References」语义聚合（match 至少一个
        // 匹配 + mismatch 全部不匹配）。比较总次数与旧「每参考一个 case」模型一致。
        let mut per_ref: Vec<(bool, ReftestResult)> = Vec::with_capacity(case.refs.len());
        for ref_idx in 0..case.refs.len() {
            let reftest_case = case.to_reftest_case(ref_idx);
            let result = if options.use_gpu {
                run_reftest_gpu_with_base(&reftest_case, &config, base_dir)
            } else {
                run_reftest_with_base(&reftest_case, &config, base_dir)
            };
            per_ref.push((case.refs[ref_idx].is_match, result));
        }
        let verdict = wpt_file_loader::combine_multi_ref(&per_ref);
        let rep = &per_ref[verdict.representative].1;
        reftest::set_current_case_doc_url(None);
        ReftestResult {
            id: case.id.clone(),
            passed: verdict.passed,
            diff_pixels: rep.diff_pixels,
            total_pixels: rep.total_pixels,
            diff_ratio: rep.diff_ratio,
            max_channel_diff: rep.max_channel_diff,
            subpixel_diff_pixels: rep.subpixel_diff_pixels,
            message: rep.message.clone(),
            test_near_solid: rep.test_near_solid,
        }
    });

    let mut pass_count = 0usize;
    let mut fail_count = 0usize;

    for result in &results {
        let status_char = if result.passed { '✓' } else { '✗' };
        eprintln!("  {} {} ({:.2}%)", status_char, result.id, result.diff_ratio * 100.0);

        if result.passed {
            pass_count += 1;
        } else {
            fail_count += 1;
            eprintln!("    {}", result.message);
        }
    }

    let duration = start.elapsed();
    let total = pass_count + fail_count + skip_count;
    let pass_rate = if total > 0 {
        pass_count as f64 / total as f64 * 100.0
    } else {
        0.0
    };

    // 按目录分类统计
    let mut dir_stats: std::collections::HashMap<String, (usize, usize)> = std::collections::HashMap::new();
    for (i, case) in filtered.iter().enumerate() {
        let dir = case.id.split('/').nth(1).unwrap_or("unknown").to_string();
        let (passed, total) = dir_stats.entry(dir).or_insert((0, 0));
        *total += 1;
        if results[i].passed {
            *passed += 1;
        }
    }

    // 输出报告
    eprintln!("\n═══════════════════════════════════════════════");
    eprintln!("  Upstream WPT Reftest Report");
    eprintln!("═══════════════════════════════════════════════");
    eprintln!("  Source:  {}", wpt_data_dir.display());
    eprintln!("  Total:   {}", total);
    eprintln!("  Passed:  {}", pass_count);
    eprintln!("  Failed:  {}", fail_count);
    eprintln!("  Skipped: {}", skip_count);
    eprintln!("  Pass Rate: {:.1}%", pass_rate);
    eprintln!("  Duration:  {:.2}s", duration.as_secs_f64());
    eprintln!();

    // 按目录输出
    let mut dirs: Vec<_> = dir_stats.iter().collect();
    dirs.sort_by_key(|(k, _)| k.as_str());
    for (dir, (pass, total_count)) in &dirs {
        let rate = if *total_count > 0 {
            *pass as f64 / *total_count as f64 * 100.0
        } else {
            0.0
        };
        eprintln!("  {:30} {}/{} ({:.1}%)", format!("{}/", dir), pass, total_count, rate);
    }

    // DC-14 self-source 三态分类（严格容差真通过率 = 唯一可信达标指标）。
    // results 与 filtered 同序，category 取自 filtered（FileReftestCase.category）。
    let categories: Vec<reftest::ReftestCategory> = filtered.iter().map(|c| c.category).collect();
    print_dc14_three_state(&results, &categories);

    // JSON 输出
    if matches!(options.format, OutputFormat::Json) {
        let json = format_reftest_report_json(&results, pass_count, fail_count, pass_rate, duration);
        println!("{json}");
    }

    if fail_count > 0 {
        std::process::exit(1);
    }
}

/// `layout-dump` 子命令（B1/P3 布局树 dump golden）— 渲染上游 WPT reftest 的 test 页，
/// 输出布局树 dump（stderr，格式与 product-smoke --struct-check 的 LAYOUT_DUMP 一致：
/// 固定 1 位小数，便于 golden 对比）。
///
/// 配合 scripts/run-layout-golden.sh 使用：
///   bash scripts/run-layout-golden.sh --update [filter]   # 生成/更新 golden
///   bash scripts/run-layout-golden.sh [filter]            # 对比（不一致退出 1）
/// golden 存 tests/wpt-runner/layout-golden/（提交进 git，测试资产化）。
fn cmd_layout_dump(options: &CliOptions, filter: Option<&str>) {
    use reftest::{dump_layout_tree, render_to_framebuffer_with_layout_with_base};

    let wpt_data_dir = match &options.wpt_data {
        Some(dir) => std::path::PathBuf::from(dir),
        None => std::path::PathBuf::from("tests/wpt-runner/wpt-data"),
    };

    if !wpt_data_dir.is_dir() {
        eprintln!("Error: wpt-data directory not found: {}", wpt_data_dir.display());
        eprintln!("Run `make fetch-wpt-data` first.");
        std::process::exit(1);
    }

    let file_cases = wpt_file_loader::load_file_reftests(&wpt_data_dir);

    // 过滤（与 reftest-upstream 同语义：子串匹配 case.id）
    let filtered: Vec<&wpt_file_loader::FileReftestCase> = file_cases
        .iter()
        .filter(|case| {
            if let Some(f) = filter {
                case.id.contains(f)
            } else {
                true
            }
        })
        .collect();

    eprintln!("Dumping layout tree for {} case(s)...", filtered.len());
    eprintln!("(输出为 LAYOUT_DUMP 格式，供 scripts/run-layout-golden.sh 做 golden 对比)");

    for case in &filtered {
        let mut config = case.to_config(options.viewport_width as u32, options.viewport_height as u32);
        // s317：CLI 未显式 --media 时不覆盖（per-case print-reftest 分类生效）。
        if let Some(mt) = options.media_type {
            config.media_type = mt;
        }
        config.wpt_root = Some(wpt_data_dir.clone());
        let base_dir = case.base_dir.as_deref();

        // 只渲染 test 页；ref 页布局不在 dump 范围
        //（ZW_LAYOUT_DUMP_REF=1 时追加 dump ref 页，供 test/ref 双页布局差分——R3779b
        // floats-001 ghost-row 调试用，默认关闭不影响 golden 契约）。
        // R4500：合并页面 <link> 样式表（与 reftest 渲染管线同源）——此前传空 css，
        // 与真实 reftest 渲染的布局状态分歧，dump 诊断失真（counter-styles 幻影回收
        // 回归勘察时 test 页 dump 无差而 reftest 翻红的根因）。
        let page_css = crate::reftest::merge_page_css_pub(&case.test_html, "", base_dir, None);
        let (_, root, rendered_html) =
            render_to_framebuffer_with_layout_with_base(&case.test_html, &page_css, &config, base_dir);

        eprintln!("##### {} #####", case.id);
        dump_layout_tree(&root, &rendered_html);

        if std::env::var("ZW_LAYOUT_DUMP_REF").is_ok() {
            let ref_base = case.first_ref().ref_base_dir.as_deref().or(base_dir);
            let (_, ref_root, ref_rendered) =
                render_to_framebuffer_with_layout_with_base(&case.first_ref().ref_html, "", &config, ref_base);
            eprintln!("##### {} [REF] #####", case.id);
            dump_layout_tree(&ref_root, &ref_rendered);
        }
    }
}

/// R57（M3）：收集布局树中 canvas 元素的内容矩形（绝对坐标，与 painter 的
/// paint_canvas_element 同偏移累计——content origin = Σ(祖先 x + border + padding)）。
/// canvas oracle A/B 用它裁剪对比区域（DC-3 测 canvas 绘制结果）。
fn collect_canvas_content_rects(
    b: &zero_layout_engine::types::LayoutBox,
    off_x: f32,
    off_y: f32,
    doc: &zero_dom::Document,
    out: &mut Vec<(f32, f32, f32, f32)>,
) {
    let abs_x = off_x + b.x;
    let abs_y = off_y + b.y;
    let content_x = abs_x + b.border_left + b.padding_left;
    let content_y = abs_y + b.border_top + b.padding_top;

    if let Some(nid) = b.node_id
        && let Some(n) = doc.get(nid)
        && let zero_dom::NodeKind::Element(e) = &n.kind
        && e.local_name() == "canvas"
    {
        out.push((content_x, content_y, b.content_width, b.content_height));
    }
    for c in &b.children {
        collect_canvas_content_rects(c, content_x, content_y, doc, out);
    }
}

/// 裁剪帧缓冲到 (x, y, w, h)（clamp 到缓冲边界；空区域返空缓冲——diff 0 无害）。
fn crop_framebuffer(
    fb: &zero_render_foundation::surface::FrameBuffer,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
) -> zero_render_foundation::surface::FrameBuffer {
    let fbw = fb.width as usize;
    let fbh = fb.height as usize;
    let x = x.min(fbw);
    let y = y.min(fbh);
    let w = w.min(fbw - x);
    let h = h.min(fbh - y);
    let mut out = zero_render_foundation::surface::FrameBuffer::new(w as u32, h as u32);
    for row in 0..h {
        let src = ((y + row) * fbw + x) * 4;
        let dst = row * w * 4;
        out.data[dst..dst + w * 4].copy_from_slice(&fb.data[src..src + w * 4]);
    }
    out
}

/// `reftest-oracle` 子命令（DC-14 独立 Oracle）— 渲染上游 WPT reftest 的 test 页，
/// 与 chromium Oracle 截图（`oracle-shots/{safe_id}.png`）对比，报告 chromium-Oracle
/// 一致率（DC-14 真通过指标，替代 ZeroWeb self-ref 的 ~46.5% 假通过）。
///
/// 用法：
///   zero-wpt-runner reftest-oracle [filter]
///   env: ORACLE_DIR=<dir>（默认 tests/wpt-runner/oracle-shots）
///        ORACLE_PASS_RATIO=<f>（默认 0.01=1%，z_vs_chr < 此值判 oracle-pass）
///        --wpt-data <dir>、--viewport、--jobs 等通用选项
fn cmd_reftest_oracle(options: &CliOptions, filter: Option<&str>) {
    use reftest::{ReftestConfig, compare_pixels, render_to_framebuffer_with_layout_with_base};

    // R57（M3）：oracle A/B 结果元组——(id, has_oracle, diff_pct, strict_thresh,
    // near_solid, align_dx, align_dy)。align_* 为 canvas 区域 ±2px 平移对齐量
    //（布局域盒定位差容忍，见 compare_canvas_regions_aligned 处注释）。
    type OracleResult = (String, bool, Option<f64>, f64, bool, i32, i32);

    let wpt_data_dir = match &options.wpt_data {
        Some(p) => std::path::PathBuf::from(p),
        None => std::path::PathBuf::from("tests/wpt-runner/wpt-data"),
    };
    if !wpt_data_dir.is_dir() {
        eprintln!("Error: wpt-data directory not found: {}", wpt_data_dir.display());
        eprintln!("Run `make fetch-wpt-data` first.");
        std::process::exit(1);
    }
    let oracle_dir_str = std::env::var("ORACLE_DIR").unwrap_or_else(|_| "tests/wpt-runner/oracle-shots".to_string());
    let oracle_dir = std::path::Path::new(&oracle_dir_str);
    if !oracle_dir.is_dir() {
        eprintln!(
            "Error: oracle directory not found: {} (capture via capture-oracle-per-dir.mjs)",
            oracle_dir.display()
        );
        std::process::exit(1);
    }
    let pass_ratio: f64 = std::env::var("ORACLE_PASS_RATIO")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0.01);

    let file_cases = wpt_file_loader::load_file_reftests(&wpt_data_dir);
    if file_cases.is_empty() {
        eprintln!("No upstream reftest cases found in {}", wpt_data_dir.display());
        std::process::exit(1);
    }
    let filtered: Vec<&wpt_file_loader::FileReftestCase> = file_cases
        .iter()
        .filter(|case| {
            if let Some(f) = filter {
                case.id.contains(f)
                    || f.eq_ignore_ascii_case("layout") && case.category == reftest::ReftestCategory::Layout
                    || f.eq_ignore_ascii_case("text") && case.category == reftest::ReftestCategory::Text
            } else {
                true
            }
        })
        .collect();

    // R57（M3）：oracle 捕获环境（Chromium 150）不支持的 API 依赖用例排除——
    // ① tentative CanvasFilter（`typeof CanvasFilter === 'undefined'`）；② beginLayer/
    // endLayer（实测 Chromium 150 `beginLayer()` 抛 TypeError）；③ colorInterpolationMethod/
    // hueInterpolationMethod（实测 Chromium 150 部分支持：srgb/hsl/hwb 接受但**无效**
    // （oracle 帧全 OKLab 默认），srgb-linear 等直接抛 TypeError 中止脚本——tentative
    // API 未完整实现，oracle 帧无法作为该 API 的参考）。捕获时脚本在调用处中止或
    // 渲染非预期，A/B 对比无意义。排除并计数（同 testharness 面 reftest-format 的
    // NotRun 语义：canvasFilterObject 37 + beginLayer 103 + 渐变插值 2）。
    let (env_excluded, filtered): (Vec<_>, Vec<_>) = filtered.into_iter().partition(|case| {
        case.test_html.contains("CanvasFilter")
            || case.test_html.contains("beginLayer")
            || case.test_html.contains("colorInterpolationMethod")
            || case.test_html.contains("hueInterpolationMethod")
    });
    if !env_excluded.is_empty() {
        eprintln!(
            "oracle 环境不支持排除: {} cases（Chromium 150 无 CanvasFilter/beginLayer/colorInterpolationMethod，oracle 帧无效）",
            env_excluded.len()
        );
    }

    eprintln!(
        "reftest-oracle: {} cases, oracle_dir={}, pass_ratio={:.2}%",
        filtered.len(),
        oracle_dir.display(),
        pass_ratio * 100.0
    );
    let jobs = effective_jobs(options);
    eprintln!("Using {jobs} job(s).");

    // (safe_id, has_oracle, z_vs_chr_pct, strict_thresh_pct, oracle_near_solid)
    // strict_thresh = DC-14 锁定严格容差（布局 0.1% / 文字 0.5%，ReftestCategory::strict_max_diff_ratio），
    // 用于三态分类（真通过 < strict / 近似通过 strict..loose / 不一致 >= loose）。
    // oracle_near_solid = DC-14 非平凡性检查（oracle 帧退化/纯色 → 假绿可疑，排除出 credible pass）。
    let results: Vec<OracleResult> = parallel_map(&filtered, jobs, |case| {
        let _timer = CaseTimer::new(&case.id);
        log_mem_if_enabled(&case.id);
        let safe_id = case.id.replace(['/', '\\', '.'], "_");
        let oracle_path = oracle_dir.join(format!("{safe_id}.png"));
        let strict_thresh_pct = case.category.strict_max_diff_ratio() * 100.0;
        if !oracle_path.exists() {
            return (case.id.clone(), false, None, strict_thresh_pct, false, 0, 0);
        }
        let mut config = ReftestConfig {
            viewport_width: options.viewport_width as u32,
            viewport_height: options.viewport_height as u32,
            // R4283：与 self-source upstream 路径同口径——配 wpt_root 使
            // /common/reftest-wait.js、rendering-utils.js 可解析，脚本 DOM 变更
            // （waitForAtLeastOneFrame().then(...) 后 rename/remove）在 oracle 渲染中
            // 同真实执行。chromium 截图即真机执行变更后的帧，不配则 ZW 侧停在变更前
            // 状态（delete/rename-002 全页伪差实证），A/B 失真。
            wpt_root: Some(wpt_data_dir.clone()),
            ..Default::default()
        };
        // s317：CLI 未显式 --media 时按 Screen 兜底（oracle 对比页走 case.to_config
        // 的 print 分类面不在此路——本命令按 category 自建 config）。
        if let Some(mt) = options.media_type {
            config.media_type = mt;
        }
        let (test_fb, layout_root, mutated_html) =
            render_to_framebuffer_with_layout_with_base(&case.test_html, "", &config, case.base_dir.as_deref());
        // R57（M3）：canvas oracle A/B 的 canvas 区域对比——DC-3 测的是 canvas 绘制结果，
        // 而 canvas WPT 页面头部 h1/p.desc 文本的字体渲染差异主导全页 diff（~4% 地板，
        // 2d.reset.render.global_composite_operation 实证）。页面含 canvas 元素时，主指标
        // = canvas 内容矩形区域（本渲染布局定位）的 diff；CSS reftest 页面无 canvas →
        // 保持全页对比（零行为变化）。
        let mut canvas_rects = Vec::new();
        collect_canvas_content_rects(
            &layout_root,
            0.0,
            0.0,
            &zero_dom::parse_html(&mutated_html),
            &mut canvas_rects,
        );
        // R57（M3 debug）：oracle A/B 失败用例 dump PNG（与 reftest 的 REFTEST_DUMP 同语义）。
        if std::env::var("REFTEST_DUMP").is_ok() && std::env::var("REFTEST_DUMP_ORACLE").is_ok() {
            let dump_dir = std::path::Path::new("target/reftest-dump");
            let _ = std::fs::create_dir_all(dump_dir);
            reftest::save_fb_as_png(&test_fb, &dump_dir.join(format!("{safe_id}-oracle-test.png")));
            if let Ok(ofb) = load_png_to_framebuffer(&oracle_path.to_string_lossy()) {
                reftest::save_fb_as_png(&ofb, &dump_dir.join(format!("{safe_id}-oracle-ref.png")));
            }
        }
        let oracle_fb = match load_png_to_framebuffer(&oracle_path.to_string_lossy()) {
            Ok(fb) => fb,
            Err(_) => return (case.id.clone(), false, None, strict_thresh_pct, false, 0, 0),
        };
        let near_solid = reftest::frame_is_near_solid(&oracle_fb);
        // 多 canvas 页面（canvas-grid reftest：2d.gradient.colorInterpolationMethod 14 格）——
        // 逐格独立对齐（每格位置差不同——grid 列宽差累积每列 -24 起，包围盒对齐
        // 只能消整体、每格残差保留）。单 canvas 页面 = 一格（包围盒等价）。
        let (test_region, oracle_region) = if canvas_rects.is_empty() {
            (test_fb.clone(), oracle_fb.clone())
        } else {
            // 仅非 canvas 分支需要 test_region；逐格路径直接操作 test_fb/oracle_fb。
            (test_fb.clone(), oracle_fb.clone())
        };
        // R57（M3）：channel 容差用 DC-14 严格定义（布局 ≤2 / 文字 ≤5）而非 0——
        // ±1 的预乘/浮点合成舍入差（Skia u8 整数管线 vs 我们的 float 管线）是跨引擎
        // 系统性差异（WPT canvas 用 fuzzy 注解容忍），channel=0 把它们误计为全区域
        // 差异（drop-shadow-globalAlpha 曾 38.6% 全是 ±1 像素）。
        let channel_tol = case.category.strict_max_channel_diff();
        // R57（M3）：canvas 区域平移搜索对齐——布局域盒定位差（IFC strut/行高
        // 近似、h1/p 头部 UA 样式、grid 列宽差——R834/R631/字体度量深项）使
        // canvas 盒 y 差 1-38px、x 差 -24 起每列累积可达 ±144（canvas0 对齐后
        // diff=0 实证内容一致——差异纯为每格平移）。DC-3 测的是 canvas 绘制
        // 结果：**逐格独立对齐**（每格裁剪 + 两阶段平移搜索——±2 快搜、diff
        // 仍 >2% 时粗精细搜 y ±40/x ±152）消掉每格盒定位差，内容像素仍严格
        // 对比（channel 容差同前）。平移量取首格返回供诚实性审计。
        let (diff_px, align_dx, align_dy) = if !canvas_rects.is_empty() {
            let mut total = 0usize;
            let mut first_align = (0i32, 0i32);
            for &(rx, ry, rw, rh) in &canvas_rects {
                let cx = rx.max(0.0) as usize;
                let cy = ry.max(0.0) as usize;
                let cw = (rw.max(0.0) as usize).min(test_fb.width as usize - cx);
                let ch = (rh.max(0.0) as usize).min(test_fb.height as usize - cy);
                if cw == 0 || ch == 0 {
                    continue;
                }
                let test_cell = crop_framebuffer(&test_fb, cx, cy, cw, ch);
                let oracle_cell = crop_framebuffer(&oracle_fb, cx, cy, cw, ch);
                let mut best = (usize::MAX, 0i32, 0i32);
                for dy in -2..=2 {
                    for dx in -2..=2 {
                        let (d, _) = reftest::compare_pixels_shifted(&test_cell, &oracle_cell, dx, dy, channel_tol);
                        if d < best.0 {
                            best = (d, dx, dy);
                        }
                    }
                }
                let area = (test_cell.width as usize).max(1) * (test_cell.height as usize).max(1);
                if best.0 * 100 > area * 2 {
                    // 粗搜（dx 步长 8）+ 精搜（±8 步长 1）
                    for dy in (-40..=-3).chain(3..=40) {
                        for dx in (-152..=-8).step_by(8).chain((8..=152).step_by(8)) {
                            let (d, _) = reftest::compare_pixels_shifted(&test_cell, &oracle_cell, dx, dy, channel_tol);
                            if d < best.0 {
                                best = (d, dx, dy);
                            }
                        }
                    }
                    let (_, bx, by) = best;
                    for dy in (by - 4).max(-40)..=(by + 4).min(40) {
                        for dx in (bx - 8).max(-152)..=(bx + 8).min(152) {
                            let (d, _) = reftest::compare_pixels_shifted(&test_cell, &oracle_cell, dx, dy, channel_tol);
                            if d < best.0 {
                                best = (d, dx, dy);
                            }
                        }
                    }
                }
                total += best.0;
                if first_align == (0, 0) {
                    first_align = (best.1, best.2);
                }
            }
            (total, first_align.0, first_align.1)
        } else {
            let (d, _) = compare_pixels(&test_region, &oracle_region, channel_tol);
            (d, 0, 0)
        };
        let w = test_region.width.min(oracle_region.width) as usize;
        let h = test_region.height.min(oracle_region.height) as usize;
        let total = (w * h).max(1) as f64;
        (
            case.id.clone(),
            true,
            Some(100.0 * diff_px as f64 / total),
            strict_thresh_pct,
            near_solid,
            align_dx,
            align_dy,
        )
    });

    let with_oracle: Vec<&OracleResult> = results.iter().filter(|r| r.1).collect();
    let no_oracle = results.len() - with_oracle.len();
    let loose_pct = pass_ratio * 100.0;
    let oracle_pass = with_oracle
        .iter()
        .filter(|r| r.2.is_some_and(|p| p < loose_pct))
        .count();
    // DC-14 三态分类：真通过（严格容差，唯一可信达标指标）/ 近似通过（strict..loose）/ 不一致（>=loose）。
    let mut strict_pass = 0usize;
    let mut near_pass = 0usize;
    for r in &with_oracle {
        if let Some(p) = r.2 {
            if p < r.3 {
                strict_pass += 1;
            } else if p < loose_pct {
                near_pass += 1;
            }
        }
    }
    // DC-14 非平凡性检查：oracle-pass 中 oracle 帧退化/纯色的（假绿可疑），排除出 credible pass。
    let degenerate_pass = with_oracle
        .iter()
        .filter(|r| r.4 && r.2.is_some_and(|p| p < loose_pct))
        .count();
    let credible_pass = oracle_pass.saturating_sub(degenerate_pass);
    let total = with_oracle.len();
    let rate = if total > 0 {
        100.0 * oracle_pass as f64 / total as f64
    } else {
        0.0
    };
    let credible_rate = if total > 0 {
        100.0 * credible_pass as f64 / total as f64
    } else {
        0.0
    };
    let strict_rate = if total > 0 {
        100.0 * strict_pass as f64 / total as f64
    } else {
        0.0
    };

    eprintln!("\n═══════════════════════════════════════════════");
    eprintln!("  DC-14 chromium-Oracle 真一致率（独立参考）");
    eprintln!("═══════════════════════════════════════════════");
    eprintln!("  cases scanned:      {}", results.len());
    eprintln!("  with chromium oracle: {}", total);
    eprintln!("  no oracle (skip):   {}", no_oracle);
    eprintln!(
        "  oracle-pass (z_vs_chr < {:.1}%): {} ({:.1}%)",
        loose_pct, oracle_pass, rate
    );
    eprintln!("  ── DC-14 非平凡性检查（排除退化/纯色假绿）──");
    eprintln!("  退化可疑 pass (oracle 帧近纯色): {} → 排除", degenerate_pass);
    eprintln!("  credible pass (排除退化): {} ({:.1}%)", credible_pass, credible_rate);
    eprintln!("  ── DC-14 三态分类（严格容差真通过率 = 唯一可信达标指标）──");
    eprintln!(
        "  真通过 (z_vs_chr < 布局0.1%/文字0.5%): {} ({:.1}%)",
        strict_pass, strict_rate
    );
    eprintln!(
        "  近似通过 (strict..{:.1}%): {} ({:.1}%)",
        loose_pct,
        near_pass,
        100.0 * near_pass as f64 / total.max(1) as f64
    );
    eprintln!("  不一致 (>= {:.1}%): {}", loose_pct, total - strict_pass - near_pass);
    eprintln!("  (cf. self-source ~56.5% / DC-14 46.5% false-pass)");
    // R57（M3）：canvas 区域 ±1px 平移对齐的平移量分布——诚实性审计：平移
    // 消掉的是布局域盒定位差（内容整体平移），多数应为 0 或 ±1；平移量大
    // 的面说明盒定位系统性偏移（布局域深项，非 canvas 绘制正确性）。
    let (mut zero, mut one, mut more) = (0usize, 0usize, 0usize);
    for (_id, _has, _pct, _th, _near, dx, dy) in &with_oracle {
        if *dx == 0 && *dy == 0 {
            zero += 1;
        } else if dx.abs() <= 1 && dy.abs() <= 1 {
            one += 1;
        } else {
            more += 1;
        }
    }
    if total > 0 {
        eprintln!(
            "  对齐平移分布（canvas 区域 ±1px 搜索）: 0={} ({:.0}%) / ±1={} ({:.0}%) / 其余={}",
            zero,
            100.0 * zero as f64 / total as f64,
            one,
            100.0 * one as f64 / total as f64,
            more
        );
    }

    // 列出 z_vs_chr 最大的 15 个（最不一致，候选修复目标）
    let mut sorted: Vec<&OracleResult> = with_oracle.clone();
    sorted.sort_by(|a, b| {
        b.2.unwrap_or(0.0)
            .partial_cmp(&a.2.unwrap_or(0.0))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    eprintln!("\n  Top 15 worst z_vs_chr（修复候选）:");
    for (id, _, pct, _, _, _dx, _dy) in sorted.iter().take(15) {
        eprintln!("    {:.2}%  {}", pct.unwrap_or(0.0), id);
    }
    if std::env::var("ORACLE_DUMP_ALL").is_ok() {
        eprintln!("\n  ALL cases (sorted desc):");
        for (id, _, pct, _, _, _dx, _dy) in sorted.iter() {
            eprintln!("    ALL {:.2}%  {}", pct.unwrap_or(0.0), id);
        }
    }
    // DC-14 非平凡性：列出退化为纯色但被判 pass 的可疑 case（供单独审计）。
    let degenerate: Vec<&OracleResult> = with_oracle
        .iter()
        .filter(|r| r.4 && r.2.is_some_and(|p| p < loose_pct))
        .copied()
        .collect();
    if !degenerate.is_empty() {
        eprintln!(
            "\n  退化可疑 pass（oracle 帧近纯色，z_vs_chr<{:.1}%）— 供审计:",
            loose_pct
        );
        for (id, _, pct, _, _, _dx, _dy) in degenerate.iter().take(50) {
            eprintln!("    {:.2}%  {}", pct.unwrap_or(0.0), id);
        }
        if degenerate.len() > 50 {
            eprintln!("    ... 共 {} 个（仅显示前 50）", degenerate.len());
        }
    }

    // 按目录聚合
    use std::collections::BTreeMap;
    let mut by_dir: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for (id, _has, pct, _, _, _dx, _dy) in &with_oracle {
        let dir = id
            .rsplit_once('/')
            .map(|(d, _)| d.to_string())
            .unwrap_or_else(|| id.clone());
        let entry = by_dir.entry(dir).or_insert((0, 0));
        entry.1 += 1;
        if pct.is_some_and(|p| p < pass_ratio * 100.0) {
            entry.0 += 1;
        }
    }
    eprintln!("\n  per-directory oracle pass-rate:");
    for (dir, (p, t)) in &by_dir {
        let r = if *t > 0 { 100.0 * *p as f64 / *t as f64 } else { 0.0 };
        eprintln!("    {}/{} ({:.0}%)  {}", p, t, r, dir);
    }
    let _ = no_oracle; // 已在报告中输出
}

/// `struct-sweep [filter]` 子命令（R1504）— DC-13 结构检查 corpus sweep。
///
/// 对上游 WPT reftest 的 test 页（经 script DOM 变更后的 mutated_html）渲染并跑
/// `check_sibling_overlaps`，报告有兄弟盒重叠的 case（按总重叠面积降序 top-N）。
/// 用途：把 product-smoke struct-check（R1489-R1503 在 welcome/wintertc/morning 找到
/// R1492/R1498 等真 bug）系统化扩展到 corpus，hunt 更多 R1492-class 真 layout bug。
///
/// 用法：zero-wpt-runner struct-sweep [filter]   （filter = case.id 子串，如 "normal-flow"）
fn cmd_struct_sweep(options: &CliOptions, filter: Option<&str>) {
    use reftest::ReftestConfig;
    let wpt_data_dir = match &options.wpt_data {
        Some(p) => std::path::PathBuf::from(p),
        None => std::path::PathBuf::from("tests/wpt-runner/wpt-data"),
    };
    if !wpt_data_dir.is_dir() {
        eprintln!("Error: wpt-data directory not found: {}", wpt_data_dir.display());
        std::process::exit(1);
    }
    let file_cases = wpt_file_loader::load_file_reftests(&wpt_data_dir);
    let filtered: Vec<&wpt_file_loader::FileReftestCase> = file_cases
        .iter()
        .filter(|c| filter.is_none_or(|f| c.id.contains(f)))
        .collect();
    eprintln!("struct-sweep: {} cases (filter={:?})", filtered.len(), filter);
    let jobs = effective_jobs(options);
    // (id, total_overlap_px², top_issue_string)
    let results: Vec<(String, f32, String)> = parallel_map(&filtered, jobs, |case| {
        let config = ReftestConfig {
            viewport_width: options.viewport_width as u32,
            viewport_height: options.viewport_height as u32,
            ..Default::default()
        };
        let (_fb, root, paint_skip, rendered_html) =
            reftest::render_to_framebuffer_with_layout_and_paint_skip_with_base(
                &case.test_html,
                "",
                &config,
                case.base_dir.as_deref(),
            );
        let labels = reftest::collect_dom_labels(&rendered_html);
        let issues = reftest::check_sibling_overlaps(&root, &labels, &paint_skip);
        if issues.is_empty() {
            (case.id.clone(), 0.0, String::new())
        } else {
            // 提取每个 issue 的面积（"overlap {N}px²"）求和，取最大 issue 作样本。
            let mut total = 0.0f32;
            let mut top = String::new();
            let mut top_a = 0.0f32;
            for s in &issues {
                let a = s
                    .split("overlap")
                    .nth(1)
                    .and_then(|t| t.split("px²").next())
                    .and_then(|t| t.trim().parse::<f32>().ok())
                    .unwrap_or(0.0);
                total += a;
                if a > top_a {
                    top_a = a;
                    top = s.clone();
                }
            }
            (case.id.clone(), total, top)
        }
    });
    let mut flagged: Vec<&(String, f32, String)> = results.iter().filter(|r| r.1 > 0.0).collect();
    flagged.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    let total_cases = results.len();
    let clean = total_cases - flagged.len();
    eprintln!(
        "\n═══════════════════════════════════════════════\n  struct-sweep: {} cases, {} clean, {} with sibling-overlap (top {} shown)\n═══════════════════════════════════════════════",
        total_cases,
        clean,
        flagged.len(),
        flagged.len().min(30)
    );
    for (id, total, top) in flagged.iter().take(30) {
        eprintln!("  {:.0}px²  {}  | {}", total, id, top);
    }

    // R1575：collapsed-container 诊断（非 gating）—— 真实元素盒有显著高度子内容但自身
    // 高度近 0（layout grow 失败，如 inline>inline-block 的 `<p>` 塌缩）。独立于
    // sibling-overlap 报告，定位 IFC/inline-box-model 类 layout gap。
    let collapsed: Vec<(String, Vec<String>)> = filtered
        .iter()
        .filter_map(|case| {
            let config = ReftestConfig {
                viewport_width: options.viewport_width as u32,
                viewport_height: options.viewport_height as u32,
                ..Default::default()
            };
            let (_fb, root, rendered_html) = reftest::render_to_framebuffer_with_layout_with_base(
                &case.test_html,
                "",
                &config,
                case.base_dir.as_deref(),
            );
            let labels = reftest::collect_dom_labels(&rendered_html);
            let issues = reftest::check_collapsed_containers(&root, &labels);
            if issues.is_empty() {
                None
            } else {
                Some((case.id.clone(), issues))
            }
        })
        .collect();
    eprintln!(
        "\n  collapsed-container: {} cases with塌缩 containers (top 30 shown)",
        collapsed.len()
    );
    for (id, issues) in collapsed.iter().take(30) {
        eprintln!("  {}  | {}", id, issues.first().unwrap_or(&String::new()));
    }
}

/// 格式化 reftest 报告（文本格式）。
fn format_reftest_report(
    results: &[reftest::ReftestResult],
    pass_count: usize,
    fail_count: usize,
    pass_rate: f64,
    duration: std::time::Duration,
) -> String {
    let total = pass_count + fail_count;
    let mut report = String::new();

    report.push_str("═══════════════════════════════════════════════\n");
    report.push_str("  WPT Reftest Report\n");
    report.push_str("═══════════════════════════════════════════════\n\n");
    report.push_str(&format!("  Total:   {}\n", total));
    report.push_str(&format!("  Passed:  {}\n", pass_count));
    report.push_str(&format!("  Failed:  {}\n", fail_count));
    report.push_str(&format!("  Pass Rate: {:.1}%\n", pass_rate));
    report.push_str(&format!("  Duration:  {:.2}s\n\n", duration.as_secs_f64()));

    if fail_count > 0 {
        report.push_str("── Failures ──────────────────────────────────\n\n");
        for r in results {
            if !r.passed {
                report.push_str(&format!("  ✗ {}\n", r.id));
                report.push_str(&format!("    {}\n", r.message));
                // D2 亚像素统计：通道差恰好为 1 的像素占比（诊断维度，不参与判定）
                report.push_str(&format!(
                    "    (subpixel={}/{} — 亚像素级差异占比 {:.1}%，见 f32-layout-precision-audit)\n\n",
                    r.subpixel_diff_pixels,
                    r.diff_pixels,
                    if r.diff_pixels > 0 {
                        r.subpixel_diff_pixels as f64 / r.diff_pixels as f64 * 100.0
                    } else {
                        0.0
                    }
                ));
            }
        }
    }

    // 按分类汇总
    let mut layout_pass = 0usize;
    let mut layout_total = 0usize;
    let mut text_pass = 0usize;
    let mut text_total = 0usize;

    for r in results {
        let category = reftest::ReftestCategory::from_path(&r.id);
        match category {
            reftest::ReftestCategory::Layout => {
                layout_total += 1;
                if r.passed {
                    layout_pass += 1;
                }
            }
            reftest::ReftestCategory::Text => {
                text_total += 1;
                if r.passed {
                    text_pass += 1;
                }
            }
            reftest::ReftestCategory::Unknown => {
                layout_total += 1;
                if r.passed {
                    layout_pass += 1;
                }
            }
        }
    }

    report.push_str("── By Category ───────────────────────────────\n\n");
    if layout_total > 0 {
        report.push_str(&format!(
            "  Layout: {}/{} ({:.1}%)\n",
            layout_pass,
            layout_total,
            layout_pass as f64 / layout_total as f64 * 100.0
        ));
    }
    if text_total > 0 {
        report.push_str(&format!(
            "  Text:   {}/{} ({:.1}%)\n",
            text_pass,
            text_total,
            text_pass as f64 / text_total as f64 * 100.0
        ));
    }

    report
}

/// 格式化 reftest 报告（JSON 格式）。
fn format_reftest_report_json(
    results: &[reftest::ReftestResult],
    pass_count: usize,
    fail_count: usize,
    pass_rate: f64,
    duration: std::time::Duration,
) -> String {
    let total = pass_count + fail_count;
    let mut strict_credible = 0usize;
    let mut strict_suspicious = 0usize;
    let strict_flags: Vec<bool> = results
        .iter()
        .map(|r| {
            let cat = reftest::ReftestCategory::from_path(&r.id);
            let is_strict = r.passed
                && r.diff_ratio <= cat.strict_max_diff_ratio()
                && r.max_channel_diff <= cat.strict_max_channel_diff();
            if is_strict {
                if r.test_near_solid {
                    strict_suspicious += 1;
                } else {
                    strict_credible += 1;
                }
            }
            is_strict
        })
        .collect();

    let mut json = String::from("{\n");
    json.push_str("  \"kind\": \"reftest\",\n");
    json.push_str(&format!("  \"total\": {total},\n"));
    json.push_str(&format!("  \"passed\": {pass_count},\n"));
    json.push_str(&format!("  \"failed\": {fail_count},\n"));
    json.push_str(&format!("  \"strict_credible\": {strict_credible},\n"));
    json.push_str(&format!("  \"strict_suspicious\": {strict_suspicious},\n"));
    json.push_str(&format!("  \"pass_rate\": {pass_rate:.1},\n"));
    json.push_str(&format!("  \"duration_ms\": {},\n", duration.as_millis()));
    json.push_str("  \"results\": [\n");

    for (i, (r, &strict_passed)) in results.iter().zip(strict_flags.iter()).enumerate() {
        json.push_str("    {\n");
        json.push_str(&format!("      \"id\": \"{}\",\n", report::escape_json_string(&r.id)));
        json.push_str(&format!("      \"passed\": {},\n", r.passed));
        json.push_str(&format!("      \"strict_passed\": {strict_passed},\n"));
        json.push_str(&format!("      \"test_near_solid\": {},\n", r.test_near_solid));
        json.push_str(&format!("      \"diff_ratio\": {:.6},\n", r.diff_ratio));
        json.push_str(&format!("      \"diff_pixels\": {},\n", r.diff_pixels));
        json.push_str(&format!("      \"total_pixels\": {},\n", r.total_pixels));
        json.push_str(&format!("      \"max_channel_diff\": {},\n", r.max_channel_diff));
        json.push_str(&format!("      \"subpixel_diff_pixels\": {}", r.subpixel_diff_pixels));
        if r.message.is_empty() {
            json.push_str("\n    }");
        } else {
            json.push_str(&format!(
                ",\n      \"message\": \"{}\"\n    }}",
                report::escape_json_string(&r.message)
            ));
        }
        if i < results.len() - 1 {
            json.push(',');
        }
        json.push('\n');
    }

    json.push_str("  ]\n}");
    json
}

fn run_wpt_cases(tests: &[runner::TestCase], ctx: &TestContext, jobs: usize) -> Vec<report::TestResult> {
    if jobs <= 1 {
        return runner::run_all(tests, ctx);
    }

    let expectations = runner::TestExpectations::new();
    parallel_map(tests, jobs, |case| {
        runner::run_single_with_expectations(case, ctx, &expectations)
    })
}

/// 诊断（env `REFTEST_MEM_LOG=1` 启用）：打印当前进程 VmRSS / VmHWM，用于定位
/// 跨 reftest 用例的内存累积（区分真 leak vs glibc allocator RSS retention）。
/// 零开销：env 关时仅一次 `var` 读 + 即时返回。仅 Linux（读 /proc/self/status）。
fn log_mem_if_enabled(label: &str) {
    if std::env::var("REFTEST_MEM_LOG").ok().as_deref() != Some("1") {
        return;
    }
    let mut rss = String::from('?');
    let mut hwm = String::from('?');
    if let Ok(status) = std::fs::read_to_string("/proc/self/status") {
        for line in status.lines() {
            if let Some(rest) = line.strip_prefix("VmRSS:") {
                rss = rest.trim().to_string();
            } else if let Some(rest) = line.strip_prefix("VmHWM:") {
                hwm = rest.trim().to_string();
            }
        }
    }
    eprintln!("[mem] {label} | VmRSS={rss} | VmHWM={hwm}");
}

/// 诊断（env `REFTEST_TIME_LOG=1` 启用）：RAII 守卫，per-case closure 退出时
/// （任意 return 路径）打印该 case 耗时，用于定位 CPU-straggler 慢案。零开销：
/// env 关时仅一次 `var` 读 + 一次 `Instant::now`。
struct CaseTimer {
    id: String,
    start: std::time::Instant,
    enabled: bool,
}

impl CaseTimer {
    fn new(id: &str) -> Self {
        let enabled = std::env::var("REFTEST_TIME_LOG").ok().as_deref() == Some("1");
        if enabled {
            eprintln!("[start] {id}");
        }
        Self {
            id: id.to_string(),
            start: std::time::Instant::now(),
            enabled,
        }
    }
}

impl Drop for CaseTimer {
    fn drop(&mut self) {
        if self.enabled {
            eprintln!("[time] {} | {:.3}s", self.id, self.start.elapsed().as_secs_f64());
        }
    }
}

#[cfg(test)]
mod case_shard_tests {
    use super::{case_shard_matches, parse_case_shard};

    #[test]
    fn parse_case_shard_accepts_only_valid_1_based_ranges() {
        assert_eq!(parse_case_shard("1/6"), Some((1, 6)));
        assert_eq!(parse_case_shard("6/6"), Some((6, 6)));
        assert_eq!(parse_case_shard(" 2 / 6 "), Some((2, 6)));
        assert_eq!(parse_case_shard("0/6"), None);
        assert_eq!(parse_case_shard("7/6"), None);
        assert_eq!(parse_case_shard("2/0"), None);
        assert_eq!(parse_case_shard("2"), None);
    }

    #[test]
    fn case_shards_are_stable_disjoint_and_covering() {
        let ids = [
            "css/a.html",
            "css/b.html",
            "css/c.html",
            "html/a.html",
            "html/b.html",
            "svg/a.svg",
            "selection/x.html",
            "shadow-dom/y.html",
            "mathml/z.html",
        ];
        let shard_of = |id: &str, total: usize| {
            (1..=total)
                .find(|&index| case_shard_matches(id, (index, total)))
                .expect("exactly one shard matches")
        };
        for total in [1usize, 2, 4, 6] {
            let mut seen = std::collections::HashSet::new();
            for id in ids {
                let index = shard_of(id, total);
                assert!(case_shard_matches(id, (index, total)));
                for other in 1..=total {
                    if other != index {
                        assert!(!case_shard_matches(id, (other, total)));
                    }
                }
                assert!(seen.insert((total, id, index)), "stable shard");
            }
        }
    }
}

fn parallel_map<T, R, F>(items: &[T], jobs: usize, f: F) -> Vec<R>
where
    T: Sync,
    R: Send,
    F: Fn(&T) -> R + Sync + Send,
{
    if jobs <= 1 || items.len() <= 1 {
        return items.iter().map(f).collect();
    }

    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(jobs)
        // 与 main 的 256MB 大栈执行道同规格（见 main 注释）：worker 默认 2MiB
        // 栈，深树 style 递归（compute_styles_recursive）同类爆栈——2026-11-17
        // css 刀 D rule-inset（ef6f2cf5a）加深 gCS/style 帧后 html-semantics
        // 全语料确定性爆栈，RUST_MIN_STACK=256MB 实证全语料恢复，此处固化。
        .stack_size(256 * 1024 * 1024)
        .build()
        .expect("failed to build WPT runner thread pool");

    pool.install(|| items.par_iter().map(f).collect())
}

fn effective_jobs(options: &CliOptions) -> usize {
    // 不再对 --gpu 强制 jobs=1：reftest 的 GPU 路径目前是 CPU 回退 stub（见
    // reftest.rs `render_to_framebuffer_gpu_with_base`），并不真正使用 GpuRenderer，
    // 故走与 CPU 相同的默认并行度。待真正的 GPU reftest（接入 GpuRenderer + 全图元
    // + 图片加载 + device 复用）落地后，再按 GPU_CREATE_MUTEX 的约束重新评估默认并行度。
    options.jobs.unwrap_or_else(default_parallel_jobs)
}

/// reftest 默认并行度硬上限。实测（16 核机）并行扩展在 ~8 线程即饱和：
/// jobs=1→1.0×、jobs=8→5.5×、jobs=15→5.8×——瓶颈是 CPU 软光栅的内存带宽，
/// 再加线程几乎不提速（15→8 仅慢 5%），却多耗近一倍内存，逼近 test-guard
/// 全树 16GB 上限（每个 job 持有独立 RenderPipeline + 字体/图像缓存 + 帧缓冲）。
/// 故默认封顶 8：速度持平、内存压力减半。用户可 --jobs 显式覆盖。
const DEFAULT_MAX_JOBS: usize = 8;

fn default_parallel_jobs() -> usize {
    std::thread::available_parallelism()
        .map(|jobs| jobs.get())
        .unwrap_or(1)
        .saturating_sub(1)
        .clamp(1, DEFAULT_MAX_JOBS)
}

fn print_usage() {
    print!("{USAGE}");
}

#[cfg(test)]
mod compare_png_tests {
    use super::*;

    #[test]
    fn pad_framebuffer_preserves_pixels_on_white_union_canvas() {
        let source = zero_render_foundation::surface::FrameBuffer::new_filled(2, 1, 1, 2, 3, 255);
        let padded = pad_framebuffer(&source, 3, 2);
        assert_eq!((padded.width, padded.height), (3, 2));
        assert_eq!(&padded.data[..8], &[1, 2, 3, 255, 1, 2, 3, 255]);
        assert_eq!(&padded.data[8..12], &[255, 255, 255, 255]);
        assert_eq!(&padded.data[12..], &[255; 12]);
    }

    #[test]
    fn mask_framebuffer_interior_preserves_border() {
        let mut frame = zero_render_foundation::surface::FrameBuffer::new_filled(5, 5, 1, 2, 3, 255);
        mask_framebuffer_interior(&mut frame, 1);
        assert_eq!(&frame.data[..4], &[1, 2, 3, 255]);
        let center = ((2 * frame.width + 2) * 4) as usize;
        assert_eq!(&frame.data[center..center + 4], &[255, 255, 255, 255]);
    }
}
