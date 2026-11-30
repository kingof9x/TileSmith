# Idle CPU: a still picture is redrawn about once a second, hovering the mouse (no button) does not redraw the wall,
# the frame loop naps when nothing happens, and a click or forced redraw still shows at once.
from _paths import TS_APP_URL
import asyncio
from playwright.async_api import async_playwright
async def main():
    ok = True
    def chk(name, cond, got):
        nonlocal ok; print('PASS' if cond else 'FAIL', name, got); ok &= bool(cond)
    async with async_playwright() as p:
        b = await p.chromium.launch(); pg = await b.new_page(viewport={'width': 1600, 'height': 900}); errs = []
        pg.on('pageerror', lambda e: errs.append(str(e)))
        await pg.goto(TS_APP_URL); await pg.evaluate("()=>localStorage.clear()"); await pg.reload(); await pg.wait_for_timeout(2500)
        await pg.evaluate("""()=>{window.__r=0;window.__f=0;const R=render;render=function(){window.__r++;return R.apply(this,arguments)};
          const F=requestAnimationFrame;window.requestAnimationFrame=cb=>{window.__f++;return F(cb)}}""")
        c = lambda: pg.evaluate("()=>{const r=[window.__r,window.__f];window.__r=0;window.__f=0;return r}")
        await c(); await pg.wait_for_timeout(4000); r, f = await c()
        chk('idle: about one redraw a second', 2 <= r <= 6, r)
        chk('idle: frame loop naps (no 60 fps animation frames)', f <= 4 * 8, f)
        px = await pg.evaluate("()=>{const r=document.querySelector('#right').getBoundingClientRect();return [r.x+20,r.y+200]}")
        await c()
        for i in range(90): await pg.mouse.move(px[0] + i % 15, px[1] + (i % 6) * 10); await pg.wait_for_timeout(33)
        r, f = await c(); chk('hovering the panel does not redraw at full rate', r <= 6, r)
        vp = await pg.evaluate("()=>{const r=vp.getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2]}")
        await pg.wait_for_timeout(1500); await c(); await pg.mouse.move(vp[0], vp[1]); await pg.mouse.down(); await pg.wait_for_timeout(150); r, f = await c(); await pg.mouse.up()
        chk('a click wakes the loop at once', r >= 3, r)
        await pg.wait_for_timeout(1500); await c(); await pg.evaluate("()=>{forceRen=true}"); await pg.wait_for_timeout(300); r, f = await c()
        chk('a forced redraw shows within 0.3 s while napping', r >= 1, r)
        await pg.evaluate("()=>{S.play=true;document.querySelector('[data-a=bldgo]').click()}"); await pg.wait_for_timeout(500); await c(); await pg.wait_for_timeout(1000); r, f = await c()
        chk('an animation still runs at full rate', r >= 40, r)
        chk('no page errors', not errs, errs)
        await b.close()
    print('ALL OK' if ok else 'FAILED')
asyncio.run(main())
