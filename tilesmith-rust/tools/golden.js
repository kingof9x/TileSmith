// Draws test patterns with today's app (patRaw in tilesmith-desktop/app/index.html) into PNG files, to compare with
// the Rust renderer pixel for pixel (tools/compare.sh). Usage: node tools/golden.js OUTDIR [pattern...]
// Fonts: run with FONTCONFIG_FILE=tools/fonts.conf so "sans-serif" is Liberation Sans, like the Rust renderer.
const {chromium} = require('playwright');
const path = require('path'), fs = require('fs');
(async () => {
  const out = path.resolve(process.argv[2] || 'golden'); fs.mkdirSync(out, {recursive: true});
  const b = await chromium.launch(), p = await b.newPage();
  await p.goto('file://' + path.resolve(__dirname, '../../tilesmith-desktop/app/index.html')); await p.waitForTimeout(1500);
  const pats = process.argv.slice(3).length ? process.argv.slice(3) : await p.evaluate(() => PAT_LIST);
  for (const pat of pats) {
    const url = await p.evaluate(pat => {
      T = 0; const L = wallDef(); L.pat = pat; L.shadeC = '#3f8080';
      const w = wW(L), h = wH(L), c = document.createElement('canvas'); c.width = w; c.height = h;
      const q = c.getContext('2d'); try { patRaw(q, L, w, h) } catch (e) { return 'err:' + e.message }
      return c.toDataURL('image/png');
    }, pat);
    if (url.startsWith('err:')) { console.log(pat, url); continue; }
    fs.writeFileSync(path.join(out, pat.replace(/[^A-Za-z0-9.-]+/g, '_') + '.png'), Buffer.from(url.split(',')[1], 'base64'));
  }
  await b.close();
})();
