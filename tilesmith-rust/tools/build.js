// Draws the LED build at a few moments with today's app and with the Rust renderer, from the same project, and
// compares them pixel by pixel. The Rust example prints each wall's build state; today's app is set to that state.
// Usage, from tilesmith-rust/: FONTCONFIG_FILE=$PWD/tools/fonts.conf node tools/build.js PROJECT OUTDIR [times...]
const {chromium} = require('playwright'), path = require('path'), fs = require('fs'), {execFileSync} = require('child_process');
(async () => {
  const proj = path.resolve(process.argv[2]), out = path.resolve(process.argv[3]); fs.mkdirSync(out, {recursive: true});
  const times = process.argv.slice(4).map(Number); if (!times.length) times.push(1.2, 2.4, 3.0, 4.2, 9.0);
  const b = await chromium.launch(), p = await b.newPage({viewport: {width: 1400, height: 900}});
  await p.goto('file://' + path.resolve(__dirname, '../../tilesmith-desktop/app/index.html')); await p.waitForTimeout(1500);
  const o = JSON.parse(fs.readFileSync(proj, 'utf8'));
  // the Hand-drawn crew loads its 3D files the first time it is drawn: wait for both figures
  if ((o.S || {}).tstyle == 'Hand-drawn') {
    process.env.TS_INK_T = '0';
    await p.evaluate(o => { applyState(o); CX.want() }, o);
    for (let i = 0; i < 120; i++) {
      const r = await p.evaluate(() => { CX.want(); const k = CX._rk(); if (!k || !k.ok) return 'no';
        // asking for figure 1 (the woman) starts its load once figure 0 is in
        if (k.models[0].state == 'ready') try { CX.drawActor(document.createElement('canvas').getContext('2d'), {o: {}, ix: 1}, 'Hand-drawn') } catch (e) {}
        return k.models.map(m => m.state).join() });
      if (r == 'ready,ready' || /fail/.test(r)) { console.log('Hand-drawn models: ' + r); break }
      await p.waitForTimeout(500);
    }
  }
  for (const u of times) {
    const rp = path.join(out, `b${u}.rust.png`);
    const st = JSON.parse(execFileSync('cargo', ['run', '-q', '--release', '-p', 'tilesmith-render', '--example', 'canvas', '--', proj, rp, String(u)]).toString() || 'null');
    const r = await p.evaluate(([o, st]) => {
      applyState(o); T = 0; S.play = false;
      reset();
      if (st) st.forEach((x, i) => { const sm = sims[i]; if (!sm) return;
        Object.assign(sm, {ph: x.ph, t: x.t, i: x.i, inst: x.inst, m: x.m, done: x.ph == 'done', sp: x.sp ? [{i: x.sp[0], t: x.sp[1] - .03 * S.speed}] : []}) });
      else sims.forEach(x => { x.done = true; x.ph = 'done' });
      render();
      return mc.canvas.toDataURL('image/png');
    }, [o, st]);
    const wp = path.join(out, `b${u}.web.png`);
    fs.writeFileSync(wp, Buffer.from(r.split(',')[1], 'base64'));
    let d = '';
    try { execFileSync('compare', ['-metric', 'AE', '-fuzz', '10%', wp, rp, path.join(out, `b${u}.diff.png`)], {stdio: 'pipe'}) } catch (e) { d = e.stderr.toString().trim() }
    console.log(`build at ${u} s: ${d || 0} pixels differ (fuzz 10%)`);
  }
  console.log('pictures in ' + out);
  await b.close();
})();
