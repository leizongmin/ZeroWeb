// 刀123（wptfyi-dom s10k148，2026-12-02）钉面：DSR 克隆体隔离＋克隆件 DECL_NULL
// 盖印＋cer-less 克隆根宿主文档默认盖章的常驻回归。
//
// 背景（zz-k123-f242seq/f242d/initab 探针定谳，探针页按刀①协议用后即删、本钉
// 测试为常驻载体）：
// ① 转登深克隆——`_zwTransferDeclarativeSR` 旧 `.slice()` 只拷数组壳：克隆体
//    shadow registry 与源 `__zwDeclarativeSR` 回声视图共享 kid 包装对象（seq 探
//    针 face B bXf===face A aSx 同一 JS 对象实证）——face A 经克隆 shadow
//    appendChild 直接改写源 template contents，face B 转登再共享同一包装＝幻影
//    子跨 face 传染（scoped-registry-append face 242 整页 1F 根因）。修复＝
//    `_zwDeepCloneEl` 逐棵深克隆＋parentNode 反链新根 wrap。克隆载体双形
//   （transfer＝模板 contents 克隆／VIEW＝`_zwCloneDeclarativeSRView` 宿主克隆）
//    共享隔离语义，本钉以宿主克隆形承载（桥内 doc-parse 模板内容不吃内层 DSR
//    ——wpt-runner 语料页承载 transfer 形常驻回归：append 16/0）。
// ② 克隆件 DECL_NULL 盖印——源视图根为 declarative null 印时（cer 属性产物）
//    无槽克隆件递归盖 `_ZW_CE_DECL_NULL_REG`（transfer/VIEW 双形 `_c123StampWalk`
//    同构）：不盖印则 adopt walk 补章/链读把克隆件落文档默认（seq 探针 face A
//    expected null but got object 根因）；源包装本无槽位（seq10 实证「槽位随克
//    隆继承」注释为空真），DECL_NULL 粘滞使 adopt walk sticky skip＝null 域语
//    义保持。
// ③ cer-less 克隆根宿主文档默认盖章——echo 消费臂（`_zwConsumeCloneEchoSR`）
//    绕过 `_attachShadow` 直建注册，缺刀④缺席默认盖章 → 克隆根 own 槽 undef →
//    initialize 根非 null 短路门读不到显式槽 → scoped initialize 误盖整树
//    （CustomElementRegistry-initialize「no-op on a subtree with a non-null
//    registry」1F 根因；A5 基线经 R5433 命令式臂 `_attachShadow` 刀④获得同
//    语义）。transfer 臂（模板 contents 克隆）不盖章：面向跨文档 adopt，预盖
//    主文档默认会钉死 adopt 重解析（f242seq face B）。
// ④ 曾试形证伪（qSA 补章＋SR 级 adopt 域旗标）：scoped SR adopt 时对 unset
//    后代补章文档默认＝毒化 scoped shadow 内候选（define-upgrade-criteria/order
//    簇 +3F），已整体移除；append 16/0 与 initialize 13/0 复证非必需。
//
// spec：
// https://dom.spec.whatwg.org/#concept-node-clone
// https://github.com/whatwg/html/issues/10854

