(async()=>{const ir=require('electron').ipcRenderer,wait=ms=>new Promise(r=>setTimeout(r,ms));
 let n=0;const R=render;render=function(){n++;return R.apply(this,arguments)};
 document.querySelector('[data-a=dvdgo]').click();await wait(500);n=0;await wait(1000);const shown=n;
 ir.emit('ts-minimized',{},true);await wait(300);n=0;await wait(1500);const minimised=n;
 LOOPREC={cancel:false};const minimisedExport=outsNeed();LOOPREC=null;
 ir.emit('ts-minimized',{},false);await wait(300);n=0;await wait(1000);const back=n;
 document.querySelector('[data-a=dvdgo]').click();return{shown,minimised,minimisedExport,back}})()
