// JHD dom-bench 首验（js-heap-dom-rfc.md §8 标尺）：属性读 200k×4 对照。
// node 直跑（node scripts/bench-jhd.mjs，V8 同引擎）。
// 基线（shim wire 形态）：186-200ms（25-30x vs Chrome 5-9ms）。
// JHD 实测（2026-12-25）：直字段读 2.0ms（~95x 收敛）；getAttribute Map 形态 ~43ms。
import fs from 'node:fs';
import vm from 'node:vm';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const kernel = fs.readFileSync(path.join(here, '..', 'crates', 'engine', 'src', 'js_dom_jhd', 'kernel.js'), 'utf8');
const ctx = { console, JSON };
vm.createContext(ctx);
new vm.Script(kernel).runInContext(ctx);

ctx.__jhdBuildBenchTree = function () {
  const { JhdDocument, JhdElement, JhdText } = ctx.__jhdExpose;
  const doc = new JhdDocument();
  doc.ownerDocument = doc;
  const html = new JhdElement('html');
  html._link(doc);
  doc.childNodes.push(html);
  doc.documentElement = html;
  const body = new JhdElement('body');
  body._link(html);
  html.childNodes.push(body);
  // body 经 prototype getter 动态派生（documentElement 子树）
  const target = new JhdElement('div');
  target._link(body);
  body.childNodes.push(target);
  target.setAttribute('id', 'bench');
  target.setAttribute('class', 'bench-cls');
  target.setAttribute('data-x', '1');
  target.setAttribute('title', 'bench');
  const t = new JhdText('hi');
  t._link(target);
  target.childNodes.push(t);
  doc.idIndex.set('bench', target);
  return { doc, target };
};

const { target } = ctx.__jhdBuildBenchTree();
for (let i = 0; i < 5000; i++) {
  target.getAttribute('class'); target.id; target.getAttribute('data-x'); target.getAttribute('title');
  void target.className; void target.nodeType;
}

const N = 200000;
let sink = 0;
// ① dom-bench 同形态：className/id/tagName/nodeType 直字段读（RFC §8 标尺形态）
const t0 = process.hrtime.bigint();
for (let i = 0; i < N; i++) {
  sink += target.className.length;
  sink += target.id.length;
  sink += target.tagName.length;
  sink += target.nodeType;
}
const t1 = process.hrtime.bigint();
const msDirect = Number(t1 - t0) / 1e6;
// ② getAttribute Map 形态（页面通用读）
const t2 = process.hrtime.bigint();
for (let i = 0; i < N; i++) {
  sink += (target.getAttribute('class') || '').length;
  sink += (target.id || '').length;
  sink += (target.getAttribute('data-x') || '').length;
  sink += (target.getAttribute('title') || '').length;
}
const t3 = process.hrtime.bigint();
const msAttr = Number(t3 - t2) / 1e6;

console.log(`JHD direct-field ×4 ×${N}: ${msDirect.toFixed(1)}ms  (baseline wire: 186-200ms | Chrome: 5-9ms)`);
console.log(`JHD getAttribute ×4 ×${N}: ${msAttr.toFixed(1)}ms  (sink=${sink})`);

// ③ querySelectorAll 本地走查形态（D3；legacy query 走 wire + JSON 引擎）
const t4 = process.hrtime.bigint();
for (let i = 0; i < N / 40; i++) {
  sink += target.querySelectorAll('[data-x="1"]').length;
  sink += (target.querySelector('#bench') !== null ? 1 : 0);
  sink += target.querySelectorAll('div').length;
}
const t5 = process.hrtime.bigint();
const msQuery = Number(t5 - t4) / 1e6;
console.log(`JHD querySelectorAll/mix ×(${N / 40}) : ${msQuery.toFixed(1)}ms  (sink=${sink})`);

if (msDirect >= 20) {
  console.error('REGRESSION: direct-field read exceeded RFC §8 target (<20ms)');
  process.exit(1);
}
console.log('RFC §8 direct-field target <20ms: PASS');