const K123_DSR_CLONE_TRANSFER_PINS_JS: &str = r#"
globalThis.__p = [];
try { (function () {
  // ① 克隆隔离＋源零污染：cer 属性 DSR 宿主（解析物化声明式根）克隆×2——两克隆
  //    shadow 内同名元素非同一 JS 对象、非源对象；向克隆 A shadow 追加子不污染
  //    源 shadow（face 242 幻影传染根因面；共享形翻红）。
  var host = document.getElementById('k123host');
  if (!host || !host.shadowRoot) { globalThis.__p.push('f1:nohost'); return; }
  var srcXf = host.shadowRoot.querySelector('x-foo');
  if (!srcXf) { globalThis.__p.push('f1:nosrc'); return; }
  var cA = host.cloneNode(true);
  var cB = host.cloneNode(true);
  var srA = cA.shadowRoot;
  var srB = cB.shadowRoot;
  var xfA = srA && srA.querySelector('x-foo');
  var xfB = srB && srB.querySelector('x-foo');
  if (!xfA || !xfB) { globalThis.__p.push('f1:nokid:A=' + !!xfA + ',B=' + !!xfB); return; }
  var phantom = document.createElement('x-k123-phantom');
  xfA.appendChild(phantom);
  var aAppended = xfA.childNodes.length === 2; // 外层 x-foo：内层 x-foo＋幻影
  var srcClean = srcXf.childNodes.length === 1; // 源只含原内层 x-foo，无幻影
  var isolated = !(xfA === xfB) && !(xfA === srcXf) && !(xfB === srcXf);
  var bUntouched = xfB.childNodes.length === 1; // 克隆 B 基线＝内层 x-foo
  globalThis.__p.push('f1:' + (isolated && srcClean && bUntouched && aAppended ? 'isolated' : 'BAD:iso=' + isolated
    + ',a=' + xfA.childNodes.length + ',src=' + srcXf.childNodes.length + ',b=' + xfB.childNodes.length));
  // ② 克隆件 null 域读面：cer 克隆 shadow 内容元素读 null（own 无槽→克隆 SR
  //    DECL_NULL 槽链读）；显式 null 印记新元素入克隆 shadow 亦读 null（228 族
  //    own 印锚）。粘滞盖印的 adopt 可观测面由语料常驻承载（append 16/0
  //    remain-null 面；桥内 doc-parse 模板内容不吃内层 DSR，transfer 载体不达）。
  var xfNull = xfB.customElementRegistry === null;
  var nfNull = document.createElement('x-k123-nf', { customElementRegistry: null });
  srB.appendChild(nfNull);
  var nfNullRead = nfNull.customElementRegistry === null;
  globalThis.__p.push('f2:' + (xfNull && nfNullRead ? 'nulldomain' : 'BAD:xf=' + String(xfB.customElementRegistry === null)
    + ',nf=' + String(nfNull.customElementRegistry === null)));
  // ③ cer-less 克隆根宿主文档默认盖章：无 cer 属性 DSR 宿主克隆后 shadowRoot
  //    registry＝文档全局（R5433/刀④同语义）；scoped initialize 对该根整体
  //    no-op（根非 null 短路门），后代不被盖 scoped（initialize.html 回归面锚）。
  var hwr = document.getElementById('k123hwr');
  if (!hwr || !hwr.shadowRoot) { globalThis.__p.push('f3:nohost'); return; }
  var cwr = hwr.cloneNode(true);
  var swr = cwr.shadowRoot;
  var preG = swr.customElementRegistry === window.customElements;
  var r3 = new CustomElementRegistry();
  r3.initialize(swr);
  var ab = swr.querySelector('x-k123-ab');
  var noOp = swr.customElementRegistry === window.customElements
    && ab && ab.customElementRegistry === window.customElements;
  globalThis.__p.push('f3:' + (preG && noOp ? 'docdefault' : 'BAD:pre=' + preG
    + ',post=' + String(swr.customElementRegistry === window.customElements)
    + ',ab=' + String(!!(ab && ab.customElementRegistry === window.customElements))));
  // ④ cer 克隆根 null 粘滞对照：cer 属性根克隆后 registry 读 null（DECL_NULL
  //    槽随克隆复制），与 ③ 的 docdefault 臂构成属性/无属性分叉矩阵。
  var scer = cA.shadowRoot;
  var cerNull = scer && scer.customElementRegistry === null;
  globalThis.__p.push('f4:' + (cerNull ? 'cerstaysnull' : 'BAD:' + String(scer && scer.customElementRegistry === null)));
})(); } catch (fatalK123) {
  globalThis.__p.push('FATAL-A:' + (fatalK123 && fatalK123.message));
}
globalThis.__p.join('|');
"#;

#[test]
fn k123_dsr_clone_transfer_pins() {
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
        "<html><body><div id=\"k123host\"><template shadowrootmode=\"open\" shadowrootclonable=\"true\" shadowrootcustomelementregistry><x-foo><x-foo></x-foo></x-foo></template></div><div id=\"k123hwr\"><template shadowrootmode=\"open\" shadowrootclonable=\"true\"><x-k123-ab></x-k123-ab></template></div><div id=\"anchor\"></div></body></html>".to_string(),
    ));
    let page_url: Arc<Mutex<String>> = Arc::new(Mutex::new("https://zero.test/k123".to_string()));
    let canvas_registry: Arc<Mutex<crate::js_dom_bridge::CanvasRegistry>> =
        Arc::new(Mutex::new(crate::js_dom_bridge::CanvasRegistry::new()));
    register_dom_callbacks(&mut sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);

    let out = sandbox.execute(K123_DSR_CLONE_TRANSFER_PINS_JS).unwrap().value;

    let segs: Vec<&str> = out.split('|').collect();
    assert_eq!(segs.len(), 4, "钉面段数: {}", out);
    for (i, seg) in segs.iter().enumerate() {
        assert!(
            !seg.contains("BAD")
                && !seg.starts_with("FATAL")
                && !seg.contains("nohost")
                && !seg.contains("nosrc")
                && !seg.contains("nokid"),
            "钉面 {} 翻红: {}（全量: {}）",
            i + 1,
            seg,
            out
        );
    }
    assert_eq!(segs[0], "f1:isolated", "① 克隆隔离＋源零污染（克隆件非共享）: {}", out);
    assert_eq!(
        segs[1], "f2:nulldomain",
        "② 克隆件 DECL_NULL 盖印（内容读 null＋显式 null 保持）: {}",
        out
    );
    assert_eq!(
        segs[2], "f3:docdefault",
        "③ cer-less 克隆根文档默认＋initialize no-op: {}",
        out
    );
    assert_eq!(segs[3], "f4:cerstaysnull", "④ cer 克隆根 null 粘滞对照: {}", out);
}
