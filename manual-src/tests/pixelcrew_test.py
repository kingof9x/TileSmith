"""Pixel crew style and Wiring animation: Pixel is a Character style that draws the LED build and Fix glitch technicians
as pixel art; Wiring animation plays pixel effects over the data paths (Signal packets, Run the cable) and power runs
(Electric arc, Power up, Firecon). Checks each one draws, keeps the canvas animating and raises no page errors.
Saves canvas shots to $PIXEL_SHOTS when it is set. Prints ALL OK."""
import asyncio, os, base64
from _paths import TS_APP_URL
from playwright.async_api import async_playwright
SHOTS = os.environ.get('PIXEL_SHOTS')
ok = True
def chk(c, msg):
    global ok
    print(('PASS ' if c else 'FAIL ') + msg); ok = ok and bool(c)
async def main():
    async with async_playwright() as p:
        b = await p.chromium.launch(args=['--use-gl=angle', '--use-angle=swiftshader', '--enable-unsafe-swiftshader'], **({'executable_path': os.environ['CHROME']} if os.environ.get('CHROME') else {}))
        pg = await b.new_page(viewport={'width': 1500, 'height': 900}); errs = []
        pg.on('pageerror', lambda e: errs.append(str(e)))
        await pg.goto(TS_APP_URL); await pg.evaluate("()=>localStorage.clear()"); await pg.reload(); await pg.wait_for_timeout(800)
        ev = pg.evaluate
        async def shot(name):
            if not SHOTS: return
            os.makedirs(SHOTS, exist_ok=True); u = await ev("()=>M.toDataURL()"); open(os.path.join(SHOTS, name + '.png'), 'wb').write(base64.b64decode(u.split(',')[1]))
        # the choices are offered
        r = await ev("()=>({st:[...document.querySelector('[data-k=tstyle]').options].map(o=>o.value),d:[...document.querySelector('[data-k=wfxD]').options].map(o=>o.value),p:[...document.querySelector('[data-k=wfxP]').options].map(o=>o.value)})")
        chk('Pixel' in r['st'], 'Character style offers Pixel')
        chk(r['d'] == ['Off', 'Signal packets', 'Run the cable', 'Light pulse', 'Data snake', 'Binary stream'], f"Data cables choices {r['d']}")
        chk(r['p'] == ['Off', 'Electric arc', 'Power up', 'Firecon', 'Plasma', 'Spark shower', 'Overload'], f"Power cables choices {r['p']}")
        # a wall with data and power paths
        await ev("""()=>{S.cols=8;S.rows=4;storeWall();S.proc='NovaStar VX1000 Pro';applySpec();S.pports=2;S.wmode='Snake';S.showData=true;(S.dists.length||distAct('dadd'));S.pmode='Snake';S.pdt='Socapex (6 circuits per cable)';S.pvolt=120;S.pamps=20;S.showPow=true;storeWall();sync();eachCv(()=>{S.play=false;showAll()});forceRen=true}""")
        await pg.wait_for_timeout(300)
        r = await ev("()=>({d:procOn(),p:pdOn(),on:wfxOn(),an:animNow()})")
        chk(r['d'] and r['p'], 'processor and distro picked'); chk(not r['on'], 'wiring animation off by default')
        base = await ev("()=>{T=10;render();return M.toDataURL()}")
        for d, pw in [('Signal packets', 'Electric arc'), ('Run the cable', 'Power up'), ('Signal packets', 'Firecon'), ('Light pulse', 'Plasma'), ('Data snake', 'Spark shower'), ('Binary stream', 'Overload')]:
            await ev("([d,p])=>{S.wfxD=d;S.wfxP=p;sync()}", [d, pw])
            r = await ev("()=>({on:wfxOn(),an:animNow()})"); chk(r['on'] and r['an'], f'{d} + {pw}: the canvas keeps animating')
            f1 = await ev("()=>{T=10;render();return M.toDataURL()}"); f2 = await ev("()=>{T=10.4;render();return M.toDataURL()}")
            chk(f1 != base, f'{d} + {pw}: draws over the paths'); chk(f1 != f2, f'{d} + {pw}: moves over time')
            await ev("()=>{T=10;render()}"); await shot(f'wiring-{d}-{pw}'.replace(' ', '-'))
        # the note explains what is missing
        await ev("()=>{S.showData=false;sync()}")
        chk('Show data paths' in await ev("()=>document.getElementById('wfxStat').textContent"), 'note says to show the data paths')
        await ev("()=>{S.showData=true;S.wfxD='Off';S.wfxP='Off';sync()}")
        chk(not await ev("()=>wfxOn()"), 'Off stops the animation')
        # Pixel crew: LED build
        await ev("()=>{S.tstyle='Pixel';sync();eachCv(()=>reset());S.play=true}")
        await pg.wait_for_timeout(2500)
        r = await ev("()=>{const sm=sims[0];return{ph:sm.ph,i:sm.i}}"); print('   build', r)
        f1 = await ev("()=>{render();return M.toDataURL()}"); await shot('pixel-build')
        await ev("()=>{S.tstyle='Backlit';render()}"); f2 = await ev("()=>M.toDataURL()")
        chk(f1 != f2, 'Pixel draws differently from Backlit during the build')
        await ev("()=>{S.tstyle='Pixel';eachCv(()=>{S.play=false;showAll()})}")
        # Pixel crew: Fix glitch
        await ev("()=>{S.glPick='Random';S.glN=1;S.glType='Dead tile';glGo();glFix();sync()}")
        await pg.wait_for_timeout(300)
        chk(await ev("()=>walls.some(w=>REP.has(w))"), 'Fix glitch repair running')
        for t in [3, 6, 9]:
            await ev("(t)=>{walls.forEach(w=>{const R=REP.get(w);if(R)R.t=t});render()}", t); await shot(f'pixel-fix-{t}')
        # Pixel shading and Pixel detail: only offered for Pixel, each look draws differently, high detail stays quick
        r = await ev("()=>({o:[...document.querySelector('[data-k=pxShade]').options].map(o=>o.value),v:getComputedStyle(document.querySelector('[data-k=pxDetail]').closest('label')).display})")
        chk(r['o'] == ['Flat', 'Sculpted', 'Splat-painted'], f"Pixel shading choices {r['o']}"); chk(r['v'] != 'none', 'Pixel detail shown for Pixel')
        await ev("()=>{walls.forEach(w=>REP.delete(w));S.cols=4;S.rows=2;storeWall();sync();eachCv(()=>reset());S.play=true}"); await pg.wait_for_timeout(2500)
        await ev("()=>{S.play=false}")
        frames = {}
        for sh in ['Flat', 'Sculpted', 'Splat-painted']:
            for det in [56, 200]:
                ms = await ev("([s,d])=>{S.pxShade=s;S.pxDetail=d;sync();render();const t0=performance.now();for(let i=0;i<5;i++)render();return (performance.now()-t0)/5}", [sh, det])
                frames[(sh, det)] = await ev("()=>M.toDataURL()"); print(f'   {sh} detail {det}: {ms:.1f} ms a frame'); await shot(f'pixel-{sh}-{det}')
        chk(len(set(frames.values())) == 6, 'each shading and detail draws differently')
        await ev("()=>{S.tstyle='Classic';sync()}")
        chk(await ev("()=>getComputedStyle(document.querySelector('[data-k=pxDetail]').closest('label')).display") == 'none', 'Pixel detail hidden for Classic')
        # Wiring Detail and Depth
        await ev("()=>{S.pxShade='Flat';S.pxDetail=56;S.wfxD='Light pulse';S.wfxP='Firecon';eachCv(()=>{S.play=false;showAll()});sync()}")
        wf = {}
        for det, dp in [(1, False), (4, False), (4, True)]:
            await ev("([d,p])=>{S.wfxDet=d;S.wfxDepth=p;sync()}", [det, dp]); wf[(det, dp)] = await ev("()=>{T=10;render();return M.toDataURL()}")
            await shot(f'wiring-detail{det}{"-depth" if dp else ""}')
        chk(len(set(wf.values())) == 3, 'wiring Detail and Depth each change the drawing')
        await ev("()=>{S.wfxSize=60;sync()}"); sz = await ev("()=>{T=10;render();return M.toDataURL()}"); await shot('wiring-detail4-depth-size60')
        chk(sz != wf[(4, True)], 'wiring Size changes the drawing'); await ev("()=>{S.wfxSize=100;sync()}")
        chk(await ev("()=>{S.wfxDet=99;const e=document.querySelector('[data-k=wfxDet]');e.value=99;e.dispatchEvent(new Event('input',{bubbles:true}));return S.wfxDet}") == 6, 'wiring Detail is capped at 6')
        chk(not errs, 'no page errors ' + '; '.join(errs[:3]))
        await b.close()
    print('ALL OK' if ok else 'SOME FAILED')
asyncio.run(main())
