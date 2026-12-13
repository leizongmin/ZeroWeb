// part19（2026-12-13 wptfyi-html 刀k304）：PEPC（Permission Element，WICG
// declarative partial updates 同期的 permission element 提案）锁定样式窄臂——
// `geolocation`/`install`/`usermedia` 三元素名的 getComputedStyle 锁定值投影。
// 形制：链尾 IIFE + globalThis 契约（part12-15c 同制——外层 shim IIFE 锁顶层函数，
// 链尾件只走 globalThis）。
// spec：https://github.com/WICG/PEPC/blob/main/explainer.md#locking-the-pepc-style
//（explainer 正式算法未入规范；语义 ground truth = html/semantics/permission-element
// 语料断言面——bounded-css-properties/bounded-sizes/negative-offset/invalid-css-properties
// 四族 26 断言）。消费点：part01 getComputedStyle query 窄臂（k208/k211 同制），
// 每属性读先于 host 通道；raw 值经回调读 host 级联（miss '' 不锁落原链）。
//
// 锁定面（explainer locked style ＋试验期望逐项）：
//   - fontWeight ≥ 200；fontStyle 仅 normal/italic；word-spacing ≤ 0.5×font-size 且
//     ≥ 0；letter-spacing ∈ [-0.05×fs, 0.2×fs]；box-shadow 恒 none；outline-offset ≥ 0。
//   - border-image/background-image/clip-path/filter/mask/transform 恒 none；
//     cursor 仅禁 none（→pointer）；content-visibility 恒 visible；contain 恒 none；
//     corner-shape 族恒 superellipse(1)（默认值形——语料断言面）。
//   - padding：computed width ≠ auto 时恒 0（invalid-css width:200px 形），否则
//     top/bottom ≤ 10px、left/right ≤ 50px（bounded-sizes 上界实测口径）。
//   - min/max 宽高包络（bounded-sizes 断言形）：min-height ∈ [1em, 3em]、
//     min-width ∈ [5em, 15em]（下界须 >1em——outside-bounds 形断言 min-width:10px
//     @fs10 不得原样保留）；max ≤ 3×已钳 min；序列化恒 `calc(Npx)`（within-bounds
//     形 assert_equals "calc(11px)" 钉面——Chrome 锁定样式以 calc 表达式落地）。
// FIXME(k304+)：锁定值仅投影 gCS 读面；布局/绘制未消费（offsetWidth 族、reftest
// 视觉形挂账——icon-color/lang-attribute-update 等 rendering 面不在本刀）。
(function () {
  'use strict';
  var PEPC_TAGS = { GEOLOCATION: 1, INSTALL: 1, USERMEDIA: 1 };
  // tag 门：elt.tagName 大写形（k211 同制——trap 域传入 elt，链尾件无 sel 域帮助器）。
  function isPepc(elt) {
    if (!elt || elt.nodeType !== 1) return false;
    var t = '';
    try { t = String(elt.tagName || '').toUpperCase(); } catch (_eK304t) { return false; }
    return PEPC_TAGS[t] === 1;
  }
  // 数值读：`Npx` 形解析（长度面输入经 host 计算值通道恒 px 串——zz-k304-gcs 探针
  // 实证）；非 px/空串返 null（调用方透传 raw 不锁）。
  function pxOf(v) {
    var m = /^(-?\d+(?:\.\d+)?)px$/.exec(String(v == null ? '' : v).trim());
    return m ? parseFloat(m[1]) : null;
  }
  // font-weight 专用：计算值为无单位数（css-fonts-4——host 返 '100' 裸数形，
  // zz-k304-gcs um1 实证），px/bare 双形都收。
  function numOf(v) {
    var s = String(v == null ? '' : v).trim();
    if (s.slice(-2) === 'px') return pxOf(s);
    return /^(-?\d+(?:\.\d+)?)$/.test(s) ? parseFloat(s) : null;
  }
  globalThis.__zwPepcIs = isPepc;
  // tag 串门（part04 trap 域用——trap 闭包无 elt，_zwTagFast 产大写 tag 直传）。
  globalThis.__zwPepcTagIs = function (tag) {
    return PEPC_TAGS[String(tag == null ? '' : tag).toUpperCase()] === 1;
  };
  // 锁定值投影：返 null = 本臂不接管（非 PEPC/非锁定属性/host miss），落原链。
  // raw(p) 回调：host 级联原始计算值（part01 query 域装配——sel/handle 双身份）。
  globalThis.__zwPepcLocked = function (elt, prop, raw) {
    if (!isPepc(elt)) return null;
    // kebab/camel 双形归一（query 入口 kebab 为主，part01c 直调 camel 形并存）。
    // raw() 调用统一 kebab 形——host 通道（__zw_get_computed_style）kebab 识读，
    // camel 名 miss 返 ''（zz-k304-gcs um4-6 首-reg 探针实证 minHeight 等零锁）。
    var p = String(prop || '');
    var camel = p.indexOf('-') >= 0
      ? p.replace(/-([a-z])/g, function (_m, c) { return c.toUpperCase(); })
      : p;
    var kebab = p.indexOf('-') >= 0
      ? p
      : camel.replace(/[A-Z]/g, function (m) { return '-' + m.toLowerCase(); });
    var fs = null; // font-size px（按需懒读——raw 回调走 host 通道无重入）
    function fontSize() {
      if (fs === null) fs = pxOf(raw('font-size'));
      return fs;
    }
    switch (camel) {
      case 'fontWeight': {
        var fw = numOf(raw('font-weight'));
        if (fw === null) return null;
        return fw < 200 ? '200' : String(raw('font-weight')).trim();
      }
      case 'fontStyle': {
        var fsty = String(raw('font-style') || '').trim();
        if (!fsty) return null;
        return fsty === 'italic' ? 'italic' : 'normal';
      }
      case 'wordSpacing': {
        var ws = pxOf(raw('word-spacing'));
        if (ws === null) return null;
        var wcap = fontSize();
        if (wcap === null) return null;
        if (ws < 0) return '0px';
        var wmax = wcap * 0.5;
        if (ws > wmax) return wmax + 'px';
        return String(raw('word-spacing')).trim();
      }
      case 'letterSpacing': {
        var ls = pxOf(raw('letter-spacing'));
        if (ls === null) return null;
        var lcap = fontSize();
        if (lcap === null) return null;
        var lmin = lcap * -0.05;
        var lmax = lcap * 0.2;
        if (ls < lmin) return lmin + 'px';
        if (ls > lmax) return lmax + 'px';
        return String(raw('letter-spacing')).trim();
      }
      case 'boxShadow': {
        // 语料三形钉面（bounded-css）：单影且无 inset 保留原值（in-bounds 不修改），
        // inset/多影恒 none（over/under-bounds 形断言）。多影判定括号感知——颜色
        // 函数 rgb()/rgba() 内逗号非分隔符（host 全形序列化 `rgb(255, 0, 0) …`）。
        var bv = String(raw('box-shadow') || '').trim();
        if (!bv) return null;
        var bvTop = bv.replace(/\([^()]*\)/g, '');
        if (bvTop.indexOf(',') >= 0 || /inset/i.test(bvTop)) return 'none';
        return bv;
      }
      case 'outlineOffset': {
        var oo = pxOf(raw('outline-offset'));
        if (oo === null) return null;
        return oo < 0 ? '0px' : String(raw('outline-offset')).trim();
      }
      case 'borderImage':
      case 'backgroundImage':
      case 'clipPath':
      case 'filter':
      case 'mask':
      case 'transform':
        return 'none';
      case 'cursor': {
        var cu = String(raw('cursor') || '').trim();
        if (!cu) return null;
        return cu === 'none' ? 'pointer' : cu;
      }
      case 'contentVisibility':
        return 'visible';
      case 'contain':
        return 'none';
      case 'cornerShape':
      case 'cornerTopLeftShape':
      case 'cornerTopRightShape':
      case 'cornerBottomLeftShape':
      case 'cornerBottomRightShape':
        return 'superellipse(1)';
      case 'paddingTop':
      case 'paddingBottom':
      case 'paddingLeft':
      case 'paddingRight': {
        // computed width ≠ auto → padding 恒 0（invalid-css width:200px 形）；
        // 否则同向对侧配对取 min 再上界钳（top/bottom 10px、left/right 50px）。
        // 对称钉面：bounded-sizes in-bounds 形 top5/bottom6→双 '5px'、left45/right46
        // →双 '45px'；outside 形经 min 后同落上界钳（top12/bottom1000→双 '10px'）。
        // width miss（''——host 对 auto/无值不产出）按 auto 处理走钳臂。
        var wv = String(raw('width') || '').trim();
        if (wv !== '' && wv !== 'auto') return '0px';
        var pv = pxOf(raw(kebab));
        if (pv === null) return null;
        var horiz = camel === 'paddingLeft' || camel === 'paddingRight';
        var opp = pxOf(raw(horiz
          ? (camel === 'paddingLeft' ? 'padding-right' : 'padding-left')
          : (camel === 'paddingTop' ? 'padding-bottom' : 'padding-top')));
        if (opp !== null && opp < pv) pv = opp;
        var pmax = horiz ? 50 : 10;
        if (pv < 0) return '0px';
        return pv > pmax ? pmax + 'px' : pv + 'px';
      }
      case 'minHeight':
      case 'minWidth': {
        var mv = pxOf(raw(kebab));
        if (mv === null) return null;
        var mfs = fontSize();
        if (mfs === null) return null;
        // min-height ∈ [1em,3em]；min-width ∈ [5em,15em]（见文件头包络注）。
        var mlo = mfs * (camel === 'minHeight' ? 1 : 5);
        var mhi = mfs * (camel === 'minHeight' ? 3 : 15);
        var mc = mv < mlo ? mlo : (mv > mhi ? mhi : mv);
        return 'calc(' + mc + 'px)';
      }
      case 'maxHeight':
      case 'maxWidth': {
        var xv = pxOf(raw(kebab));
        if (xv === null) return null;
        var xfs = fontSize();
        if (xfs === null) return null;
        // max ≤ 3×已钳 min（min 臂同包络）。
        var mref = camel === 'maxHeight' ? 'minHeight' : 'minWidth';
        var mraw = pxOf(raw(mref === 'minHeight' ? 'min-height' : 'min-width'));
        if (mraw === null) return null;
        var xlo = xfs * (camel === 'maxHeight' ? 1 : 5);
        var xhi = xfs * (camel === 'maxHeight' ? 3 : 15);
        var mrefClamped = mraw < xlo ? xlo : (mraw > xhi ? xhi : mraw);
        var xc = xv > mrefClamped * 3 ? mrefClamped * 3 : xv;
        return 'calc(' + xc + 'px)';
      }
      default:
        return null;
    }
  };
})();
