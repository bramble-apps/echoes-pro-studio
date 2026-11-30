// The pedals: where each control sits and what is printed on the paint. Our own names and drawings.
// Bodies: n = 280 x 440 pt (face 26..254 x 22..422), w = 452 x 372 (face 26..426 x 20..352), r = 420 x 432 (disc r 184 at 210,212).
const CX=140, WX=226, RX=210;
const vg=(c,y0,y1,st)=>{const g=c.createLinearGradient(0,y0,0,y1);st.forEach(([o,k])=>g.addColorStop(o,k));return g;};
const silverTxt=c=>s=>vg(c,-s*.8,2,[[0,"#ffffff"],[.45,"#c9ccd2"],[.5,"#7d828b"],[.62,"#b9bdc5"],[1,"#eef0f3"]]);
function cloud(c,x,y,s){ c.beginPath(); for(const [dx,dy,r] of [[0,0,18],[20,-10,22],[44,-2,18],[62,6,13],[30,8,18]]) { c.moveTo(x+dx*s+r*s,y+dy*s); c.arc(x+dx*s,y+dy*s,r*s,0,TAU); } c.fill(); }
function metal(c,B,a=.09){ brushed(c,0,0,B.W,B.H,a,false,B.H*5); }
function palm(c,x,y,h,lean,col){ c.strokeStyle=col; c.lineCap="round"; const tx=x+lean, ty=y-h;
  for(let i=0;i<14;i++){ const t=i/13; c.lineWidth=7-3.5*t; c.beginPath(); c.moveTo(x+lean*t*t,y-h*t); c.lineTo(x+lean*(t+.08)*(t+.08),y-h*(t+.08)); c.stroke(); }
  for(let i=0;i<8;i++){ const a=-Math.PI+i/7*Math.PI+ (i%2?.12:-.08), L=h*.42, ex=tx+Math.cos(a)*L, ey=ty+Math.sin(a)*L*.55+L*.38;
    c.lineWidth=2.2; c.beginPath(); c.moveTo(tx,ty); c.quadraticCurveTo(tx+Math.cos(a)*L*.6,ty+Math.sin(a)*L*.75-6,ex,ey); c.stroke();
    c.lineWidth=1.1; for(let j=2;j<12;j++){ const t=j/12, mx=(1-t)*(1-t)*tx+2*(1-t)*t*(tx+Math.cos(a)*L*.6)+t*t*ex, my=(1-t)*(1-t)*ty+2*(1-t)*t*(ty+Math.sin(a)*L*.75-6)+t*t*ey; c.beginPath(); c.moveTo(mx,my); c.lineTo(mx+Math.cos(a)*3-2,my+9*(1-t*.5)); c.stroke(); } } }
function flame(c,x,base,w,h,sway,col){ c.fillStyle=col; c.beginPath(); c.moveTo(x-w/2,base);
  c.bezierCurveTo(x-w*.7,base-h*.35,x-w*.1+sway*.2,base-h*.5,x-w*.25+sway*.6,base-h*.72); c.quadraticCurveTo(x+sway*.7,base-h*.82,x+sway,base-h);
  c.bezierCurveTo(x+sway*.6+w*.1,base-h*.8,x+w*.55+sway*.3,base-h*.55,x+w*.2,base-h*.36); c.bezierCurveTo(x+w*.75,base-h*.3,x+w*.6,base-h*.1,x+w/2,base); c.closePath(); c.fill(); }
function scales(c,x0,y0,f){   // an engraved band of scales, winding down the side
  c.save(); c.beginPath(); for(let i=0;i<=40;i++){ const t=i/40; c.lineTo(x0+f*(20*Math.sin(t*6.6))-(15-9*t),y0+t*250); } for(let i=40;i>=0;i--){ const t=i/40; c.lineTo(x0+f*(20*Math.sin(t*6.6))+(15-9*t),y0+t*250); } c.closePath();
  c.fillStyle="rgba(255,255,255,.22)"; c.fill(); c.strokeStyle="rgba(15,18,24,.6)"; c.lineWidth=1.2; c.stroke(); c.clip(); c.lineWidth=.9;
  for(let r=0;r<44;r++) for(let q=-6;q<7;q++){ const x=x0+q*9+(r%2)*4.5, y=y0+r*6; c.strokeStyle="rgba(15,18,24,.5)"; c.beginPath(); c.arc(x,y,4.6,0,Math.PI); c.stroke(); c.strokeStyle="rgba(255,255,255,.5)"; c.beginPath(); c.arc(x,y+1,4.6,.3,Math.PI-.3); c.stroke(); }
  c.restore(); }
function tape(c,t,x,y,w,rot=0){ c.save(); c.translate(x,y); c.rotate(rot); c.fillStyle="rgba(0,0,0,.25)"; c.fillRect(-w/2+1,-7,w,17); c.fillStyle="#efe3c0"; c.fillRect(-w/2,-8.5,w,17);
  c.fillStyle="rgba(120,90,40,.12)"; for(let i=0;i<6;i++) c.fillRect(-w/2,-8.5+i*3,w,1); txt(c,t,0,4.5,{f:"Permanent Marker",s:11.5,fill:"#2a2118",max:w-6}); c.restore(); }
const N=(k,x,y,r,v,o)=>({k,x,y,r,v,...o});

