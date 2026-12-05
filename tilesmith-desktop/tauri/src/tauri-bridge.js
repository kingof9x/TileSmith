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
  function getShared(id, s, len) {
    s.busy = true;
    var got = new Promise(function (res) { shWait.set(id, res); });
    invoke('ndi_shared', { id: id, size: len })
      .then(function (ok) { if (!ok) throw Error('no shared memory here'); return Promise.race([got, new Promise(function (_, rej) { setTimeout(function () { rej(Error('shared memory did not arrive')); }, 5000); })]); })
      .then(function (b) { s.sh = b; })
      .catch(function (e) { console.warn('NDI shared memory: ' + e + '; sending over IPC instead'); shared = false; shWait.delete(id); })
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
  window.TSM = {
    share: share,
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
