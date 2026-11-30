const fs=require('fs'); const src=fs.readFileSync(process.argv[2],'utf8');
const TAU=Math.PI*2; const f=new Function('TAU','brushed','hammer','wear','ticks','perim','txt','arcText','rr','rnd','lin', src+';return PEDALS;');
const n=()=>{}; const P=f(TAU,n,n,n,n,n,n,n,n,()=>.5,n);
const out=P.map(p=>{const q={}; for(const [k,v] of Object.entries(p)){ if(typeof v==='function') continue; q[k]=v;} 
 for(const L of q.leds||[]) if(L.on) L.on=L.on.toString(); return q;});
console.log(JSON.stringify(out,(k,v)=>typeof v==='function'?v.toString():v));
