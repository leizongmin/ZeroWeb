// 刀192 常驻钉测（2026-12-05，wptfyi-dom）：共享原型 [[Set]] 分流防护（洞写者家族
// 收口）——页侧污染共享 Object.prototype（WPT window-named-properties-object t10/t11
// defineProperty setter 形）后，一切经 [[Set]] 的数组写在对应下标被分流（push spec 步骤
// 即 Set(O,k,E,true)——探针实证 push 亦分流）。shim 构建器/data 路径改走
// _zwSafePush（[[DefineOwnProperty]] 免分流）：gETB/document.scripts/qSA 集合槽位、
// HC 与 live 集合 ownKeys 键表、NodeList 代理 target 拷贝环。旧形态＝slot 洞 +
// Object.keys 抛 "undefined is not a valid property name"（k190 整页 crash 同族）。
// 边界钉：页面侧数组不代管（分流仍发生——realm 隔离域，k183 挂账）。
// 断言形状纪律同 part226-238：JSON dump 转义串形。
// https://tc39.es/ecma262/multipage/ordinary-and-exotic-object-behaviours.html#sec-ordinaryset

#[test]
fn test_polluted_proto_collection_integrity_k192_pins() {
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(crate::js_dom_bridge::generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    sandbox
        .execute(
            r#"
      var _k192 = {};
      function _cap(name, fn) {
        try { fn(); _k192[name] = 'NO-THROW'; } catch (e) { _k192[name] = e.name + ':' + String(e.message || '').slice(0, 80); }
      }
      // t10 形污染（共享 Object.prototype index key setter）——本引擎 iframe 与宿主
      // 共享 realm（k183 域），语料经子窗落点等价直达宿主原型。
      Object.defineProperty(Object.prototype, 1, { set: function () {} });
      _cap('pollutionLive', function () {
        var p = [];
        p[0] = 'a'; p[1] = 'b';
        if (p[1] !== undefined) throw new TypeError('page-side no longer diverts: ' + String(p[1]));
        // `in` 走全原型链（污染 accessor 本身使 `1 in p` 为真）——own 判用 hasOwnProperty
        if (Object.prototype.hasOwnProperty.call(p, '1')) throw new TypeError('page-side own slot landed');
      });
      _cap('getByTagColl', function () {
        var s1 = document.createElement('script');
        document.body.appendChild(s1);
        var s2 = document.createElement('script');
        document.body.appendChild(s2);
        var sc = document.getElementsByTagName('script');
        if (sc.length !== 2) throw new TypeError('len ' + sc.length);
        for (var i = 0; i < sc.length; i++) {
          if (!(i in sc)) throw new TypeError(i + ' hole');
          if (!sc[i] || sc[i].nodeType !== 1) throw new TypeError(i + ' slot');
        }
        var ok = Object.keys(sc);
        if (ok.length !== 2 || ok[0] !== '0' || ok[1] !== '1') throw new TypeError('okeys ' + JSON.stringify(ok));
      });
      _cap('docScriptsColl', function () {
        var ds = document.scripts;
        if (ds.length !== 2) throw new TypeError('len ' + ds.length);
        for (var i = 0; i < ds.length; i++) {
          if (!(i in ds)) throw new TypeError(i + ' hole');
          if (!ds[i] || ds[i].nodeType !== 1) throw new TypeError(i + ' slot');
        }
        Object.keys(ds); // k190 形 crash 面：ownKeys 枚举不得抛 undefined is not a valid property name
      });
      _cap('qsaNodeList', function () {
        var q = document.querySelectorAll('script');
        if (q.length !== 2) throw new TypeError('len ' + q.length);
        for (var i = 0; i < q.length; i++) {
          if (!(i in q)) throw new TypeError(i + ' hole');
          if (!q[i] || q[i].nodeType !== 1) throw new TypeError(i + ' slot');
        }
        var ok = Object.keys(q);
        if (ok.length !== 2) throw new TypeError('okeys ' + JSON.stringify(ok));
      });
      _cap('pushUnderPollution', function () {
        // shim 构建器路径（_zwSafePush）在污染下保持稠密——以 qSA 动态并入臂覆盖
        //（pending 合并环）：append 后集合即时可见且不生洞。
        var s3 = document.createElement('script');
        document.body.appendChild(s3);
        var q2 = document.querySelectorAll('script');
        if (q2.length !== 3) throw new TypeError('len ' + q2.length);
        for (var i = 0; i < q2.length; i++) {
          if (!(i in q2) || !q2[i]) throw new TypeError(i + ' hole/slot');
        }
        var ds2 = document.scripts;
        if (ds2.length !== 3) throw new TypeError('ds len ' + ds2.length);
        if (!(1 in ds2) || !ds2[1]) throw new TypeError('ds hole');
      });
      _cap('bodyLiveNL', function () {
        // R140 live childNodes 承载数组同步环（refresh 索引写）免分流——k192 判读
        // 时的 DIAG 面转常驻：body 子镜像 slot 稠密（无 undefined 值洞）。
        var sA = document.createElement('script');
        document.body.appendChild(sA);
        var bk = document.body.childNodes;
        if (bk.length !== 4) throw new TypeError('len ' + bk.length);
        for (var i = 0; i < bk.length; i++) {
          if (!bk[i] || bk[i].nodeType !== 1) throw new TypeError(i + ' slot ' + String(bk[i] && bk[i].tagName));
          if (String(bk[i].tagName) !== 'SCRIPT') throw new TypeError(i + ' tag ' + String(bk[i] && bk[i].tagName));
        }
        if (document.getElementsByTagName('script').length !== 4) throw new TypeError('gETB drift');
      });
      globalThis.__zwK192Pin = JSON.stringify(_k192);
    "#,
        )
        .unwrap();
    let raw = sandbox.execute("globalThis.__zwK192Pin").unwrap().value;
    // 边界钉：页面侧数组分流仍发生（shim 不代管页面数据——realm 隔离域）
    assert!(
        raw.contains("\"pollutionLive\":\"NO-THROW\""),
        "边界钉 页面侧分流保持：{}",
        raw
    );
    // 集合三面：gETB / document.scripts / qSA 槽位稠密 + ownKeys 完整
    assert!(
        raw.contains("\"getByTagColl\":\"NO-THROW\"")
            && raw.contains("\"docScriptsColl\":\"NO-THROW\"")
            && raw.contains("\"qsaNodeList\":\"NO-THROW\""),
        "集合三面：{}",
        raw
    );
    // 动态并入臂：污染下 push 构建路径零洞
    assert!(
        raw.contains("\"pushUnderPollution\":\"NO-THROW\""),
        "动态并入臂：{}",
        raw
    );
    // live childNodes 承载数组同步环：body 子镜像槽位稠密
    assert!(
        raw.contains("\"bodyLiveNL\":\"NO-THROW\""),
        "live childNodes 同步环：{}",
        raw
    );
}
