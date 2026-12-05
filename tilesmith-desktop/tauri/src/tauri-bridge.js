// TileSmith Tauri bridge. Loaded before the app page in the Tauri build only (scripts/prepare.js puts it there); the
// Electron, web and mobile builds never see it. It gives the shared page (app/index.html) the same window.TSM interface
// the phone apps have (save a file, stream a recording to a file, open a link, keep the computer awake), backed by
// TileSmith's Rust commands (src-tauri/src/main.rs) instead of Capacitor, plus TSM.ndi for real NDI® output.
// Big data (exports, video, NDI® frames) goes to Rust as raw bytes, never as JSON or base64.
(function () {
  var T = window.__TAURI__;
  if (!T || !T.core || typeof T.core.invoke !== 'function') return;
  var invoke = T.core.invoke;
  var hdr = function (o) { var h = {}; for (var k in o) h['x-ts-' + k] = encodeURIComponent(String(o[k])); return { headers: h }; };
  var bytes = async function (data, mime) {
    var blob = data instanceof Blob ? data : new Blob([data], { type: mime || 'application/octet-stream' });
    return new Uint8Array(await blob.arrayBuffer());
  };
  // NDI® senders. The page's NDI® code calls create / send / destroy synchronously (as it does with koffi in Electron),
  // so ids are made here and the Rust calls run in the background. Only one frame per sender is on its way to Rust at a
  // time: if the last one has not arrived yet, the new one is skipped (counted in stats.skipped) instead of queueing up.
  var nid = 0, NS = new Map(), stats = { ms: 0, skipped: 0, err: '', how: '' };
  // Windows (WebView2): shared memory per NDI® source. Rust makes it and posts it to the page, which gets it in a
  // 'sharedbufferreceived' event; until it arrives that source's frames are skipped. If it fails, frames go over IPC.
  var WV = window.chrome && window.chrome.webview, shared = !!(WV && WV.addEventListener), shWait = new Map();
  if (shared) WV.addEventListener('sharedbufferreceived', function (e) {
    var a = e.additionalData || {}, w = shWait.get(a.ndi), b = e.getBuffer();
    if (w) { shWait.delete(a.ndi); w(b); }
  });
  // shared memory of `len` bytes for id (NDI®, Spout or ffmpeg): Rust makes it and posts it to the page
  function shBuf(id, len) {
    var got = new Promise(function (res) { shWait.set(id, res); });
    return invoke('ndi_shared', { id: id, size: len })
      .then(function (ok) { if (!ok) throw Error('no shared memory here'); return Promise.race([got, new Promise(function (_, rej) { setTimeout(function () { rej(Error('shared memory did not arrive')); }, 5000); })]); })
      .catch(function (e) { shWait.delete(id); throw e; });
  }
  function getShared(id, s, len) {
    s.busy = true;
    shBuf(id, len)
      .then(function (b) { s.sh = b; })
      .catch(function (e) { console.warn('shared memory: ' + e + '; sending over IPC instead'); shared = false; })
      .finally(function () { s.busy = false; });
  }
  var ndi = {
    create: function (o) {
      var id = ++nid, s = { busy: false, ready: false, dead: false };
      NS.set(id, s);
      s.p = invoke('ndi_create', { id: id, name: String(o && o.p_ndi_name || 'TileSmith-LED-Out') })
        .then(function () { s.ready = true; if (s.dead) invoke('ndi_destroy', { id: id }); })
        .catch(function (e) { stats.err = String(e); NS.delete(id); });
      return id;
    },
    send: function (id, f) {
      var s = NS.get(id);
      if (stats.err) { var e = stats.err; stats.err = ''; throw Error(e); }
      if (!s || !s.ready || s.busy) { stats.skipped++; return; }
      var t0 = performance.now(), d = f.p_data, len = f.xres * f.yres * 4;
      var done = function () { var ms = performance.now() - t0; stats.ms = stats.ms ? stats.ms * 0.9 + ms * 0.1 : ms; };
      var fail = function (e) { stats.err = String(e); };
      // Windows: write the frame into this source's shared memory and send a small message (see src-tauri/src/shm.rs)
      if (shared && f.line_stride_in_bytes === f.xres * 4) {
        if (!s.sh || s.sh.byteLength < len) { getShared(id, s, len); stats.skipped++; return; }
        s.busy = true;
        new Uint8Array(s.sh, 0, len).set(d.length === len ? d : d.subarray(0, len));
        invoke('ndi_send_shared', { id: id, w: f.xres, h: f.yres, rateN: f.frame_rate_N, rateD: f.frame_rate_D })
          .then(done, fail).finally(function () { s.busy = false; });
        stats.how = 'shared memory';
        return;
      }
      // elsewhere: the frame goes to Rust as raw bytes
      s.busy = true;
      invoke('ndi_send', new Uint8Array(d.buffer, d.byteOffset, d.byteLength),
        hdr({ id: id, w: f.xres, h: f.yres, n: f.frame_rate_N, d: f.frame_rate_D, stride: f.line_stride_in_bytes }))
        .then(done, fail).finally(function () { s.busy = false; });
      stats.how = 'IPC';
    },
    destroy: function (id) {
      var s = NS.get(id); NS.delete(id);
      if (s) { s.dead = true; if (s.ready) invoke('ndi_destroy', { id: id }).catch(function () {}); }
    },
    load: function () { return invoke('ndi_load'); },
    stats: stats
  };
  // Spout (Windows): same pattern as NDI® (sync create, frames through shared memory, one in flight per sender).
  // window.__TS_SHARE__ (set by Rust before the page loads) says whether Spout is built in and lists the graphics cards.
  var SI = window.__TS_SHARE__ || null, sid = 100000;
  var share = SI && {
    kind: SI.kind, gpus: SI.gpus || [], log: SI.log || '', gpu: '', err: '',
    // a sender named `name` on graphics card `gpu` (index into gpus, -1 = Automatic); returns its record
    create: function (name, gpu) {
      var r = { id: ++sid, ready: false, dead: false, busy: false, name: name, fail: 0 };
      invoke('spout_create', { id: r.id, name: String(name), gpu: gpu | 0 })
        .then(function (x) { r.name = x.name || name; share.gpu = x.gpu || share.gpu; r.ready = true; if (r.dead) invoke('spout_destroy', { id: r.id }); })
        .catch(function (e) { share.err = String(e); });
      return r;
    },
    // sends one RGBA frame; false = skipped (not ready yet or the last frame is still on its way)
    send: function (r, d, w, h) {
      if (share.err) { var e = share.err; share.err = ''; throw Error(e); }
      if (!shared) throw Error('Spout needs WebView2 shared memory, which this computer\'s WebView2 does not have. Update Microsoft Edge WebView2, then try again.');
      if (!r.ready || r.busy) return false;
      var len = w * h * 4;
      if (!r.sh || r.sh.byteLength < len) { getShared(r.id, r, len); return false; }
      r.busy = true;
      new Uint8Array(r.sh, 0, len).set(d.length === len ? d : d.subarray(0, len));
      invoke('spout_send_shared', { id: r.id, w: w, h: h })
        .then(function (ok) {
          if (ok) r.fail = 0;
          else if (++r.fail >= 120) share.err = 'Spout could not send frames on ' + (share.gpu || 'the graphics card') + '. Pick another card under Spout options › Graphics card, or update the graphics driver.' + (share.log ? ' Details: ' + share.log : '');
        }, function (e) { share.err = String(e); })
        .finally(function () { r.busy = false; });
      return true;
    },
    name: function (r) { return r && r.name; },
    release: function (r) { if (!r || r.dead) return; r.dead = true; if (r.ready) invoke('spout_destroy', { id: r.id }).catch(function () {}); }
  };
  // ffmpeg video export. spawn() returns an object shaped like the Node.js child process the Electron build uses
  // (stdin.write / writableLength / once('drain') / end, stderr.on('data'), on('close') / on('error'), kill), so the
  // page's export code stays the same. Frames go to Rust one at a time; frames written meanwhile are counted and
  // written as copies of the newest one (the page only writes extra frames to catch up with real time).
  var fid = 200000, FP = new Map();
  if (T.event) T.event.listen('ts-ff', function (e) {
    var m = e.payload || {}, p = FP.get(m.id);
    if (!p) return;
    if (m.err != null) p._emit(p._L.data, m.err);
    else { FP.delete(m.id); if (p._sh) invoke('shm_close', { id: m.id }).catch(function () {}); p._emit(p._L.close, m.code); }
  });
  function ffProc(exe, args) {
    var id = ++fid, busy = false, pend = null, pendN = 0, len = 0, ending = false, dead = false;
    var L = { close: [], error: [], data: [], drain: [], ierr: [] };
    var p = {
      _L: L,
      _emit: function (list, v) { list.slice().forEach(function (f) { try { f(v); } catch (e) { console.error(e); } }); },
      on: function (ev, f) { if (L[ev]) L[ev].push(f); return p; },
      kill: function () { dead = true; invoke('ff_kill', { id: id }).catch(function () {}); },
      stderr: { on: function (ev, f) { if (ev === 'data') L.data.push(f); } },
      stdin: {
        get writableLength() { return (busy ? len : 0) + pendN * len; },
        write: function (b) {
          if (dead || ending) return false;
          len = b.length;
          if (busy) { pend = b; pendN++; return false; }
          go(b, 1);
          return false;
        },
        once: function (ev, f) { if (ev === 'drain') { if (!busy) setTimeout(f); else L.drain.push(f); } },
        on: function (ev, f) { if (ev === 'error') L.ierr.push(f); },
        end: function () { ending = true; if (!busy) invoke('ff_end', { id: id }).catch(function () {}); }
      }
    };
    async function send(b, n) {
      if (shared && b.length > 1e6) {
        if (!p._sh || p._sh.byteLength < b.length) { p._sh = null; p._sh = await shBuf(id, b.length); }
        new Uint8Array(p._sh, 0, b.length).set(b);
        return invoke('ff_write_shared', { id: id, len: b.length, count: n });
      }
      return invoke('ff_write', new Uint8Array(b.buffer, b.byteOffset, b.byteLength), hdr({ id: id, count: n }));
    }
    function go(b, n) {
      busy = true;
      send(b, n).then(null, function (e) { dead = true; p._emit(L.ierr, e); }).finally(function () {
        busy = false;
        if (pend && !dead) { var nb = pend, nn = pendN; pend = null; pendN = 0; go(nb, nn); return; }
        if (ending) invoke('ff_end', { id: id }).catch(function () {});
        var d = L.drain; L.drain = []; d.forEach(function (f) { f(); });
      });
    }
    FP.set(id, p);
    invoke('ff_spawn', { id: id, exe: String(exe), args: args.map(String) })
      .catch(function (e) { FP.delete(id); dead = true; p._emit(L.error, Error(String(e))); });
    return p;
  }
  var ff = {
    find: function (enc) { return invoke('ff_find', { enc: String(enc || '') }); },
    out: function (name) { return invoke('ff_out', { name: String(name) }); },
    remove: function (path) { return invoke('ff_remove', { path: String(path) }).catch(function () {}); },
    reveal: function (path) { return invoke('ff_reveal', { path: String(path) }).catch(function () {}); },
    spawn: ffProc
  };
  // Info › Add-ons: scan, download ffmpeg, run NDI's Runtime installer; say(text) gets the progress lines
  var adSay = null;
  if (T.event) T.event.listen('ts-addon', function (e) { if (adSay) adSay(String(e.payload)); });
  var addons = {
    scan: function () { return invoke('addon_scan'); },
    getFF: function (srcs, say) { adSay = say; return invoke('addon_get_ff', { srcs: srcs }).finally(function () { adSay = null; }); },
    getNdi: function (url, say) { adSay = say; return invoke('addon_get_ndi', { url: String(url) }).finally(function () { adSay = null; }); }
  };
  // Update now: how this copy updates itself (window.__TS_UPDATE__ from Rust: mode and release file name)
  var upSay = null;
  if (T.event) T.event.listen('ts-update', function (e) { if (upSay) upSay(String(e.payload)); });
  var update = {
    mode: (window.__TS_UPDATE__ || {}).mode || '',
    asset: (window.__TS_UPDATE__ || {}).asset || '',
    install: function (plan, tag, say) { upSay = say; return invoke('update_install', { url: plan.url, digest: plan.digest || '', tag: String(tag) }); }
  };
  window.TSM = {
    share: share,
    update: update,
    addons: addons,
    ff: ff,
    platform: 'tauri',
    os: (navigator.userAgent.match(/Windows/) ? 'win32' : /Mac OS X/.test(navigator.userAgent) ? 'darwin' : 'linux'),
    // save a Blob or text to a file the person picks in the system Save dialog; resolves true when saved, false when cancelled
    saveFile: async function (data, name, mime) {
      return invoke('save_file', await bytes(data, mime), hdr({ name: name || 'tilesmith' }));
    },
    // a file written piece by piece (video recording); finish(true) asks where to save it, finish(false) deletes it
    openStream: function (name) {
      var id = invoke('stream_open', { name: String(name || 'tilesmith') }), q = id, err = null, started = false;
      return {
        append: function (blob) {
          q = q.then(async function () { var i = await id; await invoke('stream_append', await bytes(blob), hdr({ id: i })); started = true; })
            .catch(function (e) { err = err || e; });
        },
        finish: async function (keep) {
          await q; var i = await id;
          if (!keep) { await invoke('stream_finish', { id: i, keep: false }); return false; }
          if (err) throw err;
          if (!started) throw new Error('nothing was recorded');
          return invoke('stream_finish', { id: i, keep: true });
        }
      };
    },
    openUrl: function (url) { return invoke('open_url', { url: String(url) }); },
    keepAwake: function (on) { return invoke('keep_awake', { on: !!on }).catch(function () {}); },
    // displays for "Take over a display" (same shape as Electron's), and placing a just-opened output window on one
    openManual: function (lang) { return invoke('open_manual', { lang: String(lang || 'en') }).catch(function () { return false; }); },
    displays: function () { return invoke('displays'); },
    outputPlace: function (id) { return invoke('output_place', { id: String(id) }); },
    onDisplays: function (cb) { if (T.event) T.event.listen('ts-displays-changed', function () { cb(); }); },
    onMinimized: function (cb) { if (T.event) T.event.listen('ts-minimized', function (e) { cb(!!e.payload); }); },
    ndi: ndi
  };
})();
