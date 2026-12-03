# Translated manuals: the languages the app offers for 📖 Manual (MANUAL_LANGS in index.html) are the ones the docs build
# makes (LANGS in manual-src/manual_i18n.py); each has its translation table and its PDF next to the app (the desktop
# app ships them through package.json build.files); every translation keeps the same tags and links as its English
# block (the builder pastes them in as HTML). No browser needed.
import json, os, re, sys
from _paths import TS_DESK, TS_APP_FILE
sys.path.insert(0, os.path.join(os.path.dirname(__file__), '..'))
import manual_i18n
ok = True
def chk(c, msg):
    global ok
    print(('PASS ' if c else 'FAIL ') + msg); ok = ok and bool(c)

html = open(TS_APP_FILE, encoding='utf-8').read()
m = re.search(r"const MANUAL_LANGS=(\[[^\]]*\]);", html)
chk(m, 'index.html has MANUAL_LANGS')
app = json.loads(m.group(1).replace("'", '"')) if m else []
chk(app == manual_i18n.LANGS, f'MANUAL_LANGS {app} matches manual_i18n.LANGS {manual_i18n.LANGS}')
pkg = json.load(open(os.path.join(TS_DESK, 'package.json'), encoding='utf-8'))
chk('TileSmith-Manual-*.pdf' in pkg['build']['files'], 'package.json ships TileSmith-Manual-*.pdf')
tags = lambda s: sorted(re.findall(r'</?[a-z0-9]+|href="[^"]*"', s))
for L in manual_i18n.LANGS:
    chk(os.path.exists(os.path.join(TS_DESK, f'TileSmith-Manual-{L}.pdf')), f'TileSmith-Manual-{L}.pdf is next to the app')
    T = manual_i18n.table(L)
    chk(len(T) > 500, f'{L}: {len(T)} translated blocks')
    bad = [k for k, v in T.items() if tags(k) != tags(v)]
    chk(not bad, f'{L}: every translation keeps its tags and links' + (f' (not: {bad[:3]})' if bad else ''))
    chk(manual_i18n.word('User Manual', L) != 'User Manual', f'{L}: the footer word "User Manual" is translated')
print('ALL PASS' if ok else 'SOME FAILED'); sys.exit(0 if ok else 1)
