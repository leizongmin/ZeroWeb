#[test]
fn test_canvas_to_data_url_r2797() {
    // R2797：canvas slice 3——toDataURL（PNG 导出）。host png::Encoder 编码 pixel_buffer → csv 字节；
    // shim 转 Latin-1 → btoa → data:image/png;base64,。TDD：合法 PNG 签名（137,80,78,71,13,10,26,10）。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // fillRect red 后 toDataURL：data:image/png;base64, 前缀 + 非空 base64。
    sandbox
        .execute(
            "var c = document.createElement('canvas'); c.width=3; c.height=3;\
             var cx = c.getContext('2d'); cx.fillStyle='red'; cx.fillRect(0,0,3,3);\
             globalThis.__url = c.toDataURL();",
        )
        .unwrap();
    assert_eq!(
        sandbox
            .execute("globalThis.__url.slice(0, 'data:image/png;base64,'.length) === 'data:image/png;base64,'")
            .unwrap()
            .value,
        "true",
        "toDataURL 应返 data:image/png;base64, 前缀"
    );
    // base64 部分 → atob 解码 → 检 PNG 签名（\\x89 P N G \\r \\n \\x1a \\n = 137,80,78,71,13,10,26,10）。
    sandbox
        .execute(
            "var b = atob(globalThis.__url.split(',')[1]);\
             globalThis.__sig = b.charCodeAt(0)+','+b.charCodeAt(1)+','+b.charCodeAt(2)+','+b.charCodeAt(3)+','+b.charCodeAt(4)+','+b.charCodeAt(5)+','+b.charCodeAt(6)+','+b.charCodeAt(7);\
             globalThis.__len = b.length;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__sig)").unwrap().value,
        "137,80,78,71,13,10,26,10",
        "解码后须为合法 PNG 签名"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__len > 0)").unwrap().value,
        "true",
        "PNG 非空"
    );
    // toDataURL 与无绘制（空白）canvas 的 PNG 不同（内容反映绘制）——两 URL 不同。
    sandbox
        .execute("globalThis.__blank = document.createElement('canvas').toDataURL();")
        .unwrap();
    // 注：空白 canvas（默认 300×150）比 3×3 大得多，PNG 不同。验证两者不同（内容/尺寸差异）。
    assert_eq!(
        sandbox
            .execute("String(globalThis.__blank !== globalThis.__url)")
            .unwrap()
            .value,
        "true"
    );
    // toDataURL 在未 getContext 的 canvas 上可调用（惰性创建 ctx）。
    assert_eq!(
        sandbox
            .execute("document.createElement('canvas').toDataURL().slice(0,5)")
            .unwrap()
            .value,
        "data:"
    );
}

#[test]
fn test_canvas_to_blob_r3296() {
    // R3296：canvas.toBlob——异步 PNG Blob 导出（HTMLCanvasElement proxy get-trap 路径）。
    // 镜像 R2797 toDataURL 的 host PNG 编码，但产物为 Blob 经 callback 异步派发（spec：返 undefined，
    // callback(blob|null) 在 microtask 触发）。复用 toDataURL 编码 → Uint8Array → Blob(type:'image/png')。
    // sandbox 每 execute 末 drain microtask（perform_microtask_checkpoint）→ callback 在下一 execute 内触发。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // toBlob 返 undefined（spec 非 Promise）+ callback 经 microtask 异步派发 Blob。
    let ret = sandbox
        .execute(
            "var c = document.createElement('canvas'); c.width=3; c.height=3;\
             var cx = c.getContext('2d'); cx.fillStyle='red'; cx.fillRect(0,0,3,3);\
             globalThis.__ret = c.toBlob(function(b){ globalThis.__blob = b; });",
        )
        .unwrap();
    assert_eq!(ret.value, "undefined", "toBlob 须返 undefined（spec 非 Promise）");
    // microtask 在本 execute 末 drain → callback 已触发，__blob 已设。
    sandbox.execute("globalThis.__noop = 1;").unwrap(); // 触发 microtask drain（callback 注册在 Promise.resolve().then）
    assert_eq!(
        sandbox.execute("String(globalThis.__blob != null)").unwrap().value,
        "true",
        "toBlob callback 须派发非 null Blob"
    );
    // Blob.type='image/png' + size>0（PNG 非空）。
    assert_eq!(
        sandbox.execute("globalThis.__blob.type").unwrap().value,
        "image/png",
        "Blob.type 须为 'image/png'"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__blob.size > 0)").unwrap().value,
        "true",
        "Blob.size 须 >0（PNG 非空）"
    );
    // arrayBuffer() 解码 → PNG 签名（\\x89 P N G \\r \\n \\x1a \\n）。
    sandbox
        .execute(
            "globalThis.__sig = null;\
             globalThis.__blob.arrayBuffer().then(function(buf){\
               var u = new Uint8Array(buf);\
               globalThis.__sig = u[0]+','+u[1]+','+u[2]+','+u[3]+','+u[4]+','+u[5]+','+u[6]+','+u[7];\
             });",
        )
        .unwrap();
    sandbox.execute("globalThis.__noop2 = 1;").unwrap(); // drain arrayBuffer() Promise
    assert_eq!(
        sandbox.execute("String(globalThis.__sig)").unwrap().value,
        "137,80,78,71,13,10,26,10",
        "arrayBuffer() 须解码为合法 PNG 签名（137,80,78,71,13,10,26,10）"
    );
    // 无 ctx（未 getContext）canvas → spec real-browser 行为：惰性建 ctx 产空白 PNG（callback 非 null），
    // 与 toDataURL 在无 ctx canvas 上返有效 `data:image/png;base64,` 同语义。验证 callback 得 Blob + PNG 签名。
    sandbox
        .execute(
            "globalThis.__blankBlob = 'pending';\
             document.createElement('canvas').toBlob(function(b){ globalThis.__blankBlob = b; });",
        )
        .unwrap();
    sandbox.execute("globalThis.__noop3 = 1;").unwrap(); // drain microtask
    assert_eq!(
        sandbox
            .execute("String(globalThis.__blankBlob != null && globalThis.__blankBlob !== 'pending')")
            .unwrap()
            .value,
        "true",
        "无 ctx canvas → 惰性建 ctx 产 Blob（spec real-browser 行为，镜像 toDataURL）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__blankBlob.type").unwrap().value,
        "image/png",
        "惰性 ctx canvas Blob.type='image/png'"
    );
}

/// s329（html-semantics M2）：canvas bitmap 无像素（宽/高 0）→ toDataURL 恒返
/// 'data:,' + toBlob callback 收 null（异步）。此前缺位时 0 尺寸位图仍被 host
/// 编码成真 PNG（WPT toDataURL.zero{width,size,height} + toBlob.null 四页断言
/// 面）。零臂按属性即时读——动态 c.width=0（toBlob.null 复跑段）同臂；origin-
/// clean 门在零臂之前（spec 步骤序，s247 面）。toBlob 零臂在惰性建 ctx 之前
///（0 尺寸不入 host）。
/// https://html.spec.whatwg.org/multipage/canvas.html#dom-canvas-todataurl
/// https://html.spec.whatwg.org/multipage/canvas.html#dom-canvas-toblob
#[test]
fn test_canvas_zero_dim_todataurl_datablob_s329() {
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><canvas id='zw' width='0'></canvas>\
         <canvas id='zh' height='0'></canvas>\
         <canvas id='zb' width='100' height='0'></canvas></body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ① width='0'（height 缺省 300）→ 'data:,'（toDataURL.zerowidth 形）。
    // ② height='0'（width 缺省 300）→ 'data:,'（toDataURL.zeroheight 形）。
    sandbox
        .execute(
            "var zw = document.getElementById('zw');\
             var zh = document.getElementById('zh');\
             globalThis.__zwU = zw.toDataURL();\
             globalThis.__zhU = zh.toDataURL();",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__zwU").unwrap().value,
        "data:,",
        "width=0 canvas toDataURL 恒 'data:,（spec bitmap 无像素臂）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__zhU").unwrap().value,
        "data:,",
        "height=0 canvas toDataURL 恒 'data:,（width 缺省 300 不触零臂）"
    );

    // ③ toBlob 于 height=0（toBlob.null 起手形）→ callback 收 null（异步派发）
    // + 返 undefined；零臂在惰性建 ctx 之前（host 零尺寸位图不入）。
    sandbox
        .execute(
            "var zb = document.getElementById('zb');\
             globalThis.__zbRet = zb.toBlob(function(b){ globalThis.__zbBlob = b; });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__zbRet)").unwrap().value,
        "undefined",
        "toBlob 零尺寸画布仍返 undefined（spec 非 Promise）"
    );
    sandbox.execute("globalThis.__noopS329 = 1;").unwrap(); // drain microtask
    assert_eq!(
        sandbox.execute("String(globalThis.__zbBlob === null)").unwrap().value,
        "true",
        "toBlob 零尺寸画布 callback 收 null（spec result=null）"
    );

    // ④ 动态置零（toBlob.null 复跑段同臂）：正常画布 getContext 绘制后
    // c.width = 0 → toDataURL 属性即时读回 'data:,（零臂读内容属性）。
    sandbox
        .execute(
            "var c = document.createElement('canvas'); c.width = 50; c.height = 50;\
             c.getContext('2d').fillRect(0, 0, 10, 10);\
             globalThis.__dynBefore = c.toDataURL().slice(0, 5);\
             c.width = 0;\
             globalThis.__dynAttr = c.getAttribute('width');\
             globalThis.__dynAfter = c.toDataURL();",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("globalThis.__dynBefore").unwrap().value,
        "data:",
        "置零前 toDataURL 仍产 PNG data URL"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__dynAttr)").unwrap().value,
        "0",
        "width IDL setter 反射内容属性（零臂属性即时读的前提）"
    );
    assert_eq!(
        sandbox.execute("globalThis.__dynAfter").unwrap().value,
        "data:,",
        "动态置零后 toDataURL 恒 'data:,（属性即时读同臂）"
    );
}

#[test]
fn test_canvas_slice4_r2798() {
    // R2798：canvas slice 4——off-DOM 2D 表面补全（putImageData / globalCompositeOperation / shadow）。
    // 经核验三项均真写 pixel_buffer（非仅记 primitives）：
    // ① putImageData：put_image_data 1:1 copy_from_slice 写 pixel_buffer（get_imageData 对偶）；
    // ② globalCompositeOperation：host 持 state（save/restore 含），composite_pixel 在 rect-blit/stroke 消费
    //    （path-based fill 不消费——已知限制）；本测验证状态往返（default + set/get）；
    // ③ shadow：fill() 经 draw_shadow_path 偏移栅格到 pixel_buffer，offset 处可读得 shadowColor。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ── ① putImageData：写自定义 RGBA → getImageData 读回一致（pixel 0 与 pixel 3）。
    sandbox
        .execute(
            "var c = document.createElement('canvas'); c.width=2; c.height=2;\
             var cx = c.getContext('2d');\
             var im = cx.getImageData(0,0,2,2);\
             im.data[0]=10; im.data[1]=20; im.data[2]=30; im.data[3]=255;\
             im.data[4]=40; im.data[5]=50; im.data[6]=60; im.data[7]=255;\
             im.data[8]=70; im.data[9]=80; im.data[10]=90; im.data[11]=255;\
             im.data[12]=100; im.data[13]=110; im.data[14]=120; im.data[15]=255;\
             cx.putImageData(im, 0, 0);\
             globalThis.__back = cx.getImageData(0,0,2,2);",
        )
        .unwrap();
    assert_eq!(
        sandbox
            .execute("[__back.data[0],__back.data[1],__back.data[2],__back.data[3]].join(',')")
            .unwrap()
            .value,
        "10,20,30,255",
        "putImageData 写入后 getImageData 读回须一致（pixel 0）"
    );
    assert_eq!(
        sandbox
            .execute("[__back.data[12],__back.data[13],__back.data[14],__back.data[15]].join(',')")
            .unwrap()
            .value,
        "100,110,120,255",
        "putImageData 写入后 getImageData 读回须一致（pixel 3）"
    );

    // ── ② globalCompositeOperation：default 'source-over' + set/get 往返（状态真实）。
    sandbox
        .execute(
            "var c2 = document.createElement('canvas');\
             globalThis.__cx2 = c2.getContext('2d');\
             globalThis.__def = __cx2.globalCompositeOperation;\
             __cx2.globalCompositeOperation = 'lighter';\
             globalThis.__g1 = __cx2.globalCompositeOperation;\
             __cx2.globalCompositeOperation = 'multiply';\
             globalThis.__g2 = __cx2.globalCompositeOperation;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__def)").unwrap().value,
        "source-over",
        "globalCompositeOperation 默认 source-over"
    );
    assert_eq!(sandbox.execute("String(globalThis.__g1)").unwrap().value, "lighter");
    assert_eq!(sandbox.execute("String(globalThis.__g2)").unwrap().value, "multiply");

    // ── ③ shadow：fillRect green + shadowColor red + shadowOffsetX=5。
    // fill 区 [0,10]×[0,10]；shadow 偏移后 [5,15]×[0,10]。(12,2) 仅 shadow 区→red；(2,2) fill-only→green
    // （fill 先画 shadow 再画 fill，重叠区 [5,10] 被 green 覆盖）。
    sandbox
        .execute(
            "var c3 = document.createElement('canvas'); c3.width=30; c3.height=20;\
             var cx3 = c3.getContext('2d');\
             cx3.shadowColor='rgba(255,0,0,255)'; cx3.shadowOffsetX=5;\
             cx3.fillStyle='#00ff00'; cx3.fillRect(0,0,10,10);\
             globalThis.__sh = cx3.getImageData(12,2,1,1);\
             globalThis.__fi = cx3.getImageData(2,2,1,1);",
        )
        .unwrap();
    assert_eq!(
        sandbox
            .execute("[__sh.data[0],__sh.data[1],__sh.data[2],__sh.data[3]].join(',')")
            .unwrap()
            .value,
        "255,0,0,255",
        "shadow 偏移处须为 shadowColor（draw_shadow_path 栅格到 pixel_buffer）"
    );
    assert_eq!(
        sandbox
            .execute("[__fi.data[0],__fi.data[1],__fi.data[2],__fi.data[3]].join(',')")
            .unwrap()
            .value,
        "0,255,0,255",
        "fill 区须为 fillStyle（fill 画在 shadow 之上覆盖重叠）"
    );
}

#[test]
fn test_canvas_draw_image_r2799() {
    // R2799：canvas slice 5——drawImage（图像合成到 canvas，3 spec 重载）。host draw_image* 已存在且
    // 真写 pixel_buffer（draw_image_sized：最近邻采样 + transform + source-over alpha 混合 + global_alpha）。
    // shim 源限 canvas 元素（canvas-to-canvas，经源 getImageData 取全 RGBA wire）；HTMLImageElement defer。
    // TDD：drawImage(image,dx,dy) 源 red→dst 读回 red / drawImageScaled 1×1→3×3 / drawImageSliced 切片 sx。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ── drawImage(image, dx, dy)：src 2×2 red → dst 4×4 at (1,1)。覆盖 dst (1,1)..(2,2)；(0,0) 透明。
    sandbox
        .execute(
            "var s1 = document.createElement('canvas'); s1.width=2; s1.height=2;\
             var sc1 = s1.getContext('2d'); sc1.fillStyle='red'; sc1.fillRect(0,0,2,2);\
             var d1 = document.createElement('canvas'); d1.width=4; d1.height=4;\
             var dc1 = d1.getContext('2d'); dc1.drawImage(s1, 1, 1);\
             globalThis.__a_hit = dc1.getImageData(1,1,1,1);\
             globalThis.__a_miss = dc1.getImageData(0,0,1,1);",
        )
        .unwrap();
    assert_eq!(
        sandbox
            .execute("[__a_hit.data[0],__a_hit.data[1],__a_hit.data[2],__a_hit.data[3]].join(',')")
            .unwrap()
            .value,
        "255,0,0,255",
        "drawImage(image,dx,dy) 源 red 须栅格到 dst"
    );
    assert_eq!(
        sandbox
            .execute("[__a_miss.data[0],__a_miss.data[1],__a_miss.data[2],__a_miss.data[3]].join(',')")
            .unwrap()
            .value,
        "0,0,0,0",
        "drawImage 区外须保持透明"
    );

    // ── drawImageScaled(image, dx, dy, dw, dh)：src 1×1 green → dst 缩放到 3×3。(2,2) 须 green。
    sandbox
        .execute(
            "var s2 = document.createElement('canvas'); s2.width=1; s2.height=1;\
             var sc2 = s2.getContext('2d'); sc2.fillStyle='#00ff00'; sc2.fillRect(0,0,1,1);\
             var d2 = document.createElement('canvas'); d2.width=4; d2.height=4;\
             var dc2 = d2.getContext('2d'); dc2.drawImage(s2, 0, 0, 3, 3);\
             globalThis.__b = dc2.getImageData(2,2,1,1);",
        )
        .unwrap();
    assert_eq!(
        sandbox
            .execute("[__b.data[0],__b.data[1],__b.data[2],__b.data[3]].join(',')")
            .unwrap()
            .value,
        "0,255,0,255",
        "drawImageScaled 1×1→3×3 须缩放栅格"
    );

    // ── drawImageSliced(image, sx,sy,sw,sh, dx,dy,dw,dh)：src 2×1（(0,0)red / (1,0)green）。
    // 切片 (0,0,1,1)→dst(0,0,2,2) red；切片 (1,0,1,1)→dst(2,0,2,2) green。证明 sx 被采样。
    sandbox
        .execute(
            "var s3 = document.createElement('canvas'); s3.width=2; s3.height=1;\
             var sc3 = s3.getContext('2d');\
             var im3 = sc3.getImageData(0,0,2,1);\
             im3.data[0]=255; im3.data[1]=0; im3.data[2]=0; im3.data[3]=255;\
             im3.data[4]=0; im3.data[5]=255; im3.data[6]=0; im3.data[7]=255;\
             sc3.putImageData(im3, 0, 0);\
             var d3 = document.createElement('canvas'); d3.width=4; d3.height=4;\
             var dc3 = d3.getContext('2d');\
             dc3.drawImage(s3, 0,0,1,1, 0,0,2,2);\
             dc3.drawImage(s3, 1,0,1,1, 2,0,2,2);\
             globalThis.__c_red = dc3.getImageData(0,0,1,1);\
             globalThis.__c_green = dc3.getImageData(2,0,1,1);",
        )
        .unwrap();
    assert_eq!(
        sandbox
            .execute("[__c_red.data[0],__c_red.data[1],__c_red.data[2],__c_red.data[3]].join(',')")
            .unwrap()
            .value,
        "255,0,0,255",
        "drawImageSliced 切片 (0,0) red 须栅格"
    );
    assert_eq!(
        sandbox
            .execute("[__c_green.data[0],__c_green.data[1],__c_green.data[2],__c_green.data[3]].join(',')")
            .unwrap()
            .value,
        "0,255,0,255",
        "drawImageSliced 切片 sx=1 须采样 (1,0) green"
    );
}

#[test]
fn test_document_metadata_r2800() {
    // R2800：document 元数据属性——title（get/set，纯 JS）+ URL/documentURI（= location.href）+ referrer（''）。
    // title getter 首访读 querySelector('title').textContent（空白折叠）+ 缓存；setter 仅缓存（不写回 host DOM）。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config.clone()).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    // 含 <title> 多空白文本的 HTML（验 getter 空白折叠）。
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><head><title>  Hello   World  </title></head><body></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // title getter：从 <title> 读 + 空白折叠（"Hello World"，非 "  Hello   World  "）。
    assert_eq!(
        sandbox.execute("String(document.title)").unwrap().value,
        "Hello World",
        "document.title getter 须读 <title> 并空白折叠"
    );
    // title setter + 读回（in-JS 缓存）。
    sandbox
        .execute("document.title = 'New Title'; globalThis.__t1 = document.title;")
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__t1)").unwrap().value,
        "New Title",
        "document.title setter 须缓存并可读回"
    );
    // set 空串。
    sandbox
        .execute("document.title = ''; globalThis.__t2 = document.title;")
        .unwrap();
    assert_eq!(sandbox.execute("String(globalThis.__t2)").unwrap().value, "");

    // URL / documentURI = location.href；referrer = ''。
    sandbox
        .execute(
            "globalThis.__url = document.URL;\
             globalThis.__uri = document.documentURI;\
             globalThis.__ref = document.referrer;\
             globalThis.__loc = location.href;",
        )
        .unwrap();
    assert_eq!(
        sandbox
            .execute("String(globalThis.__url === globalThis.__loc)")
            .unwrap()
            .value,
        "true",
        "document.URL 须 === location.href"
    );
    assert_eq!(
        sandbox
            .execute("String(globalThis.__uri === globalThis.__loc)")
            .unwrap()
            .value,
        "true",
        "document.documentURI 须 === location.href"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__ref)").unwrap().value,
        "",
        "document.referrer 须为空串（无 referrer 追踪）"
    );

    // 无 <title> 的 HTML → title 为空串（无 title 元素）。用独立 fresh sandbox（避免缓存干扰）。
    let mut sandbox2 = V8Sandbox::with_config(config).unwrap();
    sandbox2.execute(generate_js_dom_shim()).unwrap();
    let dom_html2: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let mutations2: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let page_url2: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(
        &mut sandbox2,
        &mutations2,
        &dom_html2,
        &page_url2,
        &canvas_registry,
        None,
    );
    assert_eq!(
        sandbox2.execute("String(document.title)").unwrap().value,
        "",
        "无 <title> 元素时 document.title 须为空串"
    );
}

#[test]
fn test_element_focus_active_element_r2801() {
    // R2801：element.focus()/blur() + document.activeElement（焦点状态追踪，纯 JS）。Proxy get trap 返回
    // focus/blur 函数操作 _activeElKey；activeElement getter 返 _proxyCache[_activeElKey] || body。
    // proxy 经 _proxyCache 缓存，故 activeElement 与原引用同对象（=== 成立）。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><input id='i' value='x'><button id='b'>ok</button></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // 默认 activeElement === body（无焦点回落）。
    assert_eq!(
        sandbox
            .execute("String(document.activeElement === document.body)")
            .unwrap()
            .value,
        "true",
        "默认 document.activeElement 须 === document.body"
    );
    // input.focus() → activeElement === input（同引用）。
    sandbox
        .execute(
            "globalThis.__i = document.getElementById('i');\
             globalThis.__i.focus();",
        )
        .unwrap();
    assert_eq!(
        sandbox
            .execute("String(document.activeElement === globalThis.__i)")
            .unwrap()
            .value,
        "true",
        "input.focus() 后 activeElement 须 === input"
    );
    // 跨元素切换：button.focus() → activeElement === button。
    sandbox
        .execute(
            "globalThis.__b = document.getElementById('b');\
             globalThis.__b.focus();",
        )
        .unwrap();
    assert_eq!(
        sandbox
            .execute("String(document.activeElement === globalThis.__b)")
            .unwrap()
            .value,
        "true",
        "button.focus() 后 activeElement 须切换到 button"
    );
    // blur() → activeElement 回落 body。
    sandbox.execute("globalThis.__b.blur();").unwrap();
    assert_eq!(
        sandbox
            .execute("String(document.activeElement === document.body)")
            .unwrap()
            .value,
        "true",
        "button.blur() 后 activeElement 须回落 body"
    );
    // blur 非当前焦点元素不影响 activeElement：input.blur()（非 active）后 activeElement 仍 body。
    sandbox.execute("globalThis.__i.blur();").unwrap();
    assert_eq!(
        sandbox
            .execute("String(document.activeElement === document.body)")
            .unwrap()
            .value,
        "true",
        "blur 非当前焦点元素不影响 activeElement"
    );
}

/// R3254-M7'：页面 JS focus()/blur() 必须产生 `FocusChanged` mutation（宿主同步
/// retained 焦点状态 + 焦点回执——shim 已派发 DOM 事件，宿主不再重复派发）。
#[test]
fn test_js_focus_emits_focus_changed_mutation() {
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><input id='i'><button id='b'>ok</button></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    sandbox
        .execute(
            "globalThis.__i = document.getElementById('i');\
             globalThis.__i.focus();",
        )
        .unwrap();
    let recorded = mutations.lock().unwrap().clone();
    assert_eq!(
        recorded,
        vec![DomMutation::FocusChanged {
            selector: Some("#i".to_string())
        }],
        "JS focus() 必须产生 FocusChanged mutation"
    );

    mutations.lock().unwrap().clear();
    // 测试内 drain → 同步 bump drain 代际（增量视图链前提，见 MUT_DRAIN_GEN）。
    crate::js_dom_bridge::bump_mut_drain_gen();
    sandbox.execute("globalThis.__i.blur();").unwrap();
    let recorded = mutations.lock().unwrap().clone();
    assert_eq!(
        recorded,
        vec![DomMutation::FocusChanged { selector: None }],
        "JS blur() 必须产生 FocusChanged(None) mutation"
    );

    // blur 后重新 focus 是焦点真变（1 个 mutation）；已聚焦元素重复 focus() 是 no-op
    //（spec：不重派 focus）——不额外产生 mutation。
    mutations.lock().unwrap().clear();
    // 测试内 drain → 同步 bump drain 代际（增量视图链前提，见 MUT_DRAIN_GEN）。
    crate::js_dom_bridge::bump_mut_drain_gen();
    sandbox
        .execute(
            "globalThis.__i.focus();\
             globalThis.__i.focus();",
        )
        .unwrap();
    assert_eq!(
        mutations.lock().unwrap().len(),
        1,
        "已聚焦元素重复 focus() 不得重复产生 FocusChanged"
    );
}

