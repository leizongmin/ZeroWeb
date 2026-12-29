use crate::WebViewConfig;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use zero_engine::fetch_bridge::FetchResponse;
use zero_storage::ServiceWorkerState;

fn wait_for_state(webview: &mut crate::WebView, registration_id: u64, expected: ServiceWorkerState) {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let _ = webview.poll_service_worker_runtime_events();
        if webview
            .service_worker_runtime_registration(registration_id)
            .is_some_and(|registration| registration.state == expected)
        {
            return;
        }
        assert!(Instant::now() < deadline, "Service Worker state timed out");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
#[serial_test::serial(service_worker_runtime)]
fn controlled_iframe_fetch_event_exposes_navigation_request_projection() {
    const PAGE_URL: &str = "https://example.test/service-workers/service-worker/request-end-to-end.https.html";
    let fallback_requests = Arc::new(Mutex::new(Vec::new()));
    let fallback_log = Arc::clone(&fallback_requests);
    let mut webview = crate::WebView::new(WebViewConfig {
        service_worker_script_fetcher: Some(Arc::new(|_, script| {
            if script != "https://example.test/service-workers/service-worker/resources/request-end-to-end-worker.js" {
                return Err(format!("unexpected script URL: {script}"));
            }
            Ok(zero_net::HttpResponse {
                status_code: 200,
                headers: vec![("Content-Type".into(), "application/javascript".into())],
                body: "addEventListener('fetch', event => {
                         event.respondWith((async () => {
                           let appendHeaderError = '';
                           try {
                             event.request.headers.append('X-Test', 'test');
                           } catch (error) {
                             appendHeaderError = error.name;
                           }
                           let requestConstructError = '';
                           try {
                             new Request(event.request);
                           } catch (error) {
                             requestConstructError = error.name;
                           }
                           return new Response(JSON.stringify({
                             url: event.request.url,
                             method: event.request.method,
                             referrer: event.request.referrer,
                             mode: event.request.mode,
                             credentials: event.request.credentials,
                             redirect: event.request.redirect,
                             append_header_error: appendHeaderError,
                             request_construct_error: requestConstructError,
                             has_user_agent: event.request.headers.has('user-agent')
                           }));
                         })());
                       });"
                .as_bytes()
                .to_vec(),
                url: script.to_string(),
                redirect_count: 0,
            })
        })),
        fetch_handler: Some(Arc::new(move |request| {
            fallback_log.lock().unwrap().push(request.url.clone());
            Ok(FetchResponse {
                status: 200,
                status_text: "OK".into(),
                headers: vec![("content-type".into(), "text/html".into())],
                body: "fallback".into(),
                body_bytes: None,
            })
        })),
        ..Default::default()
    });

    webview.load_url(PAGE_URL);
    let registration_id = webview
        .register_service_worker_runtime("resources/request-end-to-end-worker.js", Some("resources/"), PAGE_URL)
        .unwrap();
    wait_for_state(&mut webview, registration_id, ServiceWorkerState::Activated);

    webview.complete_load(
        "<iframe id=\"frame\" src=\"resources/blank.html\"></iframe>
         <script>
           const frame = document.body.firstElementChild;
           const data = JSON.parse(frame.contentDocument.body.textContent);
           globalThis.__swIframeFetch = [
             data.url === frame.src,
             data.url,
             data.method,
             data.referrer,
             data.mode,
             data.credentials,
             data.redirect,
             data.append_header_error,
             data.request_construct_error,
             String(data.has_user_agent)
           ].join('|');
         </script>",
        None,
    );
    webview.run_page_scripts_strict().unwrap();
    let result = webview.execute_script("globalThis.__swIframeFetch").unwrap();

    assert_eq!(
        result,
        "true|https://example.test/service-workers/service-worker/resources/blank.html|GET|\
         https://example.test/service-workers/service-worker/request-end-to-end.https.html|\
         navigate|include|manual|TypeError||false"
    );
    assert!(fallback_requests.lock().unwrap().is_empty());
}

