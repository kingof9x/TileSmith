# Translated desktop manuals. make_manual.py builds the English manual; with MANUAL_LANG=es (or pt-BR, ...) it takes the
# screenshots with the app switched to that language and swaps each block of text in the finished page for its
# translation from manual-i18n/<lang>.json. A block is the inside of one paragraph, list item, table cell, heading,
# caption or text-only box ({"English HTML": "translated HTML"}, markup kept). A block with no translation stays in
# English, and the build lists those blocks in manual-i18n/missing-<lang>.json so they can be translated: the English
# text changed, or it is new. Names of buttons and menus use the app's own translations (TR in app/index.html).
# Add a language: translate every block in missing-<lang>.json into manual-i18n/<lang>.json and add it to LANGS.
import json, pathlib

HERE = pathlib.Path(__file__).resolve().parent
DIR = HERE / 'manual-i18n'
LANGS = ['es', 'pt-BR']   # translated manuals the docs build makes (TileSmith-Manual-<lang>.pdf); English is TileSmith-Manual.pdf

# finds the text blocks: leaf blocks (no block, picture or drawing inside) with at least two letters in them, leaving
# out the product names in the first column of a table with class names (first two columns: names2)
SEG_JS = r"""
const BLK='p,li,td,th,h1,h2,h3,h4,figcaption,dt,dd,caption,div,table,ul,ol,figure,section,pre',LEAF='p,li,td,th,h1,h2,h3,h4,figcaption,dt,dd,caption,div';
const segs=()=>[...document.body.querySelectorAll(LEAF)].filter(e=>!e.querySelector(BLK+',img,svg')&&!e.closest('pre,.nolang')&&!(e.tagName=='TD'&&e.cellIndex<(e.closest('table.names2')?2:e.closest('table.names')?1:0))&&/[A-Za-z]{2}/.test(e.textContent));
const key=e=>e.innerHTML.replace(/\s+/g,' ').trim();
"""
# Lookup: the exact block first; else the same block with other numbers (a version, a count) or another date, whose
# translation gets this block's numbers in the same order and {date} replaced by the date in the manual's language.
APPLY_JS = '(T)=>{' + SEG_JS + r"""const LG=document.documentElement.lang||'en';
const M='January|February|March|April|May|June|July|August|September|October|November|December',DRE=new RegExp('\\b('+M+') (\\d{1,2}), (\\d{4})\\b');
const norm=k=>k.replace(DRE,'{date}').replace(/\d+(?:[.,]\d+)*/g,'#');const nums=k=>k.replace(DRE,'').match(/\d+(?:[.,]\d+)*/g)||[];
const N=new Map();for(const k in T)N.set(norm(k),k);
const pick=k=>{let t=T[k];if(t==null){const n=N.get(norm(k));if(n==null)return null;t=T[n];const a=nums(k),b=nums(n);if(a.length!=b.length)return null;
 let i=0;t=t.replace(/\d+(?:[.,]\d+)*/g,x=>i<b.length&&x===b[i]?a[i++]:x);if(i!=b.length)return null}
 const d=DRE.exec(k);if(d)t=t.replace('{date}',new Date(d[3]+'-'+String(M.split('|').indexOf(d[1])+1).padStart(2,'0')+'-'+d[2].padStart(2,'0')+'T12:00:00').toLocaleDateString(LG,{year:'numeric',month:'long',day:'numeric'}));return t};
// names and figures (ROE CB5, 8.5 kg, 1920 × 1080) need no translation: no lower-case word of three letters or more
const words=e=>(e.textContent.match(/[a-z]{3,}/g)||[]).some(w=>!['nit','mm'].includes(w));
const miss=[],seen=new Set();let n=0;
for(const e of segs()){const k=key(e),t=pick(k);if(t!=null){e.innerHTML=t;n++}else if(words(e)&&!seen.has(k)){seen.add(k);miss.push(k)}}return {done:n,miss}}"""
LIST_JS = '()=>{' + SEG_JS + 'return [...new Set(segs().map(key))]}'

def table(lang):
    f = DIR / f'{lang}.json'
    return json.loads(f.read_text(encoding='utf-8')) if f.exists() else {}

async def translate_page(pg, lang):
    """Swaps the text blocks on the page for their translations; writes the untranslated ones to missing-<lang>.json."""
    T = table(lang)
    await pg.evaluate('l=>document.documentElement.lang=l', lang); r = await pg.evaluate(APPLY_JS, T)
    miss = DIR / f'missing-{lang}.json'
    if r['miss']: miss.write_text(json.dumps(r['miss'], ensure_ascii=False, indent=0), encoding='utf-8')
    elif miss.exists(): miss.unlink()
    print(f'{lang}: {r["done"]} blocks translated, {len(r["miss"])} still in English' + (f' (listed in {miss.name})' if r['miss'] else ''))
    return r

# the few words outside the page's text blocks (the page footer)
WORDS = {
'User Manual': {'es': 'Manual del usuario', 'pt-BR': 'Manual do usuário'},
}
def word(s, lang): return WORDS.get(s, {}).get(lang, s)