#[test]
fn test_document_create_event_r2802() {
    // R2802：document.createEvent + initCustomEvent（legacy 合成事件工厂）。createEvent 映射 type→现有构造器
    //（Event/CustomEvent/KeyboardEvent）返 new X('')，initEvent/initCustomEvent 填充。复用 R2779 事件构造器。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // createEvent('Event') instanceof Event + initEvent 设 type/bubbles/cancelable。
    sandbox
        .execute(
            "var e = document.createEvent('Event');\
             globalThis.__isEvt = (e instanceof Event);\
             e.initEvent('click', true, false);\
             globalThis.__t = e.type; globalThis.__b = e.bubbles; globalThis.__c = e.cancelable;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__isEvt)").unwrap().value,
        "true",
        "createEvent('Event') instanceof Event"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__t)").unwrap().value,
        "click",
        "initEvent 设 type"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__b)").unwrap().value,
        "true",
        "initEvent 设 bubbles"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__c)").unwrap().value,
        "false",
        "initEvent 设 cancelable"
    );

    // createEvent('CustomEvent') instanceof CustomEvent + initCustomEvent 设 detail。
    sandbox
        .execute(
            "var ce = document.createEvent('CustomEvent');\
             globalThis.__isCe = (ce instanceof CustomEvent) && (ce instanceof Event);\
             ce.initCustomEvent('foo', false, true, {a: 1});\
             globalThis.__ct = ce.type; globalThis.__cb = ce.bubbles; globalThis.__cc = ce.cancelable;\
             globalThis.__cd = ce.detail.a;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__isCe)").unwrap().value,
        "true",
        "createEvent('CustomEvent') instanceof CustomEvent & Event"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__ct)").unwrap().value,
        "foo",
        "initCustomEvent 设 type"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__cb)").unwrap().value,
        "false",
        "initCustomEvent 设 bubbles"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__cc)").unwrap().value,
        "true",
        "initCustomEvent 设 cancelable"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__cd)").unwrap().value,
        "1",
        "initCustomEvent 设 detail"
    );

    // 大小写不敏感 + spec 别名（HTMLEvents / Events → Event）。
    sandbox
        .execute(
            "var h = document.createEvent('HTMLEvents'); h.initEvent('x', true, false);\
             var ev = document.createEvent('Events'); ev.initEvent('y', false, false);\
             var ceu = document.createEvent('CustomEvent'); ceu.initCustomEvent('z', true, false, 9);\
             globalThis.__h = h.type; globalThis.__ev = ev.type; globalThis.__ceu = ceu.detail;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__h)").unwrap().value,
        "x",
        "createEvent('HTMLEvents') → Event"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__ev)").unwrap().value,
        "y",
        "createEvent('Events') → Event"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__ceu)").unwrap().value,
        "9",
        "createEvent('CustomEvent') + initCustomEvent detail"
    );

    // dispatch 烟雾：createEvent + initEvent + dispatchEvent 触发 listener。
    sandbox
        .execute(
            "globalThis.__hits = 0;\
             var el = document.createElement('div');\
             el.addEventListener('ping', function () { globalThis.__hits++; });\
             var pe = document.createEvent('Event'); pe.initEvent('ping', false, false);\
             el.dispatchEvent(pe);",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__hits)").unwrap().value,
        "1",
        "createEvent + initEvent + dispatchEvent 须触发 listener"
    );
}

#[test]
fn test_document_tree_walker_r2803() {
    // R2803：document.createTreeWalker / createNodeIterator + NodeFilter（DOM 子树遍历器）。
    // eager pre-order 经 childNodes 递归；whatToShow 掩码 + acceptNode FILTER_ACCEPT/REJECT/SKIP 子树语义。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><div id=r><p>a</p><span>b</span><i>c</i></div></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    sandbox
        .execute(
            "var root = document.getElementById('r'); var n;\
             var w = document.createTreeWalker(root, NodeFilter.SHOW_ELEMENT);\
             var tags = []; while ((n = w.nextNode())) tags.push(n.tagName);\
             globalThis.__tags = tags.join(',');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__tags)").unwrap().value,
        "P,SPAN,I",
        "SHOW_ELEMENT 须深度优先文档序（R83 spec 纠正：TreeWalker 首步越过 root——currentNode=root 已位于 root）"
    );

    // SHOW_TEXT：文本节点序（trim 空白保安全）。
    sandbox
        .execute(
            "var w2 = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);\
             var texts = []; while ((n = w2.nextNode())) texts.push(String(n.nodeValue));\
             globalThis.__texts = texts.map(function(t){return t.trim();}).filter(Boolean).join(',');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__texts)").unwrap().value,
        "a,b,c",
        "SHOW_TEXT 须文本节点序 a,b,c"
    );

    // FILTER_REJECT 剪子树：reject span 元素 → span 与其文本 'b' 均不出现。
    sandbox
        .execute(
            "var rej = [];\
             var w3 = document.createTreeWalker(root, NodeFilter.SHOW_ALL, function (node) {\
               if (node.nodeType === 1 && node.tagName === 'SPAN') return NodeFilter.FILTER_REJECT;\
               return NodeFilter.FILTER_ACCEPT;\
             });\
             while ((n = w3.nextNode())) rej.push(n);\
             globalThis.__rejHasSpan = rej.some(function (x) { return x.nodeType === 1 && x.tagName === 'SPAN'; });\
             globalThis.__rejHasB = rej.some(function (x) { return x.nodeType === 3 && x.nodeValue === 'b'; });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__rejHasSpan)").unwrap().value,
        "false",
        "FILTER_REJECT span 须排除 span 元素"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__rejHasB)").unwrap().value,
        "false",
        "FILTER_REJECT span 须剪子树（文本 b 一并排除）"
    );

    // FILTER_SKIP 跳节点保留子树：skip span 元素 → span 不出现，但其文本 'b' 出现。
    sandbox
        .execute(
            "var skp = [];\
             var w4 = document.createTreeWalker(root, NodeFilter.SHOW_ALL, function (node) {\
               if (node.nodeType === 1 && node.tagName === 'SPAN') return NodeFilter.FILTER_SKIP;\
               return NodeFilter.FILTER_ACCEPT;\
             });\
             while ((n = w4.nextNode())) skp.push(n);\
             globalThis.__skpHasSpan = skp.some(function (x) { return x.nodeType === 1 && x.tagName === 'SPAN'; });\
             globalThis.__skpHasB = skp.some(function (x) { return x.nodeType === 3 && x.nodeValue === 'b'; });",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__skpHasSpan)").unwrap().value,
        "false",
        "FILTER_SKIP span 须排除 span 元素"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__skpHasB)").unwrap().value,
        "true",
        "FILTER_SKIP span 须保留子树（文本 b 出现）"
    );

    // previousNode 反向 + NodeIterator 与 TreeWalker 同序。
    sandbox
        .execute(
            "var wb = document.createTreeWalker(root, NodeFilter.SHOW_ELEMENT);\
             var fwd = []; while ((n = wb.nextNode())) fwd.push(n.tagName);\
             var back = []; while ((n = wb.previousNode())) back.push(n.tagName);\
             globalThis.__back = back.join(',');\
             var it = document.createNodeIterator(root, NodeFilter.SHOW_ELEMENT);\
             var itags = []; while ((n = it.nextNode())) itags.push(n.tagName);\
             globalThis.__itags = itags.join(',');",
        )
        .unwrap();
    // nextNode 走到末尾后 previousNode 逆向：倒数第二起（末节点无前驱时不返自身）。
    // 至少验证 NodeIterator 与 TreeWalker 同序 + previousNode 返非空。
    assert_eq!(
        sandbox.execute("String(globalThis.__itags)").unwrap().value,
        "DIV,P,SPAN,I",
        "NodeIterator 迭代集合含 root（区别 TreeWalker——R83 spec 区分：iterator 指针初始在 root 前首步返 root；walker currentNode=root 已位于 root 首步越过）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__back.length > 0)").unwrap().value,
        "true",
        "previousNode 须可逆向遍历"
    );
}

#[test]
fn test_tree_walker_hierarchical_methods_r3257() {
    // R3257（DOM §4.2.6）：TreeWalker 层级方法 parentNode/firstChild/lastChild/nextSibling/previousSibling。
    // R2803 仅落 nextNode/previousNode（与 NodeIterator 共用）；本片补 TreeWalker 专属层级方法，并确认
    // NodeIterator 不暴露这些方法（spec §4.2.5）。树：div#r > [P, SPAN, I > EM]（文本叶 "a"/"b"/"c"）。
    // SHOW_ELEMENT 下 accepted pre-order = [DIV, P, SPAN, I, EM]，parentAcceptedIdx = [-1, 0, 0, 0, 3]。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><div id=r><p>a</p><span>b</span><i><em>c</em></i></div></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // 层级导航序列（每 walker 独立）：firstChild/nextSibling/parentNode/lastChild/previousSibling。
    // ① DIV(firstChild)→P；P(nextSibling)→SPAN；SPAN(nextSibling)→I；I(firstChild)→EM；EM(parentNone? 否，parentNode)→I。
    sandbox
        .execute(
            "var root = document.getElementById('r');\
             var w = document.createTreeWalker(root, NodeFilter.SHOW_ELEMENT);\
             globalThis.__p1 = [\
               w.firstChild().tagName,       /* P（DIV 首子）*/\
               w.nextSibling().tagName,      /* SPAN */\
               w.nextSibling().tagName,      /* I */\
               w.firstChild().tagName,       /* EM（I 子）*/\
               w.parentNode().tagName        /* 回 I */\
             ].join(',');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__p1)").unwrap().value,
        "P,SPAN,I,EM,I",
        "firstChild/nextSibling/firstChild/parentNode 层级导航"
    );

    // ② lastChild(DIV)=I（P/SPAN/I 中末直接 filtered-子）；随后 firstChild(I)=EM。
    sandbox
        .execute(
            "var w2 = document.createTreeWalker(root, NodeFilter.SHOW_ELEMENT);\
             globalThis.__p2 = [\
               w2.lastChild().tagName,      /* I（DIV 末直接 filtered-子）*/\
               w2.firstChild().tagName      /* EM（I 的首子，currentNode 已在 I）*/\
             ].join(',');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__p2)").unwrap().value,
        "I,EM",
        "lastChild(DIV)=I，随后 firstChild(I)=EM"
    );

    // ③ 边界 null：EM 是叶（firstChild=null）；I 无 nextSibling（末子）；P 无 previousSibling（首子）；DIV 无 parentNode（root）。
    sandbox
        .execute(
            "var w3 = document.createTreeWalker(root, NodeFilter.SHOW_ELEMENT);\
             w3.firstChild();               /* P */\
             globalThis.__p3 = [\
               (w3.previousSibling() === null) ? 'null' : 'has',  /* P 首子无前兄 */\
               w3.nextSibling().tagName,     /* SPAN（重新从 P 取 nextSibling）*/\
               (document.createTreeWalker(root, NodeFilter.SHOW_ELEMENT).parentNode() === null) ? 'null' : 'has'\
                 /* fresh walker at DIV，parentNode=null（root 无 accepted 祖先）*/\
             ].join(',');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__p3)").unwrap().value,
        "null,SPAN,null",
        "边界：P 无 previousSibling；fresh walker(DIV) parentNode=null"
    );

    // ④ previousSibling：从 SPAN 回到 P。
    sandbox
        .execute(
            "var w4 = document.createTreeWalker(root, NodeFilter.SHOW_ELEMENT);\
             w4.firstChild();        /* P */\
             w4.nextSibling();       /* SPAN */\
             globalThis.__ps = w4.previousSibling().tagName;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__ps)").unwrap().value,
        "P",
        "previousSibling SPAN→P"
    );

    // ⑤ nextNode 在层级移动后续接（idx 同步）：firstChild→P 后 nextNode→SPAN。
    sandbox
        .execute(
            "var w5 = document.createTreeWalker(root, NodeFilter.SHOW_ELEMENT);\
             w5.firstChild();        /* P，idx=1 */\
             globalThis.__nn = w5.nextNode().tagName;  /* idx=2 → SPAN */",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__nn)").unwrap().value,
        "SPAN",
        "层级移动后 nextNode 续接（idx 同步）"
    );

    // ⑥ NodeIterator 不暴露层级方法（spec §4.2.5）。
    sandbox.execute("globalThis.__niHas = (typeof document.createNodeIterator(root, NodeFilter.SHOW_ELEMENT).parentNode === 'function');").unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__niHas)").unwrap().value,
        "false",
        "NodeIterator 无 parentNode（层级方法仅 TreeWalker）"
    );
}

#[test]
fn test_selection_range_r2804() {
    // R2804：window.getSelection + Selection 单例 + document.createRange + Range（文本选择/编辑器/copy-paste）。
    // headless 无真选择——Selection 默认空（rangeCount=0/isCollapsed=true/toString=''/type='None'）。
    // Range.toString 精确覆盖 selectNode*/同文本节点 setStart·setEnd。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><div id=r><p>hello</p><span>world</span></div></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // Selection 单例：window.getSelection() === window.getSelection()（同一对象）。
    sandbox
        .execute("globalThis.__same = (window.getSelection() === window.getSelection());")
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__same)").unwrap().value,
        "true",
        "getSelection 须返单例（同一对象）"
    );

    // 默认空选择（headless 无真用户选择）。
    sandbox
        .execute(
            "var s = window.getSelection();\
             globalThis.__ts = s.toString();\
             globalThis.__rc = s.rangeCount;\
             globalThis.__ic = s.isCollapsed;\
             globalThis.__ty = s.type;\
             globalThis.__an = s.anchorNode;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__ts)").unwrap().value,
        "",
        "默认 selection.toString 须为空"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__rc)").unwrap().value,
        "0",
        "默认 rangeCount 须为 0"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__ic)").unwrap().value,
        "true",
        "默认 isCollapsed 须为 true"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__ty)").unwrap().value,
        "None",
        "默认 type 须为 'None'"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__an)").unwrap().value,
        "null",
        "默认 anchorNode 须为 null"
    );

    // createRange + selectNodeContents(p)：toString = p 子树文本 'hello'。
    sandbox
        .execute(
            "var p = document.getElementById('r').firstElementChild; /* <p>hello</p> */\
             var r = document.createRange();\
             r.selectNodeContents(p);\
             globalThis.__rp = r.toString();\
             globalThis.__rcl = r.collapsed;\
             globalThis.__rsc = (r.startContainer === p);",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__rp)").unwrap().value,
        "hello",
        "selectNodeContents(p).toString 须为 'hello'"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__rcl)").unwrap().value,
        "false",
        "selectNodeContents 后 collapsed 须为 false"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__rsc)").unwrap().value,
        "true",
        "selectNodeContents startContainer 须为 p"
    );

    // selectNodeContents(#r)：多文本后代，toString = 'helloworld'。
    sandbox
        .execute(
            "var rr = document.createRange(); rr.selectNodeContents(document.getElementById('r'));\
             globalThis.__rr = rr.toString();",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__rr)").unwrap().value,
        "helloworld",
        "selectNodeContents(#r) 须收集多文本后代 'helloworld'"
    );

    // 同文本节点 setStart/setEnd slice：'hello'.slice(1,3) = 'el'。
    sandbox
        .execute(
            "var tn = document.getElementById('r').firstElementChild.firstChild; /* text 'hello' */\
             var rt = document.createRange(); rt.setStart(tn, 1); rt.setEnd(tn, 3);\
             globalThis.__rt = rt.toString();",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__rt)").unwrap().value,
        "el",
        "同文本节点 setStart/setEnd 须 slice(1,3)='el'"
    );

    // addRange → rangeCount=1 / selection.toString = range 文本 / type='Range' / isCollapsed=false。
    sandbox
        .execute(
            "var rp = document.createRange(); rp.selectNodeContents(document.getElementById('r').firstElementChild);\
             window.getSelection().addRange(rp);\
             globalThis.__src = window.getSelection().rangeCount;\
             globalThis.__srt = window.getSelection().toString();\
             globalThis.__sty = window.getSelection().type;\
             globalThis.__sic = window.getSelection().isCollapsed;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__src)").unwrap().value,
        "1",
        "addRange 后 rangeCount 须为 1"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__srt)").unwrap().value,
        "hello",
        "selection.toString 须为 range 文本 'hello'"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__sty)").unwrap().value,
        "Range",
        "addRange 后 type 须为 'Range'"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__sic)").unwrap().value,
        "false",
        "addRange 后 isCollapsed 须为 false"
    );

    // removeAllRanges → 回空。
    sandbox.execute("window.getSelection().removeAllRanges();").unwrap();
    assert_eq!(
        sandbox
            .execute("String(window.getSelection().rangeCount)")
            .unwrap()
            .value,
        "0",
        "removeAllRanges 后 rangeCount 须回 0"
    );
    assert_eq!(
        sandbox.execute("String(window.getSelection().type)").unwrap().value,
        "None",
        "removeAllRanges 后 type 须回 'None'"
    );
}

#[test]
fn test_selection_surface_r3254_m1() {
    // R3254-M1（editing goal 切片 2，2026-09-07）：Selection 可观察面补齐——
    // ① document.getSelection 与 window 同一单例；② instanceof Selection 原型链；
    // ③ 空选 collapseToStart/collapseToEnd/extend 抛 InvalidStateError；
    // ④ getRangeAt 越界抛 IndexSizeError；⑤ removeRange(null) TypeError /
    // 非 selection 内 range NotFoundError；⑥ collapsed range toString === ''；
    // ⑦ selectAllChildren（detached no-op + DocumentType InvalidNodeTypeError）；
    // ⑧ setBaseAndExtent 端点语义；⑨ setPosition = collapse 别名。
    // 驱动用例：WPT selection/getSelection.html / collapseToStartEnd.html /
    // extend-exception.html / getRangeAt.html / removeRange.html / collapse.htm /
    // selectAllChildren.html（imported selection subset 基线，evidence 2026-09-07）。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><div id=r><p id=p1>hello</p><p id=p2>world</p></div></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ① document.getSelection === window.getSelection（同一 Selection 单例，spec）。
    sandbox
        .execute("globalThis.__dws = (document.getSelection() === window.getSelection());")
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__dws)").unwrap().value,
        "true",
        "document.getSelection() 须与 window.getSelection() 同一单例"
    );
    // ② instanceof Selection（Object.create(Selection.prototype) 接线）。
    sandbox
        .execute("globalThis.__iof = (window.getSelection() instanceof Selection);")
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__iof)").unwrap().value,
        "true",
        "getSelection() instanceof Selection 须为 true（spec getSelection.html 首测）"
    );
    // ③ 空选异常语义。
    sandbox
        .execute(
            "window.getSelection().removeAllRanges();\
             globalThis.__e1 = '';\
             try { window.getSelection().collapseToStart(); } catch (e) { globalThis.__e1 = e.name || String(e); }\
             globalThis.__e2 = '';\
             try { window.getSelection().collapseToEnd(); } catch (e) { globalThis.__e2 = e.name || String(e); }\
             globalThis.__e3 = '';\
             try { window.getSelection().extend(document.body); } catch (e) { globalThis.__e3 = e.name || String(e); }\
             globalThis.__e4 = 'no-throw';\
             try { window.getSelection().deleteFromDocument(); } catch (e) { globalThis.__e4 = e.name || String(e); }",
        )
        .unwrap();
    for (k, what) in [
        ("__e1", "collapseToStart"),
        ("__e2", "collapseToEnd"),
        ("__e3", "extend"),
    ] {
        assert_eq!(
            sandbox.execute(&format!("String(globalThis.{k})")).unwrap().value,
            "InvalidStateError",
            "空 selection 调 {what}() 须抛 InvalidStateError（WPT collapseToStartEnd/extend-exception）"
        );
    }
    assert_eq!(
        sandbox.execute("String(globalThis.__e4)").unwrap().value,
        "no-throw",
        "空 selection 调 deleteFromDocument() 为 no-op（selection-api #dom-selection-deletefromdocument）"
    );
    // ④ getRangeAt 越界抛 IndexSizeError；getRangeAt(0) 空 selection 也越界。
    sandbox
        .execute(
            "globalThis.__e5 = '';\
             try { window.getSelection().getRangeAt(0); } catch (e) { globalThis.__e5 = e.name || String(e); }\
             var rg = document.createRange(); rg.selectNodeContents(document.getElementById('p1'));\
             window.getSelection().addRange(rg);\
             globalThis.__e6 = '';\
             try { window.getSelection().getRangeAt(1); } catch (e) { globalThis.__e6 = e.name || String(e); }\
             globalThis.__g0 = (window.getSelection().getRangeAt(0) === rg);",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__e5)").unwrap().value,
        "IndexSizeError",
        "空 selection getRangeAt(0) 须抛 IndexSizeError（WPT getRangeAt.html）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__e6)").unwrap().value,
        "IndexSizeError",
        "getRangeAt(1) 越界（rangeCount=1）须抛 IndexSizeError"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__g0)").unwrap().value,
        "true",
        "getRangeAt(0) 须返 addRange 的同一 range 引用"
    );
    // ⑤ removeRange 参数校验。
    sandbox
        .execute(
            "globalThis.__e7 = '';\
             try { window.getSelection().removeRange(null); } catch (e) { globalThis.__e7 = (e instanceof TypeError) ? 'TypeError' : String(e); }\
             var other = document.createRange(); other.selectNodeContents(document.getElementById('p2'));\
             globalThis.__e8 = '';\
             try { window.getSelection().removeRange(other); } catch (e) { globalThis.__e8 = e.name || String(e); }\
             window.getSelection().removeRange(rg);\
             globalThis.__rc = window.getSelection().rangeCount;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__e7)").unwrap().value,
        "TypeError",
        "removeRange(null) 须抛 TypeError（WPT removeRange.html）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__e8)").unwrap().value,
        "NotFoundError",
        "removeRange(不在 selection 中的 range) 须抛 NotFoundError（WPT removeRange.html）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__rc)").unwrap().value,
        "0",
        "removeRange(成员 range) 须移除（rangeCount 回 0）"
    );
    // ⑥ collapsed range toString === ''（collapse.htm 主断言）。
    sandbox
        .execute(
            "var p1 = document.getElementById('p1');\
             var r2 = document.createRange(); r2.selectNode(p1);\
             window.getSelection().removeAllRanges(); window.getSelection().addRange(r2);\
             globalThis.__t1 = window.getSelection().toString();\
             window.getSelection().collapse(p1, 0);\
             globalThis.__t2 = window.getSelection().toString();\
             globalThis.__an2 = window.getSelection().anchorNode === p1;\
             globalThis.__ic2 = window.getSelection().isCollapsed;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__t2)").unwrap().value,
        "",
        "selection.collapse(p1,0) 后 toString 须为空（WPT collapse.htm——旧版落 CAC 子树文本 fallback）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__an2)").unwrap().value,
        "true",
        "collapse 后 anchorNode 须为 p1"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__ic2)").unwrap().value,
        "true",
        "collapse 后 isCollapsed 须为 true"
    );
    assert!(
        sandbox
            .execute("String(globalThis.__t1)")
            .unwrap()
            .value
            .contains("hello"),
        "selectNode(p1) 未 collapse 时 toString 须含子树文本 'hello'"
    );
    // ⑥b collapseToStart 不得改写原 addedRange 边界（新 range 语义，WPT
    // collapseToStartEnd.html「must not change」断言族）。
    sandbox
        .execute(
            "var rr = document.createRange();\
             rr.setStart(document.getElementById('p1').firstChild, 1);\
             rr.setEnd(document.getElementById('p2').firstChild, 3);\
             window.getSelection().removeAllRanges(); window.getSelection().addRange(rr);\
             window.getSelection().collapseToStart();\
             globalThis.__oc = rr.collapsed;\
             globalThis.__oe = rr.endContainer === document.getElementById('p2').firstChild && rr.endOffset === 3;\
             globalThis.__nt = window.getSelection().toString();",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__oc)").unwrap().value,
        "false",
        "collapseToStart 不得原地 collapse 原 addedRange（WPT must-not-change 断言）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__oe)").unwrap().value,
        "true",
        "collapseToStart 后原 range end 边界须保持不变"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__nt)").unwrap().value,
        "",
        "collapseToStart 后 selection toString 须为空（新 collapsed range）"
    );
    // ⑦ selectAllChildren：detached no-op + DocumentType InvalidNodeTypeError + 文档内选中。
    sandbox
        .execute(
            "var det = document.createElement('div');\
             det.appendChild(document.createTextNode('x'));\
             window.getSelection().removeAllRanges();\
             window.getSelection().selectAllChildren(det);\
             globalThis.__d1 = window.getSelection().rangeCount;\
             window.getSelection().selectAllChildren(document.getElementById('r'));\
             globalThis.__d2 = window.getSelection().rangeCount;\
             globalThis.__d3 = window.getSelection().toString();\
             globalThis.__e9 = '';\
             try { window.getSelection().selectAllChildren(document.doctype); } catch (e) { globalThis.__e9 = e.name || String(e); }",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__d1)").unwrap().value,
        "0",
        "selectAllChildren(detached) 须 no-op（rangeCount 保持 0，WPT must-do-nothing 断言族）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__d2)").unwrap().value,
        "1",
        "selectAllChildren(文档内元素) 须设 range（rangeCount=1）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__d3)").unwrap().value,
        "hello\n\nworld",
        "selectAllChildren(#r) toString 须为渲染文本（selection-compat M2 切片 1：\
         Selection.toString 走 rendered text 语义——selection-api §stringifier，\
         块级 <p> 边界产出换行；Range.toString 保持 raw 拼接不受影响）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__e9)").unwrap().value,
        "InvalidNodeTypeError",
        "selectAllChildren(DocumentType) 须抛 InvalidNodeTypeError"
    );
    // ⑧ setBaseAndExtent 端点 + ⑨ setPosition 别名。
    sandbox
        .execute(
            "var t1 = document.getElementById('p1').firstChild;\
             var t2 = document.getElementById('p2').firstChild;\
             window.getSelection().setBaseAndExtent(t1, 1, t2, 3);\
             globalThis.__s1 = window.getSelection().toString();\
             globalThis.__rawRange = window.getSelection().getRangeAt(0).toString();\
             globalThis.__s2 = window.getSelection().type;\
             window.getSelection().setPosition(t1, 2);\
             globalThis.__s3 = window.getSelection().isCollapsed;\
             globalThis.__s4 = window.getSelection().anchorNode === t1;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__s1)").unwrap().value,
        "ello\n\nwor",
        "Selection.toString() must preserve the two rendered newlines between paragraphs"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__rawRange)").unwrap().value,
        "ellowor",
        "Range.toString() must preserve the raw text of the selected nodes"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__s2)").unwrap().value,
        "Range",
        "setBaseAndExtent 非collapsed 后 type 须为 'Range'"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__s3)").unwrap().value,
        "true",
        "setPosition（=collapse 别名）后 isCollapsed 须为 true"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__s4)").unwrap().value,
        "true",
        "setPosition(t1,2) anchorNode 须为 t1"
    );
}