#[test]
#[serial_test::serial(service_worker_runtime)]
fn controlled_iframe_reload_and_history_navigation_flags() {
    const PAGE_URL: &str = "https://example.test/service-workers/cache-storage/serviceworker/cache-keys-attributes-for-service-worker.https.html";
    let fallback_requests = Arc::new(Mutex::new(Vec::new()));
    let fallback_log = Arc::clone(&fallback_requests);
    let mut webview = crate::WebView::new(WebViewConfig {
        service_worker_script_fetcher: Some(Arc::new(|_, script| {
            if script
                != "https://example.test/service-workers/cache-storage/resources/cache-keys-attributes-for-service-worker.js"
            {
                return Err(format!("unexpected script URL: {script}"));
            }
            Ok(zero_net::HttpResponse {
                status_code: 200,
                headers: vec![("Content-Type".into(), "application/javascript".into())],
                body: "addEventListener('fetch', event => {
                         if (new URL(event.request.url).searchParams.has('ignore')) {
                           return;
                         }
                         event.respondWith(new Response(
                           event.request.url + '|' +
                           event.request.isReloadNavigation + '|' +
                           event.request.isHistoryNavigation
                         ));
                       });"
                .as_bytes()
                .to_vec(),
                url: script.to_string(),
                redirect_count: 0,
            })
        })),
        fetch_handler: Some(Arc::new(move |request| {
            fallback_log.lock().unwrap().push(request.url.clone());
            Ok(FetchResponse {
                status: 200,
                status_text: "OK".into(),
                headers: vec![("content-type".into(), "text/html".into())],
                body: "fallback".into(),
                body_bytes: None,
            })
        })),
        ..Default::default()
    });

    webview.load_url(PAGE_URL);
    let registration_id = webview
        .register_service_worker_runtime(
            "../resources/cache-keys-attributes-for-service-worker.js",
            Some("../resources/blank.html"),
            PAGE_URL,
        )
        .unwrap();
    wait_for_state(&mut webview, registration_id, ServiceWorkerState::Activated);

    webview.complete_load(
        "<body>
         <script>
           globalThis.__navFlagLog = [];
           function wait_frame(url) {
             return new Promise(resolve => {
               const frame = document.createElement('iframe');
               frame.onload = function() { resolve(frame); };
               frame.src = url;
               document.body.appendChild(frame);
             });
           }
           wait_frame('../resources/blank.html?name=isHistoryNavigation').then(frame => {
             globalThis.__navFlagLog.push(frame.contentDocument.body.textContent);
             return new Promise(resolve => {
               frame.onload = function() { resolve(frame); };
               frame.contentWindow.location.reload();
             });
           }).then(frame => {
             globalThis.__navFlagLog.push(frame.contentDocument.body.textContent);
             return new Promise(resolve => {
               frame.onload = function() { resolve(frame); };
               frame.src = '../resources/blank.html?ignore';
             });
           }).then(frame => {
             globalThis.__navFlagLog.push(frame.contentDocument.body.textContent);
             return new Promise(resolve => {
               frame.onload = function() { resolve(frame); };
               frame.contentWindow.history.go(-1);
             });
           }).then(frame => {
             globalThis.__navFlagLog.push(frame.contentDocument.body.textContent);
           }).catch(error => {
             globalThis.__navFlagLog.push('ERR:' + error.message);
           });
         </script>",
        None,
    );
    webview.run_page_scripts_strict().unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let value = webview
            .execute_script("String(globalThis.__navFlagLog.length)")
            .unwrap();
        if value == "4" {
            break;
        }
        assert!(Instant::now() < deadline, "iframe reload/history navigation timed out");
        std::thread::sleep(Duration::from_millis(10));
    }

    let observed = webview
        .execute_script("JSON.stringify(globalThis.__navFlagLog)")
        .unwrap();
    assert_eq!(
        observed,
        r#"["https://example.test/service-workers/cache-storage/resources/blank.html?name=isHistoryNavigation|false|false","https://example.test/service-workers/cache-storage/resources/blank.html?name=isHistoryNavigation|true|false","fallback","https://example.test/service-workers/cache-storage/resources/blank.html?name=isHistoryNavigation|false|true"]"#,
        "iframe reload/history navigation fetches should expose the correct Request flags"
    );
    assert_eq!(
        fallback_requests.lock().unwrap().as_slice(),
        &["https://example.test/service-workers/cache-storage/resources/blank.html?ignore".to_string()]
    );
}

