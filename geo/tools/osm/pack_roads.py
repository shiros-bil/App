# Pack OSM (Overture) roads into deflated 2x2 degree tiles + coarse movement grid.
import numpy as np, glob, sys, struct, zlib, shapely, time
from multiprocessing import Pool
Q=2048; WQ=2000*Q; HQ=1000*Q; TX,TY=180,90
CG_W,CG_H=1024,512
# draw/storage order (low first) and simplification tolerance (quant units; 1 quant = 9.8 m)
ORDER=[4,3,2,1,6]
TOL={1:5.0,2:5.0,3:8.0,4:14.0,6:5.0}
def tile_of(x,y):
    return (np.clip(y*TY//HQ,0,TY-1))*TX+np.clip(x*TX//WQ,0,TX-1)
def load(files):
    C=[];S=[];XY=[];base=0
    for f in files:
        d=np.load(f); cl=d['cls'].astype(np.int8); cl[cl==7]=6
        off=d['off']; xy=d['xy']
        keep=cl!=5
        C.append(cl[keep]); S.append(off[keep]+base); 
        e=np.append(off[1:],len(xy)); 
        XY.append(xy); base+=len(xy)
        S[-1]=np.stack([off[keep]+base-len(xy), e[keep]+base-len(xy)],1)
    xy=np.concatenate(XY).astype(np.float64)
    X=np.round((xy[:,0]+180)/360*WQ).astype(np.int64); Y=np.round((90-xy[:,1])/180*HQ).astype(np.int64)
    return np.concatenate(C),np.concatenate(S),X,Y
def merge(lines):
    # lines: list of int arrays (n,2); join chains sharing endpoints (degree-2 nodes only)
    deg={}
    for l in lines:
        for p in (tuple(l[0]),tuple(l[-1])): deg[p]=deg.get(p,0)+1
    ends={}
    for i,l in enumerate(lines):
        for side,p in ((0,tuple(l[0])),(1,tuple(l[-1]))):
            if deg[p]==2: ends.setdefault(p,[]).append((i,side))
    used=[False]*len(lines); out=[]
    def other(p,i):
        for j,s in ends.get(p,()):
            if j!=i and not used[j]: return j,s
        return None
    for i in range(len(lines)):
        if used[i]: continue
        used[i]=True; ch=[lines[i]]
        # extend forward from end
        p=tuple(ch[-1][-1]); cur=i
        while True:
            o=other(p,cur)
            if not o: break
            j,s=o; used[j]=True; l=lines[j] if s==0 else lines[j][::-1]
            ch.append(l[1:]); p=tuple(l[-1]); cur=j
        head=[]; p=tuple(lines[i][0]); cur=i
        while True:
            o=other(p,cur)
            if not o: break
            j,s=o; used[j]=True; l=lines[j] if s==1 else lines[j][::-1]
            head.append(l[:-1]); p=tuple(l[0]); cur=j
        out.append(np.concatenate(head[::-1]+ch))
    return out
def vbytes(v,out):
    while True:
        b=v&0x7f; v>>=7
        if v: out.append(b|0x80)
        else: out.append(b); return
def zz(v): return (v<<1)^(v>>63) if v<0 else v<<1
def do_tile(arg):
    t,cls,st,X,Y=arg
    groups={}
    for c,a,b in zip(cls,st[:-1],st[1:]):
        groups.setdefault(int(c),[]).append(np.stack([X[a:b],Y[a:b]],1))
    ox=(t%TX)*WQ//TX; oy=(t//TX)*HQ//TY
    blob=bytearray(); segs={}
    for c in ORDER:
        ls=groups.get(c,[])
        if ls:
            ls=merge(ls)
            g=shapely.simplify(shapely.linestrings(np.concatenate(ls).astype(np.float64),indices=np.repeat(np.arange(len(ls)),[len(l) for l in ls])),TOL[c])
            ls=[np.round(shapely.get_coordinates(x)).astype(np.int64) for x in g]
            ls=[l for l in ls if len(l)>=2 and (len(l)>2 or (l[0]!=l[1]).any())]
        # chain lines so each starts near where the previous ended (first point is a delta from it)
        if ls:
            # greedy chain: next line = the one with an end nearest to where the previous ended (reversed if needed)
            G=1024; grid={}
            for i,l in enumerate(ls):
                for e,p in ((0,l[0]),(1,l[-1])):
                    grid.setdefault((int(p[0])//G,int(p[1])//G),[]).append((i,e))
            alive=[True]*len(ls); out=[]; cx,cy=ox,oy
            for _ in range(len(ls)):
                gx,gy=int(cx)//G,int(cy)//G; best=None; r=0
                while best is None:
                    bd=None
                    for ix in range(gx-r,gx+r+1):
                        for iy in range(gy-r,gy+r+1):
                            if max(abs(ix-gx),abs(iy-gy))!=r: continue
                            b_=grid.get((ix,iy))
                            if not b_: continue
                            k=0
                            while k<len(b_):
                                i,e=b_[k]
                                if not alive[i]: b_[k]=b_[-1]; b_.pop(); continue
                                p=ls[i][0] if e==0 else ls[i][-1]
                                d=abs(int(p[0])-cx)+abs(int(p[1])-cy)
                                if bd is None or d<bd: bd=d; best=(i,e)
                                k+=1
                    r+=1
                    if r>200 and best is None:
                        i=alive.index(True); best=(i,0)
                i,e=best; alive[i]=False
                l=ls[i] if e==0 else ls[i][::-1]
                out.append(l); cx,cy=int(l[-1][0]),int(l[-1][1])
            ls=out
        vbytes(len(ls),blob)
        segs[c]=ls
        px,py=ox,oy
        for l in ls:
            vbytes(len(l),blob)
            for x,y in l:
                vbytes(zz(int(x-px)),blob); vbytes(zz(int(y-py)),blob); px,py=x,y
    return t,zlib.compress(bytes(blob),9)[2:-4],segs
if __name__=='__main__':
    files=sorted(glob.glob(sys.argv[1]+'/*.npz')); outd=sys.argv[2]
    t0=time.time()
    C,S,X,Y=load(files); print('lines',len(C),'pts',len(X),time.time()-t0,flush=True)
    T=tile_of(X[S[:,0]],Y[S[:,0]])
    o=np.lexsort((C,T)); T=T[o]; C=C[o]; S=S[o]
    cut=np.flatnonzero(np.diff(T))+1; bounds=np.concatenate([[0],cut,[len(T)]])
    print('tiles',len(bounds)-1,time.time()-t0,flush=True)
    def gen():
        for i in range(len(bounds)-1):
            a,b=bounds[i],bounds[i+1]
            ss=S[a:b]; n=ss[:,1]-ss[:,0]
            idx=np.concatenate([np.arange(x,y) for x,y in ss])
            st=np.concatenate([[0],np.cumsum(n)])
            yield int(T[a]),C[a:b],st,X[idx],Y[idx]
    tasks=gen()
    blobs={}; cls_s=[]; seg_s=[]
    nv=0
    with Pool(4) as p:
        for t,b,segs in p.imap_unordered(do_tile,tasks,chunksize=4):
            blobs[t]=b
            for c,ls in segs.items():
                for l in ls:
                    nv+=len(l); seg_s.append(np.concatenate([l[:-1],l[1:]],1)); cls_s.append(np.full(len(l)-1,c,np.int8))
    print('verts',nv,'bytes',sum(len(b) for b in blobs.values()),time.time()-t0,flush=True)
    # file: 'RDS1' u16 TX u16 TY u32 Q, then TX*TY (u32 off,u32 len), then blobs (raw deflate)
    hdr=12+TX*TY*8; idx=bytearray(); body=bytearray()
    for t in range(TX*TY):
        b=blobs.get(t,b'')
        idx+=struct.pack('<II',hdr+len(body) if b else 0,len(b)); body+=b
    open(outd+'/roads.bin','wb').write(b'RDS1'+struct.pack('<HHI',TX,TY,Q)+idx+body)
    # coarse movement grid: class per 1024x512 cell (1 secondary, 2 primary/trunk, 3 motorway, 4 rail)
    # and the point of that best road closest to the cell centre (u8 x/y inside the cell)
    seg=np.concatenate(seg_s).astype(np.float64); cl=np.concatenate(cls_s)
    mv=np.array([0,3,2,2,1,0,4],np.int8)[cl]
    best=np.zeros(CG_W*CG_H,np.int8); bd=np.full(CG_W*CG_H,1e18); bp=np.zeros((CG_W*CG_H,2),np.uint8)
    cw=WQ/CG_W
    L=np.hypot(seg[:,2]-seg[:,0],seg[:,3]-seg[:,1]); n=np.maximum(1,np.ceil(L/(cw/6))).astype(np.int64)
    for lvl in (1,2,3,4):
        m=mv==lvl
        if not m.any(): continue
        s=seg[m]; nn=n[m]; rep=np.repeat(np.arange(len(s)),nn+1)
        tt=np.concatenate([np.arange(k+1)/k for k in nn]) if len(nn)<0 else None
        # parametric samples
        start=np.repeat(np.cumsum(nn+1)-(nn+1),nn+1); idx=np.arange(len(rep))-start
        tt=idx/np.repeat(nn,nn+1)
        px=s[rep,0]+(s[rep,2]-s[rep,0])*tt; py=s[rep,1]+(s[rep,3]-s[rep,1])*tt
        ci=np.clip((px//cw).astype(np.int64),0,CG_W-1); cj=np.clip((py//cw).astype(np.int64),0,CG_H-1)
        k=cj*CG_W+ci
        fx=px/cw-ci; fy=py/cw-cj; d=(fx-.5)**2+(fy-.5)**2
        best[k]=lvl  # higher level overrides
        o=np.lexsort((d,k)); ks=k[o]; first=np.ones(len(ks),bool); first[1:]=ks[1:]!=ks[:-1]
        sel=o[first]
        bp[k[sel],0]=np.clip(fx[sel]*256,0,255).astype(np.uint8); bp[k[sel],1]=np.clip(fy[sel]*256,0,255).astype(np.uint8)
    g=np.concatenate([best.astype(np.uint8)[:,None],bp],1).tobytes()
    open(outd+'/roadgrid.bin','wb').write(b'RGD1'+struct.pack('<HH',CG_W,CG_H)+zlib.compress(g,9))
    print('grid cells',[(int((best==l).sum())) for l in range(5)],time.time()-t0)