#[test]
fn test_selection_live_range_removal_snap_m2s2() {
    // selection-compat M2 切片 2：节点移除时 Selection 保存的 anchor/focus 边界点
    // 随 live range 吸附（DOM Standard concept-node-pre-remove 末段，R262 删除
    // 事件经 __zwSelectionFollowRemoval 通知 Selection 保存值）——
    // ① forward 选区跨被移除节点：anchorNode 吸附 (oldParent, oldIndex)，
    //   focusNode 不动；② anchor 在 oldParent 且 offset > oldIndex → offset−1，
    //   focus 在被移除子树 → 吸附；③ backward 方向（anchor/focus 分属两端）：
    //   被移除侧吸附、另一侧不动——两规则对双端点独立应用；
    // ④ 空 selection 删除不崩（anchorNode 恒 null）。
    // 驱动用例：WPT selection/anchor-removal.html「anchorNode snaps up to
    // parent when removed」（拖选前置面由 Actions 命中测试切片另测）。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><div id=r><p id=p1>hello</p><p id=p2>world</p></div></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ① forward：anchor=(p1.firstChild,0)、focus=(p2.firstChild,3)，移除 p1
    //（r 的 child 0）→ anchor 吸附 (r,0)，focus 不动。
    sandbox
        .execute(
            "var r = document.querySelector('#r'); var p1 = document.querySelector('#p1');\
             var p2 = document.querySelector('#p2');\
             getSelection().removeAllRanges();\
             getSelection().setBaseAndExtent(p1.firstChild, 0, p2.firstChild, 3);\
             p1.remove();\
             globalThis.__a1 = getSelection().anchorNode === r;\
             globalThis.__a2 = getSelection().anchorOffset;\
             globalThis.__a3 = getSelection().focusNode === p2.firstChild;\
             globalThis.__a4 = getSelection().focusOffset;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__a1)").unwrap().value,
        "true",
        "移除 anchor 所在 p1 后 anchorNode 须吸附到父 r（WPT anchor-removal「snaps up to parent」）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__a2)").unwrap().value,
        "0",
        "anchorOffset 须吸附到 p1 原 index 0"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__a3)").unwrap().value,
        "true",
        "focus 端不在被移除子树须保持 p2.firstChild"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__a4)").unwrap().value,
        "3",
        "focusOffset 须保持 3"
    );

    // ② oldParent offset−1 + 子树吸附：anchor=(r,2)（> index 0）→ 1；
    // focus=(p1.firstChild,1)（重建后 p1 再移除）→ (r,0)。
    sandbox
        .execute(
            "document.body.innerHTML = '<div id=r><p id=p1>hello</p><p id=p2>world</p></div>';\
             var r2 = document.querySelector('#r'); var p1b = document.querySelector('#p1');\
             getSelection().setBaseAndExtent(r2, 2, p1b.firstChild, 1);\
             p1b.remove();\
             globalThis.__b1 = getSelection().anchorNode === r2;\
             globalThis.__b2 = getSelection().anchorOffset;\
             globalThis.__b3 = getSelection().focusNode === r2;\
             globalThis.__b4 = getSelection().focusOffset;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__b1)").unwrap().value,
        "true",
        "anchor 在 oldParent r 时 anchorNode 保持 r"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__b2)").unwrap().value,
        "1",
        "anchorOffset 2 > oldIndex 0 须减 1（pre-remove 规则②）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__b3)").unwrap().value,
        "true",
        "focus 在被移除子树须吸附到 r"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__b4)").unwrap().value,
        "0",
        "focusOffset 须吸附到 oldIndex 0"
    );

    // ③ backward 方向：anchor=(p2.firstChild,1)、focus=(p1.firstChild,2)（focus
    // 在前）→ 移除 p1：focus 侧吸附 (r,0)、anchor 侧不动——独立应用。
    sandbox
        .execute(
            "document.body.innerHTML = '<div id=r><p id=p1>hello</p><p id=p2>world</p></div>';\
             var r3 = document.querySelector('#r'); var p1c = document.querySelector('#p1');\
             var p2c = document.querySelector('#p2');\
             getSelection().setBaseAndExtent(p2c.firstChild, 1, p1c.firstChild, 2);\
             p1c.remove();\
             globalThis.__c1 = getSelection().anchorNode === p2c.firstChild;\
             globalThis.__c2 = getSelection().anchorOffset;\
             globalThis.__c3 = getSelection().focusNode === r3;\
             globalThis.__c4 = getSelection().focusOffset;\
             globalThis.__c5 = getSelection().getRangeAt(0).startContainer === r3;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__c1)").unwrap().value,
        "true",
        "backward 方向 anchor 端不在被移除子树须保持 p2.firstChild"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__c2)").unwrap().value,
        "1",
        "backward anchorOffset 须保持 1"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__c3)").unwrap().value,
        "true",
        "backward focus 端在被移除子树须吸附到 r"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__c4)").unwrap().value,
        "0",
        "backward focusOffset 须吸附到 oldIndex 0"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__c5)").unwrap().value,
        "true",
        "底层 live range start 须同步吸附到 r（R262 既有行为，与保存端点一致）"
    );

    // ④ 空 selection：removeAllRanges 后移除节点不崩、端点恒 null。
    sandbox
        .execute(
            "getSelection().removeAllRanges();\
             var p2d = document.querySelector('#p2');\
             p2d.remove();\
             globalThis.__d1 = getSelection().anchorNode;\
             globalThis.__d2 = getSelection().focusNode;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__d1)").unwrap().value,
        "null",
        "空 selection 删除后 anchorNode 须为 null"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__d2)").unwrap().value,
        "null",
        "空 selection 删除后 focusNode 须为 null"
    );
}

#[test]
fn test_execcommand_editing_host_events_r3254_m2() {
    // R3254-M2（editing goal M2 切片 1，2026-09-07）：execCommand 编辑类命令的
    // editing host 事件序——① 选区在 contenteditable 宿主内 → beforeinput（cancelable，
    // trusted）+ input（bubbles、不可取消、trusted、inputType 映射）冒泡至宿主祖先；
    // ② 空串 contenteditable 属性（`<div contenteditable>`）≡ true（R3187 关键字）；
    // ③ 选区越出宿主（partially-selected）→ 0 事件；④ 无 editing host → 0 事件；
    // ⑤ insertText 落 text control（R57 旧路径）不派 editing-host 事件；⑥ undo/redo/
    // styleWithCSS 不在映射表（WPT event.html target=null → 0 事件）。
    // 驱动用例：WPT editing/event.html（179P/1F @ 2026-09-07）。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><div id=test><div contenteditable>foo<b>bar</b>baz</div>\
         <div contenteditable id=second>qux</div><p id=plain>nohost</p></div></body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ①+②：选区在 <b> 文本内（宿主 = 空串 contenteditable div）→ 事件序 + 属性。
    sandbox
        .execute(
            r##"
globalThis.__ev = [];
var outer = document.querySelector("#test");
var ce = outer.querySelector("div[contenteditable]");
outer.addEventListener("beforeinput", function (e) {
  __ev.push("before:" + e.inputType + ":" + e.isTrusted + ":" + e.cancelable);
});
outer.addEventListener("input", function (e) {
  __ev.push("in:" + e.inputType + ":" + e.isTrusted + ":" + e.cancelable + ":" + e.bubbles);
});
// R3254-M3 切片 4 注：选区用非包裹文本 'foo'（切片 4 起 bold 对已包裹选区是
    // toggle 解除——用 <b> 内选区会剥 <b> 使后续步骤的 <b> 前提失效）。
var foo = ce.firstChild;
var r = document.createRange();
r.setStart(foo, 0);
r.setEnd(foo, 3);
getSelection().removeAllRanges();
getSelection().addRange(r);
document.execCommand("bold", false, "");
"##,
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__ev)").unwrap().value,
        "before:formatBold:true:true,in:formatBold:true:false:true",
        "execCommand('bold') 在 editing host 内须派 beforeinput(cancelable,trusted)+input(bubbles,不可取消,trusted)"
    );
    // ③：选区越出宿主（start 在 <b contenteditable-free> host 内、end 在 host 外的 p）→ 0 事件。
    sandbox
        .execute(
            r##"
globalThis.__ev2 = [];
var outer2 = document.querySelector("#test");
var ce2 = outer2.querySelector("div[contenteditable]");
var plain2 = document.getElementById("plain");
outer2.addEventListener("input", function (e) { __ev2.push("in:" + e.inputType); });
// R3254-M3 切片 4 注：start 用 'baz' 文本（切片 1 后 'foo' 已被包裹，
    // 包裹内选区会触发 toggle——事件序断言需非 toggle 形态）。
var baz2 = ce2.lastChild;
var r2 = document.createRange();
r2.setStart(baz2, 0);
r2.setEnd(plain2, 0);
getSelection().removeAllRanges();
getSelection().addRange(r2);
document.execCommand("bold", false, "");
"##,
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__ev2)").unwrap().value,
        "",
        "选区 end 越出 editing host（partially-selected）须 0 事件（WPT 断言族）"
    );
    // ④：无 editing host（纯 <p> 选区）→ 0 事件。
    sandbox
        .execute(
            r##"
globalThis.__ev3 = [];
var outer3 = document.querySelector("#test");
outer3.addEventListener("input", function (e) { __ev3.push("in:" + e.inputType); });
var plain3 = document.getElementById("plain");
var r3 = document.createRange();
r3.setStart(plain3, 0);
r3.setEnd(plain3, 0);
getSelection().removeAllRanges();
getSelection().addRange(r3);
document.execCommand("italic", false, "");
"##,
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__ev3)").unwrap().value,
        "",
        "选区无 editing host 须 0 事件（WPT 'No editable content' 断言）"
    );
    // ⑤：undo/redo 不派 editing-host 事件（映射表外）。
    sandbox
        .execute(
            r##"
globalThis.__ev4 = [];
var outer4 = document.querySelector("#test");
outer4.addEventListener("input", function (e) { __ev4.push("in:" + e.inputType); });
var ce4 = outer4.querySelector("div[contenteditable]");
var r4 = document.createRange();
r4.selectNodeContents(ce4);
getSelection().removeAllRanges();
getSelection().addRange(r4);
document.execCommand("undo", false, "");
document.execCommand("styleWithCSS", false, "true");
"##,
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__ev4)").unwrap().value,
        "",
        "undo/styleWithCSS 不在 inputType 映射表，须 0 事件（WPT target=null 断言族）"
    );
    // ⑥：beforeinput preventDefault 阻断 input（cancelable 语义）。
    sandbox
        .execute(
            r##"
globalThis.__ev5 = [];
var outer5 = document.querySelector("#test");
var ce5 = outer5.querySelector("div[contenteditable]");
outer5.addEventListener("beforeinput", function (e) { e.preventDefault(); });
outer5.addEventListener("input", function (e) { __ev5.push("SHOULD_NOT_FIRE"); });
// R3254-M3 切片 4 注：italic 为非 toggle 形态选区（baz 文本；<b> 内选区此时会
// 触发 unwrap 语义——preventDefault 断言只关心事件序）。
var baz5 = ce5.lastChild;
var r5 = document.createRange();
r5.setStart(baz5, 0);
r5.setEnd(baz5, 3);
getSelection().removeAllRanges();
getSelection().addRange(r5);
document.execCommand("italic", false, "");
"##,
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__ev5)").unwrap().value,
        "",
        "beforeinput preventDefault 须阻断 input（cancelable 阻断语义）"
    );
}

#[test]
fn test_execcommand_format_apply_r3254_m3() {
    // R3254-M3 切片 1（editing goal，2026-09-07）：execCommand 格式命令实应用——
    // bold/italic/underline/strikethrough 对选中文本 inline 包裹（<b>/<i>/<u>/<s>；
    // 与 __zw_ce_enter 同款实体感知偏移扫描）。① 选中 'ob' + bold → <b>ob</b>；
    // ② 多文本子区间包裹；③ collapsed caret → 不应用（无选区）；④ italic 命令 → <i>。
    // s406 vendored 契约同步（2026-11-12 bold pair 根因刀）：f415be99c 把本面 emission
    // 从 SetInnerHtml 整体 splice 切到 vendored setSelectionValue granular mutation
    // 流（enginelib 名册 2026-11-12 档注记的同步阻塞项）；断言改净效果 replay——
    // 步内切片 apply 到新鲜引擎 doc 后比对 host 序列化，不钉 op 形状。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><div id=ce-flat contenteditable>foobaz</div>".to_string()
            + "<div id=ce contenteditable>foo<b>bar</b>baz</div>"
            + "<div id=ce-flat2 contenteditable>foobaz</div>"
            + "<div id=ce-flat3 contenteditable>foobaz</div></body></html>",
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ①：flat 宿主（无嵌套标签）选区 'ob' → bold 包裹 'ob'。s406 vendored 契约同步
    //（2026-11-12 bold pair 根因刀，enginelib 名册档 2026-11-12 注记）：断言从旧
    // SetInnerHtml 整体 splice 契约改为**净效果 replay**——步内 mutation 切片 apply
    // 到新鲜引擎 doc，host 序列化 = 期望 HTML（与语料 compare 行「命令后读
    // innerHTML」同口径；不钉 granular op 形状）。
    let _n_flat = mutations.lock().unwrap().len();
    sandbox
        .execute(
            r##"
var ce = document.getElementById("ce-flat");
var r = document.createRange();
r.setStart(ce.firstChild, 2);
r.setEnd(ce.firstChild, 4);
getSelection().removeAllRanges();
getSelection().addRange(r);
document.execCommand("bold", false, "");
"##,
        )
        .unwrap();
    {
        let m: Vec<DomMutation> = mutations.lock().unwrap()[_n_flat..].to_vec();
        let mut doc = parse_html(
            "<html><body><div id=ce-flat contenteditable>foobaz</div><div id=ce contenteditable>foo<b>bar</b>baz</div><div id=ce-flat2 contenteditable>foobaz</div><div id=ce-flat3 contenteditable>foobaz</div></body></html>",
        );
        apply_dom_mutations(&mut doc, &m).expect("① bold batch must apply");
        let host = find_by_selector(&doc, "#ce-flat").expect("ce-flat must resolve");
        assert_eq!(
            doc.inner_html(host),
            "fo<b>ob</b>az",
            "execCommand('bold') 净效果须为选中区间包裹（fo<b>ob</b>az），实际: {}",
            doc.inner_html(host),
        );
    }
    // ①b：嵌套标签宿主的 bold（跨既有 <b> 切分）迁出至独立测试
    // `test_execcommand_format_apply_nested_cross_b_r3254_m3`——apply 面嵌套簇
    // 已解钉（B1 壳插契约 2026-11-12 + E1 移除侧坐标终验 2026-11-13，期望钉
    // 按 bold.js 同形实录校正为 flat 合并），见该测试注记。
    // ②：collapsed caret bold → 不变更（无选区不包裹）。vendored 契约同步：计数
    // 对象从 SetInnerHtml 改为 mutation 总数（granular 流无 SetInnerHtml 可数）。
    // 刀72 契约同步（0213b2bdc，2026-11-28）：gCS 属性读按 CSSOM force-a-style-update
    // 入队 [`DomMutation::StyleFlushBarrier`] 控制哨兵（apply 侧 no-op、非 DOM
    // mutation，见 DomMutation::StyleFlushBarrier 文档）——本步 execCommand 路径
    // 存在 gCS 读，队列计数须排除哨兵，否则 8/8 稳定 +1 误报（首轮 CI
    // 46150835328 linux-x86_64 腿实证）。
    sandbox
        .execute(
            r##"
var ce2 = document.getElementById("ce");
var r2 = document.createRange();
r2.setStart(ce2.lastChild, 1);
r2.collapse(true);
getSelection().removeAllRanges();
getSelection().addRange(r2);
"##,
        )
        .unwrap();
    let n_before_collapse = mutations
        .lock()
        .unwrap()
        .iter()
        .filter(|m| !matches!(m, DomMutation::StyleFlushBarrier))
        .count();
    sandbox.execute("document.execCommand('bold', false, '')").unwrap();
    {
        let m = mutations.lock().unwrap();
        assert_eq!(
            m.iter()
                .filter(|mm| !matches!(mm, DomMutation::StyleFlushBarrier))
                .count(),
            n_before_collapse,
            "collapsed caret bold 不得产生新 mutation（无选区不包裹；StyleFlushBarrier 控制哨兵不计）"
        );
    }
    // ③：italic 命令 → <i> 包裹迁出至
    // `test_execcommand_format_apply_italic_after_prior_cmd_r3254_m3`（#[ignore]）——
    // apply 面跨命令状态依赖簇（同 ①b 迁出注记：先行命令的 state override 残留
    // 改变后续命令分支路径；隔离跑本步为纯 no-op，序列跑发射破坏性流）。
    // ④：delete（Backspace 语义）——collapsed caret 在文本末删前单元 → SetChildText
    // （'foobaz'→'fooba'）+ caret 回落。④⑤ 用独立 virgin 宿主——innerHTML splice
    // 产物的 pending 树 nodeValue setter 不走 SetChildText（js-dom 共享面限制，记录）。
    sandbox
        .execute(
            r##"
var ce4 = document.getElementById("ce-flat3");
var t4 = ce4.lastChild;
var r4 = document.createRange();
r4.setStart(t4, t4.length);
r4.collapse(true);
getSelection().removeAllRanges();
getSelection().addRange(r4);
document.execCommand("delete", false, "");
globalThis.__caret4 = getSelection()._ranges[0].startOffset;
"##,
        )
        .unwrap();
    {
        let m = mutations.lock().unwrap();
        let found = m.iter().rev().find(|mm| matches!(mm, DomMutation::SetChildText { parent_selector, text, .. } if parent_selector.contains("ce-flat3"))).cloned();
        assert!(
            matches!(&found, Some(DomMutation::SetChildText { text, .. }) if text == "fooba"),
            "execCommand('delete') 须删 caret 前单元（'foobaz'→'fooba'），实际: {found:?}"
        );
    }
    assert_eq!(
        sandbox.execute("String(globalThis.__caret4)").unwrap().value,
        "5",
        "delete 后 caret 须回落删除点（'fooba' 尾 offset 5）"
    );
    // ⑤：forwardDelete——collapsed caret 在起点删后单元（'fooba'→'ooba'）。
    sandbox
        .execute(
            r##"
var ce5 = document.getElementById("ce-flat3");
var t5 = ce5.lastChild;
var r5 = document.createRange();
r5.setStart(t5, 0);
r5.collapse(true);
getSelection().removeAllRanges();
getSelection().addRange(r5);
document.execCommand("forwarddelete", false, "");
"##,
        )
        .unwrap();
    {
        let m = mutations.lock().unwrap();
        let found = m.iter().rev().find(|mm| matches!(mm, DomMutation::SetChildText { parent_selector, text, .. } if parent_selector.contains("ce-flat3") && text == "ooba")).cloned();
        assert!(
            matches!(&found, Some(DomMutation::SetChildText { text, .. }) if text == "ooba"),
            "execCommand('forwarddelete') 须删 caret 后单元（'fooba'→'ooba'），实际: {found:?}"
        );
    }
}

#[test]
fn test_execcommand_format_apply_nested_cross_b_r3254_m3() {
    // 嵌套簇 scene A 解钉（2026-11-13 算法刀定谳）：foo<b>bar</b>baz 选 'obar'
    // （end 入 baz[1] 跨边界）+ bold。旧 #[ignore] 注记的「vendored contained
    // 集二次 re-wrap 缺口（期望 fo<b>o<b>b</b>ar</b>baz）」系 spec 推演误读——
    // WPT 语料 bold.js 记录同形 `fo[o<b>bar</b>b]az` styleWithCSS=false 变体
    // Chrome 实录为 **flat 合并** `fo<b>[obarb]</b>az`（完全含于选区的旧 <b>
    // 溶解、选区内全部文本并入单个新 <b>，无嵌套重包裹）。前置已由三笔闭合：
    // ① B1 根因刀（2026-11-12）——bare 文本 ref 壳插 InsertChildAt 契约 +
    // apply 坐标平移；② D1——跨父移动文本的 JS 视图 parentNode 链接（缺链则
    // _zwJusNextNode 兄弟行走截断，contained 集丢 'bar'/'b'，只剩 fo<b>o</b>
    // barbaz）；③ E1（本刀）——slice24 RemoveChildAt 指数终验（'bar' 戳 0
    // 打到 'fo'、'b' 基路径 idx1 打到新壳，host 文本丢失 JS/host 分裂）。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><div id=ce contenteditable>foo<b>bar</b>baz</div></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
    sandbox
        .execute(
            r##"
var ce = document.getElementById("ce");
var r = document.createRange();
r.setStart(ce.firstChild, 2);          // 'fo|o'
r.setEnd(ce.lastChild, 1);             // 'b|az'
getSelection().removeAllRanges();
getSelection().addRange(r);
document.execCommand("bold", false, "");
"##,
        )
        .unwrap();
    {
        let m = mutations.lock().unwrap().clone();
        let mut doc = parse_html("<html><body><div id=ce contenteditable>foo<b>bar</b>baz</div></body></html>");
        apply_dom_mutations(&mut doc, &m).expect("nested bold batch must apply");
        let host = find_by_selector(&doc, "#ce").expect("ce must resolve");
        assert_eq!(
            doc.inner_html(host),
            "fo<b>obarb</b>az",
            "嵌套宿主 bold 净效果须等于 Chrome 实录 flat 合并（旧 <b> 溶解 + 选区文本并入单个新 <b>，语料 bold.js fo[o<b>bar</b>b]az 同形），实际: {}",
            doc.inner_html(host),
        );
    }
}

#[test]
fn test_execcommand_format_apply_italic_after_prior_cmd_r3254_m3() {
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><div id=ce-flat2 contenteditable>foobaz</div></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
    sandbox
        .execute(
            r##"
var ce3 = document.getElementById("ce-flat2");
var r3 = document.createRange();
r3.setStart(ce3.lastChild, 0);
r3.setEnd(ce3.lastChild, 3);
getSelection().removeAllRanges();
getSelection().addRange(r3);
document.execCommand("italic", false, "");
"##,
        )
        .unwrap();
    {
        // 嵌套簇 B1 根因刀解钉（2026-11-12）：旧注记归因「override 状态依赖」实为
        // insertBefore trap 对 sel 父 + handle 子 + bare 文本 ref 形态全臂 miss——隔离
        // 跑零 mutation（壳插静默穿透）、序列跑破坏性流（壳 append 落尾 + RemoveChildAt
        // 未计同批插入平移误删）。修复（InsertChildAt 契约 + 基底坐标平移 + 锚重定向 +
        // movePreserving B2 发射）后双侧净效果 <i>foo</i>baz（r7 三场景探针定谳，
        // evidence/2026-11-12-nested-cluster-d1d2-probe-verdict.md 延记）。
        let m = mutations.lock().unwrap().clone();
        let mut doc = parse_html("<html><body><div id=ce-flat2 contenteditable>foobaz</div></body></html>");
        apply_dom_mutations(&mut doc, &m).expect("italic batch must apply");
        let host = find_by_selector(&doc, "#ce-flat2").expect("ce-flat2 must resolve");
        assert_eq!(
            doc.inner_html(host),
            "<i>foo</i>baz",
            "execCommand('italic') 净效果须在 flat 宿主包裹 <i>（选中 'foo' → <i>foo</i>baz），实际: {}",
            doc.inner_html(host),
        );
    }
}

#[test]
fn test_execcommand_format_apply_doc_end_selection_r3254_m3() {
    // D2 卫兵钉测（2026-11-12 嵌套簇刀，nested-probe-r4/r5 定谳）：选区终点落
    // 文档链顶（endContainer 为文档末节点 → _zwJusNextNodeDescendants 返 null）
    // 时 _zwValGetAllEffectivelyContained 走查不得空转——旧判 `while (node &&
    // isBefore(node, stop))` 对 stop=null 恒假 → contained 集空 → 六 format 命令
    // 落 override-only 臂（qS 翻转、DOM 零变更）。宿主用 JS createElement 建
    // （handle 章完整；嵌套簇两案 nested_cross_b / italic_after_prior_cmd 已解
    // 钉，解析宿主 wrap 流达 replay 断言），append 后其文本即文档
    // 末节点，复现 stop=null 形；净效果 replay 断言同 ① 口径。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
    sandbox
        .execute(
            r##"
var h = document.createElement("div");
h.id = "d2h";
h.setAttribute("contenteditable", "");
document.body.appendChild(h);
// 三个独立 createTextNode（全部持章）——选区取整节点，避开嵌套簇 D1/M-wire
// 章-裸不对称下的 splitText data-setter 欠发射面（挂账独立刀）。
h.appendChild(document.createTextNode("foo"));
h.appendChild(document.createTextNode("ob"));
h.appendChild(document.createTextNode("az"));
var t3 = h.lastChild;
var r = document.createRange();
r.setStart(t3, 0);
r.setEnd(t3, 2);
getSelection().removeAllRanges();
getSelection().addRange(r);
document.execCommand("italic", false, "");
"##,
        )
        .unwrap();
    {
        let m = mutations.lock().unwrap().clone();
        let mut doc = parse_html("<html><body></body></html>");
        apply_dom_mutations(&mut doc, &m).expect("doc-end italic batch must apply");
        let host = find_by_selector(&doc, "#d2h").expect("d2h must resolve");
        assert_eq!(
            doc.inner_html(host),
            "fooob<i>az</i>",
            "文档末选区 execCommand('italic') 净效果须包裹整节点（stop=null 不得空转走查），实际: {}",
            doc.inner_html(host),
        );
    }
}

