// Copies the shared TileSmith page (../app) into dist/ for the Tauri build and loads TileSmith's Tauri bridge
// (src/tauri-bridge.js) in front of the app's own script. app/index.html itself is never changed by this, so the
// Electron, web and mobile builds stay exactly as they are. Run by "npm run web", and by "tauri dev" / "tauri build".
const fs = require('fs'), path = require('path');
const root = path.join(__dirname, '..'), app = path.join(root, '..', 'app'), dist = path.join(root, 'dist');
if (!fs.existsSync(path.join(app, 'index.html'))) { console.error('[STOP] ../app/index.html not found. The tauri folder must stay inside tilesmith-desktop.'); process.exit(1); }
fs.rmSync(dist, { recursive: true, force: true });
fs.cpSync(app, dist, { recursive: true });
fs.copyFileSync(path.join(root, 'src', 'tauri-bridge.js'), path.join(dist, 'tauri-bridge.js'));
const f = path.join(dist, 'index.html'); let html = fs.readFileSync(f, 'utf8');
const at = html.indexOf('<script>');
if (at < 0) { console.error('[STOP] could not find the app script in index.html'); process.exit(1); }
html = html.slice(0, at) + '<script src="tauri-bridge.js"></script>\n' + html.slice(at);
fs.writeFileSync(f, html);
const v = (html.match(/<title>([^<]*)<\/title>/) || [])[1] || 'TileSmith';
console.log(`[ok] dist is ready: ${v} (${Math.round(html.length / 1024)} KB) + Tauri bridge`);
