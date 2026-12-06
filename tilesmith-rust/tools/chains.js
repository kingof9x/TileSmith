// Compares the Rust autoChains() (core/examples/chains.rs) with today's app over many walls and patterns.
// Usage, from tilesmith-rust/: node tools/chains.js
const {chromium} = require('playwright'), path = require('path'), {execFileSync} = require('child_process');
(async () => {
  const cases = [];
  for (const [c, r] of [[1, 1], [3, 2], [6, 4], [7, 5], [12, 9], [20, 3], [2, 15]])
    for (const mode of ['Snake', 'Linear']) for (const corner of ['Top-left', 'Top-right', 'Bottom-left', 'Bottom-right'])
      for (const dir of ['Horizontal', 'Vertical']) for (const fill of ['Fewest ports', 'Whole rows or columns', 'One continuous path', 'Horizontal', 'Vertical'])
        for (const pw of [false, true]) for (const t of [1, 2, 3, 5, 8, 13, 40, 400]) cases.push([c, r, mode, corner, dir, fill, pw, t]);
  const b = await chromium.launch(), p = await b.newPage();
  await p.goto('file://' + path.resolve(__dirname, '../../tilesmith-desktop/app/index.html')); await p.waitForTimeout(1500);
  const web = await p.evaluate(cs => cs.map(([cols, rows, wmode, wcorner, wdir, wfill, pw, t]) => JSON.stringify(autoChains({cols, rows, wmode, wcorner, wdir, wfill, pw}, t))), cases);
  await b.close();
  const rust = execFileSync('cargo', ['run', '-q', '--release', '-p', 'tilesmith-core', '--example', 'chains'], {input: cases.map(c => JSON.stringify(c)).join('\n') + '\n', maxBuffer: 1 << 28}).toString().trim().split('\n');
  let bad = 0;
  cases.forEach((c, i) => { if (web[i] != rust[i]) { if (bad++ < 5) console.log('differs:', JSON.stringify(c), '\n web', web[i].slice(0, 200), '\n rust', (rust[i] || '').slice(0, 200)) } });
  console.log(`${cases.length - bad} of ${cases.length} cases match`);
})();
