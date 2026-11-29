# Extract major roads + railways from Overture Maps (OSM-derived) transportation segments, worldwide.
import pyarrow.parquet as pq, pyarrow.fs as pfs, pyarrow.compute as pc, os, sys, re, numpy as np, shapely, time, urllib.request
from multiprocessing import Pool
REL="release/2026-11-18.0/theme=transportation/type=segment/"
OUT="ov/seg/"
ROAD={'motorway':1,'trunk':2,'primary':3,'secondary':4,'tertiary':5}
RAIL={'standard_gauge':6,'narrow_gauge':6,'unknown':7}
def fsys():
    return pfs.S3FileSystem(anonymous=True, region='us-west-2', proxy_options=os.environ['HTTPS_PROXY'], tls_ca_file_path='/root/.ccr/ca-bundle.crt', connect_timeout=30, request_timeout=120)
def work(key):
    name=key.split('/')[-1][:10]
    out=OUT+name+'.npz'
    if os.path.exists(out): return name,'skip'
    for attempt in range(5):
        try:
            fs=fsys()
            f=pq.ParquetFile('overturemaps-us-west-2/'+key, filesystem=fs, pre_buffer=True)
            cls_all=[];off_all=[];xy_all=[];n0=0
            for g in range(f.metadata.num_row_groups):
                t=f.read_row_group(g,columns=['subtype','class','rail_flags'])
                sub=t['subtype'].to_pylist(); cl=t['class'].to_pylist(); rf=t['rail_flags'].to_pylist()
                code=np.zeros(len(sub),np.int8)
                for i,(s,c) in enumerate(zip(sub,cl)):
                    if s=='road': code[i]=ROAD.get(c,0)
                    elif s=='rail':
                        v=RAIL.get(c,0)
                        if v and rf:
                            fl=set(x for e in rf[i] or [] for x in (e['values'] or []))
                            if fl & {'is_abandoned','is_disused','is_under_construction'}: v=0
                        code[i]=v
                sel=np.nonzero(code)[0]
                if len(sel)==0: continue
                gt=f.read_row_group(g,columns=['geometry'])['geometry'].take(sel)
                geo=shapely.from_wkb(np.array(gt.to_pylist(),dtype=object))
                geo=shapely.simplify(geo,0.0003,preserve_topology=False)
                for c,gm in zip(code[sel],geo):
                    if gm is None: continue
                    parts=[gm] if gm.geom_type=='LineString' else list(getattr(gm,'geoms',[]))
                    for p in parts:
                        a=shapely.get_coordinates(p)
                        if len(a)<2: continue
                        cls_all.append(c); off_all.append(n0); xy_all.append(a.astype(np.float32)); n0+=len(a)
            xy=np.concatenate(xy_all) if xy_all else np.zeros((0,2),np.float32)
            np.savez(out,cls=np.array(cls_all,np.int8),off=np.array(off_all,np.int64),xy=xy)
            return name,len(cls_all),n0
        except Exception as e:
            err=repr(e); time.sleep(5)
    return name,'FAIL',err
if __name__=='__main__':
    fs=fsys()
    keys=[i.path.split('/',1)[1] for i in fs.get_file_info(pfs.FileSelector('overturemaps-us-west-2/'+REL)) if i.path.endswith('.parquet')]
    print(len(keys),flush=True)
    t=time.time()
    with Pool(int(sys.argv[1]) if len(sys.argv)>1 else 6) as p:
        for r in p.imap_unordered(work,keys):
            print(round(time.time()-t),r,flush=True)
