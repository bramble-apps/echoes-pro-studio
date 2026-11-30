#!/usr/bin/env python3
"""Renders the pedal's parts as real 3D objects (our own geometry) with a small ray marcher:
metal and plastic under one studio lighting set-up, contact shading and soft shadows.
Writes RGBA sprites for the hardware and, for the enclosure, a shading map, a clear-coat
reflection map and a shadow, which the page lays over the printed artwork."""
import numpy as np, sys
from PIL import Image, ImageFilter
f32=np.float32
K=-0.22                                   # the view: from the player's side, a little above
KEY=np.array([-0.45,-0.70,0.55],f32); KEY/=np.linalg.norm(KEY)
def sstep(a,b,x): t=np.clip((x-a)/(b-a),0,1); return t*t*(3-2*t)
def box(a,r):
    for ax in (0,1):
        c=np.cumsum(np.pad(a,[(r+1,r) if i==ax else (0,0) for i in (0,1)],mode='edge'),axis=ax,dtype=np.float64)
        a=((np.take(c,range(2*r+1,c.shape[ax]),axis=ax)-np.take(c,range(0,c.shape[ax]-2*r-1),axis=ax))/(2*r+1)).astype(f32)
    return a
def blur(a,s):
    r=max(1,int(s))
    for _ in range(3): a=box(a,r)
    return a
def pblur(a,s): return np.asarray(Image.fromarray((np.clip(a,0,1)*255).astype(np.uint8)).filter(ImageFilter.GaussianBlur(s)),f32)/255
def cyl(r,rad,h,f,w=0.5):
    top=np.where(r<=rad-f,h,h-f+np.sqrt(np.clip(f*f-(r-(rad-f))**2,0,None)))
    return np.where(r<=rad,top,(h-f)*np.clip(1-(r-rad)/w,0,1))
def hexd(x,y): ax=np.abs(x); ay=np.abs(y); return np.maximum(ay,ax*0.8660254+ay*0.5)-0.8660254
PANEL=False
def env(d,sky=1.0):
    x,y,z=d[...,0],d[...,1],d[...,2]
    def lobe(v,a,b):
        v=np.array(v,f32); v/=np.linalg.norm(v); return sstep(a,b,x*v[0]+y*v[1]+z*v[2])
    base=(0.05+0.50*np.clip(z,0,1)**0.9)*(0.25+0.75*sstep(0.03,0.3,z))
    key=lobe((-0.45,-0.70,0.55),0.78,0.92)*3.4
    panel=lobe((-0.10,-0.52,0.85),0.935,0.99)*(2.0 if PANEL else 0.0)
    strip=lobe((0.88,0.05,0.47),0.93,0.985)*2.2
    fill=lobe((0.05,0.80,0.60),0.86,0.97)*0.55
    L=np.where(z>=0,base*sky+key+panel+strip+fill,0.11+0.10*np.clip(-z,0,1))   # (sky: a material's dimmer reflection of the soft ambient, e.g. black rubber)
    col=np.stack([L,L*0.985,L*0.955],-1); col[...,2]+=strip*0.08
    return col