#[test]
fn test_query_command_reflect_r3254_m3_slice3() {
    // R3254-M3 切片 3（editing goal DC-4，2026-09-07）：queryCommandSupported/
    // queryCommandEnabled 真实反射——按实际接通命令面判定（替换无条件 true 桩）。
    // ① copy/cut/paste 恒 supported+enabled（ClipboardEvent 路径真实接通，R2936）；
    // ② 编辑类（bold/insertText/delete）supported，但 enabled 需选区在单一 editing
    //    host 内（与 execCommand 编辑分支同前提）；③ 无 editing host → 编辑类
    //    enabled=false；④ 未接命令（undo/styleWithCSS/justifyCenter/nonsense）
    //    supported=false + enabled=false；⑤ queryCommandValue 保持 ''。
    // 驱动用例：WPT editing/event.html（同一命令面）+ spec "queryCommandEnabled"。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><div id=ce contenteditable>foo</div><p id=plain>bar</p></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ①：copy/cut/paste 恒 supported+enabled。
    sandbox
        .execute(
            r##"
globalThis.__r = document.queryCommandSupported("copy") + "/" + document.queryCommandEnabled("copy")
  + " " + document.queryCommandSupported("cut") + "/" + document.queryCommandEnabled("cut")
  + " " + document.queryCommandSupported("paste") + "/" + document.queryCommandEnabled("paste");
"##,
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__r)").unwrap().value,
        "true/true true/true true/true",
        "copy/cut/paste 须 supported+enabled（ClipboardEvent 路径真实接通）"
    );
    // ②③：编辑类 supported；enabled 随选区 editing host 前提翻转。
    sandbox
        .execute(
            r##"
var ce = document.getElementById("ce");
var t = ce.firstChild;
var r = document.createRange();
r.setStart(t, 0);
r.setEnd(t, 3);
getSelection().removeAllRanges();
getSelection().addRange(r);
globalThis.__inHost = {
  bold: document.queryCommandEnabled("bold"),
  insertText: document.queryCommandEnabled("insertText"),
  del: document.queryCommandEnabled("delete")
};
globalThis.__sup = document.queryCommandSupported("bold");
globalThis.__supIt = document.queryCommandSupported("insertText");
globalThis.__supDel = document.queryCommandSupported("delete");
// ③：选区移出宿主（<p> 纯文本）→ enabled 翻 false，supported 不变。
var p = document.getElementById("plain");
var r2 = document.createRange();
r2.setStart(p.firstChild, 0);
r2.setEnd(p.firstChild, 3);
getSelection().removeAllRanges();
getSelection().addRange(r2);
globalThis.__outHost = {
  bold: document.queryCommandEnabled("bold"),
  del: document.queryCommandEnabled("delete")
};
globalThis.__supOut = document.queryCommandSupported("bold");
// 无选区（removeAllRanges）→ enabled=false。
getSelection().removeAllRanges();
globalThis.__noSel = document.queryCommandEnabled("bold");
"##,
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__sup)").unwrap().value,
        "true",
        "bold 须 supported（format 命令 M3 切片 1 实应用接通）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__supIt)").unwrap().value,
        "true",
        "insertText 须 supported（insert 族 inputType 映射接通）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__supDel)").unwrap().value,
        "true",
        "delete 须 supported（delete 族 M3 切片 2 实应用接通）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__inHost.bold)").unwrap().value,
        "true",
        "选区在 editing host 内 → bold enabled=true"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__inHost.insertText)").unwrap().value,
        "true",
        "选区在 editing host 内 → insertText enabled=true"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__inHost.del)").unwrap().value,
        "true",
        "选区在 editing host 内 → delete enabled=true"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__outHost.bold)").unwrap().value,
        "false",
        "选区越出 editing host → bold enabled=false（execCommand 同前提）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__outHost.del)").unwrap().value,
        "false",
        "选区越出 editing host → delete enabled=false"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__supOut)").unwrap().value,
        "true",
        "supported 不随选区变化（bold 命令面已接通）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__noSel)").unwrap().value,
        "false",
        "无选区 → bold enabled=false"
    );
    // ④：未接命令 → supported=false + enabled=false（大小写不敏感——execCommand
    // 小写化入表，queryCommand 同款 toLowerCase；BOLD 大写命中接通面）。
    sandbox
        .execute(
            r##"
globalThis.__unsup = {
  undo: document.queryCommandSupported("undo"),
  style: document.queryCommandSupported("styleWithCSS"),
  bogus: document.queryCommandSupported("totallybogus"),
  boldUpper: document.queryCommandSupported("BOLD")
};
globalThis.__unen = {
  undo: document.queryCommandEnabled("undo"),
  style: document.queryCommandEnabled("styleWithCSS"),
  bogus: document.queryCommandEnabled("totallybogus")
};
"##,
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__unsup.undo)").unwrap().value,
        "false",
        "undo 未接通 → supported=false"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__unsup.style)").unwrap().value,
        "false",
        "styleWithCSS 未接通 → supported=false"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__unsup.boldUpper)").unwrap().value,
        "true",
        "BOLD（大小写不敏感 toLowerCase）命中接通面 → supported=true"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__unsup.bogus)").unwrap().value,
        "false",
        "未知命令 → supported=false"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__unen.undo)").unwrap().value,
        "false",
        "undo → enabled=false"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__unen.bogus)").unwrap().value,
        "false",
        "未知命令 → enabled=false"
    );
    // ⑤：queryCommandValue 保持 ''（值面未接，documented）。
    assert_eq!(
        sandbox
            .execute("String(document.queryCommandValue('fontSize'))")
            .unwrap()
            .value,
        "",
        "queryCommandValue 保持 ''（值面未接）"
    );
}

#[test]
fn test_esc_dialog_cancel_r3254_k3() {
    // R3254-K3（keyboard-default-actions goal M2 切片 2，2026-09-07）：Esc 默认动作
    // ——dialog cancel/close。① showModal 后 __zw_esc_dialog_cancel 派 cancelable
    // 'cancel'（preventDefault 可阻断关闭）；② 未取消 → open 移除 + 'close' 事件 +
    // returnValue 不变（reason=cancel）；③ 无 open dialog → false no-op。
    // 驱动路径：宿主 keydown Esc 默认动作（runtime/tab_worker apply_keydown_default
    // Esc 臂 → script_esc_dialog_cancel）。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><dialog id=d><p>hi</p></dialog></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ①：cancel preventDefault → dialog 保持 open。
    sandbox
        .execute(
            r##"
var d = document.getElementById("d");
d.showModal();
globalThis.__ev = [];
d.addEventListener("cancel", function (e) { __ev.push("cancel:" + e.cancelable); if (!globalThis.__allowCancel) e.preventDefault(); });
d.addEventListener("close", function () { __ev.push("close"); });
globalThis.__r1 = __zw_esc_dialog_cancel();
globalThis.__open1 = d.hasAttribute("open");
"##,
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__r1)").unwrap().value,
        "true",
        "有 open dialog 时 __zw_esc_dialog_cancel 须返 true"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__ev)").unwrap().value,
        "cancel:true",
        "Esc 须派 cancelable cancel 事件"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__open1)").unwrap().value,
        "true",
        "cancel 被 preventDefault → dialog 须保持 open"
    );
    // ②：未取消 → close（open 移除 + close 事件 + returnValue 不变）。
    sandbox
        .execute(
            r##"
globalThis.__ev2 = [];
globalThis.__allowCancel = true;
var d2 = document.getElementById("d");
d2.addEventListener("close", function () { __ev2.push("close"); });
d2.returnValue = "pre-set";
globalThis.__r2 = __zw_esc_dialog_cancel();
globalThis.__open2 = d2.hasAttribute("open");
globalThis.__rv2 = d2.returnValue;
"##,
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__r2)").unwrap().value,
        "true",
        "cancel 未被阻断 → 关闭流程执行（返 true）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__ev2)").unwrap().value,
        "close",
        "关闭后须派 close 事件"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__open2)").unwrap().value,
        "false",
        "close 后 open 属性须移除"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__rv2)").unwrap().value,
        "pre-set",
        "reason=cancel 关闭不得改 returnValue"
    );
    // ③：无 open dialog → false no-op。
    sandbox.execute("globalThis.__r3 = __zw_esc_dialog_cancel();").unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__r3)").unwrap().value,
        "false",
        "无 open dialog 须 no-op 返 false"
    );
}

#[test]
fn test_select_key_navigation_r3254_k5() {
    // R3254-K5（keyboard-default-actions goal M3 切片 1，2026-09-07）：SELECT 键盘导航
    // ——ArrowDown/ArrowUp/Home/End 移动选中项（跳过 disabled、clamp 不回绕），选中
    // 变化派 input + change（bubbles）。① ArrowDown 前进 + 事件序；② 跳过 disabled；
    // ③ 边界 clamp；④ 非 SELECT 目标 no-op。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><select id=s><option>a</option><option disabled>b</option>\
<option selected>c</option><option>d</option></select>\
<input id=notsel></body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ①：ArrowDown 从 index 2（selected c）→ 跳过 disabled b? b 在 c 前——ArrowDown → d（index 3）+ 事件序。
    sandbox
        .execute(
            r##"
var s = document.getElementById("s");
globalThis.__ev = [];
s.addEventListener("input", function () { __ev.push("input"); });
s.addEventListener("change", function () { __ev.push("change"); });
globalThis.__r1 = __zw_select_key_action("#s", "ArrowDown");
globalThis.__idx1 = s.selectedIndex;
globalThis.__val1 = s.value;
"##,
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__r1)").unwrap().value,
        "true",
        "SELECT 上 ArrowDown 须被消费"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__idx1)").unwrap().value,
        "3",
        "ArrowDown 须移到 index 3（d）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__val1)").unwrap().value,
        "d",
        "ArrowDown 后 value 须为 'd'"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__ev)").unwrap().value,
        "input,change",
        "选中变化须派 input+change 事件序"
    );
    // ②：ArrowDown 再按（已到末尾）→ clamp 保持 index 3、无事件。
    sandbox
        .execute(
            r##"
globalThis.__ev2 = [];
var s2 = document.getElementById("s");
s2.addEventListener("input", function () { __ev2.push("input"); });
globalThis.__r2 = __zw_select_key_action("#s", "ArrowDown");
globalThis.__idx2 = s2.selectedIndex;
"##,
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__r2)").unwrap().value,
        "true",
        "边界 ArrowDown 仍被消费（无移动）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__idx2)").unwrap().value,
        "3",
        "末尾 ArrowDown 须 clamp 保持 index 3"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__ev2)").unwrap().value,
        "",
        "无选中变化不得派事件"
    );
    // ③：Home/End 跳转 + ArrowUp 跳过 disabled（从 0 ArrowUp 无处可去 → clamp；End→3、Home→0）。
    sandbox
        .execute(
            r##"
var s3 = document.getElementById("s");
globalThis.__o = [];
__zw_select_key_action("#s", "Home");
__o.push("home:" + s3.selectedIndex);
__zw_select_key_action("#s", "End");
__o.push("end:" + s3.selectedIndex);
__zw_select_key_action("#s", "ArrowUp");
__o.push("up:" + s3.selectedIndex);
"##,
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__o)").unwrap().value,
        "home:0,end:3,up:2",
        "Home→0 / End→3 / ArrowUp 从 3 跳过 disabled(2? b=1 disabled) → 2(c)"
    );
    // ④：非 SELECT 目标 no-op。
    sandbox
        .execute("globalThis.__r4 = __zw_select_key_action('#notsel', 'ArrowDown');")
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__r4)").unwrap().value,
        "false",
        "非 SELECT 目标须 no-op 返 false"
    );
}

#[test]
fn test_radio_arrow_navigation_r3254_k5() {
    // R3254-K5 扩展（M3 切片 2，2026-09-07）：radio 方向键组内移动——同 name 组
    // 文档序，ArrowDown/Right=下一 enabled、ArrowUp/Left=上一 enabled（不回绕），
    // checked 属性迁移（SetAttr/RemoveAttr）+ input/change 事件。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><input type=radio name=g id=r1 value=1>\
<input type=radio name=g id=r2 value=2 disabled>\
<input type=radio name=g id=r3 value=3 checked>\
<input type=radio name=g id=r4 value=4></body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ①：从 r3（checked）ArrowDown → 跳过无（r4 enabled）→ r4 checked。
    sandbox
        .execute(
            r##"
globalThis.__ev = [];
var r3 = document.getElementById("r3");
r3.addEventListener("input", function () { __ev.push("input"); });
r3.addEventListener("change", function () { __ev.push("change"); });
globalThis.__r1 = __zw_select_key_action("#r3", "ArrowDown");
globalThis.__c1 = document.getElementById("r4").checked;
"##,
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__r1)").unwrap().value,
        "true",
        "radio 上 ArrowDown 须被消费"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__c1)").unwrap().value,
        "true",
        "ArrowDown 后 r4 须 checked"
    );
    // ②：从 r4 ArrowDown → 无下一 enabled → clamp（r4 保持）。
    sandbox
        .execute(
            r##"
var r4 = document.getElementById("r4");
globalThis.__r2 = __zw_select_key_action("#r4", "ArrowDown");
globalThis.__c2 = r4.checked;
"##,
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__r2)").unwrap().value,
        "true",
        "边界 ArrowDown 仍消费"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__c2)").unwrap().value,
        "true",
        "边界 clamp：r4 保持 checked"
    );
    // ③：从 r4 ArrowUp → 跳过 disabled r2? r3 在 r2 后——向上首个 enabled 是 r3 → checked 迁移回 r3。
    sandbox
        .execute(
            r##"
var r4b = document.getElementById("r4");
globalThis.__r3 = __zw_select_key_action("#r4", "ArrowUp");
globalThis.__c3a = document.getElementById("r3").checked;
globalThis.__c3b = r4b.checked;
"##,
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__r3)").unwrap().value,
        "true",
        "ArrowUp 被消费"
    );
    assert_eq!(
        sandbox
            .execute("String(globalThis.__c3a + '/' + String(globalThis.__c3b))")
            .unwrap()
            .value,
        "true/false",
        "ArrowUp 须迁移 checked：r3=true、r4=false"
    );
}

#[test]
fn test_contenteditable_typing_r3254_m2() {
    // R3254-M2 切片 2（editing goal，2026-09-07）：contenteditable 键入/删除管线——
    // shim __zw_is_ce_host / __zw_ce_insert / __zw_ce_delete。
    // ① 键入：caret 处插入文本节点 + caret 随之移动 + beforeinput/input 事件序；
    // ② 布尔属性形态（`<div contenteditable>`）识别；③ 非 CE 元素 no-op；
    // ④ Backspace 删 caret 前一单元（代理对安全）+ caret 回落；
    // ⑤ 空选区键入 no-op 零事件（selection-compat M2，2026-11-04：无选区即编辑命令
    // no-op，上游 no-beforeinput-when-no-selection 锚；原「空选 caret 落宿主开头」
    // 兜底已按 Chromium 语义移除）。
    // 驱动路径：宿主 keydown 默认动作 → webview InsertText/DeleteBackward CE 分支
    //（script_contenteditable_probe/insert/delete）。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><div id=ce contenteditable>ab</div><p id=p>plain</p></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ①+②：CE 宿主键入——显式建 caret 于宿主开头（selection-compat M2 后无选区不再
    // 合成兜底 caret；真实浏览器聚焦宿主即有初选区），插 'X' 后文本 'Xab'，caret 在 1。
    sandbox
        .execute(
            r##"
globalThis.__ev = [];
var ce = document.getElementById("ce");
ce.addEventListener("beforeinput", function (e) { __ev.push("before:" + e.inputType + ":" + e.data + ":" + e.cancelable); });
ce.addEventListener("input", function (e) { __ev.push("in:" + e.inputType + ":" + e.data); });
globalThis.__probe = __zw_is_ce_host(ce);
var _r0 = document.createRange();
_r0.setStart(ce.firstChild, 0);
_r0.collapse(true);
getSelection().removeAllRanges();
getSelection().addRange(_r0);
__zw_ce_insert("#ce", "X");
globalThis.__text = ce.textContent;
globalThis.__caret = getSelection().rangeCount > 0
  ? getSelection()._ranges[0].startOffset + "@" + (getSelection()._ranges[0].startContainer === ce.firstChild ? "t" : "?")
  : "none";
"##,
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__probe)").unwrap().value,
        "true",
        "__zw_is_ce_host 须识别布尔形态 contenteditable 属性"
    );
    // DOM 变更经 nodeValue splice → SetChildText mutation 流转宿主（shim 视图
    // textContent 是 host 快照，mutation 异步回写——断言以 mutation 为事实源）。
    {
        let m = mutations.lock().unwrap();
        let has_set = m.iter().any(|mm| {
            matches!(mm, DomMutation::SetChildText { parent_selector, child_index: 0, text }
                if parent_selector.contains("ce") && text == "Xab")
        });
        assert!(
            has_set,
            "CE 键入须经 SetChildText mutation 落宿主（#ce child 0 → 'Xab'），实际: {:?}",
            m.iter().rev().take(6).collect::<Vec<_>>()
        );
    }
    assert_eq!(
        sandbox.execute("String(globalThis.__caret)").unwrap().value,
        "1@t",
        "CE 键入后 caret 须移到插入文本尾（offset 1，text 节点）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__ev)").unwrap().value,
        "before:insertText:X:true,in:insertText:X",
        "CE 键入须派 beforeinput(cancelable,data)+input(data) 事件序"
    );
    // ⑤：空选区键入 no-op（selection-compat M2，2026-11-04）——无选区 = 编辑命令
    // no-op：零 DOM 变异、textContent 不变、零 beforeinput/input。
    let before_no_sel = mutations.lock().unwrap().len();
    sandbox
        .execute(
            r##"
getSelection().removeAllRanges();
globalThis.__evLen5 = globalThis.__ev.length;
globalThis.__t5 = document.getElementById("ce").textContent;
__zw_ce_insert("#ce", "Z");
globalThis.__t5b = document.getElementById("ce").textContent;
globalThis.__evLen5b = globalThis.__ev.length;
"##,
        )
        .unwrap();
    assert_eq!(
        mutations.lock().unwrap().len(),
        before_no_sel,
        "空选区键入须零 DOM 变异"
    );
    assert_eq!(
        sandbox
            .execute("String(globalThis.__t5 === globalThis.__t5b)")
            .unwrap()
            .value,
        "true",
        "空选区键入须 no-op（textContent 不变）"
    );
    assert_eq!(
        sandbox
            .execute("String(globalThis.__evLen5 === globalThis.__evLen5b)")
            .unwrap()
            .value,
        "true",
        "空选区键入须零事件"
    );
    // ③：非 CE 元素 no-op。
    sandbox
        .execute(
            r##"
globalThis.__t3 = document.getElementById("p").textContent;
__zw_ce_insert("#p", "Y");
globalThis.__t3b = document.getElementById("p").textContent;
"##,
        )
        .unwrap();
    assert_eq!(
        sandbox
            .execute("String(globalThis.__t3 === globalThis.__t3b)")
            .unwrap()
            .value,
        "true",
        "非 CE 元素 __zw_ce_insert 须 no-op"
    );
    // ④：caret 在文本中间（offset 2，'Xab' 中 a 后）Backspace 删 'a' → 'Xb'，caret 回落 1。
    sandbox
        .execute(
            r##"
var ce2 = document.getElementById("ce");
var tn = ce2.firstChild;
var r2 = document.createRange();
r2.setStart(tn, 2);
r2.collapse(true);
getSelection().removeAllRanges();
getSelection().addRange(r2);
globalThis.__ev4 = [];
ce2.addEventListener("input", function (e) { __ev4.push("in:" + e.inputType); });
__zw_ce_delete("#ce");
globalThis.__text4 = ce2.textContent;
globalThis.__caret4 = getSelection()._ranges[0].startOffset;
"##,
        )
        .unwrap();
    {
        let m = mutations.lock().unwrap();
        let has_del = m.iter().any(|mm| {
            matches!(mm, DomMutation::SetChildText { parent_selector, child_index: 0, text }
                if parent_selector.contains("ce") && text == "Xb")
        });
        assert!(
            has_del,
            "CE Backspace 须经 SetChildText mutation 删 caret 前单元（→ 'Xb'），实际: {:?}",
            m.iter().rev().take(6).collect::<Vec<_>>()
        );
    }
    assert_eq!(
        sandbox.execute("String(globalThis.__caret4)").unwrap().value,
        "1",
        "CE Backspace 后 caret 须回落到删除点"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__ev4)").unwrap().value,
        "in:deleteContentBackward",
        "CE Backspace 须派 input(deleteContentBackward)"
    );
    // ⑤：caret 在文本节点起点 Backspace no-op（跨节点回退不做，记录限制）。
    sandbox
        .execute(
            r##"
var ce3 = document.getElementById("ce");
var r3 = document.createRange();
r3.setStart(ce3.firstChild, 0);
r3.collapse(true);
getSelection().removeAllRanges();
getSelection().addRange(r3);
globalThis.__text5 = ce3.textContent;
__zw_ce_delete("#ce");
globalThis.__text5b = ce3.textContent;
"##,
        )
        .unwrap();
    assert_eq!(
        sandbox
            .execute("String(globalThis.__text5 === globalThis.__text5b)")
            .unwrap()
            .value,
        "true",
        "caret 在文本节点起点 Backspace 须 no-op（起点无前单元）"
    );
}

#[test]
fn test_element_reflected_props_r2805() {
    // R2805：element reflected 属性簇（tabIndex/title/lang/dir）。get 反射同名 attribute（tabIndex 数值，
    // 无→-1；title/lang/dir 无→''），set 写 attribute。照 id/className reflected 模式（get+set trap）。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><a id=a href=# tabindex=3 title=hi lang=ja dir=rtl>x</a><div id=d>y</div></body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // get：反射 attribute（tabIndex 数值 / title·lang·dir 串）。
    sandbox
        .execute(
            "var a = document.getElementById('a');\
             globalThis.__ti = a.tabIndex;\
             globalThis.__tt = a.title; globalThis.__tl = a.lang; globalThis.__td = a.dir;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__ti)").unwrap().value,
        "3",
        "tabIndex 须反射 tabindex 属性值"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__tt)").unwrap().value,
        "hi",
        "title 须反射 title 属性"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__tl)").unwrap().value,
        "ja",
        "lang 须反射 lang 属性"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__td)").unwrap().value,
        "rtl",
        "dir 须反射 dir 属性"
    );

    // 无属性默认：tabIndex → -1；title/lang/dir → ''。
    sandbox
        .execute(
            "var d = document.getElementById('d');\
             globalThis.__dti = d.tabIndex;\
             globalThis.__dtt = d.title; globalThis.__dtl = d.lang; globalThis.__dtd = d.dir;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__dti)").unwrap().value,
        "-1",
        "无 tabindex 属性 tabIndex 须 -1"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__dtt)").unwrap().value,
        "",
        "无 title 属性 title 须 ''"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__dtl)").unwrap().value,
        "",
        "无 lang 属性 lang 须 ''"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__dtd)").unwrap().value,
        "",
        "无 dir 属性 dir 须 ''"
    );

    // set：写 attribute 并经属性反射同步读回（mutation 异步入队，getAttribute 读 stale 快照——同
    // value/className 既有限制；属性 get 经客户端缓存同步往返，是正确可测行为）。
    sandbox
        .execute(
            "d.tabIndex = 5; d.title = 'tip'; d.lang = 'en'; d.dir = 'ltr';\
             globalThis.__sti = d.tabIndex;\
             globalThis.__stt = d.title; globalThis.__stl = d.lang; globalThis.__std = d.dir;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__sti)").unwrap().value,
        "5",
        "tabIndex set 后读回 5"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__stt)").unwrap().value,
        "tip",
        "title set 后读回"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__stl)").unwrap().value,
        "en",
        "lang set 后读回"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__std)").unwrap().value,
        "ltr",
        "dir set 后读回"
    );

    // tabIndex set 非数值（NaN）lenient 忽略（不写 attribute，读回仍原值）。
    sandbox
        .execute("d.tabIndex = 'abc'; globalThis.__nti = d.tabIndex;")
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__nti)").unwrap().value,
        "5",
        "tabIndex set NaN 须 lenient 忽略（读回原 5）"
    );
}

#[test]
fn test_element_reflected_props2_r2806() {
    // R2806：reflected 簇 #2——contentEditable/isContentEditable + accessKey（编辑器栈锚 + a11y）。
    // contentEditable 字符串反射（无 → 'inherit'）+ client cache 同步往返；isContentEditable 计算 bool；
    // accessKey 字符串反射（无 → ''）+ cache。draggable/spellcheck 为枚举属性（非 presence-bool）defer。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><div id=e contenteditable=true accesskey=w>x</div><div id=p>y</div></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // contentEditable get：有属性 → 'true'；accessKey get → 'w'。
    sandbox
        .execute(
            "var e = document.getElementById('e');\
             globalThis.__ce = e.contentEditable;\
             globalThis.__ak = e.accessKey;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__ce)").unwrap().value,
        "true",
        "contentEditable 须反射 contenteditable='true'"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__ak)").unwrap().value,
        "w",
        "accessKey 须反射 accesskey='w'"
    );

    // 无属性默认：contentEditable → 'inherit'；accessKey → ''。
    sandbox
        .execute(
            "var p = document.getElementById('p');\
             globalThis.__pce = p.contentEditable;\
             globalThis.__pak = p.accessKey;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__pce)").unwrap().value,
        "inherit",
        "无 contenteditable 属性 contentEditable 须 'inherit'"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__pak)").unwrap().value,
        "",
        "无 accesskey 属性 accessKey 须 ''"
    );

    // contentEditable set + 同步读回 + isContentEditable=true。
    sandbox
        .execute(
            "p.contentEditable = 'true';\
             globalThis.__sce = p.contentEditable;\
             globalThis.__ice = p.isContentEditable;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__sce)").unwrap().value,
        "true",
        "contentEditable set='true' 后读回"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__ice)").unwrap().value,
        "true",
        "isContentEditable 须当 contentEditable='true' 时 true"
    );

    // contentEditable set 'false' → isContentEditable=false。
    sandbox
        .execute("p.contentEditable = 'false'; globalThis.__ice2 = p.isContentEditable;")
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__ice2)").unwrap().value,
        "false",
        "contentEditable='false' 时 isContentEditable 须 false"
    );

    // accessKey set + 同步读回。
    sandbox
        .execute("p.accessKey = 'k'; globalThis.__sak = p.accessKey;")
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__sak)").unwrap().value,
        "k",
        "accessKey set 后读回"
    );
}

#[test]
fn test_contenteditable_enter_r3254_m2() {
    // R3254-M2 切片 3（editing goal，2026-09-07）：CE 宿主 Enter 换行——
    // __zw_ce_enter：caret 处插 `<br>`（insertLineBreak 语义；insertParagraph 块级
    // 拆分 defer 记录），经 innerHTML setter → SetInnerHtml mutation 流转宿主。
    // ① caret 在宿主直子文本节点内 → SetInnerHtml mutation 含 `<br>`；
    // ② beforeinput(insertLineBreak, cancelable) → input 事件序；
    // ③ caret 移到 `<br>` 后（宿主元素边界）；④ 非 CE / 非直子文本 caret no-op。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><div id=ce contenteditable>abcd</div><p id=p>plain</p></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ①+②+③：caret 在 'abcd' offset 2 → innerHTML 变更 'ab<br>cd' + 事件序 + caret 元素边界。
    sandbox
        .execute(
            r##"
globalThis.__ev = [];
var ce = document.getElementById("ce");
ce.addEventListener("beforeinput", function (e) { __ev.push("before:" + e.inputType + ":" + e.cancelable); });
ce.addEventListener("input", function (e) { __ev.push("in:" + e.inputType); });
var tn = ce.firstChild;
var r = document.createRange();
r.setStart(tn, 2);
r.collapse(true);
getSelection().removeAllRanges();
getSelection().addRange(r);
__zw_ce_enter("#ce");
globalThis.__caret = getSelection()._ranges[0].startContainer === ce
  ? "el:" + getSelection()._ranges[0].startOffset : "?";
"##,
        )
        .unwrap();
    {
        // 尾簇 34 校准：CE Enter 变更走**本地 shim 树**（SetChildText 选区拆分 +
        // CreateElement(br)/AppendChild + tail CreateTextNode/AppendChild——取代
        // SetInnerHtml mutation；innerHTML setter 的异步 apply 使 input handler
        // 同步读空——同族可见性修复）。正序：SetChildText → CreateElement(br) →
        // AppendChild(br) → CreateTextNode(tail) → AppendChild(tail)。
        let m = mutations.lock().unwrap();
        let has_br = m
            .iter()
            .any(|mm| matches!(mm, DomMutation::CreateElement { tag, .. } if tag == "br"))
            && m.iter().any(|mm| {
                matches!(mm, DomMutation::AppendChild { parent_selector, .. }
                if parent_selector.contains("ce"))
            });
        assert!(
            has_br,
            "CE Enter 须经本地树 mutation 插 <br>（CreateElement(br)+AppendChild），实际: {:?}",
            m.iter().rev().take(8).collect::<Vec<_>>()
        );
    }
    assert_eq!(
        sandbox.execute("String(globalThis.__ev)").unwrap().value,
        "before:insertLineBreak:true,in:insertLineBreak",
        "CE Enter 须派 beforeinput(insertLineBreak, cancelable) + input 事件序"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__caret)").unwrap().value,
        "el:1",
        "CE Enter 后 caret 须移到 <br> 后（宿主 offset 1 元素边界）"
    );
    // ④：caret 在非直子文本（<p> 内）→ no-op。
    sandbox
        .execute(
            r##"
globalThis.__ev2 = [];
var p = document.getElementById("p");
var tn2 = p.firstChild;
var r2 = document.createRange();
r2.setStart(tn2, 1);
r2.collapse(true);
getSelection().removeAllRanges();
getSelection().addRange(r2);
__zw_ce_enter("#p");
"##,
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__ev2)").unwrap().value,
        "",
        "非 CE 目标 __zw_ce_enter 须 no-op（零事件）"
    );
}

