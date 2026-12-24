// Compares the Rust power plan (core/examples/power.rs) with today's app over many walls and supplies.
// Usage, from tilesmith-rust/: node tools/power.js
const {chromium} = require('playwright'), path = require('path'), {execFileSync} = require('child_process');
(async () => {
  const b = await chromium.launch(), p = await b.newPage();
  await p.goto('file://' + path.resolve(__dirname, '../../tilesmith-desktop/app/index.html')); await p.waitForTimeout(1500);
  const out = await p.evaluate(() => {
    let seed = 7; const rnd = n => { seed = (seed * 1103515245 + 12345) % 2147483648; return seed % n }, pick = a => a[rnd(a.length)];
    const models = Object.keys(P).filter(k => PWR[k]), cases = [], web = [];
    for (let i = 0; i < 400; i++) {
      const dists = [{id: 'd1', type: 'distro', name: 'Distro 1', sys: pick(Object.keys(PSYS)), soca: pick([0, 2, 4]), l2130: pick([0, 2]), l1430: pick([0, 1]), edison: pick([0, 6]), cv: pick([120, 208, 230, 240]), cb: pick([15, 20, 30])},
        {id: 'h1', type: 'house', name: 'House power', edison: 12, cv: 120, cb: pick([15, 20])}].map(dsSan).slice(0, rnd(3));
      const set = {dists, derate: !!rnd(2), pf: pick([1, 0.9]), pload: pick(PLOAD), ptyp: 40, pmeas: pick([0, 80]), pvolt: 120, pshare: rnd(4) ? [] : [[0, [0, 0], [0, 1]]]};
      const ws = [];
      for (let j = 0, n = 1 + rnd(3); j < n; j++) {
        const w = wallDef(), m = pick(models); Object.assign(w, {preset: m, cols: 1 + rnd(14), rows: 1 + rnd(9), pmode: pick(['Snake', 'Linear', 'Snake', 'None']), pcorner: pick(['Top-left', 'Bottom-right', 'Top-right']),
          pwdir: pick(['Horizontal', 'Vertical']), pfill: pick(PFILL), pdt: pick(Object.values(OUTK).map(x => x[1])), pfeed: pick(['d1', 'h1', '']), pown: !!rnd(3), pcabs: pick([0, 0, 1, 3]), plink: pick([0, 0, 5])});
        const q = P[m]; w.wmm = q[0]; w.hmm = q[1]; w.tw = q[2]; w.th = q[3]; w.kg = q[5]; w.wmax = q[6]; ws.push(w);
      }
      Object.assign(S, set); walls = ws; cc = 0;
      const plan = powerPlan(), T = powerTotals(plan), r = x => Math.round(x * 1000);
      web.push(JSON.stringify({c: plan.flat().map(c => [c.k, c.tiles.map(e => Array.isArray(e) ? e : e.split(',').map(Number)), r(c.watts), !!c.over, cLabel(c.k), cabName(cCab(c.k)), cPhases(c.k).join('')]),
        n: T.n, cables: T.cables, spare: T.spare, watts: r(T.watts), over: T.over, ph: Object.keys(T.ph).sort().map(k => k + ':' + r(T.ph[k])).join(','), kinds: Object.keys(T.kinds).sort().map(k => k + ':' + T.kinds[k]).join(',')}));
      cases.push(JSON.stringify({s: set, walls: JSON.parse(JSON.stringify(ws))}));
    }
    return {cases, web};
  });
  await b.close();
  const rust = execFileSync('cargo', ['run', '-q', '--release', '-p', 'tilesmith-core', '--example', 'power'], {input: out.cases.join('\n') + '\n', maxBuffer: 1 << 28}).toString().trim().split('\n');
  let bad = 0;
  out.web.forEach((w, i) => { if (w != rust[i]) { if (bad++ < 3) console.log('differs:', out.cases[i].slice(0, 600), '\n web', w.slice(0, 400), '\n rust', (rust[i] || '').slice(0, 400)) } });
  console.log(`${out.web.length - bad} of ${out.web.length} cases match`);
})();