def render(hf,hw,hh,zmax,mat,out,unit,S=6,ss=2,body=False,cast=None,shadow=1.0):
    W=int(round(2*hw*S)); H=int(round(2*hh*S))
    X,Y=np.meshgrid(((np.arange(W)+.5)/S-hw).astype(f32),((np.arange(H)+.5)/S-hh).astype(f32))
    N=int(max(120,zmax/0.11)); dz=zmax/N; hit=np.zeros((H,W),bool); zh=np.zeros((H,W),f32)
    for i in range(N+1):
        z=zmax-i*dz; new=(~hit)&(hf(X,Y-K*z)>=z); zh[new]=z; hit|=new
    lo=zh.copy(); hi=zh+dz
    for _ in range(7):
        mid=(lo+hi)/2; ins=hf(X,Y-K*mid)>=mid; lo=np.where(ins,mid,lo); hi=np.where(ins,hi,mid)
    z=np.where(hit,lo,0).astype(f32); px=X; py=Y-K*z; solid=z>0.04*unit/27.5
    e=0.12*unit/27.5
    gx=(hf(px+e,py)-hf(px-e,py))/(2*e); gy=(hf(px,py+e)-hf(px,py-e))/(2*e)
    n=np.stack([-gx,-gy,np.ones_like(gx)],-1); n/=np.linalg.norm(n,axis=-1,keepdims=True)
    if body:   # a camera at a finite distance, so the big light's reflection ends in a soft edge across the face
        v=np.stack([-px/900,-py/900-K,np.ones_like(px)],-1); v/=np.linalg.norm(v,axis=-1,keepdims=True)
    else:
        v=np.broadcast_to(np.array([0,-K,1],f32)/np.sqrt(1+K*K),n.shape)
    m=mat(px,py,z); r=np.hypot(px,py)
    rad=np.stack([px/np.maximum(r,1e-4),py/np.maximum(r,1e-4),np.zeros_like(r)],-1); tan=np.stack([-rad[...,1],rad[...,0],np.zeros_like(r)],-1)
    rr=np.broadcast_to(np.asarray(m['rr'],f32),r.shape)[...,None]; rt=np.broadcast_to(np.asarray(m['rt'],f32),r.shape)[...,None]
    rng=np.random.default_rng(3); E=np.zeros((H,W,3),f32); NS=20
    peel=0
    if body:   # the lacquer's slight orange peel
        peel=np.stack([blur(rng.normal(0,1,(H,W)).astype(f32),2.2*S),blur(rng.normal(0,1,(H,W)).astype(f32),2.2*S),np.zeros((H,W),f32)],-1)*0.10
    for _ in range(NS):
        nn=n+peel+rad*rng.normal(0,1,(H,W,1)).astype(f32)*rr+tan*rng.normal(0,1,(H,W,1)).astype(f32)*rt
        nn/=np.linalg.norm(nn,axis=-1,keepdims=True)
        E+=env(2*np.sum(nn*v,-1,keepdims=True)*nn-v,np.broadcast_to(np.asarray(m.get('sky',1.0),f32),r.shape))
    E/=NS
    ndv=np.clip(np.sum(n*v,-1),0,1); rf=2*ndv[...,None]*n-v; occ=np.zeros((H,W),f32)
    for t in np.linspace(0.02,0.5,20)*unit:
        occ=np.maximum(occ,(hf(px+n[...,0]*0.012*unit+rf[...,0]*t,py+n[...,1]*0.012*unit+rf[...,1]*t)>z+n[...,2]*0.012*unit+rf[...,2]*t).astype(f32))
    occ=pblur(occ,0.27*S)[...,None]
    Hg=hf(X,Y); ao=np.clip(1-3.2*np.clip(blur(Hg,0.045*unit*S)-Hg,0,None)/unit,0.25,1)
    ix=np.clip(((px+hw)*S).astype(int),0,W-1); iy=np.clip(((py+hh)*S).astype(int),0,H-1); ao=ao[iy,ix][...,None]
    dif=(0.38+0.72*np.clip(np.sum(n*KEY,-1),0,1))[...,None]
    f0=np.broadcast_to(np.asarray(m['f0'],f32),r.shape); F=(f0+(1-f0)*(1-ndv)**5)[...,None]
    px_per=S; hobj=zmax
    cs=cast or (0.045*hobj*3,0.10*hobj*3,0.075*hobj*3)
    msk=solid.astype(f32)
    sh=np.clip(pblur(msk,max(0.6,0.03*unit*px_per))*0.55+pblur(np.roll(np.roll(msk,int(cs[1]*px_per),0),int(cs[0]*px_per),1),cs[2]*px_per)*0.6,0,0.85)*shadow   # (shadow: the part's own strength, 1 = the pedals')
    tone=lambda c: np.clip(1-np.exp(-1.7*c),0,1)**(1/2.2)
    def save(rgb,a,name):
        im=np.dstack([rgb*a[...,None],a]); im=Image.fromarray((np.clip(im,0,1)*255).astype(np.uint8),'RGBA').resize((int(W/ss),int(H/ss)),Image.LANCZOS)
        im=np.asarray(im,f32)/255; a2=im[...,3:4]; im[...,:3]=np.where(a2>0,im[...,:3]/np.maximum(a2,1e-4),0)
        Image.fromarray((np.clip(im,0,1)*255).astype(np.uint8),'RGBA').save(name)
    if body:
        lit=dif[...,0]*ao[...,0]/(0.38+0.72*KEY[2])
        mul=np.clip(lit,0,1)**(1/2.2)
        save(np.repeat(mul[...,None],3,-1),msk,out+'_shade.png')
        spec=tone(np.clip(F*E*(1-occ)-0.022,0,None)*1.15+np.clip(lit-1,0,None)[...,None]*0.5)   # the even 4 % sheen is left out: only what stands out of it shows
        spec=np.stack([blur(spec[...,i],0.5*S) for i in range(3)],-1)
        save(spec*msk[...,None]+0,np.ones_like(msk),out+'_spec.png')
        save(np.zeros((H,W,3),f32),np.where(solid,0,sh),out+'_shadow.png')
        return
    metal=np.broadcast_to(np.asarray(m['metal']),r.shape)[...,None]
    alb=np.broadcast_to(np.asarray(m['albedo'],f32),(H,W,3)); tint=np.asarray(m.get('tint',(0.95,0.93,0.885)),f32)
    refl=E*(1-occ)+np.array([0.085,0.08,0.075],f32)*occ
    col=np.where(metal,refl*tint,alb*dif+F*refl*m.get('spec',1.0))*ao*np.broadcast_to(np.asarray(m.get('mul',1.0),f32),r.shape)[...,None]
    col=col+np.broadcast_to(np.asarray(m.get('emis',0.0),f32),(H,W,3))
    save(tone(col)*solid[...,None],np.where(solid,1.0,sh),out)

