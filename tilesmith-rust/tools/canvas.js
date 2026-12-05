// Renders whole canvases with today's app and with the Rust renderer, from the same project, and compares them pixel
// by pixel. Each case changes the global settings and lists the walls (on top of a default wall).
// Usage, from tilesmith-rust/: FONTCONFIG_FILE=$PWD/tools/fonts.conf node tools/canvas.js [OUTDIR]
const {chromium} = require('playwright'), path = require('path'), fs = require('fs'), {execFileSync} = require('child_process');
const CASES = {
  plain: {S: {}, walls: [{}]},
  labels: {S: {ids: true, addr: true, mm: true, tpos: true, bt: 4}, walls: [{cols: 5, rows: 3, pat: 'ramp'}, {ox: 0, oy: 800, cols: 4, rows: 2, preset: 'ROE Black Pearl BP2V2', pat: 'tileshade'}]},
  data: {S: {proc: 'Brompton Tessera S4', ppx: 525000, pports: 4, showData: true}, walls: [{cols: 8, rows: 5, wmode: 'Snake', pat: 'gray50'}]},
  power: {S: {dists: [{id: 'd1', type: 'distro', name: 'Distro 1', soca: 4, cv: 120, cb: 20}], showPow: true, showData: false}, walls: [{cols: 8, rows: 5, pmode: 'Snake', pat: 'black'}]},
  both: {S: {proc: 'Brompton Tessera S4', ppx: 300000, pports: 4, showData: true, dists: [{id: 'd1', type: 'distro', name: 'Distro 1', soca: 4, cv: 208, cb: 20, sys: '120/208 V 3-phase wye'}], showPow: true, pcab: {'0:1': {d: 'd1', o: 'soca', r: 1}}},
    walls: [{cols: 9, rows: 4, wmode: 'Linear', wcorner: 'Bottom-right', pmode: 'Snake', pwdir: 'Vertical', pat: 'tileshade-clean'}]},
};
(async () => {
  const out = path.resolve(process.argv[2] || fs.mkdtempSync('/tmp/canvas-')); fs.mkdirSync(out, {recursive: true});
  const b = await chromium.launch(), p = await b.newPage({viewport: {width: 1400, height: 900}});
  await p.goto('file://' + path.resolve(__dirname, '../../tilesmith-desktop/app/index.html')); await p.waitForTimeout(1500);
  for (const [name, cs] of Object.entries(CASES)) {
    const r = await p.evaluate(cs => {
      const o = stateObj(); Object.assign(o.S, cs.S);
      o.walls = cs.walls.map(x => { const w = wallDef(); const m = x.preset || w.preset, q = P[m];
        Object.assign(w, {preset: m, wmm: q[0], hmm: q[1], tw: q[2], th: q[3], pitch: q[4], kg: q[5], wmax: q[6]}, x); return w });
      o.cur = 0; applyState(o); sims.forEach(x => { x.done = true }); S.play = false; render();
      return {png: mc.canvas.toDataURL('image/png'), proj: JSON.stringify(stateObj())};
    }, cs);
    fs.writeFileSync(path.join(out, name + '.web.png'), Buffer.from(r.png.split(',')[1], 'base64'));
    fs.writeFileSync(path.join(out, name + '.tilesmith'), r.proj);
    execFileSync('cargo', ['run', '-q', '--release', '-p', 'tilesmith-render', '--example', 'canvas', '--', path.join(out, name + '.tilesmith'), path.join(out, name + '.rust.png')]);
    let d = '';
    try { execFileSync('compare', ['-metric', 'AE', '-fuzz', '10%', path.join(out, name + '.web.png'), path.join(out, name + '.rust.png'), path.join(out, name + '.diff.png')], {stdio: 'pipe'}) } catch (e) { d = e.stderr.toString().trim() }
    console.log(`${name}: ${d || 0} pixels differ (fuzz 10%)`);
  }
  console.log('pictures in ' + out);
  await b.close();
})();
