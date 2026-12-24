// Compares the Rust Engineering data column (core/examples/info.rs) with today's app's (info()) over many designs.
// Sections not ported yet (signal path) are left out of both.
// Usage, from tilesmith-rust/: node tools/info.js [cases]
const {chromium} = require('playwright'), path = require('path'), {execFileSync} = require('child_process');
const N = +(process.argv[2] || 300);
(async () => {
  const b = await chromium.launch(), p = await b.newPage();
  await p.goto('file://' + path.resolve(__dirname, '../../tilesmith-desktop/app/index.html')); await p.waitForTimeout(1500);
  const out = await p.evaluate(N => {
    Object.values(PDT).forEach(d => d.pre = d.pre || '');
    let seed = 11; const rnd = n => { seed = (seed * 1103515245 + 12345) % 2147483648; return seed % n }, pick = a => a[rnd(a.length)];
    const models = Object.keys(P), procs = Object.keys(PROC), cases = [], web = [];
    const txt = () => {
      let o = '';
      document.querySelectorAll('#right details[data-eng]').forEach(d => {
        const k = d.dataset.eng; if (['sig'].includes(k)) return;
        o += '## ' + d.querySelector('summary').textContent + '\n';
        d.querySelectorAll('tr').forEach(tr => {
          if (tr.classList.contains('thd')) o += '# ' + tr.textContent + '\n';
          else { const td = tr.querySelectorAll('td'); o += (tr.classList.contains('warn') ? '! ' : '') + td[0].textContent + ' | ' + td[1].textContent + '\n' }
        });
      });
      document.querySelectorAll('#cov span').forEach(s => o += 'cov ' + s.textContent + '\n');
      return o;
    };
    for (let i = 0; i < N; i++) {
      const dists = [{id: 'd1', type: 'distro', name: 'Distro 1', sys: pick(Object.keys(PSYS)), soca: pick([0, 2, 4]), l2130: pick([0, 2]), l1430: pick([0, 1]), edison: pick([0, 6]), cv: pick([120, 208, 230, 240]), cb: pick([15, 20, 30])},
        {id: 'h1', type: 'house', name: 'House power', edison: 12, cv: 120, cb: pick([15, 20]), outl: pick([0, 2]), hb: pick([20, 30])}].map(dsSan).slice(0, rnd(3));
      const pr = pick(procs.concat(['None', 'None']));
      const set = {dists, derate: !!rnd(2), pf: pick([1, 0.9]), pload: pick(PLOAD), ptyp: 40, pmeas: pick([0, 80]), pvolt: 120, proc: pr, fps: pick([30, 60, 120]), bpc: pick([8, 10]),
        ull: !!rnd(2), gOn: !rnd(4), gProc: rnd(4), gTr: rnd(3), gBox: rnd(3),
        zones: [{id: 1, name: 'Stage left', c: '#0aa5c0'}, {id: 3, name: 'FOH', c: '#e08a00'}].slice(0, rnd(3)), zHide: rnd(3) ? [] : [1], zProc: pick([0, 1, 3]),
        rigOn: !!rnd(2), rparts: {}, pcab: {}, autoBal: !rnd(3), pshare: [],
        cabOn: !!rnd(2), cunit: pick(['m', 'm', 'ft']), cslack: pick([10, 0, 25]), clenD: pick(['1, 3, 5, 10, 15, 20, 30, 50', '', '5, 100', '2.5 7']), clenP: pick(['1, 3, 5, 10, 15, 25', '', '50']),
        fibLim: pick([90, 30, 295]), fibBox: pick([4, 10, 16]), fibNat: !!rnd(2), fibTr: pick(['opticalCON DUO', 'opticalCON QUAD']), fibLen: pick(['50, 100, 150, 300', '']), fibTail: pick(['1, 3, 5, 10', '']),
        lblWhat: pick(['Data and power', 'Data only', 'Power only']), lblPow: pick(['Cable and circuit labels', 'Circuit labels only', 'Cable labels only']), lblJump: !rnd(3), lblWall: pick(LBLWAL), spT: pick([0, 5, 10]), spC: pick([0, 1, 2]), rlink: !!rnd(2), bVenue: pick(['', 'Arena']), bDate: pick(['', '2026-12-24'])};
      dists.forEach(d => d.zone = pick([0, 1, 3]));
      models.slice(0, 40).forEach(m => { if (!rnd(3)) set.rparts[m] = [['Clamp', pick([1, 0.5, 2]), pick(RPER), pick([0, 0.4])], ['Safety', 1, pick(RPER), 0.2]] });
      const ws = [];
      for (let j = 0, n = 1 + rnd(3); j < n; j++) {
        const w = wallDef(), m = pick(models); Object.assign(w, {name: 'Wall ' + (j + 1), preset: m, cols: 1 + rnd(14), rows: 1 + rnd(9), ox: pick([0, 0, 200, -40, 1500]), oy: pick([0, 0, 100, 900]),
          pmode: pick(['Snake', 'Linear', 'Snake', 'None']), pcorner: pick(['Top-left', 'Bottom-right', 'Top-right']), pwdir: pick(['Horizontal', 'Vertical']), pfill: pick(PFILL), pdt: pick(Object.values(OUTK).map(x => x[1])),
          pfeed: pick(['d1', 'h1', '']), pown: !!rnd(3), pcabs: pick([0, 0, 1, 3]), plink: pick([0, 0, 5]), wmode: pick(['Snake', 'Linear', 'None']), wcorner: pick(['Top-left', 'Bottom-left']), wdir: pick(['Horizontal', 'Vertical']),
          wfill: pick(WFILL), wred: pick(RED), wpri: rnd(3), gone: rnd(3) ? [] : [[0, 0]], bmode: [].concat(pick(BMODES))[0], corner: pick(['Top-left', 'Bottom-right']), dir: pick(['Horizontal', 'Vertical']),
          zone: pick([0, 1, 3, 2]), rbw: pick([1, 2, 4]), rbkg: pick([9, 20]), rpts: pick([1, 2]), rwll: pick([250, 500, 1000]), tsec: pick(['1, 2, 3', '', '2.5, 0.5']), tkgm: pick([8, 0]), thn: pick([2, 3]), tex: pick([0.5, 0]), rgbw: pick([1, 2, 3]), rgkg: pick([14, 30]),
          cdD: pick([25, 0, 80, 150, 12.5]), cdP: pick([15, 0, 60]), cin: pick(['Bottom left', 'Bottom centre', 'Bottom right', 'Top left', 'Top centre', 'Top right']), wfib: pick(['Auto', 'Auto', 'Fibre', 'Copper'])});
        const q = P[m]; w.wmm = q[0]; w.hmm = q[1]; w.tw = q[2]; w.th = q[3]; w.pitch = q[4]; w.kg = q[5]; w.wmax = q[6]; w.dmm = q[7] || w.dmm; ws.push(w);
      }
      // receiving card files (two may share a name, to test the renaming)
      RC.clear(); const rc = {};
      if (!rnd(3)) {
        const fl = [['ab12cd34ef', 'card.rcfgx', 'Rental Co', 'rev B'], ['9f8e7d6c5b', pick(['card.rcfgx', 'Other card.rcfg']), '', '2024-03']].slice(0, 1 + rnd(2));
        fl.forEach(([id, name, vendor, revision]) => { const data = new Uint8Array(5 + rnd(40)).map(() => rnd(256)); RC.set(id, {id, name, ext: name.endsWith('x') ? 'rcfgx' : 'rcfg', size: data.length, data, models: [ws[0].preset], vendor, revision, added: '2026-01-02T03:04:05.000Z'}) });
        ws.forEach(w => w.rcfg = pick(fl.map(f => f[0]).concat([''])));
        for (const r of RC.values()) rc[r.id] = {name: r.name, ext: r.ext, vendor: r.vendor, revision: r.revision, models: r.models, added: r.added, data: b64e(r.data)};
      }
      const cw = pick([1920, 3840]), ch = pick([1080, 2160]);
      Object.assign(S, set); if (PROC[pr]) applySpec();
      set.ppx = S.ppx; set.pports = S.pports;
      walls = ws; cur = 0; CVS.length = 1; CVS[0].walls = walls; cc = 0; loadWall(0); S.cw = cw; S.ch = ch; info();
      const dn = Date.now; Date.now = () => 1000; let x = txt();
      for (const v of ['One slice per LED wall', 'One slice per tile']) { S.resSl = v; x += resolumeXML() }
      Date.now = dn;
      for (const pr of labelList()) for (const l of pr) x += ['L', l.big, l.tag, l.lines.join('/'), l.kind, l.col, !!l.fill, l.ft, l.fs, !!l.tint, !!l.wallOn, l.wall.i, l.wall.name, l.wall.col].join('|') + '\n';
      const pz = z => { for (const [d, r] of pullItems(z)) { x += 'D ' + d + '\n'; r.forEach(i => x += 'I ' + i.join('|') + '\n') } };
      pz(undefined); set.zones.forEach(z => pz(z.id)); x += 'S ' + bSub() + '\n';
      { let zf = null, fn = '', msg = ''; const zs = zipStore, dl0 = dl, t0 = toast; zipStore = f => (zf = f, 'Z'); dl = (b, n) => fn = n; toast = m => msg = m;
        try { exportConfig() } finally { zipStore = zs; dl = dl0; toast = t0 }
        x += 'C ' + fn + ' ' + (zf ? '' : msg) + '\n';
        (zf || []).forEach(f => { const d = typeof f.data == 'string' ? new TextEncoder().encode(f.data) : f.data; x += 'F ' + f.name + '\n' + (/\.(scr|rcfgx?)$/.test(f.name) ? [...d].map(b => b.toString(16).padStart(2, '0')).join('') : f.data) + '\n' }) }
      web.push(x);
      cases.push(JSON.stringify({s: set, walls: JSON.parse(JSON.stringify(ws)), cw, ch, rc}));
    }
    return {cases, web};
  }, N);
  await b.close();
  const rust = execFileSync('cargo', ['run', '-q', '--release', '-p', 'tilesmith-core', '--example', 'info'], {input: out.cases.join('\n') + '\n', maxBuffer: 1 << 28}).toString().trim().split('\n').map(l => JSON.parse(l));
  let bad = 0;
  out.web.forEach((w, i) => {
    if (w != rust[i]) {
      if (bad++ < 3) {
        const a = w.split('\n'), r = (rust[i] || '').split('\n');
        const k = a.findIndex((x, j) => x != r[j]);
        console.log('differs, case', i, 'line', k, '\n web :', a.slice(k, k + 3).join(' / '), '\n rust:', r.slice(k, k + 3).join(' / '));
      }
    }
  });
  console.log('cfg zips', out.web.join('').split('\nC tilesmith').length - 1, 'scr', out.web.join('').split('F novastar').length - 1, 'rc', out.web.join('').split('F receiving-card-files/README').length - 1);console.log('label lines', out.web.join('').split('\nL|').length - 1, 'power', out.web.join('').split('|p|').length - 1, 'phase', out.web.join('').split('PHASE').length - 1);
  console.log(`${out.web.length - bad} of ${out.web.length} cases match`);
})();