# ---------------- the parts (sizes in the pedal's points) ----------------
def switch_h(press,s=27.5):
    def hf(x,y):
        x=x/s; y=y/s; r=np.hypot(x,y); d=hexd(x,y); hn=0.25
        top=np.minimum(hn,np.minimum(hn-np.clip(r-0.90,0,None)*0.85,hn-np.clip(d+0.035,0,None)*1.3))
        nut=top*np.clip(1-d/0.02,0,1)
        bush=np.where(r>0.555,cyl(r,0.67,0.37,0.035,0.02),0.20+0.17*np.clip((r-0.535)/0.02,0,1)*(r>0.535))
        ph=0.74-press; plun=cyl(r,0.50,ph+0.03*(1-np.clip(r/0.5,0,1)**2),0.06,0.012)
        return (np.maximum(np.maximum(nut,bush),plun)*s).astype(f32)
    return hf
def switch_m(x,y,z,s=27.5):
    r=np.hypot(x,y)/s; cap=(r<0.5)&(z>0.4*s); rng=np.random.default_rng(5)
    return dict(metal=True,albedo=(0,0,0),f0=1.0,rr=np.where(cap,0.11,0.022),rt=np.where(cap,0.012,0.022),
                mul=(1+0.035*np.sin(r*520+np.sin(r*90)*3)*cap)*(1+0.02*rng.normal(0,1,r.shape)*(~cap)))
def knob_black_h(x,y):
    r=np.hypot(x,y); th=np.arctan2(y,x); rk=23.4+0.75*np.cos(36*th)
    return np.maximum(cyl(r*23.4/rk,23.4,15.0,1.8,0.5),cyl(r,24.6,2.2,0.8,0.4)).astype(f32)
def knob_black_m(x,y,z):
    r=np.hypot(x,y); top=(r<21)&(z>13)
    return dict(metal=False,albedo=(0.012,0.012,0.014),spec=0.4,f0=0.05,rr=np.where(top,0.09,0.05),rt=np.where(top,0.02,0.05),mul=1+0.05*np.sin(r*14)*top)
def knob_cream_h(x,y):
    r=np.hypot(x,y); return np.maximum(cyl(r,25,3.2,1.4,0.5),cyl(r,21.2,15.5,3.6,0.5)).astype(f32)
