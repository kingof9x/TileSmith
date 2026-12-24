// Draws tile faults (and a Fix glitch repair) with today's app and with the Rust renderer, from the same project, and
// compares them pixel by pixel.
// Usage, from tilesmith-rust/: FONTCONFIG_FILE=$PWD/tools/fonts.conf node tools/faults.js PROJECT OUTDIR T [WALL KEY REPAIR_TIME]
const {chromium} = require('playwright'), path = require('path'), fs = require('fs'), {execFileSync} = require('child_process');
(async () => {
  const proj = path.resolve(process.argv[2]), out = path.resolve(process.argv[3]); fs.mkdirSync(out, {recursive: true});
  const [t, wi, key, rt] = process.argv.slice(4), tag = `f${t}` + (rt ? `-r${rt}` : '');
  const b = await chromium.launch(), p = await b.newPage({viewport: {width: 1400, height: 900}});
  await p.goto('file://' + path.resolve(__dirname, '../../tilesmith-desktop/app/index.html')); await p.waitForTimeout(1500);
  const o = JSON.parse(fs.readFileSync(proj, 'utf8'));
  const rp = path.join(out, `${tag}.rust.png`);
  execFileSync('cargo', ['run', '-q', '--release', '-p', 'tilesmith-render', '--example', 'faults', '--', proj, rp, ...process.argv.slice(4)]);
  const r = await p.evaluate(([o, t, wi, key, rt]) => {
    applyState(o); S.play = false; reset(); sims.forEach(x => { x.done = true; x.ph = 'done' });
    fit_if(); T = +t; GLFRZ.clear();
    if (rt != null) { crewNext = 0; REP.set(walls[+wi], {q: [key], i: 0, key, t: +rt, a: 0, b: 1, sc: null}) }
    render();
    return mc.canvas.toDataURL('image/png');
  }, [o, t, wi, key, rt]);
  const wp = path.join(out, `${tag}.web.png`);
  fs.writeFileSync(wp, Buffer.from(r.split(',')[1], 'base64'));
  let d = '';
  try { execFileSync('compare', ['-metric', 'AE', '-fuzz', '10%', wp, rp, path.join(out, `${tag}.diff.png`)], {stdio: 'pipe'}) } catch (e) { d = e.stderr.toString().trim() }
  console.log(`${tag}: ${d || 0} pixels differ (fuzz 10%)`);
  await b.close();
})();