#[test]
fn test_element_aria_r2807() {
    // R2807：element.role + aria-* 反射簇（ARIA a11y 高频）。通用 _ariaAttrName 映射 ariaXxx↔aria-xxx
    //（ariaLabelledBy→aria-labelledby 单 hyphen，非 _camelToKebab 的双 hyphen）。_reflectedAttrs 缓存同步往返。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><button id=b role=button aria-label=Save aria-labelledby=l1 aria-valuenow=50>x</button></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // role get（读 role 属性）+ aria* get（读 aria-* 属性，验单/多词映射）。
    sandbox
        .execute(
            "var b = document.getElementById('b');\
             globalThis.__role = b.role;\
             globalThis.__al = b.ariaLabel;\
             globalThis.__alb = b.ariaLabelledBy;\
             globalThis.__avn = b.ariaValueNow;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__role)").unwrap().value,
        "button",
        "role 须反射 role 属性"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__al)").unwrap().value,
        "Save",
        "ariaLabel 须反射 aria-label"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__alb)").unwrap().value,
        "l1",
        "ariaLabelledBy 须反射 aria-labelledby（单 hyphen）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__avn)").unwrap().value,
        "50",
        "ariaValueNow 须反射 aria-valuenow"
    );

    // set + 同步读回（缓存往返）：role + aria*。
    sandbox
        .execute(
            "b.role = 'link'; b.ariaLabel = 'Submit'; b.ariaExpanded = 'true';\
             globalThis.__srole = b.role;\
             globalThis.__sal = b.ariaLabel;\
             globalThis.__sae = b.ariaExpanded;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__srole)").unwrap().value,
        "link",
        "role set 后读回"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__sal)").unwrap().value,
        "Submit",
        "ariaLabel set 后读回"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__sae)").unwrap().value,
        "true",
        "ariaExpanded set 后读回（aria-expanded）"
    );

    // 缺省 null（刀k362b 纯反射化：WAI-ARIA 1.3 §6.3.2「a missing ARIA attribute will
    // return null」；旧 R5009「初始 unset → ''」语义已随刀退役）。
    sandbox
        .execute(
            "var d = document.createElement('div');\
             globalThis.__dr = d.role; globalThis.__dal = d.ariaLabel;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__dr)").unwrap().value,
        "null",
        "无 role 属性 role 须 null（§6.3.2 missing → null）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__dal)").unwrap().value,
        "null",
        "无 aria-label ariaLabel 须 null（§6.3.2 missing → null）"
    );
}

#[test]
fn test_document_stylesheets_r2808() {
    // R2808：CSSStyleSheet 只读 CSSOM——document.styleSheets 真 backing `<style>` + cssRules 读 +
    // CSSRule.selectorText/cssText/type。host 经 `__zw_style_rules`（parse_stylesheet + Selector 序列化）。
    // insertRule/deleteRule/`<link>` defer。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><head><style>p { color: red; } .a > b { font-size: 14px; }</style></head><body><p>x</p></body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // document.styleSheets.length === 1（一个 <style>）；ownerNode 为 style 元素。
    sandbox
        .execute(
            "globalThis.__sheets = document.styleSheets;\
             globalThis.__len = __sheets.length;\
             globalThis.__sheet = __sheets[0];\
             globalThis.__ownerTag = __sheet.ownerNode ? __sheet.ownerNode.tagName : '';",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__len)").unwrap().value,
        "1",
        "styleSheets 须含 1 个 <style>"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__ownerTag)").unwrap().value,
        "STYLE",
        "sheet.ownerNode 须为 <style> 元素"
    );

    // cssRules.length === 2；rule[0] selectorText 'p' + cssText 含 'color: red' + type=1。
    sandbox
        .execute(
            "globalThis.__rc = globalThis.__sheet.cssRules.length;\
             globalThis.__r0s = globalThis.__sheet.cssRules[0].selectorText;\
             globalThis.__r0c = globalThis.__sheet.cssRules[0].cssText;\
             globalThis.__r0t = globalThis.__sheet.cssRules[0].type;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__rc)").unwrap().value,
        "2",
        "cssRules 须含 2 条规则"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__r0s)").unwrap().value,
        "p",
        "cssRules[0].selectorText 须 'p'"
    );
    assert_eq!(
        sandbox
            .execute("String(globalThis.__r0c.indexOf('color: red') >= 0)")
            .unwrap()
            .value,
        "true",
        "cssRules[0].cssText 须含 'color: red'"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__r0t)").unwrap().value,
        "1",
        "cssRules[0].type 须 1（STYLE_RULE）"
    );

    // rule[1] selectorText '.a > b'（组合器序列化）+ cssText 含 'font-size: 14px'。
    sandbox
        .execute(
            "globalThis.__r1s = globalThis.__sheet.cssRules[1].selectorText;\
             globalThis.__r1c = globalThis.__sheet.cssRules[1].cssText;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__r1s)").unwrap().value,
        ".a > b",
        "cssRules[1].selectorText 须含组合器 '.a > b'"
    );
    assert_eq!(
        sandbox
            .execute("String(globalThis.__r1c.indexOf('font-size: 14px') >= 0)")
            .unwrap()
            .value,
        "true",
        "cssRules[1].cssText 须含 'font-size: 14px'"
    );

    // 无 <style> 文档 → styleSheets.length === 0。
    let dom_html2: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body><p>no style</p></body></html>".to_string()));
    let mutations2: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let page_url2: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let mut sandbox2 = V8Sandbox::with_config(zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    })
    .unwrap();
    sandbox2.execute(generate_js_dom_shim()).unwrap();
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(
        &mut sandbox2,
        &mutations2,
        &dom_html2,
        &page_url2,
        &canvas_registry,
        None,
    );
    assert_eq!(
        sandbox2.execute("String(document.styleSheets.length)").unwrap().value,
        "0",
        "无 <style> 时 styleSheets.length 须 0"
    );
}

#[test]
fn test_stylesheets_write_r2809() {
    // R2809：CSSStyleSheet 写路径——insertRule/deleteRule。维护 client cache（同步读回真值）+ flush 重建
    // `<style>` 文本经 __zw_set_text（下次 render cascade，视觉异步；JS 契约同步）。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><head><style>p { color: red; }</style></head><body><p>x</p></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // 初始 cssRules.length === 1（'p'）。
    sandbox
        .execute("globalThis.__sheet = document.styleSheets[0]; globalThis.__l0 = globalThis.__sheet.cssRules.length;")
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__l0)").unwrap().value,
        "1",
        "初始 cssRules 须 1 条"
    );

    // insertRule('div { color: blue; }', 0)：返 0 + length=2 + [0]='div'（插入首位）+ [1]='p'（原规则后移）。
    sandbox
        .execute(
            "globalThis.__idx = globalThis.__sheet.insertRule('div { color: blue; }', 0);\
             globalThis.__l1 = globalThis.__sheet.cssRules.length;\
             globalThis.__s0 = globalThis.__sheet.cssRules[0].selectorText;\
             globalThis.__s1 = globalThis.__sheet.cssRules[1].selectorText;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__idx)").unwrap().value,
        "0",
        "insertRule 须返插入 index 0"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__l1)").unwrap().value,
        "2",
        "insertRule 后 cssRules.length 须 2"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__s0)").unwrap().value,
        "div",
        "cssRules[0] 须为插入的 'div'"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__s1)").unwrap().value,
        "p",
        "cssRules[1] 须为原 'p'（后移）"
    );
    // 插入规则的 cssText 含 'color: blue'。
    assert_eq!(
        sandbox
            .execute("String(globalThis.__sheet.cssRules[0].cssText.indexOf('color: blue') >= 0)")
            .unwrap()
            .value,
        "true",
        "插入规则 cssText 须含 'color: blue'"
    );

    // insertRule 不带 index → 末尾追加，返末尾 index。
    sandbox
        .execute(
            "globalThis.__idx2 = globalThis.__sheet.insertRule('span { color: green; }');\
             globalThis.__l2 = globalThis.__sheet.cssRules.length;\
             globalThis.__sEnd = globalThis.__sheet.cssRules[2].selectorText;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__idx2)").unwrap().value,
        "2",
        "末尾 insertRule 须返 index 2"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__l2)").unwrap().value,
        "3",
        "末尾追加后 length 须 3"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__sEnd)").unwrap().value,
        "span",
        "末尾规则须 'span'"
    );

    // deleteRule(0)：移除 'div' + length=2 + [0]='p'（回原首位）。
    sandbox
        .execute(
            "globalThis.__sheet.deleteRule(0);\
             globalThis.__l3 = globalThis.__sheet.cssRules.length;\
             globalThis.__s0b = globalThis.__sheet.cssRules[0].selectorText;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__l3)").unwrap().value,
        "2",
        "deleteRule 后 length 须 2"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__s0b)").unwrap().value,
        "p",
        "deleteRule(0) 后 [0] 须回 'p'"
    );

    // 写回 `<style>` 文本（flush）：mutations 含 SetText（验证写源生效，cascade 下次 render）。
    let muts = mutations.lock().unwrap();
    let has_set_text = muts.iter().any(|m| matches!(m, DomMutation::SetText { .. }));
    drop(muts);
    assert!(
        has_set_text,
        "insertRule/deleteRule 须经 __zw_set_text 写回 <style> 文本（flush）"
    );
}

#[test]
fn test_stylesheet_add_rule_remove_rule_r3276() {
    // R3276：CSSStyleSheet IE legacy 别名 addRule/removeRule 真实化。
    // 旧实现：addRule 恒返 -1 不插规则，removeRule no-op → 旧 CSS-in-JS 库 / legacy 样式注入走此路径
    // 时样式静默丢失。spec（IE 扩展，Chrome/Firefox 保留兼容）：
    //   addRule(selector, styleBlock, index?) → 组合 `selector{styleBlock}` 调 insertRule，恒返 -1。
    //   removeRule(index) → 等价 deleteRule(index)。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><head><style>p { color: red; }</style></head><body><p>x</p></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    sandbox
        .execute("globalThis.__sheet = document.styleSheets[0];")
        .unwrap();

    // addRule('h1', 'color: blue', 0)：恒返 -1（IE 成功 marker）+ 规则真实插入（length 2 + [0]='h1'）。
    sandbox
        .execute(
            "globalThis.__ret = globalThis.__sheet.addRule('h1', 'color: blue', 0);\
             globalThis.__l1 = globalThis.__sheet.cssRules.length;\
             globalThis.__s0 = globalThis.__sheet.cssRules[0].selectorText;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__ret)").unwrap().value,
        "-1",
        "addRule 恒返 -1（IE legacy 成功 marker）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__l1)").unwrap().value,
        "2",
        "addRule 后 cssRules.length 须 2（规则真实插入）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__s0)").unwrap().value,
        "h1",
        "addRule 插入首位须为 'h1'"
    );
    // 插入规则的声明块（styleBlock）真实写入 cssText。
    assert_eq!(
        sandbox
            .execute("String(globalThis.__sheet.cssRules[0].cssText.indexOf('color: blue') >= 0)")
            .unwrap()
            .value,
        "true",
        "addRule 组合的 styleBlock 须写进 cssText"
    );

    // addRule 不带 index → 末尾追加（insertRule clamp），仍返 -1。
    sandbox
        .execute(
            "globalThis.__ret2 = globalThis.__sheet.addRule('span', 'color: green');\
             globalThis.__l2 = globalThis.__sheet.cssRules.length;\
             globalThis.__sEnd = globalThis.__sheet.cssRules[2].selectorText;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__ret2)").unwrap().value,
        "-1",
        "addRule（末尾追加）仍返 -1"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__l2)").unwrap().value,
        "3",
        "末尾 addRule 后 length 须 3"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__sEnd)").unwrap().value,
        "span",
        "末尾规则须 'span'"
    );

    // removeRule(0)：等价 deleteRule(0)——移除 'h1' + length=2 + [0]='p'。
    sandbox
        .execute(
            "globalThis.__sheet.removeRule(0);\
             globalThis.__l3 = globalThis.__sheet.cssRules.length;\
             globalThis.__s0b = globalThis.__sheet.cssRules[0].selectorText;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__l3)").unwrap().value,
        "2",
        "removeRule(0) 后 length 须 2（真实删除）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__s0b)").unwrap().value,
        "p",
        "removeRule(0) 后 [0] 须回 'p'"
    );

    // 写回 `<style>` 文本（flush）：addRule/removeRule 经 insertRule/deleteRule → __zw_set_text。
    let muts = mutations.lock().unwrap();
    let has_set_text = muts.iter().any(|m| matches!(m, DomMutation::SetText { .. }));
    drop(muts);
    assert!(
        has_set_text,
        "addRule/removeRule 须经 insertRule/deleteRule flush 写回 <style> 文本"
    );
}

#[test]
fn test_stylesheets_rule_style_r2810() {
    // R2810：CSSRule.style per-rule CSSStyleDeclaration——sheet.cssRules[0].style 单声明读/写。
    // backed by 规则声明块（从 cssText body 解析有序 declarations）+ mutation flush 写回 `<style>` 源
    // （复用 R2809 flushToOwner）。per-property get/set（camelCase↔kebab）+ getPropertyValue/setProperty/
    // removeProperty + cssText + item/length。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><head><style>p { color: red; font-size: 14px; }</style></head><body><p>x</p></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // document.styleSheets 每次访问重建新 sheet（R2808 已知限制 ⑤，live DOM 重查）——故 rule/style 须
    // 一次捕获并复用引用，跨访问读取会落到新对象（host stale）。CSS-in-JS 常规用法即持引用编辑。
    sandbox
        .execute(
            "globalThis.__rule = document.styleSheets[0].cssRules[0];\
             globalThis.__st = __rule.style;",
        )
        .unwrap();

    // style 读既有声明：style.color='red' / getPropertyValue('font-size')='14px' / length=2 / item(0)='color'。
    sandbox
        .execute(
            "globalThis.__c = __st.color;\
             globalThis.__fs = __st.getPropertyValue('font-size');\
             globalThis.__len = __st.length;\
             globalThis.__item0 = __st.item(0);\
             globalThis.__camel = __st.fontSize;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__c)").unwrap().value,
        "red",
        "style.color 须读回既有 'red'"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__fs)").unwrap().value,
        "14px",
        "getPropertyValue('font-size') 须 '14px'"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__camel)").unwrap().value,
        "14px",
        "camelCase style.fontSize 须 '14px'"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__len)").unwrap().value,
        "2",
        "style.length 须 2（color + font-size）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__item0)").unwrap().value,
        "color",
        "style.item(0) 须 'color'"
    );

    // set 既有属性：style.color='blue' → 同一 rule.cssText 反映 'color: blue' + flush 写回（SetText）。
    mutations.lock().unwrap().clear();
    // 测试内 drain → 同步 bump drain 代际（增量视图链前提，见 MUT_DRAIN_GEN）。
    crate::js_dom_bridge::bump_mut_drain_gen();
    sandbox
        .execute("globalThis.__st.color = 'blue'; globalThis.__rc = __rule.cssText;")
        .unwrap();
    assert_eq!(
        sandbox
            .execute("String(globalThis.__rc.indexOf('color: blue') >= 0)")
            .unwrap()
            .value,
        "true",
        "style.color='blue' 后 rule.cssText 须含 'color: blue'"
    );
    assert_eq!(
        sandbox
            .execute("String(globalThis.__rc.indexOf('color: red') >= 0)")
            .unwrap()
            .value,
        "false",
        "旧值 'color: red' 须被替换移除"
    );
    let muts = mutations.lock().unwrap();
    let has_set_text = muts.iter().any(|m| matches!(m, DomMutation::SetText { .. }));
    drop(muts);
    assert!(
        has_set_text,
        "style mutation 须经 flush __zw_set_text 写回 <style> 文本"
    );

    // setProperty 新增属性 + camelCase set + cssText 整体读。
    sandbox
        .execute(
            "globalThis.__st.setProperty('background', 'yellow');\
             globalThis.__st.marginTop = '8px';\
             globalThis.__decl = __st.cssText;",
        )
        .unwrap();
    assert_eq!(
        sandbox
            .execute("String(globalThis.__decl.indexOf('background: yellow') >= 0)")
            .unwrap()
            .value,
        "true",
        "setProperty('background','yellow') 须入声明块"
    );
    assert_eq!(
        sandbox
            .execute("String(globalThis.__decl.indexOf('margin-top: 8px') >= 0)")
            .unwrap()
            .value,
        "true",
        "camelCase style.marginTop='8px' 须归一为 'margin-top: 8px'"
    );

    // removeProperty('color') → 返旧值 'blue' + 声明块不再含 color。
    sandbox
        .execute(
            "globalThis.__prev = __st.removeProperty('color');\
             globalThis.__hasColor = __st.cssText.indexOf('color:') >= 0;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__prev)").unwrap().value,
        "blue",
        "removeProperty 须返被移除的旧值 'blue'"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__hasColor)").unwrap().value,
        "false",
        "removeProperty('color') 后声明块不再含 'color:'"
    );

    // cssText 整体写 → 替换全部声明（同一 style 对象读 width）。
    sandbox
        .execute(
            "globalThis.__st.cssText = 'width: 100px; height: 50px';\
             globalThis.__after = __st.length;\
             globalThis.__w = __st.width;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__after)").unwrap().value,
        "2",
        "cssText 整体写后 length 须为 2（替换全部）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__w)").unwrap().value,
        "100px",
        "cssText 写后 style.width 须 '100px'"
    );
}

#[test]
fn test_cssom_declared_color_token_serialization_t46() {
    // T46 DF-2/DF-3/TV-2：rule.style declared 值 color token 序列化专案钉（T45 归一臂行为
    // 保持 + T46 勘误）。期望对齐 CSS Color 4 §16.2（declared 值：named/system/deprecated/
    // transparent 保留 ASCII lowercase keyword，其余 sRGB → rgb()/rgba() legacy 逗号形）、
    // §16.1.1（legacy alpha 算法）、§16.6（currentcolor）；活体对照 Chrome 154
    //（cssText 写、IDL 写、setProperty 写、rule cssText 四路同形）。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><head><style>p { margin: 0 }</style></head><body><p>x</p></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // 逐案写 rule.style（cssText 整体写 / IDL 属性写 / setProperty 写）→ 读回。同一对象复用，
    // 整体写覆盖全部声明。custom property（--）与无 color token 值作行为保持对照。
    sandbox
        .execute(
            "globalThis.__st = document.styleSheets[0].cssRules[0].style;\
             globalThis.__res = {};\
             function __p(k, v) { globalThis.__res[k] = v; }\
             __st.cssText = 'color: #F00'; __p('hex3Upper', __st.color);\
             __st.cssText = 'color: #f00'; __p('hex3Lower', __st.color);\
             __st.cssText = 'color: #FF0000'; __p('hex6Upper', __st.color);\
             __st.cssText = 'color: #F00A'; __p('hex4Upper', __st.color);\
             __st.cssText = 'color: #FF0000AA'; __p('hex8Upper', __st.color);\
             __st.cssText = 'color: #ff000080'; __p('hex8Half', __st.color);\
             __st.cssText = 'color: #ff000001'; __p('hex8Eps', __st.color);\
             __st.cssText = 'color: transparent'; __p('transparent', __st.color);\
             __st.cssText = 'color: TRANSPARENT'; __p('transparentUpper', __st.color);\
             __st.cssText = 'color: RED'; __p('namedUpper', __st.color);\
             __st.cssText = 'color: red'; __p('namedLower', __st.color);\
             __st.cssText = 'color: REBECCAPURPLE'; __p('rebeccapurple', __st.color);\
             __st.cssText = 'color: CURRENTCOLOR'; __p('currentColorUpper', __st.color);\
             __st.cssText = 'border: 1px solid RED'; __p('namedInMixedValue', __st.cssText);\
             __st.color = 'BLUE'; __p('idlWriteUpper', __st.color);\
             __st.setProperty('color', 'PURPLE'); __p('setPropertyUpper', __st.color);\
             __st.cssText = '--x: RED'; __p('customPropVerbatim', __st.getPropertyValue('--x'));\
             JSON.stringify(globalThis.__res);",
        )
        .unwrap();
    // 整案对照：单断言全量 dump——失败即全部实际形态一次可见。
    assert_eq!(
        sandbox.execute("JSON.stringify(globalThis.__res)").unwrap().value,
        r#"{"hex3Upper":"rgb(255, 0, 0)","hex3Lower":"rgb(255, 0, 0)","hex6Upper":"rgb(255, 0, 0)","hex4Upper":"rgba(255, 0, 0, 0.667)","hex8Upper":"rgba(255, 0, 0, 0.667)","hex8Half":"rgba(255, 0, 0, 0.5)","hex8Eps":"rgba(255, 0, 0, 0.004)","transparent":"transparent","transparentUpper":"transparent","namedUpper":"red","namedLower":"red","rebeccapurple":"rebeccapurple","currentColorUpper":"currentcolor","namedInMixedValue":"border: 1px solid red;","idlWriteUpper":"blue","setPropertyUpper":"purple","customPropVerbatim":"RED"}"#,
        "T46 declared 值 color token 序列化全案（hex legacy 形 + alpha §16.1.1 + keyword ASCII lowercase）"
    );
}

#[test]
fn test_event_subclasses_r2811() {
    // R2811：Event 子类簇——UIEvent / MouseEvent / FocusEvent / WheelEvent / PointerEvent / InputEvent。
    // 现代输入事件表面：feature-detection（typeof === 'function'）+ `new MouseEvent('click',{clientX,...})`
    // 合成派发。经 _defineEventSubclass 工厂（复用 _makeEvent + 原型链 extends parent）。getModifierState 仅
    // 跟踪 Alt/Control/Meta/Shift；WheelEvent 有 DOM_DELTA_* 静态常量；createEvent 映射含 mouseevent。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // feature-detection：6 构造器均为 function。
    sandbox
        .execute(
            "globalThis.__fns = ['UIEvent','MouseEvent','FocusEvent','WheelEvent','PointerEvent','InputEvent']\
               .map(function(n){ return typeof globalThis[n] === 'function'; })\
               .every(Boolean);",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__fns)").unwrap().value,
        "true",
        "6 个 Event 子类构造器须均为 function"
    );

    // MouseEvent 字段 + instanceof 链（MouseEvent→UIEvent→Event）+ getModifierState。
    sandbox
        .execute(
            "globalThis.__me = new MouseEvent('click', { bubbles: true, clientX: 10, clientY: 20, button: 2, shiftKey: true });\
             globalThis.__meType = __me.type;\
             globalThis.__meBub = __me.bubbles;\
             globalThis.__meCX = __me.clientX;\
             globalThis.__meButton = __me.button;\
             globalThis.__meDef = __me.screenX;\
             globalThis.__meRel = __me.relatedTarget;\
             globalThis.__meChain = (__me instanceof MouseEvent) && (__me instanceof UIEvent) && (__me instanceof Event);\
             globalThis.__meShift = __me.getModifierState('Shift');\
             globalThis.__meAlt = __me.getModifierState('Alt');\
             globalThis.__meCaps = __me.getModifierState('CapsLock');",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__meType)").unwrap().value,
        "click",
        "MouseEvent type"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__meBub)").unwrap().value,
        "true",
        "MouseEvent bubbles 经 _makeEvent"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__meCX)").unwrap().value,
        "10",
        "MouseEvent clientX 来自 options"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__meButton)").unwrap().value,
        "2",
        "MouseEvent button"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__meDef)").unwrap().value,
        "0",
        "MouseEvent 默认 screenX=0"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__meRel)").unwrap().value,
        "null",
        "MouseEvent relatedTarget 默认 null"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__meChain)").unwrap().value,
        "true",
        "MouseEvent instanceof MouseEvent & UIEvent & Event（原型链）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__meShift)").unwrap().value,
        "true",
        "getModifierState('Shift') 跟踪 shiftKey"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__meAlt)").unwrap().value,
        "false",
        "getModifierState('Alt') 未设→false"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__meCaps)").unwrap().value,
        "false",
        "getModifierState('CapsLock') 未跟踪→false"
    );

    // WheelEvent delta + DOM_DELTA_* 常量 + instanceof MouseEvent。
    sandbox
        .execute(
            "globalThis.__we = new WheelEvent('wheel', { deltaY: 120, deltaMode: 1 });\
             globalThis.__weDY = __we.deltaY;\
             globalThis.__weDM = __we.deltaMode;\
             globalThis.__weConst = WheelEvent.DOM_DELTA_LINE;\
             globalThis.__weChain = (__we instanceof WheelEvent) && (__we instanceof MouseEvent);",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__weDY)").unwrap().value,
        "120",
        "WheelEvent deltaY"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__weDM)").unwrap().value,
        "1",
        "WheelEvent deltaMode"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__weConst)").unwrap().value,
        "1",
        "WheelEvent.DOM_DELTA_LINE=1"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__weChain)").unwrap().value,
        "true",
        "WheelEvent instanceof MouseEvent"
    );

    // PointerEvent 字段 + instanceof MouseEvent。
    sandbox
        .execute(
            "globalThis.__pe = new PointerEvent('pointerdown', { pointerType: 'mouse', isPrimary: true, pressure: 0.5 });\
             globalThis.__pePT = __pe.pointerType;\
             globalThis.__pePri = __pe.isPrimary;\
             globalThis.__peChain = (__pe instanceof PointerEvent) && (__pe instanceof MouseEvent);",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__pePT)").unwrap().value,
        "mouse",
        "PointerEvent pointerType"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__pePri)").unwrap().value,
        "true",
        "PointerEvent isPrimary"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__peChain)").unwrap().value,
        "true",
        "PointerEvent instanceof MouseEvent"
    );

    // FocusEvent / InputEvent instanceof UIEvent；FocusEvent.relatedTarget / InputEvent.data+inputType。
    sandbox
        .execute(
            "globalThis.__fe = new FocusEvent('blur');\
             globalThis.__feChain = (__fe instanceof FocusEvent) && (__fe instanceof UIEvent);\
             globalThis.__ie = new InputEvent('input', { data: 'x', inputType: 'insertText' });\
             globalThis.__ieChain = (__ie instanceof InputEvent) && (__ie instanceof UIEvent);\
             globalThis.__ieData = __ie.data;\
             globalThis.__ieType = __ie.inputType;",
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__feChain)").unwrap().value,
        "true",
        "FocusEvent instanceof UIEvent"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__ieChain)").unwrap().value,
        "true",
        "InputEvent instanceof UIEvent"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__ieData)").unwrap().value,
        "x",
        "InputEvent data"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__ieType)").unwrap().value,
        "insertText",
        "InputEvent inputType"
    );

    // createEvent('MouseEvent') instanceof MouseEvent（映射扩展）。
    sandbox
        .execute("globalThis.__cme = document.createEvent('MouseEvent') instanceof MouseEvent;")
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__cme)").unwrap().value,
        "true",
        "createEvent('MouseEvent') instanceof MouseEvent"
    );
}

