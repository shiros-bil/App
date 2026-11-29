import pyarrow.parquet as pq, pyarrow.fs as pfs, os, collections, pickle, shapely, numpy as np
fs=pfs.S3FileSystem(anonymous=True, region='us-west-2', proxy_options=os.environ['HTTPS_PROXY'], tls_ca_file_path='/root/.ccr/ca-bundle.crt')
d='overturemaps-us-west-2/release/2026-11-18.0/theme=divisions/type=division/'
k=[i.path for i in fs.get_file_info(pfs.FileSelector(d)) if i.path.endswith('parquet')][0]
f=pq.ParquetFile(k,filesystem=fs,pre_buffer=True)
print(f.schema_arrow.names, f.schema_arrow.field('names'))
t=f.read(columns=['subtype','class','population','names','geometry','country'])
sub=t['subtype'].to_pylist(); cl=t['class'].to_pylist()
print(collections.Counter(zip(sub,cl)).most_common(30))
keep=[i for i,s in enumerate(sub) if s=='locality']
t=t.take(keep)
nm=t['names'].to_pylist()
rows=[]
g=shapely.from_wkb(np.array(t['geometry'].to_pylist(),dtype=object))
xy=shapely.get_coordinates(shapely.point_on_surface(g))
for i in range(len(t)):
    n=nm[i] or {}
    com=dict(n.get('common') or [])
    rows.append((xy[i][0],xy[i][1],t['class'][i].as_py(),t['population'][i].as_py(),com.get('ru'),com.get('en'),n.get('primary'),t['country'][i].as_py()))
pickle.dump(rows,open('ov/places.pkl','wb'))
print(len(rows), collections.Counter(r[2] for r in rows), sum(1 for r in rows if r[4]))
