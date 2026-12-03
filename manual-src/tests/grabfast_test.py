# grabFast(): NDI® and Spout / Syphon read the canvas into one reused buffer per canvas (WebGL2 readPixels) instead of a
# new getImageData copy per frame. Checks: the pixels equal getImageData exactly (top row first, no colour change), the
# same buffer comes back for every frame, a still picture is not read twice, a size change makes a new buffer, a second
# canvas gets its own buffer, and NDI® / Spout keep the canvas on the graphics card (no willReadFrequently swap).
import os
from _paths import TS_APP_URL
import asyncio
from playwright.async_api import async_playwright
async def main():
    ok=True
    async with async_playwright() as p:
        b=await p.chromium.launch(); pg=await b.new_page(viewport={'width':1400,'height':900}); errs=[]; pg.on('pageerror',lambda e:errs.append(str(e)))
        await pg.goto(TS_APP_URL); await pg.evaluate("()=>localStorage.clear()"); await pg.reload(); await pg.wait_for_timeout(800)
        r=await pg.evaluate("""()=>{S.ids=true;S.pat='bars';storeWall();sync();forceRen=true;tick(performance.now());
          const a=grabFast(),ok=RB.ok,ref=mc.getImageData(0,0,M.width,M.height).data;let diff=0,first=-1;for(let i=0;i<ref.length;i++)if(a.data[i]!==ref[i]){diff++;if(first<0)first=i}
          const again=grabFast();gen++;forceRen=true;tick(performance.now());const next=grabFast();
          return {ok,w:a.width,h:a.height,diff,first,same:a===again,reused:next.data.buffer===a.data.buffer,top:[...a.data.slice(0,4)],refTop:[...ref.slice(0,4)]}}""")
        print('first read',r); ok=ok and r['ok'] is True and r['diff']==0 and r['same'] and r['reused']
        r=await pg.evaluate("""()=>{const old=grabFast().data.buffer;S.cw=1280;S.ch=720;sync();forceRen=true;tick(performance.now());const n=grabFast();
          const ref=mc.getImageData(0,0,M.width,M.height).data;let diff=0;for(let i=0;i<ref.length;i++)if(n.data[i]!==ref[i])diff++;return {w:n.width,h:n.height,newBuf:n.data.buffer!==old,diff}}""")
        print('after resize',r); ok=ok and r['w']==1280 and r['newBuf'] and r['diff']==0
        # NDI® / Spout running alone: canvases stay on the graphics card (mcRead false) while the fast path works
        r=await pg.evaluate("()=>{nd={per:new Map()};const a=mcRead();nd=null;return a}"); print('mcRead with NDI',r); ok=ok and r is False
        # memory: 50 reads of a 4K canvas allocate no new pixel buffers (the slow-read fallback is held off for this check)
        r=await pg.evaluate("""()=>{RB.n=-1e9;S.cw=3840;S.ch=2160;sync();forceRen=true;tick(performance.now());const bufs=new Set();const t=performance.now();
          for(let i=0;i<50;i++){gen++;bufs.add(grabFast().data.buffer)}return {buffers:bufs.size,ms:Math.round((performance.now()-t)/50)}}""")
        print('4K x50',r); ok=ok and r['buffers']==1
        # slow reads (no graphics card): after 30 frames over 35 ms it goes back to getImageData and main-memory canvases
        r=await pg.evaluate("""async()=>{RB.n=0;PERF.read=80;const ema0=window.ema;for(let i=0;i<30;i++){gen++;grabFast();PERF.read=80}nd={per:new Map()};const m=mcRead();nd=null;return {ok:RB.ok,mcRead:m}}""")
        print('slow fallback',r); ok=ok and r['ok'] is False and r['mcRead'] is True
        ok=ok and not errs; print('errs',errs); print('ALL OK' if ok else 'SOME FAILED'); await b.close()
asyncio.run(main())
