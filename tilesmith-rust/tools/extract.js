// Copies TileSmith's built-in tables (tile models, processors, defaults, limits, translations...) out of today's app
// (tilesmith-desktop/app/index.html) into data/*.json, so the Rust app uses exactly the same figures.
// Run from tilesmith-rust/: node tools/extract.js   (needs Playwright with Chromium)
const {chromium} = require('playwright');
const path = require('path'), fs = require('fs');
const NAMES = ['P','PROC','TSER','PWRSRC','S','LIM','WK','PAT_LIST','PATS','SHADES','PAT_RENAME','TR','LANGS','HALF','BMODES',
  'BUILDS','PVOLTS','POWC','PSYS','PWR','PTAB','PINFO','PEST','PLOAD','RATES','RED','ZCOL','CIDCOL','CIDFMT','LBLCOL','LBLLAY','LYRS',
  'HSTY','TSTY','STY','SMPTE','C709','TCYC','GEN_PAT','MOVE_PAT','PFILL','PFILLN','PFIT','WFILL','WFILLN','UN','FAM','APP_VERSION'];
(async () => {
  const page = path.resolve(__dirname, '../../tilesmith-desktop/app/index.html');
  const b = await chromium.launch(), p = await b.newPage();
  await p.goto('file://' + page); await p.waitForTimeout(1500);
  const out = path.resolve(__dirname, '../data'); fs.mkdirSync(out, {recursive: true});
  const all = {};
  for (const n of NAMES) {
    const v = await p.evaluate(n => { try { return JSON.stringify(eval(n)); } catch (e) { return null; } }, n);
    if (v == null) { console.log('skip', n); continue; }
    all[n] = JSON.parse(v);
  }
  // the defaults S as a fresh start (before any saved state); the page may have loaded state, so take S_DEF when present
  const sd = await p.evaluate(() => { try { return JSON.stringify(S_DEF); } catch (e) { return null; } });
  if (sd) all.S_DEF = JSON.parse(sd);
  const tr = all.TR; delete all.TR;
  fs.writeFileSync(path.join(out, 'tr.json'), JSON.stringify(tr) + '\n');
  fs.writeFileSync(path.join(out, 'tables.json'), JSON.stringify(all, null, 1) + '\n');
  console.log(Object.keys(all).map(k => k + ' ' + JSON.stringify(all[k]).length).join('\n'));
  await b.close();
})();
