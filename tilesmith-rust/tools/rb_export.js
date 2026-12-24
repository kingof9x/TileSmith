// Exports the Hand-drawn crew's two Microsoft Rocketbox avatars (MIT licence) from today's app (tilesmith-desktop/app/crew)
// into render/assets/rocketbox.bin for the Rust version: the detailed skinned mesh of each (positions, normals, texture
// coordinates, bone weights, material groups), its node tree in the rest pose, its motion-captured walk, and its
// colour textures (JPEG). Uses three.js's own FBX loader in Chromium, so the numbers are exactly the ones today's app draws.
// Run from tilesmith-rust/: node tools/rb_export.js   (needs Playwright with Chromium)
const {chromium} = require('playwright');
const path = require('path'), fs = require('fs'), zlib = require('zlib');
(async () => {
  const crew = path.resolve(__dirname, '../../tilesmith-desktop/app/crew');
  const b = await chromium.launch(), p = await b.newPage();
  await p.setContent('<html><body></body></html>');
  for (const f of ['three.min.js', 'fflate.min.js', 'FBXLoader.js', 'rb-assets.js']) await p.addScriptTag({path: path.join(crew, f)});
  const out = await p.evaluate(async () => {
    const T3 = THREE, A = window.TSCREW;
    const RBM = [{name: 'Man', f: 'm08', walk: 'm_walk', h: 1}, {name: 'Woman', f: 'f01', walk: 'f_walk', h: .94}];
    const b64buf = d => { const b = atob(d), u = new Uint8Array(b.length); for (let i = 0; i < b.length; i++) u[i] = b.charCodeAt(i); return u.buffer };
    const texNames = new Set();
    const mg = new T3.LoadingManager();
    mg.addHandler(/\.tga$/i, {load: (u) => { const n = decodeURIComponent(u).split(/[\\/]/).pop().replace(/\.tga$/i, '').toLowerCase(); texNames.add(n); const t = new T3.Texture(); t.userData = {n}; return t }, setPath() { return this }});
    const ld = new T3.FBXLoader(mg);
    const toB64 = a => { let s = ''; const u = new Uint8Array(a.buffer, a.byteOffset, a.byteLength); for (let i = 0; i < u.length; i += 32768) s += String.fromCharCode.apply(null, u.subarray(i, i + 32768)); return btoa(s) };
    const models = [];
    for (const cfg of RBM) {
      const g = ld.parse(b64buf(A[cfg.f]), ''), wg = ld.parse(b64buf(A[cfg.walk]), '');
      g.updateMatrixWorld(true);
      let mesh = null;
      g.traverse(o => { if (o.isMesh && /hipoly/i.test(o.name)) mesh = o });
      // the node tree from g down: name, parent, local position / rotation / scale
      const nodes = [], idx = new Map();
      g.traverse(o => { idx.set(o, nodes.length); nodes.push(o) });
      const tree = nodes.map(o => ({n: o.name, p: o.parent && idx.has(o.parent) ? idx.get(o.parent) : -1, bone: !!o.isBone,
        t: o.position.toArray(), q: o.quaternion.toArray(), s: o.scale.toArray()}));
      const geo = mesh.geometry, at = geo.attributes;
      const mats = (Array.isArray(mesh.material) ? mesh.material : [mesh.material]).map(m => ({n: m.name, map: m.map && m.map.userData ? m.map.userData.n : ''}));
      const sk = mesh.skeleton;
      const clip = wg.animations[0];
      const tracks = clip.tracks.filter(k => /quaternion$/.test(k.name) || k.name == 'Bip01.position').map(k => ({n: k.name, t: toB64(new Float32Array(k.times)), v: toB64(new Float32Array(k.values))}));
      models.push({name: cfg.name, h: cfg.h, nodes: tree, mesh: idx.get(mesh), mats, groups: geo.groups,
        bones: sk.bones.map(o => idx.get(o)), inv: toB64(new Float32Array(sk.boneInverses.flatMap(m => m.elements))), bind: mesh.bindMatrix.elements,
        pos: toB64(new Float32Array(at.position.array)), nor: toB64(new Float32Array(at.normal.array)), uv: toB64(new Float32Array(at.uv.array)),
        si: toB64(new Uint16Array(at.skinIndex.array)), sw: toB64(new Float32Array(at.skinWeight.array)),
        index: geo.index ? toB64(new Uint32Array(geo.index.array)) : '', dur: clip.duration, tracks});
    }
    // the colour textures the materials use (today's app draws with these only), as the JPEG files they are
    const tex = {};
    for (const m of models) for (const x of m.mats) if (x.map && A.tex[x.map]) tex[x.map] = A.tex[x.map].split(',')[1];
    return {models, tex, used: [...texNames]};
  });
  await b.close();
  // one file: "RBX1", header length, JSON header, then the binary arrays it points to; the whole thing deflated
  const blobs = [];
  let off = 0;
  const put = b64 => { const buf = Buffer.from(b64, 'base64'); const r = [off, buf.length]; blobs.push(buf); off += buf.length; while (off % 4) { blobs.push(Buffer.alloc(1)); off++ } return r };
  for (const m of out.models) {
    for (const k of ['inv', 'pos', 'nor', 'uv', 'si', 'sw', 'index']) m[k] = m[k] ? put(m[k]) : null;
    for (const t of m.tracks) { t.t = put(t.t); t.v = put(t.v) }
  }
  const tex = {};
  for (const n of Object.keys(out.tex)) tex[n] = put(out.tex[n]);
  const head = Buffer.from(JSON.stringify({models: out.models, tex}));
  const len = Buffer.alloc(4); len.writeUInt32LE(head.length);
  const all = Buffer.concat([Buffer.from('RBX1'), len, head, ...blobs]);
  const z = zlib.deflateRawSync(all, {level: 9});
  fs.writeFileSync(path.resolve(__dirname, '../render/assets/rocketbox.bin'), z);
  console.log('textures used', out.used.join(' '), '| raw', all.length, 'deflated', z.length);
  for (const m of out.models) console.log(m.name, 'nodes', m.nodes.length, 'bones', m.bones.length, 'verts', m.pos[1] / 12, 'mats', m.mats.map(x => x.n + ':' + x.map).join(' '), 'groups', m.groups.length, 'tracks', m.tracks.length, 'dur', m.dur);
})();