#[test]
fn test_scroll_into_view_r3060() {
    // R3060：scrollIntoView 真实化（闭合 R3047 no-op）。把文档 scrollTop 设为元素 gBCR.y 按 block 对齐，
    // 复用 globalThis.scrollTo（更新 _winScroll + 派发 scroll 事件，R3047/R3051）。元素置于视口下方
    //（y=1000，innerHeight=800）使 block 各对齐产生可区分值：start→1000 / end→250 / center→625。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> =
        Arc::new(Mutex::new("<html><body><div id='d'>x</div></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
    // mock rect：#d → "0,1000,100,50"（y=1000, h=50；视口下方）。register_dom_callbacks 设 innerHeight=800。
    sandbox.register_callback(
        "__zw_getBoundingClientRect",
        Box::new(|args| match args.first() {
            Some(s) if s.starts_with("__") => String::new(),
            _ => "0,1000,100,50".to_string(),
        }),
    );
    assert_eq!(
        sandbox.execute("String(globalThis.innerHeight)").unwrap().value,
        "800",
        "innerHeight=800（视口高）"
    );

    // 初始 scrollY=0；注册 scroll listener 计数。
    assert_eq!(sandbox.execute("window.scrollY").unwrap().value, "0", "初始 scrollY=0");
    sandbox
        .execute("globalThis.__sc=0; addEventListener('scroll', function(){ globalThis.__sc++; });")
        .unwrap();

    // ① scrollIntoView()（block start）→ newTop=y=1000 + scroll 事件。
    sandbox
        .execute("document.querySelector('#d').scrollIntoView();")
        .unwrap();
    assert_eq!(
        sandbox.execute("window.scrollY").unwrap().value,
        "1000",
        "scrollIntoView()（start）→ scrollY=1000（元素 y）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__sc)").unwrap().value,
        "1",
        "scrollIntoView → 派发 scroll 事件"
    );

    // ② scrollIntoView({block:'end'}) → newTop = y + h - vh = 1000+50-800 = 250。
    sandbox
        .execute("globalThis.__sc=0; document.querySelector('#d').scrollIntoView({block:'end'});")
        .unwrap();
    assert_eq!(
        sandbox.execute("window.scrollY").unwrap().value,
        "250",
        "scrollIntoView(block:end) -> scrollY=250 (y+h-vh)"
    );

    // ③ scrollIntoView({block:'center'}) → newTop = y - vh/2 + h/2 = 1000-400+25 = 625。
    sandbox
        .execute("globalThis.__sc=0; document.querySelector('#d').scrollIntoView({block:'center'});")
        .unwrap();
    assert_eq!(
        sandbox.execute("window.scrollY").unwrap().value,
        "625",
        "scrollIntoView(block:center) -> scrollY=625 (y-vh/2+h/2)"
    );

    // ④ 无 rect（detached createElement 元素）→ no-op（scrollY 不变，不派 scroll）。
    sandbox
        .execute("globalThis.__sc=0; var e=document.createElement('div'); e.scrollIntoView();")
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__sc)").unwrap().value,
        "0",
        "detached 元素无 rect → scrollIntoView no-op（不派 scroll）"
    );
}

#[test]
fn test_hash_scroll_to_anchor_r3061() {
    // R3061：location.hash= 设值（含 <a href="#sec"> click 经 R3053 路径）滚到锚元素（id/name=hash），
    // 闭合 R3053 限制①。复用 R3060 scrollIntoView（更新 scrollTop + 派 scroll 事件）。
    // M2-S4R（navigation-compat）：无匹配元素 → 滚回文档开头（spec scroll to the fragment——
    // target element 为 null 时 scroll to the beginning；WPT fragment-and-encoding goToTop）。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><div id='sec'>x</div></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://example.com/page".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
    // mock rect：非 handle 选择器 → "0,500,100,50"（y=500）；handle（detached）→ 空。
    sandbox.register_callback(
        "__zw_getBoundingClientRect",
        Box::new(|args| match args.first() {
            Some(s) if s.starts_with("__") => String::new(),
            _ => "0,500,100,50".to_string(),
        }),
    );

    assert_eq!(sandbox.execute("window.scrollY").unwrap().value, "0", "初始 scrollY=0");
    sandbox
        .execute("globalThis.__hc=0; addEventListener('hashchange', function(){ globalThis.__hc++; });")
        .unwrap();

    // ① location.hash='#sec' → 滚到 #sec 元素（y=500）+ hashchange（R3006 不受影响）。
    sandbox.execute("location.hash = '#sec';").unwrap();
    assert_eq!(
        sandbox.execute("window.scrollY").unwrap().value,
        "500",
        "location.hash='#sec' -> 滚到 #sec 元素（scrollY=500）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__hc)").unwrap().value,
        "1",
        "hashchange 仍派发（R3006 不受 R3061 滚锚影响）"
    );

    // ② 无匹配元素的 hash（#nope）→ 滚回文档开头（M2-S4R spec 面）+ hashchange 派发。
    sandbox.execute("globalThis.__hc=0; location.hash = '#nope';").unwrap();
    assert_eq!(
        sandbox.execute("window.scrollY").unwrap().value,
        "0",
        "无匹配元素 -> 滚回文档开头（M2-S4R：scroll to the beginning，scrollY=0）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__hc)").unwrap().value,
        "1",
        "无匹配元素 -> hashchange 仍派发"
    );
}

#[test]
fn test_history_back_forward_cross_hash_scroll_r3065() {
    // R3065：history back/forward/go 到 hash entry 滚到锚元素（闭合 R3061 限制②）。R3061 仅 _setLocationHash
    //（location.hash= setter）滚锚，back/forward（_hist_dispatchPopState）到 hash entry 不滚——提取
    // _scrollToAnchorForHash 共享 helper，back/forward hashChanged 时调用。real browser 跨 hash 导航滚锚
    //（back 到 #sec entry 滚到 id/name="sec"）。同步滚（mirror _setLocationHash），popstate/hashchange 仍 defer。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><div id='sec'>S</div><div id='other'>O</div></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://example.com/page".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
    // mock rect：#sec → y=500，#other → y=900（scrollIntoView block:start → scrollY=y）；handle/detached → 空。
    sandbox.register_callback(
        "__zw_getBoundingClientRect",
        Box::new(|args| match args.first() {
            Some(s) if s.starts_with("__") => String::new(),
            Some(s) if s.contains("#other") => "0,900,100,50".to_string(),
            Some(s) if s.contains("#sec") => "0,500,100,50".to_string(),
            _ => "0,0,0,0".to_string(),
        }),
    );

    assert_eq!(sandbox.execute("window.scrollY").unwrap().value, "0", "初始 scrollY=0");

    // 建 history：page → page#sec → page#other（每步 location.hash= 滚到锚，R3061）。
    sandbox.execute("location.hash = '#sec';").unwrap();
    assert_eq!(
        sandbox.execute("window.scrollY").unwrap().value,
        "500",
        "location.hash='#sec' -> scrollY=500"
    );
    sandbox.execute("location.hash = '#other';").unwrap();
    assert_eq!(
        sandbox.execute("window.scrollY").unwrap().value,
        "900",
        "location.hash='#other' -> scrollY=900"
    );

    // history.back() → 回 page#sec entry，hashChanged(other->sec) → 滚到 #sec（scrollY 900->500）。
    sandbox.execute("history.back();").unwrap();
    assert_eq!(
        sandbox.execute("window.scrollY").unwrap().value,
        "500",
        "history.back() 到 #sec entry -> 滚到 #sec（scrollY=500）"
    );

    // history.forward() → 进 page#other entry，hashChanged(sec->other) → 滚到 #other（scrollY 500->900）。
    sandbox.execute("history.forward();").unwrap();
    assert_eq!(
        sandbox.execute("window.scrollY").unwrap().value,
        "900",
        "history.forward() 到 #other entry -> 滚到 #other（scrollY=900）"
    );

    // history.go(-1) → 回 page#sec entry → 滚到 #sec（go 共享 _hist_dispatchPopState 路径）。
    sandbox.execute("history.go(-1);").unwrap();
    assert_eq!(
        sandbox.execute("window.scrollY").unwrap().value,
        "500",
        "history.go(-1) 到 #sec entry -> 滚到 #sec（scrollY=500）"
    );
}

#[test]
fn test_window_scroll_observable_r3254_kp4() {
    // R3254-KP4（keyboard-page-scrolling goal M3，2026-09-07）：窗口/元素滚动 JS 可观察
    // 面语义——① scrollTo(x,y) → scrollY 更新 + scroll 事件（cancelable=false）；
    // ② scrollBy 增量；③ scrollTo({top}) dict 形式；④ scrollX 独立轴；⑤ 元素
    // scrollTo/scrollTop round-trip（_scrollOffsets per-key）。程序化滚动
    // round-trip 自洽（真视口滚动 defer——headless 无布局几何）。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><div id=t class=tall>x</div></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    sandbox
        .execute(
            r##"
globalThis.__scrollEvents = 0;
globalThis.__lastCancelable = null;
addEventListener('scroll', function (e) { __scrollEvents++; __lastCancelable = e.cancelable; });
scrollTo(0, 300);
globalThis.__y1 = scrollY;
scrollBy(0, 50);
globalThis.__y2 = scrollY;
scrollTo({ top: 100 });
globalThis.__y3 = scrollY;
globalThis.__x3 = scrollX;
var d = document.createElement('div');
d.scrollTo(0, 40);
globalThis.__elTop = d.scrollTop;
"##,
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__y1)").unwrap().value,
        "300",
        "scrollTo(0,300) 后 scrollY 须为 300"
    );
    // 刀k295 F9：视口 scroll 改 spec 异步（update-the-rendering 步序；englib task
    // 兜底回落 queueMicrotask，execute 末尾 checkpoint drain）——事件计数/性质
    // 读断言移至 drain 后 execute。三次窗口程序化滚动合批一次。
    assert_eq!(
        sandbox.execute("String(globalThis.__scrollEvents)").unwrap().value,
        "1",
        "程序化滚动合批须派 scroll 事件（drain 后读，coalesce）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__lastCancelable)").unwrap().value,
        "false",
        "scroll 事件须不可取消（spec）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__y2)").unwrap().value,
        "350",
        "scrollBy(0,50) 增量后 scrollY 须为 350"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__y3)").unwrap().value,
        "100",
        "scrollTo({{top:100}}) dict 形式须生效"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__x3)").unwrap().value,
        "0",
        "scrollX 独立轴（未被 dict.top 影响）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__elTop)").unwrap().value,
        "40",
        "元素 scrollTo/scrollTop round-trip 须自洽"
    );
}

#[test]
fn test_scroll_into_view_observable_r3254_kp4() {
    // R3254-KP4b（keyboard-page-scrolling goal M3）：scrollIntoView 程序化 round-trip
    // ——R3060 face：有 rect bridge 时把文档 scrollTop 设为元素 gBCR.y（block start
    // 语义；end/center 按 vh 计算；smooth→instant 简化已记录）；无 rect → no-op。
    // ① rect 可用路径：mock __zw_getBoundingClientRect → scrollTo 触发 + scroll 事件；
    // ② block:end/center 位移公式；③ 无 rect no-op。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><div id=target>aim</div></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    sandbox
        .execute(
            r##"
globalThis.__ev = 0;
addEventListener('scroll', function () { __ev++; });
// mock rect bridge（runner 无布局 snapshot——rect 由测试注入）
globalThis.__zw_getBoundingClientRect = function (sel) {
  if (String(sel).indexOf('target') >= 0) return '0,500,100,50'; // x,y,w,h
  return '';
};
globalThis.innerHeight = 400;
var t = document.getElementById('target');
t.scrollIntoView();
globalThis.__y1 = scrollY;
// block:end → top + h - vh = 500 + 50 - 400 = 150
t.scrollIntoView({ block: 'end' });
globalThis.__y2 = scrollY;
// block:center → top + h/2 - vh/2 = 500 + 25 - 200 = 325
t.scrollIntoView({ block: 'center' });
globalThis.__y3 = scrollY;
// 无 rect 元素 → no-op（scrollY 不变）
var ghost = document.createElement('div');
var before = scrollY;
ghost.scrollIntoView();
globalThis.__y4 = scrollY - before;
"##,
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__ev > 0)").unwrap().value,
        "true",
        "scrollIntoView 须经 scrollTo 触发 scroll 事件"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__y1)").unwrap().value,
        "500",
        "block:start（缺省）→ scrollY = 元素 top（500）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__y2)").unwrap().value,
        "150",
        "block:end → top + h - vh（500+50-400=150）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__y3)").unwrap().value,
        "325",
        "block:center → top + h/2 - vh/2（500+25-200=325）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__y4)").unwrap().value,
        "0",
        "无 rect 元素 scrollIntoView 须 no-op"
    );
}

#[test]
fn test_modifier_key_dispatch_r3254_k2_slice3() {
    // R3254-K2 切片 3（keyboard goal M1，2026-09-07）：修饰键位经 __zw_dispatch_event
    // init dict 透传——shiftKey/ctrlKey/altKey/metaKey（DomEventDetail 新字段 →
    // script_gen detail JSON → KeyboardEvent constructor）。驱动路径：runner
    // send_keys 修饰键（uE008/uE009/uE00A/uE03D）keydown/keyup 事件对。
    // 驱动用例：WPT uievents/keyboard/modifier-keys.html（4 subtest
    // event.shiftKey === (key === 'Shift') 等断言族，全过 @ 2026-09-07）。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><div id=target tabindex=0>Target</div></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ①：Shift keydown → event.shiftKey=true、其余 false（modifier-keys.html 主断言形）。
    sandbox
        .execute(
            r##"
globalThis.__got = null;
var t = document.getElementById("target");
t.addEventListener("keydown", function (e) {
  __got = e.key + "/" + e.shiftKey + "/" + e.ctrlKey + "/" + e.altKey + "/" + e.metaKey;
});
__zw_dispatch_event("#target", "keydown", { key: "Shift", code: "Shift", shiftKey: true, ctrlKey: false, altKey: false, metaKey: false });
"##,
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__got)").unwrap().value,
        "Shift/true/false/false/false",
        "Shift keydown（init dict shiftKey:true）须 event.shiftKey=true 其余 false"
    );
    // 尾簇 8：修饰键全局态维护（keydown 置位/keyup 清除）——每臂后配对 keyup 复原，
    // 后续臂的缺省位不被前置臂污染（真实键盘序列的清理对称性）。
    sandbox
        .execute(r##"__zw_dispatch_event("#target", "keyup", { key: "Shift", code: "Shift" });"##)
        .unwrap();
    // ②：Control → ctrlKey 位（新 listener 写 __got2）。
    sandbox
        .execute(
            r##"
globalThis.__got2 = null;
document.getElementById("target").addEventListener("keydown", function (e) {
  __got2 = e.key + "/" + e.shiftKey + "/" + e.ctrlKey + "/" + e.altKey + "/" + e.metaKey;
});
__zw_dispatch_event("#target", "keydown", { key: "Control", code: "Control", ctrlKey: true });
"##,
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__got2)").unwrap().value,
        "Control/false/true/false/false",
        "Control keydown 须 ctrlKey=true"
    );
    sandbox
        .execute(r##"__zw_dispatch_event("#target", "keyup", { key: "Control", code: "Control" });"##)
        .unwrap();
    // ③：Alt + Meta 位独立（各注册新 listener）。
    sandbox
        .execute(
            r##"
globalThis.__got3 = null;
document.getElementById("target").addEventListener("keydown", function (e) {
  __got3 = e.key + "/" + e.shiftKey + "/" + e.ctrlKey + "/" + e.altKey + "/" + e.metaKey;
});
__zw_dispatch_event("#target", "keydown", { key: "Alt", code: "Alt", altKey: true });
"##,
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__got3)").unwrap().value,
        "Alt/false/false/true/false",
        "Alt keydown 须 altKey=true"
    );
    sandbox
        .execute(r##"__zw_dispatch_event("#target", "keyup", { key: "Alt", code: "Alt" });"##)
        .unwrap();
    sandbox
        .execute(
            r##"
globalThis.__got4 = null;
document.getElementById("target").addEventListener("keydown", function (e) {
  __got4 = e.key + "/" + e.shiftKey + "/" + e.ctrlKey + "/" + e.altKey + "/" + e.metaKey;
});
__zw_dispatch_event("#target", "keydown", { key: "Meta", code: "Meta", metaKey: true });
"##,
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__got4)").unwrap().value,
        "Meta/false/false/false/true",
        "Meta keydown 须 metaKey=true"
    );
    sandbox
        .execute(r##"__zw_dispatch_event("#target", "keyup", { key: "Meta", code: "Meta" });"##)
        .unwrap();
    // ④：detail 缺省修饰键字段 → 全 false（向后兼容——既有 scroll/导航键路径零变化）。
    sandbox
        .execute(
            r##"
globalThis.__got5 = null;
document.getElementById("target").addEventListener("keydown", function (e) {
  __got5 = e.key + "/" + e.shiftKey + "/" + e.ctrlKey + "/" + e.altKey + "/" + e.metaKey;
});
__zw_dispatch_event("#target", "keydown", { key: "ArrowDown", code: "ArrowDown" });
"##,
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__got5)").unwrap().value,
        "ArrowDown/false/false/false/false",
        "无修饰键 detail → 全 modifier 位 false（既有路径兼容）"
    );
    // ⑤：getModifierState 联动（part05 modifier 位查询接口；单 listener 单 dispatch，
    // 避免多 listener 叠加断言互相污染——每臂独立元素更简：复用 #target，只派一次）。
    sandbox
        .execute(
            r##"
globalThis.__got6 = null;
document.getElementById("target").addEventListener("keydown", function (e) {
  __got6 = e.getModifierState("Shift") + "/" + e.getModifierState("Control");
});
__zw_dispatch_event("#target", "keydown", { key: "S", code: "KeyS", shiftKey: true });
"##,
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__got6)").unwrap().value,
        "true/false",
        "getModifierState 按 init dict modifier 位求值"
    );
}

#[test]
fn test_selection_direction_r3254_m1_slice2() {
    // R3254-M1 残余切片 2（editing goal，2026-09-07）：① Selection anchor/focus
    // 独立边界点——setBaseAndExtent 反向形态（anchor 在 focus 后）anchor/focus
    // getter 各自等于请求值（WPT setBaseAndExtent.html Reverse 断言族）；②
    // addRange/collapse forward 语义零变化；③ Text/Comment.prototype.ownerDocument
    // （innerHTML 解析产物经 _zwMText 无实例 own——common.js
    // ownerDocument(node).createRange() 'reading createRange' TypeError 12F×3 簇）。
    // 驱动用例：WPT selection/setBaseAndExtent.html / isCollapsed.html /
    // removeRange.html / type.html。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><div id=host><p id=p1>hello</p><p id=p2>world</p></div></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ①：setBaseAndExtent 反向（同节点 anchor=3 > focus=1）→ anchor=3 focus=1。
    sandbox
        .execute(
            r##"
var t = document.getElementById("p1").firstChild;
var sel = getSelection();
sel.removeAllRanges();
sel.setBaseAndExtent(t, 3, t, 1);
globalThis.__r = sel.anchorOffset + "/" + sel.focusOffset;
// ②：正向恢复 → anchor=1 focus=3。
sel.setBaseAndExtent(t, 1, t, 3);
globalThis.__r += " " + sel.anchorOffset + "/" + sel.focusOffset;
// ③：跨节点反向（p2 文本在 p1 文本后）→ anchorNode=p2 侧、focusNode=p1 侧。
var t2 = document.getElementById("p2").firstChild;
sel.setBaseAndExtent(t2, 2, t, 1);
globalThis.__r += " " + (sel.anchorNode === t2) + "/" + (sel.focusNode === t);
// ④：rangeCount 恒 1、getRangeAt 正向（start=(t,1) end=(t2,2)）。
var rg = sel.getRangeAt(0);
globalThis.__r += " " + (rg.startContainer === t) + "/" + (rg.endContainer === t2);
"##,
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__r)").unwrap().value,
        "3/1 1/3 true/true true/true",
        "反向 setBaseAndExtent anchor=3/focus=1 → 正向 1/3 → 跨节点反向 + range 正向化"
    );
    // ⑤：addRange forward 语义零变化（anchor=start focus=end）。
    sandbox
        .execute(
            r##"
var sel5 = getSelection();
sel5.removeAllRanges();
var r5 = document.createRange();
r5.setStart(t, 0);
r5.setEnd(t, 5);
sel5.addRange(r5);
globalThis.__r5 = (sel5.anchorNode === t && sel5.anchorOffset === 0 && sel5.focusOffset === 5);
// ⑥：collapse → caret 两侧一致。
sel5.collapse(t, 2);
globalThis.__r5 += "/" + (sel5.anchorOffset === 2 && sel5.focusOffset === 2 && sel5.isCollapsed);
"##,
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__r5)").unwrap().value,
        "true/true",
        "addRange/collapse forward 语义零变化"
    );
    // ⑦：innerHTML 解析产物文本子 ownerDocument（Text.prototype getter）。
    sandbox
        .execute(
            r##"
var d = document.createElement("div");
d.innerHTML = "<p>x</p><!--c-->";
document.body.appendChild(d);
var tn = d.firstChild.firstChild;
var cn = d.lastChild;
globalThis.__r7 = (tn.ownerDocument === document) + "/" + (cn.ownerDocument === document);
// ⑧：common.js 消费形态——ownerDocument(node).createRange() 可用。
globalThis.__r7 += "/" + (tn.ownerDocument.createRange !== undefined);
"##,
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__r7)").unwrap().value,
        "true/true/true",
        "解析文本/注释子 ownerDocument → document（Text/Comment.prototype getter）"
    );
}

#[test]
fn test_selectionchange_dispatch_r3254_m1_slice3() {
    // R3254-M1 残余切片 3（editing goal，2026-09-07）：selectionchange 排程派发——
    // ① document 级：Selection mutator（setPosition）后排程 task 派发（同步不可见，
    // timer 边界后可见；多次变更合并一次）；② text control 级：setSelectionRange
    // 排程到控件自身（多控件独立派发——pending target 数组按身份去重）。
    // 驱动用例：WPT selection/onselectionchange-on-document.html（4 subtest）/
    // onselectionchange-on-distinct-text-controls.html（2 subtest）。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><div id=container><br><br></div>\
         <input id=input1 value=hello><input id=input2 value=world></body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ①：document 级——同步 count=0，timer 触发后 count=1（多次 setPosition 合并）。
    sandbox
        .execute(
            r##"
globalThis.__count = 0;
document.addEventListener("selectionchange", function () { __count++; });
var container = document.getElementById("container");
getSelection().setPosition(container, 1);
getSelection().setPosition(container, 2);
globalThis.__sync = __count;
"##,
        )
        .unwrap();
    // 无 host timer 的裸沙箱：setTimeout 落 microtask fallback——execute 间隙 flush。
    sandbox.execute("globalThis.__after = __count;").unwrap();
    assert_eq!(
        sandbox
            .execute("String(globalThis.__sync + '/' + globalThis.__after)")
            .unwrap()
            .value,
        "0/1",
        "document 级 selectionchange：同步 0 → timer 后 1（多次变更合并一次）"
    );
    // ②：text control 级——两控件独立派发（各一次，互不吞并）。
    sandbox
        .execute(
            r##"
globalThis.__c1 = 0; globalThis.__c2 = 0;
var i1 = document.getElementById("input1");
var i2 = document.getElementById("input2");
i1.addEventListener("selectionchange", function () { __c1++; });
i2.addEventListener("selectionchange", function () { __c2++; });
i1.setSelectionRange(1, 2);
i1.setSelectionRange(2, 3);
i2.setSelectionRange(1, 3);
globalThis.__sync2 = __c1 + "/" + __c2;
"##,
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__sync2)").unwrap().value,
        "0/0",
        "text control setSelectionRange 同步不派发（queued task 语义）"
    );
    // microtask 间隙 flush（无 host timer 路径）。
    sandbox.execute("globalThis.__after2 = __c1 + '/' + __c2;").unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__after2)").unwrap().value,
        "1/1",
        "两控件 selectionchange 独立各派一次（pending target 数组按身份去重）"
    );
}

