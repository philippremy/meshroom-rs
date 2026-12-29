"""What PyTorch makes of images with the network's own code, for compare.rs. Run in a folder with
`src-ref` (github.com/ByteDance-Seed/Depth-Anything-3), `weights/model.safetensors` and `data`:
`reference.py IMAGE...`. Needs torch, torchvision, opencv-python, safetensors, einops and addict."""
import sys,time; sys.path.insert(0,"src-ref/src")
import types,numpy as np,cv2,torch
from pathlib import Path
from safetensors.torch import load_file
for n in ("depth_anything_3","depth_anything_3.model","depth_anything_3.model.utils"):
    m=types.ModuleType(n); m.__path__=["src-ref/src/"+n.replace(".","/")]; sys.modules[n]=m
from depth_anything_3.model.dinov2.dinov2 import DinoV2
from depth_anything_3.model.dpt import DPT
net=DinoV2("vitl",[4,11,17,23],cat_token=False); head=DPT(1024,output_dim=1)
w=load_file("weights/model.safetensors")
part=lambda p:{k[len(p):]:v for k,v in w.items() if k.startswith(p)}
print(net.load_state_dict(part("model.backbone.")),head.load_state_dict(part("model.head.")))
net.eval();head.eval()
for f in sys.argv[1:]:
    im=cv2.cvtColor(cv2.imread(f),cv2.COLOR_BGR2RGB); H,W=im.shape[:2]
    s=504/max(H,W); r=lambda v:max(14,round(v*s/14)*14)
    h,wd=r(H),r(W)
    im=cv2.resize(im,(wd,h),interpolation=cv2.INTER_AREA)
    x=((im/255-np.array([.485,.456,.406]))/np.array([.229,.224,.225])).transpose(2,0,1).astype("<f4")
    n=Path(f).stem; x.tofile(f"data/{n}.in"); Path(f"data/{n}.size").write_text(f"{h} {wd}"); cv2.imwrite(f"data/{n}.png",im[...,::-1])
    t=time.time()
    with torch.no_grad():
        feats,_=net(torch.from_numpy(x)[None,None]); o=head(feats,h,wd,patch_start_idx=0)
    o.depth.numpy().astype("<f4").tofile(f"data/{n}.depth"); o.sky.numpy().astype("<f4").tofile(f"data/{n}.sky")
    print(n,h,wd,"%.1fs"%(time.time()-t),"depth",float(o.depth.min()),float(o.depth.max()),"sky",float((o.sky>.3).float().mean()))
