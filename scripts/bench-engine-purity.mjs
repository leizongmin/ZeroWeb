// 引擎执行税归因：node 基线 + renderer（CDP）对照
// 用法：node bench-engine-purity.mjs node | cdp <wsUrl> [outJson]
import fs from 'node:fs';
const MODE = process.argv[2];
const wsUrl = process.argv[3];
const outPath = process.argv[4];

function benchSource() {
  return `(function () {
  var out = {};
  var payload = JSON.stringify({ items: Array.from({ length: 8000 }, (_, i) => ({ id: i, name: 'item-' + i, tags: ['a', 'b', 'c'], score: Math.sin(i), nested: { x: i * 2, y: 'y' + i } })) });
  var t = Date.now();
  for (var r = 0; r < 5; r++) JSON.parse(payload);
  out.jsonParseMs = (Date.now() - t) / 5;
  var arr = Array.from({ length: 100000 }, (_, i) => ((i * 7919) % 100000));
  t = Date.now();
  for (r = 0; r < 5; r++) { var c = arr.slice(); c.sort(function (a, b) { return a - b; }); }
  out.sortMs = (Date.now() - t) / 5;
  t = Date.now();
  var acc = '';
  for (r = 0; r < 100000; r++) acc += 'x' + r;
  out.strMs = Date.now() - t;
  var re = /([a-z]+)-(\\d+)-([a-z]+)/g;
  var str = 'abc-123-def xyz-456-uvw';
  t = Date.now();
  for (r = 0; r < 50000; r++) { re.lastIndex = 0; re.exec(str); }
  out.regexMs = Date.now() - t;
  t = Date.now();
  var objs = [];
  for (r = 0; r < 50000; r++) objs.push({ a: r, b: 's' + r, c: [r, r + 1], d: { e: r } });
  out.objMs = Date.now() - t;
  function fib(n) { return n < 2 ? n : fib(n - 1) + fib(n - 2); }
  t = Date.now();
  for (r = 0; r < 20; r++) fib(20);
  out.fibMs = (Date.now() - t) / 20 * 100;
  return JSON.stringify(out);
})()`;
}

if (MODE === 'node') {
  const src = benchSource();
  const v = eval(src);
  console.log('node baseline:', JSON.stringify(v, null, 1));
  if (outPath) fs.writeFileSync(outPath, JSON.stringify(v, null, 1), 'utf8');
  process.exit(0);
}

// CDP 模式
const ws = new WebSocket(wsUrl);
let id = 0;
const pend = new Map();
const send = (m, p = {}, sid) => new Promise(r => {
  const i = ++id;
  pend.set(i, r);
  ws.send(JSON.stringify({ id: i, method: m, params: p, sessionId: sid }));
});
ws.addEventListener('message', ev => {
  const o = JSON.parse(String(ev.data));
  if (o.id && pend.has(o.id)) { pend.get(o.id)(o); pend.delete(o.id); }
});
await new Promise(r => ws.addEventListener('open', r, { once: true }));
const tg = await send('Target.getTargets');
const page = (tg.result.targetInfos || []).find(x => x.type === 'page');
const at = await send('Target.attachToTarget', { targetId: page.targetId, flatten: true });
const sid = at.result.sessionId;
await send('Runtime.enable', {}, sid);
// 预热一次 + 正式跑
const evW = await send('Runtime.evaluate', { expression: benchSource(), returnByValue: true }, sid);
const ev = await send('Runtime.evaluate', { expression: benchSource(), returnByValue: true }, sid);
const v = JSON.parse(ev.result.result.value);
console.log('renderer (JHD flip, no-DOM):', JSON.stringify(v, null, 1));
if (outPath) fs.writeFileSync(outPath, JSON.stringify(v, null, 1), 'utf8');