def knob_cream_m(x,y,z): return dict(metal=False,albedo=(0.95,0.89,0.70),f0=0.05,rr=0.035,rt=0.035)
def toggle_h(up,R=15.6):
    def hf(x,y):
        r=np.hypot(x,y); d=hexd(x/R,y/R)*R
        top=np.minimum(4.2,np.minimum(4.2-np.clip(r-0.9*R,0,None)*0.85,4.2-np.clip(d+0.5,0,None)*1.3)); nut=top*np.clip(1-d/0.3,0,1)
        col=np.where(r>5.0,cyl(r,8.6,5.6,1.0,0.35),2.2)
        s=-1.0 if up else 1.0; lev=np.zeros_like(r)
        for t in np.linspace(0,1,16):
            cy=s*9.0*t; cz=3.0+15.5*t; rad=2.5+0.9*t; dd=(x*x+(y-cy)**2)
            lev=np.maximum(lev,np.where(dd<rad*rad,cz+np.sqrt(np.clip(rad*rad-dd,0,None)),0))
        return np.maximum(np.maximum(nut,col),lev).astype(f32)
    return hf
def toggle_m(x,y,z): return dict(metal=True,albedo=(0,0,0),f0=1.0,rr=np.where(z>6.5,0.012,0.03),rt=np.where(z>6.5,0.012,0.03))
def button_h(press):
    def hf(x,y):
        r=np.hypot(x,y); bez=np.where(r>9.9,cyl(r,12.4,3.2,1.3,0.35),1.0)
        dome=np.where(r<9.3,1.0+(4.4-press)*np.sqrt(np.clip(1-(r/9.3)**2,0,1)),0)
        return np.maximum(bez,dome).astype(f32)
    return hf
def button_m(x,y,z):
    r=np.hypot(x,y); return dict(metal=True,albedo=(0,0,0),f0=1.0,rr=np.where(r<9.3,0.07,0.02),rt=np.where(r<9.3,0.07,0.02),tint=(0.90,0.90,0.90))
def led_h(x,y):
    r=np.hypot(x,y); bez=np.where(r>6.9,cyl(r,9.4,2.6,1.0,0.35),1.0)
    return np.maximum(bez,np.where(r<6.7,1.0+5.4*np.sqrt(np.clip(1-(r/6.7)**2,0,1)),0)).astype(f32)
def led_m(colr,on):
    c=np.array(colr,f32)
    def m(x,y,z):
        r=np.hypot(x,y); lens=(r<6.7)[...,None]
        glow=(0.30+0.9*np.exp(-((x)**2+(y-1.6)**2)/7.0))[...,None]*c*(1.0 if on else 0.0)
        return dict(metal=(r>=6.7),albedo=np.where(lens,c*(0.42 if on else 0.16),0),f0=0.06,rr=0.02,rt=0.02,tint=(0.62,0.62,0.64),emis=np.where(lens,glow*0.8,0))
    return m
def rrect(x,y,hx,hy,rad):
    qx=np.abs(x)-hx+rad; qy=np.abs(y)-hy+rad
    return np.hypot(np.clip(qx,0,None),np.clip(qy,0,None))+np.minimum(np.maximum(qx,qy),0)-rad
def slab(d,h,f,w=0.5):   # a solid with outline d<=0, height h, top edge rounded by f
    e=-d; top=h-np.where(e<f,f-np.sqrt(np.clip(f*f-(f-e)**2,0,None)),0)
    return np.where(d<=0,top,(h-f)*np.clip(1-d/w,0,1))
def body_hf(cw,ch,bx,by,bw,bh,T,rad=20.0,f=9.0,disc=False):   # canvas cw x ch pt; the top face lands on (bx,by,bw,bh)
    def hf(x,y):
        cx=bx+bw/2-cw/2; cy=by+bh/2-ch/2-K*T
        d=(np.hypot(x-cx,y-cy)-bw/2) if disc else rrect(x-cx,y-cy,bw/2,bh/2,rad)
        return slab(d,T,f,2.2).astype(f32)
    return hf