#[test]
#[serial_test::serial(service_worker_runtime)]
fn controlled_iframe_fetch_delivers_async_respond_with_result_message() {
    const PAGE_URL: &str =
        "https://example.test/service-workers/service-worker/fetch-event-async-respond-with.https.html";
    let fallback_requests = Arc::new(Mutex::new(Vec::new()));
    let fallback_log = Arc::clone(&fallback_requests);
    let mut webview = crate::WebView::new(WebViewConfig {
        service_worker_script_fetcher: Some(Arc::new(|_, script| {
            if script
                != "https://example.test/service-workers/service-worker/resources/fetch-event-async-respond-with-worker.js"
            {
                return Err(format!("unexpected script URL: {script}"));
            }
            Ok(zero_net::HttpResponse {
                status_code: 200,
                headers: vec![("Content-Type".into(), "application/javascript".into())],
                body: "let reportResult;
                       addEventListener('message', event => {
                         const resultPromise = new Promise(resolve => {
                           reportResult = resolve;
                           event.source.postMessage('messageHandlerInitialized');
                         });
                         event.waitUntil(resultPromise.then(result => {
                           reportResult = null;
                           event.source.postMessage(result);
                         }));
                       });
                       function tryRespondWith(event) {
                         try {
                           event.respondWith(new Response('ok'));
                           reportResult({didThrow: false});
                         } catch (error) {
                           reportResult({didThrow: true, error: error.name});
                         }
                       }
                       addEventListener('fetch', event => {
                         const test = new URL(event.request.url).pathname.split('/').pop();
                         if (test === 'respondWith-in-task') {
                           setTimeout(() => tryRespondWith(event), 0);
                         } else if (test === 'respondWith-in-microtask') {
                           Promise.resolve().then(() => tryRespondWith(event));
                         }
                       });"
                .as_bytes()
                .to_vec(),
                url: script.to_string(),
                redirect_count: 0,
            })
        })),
        fetch_handler: Some(Arc::new(move |request| {
            fallback_log.lock().unwrap().push(request.url.clone());
            Ok(FetchResponse {
                status: 200,
                status_text: "OK".into(),
                headers: vec![("content-type".into(), "text/plain".into())],
                body: "fallback".into(),
                body_bytes: None,
            })
        })),
        ..Default::default()
    });

    webview.load_url(PAGE_URL);
    webview.complete_load(
        "<iframe id=\"frame\"></iframe>
         <script>
           globalThis.__swSetup = 'pending';
           globalThis.__swMessages = [];
           navigator.serviceWorker.addEventListener('message', event => {
             globalThis.__swMessages.push(event.data);
           });
           navigator.serviceWorker.register(
             'resources/fetch-event-async-respond-with-worker.js',
             {scope: 'resources/simple.html'}
           ).then(reg => {
             globalThis.__swWorker = reg.installing || reg.active;
             function waitActive() {
               if (globalThis.__swWorker && globalThis.__swWorker.state === 'activated') {
                 const frame = document.getElementById('frame');
                 frame.addEventListener('load', () => { globalThis.__swSetup = 'ready'; }, {once:true});
                 frame.src = 'resources/simple.html';
               } else {
                 setTimeout(waitActive, 0);
               }
             }
             waitActive();
           }, error => {
             globalThis.__swSetup = 'error:' + String(error);
           });
         </script>",
        None,
    );
    webview.run_page_scripts_strict().unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let value = webview.execute_script("globalThis.__swSetup").unwrap();
        if value != "pending" {
            assert_eq!(value, "ready");
            break;
        }
        assert!(Instant::now() < deadline, "Service Worker active handle timed out");
        std::thread::sleep(Duration::from_millis(10));
    }
    webview
        .execute_script("globalThis.__swWorker.postMessage('initializeMessageHandler');")
        .unwrap();

    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let value = webview
            .execute_script("String(globalThis.__swMessages[0] || '')")
            .unwrap();
        if value == "messageHandlerInitialized" {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "Service Worker initialization message timed out"
        );
        std::thread::sleep(Duration::from_millis(10));
    }

    webview
        .execute_script(
            "document.getElementById('frame').contentWindow
               .fetch('respondWith-in-task')
               .then(() => { globalThis.__swFetchDone = true; }, () => { globalThis.__swFetchDone = true; });
             'started';",
        )
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let value = webview
            .execute_script(
                "JSON.stringify({
                   done: !!globalThis.__swFetchDone,
                   messages: globalThis.__swMessages,
                   workerSequence: globalThis.__swWorker._messageSequence,
                   workerTarget: globalThis.__swWorker._messagePollTarget,
                   workerPending: globalThis.__swWorker._messagePollPending
                 })",
            )
            .unwrap();
        if value.contains("InvalidStateError") {
            assert!(value.contains("\"done\":true"), "{value}");
            break;
        }
        assert!(
            Instant::now() < deadline,
            "Service Worker fetch result message timed out: {value}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        fallback_requests.lock().unwrap().as_slice(),
        &[
            "https://example.test/service-workers/service-worker/resources/simple.html".to_string(),
            "https://example.test/service-workers/service-worker/resources/respondWith-in-task".to_string(),
        ]
    );
}