const PEDALS=[
// ======================= Distortion =======================
{ id:"candy", cat:"Distortion", name:"Bonbon Fuzz", logic:"Candy Fuzz", coat:["#f08ad6","#dc62bd"], flake:.5, ink:"#fff", knob:"chickc", lf:"Parisienne", ls:22, lw:400,
  knobs:[N("drive",104,128,22,.6),N("level",176,128,22,.4)], led:{x:CX,y:76,c:"red"}, foot:{x:CX,y:374},
  art(c,p,B){ c.strokeStyle="rgba(255,255,255,.92)"; c.lineWidth=1.4; rr(c,36,32,208,380,16); c.stroke(); c.lineWidth=2.6; rr(c,56,52,168,340,10); c.stroke();
    perim(46,42,188,360,13,10.5,(x,y,a)=>{ c.save(); c.translate(x,y); c.rotate(a); c.lineWidth=1.1; c.beginPath(); c.arc(0,0,4.6,0,TAU); c.stroke(); c.beginPath(); c.arc(0,-6,2.2,0,TAU); c.arc(0,6,2.2,0,TAU); c.stroke(); c.fillStyle="#fff"; c.beginPath(); c.arc(0,0,1.3,0,TAU); c.fill(); c.restore(); });
    ticks(c,104,128,30,3,"#fff",1.6); ticks(c,176,128,30,3,"#fff",1.6);
    txt(c,"Bonbon",CX,262,{f:"Parisienne",s:56,max:150,fill:"#fff",sh:"rgba(120,20,90,.35)"}); txt(c,"Fuzz",CX,312,{f:"Parisienne",s:58,fill:"#fff",sh:"rgba(120,20,90,.35)"}); } },
{ id:"dragon", body:"w", cat:"Distortion", name:"Twin Wyvern", logic:"Double Dragon", coat:["#e9ebee","#b9bcc2"], flake:.1, ink:"#17191d", knob:"black", ls:11.5,
  knobs:[N("Drive",166,134,21,.5),N("Tone",226,134,21,.5),N("Level",286,134,21,.6),N("Input",136,222,13,.5,{lc:"#e8e8ea"}),N("Squash",186,222,13,.3,{lc:"#e8e8ea"}),N("Contour",236,222,13,.4,{lc:"#e8e8ea"}),N("Mix",286,222,13,1,{lc:"#e8e8ea"})],
  sw:[{t:"tog",k:"Bright/Fat",x:340,y:228,opts:["Bright","Fat"],i:0,ls:10,lc:"#e8e8ea"}], led:{x:70,y:64,c:"blue"}, leds:[{x:382,y:64,c:"blue",on:v=>v["Bright/Fat"]===1}], foot:{x:WX,y:304},
  art(c,p,B){ metal(c,B); c.fillStyle=lin(c,0,186,0,352,[[0,"#3b3e44"],[.5,"#1d1f23"],[1,"#33363b"]]); c.fillRect(0,186,B.W,200); c.fillStyle="rgba(255,255,255,.5)"; c.fillRect(0,185,B.W,1.2); brushed(c,0,187,B.W,170,.06);
    scales(c,62,84,1); scales(c,390,84,-1);
    txt(c,"Twin Wyvern",WX,74,{f:"Almendra",w:700,s:42,max:250,fill:"#15171b",sh:"rgba(255,255,255,.7)",shx:0,shy:1.2}); txt(c,"GRAND OVERDRIVE",WX,96,{f:"Inter",w:600,s:12,ls:2.5,fill:"#2c2f35"}); } },
{ id:"fuzzm", cat:"Distortion", name:"Fuzz Engine", logic:"Fuzz Machine", coat:["#dc2a1e","#b0130e"], flake:.25, ink:"#fff", knob:"chickb", uc:1, lw:700,
  knobs:[N("Fuzz",92,100,23,.6,{up:1}),N("Level",188,100,23,.5,{up:1}),N("Tone",140,170,23,.5)], led:{x:CX,y:62,c:"red"}, foot:{x:CX,y:374},
  art(c,p,B){ wear(c,B.W,B.H,160,"rgba(60,8,6,.5)");
    txt(c,"FUZZ",CX,286,{f:"Bungee",s:64,max:176,fill:"#120b0a",stroke:"rgba(255,170,150,.5)",sw:2}); txt(c,"ENGINE",CX,318,{f:"Bungee",s:27,ls:4,max:176,fill:"#120b0a"}); } },
{ id:"grinder", cat:"Distortion", name:"Crusher", logic:"Grinder", coat:["#c3c6ca","#8d9196"], flake:.1, ink:"#15171a", knob:"chrome", uc:1, lw:700, ls:11.5,
  knobs:[N("Grind",80,80,19,.6),N("Filter",140,80,19,.5),N("Level",200,80,19,.5)], sw:[{t:"togh",k:"Full/Scoop",x:CX,y:262,opts:["Full","Scoop"],ls:12}], led:{x:CX,y:306,c:"red"}, foot:{x:CX,y:374},
  art(c,p,B){ metal(c,B,.1); c.fillStyle=lin(c,0,22,0,140,[[0,"#f4f5f6"],[1,"#c9ccd0"]]); c.fillRect(0,0,B.W,138); brushed(c,0,0,B.W,138,.08); c.fillStyle="rgba(0,0,0,.55)"; c.fillRect(0,138,B.W,2); c.fillStyle="rgba(255,255,255,.6)"; c.fillRect(0,140,B.W,1.5);
    hammer(c,0,142,B.W,300,.05); for(const x of [80,140,200]) ticks(c,x,80,27,9,"#1b1d20",1.1);
    c.fillStyle="#d9dcdf"; rr(c,48,166,184,64,5); c.fill(); c.strokeStyle="#1b1d20"; c.lineWidth=2; c.stroke(); txt(c,"CRUSHER",CX,218,{f:"Londrina Outline",s:60,max:170,fill:"#111316"}); } },
{ id:"grit", cat:"Distortion", name:"Gravel", logic:"Grit", coat:["#2c2d30","#151516"], flake:.12, ink:"#eceded", knob:"black", uc:1, up:1, ls:11.5,
  knobs:[N("Volume",84,104,21,.5),N("Filter",196,104,21,.5),N("Distortion",140,192,21,.5)], led:{x:CX,y:86,c:"amber"}, foot:{x:CX,y:374},
  art(c,p,B){ hammer(c,0,0,B.W,B.H,.05); wear(c,B.W,B.H,260,"rgba(150,90,60,.55)"); for(const k of p.knobs) ticks(c,k.x,k.y,29,11,"#d8d8d8",1);
    c.strokeStyle="rgba(255,255,255,.25)"; c.lineWidth=1; rr(c,40,36,200,372,10); c.stroke();
    txt(c,"GRAVEL",CX,306,{f:"Saira Stencil One",s:54,max:180,fill:silverTxt(c),stroke:"#000",sw:2}); } },
{ id:"happy", body:"r", cat:"Distortion", name:"Smiley Fuzz", logic:"Happy Face Fuzz", coat:["#f6d423","#dcae0a"], flake:.2, ink:"#1a1608", knob:"chickb", uc:1, up:1, lf:"Rokkitt", lw:800, ls:17,
  knobs:[N("Fuzz",150,156,25,.55),N("Volume",270,156,25,.4)], led:{x:RX,y:70,c:"green"}, foot:{x:RX,y:258},
  art(c,p,B){ hammer(c,0,0,B.W,B.H,.035); seed=4; for(let i=0;i<150;i++){ const a=rnd()*TAU, r=176+rnd()*8; c.fillStyle="rgba(90,70,40,.5)"; c.beginPath(); c.ellipse(210+Math.cos(a)*r,212+Math.sin(a)*r,1+rnd()*3,1+rnd()*2,a,0,TAU); c.fill(); }
    arcText(c,"smiley fuzz",RX,150,186,0,{f:"Special Elite",s:34,ls:3,fill:"#1a1608",smile:1}); } },
{ id:"hidrive", cat:"Distortion", name:"Top Drive", logic:"Hi-Drive", coat:["#f4f4f1","#dedfdc"], flake:.1, ink:"#fff", knob:"chrome", uc:1, lw:700, ls:11,
  knobs:[N("Level",108,246,21,.6,{ly:36})], sw:[{t:"slide",k:"Treble/Full",x:212,y:240,opts:["Treble","Full"],nolab:1}], led:{x:CX,y:52,c:"red"}, foot:{x:CX,y:372,t:"pad"},
  art(c,p,B){ c.fillStyle="#1d3f9c"; c.beginPath(); c.arc(108,246,92,0,TAU); c.fill(); c.fillStyle="#f4f4f1"; c.beginPath(); c.arc(108,246,64,0,TAU); c.fill(); c.fillStyle="#d3202a"; c.beginPath(); c.arc(108,246,40,0,TAU); c.fill();
    c.fillStyle="#d3202a"; c.fillRect(0,0,37,B.H); c.fillRect(243,0,40,B.H); c.fillStyle="#f4f4f1"; rr(c,180,222,62,48,6); c.fill();
    txt(c,"TOP DRIVE",CX,122,{f:"Anton",s:58,max:176,fill:"#16224f"}); c.fillStyle="#16224f"; c.beginPath(); c.moveTo(CX,62); c.lineTo(CX-9,76); c.lineTo(CX+9,76); c.closePath(); c.fill();
    txt(c,"TREBLE BOOSTER",CX,144,{f:"Inter",w:800,s:13,ls:1.5,fill:"#16224f"}); txt(c,"TREBLE · FULL",212,262,{f:"Inter",w:700,s:8.5,fill:"#16224f"}); } },
{ id:"monster", body:"w", cat:"Distortion", name:"Creature Fuzz", logic:"Monster Fuzz", coat:["#2a3f9e","#17245f"], flake:0, ink:"#fff", knob:"black", ls:11.5, lstroke:"rgba(8,12,40,.9)",
  knobs:["Roar","Growl","Tone","Texture","Grain","Level"].map((k,i)=>N(k,86+i*56,204,17,[.6,.5,.5,.3,.3,.5][i])), led:{x:WX,y:44,c:"red"}, foot:{x:WX,y:300},
  art(c,p,B){ seed=5; c.lineCap="round"; for(let i=0;i<15000;i++){ const x=rnd()*B.W, y=rnd()*B.H, l=9+rnd()*15, a=Math.PI/2+(rnd()-.5)*1.3+Math.sin(x/38+y/61)*.6; c.strokeStyle=`hsl(${222+rnd()*18},${55+rnd()*25}%,${14+rnd()*rnd()*52}%)`; c.lineWidth=.8+rnd();
      c.beginPath(); c.moveTo(x,y); c.quadraticCurveTo(x+Math.cos(a)*l*.5+3,y+Math.sin(a)*l*.5,x+Math.cos(a+.5)*l,y+Math.sin(a+.5)*l); c.stroke(); }
    txt(c,"CREATURE",WX,108,{f:"Creepster",s:70,max:330,ls:3,fill:"#05060c",stroke:"rgba(150,175,255,.6)",sw:3}); txt(c,"FUZZ",WX,160,{f:"Creepster",s:60,ls:5,fill:"#05060c",stroke:"rgba(150,175,255,.6)",sw:3});
    for(const k of p.knobs){ c.fillStyle="rgba(5,8,25,.55)"; c.beginPath(); c.arc(k.x,k.y,23,0,TAU); c.fill(); } } },
{ id:"octa", cat:"Distortion", name:"Octobuzz", logic:"OctaFuzz", coat:["#a51a14","#740c09"], flake:.3, ink:"#fff", knob:"black", uc:1, up:1, lw:700,
  knobs:[N("Fuzz",92,118,21,.6),N("Level",188,118,21,.4),N("Tone",140,178,13,.3)], led:{x:CX,y:232,c:"red"}, foot:{x:CX,y:374},
  art(c,p,B){ c.fillStyle="#c2261c"; c.strokeStyle="rgba(0,0,0,.45)"; c.lineWidth=2; c.beginPath(); for(const [x,y] of [[140,40],[176,76],[236,76],[236,150],[176,214],[140,256],[104,214],[44,150],[44,76],[104,76]]) c.lineTo(x,y); c.closePath(); c.fill(); c.stroke();
    ticks(c,92,118,29,11,"#fff",1.3); ticks(c,188,118,29,11,"#fff",1.3); c.fillStyle="rgba(40,4,3,.55)"; c.fillRect(0,270,B.W,54);
    txt(c,"OCTOBUZZ",CX+12,308,{f:"Russo One",s:31,max:160,fill:"#f3f3f3",stroke:"#2a0605",sw:4});
    c.strokeStyle="#f3f3f3"; c.lineWidth=5; c.beginPath(); for(let i=0;i<8;i++){ const a=i/8*TAU+TAU/16; c.lineTo(52+Math.cos(a)*13,297+Math.sin(a)*13); } c.closePath(); c.stroke(); } },
{ id:"rawk", cat:"Distortion", name:"Kapow! Distortion", logic:"Rawk! Distortion", coat:["#f8b81c","#e3541a"], flake:.2, ink:"#fff", knob:"black", uc:1, lw:700, ls:11.5,
  knobs:[N("Crunch",88,84,21,.6),N("Level",192,84,21,.5),N("Tone",140,112,12,.55,{ly:-21})], led:{x:CX,y:54,c:"red"}, foot:{x:CX,y:372,t:"pad"},
  art(c,p,B){ c.save(); c.translate(CX,236); for(let i=0;i<28;i++){ c.rotate(TAU/28); c.fillStyle=i%2?"rgba(255,240,150,.5)":"rgba(215,60,20,.35)"; c.beginPath(); c.moveTo(0,0); c.lineTo(-22,-330); c.lineTo(22,-330); c.closePath(); c.fill(); } c.restore();
    c.fillStyle="#fbfbf4"; c.strokeStyle="#16110c"; c.lineWidth=3; c.lineJoin="miter"; c.beginPath(); seed=11; for(let i=0;i<26;i++){ const a=i/26*TAU, r=i%2?(62+rnd()*8):(92+rnd()*16); c.lineTo(CX+Math.cos(a)*r*1.12,236+Math.sin(a)*r*.82); } c.closePath(); c.fill(); c.stroke();
    c.save(); c.clip(); c.fillStyle="rgba(40,130,220,.35)"; for(let y=170;y<310;y+=7) for(let x=40;x<250;x+=7){ c.beginPath(); c.arc(x+(y/7%2)*3.5,y,Math.max(0,2.6-Math.hypot(x-CX,(y-236)*1.3)/38),0,TAU); c.fill(); } c.restore();
    txt(c,"KAPOW!",CX,246,{f:"Bangers",s:62,max:170,rot:-.12,fill:"#e0261c",stroke:"#16110c",sw:7}); txt(c,"KAPOW!",CX,246,{f:"Bangers",s:62,max:170,rot:-.12,fill:"#e0261c",stroke:"#ffd92e",sw:2.5});
    txt(c,"DISTORTION",CX+4,272,{f:"Inter",w:800,s:13,ls:1,rot:-.12,fill:"#16110c"}); } },
{ id:"tube", body:"w", cat:"Distortion", name:"Valve Scorcher", logic:"Tube Burner", coat:["#2b2b2d","#141415"], flake:.25, ink:"#fff", knob:"chrome", uc:1, ls:10.5, lw:700, lstroke:"rgba(0,0,0,.75)",
  knobs:[N("Low",106,178,17,.5),N("Mid Freq",166,178,17,.4),N("Mid Gain",226,178,17,.5),N("High",286,178,17,.5),N("Tone",346,178,17,.5),N("Bias",106,252,17,.2),N("Squash",166,252,17,.2),N("Drive",286,252,17,.4),N("Output",346,252,17,.6)],
  sw:[{t:"tog",k:"Fat",x:WX,y:124,title:"Fat",opts:["Off","On"],onoff:1,ty:30}], led:{x:WX,y:222,c:"red"}, foot:{x:WX,y:304},
  art(c,p,B){ hammer(c,0,0,B.W,B.H,.06); seed=3; const xs=[]; for(let x=20;x<440;x+=30) xs.push([x+rnd()*14,120+rnd()*150,(rnd()-.5)*50]);
    for(const [k,col] of [[1,"#c4190d"],[.78,"#ee6a12"],[.5,"#ffc933"]]) for(const [x,h,sw] of xs) flame(c,x,372,54*k+8,h*k,sw*k,col);
    txt(c,"Valve Scorcher",WX,82,{f:"Racing Sans One",s:50,max:330,fill:s=>vg(c,-s*.75,2,[[0,"#fff8e0"],[.5,"#f0c070"],[.55,"#b8641c"],[1,"#f6d9a0"]]),stroke:"#060606",sw:6}); } },
{ id:"drive", cat:"Distortion", name:"Classic Drive", logic:"Vintage Drive", coat:["#f3cf35","#e9bb1f"], flake:.5, ink:"#fffdf2", knob:"black", ls:14,
  knobs:[N("Tone",CX,84,17,.5),N("Drive",CX-60,153,25,.6),N("Level",CX+60,153,25,.55)], sw:[{t:"tog",k:"Fat",x:CX,y:205,title:"Fat",opts:["Off","On"],onoff:1,ty:34}], led:{x:CX,y:248,c:"green"}, foot:{x:CX,y:374},
  art(c,p,B){ const x=CX-29; c.fillStyle="#d4621a"; c.fillRect(x,0,58,B.H); c.fillStyle="#fff0bd"; [x-9,x+63].forEach(v=>c.fillRect(v,0,4,B.H));
    for(const [t,dx,y] of [["Classic",-6,292],["Drive",12,329]]) txt(c,t,CX+dx,y,{f:"Yellowtail",s:48,max:182,stroke:"#243a66",sw:4.5,fill:s=>vg(c,-s*.6,3,[[0,"#f4f7fb"],[.44,"#b9cdea"],[.5,"#4a70ad"],[.6,"#a9c2e6"],[1,"#e9f0fa"]])}); } },
// ======================= Modulation =======================
{ id:"flange", body:"w", cat:"Modulation", name:"Flange Works", logic:"Flange Factory", coat:["#f1f2f3","#c9cbcf"], flake:.1, ink:"#1a1c20", knob:"black", uc:1, ls:9.5, lw:700,
  knobs:[N("Rate",70,132,17,.3),N("Depth",124,132,17,.5),N("Reso",178,132,17,.4),N("Mix",232,132,17,.5),N("Wave",70,198,12,0,{s:"trim",opts:["Sine","Triangle","Square"]}),N("Symmetry",124,198,12,.5,{s:"trim"}),N("Curve",178,198,12,.5,{s:"trim"}),N("Manual",232,198,12,.2,{s:"trim"}),N("Low",70,254,12,0,{s:"trim"}),N("High",124,254,12,1,{s:"trim"})],
  led:{x:WX,y:258,c:"yellow"}, buttons:[{k:"Sync",x:392,y:300}], foot:{x:WX,y:306},
  art(c,p,B){ metal(c,B,.08); c.fillStyle=lin(c,0,90,0,250,[[0,"#ff7fb5"],[1,"#ffb199"]]); c.beginPath(); c.arc(338,196,74,0,TAU); c.fill(); c.fillStyle="#e4e5e7"; for(let i=0;i<6;i++) c.fillRect(250,206+i*12,180,3+i*1.2);
    palm(c,318,340,210,26,"#35a6e4"); palm(c,350,344,170,-14,"#2b8fd0"); palm(c,284,346,120,-10,"#5cbdf0");
    txt(c,"FLANGE",50,62,{f:"Syncopate",w:700,s:27,ls:5,al:"left",fill:"#2b6fd6"}); c.fillStyle="#ff6fa8"; c.fillRect(46,70,206,30); txt(c,"WORKS",54,94,{f:"Syncopate",w:700,s:27,ls:9,al:"left",fill:"#f6f7f8",stroke:"#2b6fd6",sw:1.5}); } },
{ id:"chorus", cat:"Modulation", name:"Hallowed Chorus", logic:"Heavenly Chorus", coat:["#b4d9f6","#8cc2ec"], flake:.12, ink:"#0f3466", knob:"cream", ls:14,
  knobs:[N("Rate",CX-62,84,23,.45),N("Depth",CX+62,84,23,.5),N("Feedback",CX-62,166,23,.3),N("Density",CX+62,166,23,.6)], sw:[{t:"tog",k:"Bright",x:CX,y:142,title:"Bright",opts:["Off","On"],onoff:1,ty:34}], led:{x:CX,y:74,c:"red"},
  buttons:[{k:"Sync",x:CX+70,y:366,ls:13}], foot:{x:CX,y:374},
  art(c,p,B){ c.save(); c.translate(CX,252); for(let i=0;i<24;i++){c.rotate(TAU/24); c.fillStyle=i%2?"rgba(255,255,255,.42)":"rgba(255,240,190,.32)"; c.beginPath(); c.moveTo(0,0); c.lineTo(-16,-300); c.lineTo(16,-300); c.closePath(); c.fill();} c.restore();
    c.fillStyle="rgba(255,255,255,.94)"; for(const [x,y,s] of [[40,302,1],[172,320,1.15],[202,208,.55],[34,208,.5]]) cloud(c,x,y,s);
    c.strokeStyle="#d9a938"; c.lineWidth=3.5; c.beginPath(); c.ellipse(CX,228,40,8,0,0,TAU); c.stroke();
    for(const [t,y] of [["HALLOWED",274],["CHORUS",310]]) txt(c,t,CX,y,{f:"Cinzel",w:900,s:33,max:178,stroke:"#f5efe2",sw:4,fill:()=>vg(c,-27,0,[[0,"#d6a53f"],[.55,"#9d6c1b"],[1,"#74500f"]])}); } },
{ id:"tripper", cat:"Modulation", name:"Phase Voyager", logic:"Phase Tripper", coat:["#bb3a74","#8a1c4e"], flake:.6, ink:"#f7c6dc", knob:"chickc", uc:1, ls:12.5,
  knobs:[N("Rate",94,102,24,.5),N("Depth",186,102,24,.6),N("Feedback",140,176,24,.3)], led:{x:CX,y:64,c:"amber"}, buttons:[{k:"Sync",x:204,y:366}], foot:{x:CX,y:374},
  art(c,p,B){ for(const k of p.knobs){ c.strokeStyle="rgba(255,190,220,.5)"; c.lineWidth=5; c.lineCap="round"; c.beginPath(); c.arc(k.x,k.y,31,Math.PI*.75,Math.PI*2.25); c.stroke(); }
    for(const [t,y,dx] of [["Phase",272,-14],["Voyager",316,6]]) txt(c,t,CX+dx,y,{f:"Shrikhand",s:46,max:186,fill:"#f8a51c",stroke:"#4a0b28",sw:6,sh:"rgba(40,0,20,.5)",shy:4}); } },
{ id:"phaze2", body:"w", cat:"Modulation", name:"Double Faze", logic:"Phaze 2", coat:["#86da2e","#5cb81c"], flake:.15, ink:"#fff", knob:"black", uc:1, ls:9.5, lw:700, lstroke:"rgba(10,40,20,.8)",
  knobs:[N("LFO 1 Rate",62,128,17,.4,{lt:"Rate",up:1}),N("LFO 1 Floor",114,128,17,.3,{lt:"Floor",up:1}),N("LFO 1 Ceiling",166,128,17,.6,{lt:"Ceiling",up:1}),N("LFO 2 Floor",286,128,17,.4,{lt:"Floor",up:1}),N("LFO 2 Ceiling",338,128,17,.7,{lt:"Ceiling",up:1}),N("LFO 2 Rate",390,128,17,.2,{lt:"Rate",up:1}),
    N("LFO 1/2 Mix",WX,160,17,.5,{lt:"Mix",up:1}),
    N("LFO 1 Order",62,226,17,.2,{lt:"Order"}),N("LFO 1 Feedback",114,226,17,.3,{lt:"Feedback"}),N("LFO 1 Tone",166,226,17,.5,{lt:"Tone"}),N("LFO 2 Tone",286,226,17,.5,{lt:"Tone"}),N("LFO 2 Feedback",338,226,17,.3,{lt:"Feedback"}),N("LFO 2 Order",390,226,17,.4,{lt:"Order"})],
  led:{x:WX,y:112,c:"red"}, buttons:[{k:"Sync",x:WX,y:216,ls:9.5}], foot:{x:WX,y:302},
  art(c,p,B){ c.fillStyle="#2277bd"; c.beginPath(); c.moveTo(0,190); for(let x=0;x<=B.W;x+=4) c.lineTo(x,186+14*Math.sin(x/34)+8*Math.sin(x/13+1)); c.lineTo(B.W,B.H); c.lineTo(0,B.H); c.closePath(); c.fill();
    for(const [x,y] of [[70,176],[380,172]]){ c.beginPath(); c.arc(x,y,13,0,TAU); c.arc(x+16,y+8,9,0,TAU); c.fill(); }
    c.save(); c.translate(WX,302); for(let i=0;i<7;i++){ c.rotate(TAU/7); c.fillStyle="#e23a1e"; c.strokeStyle="#7a1408"; c.lineWidth=1.5; c.beginPath(); c.ellipse(0,-34,15,22,0,0,TAU); c.fill(); c.stroke(); } c.fillStyle="#ffcf2e"; c.beginPath(); c.arc(0,0,28,0,TAU); c.fill(); c.restore();
    txt(c,"DOUBLE FAZE",WX,82,{f:"Modak",s:54,max:340,ls:2,fill:"#ef3c1c",stroke:"#3a1206",sw:7}); txt(c,"DOUBLE FAZE",WX,82,{f:"Modak",s:54,max:340,ls:2,fill:"#ef3c1c",stroke:"#ffd836",sw:2.5});
    txt(c,"SWEEP",140,92,{f:"Inter",w:700,s:9.5,fill:"#103a12"}); txt(c,"SWEEP",312,92,{f:"Inter",w:700,s:9.5,fill:"#103a12"});
    txt(c,"LFO 1",80,318,{f:"Modak",s:26,fill:"#c8f03a",stroke:"#0c2c50",sw:4}); txt(c,"LFO 2",372,318,{f:"Modak",s:26,fill:"#c8f03a",stroke:"#0c2c50",sw:4}); } },
{ id:"retro", cat:"Modulation", name:"Throwback Chorus", logic:"Retro Chorus", coat:["#5cbaea","#3a9ad2"], flake:.3, ink:"#1f6aa5", knob:"chickc", lw:700, ls:13,
  knobs:[N("Rate",96,102,24,.5,{ly:48}),N("Depth",184,102,24,.5,{ly:48})], led:{x:CX,y:100,c:"red"}, buttons:[{k:"Sync",x:66,y:366,lc:"#fff"}], foot:{x:CX+8,y:374},
  art(c,p,B){ c.fillStyle=lin(c,0,196,0,430,[[0,"#3f8dc0"],[1,"#2c6f9f"]]); rr(c,20,196,240,260,18); c.fill(); c.fillStyle="rgba(255,255,255,.45)"; rr(c,20,194,240,3,2); c.fill();
    for(const k of p.knobs){ ticks(c,k.x,k.y,33,11,"#fff",1.5); c.fillStyle="#f3f8fc"; rr(c,k.x-27,k.y+38,54,20,3); c.fill(); }
    txt(c,"Throwback",CX,262,{f:"Fredoka",w:700,s:40,max:186,fill:"#fff",stroke:"#1d4f7c",sw:6}); txt(c,"Chorus",CX,304,{f:"Fredoka",w:700,s:42,fill:"#fff",stroke:"#1d4f7c",sw:6}); } },
{ id:"robo", cat:"Modulation", name:"Mecha Flanger", logic:"Robo Flanger", coat:["#7e54c6","#56329a"], flake:.35, ink:"#fff", knob:"silver",
  knobs:[N("Rate",92,86,21,.3),N("Depth",188,86,21,.3),N("Feedback",92,168,21,.66),N("Manual",188,168,21,.7)], led:{x:CX,y:124,c:"red"}, buttons:[{k:"Sync",x:66,y:366}], foot:{x:CX+8,y:374},
  art(c,p,B){ c.fillStyle="rgba(30,10,70,.4)"; rr(c,20,222,240,230,16); c.fill(); c.fillStyle="rgba(255,255,255,.3)"; c.fillRect(20,221,240,1.5);
    for(const k of p.knobs){ c.strokeStyle="rgba(255,255,255,.75)"; c.lineWidth=1.5; c.beginPath(); c.arc(k.x,k.y,29,Math.PI*.75,Math.PI*2.25); c.stroke(); }
    for(const [t,y] of [["MECHA",272],["FLANGER",312]]) txt(c,t,CX,y,{f:"Orbitron",w:900,s:40,max:184,fill:"rgba(60,30,120,.6)",stroke:"#cbb6f5",sw:2.2}); } },
{ id:"roswell", body:"r", cat:"Modulation", name:"Saucer Ringer", logic:"Roswell Ringer", coat:["#d9dbde","#9da1a7"], flake:.15, ink:"#15171a", knob:"silver", uc:1, lw:700, ls:12,
  knobs:[N("Freq",150,168,21,.3),N("Fine",270,168,21,.5),N("FB",150,262,21,0),N("Mix",270,262,21,.5)], sw:[{t:"tog",k:"Lin/Exp",x:RX,y:132,opts:["Lin","Exp"],i:1}], led:{x:RX,y:214,c:"red"}, foot:{x:RX,y:342},
  art(c,p,B){ seed=2; for(let i=0;i<900;i++){ const r=rnd()*190, a0=rnd()*TAU; c.strokeStyle=rnd()>.5?`rgba(255,255,255,${.12*rnd()})`:`rgba(0,0,0,${.1*rnd()})`; c.lineWidth=.7; c.beginPath(); c.arc(RX,212,r,a0,a0+.4+rnd()*2); c.stroke(); }
    for(const [r,a] of [[178,.35],[140,.3],[136,.5]]){ c.strokeStyle=`rgba(0,0,0,${a})`; c.lineWidth=1.5; c.beginPath(); c.arc(RX,212,r,0,TAU); c.stroke(); c.strokeStyle="rgba(255,255,255,.55)"; c.beginPath(); c.arc(RX,213.5,r,0,TAU); c.stroke(); }
    c.fillStyle="rgba(40,43,48,.5)"; rr(c,RX-34,304,68,96,22); c.fill();
    arcText(c,"SAUCER RINGER",RX,212,158,0,{f:"Audiowide",s:31,ls:5,fill:"#2a2d32",sh:"rgba(255,255,255,.7)"}); } },
{ id:"roto", cat:"Modulation", name:"Whirl Phase", logic:"Roto Phase", coat:["#76c0a3","#4c987c"], flake:.15, ink:"#f1f1ec", knob:"chickc", uc:1, ls:11.5,
  knobs:[N("Rate",86,158,24,.4,{ly:42}),N("Intensity",194,158,24,.6,{ly:42})], sw:[{t:"rock",k:"Vintage/Modern",x:CX,y:252,opts:["Vintage","Modern"],side:1,ls:10.5}], led:{x:CX,y:58,c:"red"}, buttons:[{k:"Sync",x:CX,y:150,ls:10.5}], foot:{x:CX,y:372},
  art(c,p,B){ hammer(c,0,0,B.W,B.H,.06); wear(c,B.W,B.H,300,"rgba(40,60,50,.5)"); wear(c,B.W,B.H,120,"rgba(225,235,225,.6)");
    c.fillStyle=lin(c,0,40,0,300,[[0,"#1c1d1f"],[1,"#0d0d0e"]]); rr(c,42,40,196,254,14); c.fill(); c.strokeStyle="rgba(255,255,255,.22)"; c.lineWidth=1.2; rr(c,47,45,186,244,10); c.stroke(); c.beginPath(); c.moveTo(56,226); c.lineTo(224,226); c.stroke();
    for(const k of p.knobs) ticks(c,k.x,k.y,32,11,"#e8e8e2",1.2);
    txt(c,"Whirl Phase",CX,110,{f:"Kaushan Script",s:36,max:170,rot:-.05,fill:"#f4f4ee"}); } },
{ id:"spin", body:"w", cat:"Modulation", name:"Rotor Box", logic:"Spin Box", coat:["#cf6c20","#9c4712"], flake:0, ink:"#2a2118", knob:"chickb",
  knobs:[N("Cabinet",84,176,19,0,{lab:0,opts:["Wood","Proline","Single","Split Horn"]}),N("Fast Rate",150,176,19,.6,{lab:0}),N("Response",216,176,19,.5,{lab:0}),N("Drive",282,176,19,.2,{lab:0})],
  sw:[{t:"slide",k:"Bright",x:352,y:176,opts:["Off","On"],nolab:1}], led:{x:WX,y:44,c:"red"}, foot:{x:84,y:270,sc:.9},
  stomps:[{k:"Slow",x:178,y:270,sc:.9,radio:"Speed",on:1},{k:"Brake",x:272,y:270,sc:.9,radio:"Speed"},{k:"Fast",x:366,y:270,sc:.9,radio:"Speed"}],
  art(c,p,B){ seed=6; for(let i=0;i<190;i++){ const y=rnd()*B.H, ph=rnd()*9, am=1+rnd()*3; c.strokeStyle=rnd()>.3?`rgba(70,25,5,${.06+rnd()*.2})`:`rgba(255,190,110,${.05+rnd()*.12})`; c.lineWidth=.6+rnd()*1.4; c.beginPath(); for(let x=0;x<=B.W;x+=8) c.lineTo(x,y+am*Math.sin(x/70+ph)+am*Math.sin(x/23+ph*2)*.4); c.stroke(); }
    c.fillStyle="#17120e"; c.fillRect(0,0,44,B.H); c.fillRect(408,0,50,B.H); c.fillStyle="rgba(255,255,255,.18)"; c.fillRect(44,0,1.2,B.H); c.fillRect(407,0,1.2,B.H);
    for(const y of [36,52,68]){ c.fillStyle="#140d08"; rr(c,62,y,(y===36||y===52)?146:328,7,3.5); c.fill(); if(y!==68){ rr(c,244,y,146,7,3.5); c.fill(); } c.fillStyle="rgba(255,200,140,.35)"; c.fillRect(64,y+7.5,324,1); }
    c.fillStyle="#9c4712"; c.fillRect(208,30,36,34);
    txt(c,"ROTOR BOX",WX,128,{f:"Alfa Slab One",s:46,max:300,ls:3,fill:"rgba(58,22,6,.82)",sh:"rgba(255,200,140,.45)",shx:0,shy:1.5});
    tape(c,"Cabinet",84,212,56,-.02); tape(c,"Fast Rate",150,212,60,.02); tape(c,"Response",216,210,60,-.015); tape(c,"Drive",282,212,46,.02); tape(c,"Bright",352,206,50,-.02);
    tape(c,"Off/On",84,318,52,.02); tape(c,"Slow",178,318,44,-.02); tape(c,"Brake",272,318,46,.015); tape(c,"Fast",366,318,42,-.02); } },
{ id:"vibe", cat:"Modulation", name:"The Pulse", logic:"The Vibe", coat:["#2a2b2d","#19191a"], flake:.15, ink:"#f0f0f0", knob:"black", uc:1, up:1, lw:700,
  knobs:[N("Rate",88,96,22,.6),N("Depth",192,96,22,.6),N("Type",CX,170,19,0,{lab:0,opts:["V1","V2","V3","C1","C2","C3"],i:3})], led:{x:CX,y:70,c:"amber"},
  buttons:[{k:"Sync",x:196,y:356,lt:"Sync"}], foot:{x:92,y:354,t:"rock"},
  art(c,p,B){ c.fillStyle="#ea7418"; c.fillRect(0,0,42,B.H); c.fillRect(238,0,50,B.H); c.fillStyle="rgba(0,0,0,.4)"; c.fillRect(42,0,1.5,B.H); c.fillRect(236.5,0,1.5,B.H);
    c.fillStyle=lin(c,0,236,0,440,[[0,"#3c3d40"],[1,"#232325"]]); c.fillRect(43.5,236,193,200); c.fillStyle="rgba(255,255,255,.25)"; c.fillRect(43.5,235,193,1.2);
    txt(c,"TYPE",CX,132,{f:"Inter",w:700,s:12.5,fill:"#f0f0f0"}); ["V1","V2","V3","C1","C2","C3"].forEach((t,i)=>{ const a=-Math.PI*.75+i/5*Math.PI*1.5; txt(c,t,CX+Math.sin(a)*36,170-Math.cos(a)*33+4,{f:"Inter",w:600,s:10,fill:"#c9c9cb"}); });
    txt(c,"the",62,268,{f:"Righteous",s:26,al:"left",fill:"#f2f2f2"}); txt(c,"Pulse",60,312,{f:"Righteous",s:54,al:"left",max:166,fill:"#f2f2f2"});
    txt(c,"OFF   ON",92,384,{f:"Inter",w:600,s:11,fill:"#e0e0e0"}); } },
{ id:"tremolo", body:"w", cat:"Modulation", name:"Ultra Tremolo", logic:"Total Tremolo", coat:["#efece4","#d9d5cb"], flake:.1, ink:"#111", knob:"black", uc:1, ls:10.5, lw:700,
  knobs:[N("Rate",72,112,19,.3),N("Depth",140,112,19,.8),N("Wave",216,112,19,0,{opts:["Sine","Triangle","Saw Up","Saw Down","Square","Pulse","Bumps","Random","Vintage"],i:8}),N("Smooth",292,112,19,.3),N("Volume",368,112,19,.6)],
  led:{x:WX,y:252,c:"red"}, buttons:[{k:"Sync",x:72,y:64,up:1,ls:10}], foot:{x:WX,y:292,sc:.86},
  stomps:[{k:"1/2 Speed",x:70,y:292,sc:.86,lab:1,lc:"#fff"},{k:"2x Speed",x:148,y:292,sc:.86,lab:1,lc:"#fff"},{k:"Speed Up",x:304,y:292,sc:.86,lab:1,lc:"#fff"},{k:"Slow Down",x:382,y:292,sc:.86,lab:1,lc:"#fff"}],
  art(c,p,B){ c.fillStyle="#d8251c"; c.beginPath(); c.arc(96,210,112,0,TAU); c.fill(); c.fillStyle="#efece4"; c.beginPath(); c.arc(74,196,30,0,TAU); c.fill();
    c.fillStyle="#d8251c"; c.beginPath(); c.moveTo(230,236); c.lineTo(440,90); c.lineTo(440,236); c.closePath(); c.fill();
    c.save(); c.translate(330,58); c.rotate(-.42); c.fillStyle="#141414"; c.fillRect(-70,-16,150,10); c.fillStyle="#d8251c"; c.fillRect(-50,0,150,8); c.fillStyle="#141414"; c.fillRect(-90,14,120,5); c.restore();
    c.fillStyle="#131313"; c.fillRect(0,236,B.W,140); c.fillStyle="#d8251c"; c.beginPath(); c.moveTo(0,236); c.lineTo(120,236); c.lineTo(0,300); c.closePath(); c.fill();
    c.fillStyle="rgba(239,236,228,.9)"; c.fillRect(26,136,400,20);
    txt(c,"Ultra Tremolo",WX,214,{f:"Limelight",s:56,max:372,fill:"#101010",stroke:"rgba(239,236,228,.9)",sw:5});
    c.fillStyle="#fff"; c.font='700 10px "Inter"'; c.textAlign="center"; c.fillText("ON/OFF",WX,292+38.4+7.5); } },
{ id:"tremotone", cat:"Modulation", name:"Quiver-Tone", logic:"Trem-O-Tone", coat:["#b7b9bb","#86888b"], flake:.15, ink:"#f4ead2", knob:"chickc", uc:1, ls:11.5,
  knobs:[N("Rate",98,112,24,.5,{ly:44}),N("Depth",182,112,24,.6,{ly:44}),N("Level",CX,176,13,.5,{s:"black"})], led:{x:CX,y:64,c:"red"}, buttons:[{k:"Sync",x:200,y:366,lc:"#f4ead2"}], foot:{x:CX-8,y:374},
  screws:[[56,54],[224,54],[56,280],[224,280]],
  art(c,p,B){ hammer(c,0,0,B.W,B.H,.09);
    c.fillStyle="#6a4a2a"; c.fillRect(34,298,212,130); for(let y=298;y<430;y+=4) for(let x=34;x<246;x+=4){ c.fillStyle=((x+y)/4)%2?"rgba(230,200,150,.28)":"rgba(30,15,5,.3)"; c.fillRect(x,y,3,3); } c.fillStyle="rgba(0,0,0,.5)"; c.fillRect(34,296,212,2);
    c.fillStyle=lin(c,0,40,0,292,[[0,"#c02a24"],[1,"#96171a"]]); rr(c,44,42,192,250,8); c.fill(); c.strokeStyle="rgba(0,0,0,.45)"; c.lineWidth=1.5; c.stroke(); c.strokeStyle="#f4ead2"; c.lineWidth=1.3; rr(c,68,50,144,234,6); c.stroke();
    for(const k of p.knobs.slice(0,2)) ticks(c,k.x,k.y,32,11,"#f4ead2",1.2);
    txt(c,"Quiver-Tone",CX,254,{f:"Playball",s:36,max:138,fill:"#f8efd8",sh:"rgba(60,0,0,.5)"}); } },
// ======================= Delay =======================
{ id:"echo", cat:"Delay", name:"Moody Echo", logic:"Blue Echo", coat:["#2c4be0","#1c33b8"], flake:.45, ink:"#eef2ff", knob:"cream", ls:14,
  knobs:[N("Time",CX-67,92,24,.4),N("Repeats",CX+1,92,24,.5),N("Mix",CX+69,92,24,.35)], sw:[{t:"slide",k:"Tone Cut",x:CX+36,y:204,title:"TONE CUT",opts:["HI","LO","OFF"],i:2,ls:12.5}], led:{x:CX-38,y:204,c:"red"},
  buttons:[{k:"Mute",x:CX-70,y:366,ls:13},{k:"Sync",x:CX+70,y:366,ls:13}], foot:{x:CX,y:374},
  art(c,p,B){ c.lineWidth=7; for(const [r,a] of [[46,.55],[66,.42],[86,.3],[106,.2]]){ c.strokeStyle=`rgba(64,170,255,${a})`; c.beginPath(); c.ellipse(CX+4,296,r*1.1,r*.62,-.12,0,TAU); c.stroke(); }
    for(const [t,dx,y] of [["Moody",-10,284],["Echo",14,326]]) txt(c,t,CX+dx,y,{f:"Baloo 2",w:800,s:50,max:164,stroke:"#0c1f66",sw:6,fill:"#eef1f6"}); } },
{ id:"spring", cat:"Delay", name:"Coil Box", logic:"Spring Box", coat:["#c9ccd0","#8f9398"], flake:.1, ink:"#f2f2f2", knob:"chrome", uc:1, lw:700, ls:11.5,
  knobs:[N("Time",96,128,20,.5,{opts:["Short","Medium","Long"],i:1}),N("Tone",184,128,20,.55),N("Style",96,214,20,0,{opts:["Boutique","Simple","Vintage","Bright","Resonant"]}),N("Mix",184,214,20,.35)], led:{x:CX,y:112,c:"red"}, foot:{x:CX,y:374},
  art(c,p,B){ metal(c,B,.1); c.fillStyle=lin(c,0,22,0,84,[[0,"#4a4d52"],[1,"#2e3034"]]); c.fillRect(0,0,B.W,84);
    for(let y=292;y<430;y+=22){ c.fillStyle="rgba(0,0,0,.4)"; c.fillRect(0,y,B.W,2); c.fillStyle="rgba(255,255,255,.65)"; c.fillRect(0,y+2,B.W,1.5); c.fillStyle=lin(c,0,y+3,0,y+22,[[0,"rgba(255,255,255,.18)"],[1,"rgba(0,0,0,.14)"]]); c.fillRect(0,y+3,B.W,19); }
    c.fillStyle="#0c0c0d"; rr(c,46,84,188,190,12); c.fill(); c.strokeStyle="#dfe1e4"; c.lineWidth=2.5; c.stroke();
    c.save(); rr(c,49,87,182,184,10); c.clip(); for(let i=0;i<9;i++){ const y=150+i*7.5; c.strokeStyle=lin(c,46,0,234,0,[[0,"#55585d"],[.3,"#e6e8eb"],[.6,"#8b8f95"],[1,"#d4d6da"]]); c.lineWidth=2.6; c.beginPath(); for(let x=46;x<=234;x+=3) c.lineTo(x,y+4*Math.sin(x/9+i*.9)); c.stroke(); } c.restore();
    txt(c,"COIL BOX",CX,70,{f:"Fjalla One",s:42,ls:3,max:180,fill:silverTxt(c)}); } },
{ id:"tiedye", cat:"Delay", name:"Kaleido Delay", logic:"Tie Dye Delay", coat:["#3a7fe0","#2a56c0"], flake:.1, ink:"#fff", knob:"cream", uc:1, lw:700, ls:11, lstroke:"rgba(20,20,70,.85)",
  knobs:[N("Time",80,88,22,.3),N("Feedback",200,88,22,.35),N("Tone",80,178,22,.6),N("Mix",200,178,22,.4)], sw:[{t:"tog",k:"Bright/Dark",x:CX,y:156,opts:["Bright","Dark"],i:1,ls:9.5}], led:{x:CX,y:74,c:"red"},
  buttons:[{k:"Listen",x:66,y:366},{k:"Sync",x:214,y:366,on:1}], foot:{x:CX,y:374},
  art(c,p,B){ const cols=["#ffe23a","#ff8a1c","#e8262c","#d02c9c","#6a35c8","#2a66dc","#22b8d8","#3cc45a","#ffe23a"]; c.save(); c.filter="blur(2.5px)";
    for(let r=330;r>0;r-=5){ const g=c.createConicGradient(r*.045+Math.sin(r/17)*.25,CX,236); cols.forEach((k,i)=>g.addColorStop(i/8,k)); c.fillStyle=g; c.beginPath(); c.arc(CX,236,r,0,TAU); c.fill(); } c.restore();
    seed=8; for(let i=0;i<70;i++){ const a=rnd()*TAU, r0=rnd()*120, r1=r0+30+rnd()*120; c.strokeStyle=`rgba(255,255,255,${.05+rnd()*.12})`; c.lineWidth=1+rnd()*3; c.beginPath(); c.moveTo(CX+Math.cos(a)*r0,236+Math.sin(a)*r0); c.lineTo(CX+Math.cos(a+.2)*r1,236+Math.sin(a+.2)*r1); c.stroke(); }
    for(const [t,y,s] of [["KALEIDO",276,40],["DELAY",316,40]]) txt(c,t,CX,y,{f:"Chango",s,max:180,fill:"#fff",stroke:"#1a1a66",sw:7}); } },
{ id:"trutape", body:"w", cat:"Delay", name:"True-Reel Delay", logic:"Tru-Tape Delay", coat:["#d3d5d8","#9da0a5"], flake:.1, ink:"#f0f0f0", knob:"chickc", uc:1, ls:10.5, lw:700,
  knobs:[N("Lo Cut",192,86,19,.2),N("Hi Cut",252,86,19,.4),N("Dirt",312,86,19,.8),N("Flutter",372,86,19,.8),N("Time",250,262,20,.3),N("Feedback",312,262,20,.68),N("Mix",374,262,20,.2)],
  sw:[{t:"rock",k:"Norm/Reverse",x:86,y:82,opts:["Norm","Reverse"],ls:9.5}], led:{x:86,y:226,c:"red"}, buttons:[{k:"Sync",x:186,y:254,on:1}], foot:{x:86,y:288},
  art(c,p,B){ metal(c,B,.1); const gr=lin(c,0,36,0,340,[[0,"#7cc437"],[1,"#5a9a22"]]);
    for(const [y,h] of [[36,104],[198,138]]){ c.fillStyle="#1a1b1d"; rr(c,40,y,92,h,6); c.fill(); c.fillStyle=gr; rr(c,44,y+4,84,h-8,4); c.fill(); }
    c.fillStyle=lin(c,0,36,0,336,[[0,"#232426"],[1,"#101011"]]); rr(c,146,36,270,300,10); c.fill(); c.strokeStyle="rgba(255,255,255,.3)"; c.lineWidth=1.2; c.stroke();
    c.fillStyle="#1a3a08"; c.font='700 9.5px "Inter"';
    txt(c,"TRUE-REEL",86,178,{f:"Black Ops One",s:17,max:86,fill:"#2a2c30",sh:"rgba(255,255,255,.7)",shx:0,shy:1}); txt(c,"DELAY",300,196,{f:"Big Shoulders Display",w:800,s:66,ls:6,fill:silverTxt(c)}); } },
// ======================= Filter =======================
{ id:"funk", cat:"Filter", name:"Auto-Groove", logic:"Auto-Funk", coat:["#f26d2c","#e2551c"], flake:.25, ink:"#17110d", knob:"silver", lw:600, ls:12.5,
  knobs:[N("Sensitivity",88,96,22,.6),N("Cutoff",192,96,22,.3)], sw:[{t:"slide",k:"BP/LP",x:86,y:176,opts:["BP","LP"]},{t:"slide",k:"Hi/Lo",x:194,y:176,opts:["HI","LO"]},{t:"slide",k:"Up/Down",x:CX,y:216,opts:["UP","DOWN"]}], led:{x:CX,y:84,c:"red"}, foot:{x:CX,y:374},
  art(c,p,B){ c.fillStyle="rgba(150,40,10,.5)"; c.fillRect(0,252,B.W,200); c.fillStyle="rgba(0,0,0,.35)"; c.fillRect(0,251,B.W,1.5);
    c.strokeStyle="#1c120c"; c.lineWidth=1.6; rr(c,38,34,204,376,14); c.stroke(); for(const k of p.knobs) ticks(c,k.x,k.y,31,11,"#17110d",1.3);
    for(const [t,y,dx] of [["AUTO-",292,-8],["GROOVE",326,6]]) txt(c,t,CX+dx,y,{f:"Bungee Shade",s:34,max:176,skew:-.22,fill:"#1a100b"}); } },
{ id:"cwah", cat:"Filter", name:"Vintage Wah", logic:"Classic Wah", coat:["#2a2a2c","#131314"], flake:.1, ink:"#ddd", knob:"black",
  treadle:{k:"Pedal",x:104,y:216,s:"k",text:"WAH"}, ledbar:{k:"Pedal",x:212,y:76,dy:22,n:10}, led:{x:212,y:316,c:"red"}, foot:{x:208,y:374,sc:.82},
  art(c,p,B){ hammer(c,0,0,B.W,B.H,.09); c.fillStyle="rgba(0,0,0,.45)"; rr(c,46,52,118,336,10); c.fill(); c.fillStyle="rgba(0,0,0,.35)"; rr(c,196,60,32,232,8); c.fill(); } },
{ id:"mwah", cat:"Filter", name:"Future Wah", logic:"Modern Wah", coat:["#27395a","#18233b"], flake:.3, ink:"#c9d3e6", knob:"black", up:1, ls:12,
  knobs:[N("Q",212,74,13,.5,{s:"trim"}),N("Mode",212,138,13,0,{s:"trim",opts:["Retro Wah","Modern Wah","Opto Wah 1","Opto Wah 2","Volume"],i:1})],
  treadle:{k:"Pedal",x:104,y:216,s:"s",text:"WAH"}, ledbar:{k:"Pedal",x:212,y:172,dy:22,n:6}, led:{x:212,y:316,c:"red"}, foot:{x:208,y:374,sc:.82},
  art(c,p,B){ hammer(c,0,0,B.W,B.H,.05); c.fillStyle="rgba(0,0,0,.4)"; rr(c,46,52,118,336,10); c.fill(); c.fillStyle="rgba(0,0,0,.3)"; rr(c,196,158,32,144,8); c.fill(); } },
{ id:"geq", cat:"Filter", name:"Seven Band EQ", logic:"Graphic EQ", coat:["#cdd0d4","#93979c"], flake:.1, ink:"#eee", knob:"black",
  faders:["100 Hz","200 Hz","400 Hz","800 Hz","1.6 kHz","3.2 kHz","6.4 kHz"].map((k,i)=>({k,x:60+i*20.5,y:116,v:.5})).concat([{k:"Level",x:210,y:116,v:.5}]), led:{x:CX,y:304,c:"red"}, foot:{x:CX,y:374},
  art(c,p,B){ metal(c,B,.1); c.fillStyle=lin(c,0,40,0,210,[[0,"#1d1e20"],[1,"#0c0c0d"]]); rr(c,40,42,200,168,9); c.fill(); c.strokeStyle="rgba(255,255,255,.55)"; c.lineWidth=1.5; c.stroke();
    c.font='600 8px "Inter"'; c.textAlign="center"; c.fillStyle="#d8d8da"; ["0.1","0.2","0.4","0.8","1.6","3.2","6.4"].forEach((t,i)=>c.fillText(t,60+i*20.5,186)); c.fillText("LEVEL",210,186); c.fillText("kHz",122,198);
    c.textAlign="left"; [12,6,0,-6,-12].forEach((d,i)=>{ c.fillText((d>0?"+":"")+d,222,75+i*22); }); c.fillStyle="rgba(255,255,255,.3)"; for(let i=0;i<9;i++) c.fillRect(50,72+i*11,168,i%2?.5:.9);
    txt(c,"Seven Band EQ",CX,262,{f:"Share Tech Mono",s:27,max:184,fill:"#24272b",sh:"rgba(255,255,255,.65)",shx:0,shy:1.2}); } },
// ======================= Pitch =======================
{ id:"octave", cat:"Pitch", name:"Octave Medic", logic:"Dr. Octave", coat:["#f1f1ef","#cfd0d0"], flake:.1, ink:"#22252a", knob:"chickc", ls:12,
  knobs:[N("Octave 1",82,94,23,.6),N("Octave 2",198,94,23,.3),N("Direct",82,262,23,.5),N("Drive",198,262,23,.2)], led:{x:CX,y:316,c:"red"}, foot:{x:CX,y:376},
  art(c,p,B){ metal(c,B,.06); c.fillStyle="#da2a22"; c.fillRect(106,0,68,340); c.fillRect(0,152,B.W,62); c.fillStyle="rgba(0,0,0,.25)"; c.fillRect(0,214,B.W,1.5); c.fillRect(106,340,68,1.5);
    txt(c,"Octave Medic",CX,193,{f:"Barlow",w:700,s:32,max:196,ls:.5,fill:"#fff"}); } },
{ id:"wham", cat:"Pitch", name:"Blam", logic:"Wham", coat:["#d8262c","#a51218"], flake:.35, ink:"#fff", knob:"black", up:1, ls:12,
  knobs:[N("Tune",212,80,13,.75,{s:"trim"}),N("Mix",212,140,13,1,{s:"trim"})],
  treadle:{k:"Pedal",x:108,y:216,s:"k",v:0}, ledbar:{k:"Pedal",x:212,y:172,dy:22,n:6}, led:{x:212,y:316,c:"red"}, foot:{x:208,y:374,sc:.82},
  art(c,p,B){ c.fillStyle="rgba(60,0,0,.45)"; rr(c,50,52,118,336,10); c.fill(); c.fillStyle="rgba(60,0,0,.35)"; rr(c,196,158,32,144,8); c.fill();
    txt(c,"Blam",41,216,{f:"Racing Sans One",s:22,rot:-Math.PI/2,fill:"#fff",stroke:"#3a0406",sw:3}); } },
// ======================= Dynamics =======================
{ id:"squash", cat:"Dynamics", name:"Squeeze Compressor", logic:"Squash Compressor", coat:["#a3a6aa","#6b6e72"], flake:.2, ink:"#f4f4f4", knob:"black", uc:1, lw:700, ls:12,
  knobs:[N("Sustain",88,96,25,.5,{ly:40}),N("Level",192,96,25,.6,{ly:40})], sw:[{t:"togh",k:"Attack",x:CX,y:210,title:"Attack",opts:["Fast","Slow"],ls:12.5,ty:32}], led:{x:CX,y:96,c:"red"}, foot:{x:CX,y:374},
  art(c,p,B){ hammer(c,0,0,B.W,B.H,.08); wear(c,B.W,B.H,120,"rgba(40,42,46,.5)");
    txt(c,"SQUEEZE",CX,298,{f:"Stardos Stencil",w:700,s:50,max:184,fill:"#f6f6f6",sh:"rgba(0,0,0,.4)"}); txt(c,"COMPRESSOR",CX+3,320,{f:"Inter",w:700,s:12.5,ls:6,fill:"#f6f6f6"}); } },
];