T=34.0
body_h=body_hf(280,440,26.0,22.0,228.0,400.0,T)
def body_m(x,y,z): return dict(metal=False,albedo=(0.5,0.5,0.5),f0=0.045,rr=0.012,rt=0.012)


# ---------------- more parts ----------------
def knob_chrome_m(x,y,z):
    r=np.hypot(x,y); top=(r<21)&(z>13)
    return dict(metal=True,albedo=(0,0,0),f0=1.0,rr=np.where(top,0.10,0.03),rt=np.where(top,0.012,0.03),mul=1+0.03*np.sin(r*9)*top,tint=(0.93,0.93,0.94))
def knob_silver_m(x,y,z):   # black body, spun aluminium cap
    r=np.hypot(x,y); cap=(r<15.5)&(z>13)
    return dict(metal=cap,albedo=(0.012,0.012,0.014),spec=0.4,f0=0.05,rr=np.where(cap,0.12,0.05),rt=np.where(cap,0.012,0.05),mul=1+0.035*np.sin(r*11)*cap,tint=(0.90,0.90,0.92))
def knob_trim_h(x,y):
    r=np.hypot(x,y); return np.maximum(cyl(r,12.0,9.0,1.6,0.4),cyl(r,13.2,1.6,0.6,0.3)).astype(f32)
def knob_trim_m(x,y,z): return dict(metal=False,albedo=(0.014,0.014,0.016),spec=0.5,f0=0.05,rr=0.05,rt=0.05)
def chick_uw(x,y,a): return x*np.sin(a)-y*np.cos(a), x*np.cos(a)+y*np.sin(a)
def chick_h(a):   # chicken-head pointer knob turned to angle a (0 = pointing up the pedal)
    def hf(x,y):
        r=np.hypot(x,y); u,w=chick_uw(x,y,a)
        hw=np.where(u<0,10.5+u*0.20,10.5-u*0.33); hr=np.where(u<0,15.0+u*0.22,15.0-u*0.20)
        e=np.minimum(hw-np.abs(w),np.minimum(u+12.5,24.5-u)+0.35*hw-2.0)
        e=np.where((u<-9)|(u>21),np.minimum(e,hw-np.hypot(np.abs(w),np.clip(np.maximum(-9-u,u-21),0,None)*hw/3.6)),e)
        top=hr*(0.60+0.40*np.sqrt(np.clip(1-(1-np.clip(e/np.maximum(hw,1e-3),0,1))**2,0,1)))
        body=np.where(e>=0,top,hr*0.60*np.clip(1+e/0.5,0,1))
        return np.maximum(body,cyl(r,15.5,3.0,1.0,0.5)).astype(f32)
    return hf
def chick_m(a,col,line):
    def m(x,y,z):
        u,w=chick_uw(x,y,a); s=((np.abs(w)<1.0)&(u>4)&(u<22.5)&(z>6))[...,None]
        return dict(metal=False,albedo=np.where(s,np.array(line,f32),np.array(col,f32)),f0=0.05,rr=0.04,rt=0.04,spec=0.7)
    return m
def toggle2_h(sx,sy,R=15.6):   # lever leaning to (sx,sy); (0,0) is the centre position of a three-way switch
    def hf(x,y):
        r=np.hypot(x,y); d=hexd(x/R,y/R)*R
        top=np.minimum(4.2,np.minimum(4.2-np.clip(r-0.9*R,0,None)*0.85,4.2-np.clip(d+0.5,0,None)*1.3)); nut=top*np.clip(1-d/0.3,0,1)
        col=np.where(r>5.0,cyl(r,8.6,5.6,1.0,0.35),2.2); lev=np.zeros_like(r)
        for t in np.linspace(0,1,16):
            cx=sx*9.0*t; cy=sy*9.0*t; cz=3.0+15.5*t+(2.0*t if sx==0 and sy==0 else 0); rad=2.5+0.9*t; dd=(x-cx)**2+(y-cy)**2
            lev=np.maximum(lev,np.where(dd<rad*rad,cz+np.sqrt(np.clip(rad*rad-dd,0,None)),0))
        return np.maximum(np.maximum(nut,col),lev).astype(f32)
    return hf
