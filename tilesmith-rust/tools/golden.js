// Draws test patterns with today's app (pat in tilesmith-desktop/app/index.html) into PNG files, to compare with
// the Rust renderer pixel for pixel (tools/compare.sh). Usage: node tools/golden.js OUTDIR [pattern...]
// Fonts: run with FONTCONFIG_FILE=tools/fonts.conf so "sans-serif" is Liberation Sans, like the Rust renderer.
const {chromium} = require('playwright');
const path = require('path'), fs = require('fs');
(async () => {
  const out = path.resolve(process.argv[2] || 'golden'); fs.mkdirSync(out, {recursive: true});
  // WALL='{"pfit":"Fit inside wall"}' changes the wall's settings before drawing (the Rust example reads it too)
  const extra = JSON.parse(process.env.WALL || '{}');
  // SET='{"proc":"...","ppx":500000}' changes the global settings the same way
  const set = JSON.parse(process.env.SET || '{}');
  const b = await chromium.launch(), p = await b.newPage();
  await p.goto('file://' + path.resolve(__dirname, '../../tilesmith-desktop/app/index.html')); await p.waitForTimeout(1500);
  // the picture patterns load in the background: wait for them
  await p.evaluate(async () => { const ims = [SMPTE, ...Object.keys(PATIMG_SRC).map(patImg)];
    await Promise.all(ims.map(im => im.complete ? 0 : new Promise(r => { im.onload = r; im.onerror = r }))) });
  const pats = process.argv.slice(3).length ? process.argv.slice(3) : await p.evaluate(() => PAT_LIST);
  for (const pat of pats) {
    const url = await p.evaluate(async ([name, extra, set]) => {
      T = 0; const L = wallDef(); L.pat = name; L.shadeC = '#3f8080'; Object.assign(L, extra); Object.assign(S, set); walls.length = 0; walls.push(L); CIDF = null;
      // pictures are saved as data: URLs; the app keeps them as loaded images
      for (const k of ['patImg', 'boxImg']) if (typeof L[k] == 'string') { const im = new Image(); im.src = L[k]; await im.decode(); im.__id = k; L[k] = im }
      const w = wW(L), h = wH(L), c = document.createElement('canvas'); c.width = w; c.height = h;
      const q = c.getContext('2d'); try { window.pat(q, L, w, h) } catch (e) { return 'err:' + e.message }
      return c.toDataURL('image/png');
    }, [pat, extra, set]);
    if (url.startsWith('err:')) { console.log(pat, url); continue; }
    fs.writeFileSync(path.join(out, pat.replace(/[^A-Za-z0-9.-]+/g, '_') + '.png'), Buffer.from(url.split(',')[1], 'base64'));
  }
  await b.close();
})();
