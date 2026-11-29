import pickle, struct, zlib, math, sys, re, numpy as np
from unidecode import unidecode
Q=2048; WQ=2000*Q; HQ=1000*Q; TX,TY=180,90
rows=pickle.load(open('ov/places.pkl','rb'))
hamlets = len(sys.argv)>2 and sys.argv[2]=='1'
KIND={'city':0,'town':1,'village':2,'hamlet':3}
ok=re.compile(r'^[\u0000-ɏͰ-ϿЀ-ԯḀ-ỿ -⁯\s]+$')
tiles={}
n=0
for x,y,cl,pop,ru,en,pr,cc in rows:
    if cl not in KIND: continue  # admin units (districts, rural councils) are not settlements
    k=KIND[cl]
    if k==3 and not hamlets: continue
    nm=ru or (pr if pr and ok.match(pr) else None) or en or (unidecode(pr) if pr else None)
    if not nm: continue
    nm=nm.strip()[:60].encode('utf8')[:120].decode('utf8','ignore').encode('utf8')
    if not nm: continue
    X=int(round((x+180)/360*WQ)); Y=int(round((90-y)/180*HQ))
    tx=min(TX-1,max(0,X*TX//WQ)); ty=min(TY-1,max(0,Y*TY//HQ)); t=ty*TX+tx
    ox=tx*WQ//TX; oy=ty*HQ//TY
    pl=0 if not pop or pop<=1 else min(255,max(1,int(round(math.log2(pop)*8))))
    tiles.setdefault(t,[]).append((k,-(pop or 0),X-ox,Y-oy,pl,nm)); n+=1
def vb(v,o):
    while True:
        b=v&0x7f; v>>=7
        if v: o.append(b|0x80)
        else: o.append(b); return
hdr=12+TX*TY*8; idx=bytearray(); body=bytearray()
for t in range(TX*TY):
    ps=sorted(tiles.get(t,[]))
    if not ps: idx+=struct.pack('<II',0,0); continue
    b=bytearray(); vb(len(ps),b)
    for k,_,dx,dy,pl,nm in ps:
        vb(max(0,dx),b); vb(max(0,dy),b); b.append(k); b.append(pl); b.append(len(nm)); b+=nm
    z=zlib.compress(bytes(b),9)[2:-4]
    idx+=struct.pack('<II',hdr+len(body),len(z)); body+=z
open(sys.argv[1]+'/places.bin','wb').write(b'PLC1'+struct.pack('<HHI',TX,TY,Q)+idx+body)
print(n,len(body))