def pad_h(press):   # the big rectangular foot plate
    def hf(x,y):
        d=rrect(x,y,31,21,4.0)
        return np.maximum(slab(rrect(x,y,35,25,5.0),2.4,1.0,0.4),slab(d,8.0-press,2.6,0.4)+np.where(d<0,0.8*(1-(x/31)**2)*(1-(y/21)**2),0)).astype(f32)
    return hf
def pad_m(x,y,z):
    top=z>4.5; return dict(metal=True,albedo=(0,0,0),f0=1.0,rr=np.where(top,0.012,0.03),rt=np.where(top,0.10,0.03),mul=1+0.03*np.sin(y*7+np.sin(y*1.3)*2)*top,tint=(0.93,0.93,0.93))
def rocker_h(side):
    def hf(x,y):
        d=rrect(x,y,17,8.5,1.5); h=5.4+side*0.17*x+np.where(np.abs(x)<0.5,0.0,0.0)
        return np.maximum(slab(rrect(x,y,21,12.5,3.0),2.4,1.0,0.4),np.where(d<=0,h-np.clip(1.0+d,0,1)**2*0.9,h*np.clip(1-d/0.4,0,1)*(d<0.4))).astype(f32)
    return hf
def rocker_m(x,y,z):
    cap=(rrect(x,y,17.3,8.8,1.5)<=0)[...,None]
    return dict(metal=False,albedo=np.where(cap,np.array((0.72,0.03,0.025),f32),np.array((0.012,0.012,0.014),f32)),f0=0.05,rr=0.03,rt=0.03,spec=0.8)
def slot_h(hl):   # the slide switch's housing: a low metal frame round a dark slot, hl = half length
    def hf(x,y):
        return np.where(rrect(x,y,hl-3,6.6,1.5)<=0,0.45,slab(rrect(x,y,hl,9.6,3.0),1.7,0.7,0.35)).astype(f32)
    return hf
def slot_m(hl):
    def m(x,y,z):
        fl=(rrect(x,y,hl-3,6.6,1.5)<=0)
        return dict(metal=~fl,albedo=(0.006,0.006,0.007),f0=0.04,rr=0.06,rt=0.06,spec=0.3,tint=(0.80,0.80,0.82))
    return m
def thumb_h(x,y):
    d=rrect(x,y,11.5,6.2,1.4); return (slab(d,4.8,1.0,0.35)+np.where((d<-1.2),0.45*np.cos(x*2.4),0)).astype(f32)
def thumb_m(x,y,z): return dict(metal=False,albedo=(0.02,0.02,0.022),f0=0.05,rr=0.05,rt=0.05,spec=0.7)
def fslot_h(x,y): return np.where(rrect(x,y,1.9,49,1.0)<=0,0.4,slab(rrect(x,y,4.6,52,2.6),1.3,0.6,0.3)).astype(f32)
def fslot_m(x,y,z):
    fl=(rrect(x,y,1.9,49,1.0)<=0); return dict(metal=~fl,albedo=(0.004,0.004,0.005),f0=0.04,rr=0.05,rt=0.05,spec=0.2,tint=(0.55,0.55,0.57))
def fcap_h(x,y):
    d=rrect(x,y,6.6,10.5,1.6); return (slab(d,7.5,1.7,0.35)-np.where((d<0)&(np.abs(y)<0.9),0.9,0)-np.where(d<-1.5,0.5*(np.abs(y)/10.5)**2*3,0)).astype(f32)
def fcap_m(x,y,z):
    g=((np.abs(y)<0.9)&(z>3))[...,None]
    return dict(metal=False,albedo=np.where(g,np.array((0.05,0.05,0.05),f32),np.array((0.90,0.87,0.76),f32)),f0=0.05,rr=0.04,rt=0.04)
