"""QA only: approximate CPU raster of actual egui draw data, not a Windows screenshot.
Usage: python render-preview.py /path/to/DUST_PREVIEW_DIR
Requires numpy and Pillow, neither shipped in Dust Desktop.
"""
import sys
from pathlib import Path
import json, numpy as np
from PIL import Image
from math import floor,ceil
from concurrent.futures import ThreadPoolExecutor

def render(d):
    j=json.loads((d/'draw.json').read_text());w,h=int(j['w']),int(j['h']);dst=np.zeros((h,w,3),np.float32)
    tex={t['key']:np.frombuffer((d/t['file']).read_bytes(),np.uint8).reshape(t['h'],t['w'],4).astype(np.float32)/255 for t in j['textures']}
    for mesh in j['meshes']:
        v=np.array([x[:4] for x in mesh['vertices']],np.float32);cols=np.array([x[4] for x in mesh['vertices']],np.float32)/255;idx=np.array(mesh['indices']).reshape(-1,3);texture=tex[mesh['texture']];th,tw=texture.shape[:2];clip=mesh['clip']
        for t in idx:
            a,b,c=v[t,:2];xmin=max(0,ceil(clip[0]),floor(min(a[0],b[0],c[0])));xmax=min(w,floor(clip[2]),ceil(max(a[0],b[0],c[0])));ymin=max(0,ceil(clip[1]),floor(min(a[1],b[1],c[1])));ymax=min(h,floor(clip[3]),ceil(max(a[1],b[1],c[1])))
            if xmax<=xmin or ymax<=ymin:continue
            denom=(b[1]-c[1])*(a[0]-c[0])+(c[0]-b[0])*(a[1]-c[1]);
            if abs(denom)<1e-6:continue
            yy,xx=np.ogrid[ymin:ymax,xmin:xmax];px=xx+0.5;py=yy+0.5;wa=((b[1]-c[1])*(px-c[0])+(c[0]-b[0])*(py-c[1]))/denom;wb=((c[1]-a[1])*(px-c[0])+(a[0]-c[0])*(py-c[1]))/denom;wc=1-wa-wb;mask=(wa>=-1e-7)&(wb>=-1e-7)&(wc>=-1e-7)
            if not mask.any():continue
            weights=np.stack([wa[mask],wb[mask],wc[mask]],1);uv=weights@v[t,2:4];color=weights@cols[t];u=uv[:,0]*tw-0.5;vv=uv[:,1]*th-0.5;x0=np.floor(u).astype(int);y0=np.floor(vv).astype(int);du=(u-x0)[:,None];dv=(vv-y0)[:,None];x1=np.clip(x0+1,0,tw-1);y1=np.clip(y0+1,0,th-1);x0=np.clip(x0,0,tw-1);y0=np.clip(y0,0,th-1);sample=(texture[y0,x0]*(1-du)+texture[y0,x1]*du)*(1-dv)+(texture[y1,x0]*(1-du)+texture[y1,x1]*du)*dv;src=sample*color;region=dst[ymin:ymax,xmin:xmax];region[mask]=src[:,:3]+region[mask]*(1-src[:,3:4]);
    Image.fromarray(np.clip(dst*255,0,255).astype(np.uint8)).save(d/'preview.png');print(d.name, 'rendered', w,h,flush=True)
with ThreadPoolExecutor(max_workers=2) as pool: list(pool.map(render, sorted(Path(sys.argv[1] if len(sys.argv)>1 else 'v02-preview').glob('*/'))))
