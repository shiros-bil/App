import gzip, math, json, sys
from pmtiles.reader import Reader, MmapSource, all_tiles
import mapbox_vector_tile as mvt
f=open('adm2-gdp-map/data/adm2.pmtiles','rb'); r=Reader(MmapSource(f))
feat={}
def tile2ll(z,x,y,px,py,ext):
    n=2**z; X=(x+px/ext)/n; Y=(y+1-py/ext)/n  # mvt y up after decode? handle below
    lon=X*360-180; lat=math.degrees(math.atan(math.sinh(math.pi*(1-2*Y))))
    return lon,lat
cnt=0
for (z,x,y),data in all_tiles(r.get_bytes):
    if z<5: continue
    d=gzip.decompress(data)
    t=mvt.decode(d)
    L=t.get('adm2')
    if not L: continue
    ext=L.get('extent',4096)
    for ft in L['features']:
        p=ft['properties']; key=(p.get('iso'),p.get('n1'),p.get('name'),p.get('tot'),p.get('pc'))
        g=ft['geometry']; c=g['coordinates']
        rings=[c[0]] if g['type']=='Polygon' else [pp[0] for pp in c]
        # largest ring area in tile units
        best=None;ba=-1
        for ring in rings:
            a=0;sx=sy=0
            for i in range(len(ring)-1):
                x0,y0=ring[i];x1,y1=ring[i+1];cr=x0*y1-x1*y0;a+=cr;sx+=(x0+x1)*cr;sy+=(y0+y1)*cr
            if abs(a)>ba and a!=0: ba=abs(a);best=(sx/(3*a),sy/(3*a))
        if best is None: continue
        area_deg=ba/(ext*ext)*(360/2**z)**2
        prev=feat.get(key)
        if prev is None or (z>prev[3]) or (z==prev[3] and area_deg>prev[4]):
            lon,lat=tile2ll(z,x,y,best[0],best[1],ext)
            feat[key]=(lon,lat,p.get('lvl'),z,area_deg)
    cnt+=1
print('tiles',cnt,'features',len(feat),file=sys.stderr)
out=[dict(iso=k[0],n1=k[1],name=k[2],tot=k[3],pc=k[4],lon=v[0],lat=v[1],lvl=v[2]) for k,v in feat.items()]
json.dump(out,open('adm2.json','w'))