def treadle_h(t):   # rocker plate; t = -1 heel down ... +1 toe down
    def hf(x,y):
        d=rrect(x,y,50,150,7.0); pad=rrect(x,y,42,141,4.0)
        h=15.0+t*0.040*y
        ribs=np.where(pad<=0,1.0+0.55*np.clip(np.cos(y*1.25)*1.6,-1,1)*np.clip(-pad/1.5,0,1),0)
        return np.where(d<=0,h+ribs-np.clip(1.6+d,0,1.6)**2*0.5,np.clip(h-3,0,None)*np.clip(1-d/0.5,0,1)).astype(f32)
    return hf
def treadle_m(chrome):
    def m(x,y,z):
        pad=(rrect(x,y,42,141,4.0)<=0)
        if chrome: return dict(metal=~pad,albedo=(0.016,0.016,0.017),f0=0.04,rr=np.where(pad,0.25,0.02),rt=np.where(pad,0.25,0.06),spec=0.25,tint=(0.88,0.88,0.90))
        return dict(metal=False,albedo=(0.016,0.016,0.017),f0=0.04,rr=np.where(pad,0.25,0.06),rt=np.where(pad,0.25,0.06),spec=np.where(pad,0.25,0.6)[...,None])
    return m
def screw_h(x,y):
    r=np.hypot(x,y); return (cyl(r,5.4,1.2+0.9*np.sqrt(np.clip(1-(r/5.4)**2,0,1)),0.3,0.3)-np.where((r<4.0)&((np.abs(x)<0.75)|(np.abs(y)<0.75)),0.9,0)).astype(f32)
def screw_m(x,y,z): return dict(metal=True,albedo=(0,0,0),f0=1.0,rr=0.05,rt=0.05,tint=(0.86,0.86,0.86))

NF=41   # frames in a chicken-head strip, over the knob's 270 degree travel
def new_jobs():
    J=[('knob_chrome',knob_black_h,36,36,16,knob_chrome_m,25,{}),('knob_silver',knob_black_h,36,36,16,knob_silver_m,25,{}),
       ('knob_trim',knob_trim_h,19,19,9.5,knob_trim_m,13,{}),
       ('tog_mid',toggle2_h(0,0),24,30,25,toggle_m,15.6,{}),('tog_left',toggle2_h(-1,0),30,28,23,toggle_m,15.6,{}),('tog_right',toggle2_h(1,0),30,28,23,toggle_m,15.6,{}),
       ('pad_up',pad_h(0),44,34,9,pad_m,25,{}),('pad_down',pad_h(1.5),44,34,9,pad_m,25,{}),
       ('rock_l',rocker_h(-1),28,19,9,rocker_m,15,{}),('rock_r',rocker_h(1),28,19,9,rocker_m,15,{}),
       ('slot3',slot_h(41),46,15,2,slot_m(41),12,{}),('slot2',slot_h(28),33,15,2,slot_m(28),12,{}),('thumb',thumb_h,17,12,5.5,thumb_m,10,{}),
       ('fslot',fslot_h,9,57,1.5,fslot_m,10,{}),('fcap',fcap_h,13,17,8,fcap_m,10,{}),('screw',screw_h,9,9,2.3,screw_m,6,{})]
    for nm,c in (('amber',(0.95,0.42,0.02)),('blue',(0.05,0.22,0.95)),('yellow',(0.90,0.72,0.04))):
        J+=[(f'led_{nm}_on',led_h,14,14,7,led_m(c,True),9.4,{}),(f'led_{nm}_off',led_h,14,14,7,led_m(c,False),9.4,{})]
    for i in range(5):
        t=-1+i/2
        J+=[(f'_treadle_k_{i}',treadle_h(t),60,170,24,treadle_m(False),30,dict(S=4,ss=2)),(f'_treadle_s_{i}',treadle_h(t),60,170,24,treadle_m(True),30,dict(S=4,ss=2))]
    for i in range(NF):
        a=np.radians(-135+270*i/(NF-1))
        J+=[(f'_chick_cream_{i}',chick_h(a),36,36,16,chick_m(a,(0.93,0.87,0.70),(0.03,0.03,0.03)),25,dict(ss=3)),
            (f'_chick_black_{i}',chick_h(a),36,36,16,chick_m(a,(0.013,0.013,0.015),(0.92,0.92,0.92)),25,dict(ss=3))]
    return J