#[test]
fn test_selectionchange_textcontrol_full_semantics_r3254_e2_slice12() {
    // E2 切片 12（editing goal，2026-09-08）：selectionchange 全语义面——
    // ① 变更检测：selectionStart 同值 setter 不排程（spec「set the selection
    //    range」末步——extent/direction 实际变更才 queue）；
    // ② select()/setRangeText() 排程（spec select = set range 0..∞、setRangeText
    //    末步 set-the-selection-range）；同值 select() 二连不重复派发；
    // ③ bubbles：text control 派发的 selectionchange ev.bubbles === true（spec
    //    「Firing selectionchange event」element target bubbles；document target
    //    不冒泡）；
    // ④ 多 target 同任务：input 与 textarea 各派一次（条目按 node 去重）。
    // 驱动用例：WPT selection/textcontrols/selectionchange.html、
    // selectionchange-bubble.html、onselectionchange-content-attribute.html。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><input id=input><textarea id=ta></textarea></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    sandbox
        .execute(
            r##"
globalThis.__n = 0; globalThis.__bub = '';
var input = document.getElementById("input");
var ta = document.getElementById("ta");
input.value = "XXXXXXXXXXXXXXXXXXX";
ta.value = "YYYYYYYY";
input.addEventListener("selectionchange", function (ev) { __n++; __bub = String(ev.bubbles); });
// ① 同值 selectionStart setter：{0,0} → 0 —— 不排程（变更检测）。
input.selectionStart = 0;
// ② select()：{0,0} → {0,19} 变更 —— 排程 1 次；后续同值 select() 二连不重复。
input.select();
input.select();
// ③ setRangeText select 模式：选区变到替换段 —— 排程（与 select 同任务合并）。
input.setRangeText("foo", 2, 6, "select");
// ④ textarea 独立变更 —— 第二条目。
ta.setSelectionRange(1, 3);
globalThis.__sync = __n + "/" + __bub;
"##,
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__sync)").unwrap().value,
        "0/",
        "同值 setter 不排程 + 排程任务同步不可见"
    );
    // microtask 间隙 flush（裸沙箱无 host timer → setTimeout 落 microtask fallback）。
    sandbox.execute("globalThis.__after = __n + '/' + __bub;").unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__after)").unwrap().value,
        "1/true",
        "同任务多变更加粗为一次派发（input: select+setRangeText 合并；textarea 独立条目各派一次——input/ta 合计 2 次？否：__n 只挂 input）→ input 恰 1 次 + bubbles=true"
    );
    // ⑤ textarea 独立派发确认。
    sandbox
        .execute(
            r##"
globalThis.__nta = 0;
ta.addEventListener("selectionchange", function () { __nta++; });
ta.setSelectionRange(2, 4);
ta.setSelectionRange(2, 4); // 同值二连：不重复排程（去重条目）
"##,
        )
        .unwrap();
    sandbox.execute("globalThis.__afterTa = __nta;").unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__afterTa)").unwrap().value,
        "1",
        "textarea 独立派发一次；同值 setter 二连不重复（条目按 node 去重）"
    );
    // ⑥ setRangeText preserve 选区不变形态：选区已 {0,0} 时 value='' + 单参
    // setRangeText —— 选区不变 → 不排程（spec setRangeText 末步变更检测）。
    sandbox
        .execute(
            r##"
input.setSelectionRange(0, 0); // 先归零（此刻变更排程一次，flush 后作基线）
"##,
        )
        .unwrap();
    sandbox.execute("globalThis.__flush0 = 1;").unwrap();
    sandbox
        .execute(
            r##"
globalThis.__n2 = 0;
input.addEventListener("selectionchange", function () { __n2++; });
input.value = "";
input.setRangeText("foo"); // preserve：{0,0} → {0,0} 不变
"##,
        )
        .unwrap();
    sandbox.execute("globalThis.__after2 = __n2;").unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__after2)").unwrap().value,
        "0",
        "setRangeText preserve 选区不变 → 不排程（spec 变更检测）"
    );
}

#[test]
fn test_execcommand_toggle_state_r3254_m3_slice4() {
    // R3254-M3 切片 4（editing goal，2026-09-07）：format 命令 toggle 语义 +
    // queryCommandState 真实反射。① bold 包裹后 queryCommandState('bold')=true、
    // toggle 解除（<b>bar</b> → bar）；② 未包裹 → false、execCommand 包裹；
    // ③ 嵌套结构起点（<b> 文本内）queryCommandState 祖先链命中 true；
    // ④ 非 format 命令 state 恒 false；⑤ 大小写不敏感（BOLD）。
    // spec：legacy queryCommandState 每命令 bool 态（MDN / Chromium 语义）。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><div id=ce-flat contenteditable>foobaz</div>\
         <div id=ce-pre contenteditable>pre<b>ob</b>post</div>\
         <div id=ce-nest contenteditable>foo<b>bar</b>baz</div></body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ①：flat 宿主 execCommand 包裹（SetInnerHtml mutation 流转——断言 mutations）；
    // ①b：预包裹宿主（初始 dom_html）toggle 解除（同步视图，无跨 turn 异步）。
    sandbox
        .execute(
            r##"
var ce = document.getElementById("ce-flat");
var t = ce.firstChild;
var r1 = document.createRange();
r1.setStart(t, 2);
r1.setEnd(t, 4);
getSelection().removeAllRanges();
getSelection().addRange(r1);
document.execCommand("bold", false, "");
globalThis.__stateAfterWrap = document.queryCommandState("bold");

var pre = document.getElementById("ce-pre");
var bt = pre.querySelector("b").firstChild;
var r2 = document.createRange();
r2.setStart(bt, 0);
r2.setEnd(bt, 2);
getSelection().removeAllRanges();
getSelection().addRange(r2);
globalThis.__statePre = document.queryCommandState("bold");
document.execCommand("bold", false, "");
globalThis.__stateAfterToggle = document.queryCommandState("bold");
globalThis.__html2 = pre.innerHTML;
"##,
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__stateAfterWrap)").unwrap().value,
        "true",
        "execCommand 包裹后 queryCommandState('bold')=true"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__statePre)").unwrap().value,
        "true",
        "预包裹宿主内选区 → state true（初始树）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__html2)").unwrap().value,
        "preobpost",
        "toggle 解除——预包裹宿主 bold 剥 <b>（preobpost，SetInnerHtml mutation）"
    );
    assert_eq!(
        sandbox.execute("String(globalThis.__stateAfterToggle)").unwrap().value,
        "false",
        "解除后 queryCommandState('bold')=false"
    );
    // ③：嵌套结构——选区起点在 <b> 文本内 → 祖先链命中。
    sandbox
        .execute(
            r##"
var nest = document.getElementById("ce-nest");
var bt = nest.querySelector("b").firstChild;
var r3 = document.createRange();
r3.setStart(bt, 0);
r3.setEnd(bt, 3);
getSelection().removeAllRanges();
getSelection().addRange(r3);
globalThis.__stateNest = document.queryCommandState("bold");
"##,
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__stateNest)").unwrap().value,
        "true",
        "选区起点在 <b> 文本内 → state true（祖先链）"
    );
    // ④⑤：非 format 命令 false + 大小写不敏感（当前选区仍为 ③ 的嵌套 <b> 文本）。
    sandbox
        .execute(
            r##"
globalThis.__other = document.queryCommandState("insertText") + "/" + document.queryCommandState("BOLD");
"##,
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__other)").unwrap().value,
        "false/true",
        "insertText state=false；BOLD（大小写不敏感）沿 ③ 嵌套选区祖先链=true"
    );
}

#[test]
fn test_insert_paragraph_split_r3254_m3_slice5() {
    // R3254-M3 切片 5（editing goal，2026-09-07；2026-10-30 换代 live 就地拆分）：
    // insertParagraph——① execCommand('insertparagraph') 对 caret 在宿主直子文本内
    // 的 flat 宿主：本地树 mutation 拆分（SetChildText 头段截断 + CreateElement
    // separator + AppendChild + 尾段 CreateTextNode/AppendChild——宿主存活，取代旧
    // SetOuterHtml 重写模型：outerHTML 换代使原宿主脱树，turn 内视图不可见）；
    // ② beforeinput(insertParagraph, cancelable) 事件序；③ __zw_ce_insert_paragraph
    // 通道同语义。语料退化规则（行断/同型块拆分）见 part01 __zw_ce_paragraph_split_at。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><div id=ce contenteditable>headtail</div>\
         <div id=ce2 contenteditable>ab</div></body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ①②：caret 在 'head|tail' 中点 + 事件监听 → execCommand insertParagraph。
    sandbox
        .execute(
            r##"
globalThis.__ev = [];
var ce = document.getElementById("ce");
ce.addEventListener("beforeinput", function (e) {
  __ev.push(e.inputType + ":" + e.cancelable);
});
var t = ce.firstChild;
var r = document.createRange();
r.setStart(t, 4);
r.collapse(true);
getSelection().removeAllRanges();
getSelection().addRange(r);
document.execCommand("insertparagraph", false, "");
"##,
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__ev)").unwrap().value,
        "insertParagraph:true",
        "insertParagraph 须派 cancelable beforeinput（inputType=insertParagraph）"
    );
    {
        // 换代后（F2 双块语义，2026-11-02 前段包裹 Chrome delta）：CreateElement
        // (p headBlock + p sep1) + 头/尾段 CreateTextNode + RemoveChildAt 摘旧
        // 文本节点 + AppendChild（宿主内）——宿主存活，前段不再 nodeValue 截断留
        // 裸层（ipara 语料 `foo[bar]baz` expected `<div>foo</div><div>baz</div>`）。
        // knife11 v3 起①臂（宿主直下拆分）unset 面 host-copy（无挂起 override
        // 时新块标签随宿主，div 宿主 → div；v2 探针 Q1-Q7 + run 语料 496/499
        // de]f 族 recording `<div>…` 定谳，见
        // docs/goal/archive/editing-compat/evidence/2026-11-07-knife11-v3-dc4-plain-crossworld-root-cause.md）。
        // collapsed caret 先行 style 命令（stateOverride 挂起）的 multitest
        // foo[]bar rich/B 族仍走双面制产线缺省 p（双源判别面，part01 sepTag 刀注）。
        let m = mutations.lock().unwrap();
        let has_sep = m
            .iter()
            .any(|mm| matches!(mm, DomMutation::CreateElement { tag, .. } if tag == "div"))
            && m.iter().any(|mm| {
                matches!(mm, DomMutation::AppendChild { parent_selector, .. }
                if parent_selector.contains("ce"))
            })
            && m.iter().any(
                |mm| matches!(mm, DomMutation::RemoveChildAt { parent_selector, .. } if parent_selector.contains("ce")),
            );
        assert!(
            has_sep,
            "insertParagraph 须经本地树 mutation 双块拆分（CreateElement×2+RemoveChildAt+AppendChild），实际: {:?}",
            m.iter().rev().take(10).collect::<Vec<_>>()
        );
    }
    // ③：__zw_ce_insert_paragraph 通道同语义（初始 dom_html 预置宿主）。
    sandbox
        .execute(
            r##"
var p = document.getElementById("ce2");
var t2 = p.firstChild;
var r2 = document.createRange();
r2.setStart(t2, 1);
r2.collapse(true);
getSelection().removeAllRanges();
getSelection().addRange(r2);
globalThis.__zw_ce_insert_paragraph("#ce2");
"##,
        )
        .unwrap();
    {
        // ③ 同款本地树 mutation 面：CreateElement(div)+AppendChild @ ce2（'b' 尾段
        // 移入新 separator 块，'a' 头段留在宿主；v3 ①臂 unset 面 host-copy，同上注）。
        let m = mutations.lock().unwrap();
        let has_sep = m
            .iter()
            .any(|mm| matches!(mm, DomMutation::CreateElement { tag, .. } if tag == "div"))
            && m.iter().any(|mm| {
                matches!(mm, DomMutation::AppendChild { parent_selector, .. }
                if parent_selector.contains("ce2"))
            });
        assert!(
            has_sep,
            "__zw_ce_insert_paragraph 须就地拆分（CreateElement+AppendChild @ ce2），实际: {:?}",
            m.iter().rev().take(10).collect::<Vec<_>>()
        );
    }
}

// R5356b 临时探针已剥离——见 part04 注册叶内容门 + live-list 钩子、part05 种子消费、
// part06 _zwLocalChildNodes frag 分支与 _zwRegisterFragEl。

#[test]
fn test_insert_html_r3254_m3_slice6() {
    // R3254-M3 切片 6（editing goal，2026-09-07）：execCommand('insertHTML')——
    // 选区在宿主直子文本节点内 → SetInnerHtml splice 中插 fragment 串。① collapsed
    // caret 纯文本 frag（'XY' 插 'head|tail' 中点 → headXYtail）；② 含标签 frag
    // （<b>x</b> 原样插入——上游「不消毒」语义）；③ 选区非空先删选中段。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><div id=ce1 contenteditable>headtail</div>\\
         <div id=ce2 contenteditable>headtail</div>\\
         <div id=ce3 contenteditable>abcdef</div></body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ①：collapsed caret + 纯文本 frag。
    sandbox
        .execute(
            r##"
var t1 = document.getElementById("ce1").firstChild;
var r1 = document.createRange();
r1.setStart(t1, 4);
r1.collapse(true);
getSelection().removeAllRanges();
getSelection().addRange(r1);
document.execCommand("insertHTML", false, "XY");
"##,
        )
        .unwrap();
    {
        let m = mutations.lock().unwrap();
        let found = m
            .iter()
            .rev()
            .find(|mm| matches!(mm, DomMutation::SetInnerHtml { selector, html } if selector.contains("ce1")))
            .cloned();
        assert!(
            matches!(&found, Some(DomMutation::SetInnerHtml { html, .. }) if html == "headXYtail"),
            "collapsed caret insertHTML('XY') 须 headXYtail，实际: {found:?}"
        );
    }
    // ②：含标签 frag 原样插入。
    sandbox
        .execute(
            r##"
var t2 = document.getElementById("ce2").firstChild;
var r2 = document.createRange();
r2.setStart(t2, 4);
r2.collapse(true);
getSelection().removeAllRanges();
getSelection().addRange(r2);
document.execCommand("insertHTML", false, "<b>x</b>");
"##,
        )
        .unwrap();
    {
        let m = mutations.lock().unwrap();
        let found = m
            .iter()
            .rev()
            .find(|mm| matches!(mm, DomMutation::SetInnerHtml { selector, html } if selector.contains("ce2")))
            .cloned();
        assert!(
            matches!(&found, Some(DomMutation::SetInnerHtml { html, .. }) if html == "head<b>x</b>tail"),
            "insertHTML('<b>x</b>') 须原样 splice（head<b>x</b>tail），实际: {found:?}"
        );
    }
    // ③：选区非空先删选中段（删 'abc' 插 'Z' → Zdef）。
    sandbox
        .execute(
            r##"
var t3 = document.getElementById("ce3").firstChild;
var r3 = document.createRange();
r3.setStart(t3, 0);
r3.setEnd(t3, 3);
getSelection().removeAllRanges();
getSelection().addRange(r3);
document.execCommand("insertHTML", false, "Z");
"##,
        )
        .unwrap();
    {
        let m = mutations.lock().unwrap();
        let found = m
            .iter()
            .rev()
            .find(|mm| matches!(mm, DomMutation::SetInnerHtml { selector, html } if selector.contains("ce3")))
            .cloned();
        assert!(
            matches!(&found, Some(DomMutation::SetInnerHtml { html, .. }) if html == "Zdef"),
            "选区非空 insertHTML 须先删选中段（Zdef），实际: {found:?}"
        );
    }
}

#[test]
fn test_scroll_key_default_r3254_kp5() {
    // R3254-KP5（keyboard-page-scrolling goal M2 切片 2，2026-09-07）：滚动键默认动作
    // shim `__zw_scroll_key_default`——幅度映射与 browser app_input R3254-M9 同源
    // （ArrowDown/Up=±40、ArrowRight/Left=±40 水平、Space/PageDown=+0.85×视口高、
    // PageUp=−0.85、Home/End=顶/底）；经 R3047 scrollTop/scrollLeft setter 落
    // _scrollOffsets 并同步派 'scroll' 事件（snap 三案 scrollend promise 链的驱动面）。
    // 驱动用例：WPT css-scroll-snap/input 三案（keyboard.html 8/8 可完成、断言差异 =
    // snap 布局跨域缺口）。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><div id=scroller style='overflow:scroll' tabindex=0></div></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ①：ArrowDown = +40、ArrowUp 回 −40；scroll 事件随 setter 同步派发。
    sandbox
        .execute(
            r##"
var s = document.getElementById("scroller");
globalThis.__scrollCount = 0;
s.addEventListener("scroll", function () { __scrollCount++; });
__zw_scroll_key_default("#scroller", "ArrowDown");
globalThis.__r1 = s.scrollTop + "/" + __scrollCount;
__zw_scroll_key_default("#scroller", "ArrowUp");
globalThis.__r1 += "/" + s.scrollTop + "/" + __scrollCount;
"##,
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__r1)").unwrap().value,
        "40/1/0/2",
        "ArrowDown +40 → scrollTop=40 scroll×1；ArrowUp −40 → 0 scroll×2"
    );
    // ②：水平轴 ArrowRight/Left 独立（scrollLeft）。
    sandbox
        .execute(
            r##"
__zw_scroll_key_default("#scroller", "ArrowRight");
globalThis.__r2 = s.scrollLeft + "/" + __scrollCount;
__zw_scroll_key_default("#scroller", "ArrowLeft");
globalThis.__r2 += "/" + s.scrollLeft;
"##,
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__r2)").unwrap().value,
        "40/3/0",
        "ArrowRight scrollLeft=40；ArrowLeft 回 0"
    );
    // ③：PageDown/Space 页面幅（0.85×innerHeight=800→680）+ PageUp 反向 + Home/End 顶/底。
    sandbox
        .execute(
            r##"
__zw_scroll_key_default("#scroller", "PageDown");
globalThis.__r3 = s.scrollTop;
__zw_scroll_key_default("#scroller", "Home");
globalThis.__r3 += "/" + s.scrollTop;
__zw_scroll_key_default("#scroller", "End");
globalThis.__r3 += "/" + s.scrollTop;
__zw_scroll_key_default("#scroller", " ");
globalThis.__r3 += "/" + s.scrollTop;
"##,
        )
        .unwrap();
    // End → scrollTop=1e6 → setter clamp? setter 仅 clamp NaN/负，1e6 原样存。
    // Space 从 1e6 起 +680 → 1000680。
    assert_eq!(
        sandbox.execute("String(globalThis.__r3)").unwrap().value,
        "680/0/1000000/1000680",
        "PageDown=680、Home=0、End=1e6、Space=+680"
    );
}

#[test]
fn test_buttonish_probe_r3254_k4_slice2() {
    // R3254-K4 切片 2（keyboard goal，2026-09-07）：`script_buttonish_probe`——空格激活
    // 时序的目标分类面。BUTTON / input type=button|submit|reset → '1'；其它（text input、
    // div、select）→ ''。runner send_keys 据此延迟空格激活到 keyup（UI Events/Chromium：
    // Enter=keydown 触发、Space=keyup 触发）。驱动用例：WPT 无直接上游（本地 runner 单测
    // send_keys_space_activates_button_on_keyup_r3254_k4 三组断言）。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><body><button id=b></button><input id=ib type=button><input id=is type=submit>\
<input id=ir type=reset><input id=txt type=text><div id=dv></div><select id=sel></select></body></html>"
            .to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // 直接对每个 selector 跑生成的 probe 串（与 runner 调用同形）——probe 返回值经
    // globalThis 落点捕获（execute 返回值通道因 sandbox 实现差异不稳定，统一落点）。
    for (id, expect) in [
        ("b", "1"),
        ("ib", "1"),
        ("is", "1"),
        ("ir", "1"),
        ("txt", ""),
        ("dv", ""),
        ("sel", ""),
    ] {
        let script = crate::js_dom_bridge::script_buttonish_probe(&format!("#{id}"));
        let wrapped = format!("globalThis.__zw_probe_result = (function(){{ return {script}; }})();");
        sandbox.execute(&wrapped).unwrap();
        let got = sandbox
            .execute("String(globalThis.__zw_probe_result === undefined ? '' : globalThis.__zw_probe_result)")
            .unwrap()
            .value;
        assert_eq!(got, expect, "#{id} buttonish 判定");
    }
}

#[test]
fn test_insert_adjacent_html_fusion_view_r3254_k3() {
    // R3254-K3 残余切片（keyboard goal，2026-09-07）：insertAdjacentHTML('afterbegin')
    // 后的**同步子视图**——WPT implicit-submission.optional.html populateForm 前置
    // `document.getElementsByName(frameName)[0].nextSibling` 断链根因探针。插入后
    // （host mutation apply 前）JS 侧 childNodes 视图必须立即可见（同 R293
    // insertAdjacentText 同步子视图语义）。驱动用例：WPT
    // html/semantics/forms/form-submission-0/implicit-submission.optional.html。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // populateForm 同形调用：body.insertAdjacentHTML('afterbegin', iframe+form)。
    sandbox
        .execute(
            r##"
document.body.insertAdjacentHTML('afterbegin',
  '<iframe name="form-test-target-0"></iframe><form action="about:blank" target="form-test-target-0"><input name=text value=abc><input name=submitButton type=submit></form>');
globalThis.__probe = [];
// ① getElementsByName 同步可见（host apply 前插入物立即可查）。
var els = document.getElementsByName('form-test-target-0');
__probe.push(els.length);
// ② nextSibling 视图连续（iframe 元素后紧跟 form 元素）。
var sib = els.length ? els[0].nextSibling : null;
__probe.push(sib ? sib.tagName : 'null');
// ③ body childNodes 计数一致（无 pending/host 双计）。
__probe.push(document.body.childNodes.length);
// ④ host 侧 apply-pending 查询视图（__zw_query_all 基于 apply 后 HTML）同 turn 命中。
try { __probe.push((__zw_query_all('[name="form-test-target-0"]') || '').split('|').length); } catch (e4) { __probe.push('e4'); }
// ⑤ FORM named access——WPT 驱动流程 form.text / form.submitButton（sel proxy 路径）。
var form = sib;
__probe.push(form.tagName === 'FORM');
__probe.push(!!form.text);
__probe.push(form.text.name);
__probe.push(!!form.submitButton);
// ⑥ 兄弟 identity 同族（sel proxy——send_keys 可寻址）。
__probe.push(!!sib.__zwSelector);
"##,
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__probe)").unwrap().value,
        "1,FORM,2,1,true,true,text,true,true",
        "insertAdjacentHTML 后同步视图 + FORM named access（WPT populateForm 驱动链）",
    );

    // ── Round 2（模拟 WPT 用例多 promise_test 序列）：host apply（换代 dom_html + 重注册）
    // 后再插第二组 iframe+form，验证第二轮 form1 的 named access / listener / dispatch。
    *dom_html.lock().unwrap() = "<html><body><iframe name=\"form-test-target-0\"></iframe>\
<form action=\"about:blank\" target=\"form-test-target-0\"><input name=text value=abc></form>\
</body></html>"
        .to_string();
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
    sandbox
        .execute(
            r##"
document.body.insertAdjacentHTML('afterbegin',
  '<iframe name="form-test-target-1"></iframe><form action="about:blank" target="form-test-target-1"><input name=text value=abc><input name=submitButton type=submit></form>');
globalThis.__probe2 = [];
var els2 = document.getElementsByName('form-test-target-1');
var form2 = els2.length ? els2[0].nextSibling : null;
__probe2.push(form2 ? form2.tagName : 'null');
__probe2.push(!!(form2 && form2.text));
// listener 注册 + 宿主派发（R2984 通道）同 identity 命中。
var __ev2 = null;
if (form2) {
  form2.addEventListener('submit', function (e) { __ev2 = e; });
  var f2sel = form2.__zwSelector;
  try { __zw_dispatch_event(f2sel, 'submit', { key: null, code: null, submitter: null, data: null, inputType: null, isComposing: false, shiftKey: false, ctrlKey: false, altKey: false, metaKey: false }); } catch (e9) { __probe2.push('e9'); }
}
__probe2.push(__ev2 ? 'fired' : 'missed');
"##,
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__probe2)").unwrap().value,
        "FORM,true,fired",
        "第二轮插入：form1 解析 + named access + submit listener 同 identity 命中",
    );
}

// TV-F3 返修钉（PR117 双审查测试有效性首轮）：Document ParentNode 读侧四 getter
// （part06 Document children/firstElementChild/lastElementChild/childElementCount——
// exc2 同批带上）。原生产错误形态：behaviors 顶层 `document.firstElementChild.classList`
// TypeError（getter 缺失时 undefined.classList）——回归发生时全部套件仍绿，属测试资产
// 缺口。按仓库测试资产化规则补行为钉：读侧只含元素子节点、classList 可达。
#[test]
fn test_document_parent_node_read_getters() {
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
    let js = r#"
var out = [];
out.push('ch=' + document.children.length);
out.push('fe=' + (document.firstElementChild && document.firstElementChild.tagName));
out.push('le=' + (document.lastElementChild && document.lastElementChild.tagName));
out.push('cc=' + document.childElementCount);
out.push('fe_is_le=' + (document.firstElementChild === document.lastElementChild));
out.push('classlist=' + (document.firstElementChild.classList ? 'ok' : 'bad'));
out.push('contains_html=' + (document.children[0] === document.firstElementChild));
out.join(' ; ');
"#;
    let out = sandbox.execute(js).unwrap().value;
    assert_eq!(
        out, "ch=1 ; fe=HTML ; le=HTML ; cc=1 ; fe_is_le=true ; classlist=ok ; contains_html=true",
        "Document ParentNode 读侧四 getter：只含元素子节点（html），classList 可达\
         （exc2 原 TypeError 面）"
    );
}

#[test]
fn test_change_on_blur_dedup_latch_zrg() {
    // ZRG-2026-10-31（s128/s129 双账去重）：change-on-blur shim 臂（__zw_host_blur）派发后置
    // `_zwBlurChangeFiredSel` 闩，宿主 legacy 账（script_dispatch_change_on_blur，renderer
    // blur_target/sync_js_blur 的 value_changed 补派）闩命中跳过同一失焦的第二次 change；
    // shim 臂未派（闩不匹配/已清）时宿主账照常兜底派发。复现 production 同 transition 双
    // change（parity toggle/button events 门禁 FAIL：blur 时 change#name 2 次 vs Chrome 1 次）。
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new("<html><body><input id=i></body></html>".to_string()));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // ① 宿主通道 transition：host_focus 记基线 → 用户编辑置脏改值 → host_blur 臂派 change + 置闩。
    sandbox
        .execute(
            r##"
var i = document.getElementById("i");
globalThis.__chg = 0;
i.addEventListener("change", function () { globalThis.__chg++; });
__zw_host_focus("#i");
globalThis.__zw_mark_user_edited("#i");
i.value = "Z";
__zw_host_blur("#i");
"##,
        )
        .unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__chg)").unwrap().value,
        "1",
        "s129 臂失焦派一次 change 并置去重闩"
    );
    // ② 同失焦宿主账补派：闩命中 → 消费闩跳过（不再派）。
    sandbox.execute(&script_dispatch_change_on_blur("#i")).unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__chg)").unwrap().value,
        "1",
        "闩命中：宿主账补派须跳过（防双 change）"
    );
    // ③ 新 transition：host_focus 清闩 → 编辑 → 宿主账补派（shim 臂不在环）→ 照常派发不丢事件。
    sandbox
        .execute(
            r##"
__zw_host_focus("#i");
globalThis.__zw_mark_user_edited("#i");
i.value = "Z2";
"##,
        )
        .unwrap();
    sandbox.execute(&script_dispatch_change_on_blur("#i")).unwrap();
    assert_eq!(
        sandbox.execute("String(globalThis.__chg)").unwrap().value,
        "2",
        "无闩：宿主账兜底照常派发"
    );
}

