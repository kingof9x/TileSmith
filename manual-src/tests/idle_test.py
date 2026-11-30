# Idle CPU: a still picture is redrawn about once a second, hovering the mouse (no button) does not redraw the wall,
# the frame loop naps when nothing happens, and a click or forced redraw still shows at once. While something animates,
# walls, labels and paths drawn from the layer cache match drawing them directly, and the master canvases move to main
# memory only while something reads their pixels back.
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
        # layer cache: a 4K show with labels and wiring, one moving wall; the cached frame matches a directly drawn one
        r = await pg.evaluate("""()=>{S.cw=3840;S.ch=2160;S.cols=20;S.rows=10;S.ox=0;S.oy=0;S.tpos=true;S.addr=true;storeWall();
          for(let i=1;i<4;i++){addWall(false);S.cols=20;S.rows=10;S.ox=(i%2)*1920;S.oy=Math.floor(i/2)*1080;storeWall()}
          S.proc='NovaStar VX1000 Pro';applySpec();S.showData=true;distAct('dadd');S.showPow=true;storeWall();
          walls.forEach((w,i)=>w.pat=i==2?'sweep':'tileshade');loadWall(cur);sync();fit_if();return 1}""")
        await pg.wait_for_timeout(1500)
        for setup, name in (('', 'one moving wall'), ('S.dvdOn=true;', 'DVD logo on every wall')):
            r = await pg.evaluate("""(setup)=>{eval(setup);LAYGEN++;render();T+=.4;render();const kinds=[...LAYC.values()].map(e=>Object.keys(e).join('+'));
              const W=M.width,H=M.height,a=mc.getImageData(0,0,W,H).data,o=lcOn;lcOn=()=>null;render();const b=mc.getImageData(0,0,W,H).data;lcOn=o;
              let d=0,mx=0;for(let i=0;i<a.length;i++){const x=Math.abs(a[i]-b[i]);if(x){d++;if(x>mx)mx=x}}return{kinds,d:d/a.length,mx}}""", setup)
            chk('layer cache in use (' + name + ')', sum(1 for k in r['kinds'] if k) >= 3, r['kinds'])
            chk('cached frame matches a direct one (' + name + ')', (r['d'] < 0.01 or r['mx'] <= 4) and r['mx'] <= 32, r)  # rounding where see-through labels are blended
        await pg.evaluate("()=>{S.dvdOn=false;walls[2].pat='tileshade';sync()}"); await pg.wait_for_timeout(600)
        chk('cache emptied when nothing moves', await pg.evaluate("()=>{render();return LAYC.size}") == 0, '')
        # master canvas: graphics card normally, main memory only while pixels are read back (a loop video export here)
        r = await pg.evaluate("""()=>{const px=()=>Array.from(mc.getImageData(100,100,1,1).data).join(),r={gpu:!ctxRF(mc),p0:px()};
          LOOPREC={cancel:false};cvSwapCheck();r.read=ctxRF(mc)&&CVS.every(c=>ctxRF(c.mc))&&CVS[cc].M===M;r.p1=px();LOOPREC=null;cvSwapCheck();r.back=!ctxRF(mc);return r}""")
        chk('canvas moves to main memory only while read back, picture kept', r['gpu'] and r['read'] and r['back'] and r['p0'] == r['p1'], r)
        chk('no page errors', not errs, errs)
        await b.close()
    print('ALL OK' if ok else 'FAILED')
asyncio.run(main())