#[test]
#[serial_test::serial(service_worker_runtime)]
fn controlled_iframe_fetch_reads_service_worker_readable_stream_response_body() {
    const PAGE_URL: &str =
        "https://example.test/service-workers/service-worker/fetch-event-respond-with-readable-stream.https.html";
    let fallback_requests = Arc::new(Mutex::new(Vec::new()));
    let fallback_log = Arc::clone(&fallback_requests);
    let mut webview = crate::WebView::new(WebViewConfig {
        service_worker_script_fetcher: Some(Arc::new(|_, script| {
            if script
                != "https://example.test/service-workers/service-worker/resources/fetch-event-respond-with-readable-stream-worker.js"
            {
                return Err(format!("unexpected script URL: {script}"));
            }
            Ok(zero_net::HttpResponse {
                status_code: 200,
                headers: vec![("Content-Type".into(), "application/javascript".into())],
                body: "addEventListener('fetch', event => {
                         const url = new URL(event.request.url);
                         if (!url.searchParams.has('stream')) return;
                         const stream = new ReadableStream({
                           start(controller) {
                             const encoder = new TextEncoder();
                             controller.enqueue(encoder.encode('PASS'));
                             controller.close();
                           }
                         });
                         event.respondWith(new Response(stream));
                       });"
                .as_bytes()
                .to_vec(),
                url: script.to_string(),
                redirect_count: 0,
            })
        })),
        fetch_handler: Some(Arc::new(move |request| {
            fallback_log.lock().unwrap().push(request.url.clone());
            Ok(FetchResponse {
                status: 200,
                status_text: "OK".into(),
                headers: vec![("content-type".into(), "text/html".into())],
                body: "fallback".into(),
                body_bytes: None,
            })
        })),
        ..Default::default()
    });

    webview.load_url(PAGE_URL);
    let registration_id = webview
        .register_service_worker_runtime(
            "resources/fetch-event-respond-with-readable-stream-worker.js",
            Some("resources/blank.html"),
            PAGE_URL,
        )
        .unwrap();
    wait_for_state(&mut webview, registration_id, ServiceWorkerState::Activated);

    webview.complete_load(
        "<iframe id=\"frame\" src=\"resources/blank.html\"></iframe>
         <script>
           globalThis.__swReadableStreamFetchResult = 'pending';
           const frame = document.getElementById('frame');
           frame.contentWindow.fetch('?stream').then(response => {
             return response.text();
           }).then(body => {
             globalThis.__swReadableStreamFetchResult = body;
           }, error => {
             globalThis.__swReadableStreamFetchResult = 'error:' + error.name + ':' + error.message;
           });
         </script>",
        None,
    );
    webview.run_page_scripts_strict().unwrap();

    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let value = webview
            .execute_script("String(globalThis.__swReadableStreamFetchResult)")
            .unwrap();
        if value != "pending" {
            assert_eq!(value, "PASS");
            break;
        }
        assert!(
            Instant::now() < deadline,
            "Service Worker ReadableStream fetch timed out"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        fallback_requests.lock().unwrap().as_slice(),
        &["https://example.test/service-workers/service-worker/resources/blank.html".to_string()]
    );
}