#[test]
fn test_cssom_declared_color_invalid_hex_rejection_t47() {
    // T47 DF-3：CSSOM declared 值 hex 臂全串校验（CSS Color 4 §16.1 <hex-color>：'#' 后
    // 恰为 3/4/6/8 个 hex digit 全串）。旧实现 parseInt 前缀语义放行部分非法串（'#12345g'
    // → rgb(18, 52, 5)、'#1234567g' → rgba(18, 52, 86, 0.027)——'g' 前缀截断），长度不符
    // 或含非 hex digit 的 token 原文透传（声明保留），而 Blink 拒绝整个声明。活体对照
    // Chrome 154（cssText 写/IDL 写/setProperty 写/insertRule 四路均丢弃、混合值仅有效
    // 声明存活、先有效后非法赋值保留原值——evidence t47-blink-oracle-result.txt）。
    // 非法 hex 两臂：A=全串含非 hex digit、B=长度∉{3,4,6,8}；邻近变体含 custom property
    // 逐字保持（DF-5）与有效 hex 对照（全串校验不误伤合法归一）。
    // https://www.w3.org/TR/css-color-4/#hex-notation
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><head><style>p { margin: 0 }</style></head><body><p>x</p></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    // 逐案写 rule.style（cssText 整体写 / IDL 写 / setProperty 写 / insertRule）→ 读回。
    // 同一对象复用，整体写覆盖全部声明。
    sandbox
        .execute(
            "globalThis.__st = document.styleSheets[0].cssRules[0].style;\
             globalThis.__res = {};\
             function __p(k, v) { globalThis.__res[k] = v; }\
             __st.cssText = 'color: #12345g'; __p('hex6BadChar', __st.color);\
             __st.cssText = 'color: #1234567g'; __p('hex8BadChar', __st.color);\
             __st.cssText = 'color: #GGG'; __p('hex3UpperBad', __st.color);\
             __st.cssText = 'color: #1x'; __p('hex2BadChar', __st.color);\
             __st.cssText = 'color: #12g'; __p('hex3BadChar', __st.color);\
             __st.cssText = 'color: #12'; __p('hexLen2', __st.color);\
             __st.cssText = 'color: #12345'; __p('hexLen5', __st.color);\
             __st.cssText = 'color: #1234567'; __p('hexLen7', __st.color);\
             __st.cssText = 'color: #123456789'; __p('hexLen9', __st.color);\
             __st.cssText = 'color: #'; __p('hashOnly', __st.color);\
             __st.cssText = 'border: 1px solid #12g'; __p('mixedBorderInvalid', __st.cssText);\
             __st.cssText = 'width: 1px; color: #1x'; __p('mixedDeclsKeepValid', __st.cssText);\
             __st.cssText = 'color: red'; __st.color = '#12345g'; __p('idlInvalidKeepsPrev', __st.color);\
             __st.cssText = 'color: red'; __st.setProperty('color', '#12345g'); __p('setPropertyInvalidKeepsPrev', __st.color);\
             __st.cssText = '--x: #1x'; __p('customPropVerbatim', __st.getPropertyValue('--x'));\
             __st.cssText = 'color: #f00'; __p('validHex3Control', __st.color);\
             __st.cssText = 'color: #00ff0088'; __p('validHex8Control', __st.color);\
             document.styleSheets[0].insertRule('q { color: #12g; width: 2px }', 1);\
             __p('insertRuleDropsInvalid', document.styleSheets[0].cssRules[1].cssText);\
             JSON.stringify(globalThis.__res);",
        )
        .unwrap();
    // 整案对照：单断言全量 dump——失败即全部实际形态一次可见。
    assert_eq!(
        sandbox.execute("JSON.stringify(globalThis.__res)").unwrap().value,
        r##"{"hex6BadChar":"","hex8BadChar":"","hex3UpperBad":"","hex2BadChar":"","hex3BadChar":"","hexLen2":"","hexLen5":"","hexLen7":"","hexLen9":"","hashOnly":"","mixedBorderInvalid":"","mixedDeclsKeepValid":"width: 1px;","idlInvalidKeepsPrev":"red","setPropertyInvalidKeepsPrev":"red","customPropVerbatim":"#1x","validHex3Control":"rgb(255, 0, 0)","validHex8Control":"rgba(0, 255, 0, 0.533)","insertRuleDropsInvalid":"q { width: 2px; }"}"##,
        "T47 非法 hex 全串校验两臂（拒绝路径 + 邻近变体）：Blink 拒绝语义——声明整体丢弃/赋值忽略"
    );
}

#[test]
fn test_cssom_declared_color_alpha_boundary_arms_t47() {
    // T47 TV-4：legacy alpha 两边界臂钉测（T46 审查指出漏钉）。a8=255 收缩臂（rgb 形）与
    // a8=0 臂（rgba(…, 0) 形），8 位与 4 位 hex 两族各两案。CSS Color 4 §16.1.1 legacy
    // alpha + §16.2 declared 值序列化；活体对照 Chrome 154（evidence
    // t47-blink-oracle-result.txt alpha8-ff/alpha8-00/alpha4-ff/alpha4-00 四案同形）。
    // https://www.w3.org/TR/css-color-4/#hex-notation
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><head><style>p { margin: 0 }</style></head><body><p>x</p></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    sandbox
        .execute(
            "globalThis.__st = document.styleSheets[0].cssRules[0].style;\
             globalThis.__res = {};\
             function __p(k, v) { globalThis.__res[k] = v; }\
             __st.cssText = 'color: #ff0000ff'; __p('hex8AlphaFF', __st.color);\
             __st.cssText = 'color: #ff000000'; __p('hex8Alpha00', __st.color);\
             __st.cssText = 'color: #f00f'; __p('hex4AlphaFF', __st.color);\
             __st.cssText = 'color: #f000'; __p('hex4Alpha00', __st.color);\
             JSON.stringify(globalThis.__res);",
        )
        .unwrap();
    // 整案对照：单断言全量 dump——失败即全部实际形态一次可见。
    assert_eq!(
        sandbox.execute("JSON.stringify(globalThis.__res)").unwrap().value,
        r#"{"hex8AlphaFF":"rgb(255, 0, 0)","hex8Alpha00":"rgba(255, 0, 0, 0)","hex4AlphaFF":"rgb(255, 0, 0)","hex4Alpha00":"rgba(255, 0, 0, 0)"}"#,
        "T47 alpha 两边界臂（a8=255 收缩 rgb 形 / a8=0 rgba..,0 形，4/8 位两族）"
    );
}

#[test]
fn test_cssom_declared_color_context_normalization_t48() {
    // T48（属性上下归一片，池项：T46 DF-1/TV-3 + 系统色/CSS-wide keyword + T46 TV-2 函数值）：
    // <color> 上下文归一面专案钉。
    // ① CSS-wide keywords：全属性有效、declared 序列化 ASCII lowercase（CSS Cascading
    //    Level 4 §7.1-§7.4 + Level 5 revert-layer；Blink 154 活体 t48 oracle a1-a5/a10——
    //    color 上下文五键 + `INHERIT !important` 形）。
    // ② 系统色：CSS Color 4 §6.2 declared 值 ASCII lowercase（同 §16.2 命名色；活体
    //    oracle b-*：§6.2 modern 19 键 + Appendix A deprecated 23 键 = Chrome 154
    //    接受面 42 键（t57 oracle r2 m01-m19/ac01-ac03/d01-d42 全案；T57 返修
    //    TV-T57-F1 再勘正——原注「modern 20 键 - listitem - listitemtext + 23」
    //    前提与算术双错）；
    //    LISTITEM/LISTITEMTEXT 非规范键（§6.2 清单无）且 Chrome 活体全大小写形
    //    reject（r2 li01-li05）→整声明丢弃。DC-2 次批 part11 管线接入后 ZW 同弃
    //（css-color-invalid-named 184 行同语义），分歧形状钉解除、翻正为 Blink 对齐）。
    // ③ legacy 颜色函数文本归一（T46 TV-2：函数名 lowercase + 参数逗号空格 + 数字文本
    //    规范形 '.5'→'0.5'/'0.50'→'0.5'/'255.0'→'255'/'+255'→'255'，活体 oracle d1-d5/n3/n6）；
    //    现代空格语法/hsl→rgb 转换/通道 clamp（Blink parse-reserialize，oracle d6-d9/n1/n4）
    //    旧分歧形状钉（hsl 保形/现代形保形/越界不 clamp）随 part11 管线接入解除——
    //    DC-2 次批翻正为 Blink 对齐（corpus color-valid-hsl 59P/0F、color-valid-rgb
    //    70P/0F 同语义背书）。
    // ④ T46/T47 锚点复核（命名色/hex/非法 hex 拒绝语义在 color 上下文不变）。
    // https://www.w3.org/TR/css-cascade-4/#defaulting-keywords
    // https://www.w3.org/TR/css-color-4/#css-system-colors
    // https://www.w3.org/TR/css-color-4/#rgb-functions
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><head><style>p { margin: 0 }</style></head><body><p>x</p></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    sandbox
        .execute(
            "globalThis.__st = document.styleSheets[0].cssRules[0].style;\
             globalThis.__res = {};\
             function __p(k, v) { globalThis.__res[k] = v; }\
             __st.cssText = 'color: RED'; __p('anchorNamedUpper', __st.color);\
             __st.cssText = 'color: #F00A'; __p('anchorHex4', __st.color);\
             __st.cssText = 'border: 1px solid RED'; __p('anchorBorderNamed', __st.cssText);\
             __st.cssText = 'color: #12g'; __p('anchorInvalidHexDrop', __st.color);\
             __st.cssText = 'border: 1px solid #12g'; __p('anchorBorderInvalidHex', __st.cssText);\
             __st.cssText = 'color: INHERIT'; __p('cwwInherit', __st.color);\
             __st.cssText = 'color: INITIAL'; __p('cwwInitial', __st.color);\
             __st.cssText = 'color: UNSET'; __p('cwwUnset', __st.color);\
             __st.cssText = 'color: REVERT'; __p('cwwRevert', __st.color);\
             __st.cssText = 'color: REVERT-LAYER'; __p('cwwRevertLayer', __st.color);\
             __st.cssText = 'color: INHERIT !important'; __p('cwwInheritImportant', __st.cssText);\
             __st.cssText = 'color: CANVAS'; __p('sysCanvas', __st.color);\
             __st.cssText = 'color: BUTTONTEXT'; __p('sysButtonText', __st.color);\
             __st.cssText = 'color: GRAYTEXT'; __p('sysGrayText', __st.color);\
             __st.cssText = 'color: ACCENTCOLOR'; __p('sysAccentColor', __st.color);\
             __st.cssText = 'color: SELECTEDITEMTEXT'; __p('sysSelectedItemText', __st.color);\
             __st.cssText = 'color: ACTIVECAPTION'; __p('sysDepActiveCaption', __st.color);\
             __st.cssText = 'color: INFOTEXT'; __p('sysDepInfoText', __st.color);\
             __st.cssText = 'color: THREEDSHADOW'; __p('sysDepThreeDShadow', __st.color);\
             __st.cssText = 'color: WINDOWTEXT'; __p('sysDepWindowText', __st.color);\
             __st.cssText = 'color: BACKGROUND'; __p('sysDepBackground', __st.color);\
             __st.cssText = 'color: LISTITEMTEXT'; __p('sysListItemNotAccepted', __st.color);\
             __st.cssText = 'background: CANVAS'; __p('sysInBgShorthand', __st.cssText);\
             __st.cssText = 'color: rgb(255,0,0)'; __p('funcTight', __st.color);\
             __st.cssText = 'color: RGB(255, 0, 0)'; __p('funcUpper', __st.color);\
             __st.cssText = 'color: rgba(255,0,0,.5)'; __p('funcAlphaDot5', __st.color);\
             __st.cssText = 'color: rgba(255, 0, 0, 0.50)'; __p('funcAlphaTrailing0', __st.color);\
             __st.cssText = 'color: rgb( 255 , 0 , 0 )'; __p('funcWs', __st.color);\
             __st.cssText = 'color: rgb(255.0, 0, 0)'; __p('funcIntFloat', __st.color);\
             __st.cssText = 'color: rgb(+255, 0, 0)'; __p('funcPlus', __st.color);\
             __st.cssText = 'border: 1px solid RGB(255, 0, 0)'; __p('funcInBorder', __st.cssText);\
             __st.cssText = 'background: RGB(255, 0, 0)'; __p('funcInBg', __st.cssText);\
             __st.cssText = 'color: HSL(0, 100%, 50%)'; __p('funcHslNoConvert', __st.color);\
             __st.cssText = 'color: rgb(255 0 0)'; __p('funcModernNoConvert', __st.color);\
             __st.cssText = 'color: rgb(300, 0, 0)'; __p('funcNoClamp', __st.color);\
             __st.cssText = 'color: rgba(255, 0, 0, -0.5)'; __p('funcAlphaNoClamp', __st.color);\
             JSON.stringify(globalThis.__res);",
        )
        .unwrap();
    // 整案对照：单断言全量 dump——失败即全部实际形态一次可见。
    assert_eq!(
        sandbox.execute("JSON.stringify(globalThis.__res)").unwrap().value,
        r##"{"anchorNamedUpper":"red","anchorHex4":"rgba(255, 0, 0, 0.667)","anchorBorderNamed":"border: 1px solid red;","anchorInvalidHexDrop":"","anchorBorderInvalidHex":"","cwwInherit":"inherit","cwwInitial":"initial","cwwUnset":"unset","cwwRevert":"revert","cwwRevertLayer":"revert-layer","cwwInheritImportant":"color: inherit !important;","sysCanvas":"canvas","sysButtonText":"buttontext","sysGrayText":"graytext","sysAccentColor":"accentcolor","sysSelectedItemText":"selecteditemtext","sysDepActiveCaption":"activecaption","sysDepInfoText":"infotext","sysDepThreeDShadow":"threedshadow","sysDepWindowText":"windowtext","sysDepBackground":"background","sysListItemNotAccepted":"","sysInBgShorthand":"background: canvas;","funcTight":"rgb(255, 0, 0)","funcUpper":"rgb(255, 0, 0)","funcAlphaDot5":"rgba(255, 0, 0, 0.5)","funcAlphaTrailing0":"rgba(255, 0, 0, 0.5)","funcWs":"rgb(255, 0, 0)","funcIntFloat":"rgb(255, 0, 0)","funcPlus":"rgb(255, 0, 0)","funcInBorder":"border: 1px solid rgb(255, 0, 0);","funcInBg":"background: rgb(255, 0, 0);","funcHslNoConvert":"rgb(255, 0, 0)","funcModernNoConvert":"rgb(255, 0, 0)","funcNoClamp":"rgb(255, 0, 0)","funcAlphaNoClamp":"rgba(255, 0, 0, 0)"}"##,
        "T48 <color> 上下文归一全案（csswide lowercase + 系统色 42 键 + legacy 函数文本归一 + 转换面 DC-2 翻正为 Blink 对齐 + T46/T47 锚点）"
    );
}

#[test]
fn test_cssom_declared_noncolor_verbatim_t48() {
    // T48（属性上下归一片）：非 <color> 上下文保形面专案钉。
    // ① T46 DF-1 修复臂：非 color 属性值中撞名 color keyword 的 ident 是 custom ident，
    //    逐字保留（Blink case-sensitive，活体 oracle e1-e6：animation-name: RED/
    //    CURRENTCOLOR/transparent + will-change/transition-property/grid-area 同形）；
    //    系统色形 ident 同保形（oracle c1-c2）。
    // ② CSS-wide keyword 上下文无关：animation-name 同 lowercase + !important 形
    //   （oracle a6-a9/x1）——T46 TV-3 分歧缺口修复。
    // ③ 非 color/未知属性值中 hex 不归一不拒绝（shim 无属性 grammar 校验/属性注册表）：
    //    width: #F00 原文保留（Blink 按属性 grammar 丢弃，oracle e7/e10）、foo: #12g 原文
    //    保留（Blink cssText setter 对未知属性名声明整体丢弃，oracle2 u1-u6——T47 DF-1
    //    「Blink 原文保留」前提不成立，shim 保留面记已知限制）；color 上下文拒绝语义对照。
    // ④ custom property 值字面 token 流（DF-5）：T47 TV-LOW-1 oracle 直探臂（oracle f1-f5）；
    //    `--x: INHERIT` 保留（Blink 按 css-variables §3 css-wide 语义 lowercase，oracle
    //    f3/x2/x3——DF-5 不变式优先，分歧形状钉）。
    // https://www.w3.org/TR/css-cascade-4/#defaulting-keywords
    // https://www.w3.org/TR/css-variables-1/#using-variables
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><head><style>p { margin: 0 }</style></head><body><p>x</p></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    sandbox
        .execute(
            "globalThis.__st = document.styleSheets[0].cssRules[0].style;\
             globalThis.__res = {};\
             function __p(k, v) { globalThis.__res[k] = v; }\
             __st.cssText = 'animation-name: RED'; __p('animRed', __st.animationName);\
             __st.cssText = 'animation-name: CURRENTCOLOR'; __p('animCurrentcolor', __st.animationName);\
             __st.cssText = 'animation-name: transparent'; __p('animTransparentLc', __st.animationName);\
             __st.cssText = 'animation-name: CANVAS'; __p('animSystemIdent', __st.animationName);\
             __st.cssText = 'animation-name: WINDOWTEXT'; __p('animSystemIdent2', __st.animationName);\
             __st.cssText = 'will-change: RED'; __p('willChangeRed', __st.getPropertyValue('will-change'));\
             __st.cssText = 'transition-property: TRANSPARENT'; __p('transPropTransparent', __st.getPropertyValue('transition-property'));\
             __st.cssText = 'grid-area: RED'; __p('gridAreaRed', __st.getPropertyValue('grid-area'));\
             __st.cssText = 'animation-name: INHERIT'; __p('animInherit', __st.animationName);\
             __st.cssText = 'animation-name: REVERT'; __p('animRevert', __st.animationName);\
             __st.cssText = 'animation-name: INITIAL !important'; __p('animInitialImportant', __st.cssText);\
             __st.cssText = 'width: #F00'; __p('widthHex', __st.cssText);\
             __st.cssText = 'width: #12g'; __p('widthInvalidHex', __st.cssText);\
             __st.cssText = 'width: RED'; __p('widthRed', __st.cssText);\
             __st.cssText = 'foo: #F00'; __p('unknownValidHex', __st.cssText);\
             __st.cssText = 'foo: #12g'; __p('unknownInvalidHex', __st.cssText);\
             __st.cssText = 'width: 1px; foo: bar'; __p('mixedUnknownKeep', __st.cssText);\
             __st.cssText = '--x: #1x'; __p('cpInvalidHex', __st.getPropertyValue('--x'));\
             __st.cssText = '--x: RED'; __p('cpNamedUpper', __st.getPropertyValue('--x'));\
             __st.cssText = '--x: CANVAS'; __p('cpSystem', __st.getPropertyValue('--x'));\
             __st.cssText = '--x: rgb(255,0, 0)'; __p('cpFuncTight', __st.getPropertyValue('--x'));\
             __st.cssText = '--x: INHERIT'; __p('cpCssWideVerbatim', __st.getPropertyValue('--x'));\
             __st.cssText = 'width: 1px; color: #12g'; __p('mixedColorInvalidDropped', __st.cssText);\
             JSON.stringify(globalThis.__res);",
        )
        .unwrap();
    // 整案对照：单断言全量 dump——失败即全部实际形态一次可见。
    assert_eq!(
        sandbox.execute("JSON.stringify(globalThis.__res)").unwrap().value,
        r##"{"animRed":"RED","animCurrentcolor":"CURRENTCOLOR","animTransparentLc":"transparent","animSystemIdent":"CANVAS","animSystemIdent2":"WINDOWTEXT","willChangeRed":"RED","transPropTransparent":"TRANSPARENT","gridAreaRed":"RED","animInherit":"inherit","animRevert":"revert","animInitialImportant":"animation-name: initial !important;","widthHex":"width: #F00;","widthInvalidHex":"width: #12g;","widthRed":"width: RED;","unknownValidHex":"foo: #F00;","unknownInvalidHex":"foo: #12g;","mixedUnknownKeep":"width: 1px; foo: bar;","cpInvalidHex":"#1x","cpNamedUpper":"RED","cpSystem":"CANVAS","cpFuncTight":"rgb(255,0, 0)","cpCssWideVerbatim":"INHERIT","mixedColorInvalidDropped":"width: 1px;"}"##,
        "T48 非 <color> 上下文保形全案（DF-1 ident 保形 + csswide 全属性 + hex 非色上下文原文 + custom property 字面流）"
    );
}

#[test]
fn test_cssom_rule_style_csstext_quoted_semicolon_t49fix() {
    // T49 返修（DF-2）规则面钉：_parseDeclarations 为规则样式（_makeRuleStyle body 解析
    // + cssText 写）与 insertRule（_ruleFromText）共享——朴素 `;` 切分对引号形值内分号
    // 误切在规则侧同病（body 初始解析与整体写两路），共享点修复须两面钉锁：
    // ① url() 引号形经规则 cssText 写后 getPropertyValue 整值读回；
    // ② content 引号形 `"a;b"` 整值读回 + 同块 color 归一不受损（RED → red）。
    // https://www.w3.org/TR/cssom-1/#the-cssstyledeclaration-interface
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><head><style>p { color: red; font-size: 14px; }</style></head><body><p>x</p></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    sandbox
        .execute(
            "globalThis.__rule = document.styleSheets[0].cssRules[0];\
             globalThis.__st = __rule.style;\
             globalThis.__res = {};\
             function __p(k, v) { globalThis.__res[k] = v; }\
             __st.cssText = 'background: url(\"data:image/png;base64,AAA\")';\
             __p('ruleUrlDataUri', __st.getPropertyValue('background'));\
             __st.cssText = 'content: \"a;b\"; color: RED';\
             __p('ruleContentSemi', __st.getPropertyValue('content'));\
             __p('ruleColorNorm', __st.color);\
             JSON.stringify(globalThis.__res);",
        )
        .unwrap();
    // 整案对照：单断言全量 dump——失败即全部实际形态一次可见。
    assert_eq!(
        sandbox.execute("JSON.stringify(globalThis.__res)").unwrap().value,
        r##"{"ruleUrlDataUri":"url(\"data:image/png;base64,AAA\")","ruleContentSemi":"\"a;b\"","ruleColorNorm":"red"}"##,
        "T49 返修 DF-2 规则面钉：_parseDeclarations 引号形整值（url 引号形 + content 引号形 + 同块归一不损）"
    );
}

#[test]
fn test_cssom_system_color_set_lock_t57() {
    // T57（P 池 T48 DF-1 listitem oracle 消化；返修轮补键 accentcolortext——首轮
    // TV-F2/DF-01 引擎内部不一致）：系统色接受面逐键锁定 + listitem 族 reject 形。
    // Chrome 154 接受面 = CSS Color 4 §6.2 modern 19 键 + Appendix A deprecated
    // 23 键 = 42 键（t57 oracle r2 m01-m19/ac01-ac03/d01-d42 逐键实证：42 键全
    // accept 且 declared 读回小写；listitem 族全大小写形 reject，li01-li05）；
    // ZW 侧 _zwSystemColorSet 42 键与 Chrome 154 逐键恒一——首轮 41 键缺
    // accentcolortext（parser named_colors.rs 与 part11 面已认、本集合漏键的内部
    // 不一致面，返修补齐；行为变化=declared 归一路径 accept accentcolortext），
    // 本钉锁集合防漂移，补 DF-1「无 oracle 证据」缺口（T48 钉仅 12 键代表 + 形状钉）。
    // https://www.w3.org/TR/css-color-4/#css-system-colors
    use std::sync::{Arc, Mutex};
    use zero_script_sandbox::{Sandbox, V8Sandbox};
    let config = zero_script_sandbox::SandboxConfig {
        persistent_context: true,
        ..Default::default()
    };
    let mut sandbox = V8Sandbox::with_config(config).unwrap();
    sandbox.execute(generate_js_dom_shim()).unwrap();
    let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![]));
    let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(
        "<html><head><style>p { margin: 0 }</style></head><body><p>x</p></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("about:blank".to_string()));
    let canvas_registry: std::sync::Arc<std::sync::Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        std::sync::Arc::new(std::sync::Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    sandbox
        .execute(
            "globalThis.__st = document.styleSheets[0].cssRules[0].style;\
             var sys = ['canvas','canvastext','linktext','visitedtext','activetext',\
               'buttonface','buttontext','buttonborder','field','fieldtext','highlight',\
               'highlighttext','mark','marktext','graytext','accentcolor','accentcolortext','selecteditem',\
               'selecteditemtext','activeborder','activecaption','appworkspace','background',\
               'buttonhighlight','buttonshadow','captiontext','inactiveborder',\
               'inactivecaption','inactivecaptiontext','infobackground','infotext','menu',\
               'menutext','scrollbar','threeddarkshadow','threedface','threedhighlight',\
               'threedlightshadow','threedshadow','window','windowframe','windowtext'];\
             var sysOut = {};\
             sys.forEach(function (k) {\
               __st.cssText = 'color: ' + k.toUpperCase();\
               sysOut[k] = __st.color;\
             });\
             var rej = {};\
             ['LISTITEM','listitem','ListItemText','LISTITEMTEXT','listitemtext',\
              'LISTITEMFOO'].forEach(function (k) {\
               __st.cssText = 'color: ' + k;\
               rej[k] = __st.color;\
             });\
             globalThis.__t57 = {sys: sysOut, rej: rej};\
             JSON.stringify(globalThis.__t57);",
        )
        .unwrap();
    // 整案对照：单断言全量 dump——失败即全部实际形态一次可见。
    assert_eq!(
        sandbox.execute("JSON.stringify(globalThis.__t57)").unwrap().value,
        r##"{"sys":{"canvas":"canvas","canvastext":"canvastext","linktext":"linktext","visitedtext":"visitedtext","activetext":"activetext","buttonface":"buttonface","buttontext":"buttontext","buttonborder":"buttonborder","field":"field","fieldtext":"fieldtext","highlight":"highlight","highlighttext":"highlighttext","mark":"mark","marktext":"marktext","graytext":"graytext","accentcolor":"accentcolor","accentcolortext":"accentcolortext","selecteditem":"selecteditem","selecteditemtext":"selecteditemtext","activeborder":"activeborder","activecaption":"activecaption","appworkspace":"appworkspace","background":"background","buttonhighlight":"buttonhighlight","buttonshadow":"buttonshadow","captiontext":"captiontext","inactiveborder":"inactiveborder","inactivecaption":"inactivecaption","inactivecaptiontext":"inactivecaptiontext","infobackground":"infobackground","infotext":"infotext","menu":"menu","menutext":"menutext","scrollbar":"scrollbar","threeddarkshadow":"threeddarkshadow","threedface":"threedface","threedhighlight":"threedhighlight","threedlightshadow":"threedlightshadow","threedshadow":"threedshadow","window":"window","windowframe":"windowframe","windowtext":"windowtext"},"rej":{"LISTITEM":"","listitem":"","ListItemText":"","LISTITEMTEXT":"","listitemtext":"","LISTITEMFOO":""}}"##,
        "T57 系统色 42 键接受面逐键锁定 + listitem 族 reject（Chrome 154 恒一——返修补键 accentcolortext，T48 DF-1 oracle 补齐）"
    );
}