def run_job(j):
    nm,hf,hw,hh,zm,mat,unit,kw=JOBS[j]; render(hf,hw,hh,zm,mat,nm+'.png',unit,**kw); return nm
def strip(name,n):
    import os
    ims=[Image.open(f'_{name}_{i}.png') for i in range(n)]; w,h=ims[0].size
    out=Image.new('RGBA',(w*n,h)); [out.paste(im,(i*w,0)) for i,im in enumerate(ims)]; out.save(name+'.png')
    for i in range(n): os.remove(f'_{name}_{i}.png')
what=sys.argv[1:] or ['parts','body']
if 'parts' in what:
    render(switch_h(0.0),36,36,24,switch_m,'foot_up.png',27.5); render(switch_h(0.10),36,36,24,switch_m,'foot_down.png',27.5)
    render(knob_black_h,36,36,16,knob_black_m,'knob_black.png',25); render(knob_cream_h,36,36,16.5,knob_cream_m,'knob_cream.png',25)
    render(toggle_h(True),24,30,23,toggle_m,'tog_up.png',15.6); render(toggle_h(False),24,30,23,toggle_m,'tog_down.png',15.6)
    render(button_h(0),18,18,6,button_m,'btn_up.png',12.4); render(button_h(1.6),18,18,6,button_m,'btn_down.png',12.4)
    for nm,c in (('red',(0.85,0.03,0.05)),('green',(0.05,0.75,0.10))):
        render(led_h,14,14,7,led_m(c,True),f'led_{nm}_on.png',9.4); render(led_h,14,14,7,led_m(c,False),f'led_{nm}_off.png',9.4)
    print('parts ok')
if 'body' in what:
    PANEL=True
    render(body_h,140,220,T,body_m,'body',34.0,S=4.5,ss=1.5,body=True,cast=(4.0,11.0,9.0)); print('body ok')
if 'new' in what:
    import multiprocessing as mp, json
    JOBS=new_jobs()
    with mp.get_context('fork').Pool(4) as p: p.map(run_job,range(len(JOBS)),chunksize=1)
    strip('treadle_k',5); strip('treadle_s',5); strip('chick_cream',NF); strip('chick_black',NF)
    P={'foot_up':[36,36,1],'foot_down':[36,36,1],'knob_black':[36,36,1],'knob_cream':[36,36,1],'tog_up':[24,30,1],'tog_down':[24,30,1],'btn_up':[18,18,1],'btn_down':[18,18,1],
       'led_red_on':[14,14,1],'led_red_off':[14,14,1],'led_green_on':[14,14,1],'led_green_off':[14,14,1],
       'treadle_k':[60,170,5],'treadle_s':[60,170,5],'chick_cream':[36,36,NF],'chick_black':[36,36,NF]}
    for nm,hf,hw,hh,zm,mat,unit,kw in JOBS:
        if nm[0]!='_': P[nm]=[hw,hh,1]
    open('parts.js','w').write('// written by render_pedal.py: each sprite\'s half width, half height (pt) and frame count\nconst PARTS='+json.dumps(P)+';\n'); print('new parts ok')
if 'bodyw' in what:   # the double-width enclosure: canvas 452 x 372 pt, top face 400 x 332
    PANEL=True; render(body_hf(452,372,26.0,20.0,400.0,332.0,T),226,186,T,body_m,'bodyw',34.0,S=4.5,ss=1.5,body=True,cast=(4.0,11.0,9.0)); print('bodyw ok')
if 'bodyr' in what:   # the round enclosure: canvas 420 x 432 pt, a disc of radius 184 centred on (210, 212)
    PANEL=True; render(body_hf(420,432,26.0,28.0,368.0,368.0,30.0,f=15.0,disc=True),210,216,30.0,body_m,'bodyr',34.0,S=4.5,ss=1.5,body=True,cast=(4.0,11.0,9.0)); print('bodyr ok')