#[test]
#[serial_test::serial(service_worker_runtime)]
fn controlled_iframe_fetch_waits_for_message_port_backed_response() {
    const PAGE_URL: &str =
        "https://example.test/service-workers/service-worker/fetch-event-throws-after-respond-with.https.html";
    let fallback_requests = Arc::new(Mutex::new(Vec::new()));
    let fallback_log = Arc::clone(&fallback_requests);
    let mut webview = crate::WebView::new(WebViewConfig {
        service_worker_script_fetcher: Some(Arc::new(|_, script| {
            if script != "https://example.test/service-workers/service-worker/resources/respond-then-throw-worker.js" {
                return Err(format!("unexpected script URL: {script}"));
            }
            Ok(zero_net::HttpResponse {
                status_code: 200,
                headers: vec![("Content-Type".into(), "application/javascript".into())],
                body: "var syncport = null;
                       self.addEventListener('message', function(e) {
                         if ('port' in e.data) {
                           if (syncport) {
                             syncport(e.data.port);
                           } else {
                             syncport = e.data.port;
                           }
                         }
                       });
                       function sync() {
                         return new Promise(resolve => {
                           if (syncport) {
                             resolve(syncport);
                           } else {
                             syncport = resolve;
                           }
                         }).then(port => {
                           port.postMessage('SYNC');
                           return new Promise(resolve => {
                             port.onmessage = e => {
                               if (e.data === 'ACK') {
                                 resolve();
                               }
                             };
                           });
                         });
                       }
                       self.addEventListener('fetch', function(event) {
                         event.respondWith(sync().then(() => new Response('intercepted')));
                         throw('error');
                       });"
                .as_bytes()
                .to_vec(),
                url: script.to_string(),
                redirect_count: 0,
            })
        })),
        fetch_handler: Some(Arc::new(move |request| {
            fallback_log.lock().unwrap().push(request.url.clone());
            Ok(FetchResponse {
                status: 200,
                status_text: "OK".into(),
                headers: vec![("content-type".into(), "text/html".into())],
                body: "fallback".into(),
                body_bytes: None,
            })
        })),
        ..Default::default()
    });

    webview.load_url(PAGE_URL);
    webview.complete_load(
        "<script>
           globalThis.__zw_timers = [];
           globalThis.__zw_setTimeout = function(id, delay) {
             globalThis.__zw_timers.push({id: id, at: Date.now() + (delay | 0)});
           };
           globalThis.__zw_fire_due_timers = function() {
             var timers = globalThis.__zw_timers || [];
             if (!timers.length) return;
             var now = Date.now();
             var due = null, rest = [];
             for (var i = 0; i < timers.length; i++) {
               if (due === null && timers[i].at <= now) due = timers[i];
               else rest.push(timers[i]);
             }
             globalThis.__zw_timers = rest;
             if (due === null) return;
             var fn = globalThis.__zw_pending[due.id];
             if (fn) {
               delete globalThis.__zw_pending[due.id];
               try { fn(); } catch (_e) {}
             }
           };
           globalThis.__swFrameResult = 'pending';
           navigator.serviceWorker.register(
             'resources/respond-then-throw-worker.js',
             {scope: 'resources/fetch-event-throws-after-respond-with-iframe.html'}
           ).then(reg => {
             const worker = reg.installing || reg.active;
             function waitActive() {
               if (worker.state === 'activated') {
                 const channel = new MessageChannel();
                 channel.port1.onmessage = function(e) {
                   if (e.data === 'SYNC') {
                     channel.port1.postMessage('ACK');
                   }
                 };
                 worker.postMessage({port: channel.port2}, [channel.port2]);
                 const frame = document.createElement('iframe');
                 frame.src = 'resources/fetch-event-throws-after-respond-with-iframe.html';
                 frame.onload = function() {
                   try {
                     globalThis.__swFrameResult = frame.contentDocument.body.innerHTML;
                   } catch (error) {
                     globalThis.__swFrameResult = 'error:' + error.name + ':' + error.message;
                   }
                 };
                 document.body.appendChild(frame);
               } else {
                 setTimeout(waitActive, 0);
               }
             }
             waitActive();
           }, error => {
             globalThis.__swFrameResult = 'error:' + error.name + ':' + error.message;
           });
         </script>",
        None,
    );
    webview.run_page_scripts_strict().unwrap();

    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let value = webview
            .execute_script(
                "if (typeof globalThis.__zw_fire_due_timers === 'function') {
                   globalThis.__zw_fire_due_timers();
                 }
                 if (typeof globalThis.__zwPollServiceWorkerMessages === 'function') {
                   globalThis.__zwPollServiceWorkerMessages();
                 }
                 String(globalThis.__swFrameResult)",
            )
            .unwrap();
        if value != "pending" {
            assert_eq!(value, "intercepted");
            break;
        }
        assert!(Instant::now() < deadline, "Service Worker iframe fetch timed out");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(fallback_requests.lock().unwrap().is_empty());
}
